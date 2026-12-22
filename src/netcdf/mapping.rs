//! CF mapping plus 1D native axes. Avoid decompressing entire auxiliary
//! coordinate grids when sampling a structured rotated or projected data file.
use super::*;
use crate::lambert::Lambert;

// EPSG method 9829. Reduce either hemisphere to the north-polar
// equations. Preserve the provider's false offsets in native axis units.
struct Polar {
    sign: f64,
    meridian: f64,
    eccentricity: f64,
    scale: f64,
    east: f64,
    north: f64,
}

impl Polar {
    fn new(a: f64, b: f64, parallel: f64, meridian: f64, east: f64, north: f64) -> Option<Self> {
        if !(a > 0. && (0.99..1.).contains(&(b / a)) && parallel.abs() > 0. && parallel.abs() < 90.)
        {
            return None;
        }
        let eccentricity = (1. - (b / a).powi(2)).sqrt();
        let phi = parallel.abs().to_radians();
        let m = phi.cos() / (1. - (eccentricity * phi.sin()).powi(2)).sqrt();
        let scale = a * m / Self::t(phi, eccentricity);
        scale.is_finite().then_some(Self {
            sign: parallel.signum(),
            meridian,
            eccentricity,
            scale,
            east,
            north,
        })
    }

    fn correction(phi: f64, e: f64) -> f64 {
        let v = e * phi.sin();
        ((1. - v) / (1. + v)).powf(e / 2.)
    }

    fn t(phi: f64, e: f64) -> f64 {
        (std::f64::consts::FRAC_PI_4 - phi / 2.).tan() / Self::correction(phi, e)
    }

    fn project(&self, lat: f64, lon: f64) -> (f64, f64) {
        let rho = self.scale * Self::t(self.sign * lat.to_radians(), self.eccentricity);
        let (s, c) = wrap(lon - self.meridian).to_radians().sin_cos();
        (self.east + rho * s, self.north - self.sign * rho * c)
    }

    fn geographic(&self, x: f64, y: f64) -> (f64, f64) {
        let dx = x - self.east;
        let dy = self.sign * (self.north - y);
        let t = dx.hypot(dy) / self.scale;
        if t == 0. {
            return (self.sign * 90., self.meridian);
        }
        let mut phi = std::f64::consts::FRAC_PI_2 - 2. * t.atan();
        for _ in 0..10 {
            let next = std::f64::consts::FRAC_PI_2
                - 2. * (t * Self::correction(phi, self.eccentricity)).atan();
            if (next - phi).abs() < 1e-14 {
                break;
            }
            phi = next;
        }
        (
            self.sign * phi.to_degrees(),
            wrap(self.meridian + dx.atan2(dy).to_degrees()),
        )
    }
}

fn unit_scale(unit: &str, rotated: bool) -> Option<f64> {
    if rotated {
        return (unit == "degrees").then_some(1.);
    }
    match unit {
        "m" | "meter" | "metre" | "meters" | "metres" => Some(1.),
        "km" | "kilometer" | "kilometre" | "kilometers" | "kilometres" => Some(1000.),
        _ if unit.split_ascii_whitespace().eq(["100", "km"]) => Some(100_000.),
        _ => None,
    }
}

enum Mapping {
    Ellipsoid(Polar),
    Rotated {
        pole: f64,
        meridian: f64,
        offset: f64,
    },
    Projected {
        projection: Lambert,
        east: f64,
        north: f64,
    },
}

impl Mapping {
    fn read(grid: &NcVariable, metres: f64) -> Option<Self> {
        let number = |name: &str| {
            grid.attribute(name)?
                .value
                .as_f64()
                .filter(|n| n.is_finite())
        };
        let optional = |name: &str| {
            if grid.attribute(name).is_none() {
                Some(0.)
            } else {
                number(name)
            }
        };
        match attr(grid, "grid_mapping_name")?.as_str() {
            "rotated_latitude_longitude" => {
                let pole = number("grid_north_pole_latitude")?;
                let meridian = wrap(number("grid_north_pole_longitude")? + 180.);
                let offset = optional("north_pole_grid_longitude")?;
                (pole.abs() <= 90. && offset.abs() <= 360.).then_some(Self::Rotated {
                    pole: pole.to_radians(),
                    meridian,
                    offset,
                })
            }
            "lambert_conformal_conic" => {
                // The spherical implementation cannot interpret ellipsoid or
                // non-Greenwich parameters. Fall back to the auxiliary grid.
                if grid.attribute("semi_major_axis").is_some()
                    || grid.attribute("semi_minor_axis").is_some()
                    || optional("inverse_flattening")? != 0.
                    || optional("longitude_of_prime_meridian")? != 0.
                {
                    return None;
                }
                let parallels = grid.attribute("standard_parallel")?.value.as_f64_vec()?;
                Self::lambert(
                    number("earth_radius")? / metres,
                    &parallels,
                    number("latitude_of_projection_origin")?,
                    number("longitude_of_central_meridian")?,
                    optional("false_easting")?,
                    optional("false_northing")?,
                )
            }
            "polar_stereographic" => {
                let origin = number("latitude_of_projection_origin")?;
                if origin.abs() != 90. || optional("longitude_of_prime_meridian")? != 0. {
                    return None;
                }
                let meridian = wrap(number("straight_vertical_longitude_from_pole")?);
                let radius = if grid.attribute("semi_major_axis").is_some() {
                    let a = number("semi_major_axis")?;
                    let b = number("semi_minor_axis")?;
                    if grid.attribute("earth_radius").is_some() {
                        return None;
                    }
                    if grid.attribute("inverse_flattening").is_some() {
                        let inv = number("inverse_flattening")?;
                        if inv < 0.
                            || (inv == 0. && a != b)
                            || (inv > 0. && (a * (1. - 1. / inv) - b).abs() > 1e-3)
                        {
                            return None;
                        }
                    }
                    if a != b {
                        let parallel = number("standard_parallel")?;
                        if origin.signum() != parallel.signum()
                            || grid
                                .attribute("scale_factor_at_projection_origin")
                                .is_some()
                        {
                            return None;
                        }
                        return Polar::new(
                            a / metres,
                            b / metres,
                            parallel,
                            meridian,
                            optional("false_easting")?,
                            optional("false_northing")?,
                        )
                        .map(Self::Ellipsoid);
                    }
                    a
                } else {
                    if grid.attribute("semi_minor_axis").is_some()
                        || optional("inverse_flattening")? != 0.
                    {
                        return None;
                    }
                    number("earth_radius")?
                } / metres;
                let parallel = if let Some(p) = number("standard_parallel") {
                    p
                } else {
                    let k = number("scale_factor_at_projection_origin")?;
                    if !(0.5..=1.).contains(&k) {
                        return None;
                    }
                    (2. * k - 1.).asin().to_degrees() * origin.signum()
                };
                let projection = Lambert::polar(
                    radius,
                    parallel,
                    meridian,
                    if origin > 0. { 0 } else { 128 },
                )
                .ok()?;
                Some(Self::Projected {
                    projection,
                    east: optional("false_easting")?,
                    north: optional("false_northing")?,
                })
            }
            _ => None,
        }
    }

    fn lambert(
        radius: f64,
        parallels: &[f64],
        origin: f64,
        meridian: f64,
        east: f64,
        north: f64,
    ) -> Option<Self> {
        let (p1, p2) = match *parallels {
            [p] => (p, p),
            [p, q] => (p, q),
            _ => return None,
        };
        if !(origin.abs() <= 90. && meridian.abs() <= 360.) {
            return None;
        }
        let projection =
            Lambert::spherical(radius, p1.to_radians(), p2.to_radians(), wrap(meridian)).ok()?;
        // Lambert::xy uses the cone apex. CF measures false northing
        // from the projection origin on the central meridian.
        let north = north - projection.xy(origin, meridian).1;
        north.is_finite().then_some(Self::Projected {
            projection,
            east,
            north,
        })
    }

    fn project(&self, lat: f64, lon: f64) -> (f64, f64) {
        match self {
            Self::Ellipsoid(proj) => proj.project(lat, lon),
            Self::Rotated {
                pole,
                meridian,
                offset,
            } => {
                let (x, y) = crate::geo::rotate(*pole, *meridian, lat, lon);
                (x.to_degrees() + offset, y.to_degrees())
            }
            Self::Projected {
                projection,
                east,
                north,
            } => {
                let (x, y) = projection.xy(lat, lon);
                (x + east, y + north)
            }
        }
    }

    fn geographic(&self, x: f64, y: f64) -> (f64, f64) {
        match self {
            Self::Rotated {
                pole,
                meridian,
                offset,
            } => crate::geo::unrotate(*pole, *meridian, (x - offset).to_radians(), y.to_radians()),
            Self::Ellipsoid(proj) => proj.geographic(x, y),
            Self::Projected {
                projection,
                east,
                north,
            } => projection.ll(x - east, y - north),
        }
    }
}

pub(super) fn locate(
    nc: &NcFile,
    v: &NcVariable,
    sites: &[(f64, f64)],
) -> Result<Option<Vec<Locations>>> {
    let Some(mapping) = attr(v, "grid_mapping").and_then(|key| nc.variable(&key).ok()) else {
        return Ok(None);
    };
    let rotated =
        attr(mapping, "grid_mapping_name").as_deref() == Some("rotated_latitude_longitude");
    let (sx, sy) = if rotated {
        ("grid_longitude", "grid_latitude")
    } else {
        ("projection_x_coordinate", "projection_y_coordinate")
    };
    let find = |standard: &str| {
        let mut hits = v.dimensions.iter().filter_map(|d| {
            let coord = nc.coordinate_variable(&d.name).ok()?;
            let scale = unit_scale(&attr(coord, "units")?, rotated)?;
            (attr(coord, "standard_name").as_deref() == Some(standard)
                && (2..=1_000_000).contains(&d.size))
            .then_some((&d.name, scale))
        });
        let hit = hits.next()?;
        hits.next().is_none().then_some(hit)
    };
    let (Some((x_name, metres)), Some((y_name, y_scale))) = (find(sx), find(sy)) else {
        return Ok(None);
    };
    if metres != y_scale {
        return Ok(None);
    }
    let Some(grid) = Mapping::read(mapping, metres) else {
        return Ok(None);
    };
    let xx = nc.read_variable_unpacked_masked(x_name)?;
    let yy = nc.read_variable_unpacked_masked(y_name)?;
    let xs = xx.as_slice().context("non-contiguous x axis")?;
    let ys = yy.as_slice().context("non-contiguous y axis")?;
    let columns = Lookup::new(xs, rotated);
    let rows = Lookup::new(ys, false);
    let mut points = Vec::with_capacity(sites.len());
    for &(lat, lon) in sites {
        let (x, y) = grid.project(lat, lon);
        let col = columns
            .find(x)
            .with_context(|| format!("longitude at {lat}, {lon}"))?;
        let row = rows
            .find(y)
            .with_context(|| format!("latitude at {lat}, {lon}"))?;
        let (latitude, longitude) = grid.geographic(xs[col], ys[row]);
        crate::location::coordinates(latitude, longitude)?;
        points.push(Locations {
            axes: BTreeMap::from([
                (x_name.clone(), (col as u64, Some(xs[col]))),
                (y_name.clone(), (row as u64, Some(ys[row]))),
            ]),
            point: Some(GridPoint {
                latitude,
                longitude,
            }),
        });
    }
    Ok(Some(points))
}

#[test]
fn projection_matches_independent_grid_cells() {
    let rotated = Mapping::Rotated {
        pole: 36.08852041_f64.to_radians(),
        meridian: 65.30514196 - 180.,
        offset: 0.,
    };
    let (x, y) = rotated.project(45.4, -75.69);
    assert_eq!(((x + 13.673706) / 0.0225).round(), 1774.);
    assert_eq!(((y + 11.155001) / 0.0225).round(), 441.);
    let (lat, lon) = rotated.geographic(-13.673706 + 1774. * 0.0225, -11.155001 + 441. * 0.0225);
    assert!((lat - 45.39679).abs() < 0.00003 && (lon + 75.679565).abs() < 0.00003);
    let polar = Mapping::Projected {
        projection: Lambert::polar(6370997., 60., -73., 0).unwrap(),
        east: 118600.,
        north: 4887200.,
    };
    let (x, y) = polar.project(46.8, -71.19);
    assert_eq!(((x / 100.).round(), (y / 100.).round()), (2673., 1826.));
    let (lat, lon) = polar.geographic(267300., 182600.);
    assert!((lat - 46.80014863).abs() < 1e-6 && (lon + 71.1896342).abs() < 1e-6);
}

#[test]
fn cf_lambert_matches_proj() {
    // Independent spherical PROJ reference points. The first projection is NORA3.
    for (parallels, origin, meridian, east, north, lat, lon, x, y) in [
        (
            &[66.3][..],
            66.3,
            -42.,
            0.,
            0.,
            59.91,
            10.75,
            2619707.117377,
            462698.139445,
        ),
        (
            &[66.3, 66.3],
            66.3,
            -42.,
            0.,
            0.,
            59.91,
            10.75,
            2619707.117377,
            462698.139445,
        ),
        (
            &[33., 45.],
            39.,
            -96.,
            1000.,
            -2000.,
            38.88,
            -77.03,
            1622236.983599,
            154558.759252,
        ),
        (
            &[-30., -60.],
            -35.,
            140.,
            -250.,
            370.,
            -37.,
            145.,
            432980.960883,
            -230867.607573,
        ),
    ] {
        let grid = Mapping::lambert(6371000., parallels, origin, meridian, east, north).unwrap();
        let (a, b) = grid.project(lat, lon);
        assert!((a - x).abs() < 1e-5 && (b - y).abs() < 1e-5);
        let (a, b) = grid.geographic(x, y);
        assert!((a - lat).abs() < 1e-9 && (b - lon).abs() < 1e-9);
    }
    for invalid in [
        &[][..],
        &[0.],
        &[-25., 25.],
        &[90.],
        &[21., 31., 41.],
        &[f64::NAN],
    ] {
        assert!(Mapping::lambert(6371000., invalid, 45., -90., 0., 0.).is_none());
    }
}

#[test]
fn polar_native_units_and_ellipsoid_match_proj() {
    assert_eq!(unit_scale("meter", false), Some(1.));
    assert_eq!(unit_scale("100 km", false), Some(100_000.));
    assert_eq!(unit_scale("100  km", false), Some(100_000.));
    assert_eq!(unit_scale("100 km per hour", false), None);
    assert_eq!(unit_scale("m", true), None);
    assert_eq!(unit_scale("degrees", false), None);
    // NorKyst parameters and the mirrored southern projection.
    for (sign, north) in [(1., 587400.855893785), (-1., 3102199.144106215)] {
        for size in [1., 1000.] {
            let p = Polar::new(
                6378137. / size,
                6356752.3142 / size,
                sign * 60.,
                70.,
                3369600. / size,
                1844800. / size,
            )
            .unwrap();
            let (x, y) = p.project(sign * 62., 5.);
            assert!((x * size - 673098.8336214).abs() < 1e-5 && (y * size - north).abs() < 1e-5);
            let (lat, lon) = p.geographic(x, y);
            assert!((lat - sign * 62.).abs() < 1e-9 && (lon - 5.).abs() < 1e-9);
            assert_eq!(p.geographic(p.east, p.north), (sign * 90., 70.));
        }
    }
    assert!(Polar::new(6400000., 6700000., 60., 0., 0., 0.).is_none());
}
