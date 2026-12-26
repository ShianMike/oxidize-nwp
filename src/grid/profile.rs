use super::{coordinates, locate, metadata, open, projected1, read_value};
use anyhow::{Context, Result, ensure};
use grib_reader::ProductDefinitionTemplate;
use serde::Serialize;
use std::{collections::HashSet, path::Path};

/// One column of instantaneous GRIB fields, ordered by decreasing pressure.
/// Wind components keep the grid's original reference frame.
#[derive(Debug, Serialize)]
pub struct Profile {
    pub latitude: f64,
    pub longitude: f64,
    pub reference_time: String,
    pub valid_time: String,
    pub perturbation_number: Option<u8>,
    pub levels: Vec<PressureLevel>,
}

#[derive(Debug, Clone, Default, Serialize, serde::Deserialize)]
pub struct PressureLevel {
    pub pressure_hpa: f64,
    pub height_gpm: Option<f64>,
    pub temperature_c: Option<f64>,
    /// Direct pressure-level DPT, when supplied by the producer.
    pub dewpoint_c: Option<f64>,
    pub relative_humidity_percent: Option<f64>,
    pub specific_humidity_g_kg: Option<f64>,
    pub u_ms: Option<f64>,
    pub v_ms: Option<f64>,
    pub wind_speed_ms: Option<f64>,
}

impl PressureLevel {
    fn set(&mut self, variable: &str, value: Option<f32>) {
        let value = value.map(f64::from);
        match variable {
            "HGT" => self.height_gpm = value,
            "TMP" => self.temperature_c = value.map(|k| k - 273.15),
            "DPT" => self.dewpoint_c = value.map(|k| k - 273.15),
            "RH" => self.relative_humidity_percent = value,
            "SPFH" => self.specific_humidity_g_kg = value.map(|q| q * 1000.),
            "UGRD" => self.u_ms = value,
            "VGRD" => self.v_ms = value,
            _ => unreachable!(),
        }
        self.wind_speed_ms = self.u_ms.zip(self.v_ms).map(|(u, v)| u.hypot(v));
    }
}

/// Read a single pressure column. Skips surface, layer, derived and time-averaged
/// products before decoding. A mixture of runs, members or grids is an error.
pub fn profile(path: impl AsRef<Path>, lat: f64, lon: f64) -> Result<Profile> {
    from_file(&open(path.as_ref())?, lat, lon)
}

pub(super) fn from_file(file: &grib_reader::GribFile, lat: f64, lon: f64) -> Result<Profile> {
    from_files(&[file], lat, lon)
}

/// Join complementary local GRIB streams. Identity and duplicate checks span both files.
pub fn profile_pair(
    a: impl AsRef<Path>,
    b: impl AsRef<Path>,
    lat: f64,
    lon: f64,
) -> Result<Profile> {
    from_files(&[&open(a.as_ref())?, &open(b.as_ref())?], lat, lon)
}

pub(super) fn from_files(files: &[&grib_reader::GribFile], lat: f64, lon: f64) -> Result<Profile> {
    coordinates(lat, lon)?;
    let mut identity = None;
    let mut point = None;
    let mut seen = HashSet::new();
    let mut levels: Vec<PressureLevel> = Vec::new();
    for msg in files.iter().flat_map(|file| file.messages()) {
        let (process, member, legacy) = if let Some(product) = msg.product_definition() {
            let (base, member) = match &product.template {
                ProductDefinitionTemplate::AnalysisOrForecast(p) => (p, None),
                ProductDefinitionTemplate::IndividualEnsembleForecast(p) => (
                    &p.base,
                    Some((p.type_of_ensemble_forecast, p.perturbation_number)),
                ),
                _ => continue,
            };
            if base.second_surface.is_some()
                || base
                    .first_surface
                    .as_ref()
                    .is_none_or(|s| s.surface_type != 100)
            {
                continue;
            }
            (base.generating_process_identifier, member, None)
        } else if let Some(p) = msg.grib1_product_definition() {
            // WMO GRIB1 tables 3 and 5. Extended local product sections can
            // contain ensemble IDs that are not exposed by the reader.
            if p.level_type != 100
                || !matches!(p.time_range_indicator, 0 | 1 | 10)
                || !matches!(p.table_version, 1..=3)
                || grib_reader::grib1::parse_message_sections(msg.raw_bytes())?
                    .pds
                    .length
                    != 28
            {
                continue;
            }
            // Retain the complete GDS, including wind orientation and origin.
            (
                p.generating_process_id,
                None,
                Some((p.table_version, projected1::grid(&msg)?.to_vec())),
            )
        } else {
            continue;
        };
        let m = metadata(&msg);
        if !matches!(
            m.variable.as_str(),
            "HGT" | "TMP" | "DPT" | "RH" | "SPFH" | "UGRD" | "VGRD"
        ) {
            continue;
        }
        let pressure = m
            .level
            .filter(|x| x.is_finite() && *x > 0.)
            .context("invalid pressure level")?;
        let hpa = if m.edition == 1 {
            pressure
        } else {
            pressure / 100.
        };
        let key = (
            m.reference_time,
            m.valid_time.context("unknown valid time")?,
            member,
            msg.center_id(),
            msg.subcenter_id(),
            process,
            msg.grid_definition().clone(),
            legacy,
        );
        if let Some(first) = &identity {
            ensure!(
                first == &key,
                "mixed times, grids, producers or ensemble members, select one profile"
            );
        } else {
            identity = Some(key);
            point = Some(locate(&msg, lat, lon)?);
        }
        ensure!(
            seen.insert((hpa.to_bits(), m.variable.clone())),
            "duplicate {} at {} hPa",
            m.variable,
            hpa
        );
        let (column, row, _, _) = point.context("missing grid point")?;
        let idx = levels.partition_point(|level| level.pressure_hpa > hpa);
        if levels
            .get(idx)
            .is_none_or(|level| level.pressure_hpa != hpa)
        {
            levels.insert(
                idx,
                PressureLevel {
                    pressure_hpa: hpa,
                    ..Default::default()
                },
            );
        }
        levels[idx].set(&m.variable, read_value(&msg, column, row)?);
    }
    let (reference_time, valid_time, member, ..) =
        identity.context("no supported instantaneous GRIB pressure fields")?;
    let (_, _, latitude, longitude) = point.context("missing grid point")?;
    Ok(Profile {
        latitude,
        longitude,
        reference_time,
        valid_time,
        perturbation_number: member.map(|(_, n)| n),
        levels,
    })
}

#[test]
fn converts_units_and_preserves_missing_components() {
    let mut level = PressureLevel::default();
    level.set("TMP", Some(300.));
    level.set("SPFH", Some(0.01));
    level.set("RH", None);
    level.set("VGRD", Some(-3.));
    assert_eq!(level.wind_speed_ms, None);
    assert_eq!(level.relative_humidity_percent, None);
    assert!((level.temperature_c.unwrap() - 26.85).abs() < 1e-5);
    assert!((level.specific_humidity_g_kg.unwrap() - 10.).abs() < 1e-5);
    level.set("UGRD", Some(4.));
    assert_eq!(level.wind_speed_ms, Some(5.));
}
