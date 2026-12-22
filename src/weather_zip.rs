//! Bounded access to meteorological fields in ZIP files. No filesystem extraction.
use crate::{Client, Format, Source, ZipMember, artifact, single_zip};
use anyhow::{Result, ensure};
use std::io::{Cursor, Read};

const MAX_PACKED: u64 = 16 * 1024 * 1024;
const MAX_EXPANDED: usize = 64 * 1024 * 1024;
const DIRECTORY_WINDOW: u64 = 16 * 1024;

#[cfg_attr(not(any(feature = "netcdf", feature = "grid")), allow(dead_code))]
pub(crate) struct Payload {
    pub data: Vec<u8>,
    pub bytes: u64,
    pub object_bytes: u64,
    pub requests: usize,
    pub validator: Option<String>,
}

fn unpack(r: &mut dyn Read) -> Result<Vec<u8>> {
    let mut data = Vec::new();
    r.read_to_end(&mut data)?;
    Ok(data)
}

impl Client {
    pub(crate) async fn zip_payload(&self, src: &Source, limit: u64) -> Result<Payload> {
        ensure!(
            src.stac.is_none() && !src.generated,
            "expected a direct ZIP URL"
        );
        let limit = limit.min(MAX_PACKED);
        let name = match &src.zip_member {
            Some(ZipMember::Indexed(name)) => name,
            other => {
                let expected = other.clone();
                let format = src.format;
                let suffix: &[u8] = match format {
                    Format::ZipNetcdf => b".nc",
                    Format::ZipGrib => b".grb",
                    _ => anyhow::bail!("unsupported ZIP payload"),
                };
                let body = self
                    .bounded_body(&src.url, None, limit as usize, "weather ZIP")
                    .await?;
                let bytes = body.len() as u64;
                let data = tokio::task::spawn_blocking(move || {
                    single_zip::decode_with_name(&body, suffix, MAX_EXPANDED, |name, r| {
                        if let Some(ZipMember::Single(s)) = expected {
                            ensure!(s.as_bytes() == name, "unexpected ZIP member");
                        }
                        let data = unpack(r)?;
                        if format == Format::ZipNetcdf {
                            ensure!(
                                artifact::matches_format(&data, Format::Netcdf),
                                "invalid NetCDF member"
                            );
                        } else {
                            artifact::validate_grib(&mut Cursor::new(&data), data.len() as u64)?;
                        }
                        Ok(data)
                    })
                })
                .await??;
                return Ok(Payload {
                    data,
                    bytes,
                    object_bytes: bytes,
                    requests: 1,
                    validator: None,
                });
            }
        };
        ensure!(src.format == Format::ZipGrib, "expected a GRIB ZIP");
        let (tail, object_bytes, validator) = self
            .read_tail(&src.url, limit.min(DIRECTORY_WINDOW))
            .await?;
        let (range, entry) = single_zip::locate(&tail, object_bytes, name)?;
        let base = object_bytes - tail.len() as u64;
        // The last member may partly or entirely occupy the suffix already read.
        let split = range.end.min(base);
        let first = split.saturating_sub(range.start);
        let bytes = tail.len() as u64 + first;
        ensure!(
            bytes <= limit,
            "ZIP member requires {bytes} bytes including directory, limit {limit}"
        );
        let mut local = if first > 0 {
            let (data, size, tag) = self
                .read_window(&src.url, range.start, split - 1, false)
                .await?;
            ensure!(
                size == object_bytes && validator.is_some() && validator == tag,
                "missing validator or changed ZIP between requests"
            );
            data
        } else {
            Vec::new()
        };
        if range.end > base {
            local.extend_from_slice(
                &tail[range.start.saturating_sub(base) as usize..(range.end - base) as usize],
            );
        }
        let entry = entry.to_vec();
        let data = tokio::task::spawn_blocking(move || {
            single_zip::decode_entry(&local, &entry, b".grb", MAX_EXPANDED, |_, r| {
                let data = unpack(r)?;
                artifact::validate_grib(&mut Cursor::new(&data), data.len() as u64)?;
                Ok(data)
            })
        })
        .await??;
        Ok(Payload {
            data,
            bytes,
            object_bytes,
            requests: 1 + usize::from(first > 0),
            validator,
        })
    }
}
