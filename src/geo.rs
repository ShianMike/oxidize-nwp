//! Coordinate lookup shared by the GRIB and NetCDF readers.
use anyhow::{Context, Result, ensure};

#[cfg(any(feature = "grid", feature = "zarr"))]
pub(crate) fn gaussian_latitude(n: usize, row: usize) -> f64 {
    let order = n * 2;
    let degree = order as f64;
    let mut x = (std::f64::consts::PI * (row as f64 + 0.75) / (degree + 0.5)).cos();
    for _ in 0..6 {
        let (mut prev, mut cur) = (1., x);
        for k in 2..=order {
            let k = k as f64;
            (prev, cur) = (cur, ((2. * k - 1.) * x * cur - (k - 1.) * prev) / k);
        }
        let correction = cur * (1. - x * x) / (degree * (prev - x * cur));
        x -= correction;
        if correction.abs() < 1e-15 {
            break;
        }
    }
    x.asin().to_degrees()
}

pub(crate) fn wrap(lon: f64) -> f64 {
    (lon + 180.).rem_euclid(360.) - 180.
}

pub(crate) fn nearest(axis: &[f64], target: f64, circular: bool) -> Result<usize> {
    ensure!(
        axis.iter().all(|x| x.is_finite()),
        "invalid grid coordinate"
    );
    let dist = |a: f64| {
        if circular {
            wrap(a - target).abs()
        } else {
            (a - target).abs()
        }
    };
    let (idx, &x) = axis
        .iter()
        .enumerate()
        .min_by(|(_, a), (_, b)| dist(**a).total_cmp(&dist(**b)))
        .context("empty grid")?;
    finish(axis, idx, dist(x), circular)
}

fn finish(axis: &[f64], idx: usize, distance: f64, circular: bool) -> Result<usize> {
    let x = axis[idx];
    let step = if axis.len() > 1 {
        let neighbor = axis[if idx + 1 == axis.len() {
            idx - 1
        } else {
            idx + 1
        }];
        if circular {
            wrap(neighbor - x).abs()
        } else {
            (neighbor - x).abs()
        }
    } else {
        0.
    };
    ensure!(distance <= step * 0.5 + 1e-6, "point outside model domain");
    Ok(idx)
}

/// Reuse the order check for every site. Preserve the scan for axes with
/// duplicate coordinates, internal seam crossings or non-finite values.
#[cfg(any(feature = "netcdf", feature = "zarr"))]
pub(crate) struct Lookup<'a> {
    axis: &'a [f64],
    circular: bool,
    ascending: Option<bool>,
}

#[cfg(any(feature = "netcdf", feature = "zarr"))]
impl<'a> Lookup<'a> {
    pub(crate) fn new(axis: &'a [f64], circular: bool) -> Self {
        let ascending = if axis.len() >= 2
            && axis.iter().all(|x| x.is_finite())
            && (!circular || (axis[axis.len() - 1] - axis[0]).abs() <= 360.)
        {
            let up = axis[1] > axis[0];
            axis.windows(2)
                .all(|a| if up { a[1] > a[0] } else { a[1] < a[0] })
                .then_some(up)
        } else {
            None
        };
        Self {
            axis,
            circular,
            ascending,
        }
    }

    pub(crate) fn find(&self, target: f64) -> Result<usize> {
        let a = self.axis;
        let Some(up) = self.ascending else {
            return nearest(a, target, self.circular);
        };
        let last = a.len() - 1;
        let search = if self.circular {
            let lo = a[0].min(a[last]);
            lo + (target - lo).rem_euclid(360.)
        } else {
            target
        };
        let i = a.partition_point(|&v| if up { v < search } else { v > search });
        // The seam may make the opposite endpoint closer. For a tie
        // choose the earlier original index, including on descending axes.
        let distance = |j: usize| {
            let delta = a[j] - target;
            if self.circular {
                wrap(delta).abs()
            } else {
                delta.abs()
            }
        };
        let mut best = i.saturating_sub(1);
        for candidate in [i.min(last), 0, last] {
            let d = distance(candidate);
            if d < distance(best) || (d == distance(best) && candidate < best) {
                best = candidate;
            }
        }
        finish(a, best, distance(best), self.circular)
    }
}

#[cfg(all(test, feature = "netcdf"))]
#[test]
fn ordered_lookup_preserves_scan_with_ties_wrap_and_edges() {
    for a in [
        vec![0., 90., 180., 270.],
        vec![180., 90., 0., -90., -180.],
        vec![355., 356., 357., 358., 359.],
        vec![17.2, 17.3, 17.7, 18.],
        vec![3., 3., 6.],
        vec![358., 359., 0., 1.],
        vec![4.],
        vec![],
        vec![1., f64::NAN],
    ] {
        for circular in [false, true] {
            let lookup = Lookup::new(&a, circular);
            for target in (-720..=720)
                .map(|i| i as f64 / 2.)
                .chain([17.25, 17.26, 17.5, 17.6])
            {
                assert_eq!(
                    lookup.find(target).ok(),
                    nearest(&a, target, circular).ok(),
                    "{a:?} {target}"
                );
            }
        }
    }
}

/// Spherical coordinate rotation shared by CF grid mappings and PROJ ob_tran.
/// Pole latitude in radians. The central meridian is in degrees.
#[cfg(any(feature = "grid", feature = "netcdf"))]
pub(crate) fn rotate(pole: f64, meridian: f64, lat: f64, lon: f64) -> (f64, f64) {
    let (s, c) = lat.to_radians().sin_cos();
    let (u, v) = pole.sin_cos();
    let (a, b) = wrap(lon - meridian).to_radians().sin_cos();
    (
        (c * a).atan2(u * c * b + v * s),
        (u * s - v * c * b).clamp(-1., 1.).asin(),
    )
}

#[cfg(any(feature = "grid", feature = "netcdf"))]
pub(crate) fn unrotate(pole: f64, meridian: f64, x: f64, y: f64) -> (f64, f64) {
    let (u, v) = pole.sin_cos();
    let (s, c) = y.sin_cos();
    let lat = (u * s + v * c * x.cos()).clamp(-1., 1.).asin();
    let lon = (c * x.sin()).atan2(u * c * x.cos() - v * s);
    (lat.to_degrees(), wrap(meridian + lon.to_degrees()))
}
