//! Coordinate transforms for grids described by OM v3 forecast metadata.
//! Only recognized spherical projections are accepted. In each case false
//! offsets and common length scales cancel using the published corner cells.
use crate::{
    geo::{gaussian_latitude, wrap},
    grid::Lambert,
};
use anyhow::{Context, Result, bail, ensure};

type Location = (usize, usize, f64, f64);

enum Projection {
    Conic(Lambert),
    Azimuthal { origin: f64, meridian: f64 },
    Rotated { pole: f64, meridian: f64 },
}

impl Projection {
    fn parse(wkt: &str) -> Result<Self> {
        let parameter = |key: &str| -> Result<f64> {
            let tag = format!("PARAMETER[\"{key}\",");
            let value = wkt
                .split_once(&tag)
                .and_then(|(_, s)| s.split_once(']'))
                .with_context(|| format!("missing projection parameter {key}"))?
                .0
                .trim()
                .parse::<f64>()?;
            ensure!(value.is_finite(), "invalid projection parameter {key}");
            Ok(value)
        };
        ensure!(
            wkt.contains("ELLIPSOID[\"Sphere\","),
            "expected a spherical grid, use --row and --column instead"
        );
        if wkt.contains("METHOD[\"Lambert Conic Conformal (2SP)\"]") {
            Ok(Self::Conic(Lambert::spherical(
                1.,
                parameter("Latitude of 1st standard parallel")?.to_radians(),
                parameter("Latitude of 2nd standard parallel")?.to_radians(),
                parameter("Longitude of false origin")?,
            )?))
        } else if wkt.contains("METHOD[\"Lambert Azimuthal Equal-Area\"]") {
            Ok(Self::Azimuthal {
                origin: parameter("Latitude of natural origin")?.to_radians(),
                meridian: parameter("Longitude of natural origin")?,
            })
        } else if wkt.contains("METHOD[\"PROJ ob_tran o_proj=longlat\"]")
            && parameter("o_lon_p")? == 0.
        {
            Ok(Self::Rotated {
                pole: parameter("o_lat_p")?.to_radians(),
                meridian: parameter("lon_0")?,
            })
        } else {
            bail!("unrecognized projection, use --row and --column")
        }
    }
    fn forward(&self, lat: f64, lon: f64) -> (f64, f64) {
        let (s, c) = lat.to_radians().sin_cos();
        match self {
            Self::Conic(p) => p.xy(lat, lon),
            Self::Azimuthal { origin, meridian } => {
                let (u, v) = origin.sin_cos();
                let (a, b) = wrap(lon - meridian).to_radians().sin_cos();
                let k = (2. / (1. + s * u + c * v * b)).sqrt();
                (k * c * a, k * (v * s - u * c * b))
            }
            Self::Rotated { pole, meridian } => crate::geo::rotate(*pole, *meridian, lat, lon),
        }
    }
    fn inverse(&self, x: f64, y: f64) -> (f64, f64) {
        match self {
            Self::Conic(p) => p.ll(x, y),
            Self::Azimuthal { origin, meridian } => {
                let r = x.hypot(y);
                if r == 0. {
                    return (origin.to_degrees(), wrap(*meridian));
                }
                let (s, c) = (2. * (r * 0.5).asin()).sin_cos();
                let (u, v) = origin.sin_cos();
                let lat = (c * u + y * s * v / r).clamp(-1., 1.).asin();
                let lon = (x * s).atan2(r * v * c - y * u * s);
                (lat.to_degrees(), wrap(meridian + lon.to_degrees()))
            }
            Self::Rotated { pole, meridian } => crate::geo::unrotate(*pole, *meridian, x, y),
        }
    }
}

/// Native coordinate limits in the IMGW COSMO 2k8 GRIB1 grid definition.
pub(super) fn cosmo_pl(lat: f64, lon: f64) -> bool {
    let p = Projection::Rotated {
        pole: 40f64.to_radians(),
        meridian: 10.,
    };
    let (x, y) = p.forward(lat, lon);
    (0.650..=10.125).contains(&x.to_degrees()) && (-2.4..=7.7).contains(&y.to_degrees())
}

/// Use the rectangle between opposite corner cell centres in grid space.
pub(super) fn contains(wkt: &str, bounds: [f64; 4], lat: f64, lon: f64) -> Result<bool> {
    let p = Projection::parse(wkt)?;
    let [s, w, n, e] = bounds;
    let (x0, y0) = p.forward(s, w);
    let (x1, y1) = p.forward(n, e);
    let (x, y) = p.forward(lat, lon);
    Ok((x0.min(x1)..=x0.max(x1)).contains(&x) && (y0.min(y1)..=y0.max(y1)).contains(&y))
}

pub(super) fn projected(
    wkt: &str,
    bounds: [f64; 4],
    rows: usize,
    cols: usize,
    lat: f64,
    lon: f64,
) -> Result<Location> {
    let p = Projection::parse(wkt)?;
    let [south, west, north, east] = bounds;
    let (x0, y0) = p.forward(south, west);
    let (x1, y1) = p.forward(north, east);
    let (x, y) = p.forward(lat, lon);
    let axis = |x: f64, a: f64, b: f64, n: usize| -> Result<(usize, f64)> {
        let d = (b - a) / (n - 1) as f64;
        let coordinate = (x - a) / d;
        ensure!(
            d.is_finite() && (-0.5..=n as f64 - 0.5).contains(&coordinate),
            "point outside projected grid"
        );
        let idx = (coordinate.round() as usize).min(n - 1);
        Ok((idx, a + d * idx as f64))
    };
    let (col, x) = axis(x, x0, x1, cols)?;
    let (row, y) = axis(y, y0, y1, rows)?;
    let (lat, lon) = p.inverse(x, y);
    ensure!(
        lat.is_finite() && lon.is_finite(),
        "invalid cell coordinates"
    );
    Ok((row, col, lat, lon))
}

// Gaussian row latitudes are the roots of P_2N(sin(latitude)). Only evaluate
// the handful of rows near the requested point, avoiding global axis arrays.
fn distance(lat: f64, lon: f64, y: f64, x: f64) -> f64 {
    ((lat - y).to_radians() / 2.).sin().powi(2)
        + lat.to_radians().cos()
            * y.to_radians().cos()
            * ((lon - x).to_radians() / 2.).sin().powi(2)
}

// Longitude counts on rows 68..=203 (one-based), grouped by run length.
// Source: ECMWF's standard N320 grid table, https://confluence.ecmwf.int/display/UDOC/N320
const N320_EUROPE: &[(usize, usize)] = &[
    (450, 3),
    (480, 5),
    (486, 1),
    (500, 3),
    (512, 2),
    (540, 5),
    (576, 6),
    (600, 4),
    (640, 7),
    (648, 2),
    (675, 4),
    (720, 9),
    (729, 1),
    (750, 4),
    (768, 4),
    (800, 6),
    (810, 2),
    (864, 11),
    (900, 8),
    (960, 14),
    (972, 2),
    (1000, 8),
    (1024, 6),
    (1080, 14),
    (1125, 5),
];

// These area subsets are flattened north to south. Each row includes all
// cell centres between 11 W and 37 E, ordered west to east across Greenwich.
pub(super) fn europe(wkt: &str, size: usize, lat: f64, lon: f64) -> Result<Location> {
    let (n, first, last) = match size {
        157257 if wkt.contains("O1280 Area (ECMWF)") => (1280usize, 270usize, 810usize),
        14747 if wkt.contains("N320 Area (ECMWF)") => (320, 67, 202),
        _ => bail!("unrecognized reduced grid area, use --row 0 and --column"),
    };
    let lon = wrap(lon);
    ensure!(
        (33.0..=71.0).contains(&lat) && (-11.0..=37.0).contains(&lon),
        "point outside European reduced grid"
    );
    let approx = ((90. - lat) * (2. * n as f64 + 0.5) / 180. - 0.75).round() as usize;
    let mut widths = N320_EUROPE
        .iter()
        .flat_map(|&(width, count)| std::iter::repeat_n(width, count));
    let mut best = None;
    let mut smallest = f64::INFINITY;
    let mut offset = 0;
    for i in first..=last {
        let width = if n == 320 {
            widths.next().context("missing N320 row")?
        } else {
            20 + i * 4
        };
        let west = (11 * width / 360) as i32;
        let east = (37 * width / 360) as i32;
        if i.abs_diff(approx) <= 2 {
            let y = gaussian_latitude(n, i);
            let k = ((lon * width as f64 / 360.).round() as i32).clamp(-west, east);
            let x = k as f64 * 360. / width as f64;
            let d = distance(lat, lon, y, x);
            if d < smallest {
                smallest = d;
                best = Some((0, offset + (west + k) as usize, y, x));
            }
        }
        offset += (west + east + 1) as usize;
    }
    ensure!(offset == size, "regional grid length mismatch");
    best.context("no matching regional Gaussian cell")
}

pub(super) fn octahedral(size: usize, lat: f64, lon: f64) -> Result<Location> {
    let n = match size {
        6_599_680 => 1280usize,
        421_120 => 320,
        _ => bail!("regional or unsupported reduced grid, use --row 0 and --column"),
    };
    let row = ((90. - lat) * (2. * n as f64 + 0.5) / 180. - 0.75).round() as usize;
    let mut best = None;
    let mut smallest = f64::INFINITY;
    for i in row.saturating_sub(2)..=(2 * n - 1).min(row + 2) {
        let y = gaussian_latitude(n, i);
        let j = i.min(2 * n - i - 1);
        let count = 20 + 4 * j;
        let preceding = j * (18 + 2 * j);
        let offset = if i < n {
            preceding
        } else {
            size - preceding - count
        };
        let k = (lon.rem_euclid(360.) * count as f64 / 360.).round() as usize % count;
        let x = wrap(k as f64 * 360. / count as f64);
        let d = distance(lat, lon, y, x);
        if d < smallest {
            best = Some((0, offset + k, y, x));
            smallest = d;
        }
    }
    best.context("no matching Gaussian cell")
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn european_ensembles_match_exhaustive_gaussian_search() {
        let o = "Reduced Gaussian Grid O1280 Area (ECMWF)";
        let n = "Reduced Gaussian Grid N320 Area (ECMWF)";
        for (lat, lon, a, b) in [
            (51.5, -0.1, 5947, 61083),
            (48.85, 2.35, 7104, 72665),
            (43.3, -5.5, 9453, 99121),
            (69.99, 31.3, 236, 2237),
            (33.1, 36.9, 14746, 156821),
        ] {
            assert_eq!(europe(n, 14747, lat, lon).unwrap().1, a);
            assert_eq!(europe(o, 157257, lat, lon).unwrap().1, b);
        }
        assert_eq!(europe(o, 157257, 51.5, 359.9).unwrap().1, 61083);
        assert!(europe(o, 157257, 21., 120.).is_err());
        assert!(europe(o, 14747, 51.5, 0.).is_err());
    }
    #[test]
    fn gaussian_roots_and_flattened_index() {
        for (n, lat, lon, index, actual) in [
            (6_599_680, 14.6, 120.98, 2319112, 14.5869944433),
            (421_120, -34.6, 181., 340360, -34.7072478614),
            (421_120, 89., 1., 72, 88.9451911183),
        ] {
            let (_, c, y, _) = octahedral(n, lat, lon).unwrap();
            assert_eq!(c, index);
            assert!((y - actual).abs() < 1e-7);
        }
        assert!(octahedral(14747, 50., 5.).is_err());
    }
    #[test]
    fn rotated_grid_can_have_descending_axes() {
        let wkt = r#"ELLIPSOID["Sphere",6371229.0,0.0] METHOD["PROJ ob_tran o_proj=longlat"] PARAMETER["o_lon_p",0] PARAMETER["o_lat_p",-43.0] PARAMETER["lon_0",190.0]"#;
        let (r, c, y, x) = projected(
            wkt,
            [42.57854, 1.2333984, 49.786846, 16.846222],
            705,
            1089,
            47.,
            8.,
        )
        .unwrap();
        assert_eq!((r, c), (408, 510));
        assert!((y - 47.002688).abs() < 1e-6 && (x - 8.005546).abs() < 1e-6);
    }
    #[test]
    fn uk_lambert_azimuthal() {
        let wkt = r#"ELLIPSOID["Sphere",6371229.0,0.0] METHOD["Lambert Azimuthal Equal-Area"] PARAMETER["Latitude of natural origin",54.9] PARAMETER["Longitude of natural origin",-2.5]"#;
        let (r, c, y, x) = projected(
            wkt,
            [44.508755, -17.152863, 61.92511, 15.352753],
            970,
            1042,
            51.5,
            -0.1,
        )
        .unwrap();
        assert_eq!((r, c), (330, 662));
        assert!((y - 51.492882).abs() < 1e-6 && (x + 0.102871).abs() < 1e-6);
    }
}
