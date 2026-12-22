//! Point and small-slice reads on HDF5 v1 raw chunk B-trees.
//!
//! The general hyperslab reader visits all leaves of these indexes. Remote
//! files often distribute them throughout many GiB. Group output elements
//! by chunk origin, then follow the lexicographic search path for each key.
//! Unsupported layouts and unallocated chunks use the normal NetCDF reader.
use super::{Axis, NcVariable};
use anyhow::{Context, Result, bail, ensure};
use hdf5_reader::{
    Datatype, H5Type, Hdf5File, Storage,
    btree_v1::{BTreeV1Key, BTreeV1Node},
    filters::apply_pipeline_with_limit,
    io::Cursor,
    messages::{HdfMessage, layout::DataLayout},
    object_header::ObjectHeader,
};
use ndarray::{Array1, ArrayD};
use netcdf_reader::{
    DynStorage,
    masked::MaskParams,
    unpack::{SignParams, UnpackParams},
};
use std::collections::BTreeMap;

const CHUNK_MAX: usize = 128 * 1024 * 1024;
const TREE_DEPTH: u8 = 32;

struct Tree<'a> {
    source: &'a dyn Storage,
    rank: usize,
    offset: u8,
    length: u8,
}

struct Chunk {
    address: u64,
    length: usize,
    mask: u32,
}

impl Chunk {
    /// Unfiltered payloads are raw C-order elements, including padding on
    /// edge chunks. Check the full block fits before touching any one value.
    fn element(
        &self,
        storage: &dyn Storage,
        index: usize,
        size: usize,
    ) -> Result<hdf5_reader::storage::StorageBuffer> {
        ensure!(
            self.address
                .checked_add(self.length as u64)
                .is_some_and(|end| end <= storage.len()),
            "truncated HDF5 chunk"
        );
        let offset = index
            .checked_mul(size)
            .context("HDF5 element offset overflow")?;
        ensure!(
            size > 0 && size <= self.length && offset <= self.length - size,
            "cell outside HDF5 chunk"
        );
        Ok(storage.read_range(self.address + offset as u64, size)?)
    }
}

fn origin(key: &BTreeV1Key, rank: usize) -> Result<&[u64]> {
    match key {
        BTreeV1Key::RawData { offsets, .. } if offsets.len() == rank + 1 => Ok(&offsets[..rank]),
        _ => bail!("expected raw HDF5 chunk coordinates"),
    }
}

impl Tree<'_> {
    fn node(&self, address: u64) -> Result<BTreeV1Node> {
        let offset = usize::from(self.offset);
        let head = self.source.read_range(address, 8)?;
        let b = head.as_ref();
        ensure!(
            b.len() == 8 && b.starts_with(b"TREE\x01"),
            "invalid HDF5 chunk node"
        );
        let count = u16::from_le_bytes([b[6], b[7]]) as usize;
        // A raw chunk key contains two u32s and rank+1 fixed-width offsets.
        let size = 8 + 2 * offset + count * offset + (count + 1) * (8 + (self.rank + 1) * 8);
        let raw = self.source.read_range(address, size)?;
        let node = BTreeV1Node::parse(
            &mut Cursor::new(raw.as_ref()),
            self.offset,
            self.length,
            Some(self.rank as u32),
        )?;
        ensure!(
            node.level <= TREE_DEPTH
                && node.children.len() == count
                && node.keys.len() == count + 1,
            "invalid HDF5 node size"
        );
        for keys in node.keys[..count].windows(2) {
            ensure!(
                origin(&keys[0], self.rank)? < origin(&keys[1], self.rank)?,
                "unsorted HDF5 chunk keys"
            );
        }
        Ok(node)
    }

    fn find(&self, root: &BTreeV1Node, key: &[u64]) -> Result<Option<Chunk>> {
        let mut node = root;
        let mut next;
        loop {
            // Internal keys are lower bounds. A rightmost sentinel may be
            // noncanonical, so compare only the actual child keys.
            let mut start = 0;
            let mut end = node.children.len();
            while start < end {
                let mid = (start + end) / 2;
                if origin(&node.keys[mid], self.rank)? <= key {
                    start = mid + 1
                } else {
                    end = mid
                }
            }
            let Some(i) = start.checked_sub(1) else {
                return Ok(None);
            };
            let address = node.children[i];
            if Cursor::is_undefined_offset(address, self.offset) {
                return Ok(None);
            }
            if node.level == 0 {
                let entry = &node.keys[i];
                if origin(entry, self.rank)? != key {
                    return Ok(None);
                }
                let BTreeV1Key::RawData {
                    chunk_size,
                    filter_mask,
                    ..
                } = entry
                else {
                    bail!("invalid raw chunk")
                };
                return Ok(Some(Chunk {
                    address,
                    length: *chunk_size as usize,
                    mask: *filter_mask,
                }));
            }
            let expected = node.level - 1;
            next = self.node(address)?;
            ensure!(next.level == expected, "invalid HDF5 tree depth");
            node = &next;
        }
    }
}

type Plan = BTreeMap<Vec<u64>, Vec<(usize, usize)>>;

// Each item contains the flat destination index and the flat index in the
// padded chunk. Both use C order, including singleton and edge dimensions.
fn plan(axes: &[Axis], dims: &[u32], count: usize) -> Plan {
    let mut cells = Plan::new();
    let mut key = vec![0; dims.len()];
    for out in 0..count {
        let mut n = out as u64;
        let mut stride = 1;
        let mut local = 0;
        for (k, (axis, &size)) in axes.iter().zip(dims).enumerate().rev() {
            let len = axis.last - axis.first + 1;
            let idx = axis.first + n % len;
            n /= len;
            let delta = idx % u64::from(size);
            key[k] = idx - delta;
            local += delta as usize * stride;
            stride *= size as usize;
        }
        cells.entry(key.clone()).or_default().push((out, local));
    }
    cells
}

fn numeric(raw: &[u8], dtype: &Datatype) -> Result<f64> {
    use Datatype::{FixedPoint as Int, FloatingPoint as Float};
    Ok(match dtype {
        Float { size: 4, .. } => f32::from_bytes(raw, dtype)? as f64,
        Float { size: 8, .. } => f64::from_bytes(raw, dtype)?,
        Int {
            size: 1,
            signed: true,
            ..
        } => i8::from_bytes(raw, dtype)? as f64,
        Int {
            size: 1,
            signed: false,
            ..
        } => u8::from_bytes(raw, dtype)? as f64,
        Int {
            size: 2,
            signed: true,
            ..
        } => i16::from_bytes(raw, dtype)? as f64,
        Int {
            size: 2,
            signed: false,
            ..
        } => u16::from_bytes(raw, dtype)? as f64,
        Int {
            size: 4,
            signed: true,
            ..
        } => i32::from_bytes(raw, dtype)? as f64,
        Int {
            size: 4,
            signed: false,
            ..
        } => u32::from_bytes(raw, dtype)? as f64,
        _ => bail!("unsupported chunk data type"),
    })
}

pub(super) fn read(
    storage: &DynStorage,
    var: &NcVariable,
    axes: &[Axis],
    count: usize,
) -> Result<Option<ArrayD<f64>>> {
    let rank = axes.len();
    if !(2..=8).contains(&rank) || var.name.contains('/') {
        return Ok(None);
    }
    let file = Hdf5File::from_storage(storage.clone())?;
    let sb = file.superblock();
    if sb.base_address != 0 || !matches!(sb.offset_size, 4 | 8) {
        return Ok(None);
    }
    let dataset = file.dataset(&var.name)?;
    if dataset.chunks().is_none() || dataset.shape() != var.shape() {
        return Ok(None);
    }
    let dtype = dataset.dtype();
    let size = match dtype {
        Datatype::FloatingPoint {
            size: s @ (4 | 8), ..
        }
        | Datatype::FixedPoint {
            size: s @ (1 | 2 | 4),
            ..
        } => *s as usize,
        _ => return Ok(None),
    };
    let header = ObjectHeader::parse_at_storage_with_limit(
        storage.as_ref(),
        dataset.address(),
        sb.offset_size,
        sb.length_size,
        4 * 1024 * 1024,
    )?;
    let mut layout = None;
    let mut filters = &[][..];
    for msg in &header.messages {
        match msg {
            HdfMessage::DataLayout(l) => layout = Some(&l.layout),
            HdfMessage::FilterPipeline(p) => filters = p.filters.as_slice(),
            HdfMessage::Shared(_) | HdfMessage::ExternalFiles(_) => return Ok(None),
            _ => {}
        }
    }
    let Some(DataLayout::Chunked {
        address,
        dims,
        element_size,
        chunk_indexing: None,
    }) = layout
    else {
        return Ok(None);
    };
    if Cursor::is_undefined_offset(*address, sb.offset_size)
        || dims.len() != rank
        || *element_size as usize != size
        || filters.len() > 32
        || filters.iter().any(|filter| !matches!(filter.id, 1..=3))
    {
        return Ok(None);
    }
    let decoded = dims
        .iter()
        .try_fold(size, |n, &d| n.checked_mul(d as usize))
        .context("HDF5 chunk size overflow")?;
    ensure!(
        (1..=CHUNK_MAX).contains(&decoded),
        "invalid HDF5 chunk dimensions"
    );
    let tree = Tree {
        source: storage.as_ref(),
        rank,
        offset: sb.offset_size,
        length: sb.length_size,
    };
    let root = tree.node(*address)?;
    // Limit scattered page reads. Contiguous, tiny or compressed selections
    // still benefit from the ordinary whole-chunk decoder.
    let partial = filters.is_empty() && count <= 32 && decoded >= 65536;
    if root.level == 0 && !partial {
        return Ok(None);
    }
    let cells = plan(axes, dims, count);
    let mut selected = Vec::with_capacity(cells.len());
    for (key, positions) in cells {
        let Some(chunk) = tree.find(&root, &key)? else {
            return Ok(None);
        };
        ensure!(
            (1..=CHUNK_MAX).contains(&chunk.length),
            "invalid HDF5 chunk size"
        );
        selected.push((chunk, positions));
    }
    selected.sort_unstable_by_key(|(chunk, _)| chunk.address);
    let mut values = Array1::zeros(count).into_dyn();
    for (chunk, positions) in selected {
        if partial {
            ensure!(
                chunk.length == decoded && chunk.mask == 0,
                "invalid unfiltered HDF5 chunk"
            );
            for (dest, index) in positions {
                let raw = chunk.element(storage.as_ref(), index, size)?;
                values[dest] = numeric(raw.as_ref(), dtype)?;
            }
            continue;
        }
        let raw = storage.read_range(chunk.address, chunk.length)?;
        let data = apply_pipeline_with_limit(
            raw.as_ref(),
            filters,
            chunk.mask,
            size,
            None,
            Some(decoded + 64),
        )?;
        ensure!(data.len() == decoded, "wrong HDF5 chunk length");
        for (dest, index) in positions {
            let start = index * size;
            values[dest] = numeric(&data[start..start + size], dtype)?;
        }
    }
    if let Some(sign) = SignParams::from_variable(var) {
        sign.apply(&mut values);
    }
    if let Some(mask) = MaskParams::from_variable(var) {
        mask.apply(&mut values);
    }
    if let Some(scale) = UnpackParams::from_variable(var) {
        scale.apply(&mut values);
    }
    Ok(Some(values))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn raw_chunk_element_checks_offsets_and_object_boundaries() {
        let storage = hdf5_reader::storage::BytesStorage::new((0..32).collect());
        let mut c = Chunk {
            address: 8,
            length: 24,
            mask: 0,
        };
        assert_eq!(
            c.element(&storage, 5, 4).unwrap().as_ref(),
            &[28, 29, 30, 31]
        );
        assert!(c.element(&storage, 6, 4).is_err());
        assert!(c.element(&storage, usize::MAX, 8).is_err());
        c.address = 9;
        assert!(c.element(&storage, 0, 4).is_err());
        c.address = u64::MAX;
        assert!(c.element(&storage, 0, 4).is_err());
    }
    #[test]
    fn c_order_across_chunk_edges() {
        let axis = |first, last| Axis {
            name: "axis".to_owned(),
            first,
            last,
            units: None,
            coordinates: None,
            timestamps: None,
        };
        let chunks = plan(&[axis(1, 2), axis(3, 5), axis(1, 1)], &[2, 4, 2], 6);
        assert_eq!(chunks.len(), 4);
        assert_eq!(chunks[&vec![0, 0, 0]], [(0, 15)]);
        assert_eq!(chunks[&vec![0, 4, 0]], [(1, 9), (2, 11)]);
        assert_eq!(chunks[&vec![2, 0, 0]], [(3, 7)]);
        assert_eq!(chunks[&vec![2, 4, 0]], [(4, 1), (5, 3)]);
    }
}
