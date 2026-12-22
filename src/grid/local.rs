//! Generate a field inventory and copy unmodified GRIB messages locally.
use super::{Metadata, metadata, open};
use crate::{Field, Format, Inventory, Plan, artifact};
use anyhow::{Result, ensure};
use std::{
    fs::File,
    io::{self, Read, Seek, SeekFrom, Write},
    path::Path,
};
use tempfile::NamedTempFile;

fn level(m: &Metadata) -> String {
    match (m.edition, m.level_type, m.level) {
        (_, Some(1), _) => "surface".into(),
        (_, Some(101), _) => "mean sea level".into(),
        (2, Some(100), Some(v)) => format!("{} mb", v / 100.),
        (1, Some(100), Some(v)) => format!("{v} mb"),
        (2, Some(103), Some(v)) | (1, Some(105), Some(v)) => format!("{v} m above ground"),
        (_, Some(k), Some(v)) => format!("L{k}={v}"),
        (_, Some(k), _) => format!("L{k}"),
        _ => "unknown".into(),
    }
}

/// Index message boundaries without expanding any packed field. Description
/// lines can be consumed by Inventory::parse. Subfields share the same bytes.
pub fn local_inventory(path: impl AsRef<Path>) -> Result<Inventory> {
    let file = open(path.as_ref())?;
    let mut fields = Vec::with_capacity(file.message_count());
    let mut index = 0;
    let mut prev = None;
    for msg in file.messages() {
        let m = metadata(&msg);
        let raw = msg.metadata();
        let offset = raw.message_offset;
        if prev != Some(offset) {
            prev = Some(offset);
            index += 1;
        }
        let record = if raw.field_index_in_message == 0 {
            index.to_string()
        } else {
            format!("{index}.{}", raw.field_index_in_message + 1)
        };
        let level = level(&m);
        let time = m
            .reference_time
            .chars()
            .filter(char::is_ascii_digit)
            .collect::<String>();
        let stamp = if time.ends_with("0000") {
            &time[..10]
        } else {
            time.as_str()
        };
        let valid = m.valid_time.as_deref().unwrap_or("unknown");
        let var = m.variable.replace([':', '\r', '\n'], "_");
        let description = format!("{record}:{offset}:d={stamp}:{var}:{level}:valid={valid}:");
        fields.push(Field {
            variable: var,
            level,
            offset,
            length: Some(raw.message_length),
            description,
        });
    }
    Ok(Inventory { fields })
}

/// Select physical messages by field pattern. The destination must be new.
pub fn subset_local(
    path: impl AsRef<Path>,
    pattern: &str,
    output: impl AsRef<Path>,
    max_bytes: u64,
) -> Result<Plan> {
    let path = path.as_ref();
    let output = output.as_ref();
    ensure!(!output.try_exists()?, "output already exists");
    let plan = local_inventory(path)?.plan(pattern)?;
    let mut input = File::open(path)?;
    let size = plan.bytes_for_object(input.metadata()?.len())?;
    ensure!(size <= max_bytes, "selected messages exceed --max-bytes");
    let mut tmp = NamedTempFile::new_in(artifact::parent(output))?;
    for r in &plan.ranges {
        let length = r.size().expect("local records have lengths");
        input.seek(SeekFrom::Start(r.start))?;
        ensure!(
            io::copy(&mut (&mut input).take(length), &mut tmp)? == length,
            "truncated local message"
        );
    }
    tmp.flush()?;
    artifact::validate(tmp.path(), Format::Grib)?;
    tmp.persist_noclobber(output)?;
    Ok(plan)
}
