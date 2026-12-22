//! Bounded read-only views of the Icechunk v2 FlatBuffers tables we use.
//! <https://icechunk.io/en/v2.3.0/reference/spec-v2-1/>
//! Follow only fixed-depth schema paths. Validate each offset before slicing.
use anyhow::{Context, Result, ensure};

fn at<const N: usize>(buf: &[u8], i: usize) -> Result<[u8; N]> {
    buf.get(i..)
        .and_then(|s| s.first_chunk())
        .copied()
        .context("truncated Icechunk record")
}
fn word(buf: &[u8], i: usize) -> Result<usize> {
    Ok(u32::from_le_bytes(at(buf, i)?) as usize)
}
fn ptr(buf: &[u8], i: usize) -> Result<usize> {
    let delta = word(buf, i)?;
    ensure!(
        delta >= 4 && delta < buf.len() - i,
        "invalid Icechunk offset"
    );
    Ok(i + delta)
}

#[derive(Clone, Copy)]
pub(super) struct Table<'a> {
    data: &'a [u8],
    object: &'a [u8],
    pos: usize,
    fields: &'a [u8],
}

impl<'a> Table<'a> {
    pub fn root(data: &'a [u8]) -> Result<Self> {
        ensure!(
            data.get(4..8) == Some(b"Ichk"),
            "unexpected Icechunk file identifier"
        );
        Self::new(data, ptr(data, 0)?)
    }
    fn new(data: &'a [u8], pos: usize) -> Result<Self> {
        // Identical vtables may be shared by objects on either side.
        let distance = i32::from_le_bytes(at(data, pos)?);
        let v = (pos as i64 - i64::from(distance)).try_into()?;
        let n = u16::from_le_bytes(at(data, v)?) as usize;
        let size = u16::from_le_bytes(at(data, v + 2)?) as usize;
        ensure!(
            n >= 4 && n.is_multiple_of(2) && size >= 4,
            "invalid Icechunk table"
        );
        Ok(Self {
            data,
            pos,
            object: data[pos..].get(..size).context("short Icechunk table")?,
            fields: data[v..].get(4..n).context("short Icechunk vtable")?,
        })
    }
    fn offset(&self, i: usize) -> Result<Option<usize>> {
        if i >= self.fields.len() / 2 {
            return Ok(None);
        }
        let off = u16::from_le_bytes(at(self.fields, 2 * i)?) as usize;
        ensure!(
            off == 0 || (4..self.object.len()).contains(&off),
            "invalid Icechunk field offset"
        );
        Ok((off != 0).then_some(off))
    }
    pub fn has(&self, i: usize) -> Result<bool> {
        Ok(self.offset(i)?.is_some())
    }
    pub fn id<const N: usize>(&self, i: usize) -> Result<[u8; N]> {
        at(self.object, self.offset(i)?.context("missing Icechunk ID")?)
    }
    pub fn number<const N: usize>(&self, i: usize) -> Result<[u8; N]> {
        match self.offset(i)? {
            Some(f) => at(self.object, f),
            None => Ok([0; N]),
        }
    }
    fn indirect(&self, i: usize) -> Result<usize> {
        let f = self.offset(i)?.context("missing Icechunk field")?;
        word(self.object, f)?;
        ptr(self.data, self.pos + f)
    }
    pub fn child(&self, i: usize) -> Result<Self> {
        Self::new(self.data, self.indirect(i)?)
    }
    fn vector(&self, i: usize, width: usize) -> Result<(usize, &'a [u8])> {
        let p = self.indirect(i)?;
        let size = word(self.data, p)?
            .checked_mul(width)
            .context("Icechunk vector overflow")?;
        Ok((
            p + 4,
            self.data[p + 4..]
                .get(..size)
                .context("short Icechunk vector")?,
        ))
    }
    pub fn bytes(&self, i: usize) -> Result<&'a [u8]> {
        Ok(self.vector(i, 1)?.1)
    }
    pub fn indices(&self, i: usize) -> Result<Vec<u32>> {
        let b = self.vector(i, 4)?.1;
        ensure!(b.len() <= 48, "invalid Icechunk rank");
        Ok(b.as_chunks::<4>()
            .0
            .iter()
            .copied()
            .map(u32::from_le_bytes)
            .collect())
    }
    pub fn list(&self, i: usize) -> Result<List<'a>> {
        let (p, buf) = self.vector(i, 4)?;
        Ok(List {
            data: self.data,
            pos: p,
            len: buf.len() / 4,
        })
    }
}

pub(super) struct List<'a> {
    data: &'a [u8],
    pos: usize,
    pub len: usize,
}
impl<'a> List<'a> {
    pub fn get(&self, i: usize) -> Result<Table<'a>> {
        ensure!(i < self.len, "invalid Icechunk record index");
        Table::new(self.data, ptr(self.data, self.pos + i * 4)?)
    }
    pub fn iter(&self) -> impl Iterator<Item = Result<Table<'a>>> + '_ {
        (0..self.len).map(|i| self.get(i))
    }
}
