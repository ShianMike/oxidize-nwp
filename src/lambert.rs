use crate::geo::wrap;
use anyhow::{Result, ensure};
use std::f64::consts::FRAC_PI_4;

// Spherical Lambert conformal projection, including its polar limit.
// Differences are relative to the first grid point so false offsets cancel.
#[derive(PartialEq)]
pub(crate) struct Lambert {
    pub(crate) n: f64,
    pub(crate) k: f64,
    pub(crate) meridian: f64,
}
fn tangent(rad: f64) -> f64 {
    (FRAC_PI_4 + rad / 2.).tan()
}
impl Lambert {
    // At either pole the cone exponent is ±1. Template 3.20 specifies
    // spacing at LaD, which fixes the stereographic scale at that latitude.
    #[cfg(any(feature = "grid", feature = "netcdf"))]
    pub(crate) fn polar(radius: f64, parallel: f64, meridian: f64, flag: u8) -> Result<Self> {
        let n = if flag & 128 == 0 { 1. } else { -1. };
        ensure!(
            matches!(flag, 0 | 128)
                && radius > 0.
                && radius.is_finite()
                && (0.0..=90.).contains(&(parallel * n))
                && meridian.abs() <= 360.,
            "unsupported polar stereographic grid"
        );
        Ok(Self {
            n,
            k: n * radius * (1. + parallel.to_radians().sin().abs()),
            meridian,
        })
    }
    pub(crate) fn spherical(radius: f64, p1: f64, p2: f64, meridian: f64) -> Result<Self> {
        let n = if p1 == p2 {
            p1.sin()
        } else {
            (p1.cos() / p2.cos()).ln() / (tangent(p2) / tangent(p1)).ln()
        };
        ensure!(
            n.is_finite()
                && n != 0.
                && n.abs() <= 1.
                && radius > 0.
                && p1.abs() < std::f64::consts::FRAC_PI_2
                && p2.abs() < std::f64::consts::FRAC_PI_2,
            "unsupported Lambert projection"
        );
        Ok(Self {
            n,
            k: radius * p1.cos() * tangent(p1).powf(n) / n,
            meridian,
        })
    }
    pub(crate) fn xy(&self, lat: f64, lon: f64) -> (f64, f64) {
        let theta = self.n * wrap(lon - self.meridian).to_radians();
        let rho = self.k / tangent(lat.to_radians()).powf(self.n);
        (rho * theta.sin(), -rho * theta.cos())
    }
    pub(crate) fn ll(&self, x: f64, y: f64) -> (f64, f64) {
        // Southern cones have a negative signed radius. Reverse both
        // components before recovering the angle to avoid a half-turn.
        let sign = self.n.signum();
        let lat = 2. * ((self.k.abs() / x.hypot(y)).powf(1. / self.n).atan() - FRAC_PI_4);
        (
            lat.to_degrees(),
            wrap(self.meridian + ((sign * x).atan2(-sign * y) / self.n).to_degrees()),
        )
    }
}
