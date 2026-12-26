//! Diagnostics on pressure-level columns. Pressure is hPa, height is geopotential
//! metres above mean sea level, winds are m/s in the source reference frame.
use super::PressureLevel;
use anyhow::{Context, Result, ensure};
use serde::Serialize;

#[derive(Debug, Default, Serialize)]
pub struct Diagnostics {
    pub dewpoint_c: Option<f64>,
    /// Saturation over liquid water minus actual vapour pressure. Negative at supersaturation.
    pub vapor_pressure_deficit_hpa: Option<f64>,
    pub potential_temperature_k: Option<f64>,
    pub equivalent_potential_temperature_k: Option<f64>,
    pub virtual_temperature_k: Option<f64>,
    pub mixing_ratio_g_kg: Option<f64>,
    pub lcl_temperature_c: Option<f64>,
    pub lcl_pressure_hpa: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct BulkShear {
    pub bottom_hpa: f64,
    pub top_hpa: f64,
    pub delta_u_ms: f64,
    pub delta_v_ms: f64,
    pub magnitude_ms: f64,
}

const KAPPA: f64 = 2. / 7.;
const EPSILON: f64 = 0.622;

impl PressureLevel {
    /// Bolton (1980), liquid water approximation. Prefer specific humidity
    /// to RH to avoid relying on the provider's ice saturation convention.
    /// Fall back to isobaric dewpoint when neither supplies vapour pressure.
    pub fn diagnostics(&self) -> Diagnostics {
        let mut out = Diagnostics::default();
        let p = self.pressure_hpa;
        if !(0.001..=1200.).contains(&p) {
            return out;
        }
        let tk = self
            .temperature_c
            .filter(|x| (-150.0..=100.).contains(x))
            .map(|x| x + 273.15);
        out.potential_temperature_k = tk.map(|t| t * (1000. / p).powf(KAPPA));
        let q = self
            .specific_humidity_g_kg
            .filter(|v| (0.0..1000.).contains(v))
            .map(|v| v / 1000.);
        let saturation_at = |t: f64| 6.112 * (17.67 * t / (t + 243.5)).exp();
        let saturation = tk.map(|k| saturation_at(k - 273.15));
        let vapor = q
            .map(|q| p * q / (EPSILON + (1. - EPSILON) * q))
            .or_else(|| {
                let rh = self
                    .relative_humidity_percent
                    .filter(|x| (0.0..=200.).contains(x))?;
                Some(saturation? * (rh / 100.))
            })
            .or_else(|| {
                self.dewpoint_c
                    .filter(|td| (-150.0..=100.).contains(td))
                    .map(saturation_at)
            });
        let Some(e) = vapor.filter(|v| (0.0..p).contains(v)) else {
            return out;
        };
        out.vapor_pressure_deficit_hpa = saturation.map(|s| s - e);
        let r = EPSILON * e / (p - e);
        out.mixing_ratio_g_kg = Some(r * 1000.);
        out.virtual_temperature_k = tk.map(|t| t * (1. + r / EPSILON) / (1. + r));
        if e == 0. {
            out.equivalent_potential_temperature_k = out.potential_temperature_k;
            return out;
        }
        let ln = (e / 6.112).ln();
        let td = 243.5 * ln / (17.67 - ln);
        out.dewpoint_c = Some(td);
        let Some(t) = tk else { return out };
        let td = td + 273.15;
        let tl = 56. + 1. / (1. / (td - 56.) + (t / td).ln() / 800.);
        let theta_l = t * (1000. / (p - e)).powf(KAPPA) * (t / tl).powf(0.28 * r);
        let theta_e = theta_l * ((3036. / tl - 1.78) * r * (1. + 0.448 * r)).exp();
        out.lcl_temperature_c = Some(tl - 273.15);
        out.lcl_pressure_hpa = Some(p * (tl / t).powf(1. / KAPPA));
        out.equivalent_potential_temperature_k = theta_e.is_finite().then_some(theta_e);
        out
    }
}

/// A checked column of simultaneous measurements ordered from high to low pressure.
/// Supply the actual pressure at each model level, including for hybrid coordinates.
pub struct Column<'a>(&'a [PressureLevel]);

impl<'a> Column<'a> {
    pub fn new(rows: &'a [PressureLevel]) -> Result<Self> {
        ensure!(
            !rows.is_empty()
                && rows
                    .iter()
                    .all(|l| l.pressure_hpa > 0. && l.pressure_hpa.is_finite())
                && rows
                    .windows(2)
                    .all(|w| w[0].pressure_hpa > w[1].pressure_hpa),
            "need unique positive pressures in descending order"
        );
        Ok(Self(rows))
    }
    /// Interpolate linearly in ln(p), retaining missing values at either endpoint.
    pub fn pressure(&self, hpa: f64) -> Result<PressureLevel> {
        ensure!(hpa.is_finite() && hpa > 0., "invalid pressure");
        let i = self.0.partition_point(|r| r.pressure_hpa > hpa);
        let b = self.0.get(i).context("pressure above column top")?;
        if b.pressure_hpa == hpa {
            return Ok(b.clone());
        }
        ensure!(i > 0, "pressure below column base");
        let a = &self.0[i - 1];
        let fraction = (hpa / a.pressure_hpa).ln() / (b.pressure_hpa / a.pressure_hpa).ln();
        Ok(between(a, b, hpa, fraction))
    }
    /// Linear in geopotential height, logarithmic in pressure. Never crosses
    /// an unknown height or extrapolates outside the observed column.
    pub fn height(&self, gpm: f64) -> Result<PressureLevel> {
        ensure!(gpm.is_finite(), "invalid height");
        let mut previous = None;
        let mut result = None;
        for (i, l) in self.0.iter().enumerate() {
            let Some(z) = l.height_gpm else {
                continue;
            };
            ensure!(
                z.is_finite() && previous.is_none_or(|(_, h)| z > h),
                "heights must increase"
            );
            if z == gpm {
                result = Some(l.clone());
            }
            if let Some((j, h)) = previous
                && j + 1 == i
                && h < gpm
                && gpm < z
            {
                let a: &PressureLevel = &self.0[j];
                let fraction = (gpm - h) / (z - h);
                let p = a.pressure_hpa * (l.pressure_hpa / a.pressure_hpa).powf(fraction);
                let mut row = between(a, l, p, fraction);
                row.height_gpm = Some(gpm);
                result = Some(row);
            }
            previous = Some((i, z));
        }
        result.context("height outside column or missing adjacent height")
    }

    /// K index in Celsius. Interpolate input fields in log pressure first.
    /// Return None if the column cannot supply every required quantity.
    pub fn k_index_c(&self) -> Option<f64> {
        let temperature =
            |l: &PressureLevel| l.temperature_c.filter(|t| (-150.0..=100.).contains(t));
        let low = self.pressure(850.).ok()?;
        let mid = self.pressure(700.).ok()?;
        let high = self.pressure(500.).ok()?;
        Some(
            temperature(&low)? - temperature(&high)? + low.diagnostics().dewpoint_c?
                - (temperature(&mid)? - mid.diagnostics().dewpoint_c?),
        )
    }

    pub fn shear(&self, bottom: f64, top: f64) -> Result<BulkShear> {
        ensure!(bottom > top, "specify bottom then top pressure in hPa");
        let a = self.pressure(bottom)?;
        let b = self.pressure(top)?;
        let (u, v) = b
            .u_ms
            .zip(b.v_ms)
            .zip(a.u_ms.zip(a.v_ms))
            .map(|((u, v), (x, y))| (u - x, v - y))
            .context("missing wind component")?;
        Ok(BulkShear {
            bottom_hpa: bottom,
            top_hpa: top,
            delta_u_ms: u,
            delta_v_ms: v,
            magnitude_ms: u.hypot(v),
        })
    }
}

fn between(a: &PressureLevel, b: &PressureLevel, pressure_hpa: f64, f: f64) -> PressureLevel {
    let mix = |x: Option<f64>, y: Option<f64>| x.zip(y).map(|(x, y)| x + (y - x) * f);
    let u_ms = mix(a.u_ms, b.u_ms);
    let v_ms = mix(a.v_ms, b.v_ms);
    PressureLevel {
        pressure_hpa,
        height_gpm: mix(a.height_gpm, b.height_gpm),
        temperature_c: mix(a.temperature_c, b.temperature_c),
        dewpoint_c: mix(a.dewpoint_c, b.dewpoint_c),
        relative_humidity_percent: mix(a.relative_humidity_percent, b.relative_humidity_percent),
        specific_humidity_g_kg: mix(a.specific_humidity_g_kg, b.specific_humidity_g_kg),
        u_ms,
        v_ms,
        wind_speed_ms: u_ms.zip(v_ms).map(|(u, v)| u.hypot(v)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn warm_parcel_and_missing_humidity() {
        let mut l = PressureLevel {
            pressure_hpa: 850.,
            temperature_c: Some(20.),
            ..Default::default()
        };
        let d = l.diagnostics();
        assert!(d.dewpoint_c.is_none() && d.equivalent_potential_temperature_k.is_none());
        assert!((d.potential_temperature_k.unwrap() - 307.0831).abs() < 0.001);
        l.dewpoint_c = Some(5.);
        l.relative_humidity_percent = Some(50.);
        let d = l.diagnostics();
        // MetPy reference with a different saturation vapour pressure fit.
        assert!((d.dewpoint_c.unwrap() - 9.256).abs() < 0.03);
        assert!((d.equivalent_potential_temperature_k.unwrap() - 333.595).abs() < 0.1);
        assert!((d.lcl_pressure_hpa.unwrap() - 724.05).abs() < 1.);
        l.specific_humidity_g_kg = Some(0.);
        assert_eq!(l.diagnostics().mixing_ratio_g_kg, Some(0.));
        assert!(l.diagnostics().dewpoint_c.is_none());
    }
    #[test]
    fn deficit_and_k_index_preserve_missing_data() {
        let mut rows = [(850., 20.), (700., 10.), (500., -10.)].map(|(p, t)| PressureLevel {
            pressure_hpa: p,
            temperature_c: Some(t),
            relative_humidity_percent: (p != 500.).then_some(100.),
            ..Default::default()
        });
        let k = |rows: &[PressureLevel]| Column::new(rows).unwrap().k_index_c();
        assert!((k(&rows).unwrap() - 50.).abs() < 1e-8);
        assert_eq!(k(&rows[1..]), None);
        assert_eq!(rows[0].diagnostics().vapor_pressure_deficit_hpa, Some(0.));
        rows[0].relative_humidity_percent = Some(110.);
        assert!(rows[0].diagnostics().vapor_pressure_deficit_hpa.unwrap() < 0.);
        rows[0].specific_humidity_g_kg = Some(0.);
        assert!((rows[0].diagnostics().vapor_pressure_deficit_hpa.unwrap() - 23.369).abs() < 0.01);
        assert_eq!(k(&rows), None);
        rows[0].temperature_c = None;
        assert_eq!(rows[0].diagnostics().vapor_pressure_deficit_hpa, None);
    }
    #[test]
    fn interpolation_and_shear() {
        let a = PressureLevel {
            pressure_hpa: 1000.,
            height_gpm: Some(120.),
            u_ms: Some(-3.),
            v_ms: Some(4.),
            temperature_c: Some(22.),
            ..Default::default()
        };
        let b = PressureLevel {
            pressure_hpa: 500.,
            height_gpm: Some(5520.),
            u_ms: Some(3.),
            v_ms: Some(-4.),
            ..Default::default()
        };
        let rows = [a, b];
        let c = Column::new(&rows).unwrap();
        let p = 500000f64.sqrt();
        let mid = c.pressure(p).unwrap();
        assert!(mid.temperature_c.is_none());
        assert!(mid.wind_speed_ms.unwrap() < 1e-10);
        assert!((c.height(2820.).unwrap().pressure_hpa - p).abs() < 1e-8);
        assert_eq!(c.shear(1000., 500.).unwrap().magnitude_ms, 10.);
        assert!(c.shear(500., 1000.).is_err());
        assert!(c.height(50.).is_err() && c.pressure(400.).is_err());
        assert!(Column::new(&[rows[0].clone(), rows[0].clone()]).is_err());
    }
}
