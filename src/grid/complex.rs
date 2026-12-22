//! GRIB2 5.2 and 5.3. The three descriptor streams are byte-aligned.
//! The values themselves run together without padding between groups.
use super::packed::{dense_payload, unsigned};
use anyhow::{Context, Result, ensure};
use grib_reader::{
    Message,
    data::{ComplexPackingParams as Params, DataRepresentation, SpatialDifferencingParams},
};
use std::ops::Range;

/// Use the same decoder for resident messages. Leave bitmaps and layouts
/// outside the sparse limits to the general reader.
pub(super) fn local(
    msg: &Message<'_>,
    cells: impl IntoIterator<Item = (usize, usize)>,
    emit: impl FnMut(usize, Option<f32>),
) -> Result<bool> {
    let DataRepresentation::ComplexPacking(p) = &msg.metadata().data_representation else {
        return Ok(false);
    };
    let (nx, ny) = msg.grid_shape();
    if msg.edition() != 2
        || nx.checked_mul(ny) != Some(p.encoded_values)
        || msg
            .grid_definition()
            .scanning_mode()
            .is_none_or(|m| m & 0x2f != 0)
    {
        return Ok(false);
    }
    let Some(payload) = dense_payload(msg)? else {
        return Ok(false);
    };
    let Ok(layout) = Layout::new(p, payload.len() as u64, nx, p.encoded_values) else {
        return Ok(false);
    };
    let (header, values) = payload.split_at(layout.header_bytes as usize);
    let alternating = msg
        .grid_definition()
        .scanning_mode()
        .is_some_and(|m| m & 0x10 != 0);
    let mut indices = Vec::new();
    for (site, (column, row)) in cells.into_iter().enumerate() {
        ensure!(column < nx && row < ny, "cell outside GRIB grid");
        indices.push((
            site,
            row * nx + super::packed::scan_column(nx, column, row, alternating),
        ));
    }
    indices.sort_unstable_by_key(|&(_, i)| i);
    let Ok(plan) = layout.plan(header, &indices) else {
        return Ok(false);
    };
    plan.sample(p, &indices, emit, |i, n| {
        values
            .get(i as usize..(i + n) as usize)
            .context("truncated GRIB data")
    })?;
    Ok(true)
}

pub(super) struct Layout<'a> {
    p: &'a Params,
    row_length: Option<usize>,
    refs: usize,
    widths: usize,
    lengths: usize,
    pub(super) header_bytes: u64,
    data_bytes: u64,
}

impl<'a> Layout<'a> {
    pub(super) fn new(p: &'a Params, len: u64, nx: usize, count: usize) -> Result<Self> {
        // Bound work even for hostile zero-width groups that consume no bytes.
        ensure!(
            p.encoded_values <= 33_554_432 && p.num_groups <= 2_097_152,
            "complex field exceeds sparse decoder limits"
        );
        ensure!(
            p.num_groups > 0 && p.num_groups <= p.encoded_values,
            "invalid number of groups"
        );
        let row_length = if p.group_splitting_method == 0 {
            ensure!(
                p.encoded_values == count && nx.checked_mul(p.num_groups) == Some(count),
                "row-by-row complex packing requires complete rows"
            );
            Some(nx)
        } else {
            None
        };
        let mut cursor = 0;
        if let Some(s) = p.spatial_differencing {
            ensure!(
                (1..=8).contains(&s.descriptor_octets) && matches!(s.order, 1 | 2),
                "invalid differencing descriptors"
            );
            cursor = (1 + usize::from(s.order)) * usize::from(s.descriptor_octets);
        }
        let mut column = |width: u8| -> Result<usize> {
            ensure!(width <= 64, "invalid group descriptor width");
            let offset = cursor;
            cursor += (p.num_groups * usize::from(width)).div_ceil(8);
            Ok(offset)
        };
        let refs = column(p.group_reference_bits)?;
        let widths = column(p.group_width_bits)?;
        let lengths = column(p.scaled_group_length_bits)?;
        let header_bytes = cursor as u64;
        let data_bytes = len
            .checked_sub(header_bytes)
            .context("truncated group descriptors")?;
        Ok(Self {
            p,
            row_length,
            refs,
            widths,
            lengths,
            header_bytes,
            data_bytes,
        })
    }

    /// Validate the entire group table before requesting any sample bytes.
    /// Retain only selected values or groups needed to restore differences.
    pub(super) fn plan(&self, header: &[u8], indices: &[(usize, usize)]) -> Result<Plan> {
        let p = self.p;
        ensure!(
            header.len() as u64 == self.header_bytes,
            "short group header"
        );
        let restore = p
            .spatial_differencing
            .map(|s| Difference::new(header, s))
            .transpose()?;
        let mut plan = Plan {
            groups: Vec::new(),
            restore,
        };
        let (mut first, mut bit, mut site) = (0usize, 0usize, 0usize);
        let needed = indices.last().map_or(0, |&(_, i)| i + 1);
        ensure!(needed <= p.encoded_values, "cell outside packed field");
        for group in 0..p.num_groups {
            let read = |start: usize, bits: u8| {
                let n = usize::from(bits);
                unsigned(&header[start..], group * n, n)
            };
            let reference = read(self.refs, p.group_reference_bits)?;
            let width = read(self.widths, p.group_width_bits)?
                .checked_add(u64::from(p.group_width_reference))
                .filter(|&n| n <= 64)
                .context("invalid complex value width")? as usize;
            let len = if let Some(nx) = self.row_length {
                nx
            } else if group + 1 == p.num_groups {
                p.true_length_last_group as usize
            } else {
                let scaled = read(self.lengths, p.scaled_group_length_bits)?;
                let length = scaled
                    .checked_mul(u64::from(p.group_length_increment))
                    .and_then(|n| n.checked_add(u64::from(p.group_length_reference)))
                    .context("group length overflow")?;
                usize::try_from(length)?
            };
            ensure!(
                len > 0 && len <= p.encoded_values - first,
                "invalid GRIB group length"
            );
            let end = first + len;
            let next = len
                .checked_mul(width)
                .and_then(|n| bit.checked_add(n))
                .context("packed bit count overflow")?;
            if plan.restore.is_some() {
                if first < needed {
                    plan.groups.push(Group {
                        reference,
                        bit,
                        width,
                        len: len.min(needed - first),
                    });
                }
            } else {
                while let Some(&(_, i)) = indices.get(site) {
                    if i >= end {
                        break;
                    }
                    plan.groups.push(Group {
                        reference,
                        bit: bit + (i - first) * width,
                        width,
                        len: 1,
                    });
                    site += 1;
                }
            }
            bit = next;
            first = end;
        }
        ensure!(
            first == p.encoded_values && bit.div_ceil(8) as u64 == self.data_bytes,
            "group lengths disagree with section 7 or encoded count"
        );
        Ok(plan)
    }
}

struct Group {
    reference: u64,
    bit: usize,
    width: usize,
    len: usize,
}

impl Group {
    fn end(&self) -> u64 {
        (self.bit + self.width * self.len).div_ceil(8) as u64
    }

    #[inline]
    fn value(&self, p: &Params, bytes: &[u8], bit: usize) -> Result<Option<i64>> {
        // A constant group carries the missing code in its reference.
        let (code, width, base) = if self.width == 0 {
            (self.reference, usize::from(p.group_reference_bits), 0)
        } else {
            (
                unsigned(bytes, bit, self.width)?,
                self.width,
                self.reference,
            )
        };
        if p.missing_value_management > 0 {
            // A zero-bit reference with a zero-width group and missing
            // management enabled is all missing (e.g. NDFD Alaska outlooks).
            let high = u64::MAX.checked_shr((64 - width) as u32).unwrap_or(0);
            if high - code < u64::from(p.missing_value_management) {
                return Ok(None);
            }
        }
        let raw = base
            .checked_add(code)
            .and_then(|v| i64::try_from(v).ok())
            .context("complex value overflow")?;
        Ok(Some(raw))
    }
}

pub(super) struct Plan {
    groups: Vec<Group>,
    restore: Option<Difference>,
}

impl Plan {
    fn prefix_bytes(&self) -> u64 {
        self.groups.last().map_or(0, Group::end)
    }

    pub(super) fn spans(&self, start: u64) -> Vec<Range<u64>> {
        if self.restore.is_some() {
            let n = self.prefix_bytes();
            return (n > 0).then_some(start..start + n).into_iter().collect();
        }
        self.groups
            .iter()
            .filter(|g| g.width > 0)
            .map(|g| start + (g.bit / 8) as u64..start + g.end())
            .collect()
    }

    pub(super) fn sample<'a>(
        mut self,
        p: &Params,
        indices: &[(usize, usize)],
        mut set: impl FnMut(usize, Option<f32>),
        at: impl Fn(u64, u64) -> Result<&'a [u8]>,
    ) -> Result<()> {
        let binary = 2f64.powi(i32::from(p.binary_scale));
        let decimal = 10f64.powi(-i32::from(p.decimal_scale));
        let mut emit = |site: usize, raw: Option<i64>| {
            let value = raw
                .map(|x| ((f64::from(p.reference_value) + x as f64 * binary) * decimal) as f32)
                .filter(|v| v.is_finite());
            set(site, value);
        };
        if let Some(mut restore) = self.restore.take() {
            let bytes = at(0, self.prefix_bytes())?;
            let mut target = 0;
            let mut index = 0;
            for group in self.groups {
                let mut bit = group.bit;
                for _ in 0..group.len {
                    let raw = group.value(p, bytes, bit)?;
                    let value = raw.map(|x| restore.next(x)).transpose()?;
                    while let Some(&(site, i)) = indices.get(target) {
                        if i != index {
                            break;
                        }
                        emit(site, value);
                        target += 1;
                    }
                    index += 1;
                    bit += group.width;
                }
            }
            ensure!(target == indices.len(), "incomplete differenced field");
        } else {
            ensure!(
                self.groups.len() == indices.len(),
                "incomplete complex field"
            );
            for (group, &(site, _)) in self.groups.iter().zip(indices) {
                let i = (group.bit / 8) as u64;
                let n = if group.width == 0 { 0 } else { group.end() - i };
                emit(site, group.value(p, at(i, n)?, group.bit % 8)?);
            }
        }
        Ok(())
    }
}

// Template 7.3 starts with the original scaled integers and the signed
// minimum difference. Missing values never advance this recurrence.
struct Difference {
    initial: [i64; 2],
    order: usize,
    minimum: i64,
    seen: usize,
    last: i64,
    delta: i64,
}

impl Difference {
    fn new(header: &[u8], s: SpatialDifferencingParams) -> Result<Self> {
        let order = usize::from(s.order);
        let n = usize::from(s.descriptor_octets) * 8;
        let mut initial = [0i64; 2];
        for (i, slot) in initial[..order].iter_mut().enumerate() {
            *slot = i64::try_from(unsigned(header, i * n, n)?)?;
        }
        let code = unsigned(header, order * n, n)?;
        let sign = 1u64 << (n - 1);
        let magnitude = (code & (sign - 1)) as i64;
        let minimum = if code & sign == 0 {
            magnitude
        } else {
            -magnitude
        };
        Ok(Self {
            initial,
            order,
            minimum,
            seen: 0,
            last: 0,
            delta: 0,
        })
    }

    #[inline]
    fn next(&mut self, value: i64) -> Result<i64> {
        const OVERFLOW: &str = "spatial difference overflow";
        if self.seen < self.order {
            let next = self.initial[self.seen];
            self.delta = next.checked_sub(self.last).context(OVERFLOW)?;
            self.last = next;
            self.seen += 1;
        } else {
            let step = value.checked_add(self.minimum).context(OVERFLOW)?;
            self.delta = if self.order == 2 {
                self.delta.checked_add(step).context(OVERFLOW)?
            } else {
                step
            };
            self.last = self.last.checked_add(self.delta).context(OVERFLOW)?;
        }
        Ok(self.last)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use grib_reader::data::{DataRepresentation, decode_field};

    // Three groups with different widths (2, 3, 0) and lengths (3, 2, 4).
    // Group two starts six bits into the data. The constant group is missing.
    fn example(order: u8) -> (Params, Vec<u8>) {
        let mut header = match order {
            1 => vec![9, 0x82],
            2 => vec![9, 10, 0x82],
            _ => Vec::new(),
        };
        header.extend([0x2f, 0x80, 0xb0, 0x9c]); // refs 1,3,7 and scaled lengths 2,1,3
        let p = Params {
            encoded_values: 9,
            reference_value: -5.,
            binary_scale: 1,
            decimal_scale: 1,
            group_reference_bits: 3,
            original_field_type: 0,
            group_splitting_method: 1,
            missing_value_management: 1,
            primary_missing_substitute: 0,
            secondary_missing_substitute: 0,
            num_groups: 3,
            group_width_reference: 0,
            group_width_bits: 2,
            group_length_reference: 1,
            group_length_increment: 1,
            true_length_last_group: 4,
            scaled_group_length_bits: 2,
            spatial_differencing: (order > 0).then_some(SpatialDifferencingParams {
                order,
                descriptor_octets: 1,
            }),
        };
        (p, header)
    }

    #[test]
    fn grouped_values_match_full_decoder_including_missing_codes_and_duplicates() {
        for order in 0..=2 {
            for missing in 0..=2 {
                let (mut p, header) = example(order);
                p.missing_value_management = missing;
                let values = [0x2e, 0xf0];
                let len = (header.len() + values.len()) as u64;
                let layout = Layout::new(&p, len, 3, 9).unwrap();
                let mut section = ((len + 5) as u32).to_be_bytes().to_vec();
                section.push(7);
                section.extend(&header);
                section.extend(values);
                let full = decode_field(
                    &section,
                    &DataRepresentation::ComplexPacking(p.clone()),
                    None,
                    9,
                )
                .unwrap();
                for last in 0..9 {
                    let mut indices = (0..=last).map(|i| (last - i, i)).collect::<Vec<_>>();
                    indices.push((last + 1, last));
                    let mut points = vec![None; indices.len()];
                    let plan = layout.plan(&header, &indices).unwrap();
                    let spans = plan.spans(0);
                    plan.sample(
                        &p,
                        &indices,
                        |site, v| points[site] = v,
                        |i, n| {
                            assert!(n == 0 || spans.iter().any(|r| r.start <= i && i + n <= r.end));
                            Ok(&values[i as usize..(i + n) as usize])
                        },
                    )
                    .unwrap();
                    for (site, i) in indices {
                        assert_eq!(
                            points[site],
                            full[i].is_finite().then_some(full[i] as f32),
                            "order {order}, missing type {missing}, index {i}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn invalid_tables_and_unbounded_widths_are_rejected_before_value_reads() {
        let (mut p, h) = example(2);
        assert!(Layout::new(&p, 6, 3, 9).is_err());
        assert!(Layout::new(&p, 10, 3, 9).unwrap().plan(&h, &[]).is_err());
        p.true_length_last_group = 5;
        assert!(Layout::new(&p, 9, 3, 9).unwrap().plan(&h, &[]).is_err());
        p.group_width_reference = 64;
        assert!(Layout::new(&p, 9, 3, 9).unwrap().plan(&h, &[]).is_err());
        p.group_width_bits = 65;
        assert!(Layout::new(&p, 128, 3, 9).is_err());
        p.num_groups = usize::MAX;
        assert!(Layout::new(&p, u64::MAX, 3, 9).is_err());
    }

    #[test]
    fn unsigned_initial_values_and_signed_minimum_are_distinct() {
        let mut d = Difference::new(
            &[200, 201, 0x82],
            SpatialDifferencingParams {
                order: 2,
                descriptor_octets: 1,
            },
        )
        .unwrap();
        assert_eq!(
            [d.next(0).unwrap(), d.next(0).unwrap(), d.next(4).unwrap()],
            [200, 201, 204]
        );
        assert!(d.next(i64::MAX).is_err());
    }
}
