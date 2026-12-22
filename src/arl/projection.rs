//! Spherical CMAPF coordinates. The record specifies both a tangent latitude
//! and a reference latitude where the printed map spacing applies.
use super::Grid;
use crate::{geo::wrap, lambert::Lambert};
use anyhow::{Result, ensure};
use std::f64::consts::FRAC_PI_4;

const RADIUS_KM: f64 = 6371.2;

// Representative native headers for fixed regional products. Coverage
// includes the union of products and does not imply a run is available.
// Read the actual header when locating sites in an individual file.
pub(crate) fn covers(id: &str, lat: f64, lon: f64) -> bool {
    let inside = |width, height, projection| {
        Projection::new(&Grid {
            width,
            height,
            projection,
        })
        .is_ok_and(|map| map.nearest(lat, lon).is_ok())
    };
    match id {
        "armr-arl" => inside(
            170,
            140,
            [
                -17.02, 326.97, 0.33, 0.33, 0., 0., 0., 1., 1., -63.31, 270.7, 0.,
            ],
        ),
        "ngm-arl" => inside(
            33,
            28,
            [
                90., 0., 60., -105., 182.9, 0., 90., 13.25, 42.75, 90., 0., 0.,
            ],
        ),
        "edas-arl" => {
            inside(
                185,
                129,
                [90., 0., 35., -95., 40., 0., 25., 1., 1., 12.19, -133.46, 0.],
            ) || inside(
                79,
                55,
                [90., 0., 35., -95., 80., 0., 25., 39., 25., 35., -95., 0.],
            )
        }
        "narr-arl" => inside(
            309,
            237,
            [
                90., 0., 50., -107., 32.46, 0., 50., 1., 1., 6.98, -143.76, 0.,
            ],
        ),
        "nam-arl" => {
            inside(
                614,
                428,
                [
                    90., 0., 25., 265., 12.191, 0., 25., 1., 1., 12.19, 226.541, 0.,
                ],
            ) || inside(
                461,
                401,
                [90., 0., 52., 254., 12., 0., 52., 1., 1., 19.254, 235.41, 0.],
            ) || inside(
                387,
                276,
                [
                    90., 0., 60., 210., 11.904, 0., 90., 1., 1., 40.53, 181.429, 0.,
                ],
            ) || inside(
                321,
                225,
                [
                    90., 0., 20., 206.131, 2.5, 0., 0., 1., 1., 18.073, 198.475, 0.,
                ],
            )
        }
        "rrfs-ready" => inside(
            508,
            363,
            [
                90., 0., 38., 265., 12., 0., 38., 1., 1., 17.6486, 235.649, 0.,
            ],
        ),
        "wrf27-arl" => inside(
            216,
            174,
            [
                37.8589, -98., 25., -98., 27., 0., 37.8589, 108.5, 87.5, 37., -98., 100.,
            ],
        ),
        "mm5-arl" => inside(
            52,
            52,
            [
                90., -80., 45.69, -80., 4., 0., 45.69, 1., 1., 37.97, -78.51, 0.,
            ],
        ),
        "wrf-costex" => inside(
            432,
            372,
            [
                45.69, -108., 45.69, -108., 2., 0., 45.69, 216.5, 186.5, 39.49, -105.49, 0.,
            ],
        ),
        _ => false,
    }
}

enum Map {
    Degrees(f64, f64),
    Cone(Lambert),
    Mercator(f64, f64),
}
impl Map {
    fn xy(&self, lat: f64, lon: f64) -> (f64, f64) {
        match self {
            Self::Degrees(dy, dx) => (lon / dx, lat / dy),
            Self::Cone(l) => l.xy(lat, lon),
            Self::Mercator(scale, central) => (
                scale * wrap(lon - central).to_radians(),
                scale * (FRAC_PI_4 + lat.to_radians() / 2.).tan().ln(),
            ),
        }
    }
    fn ll(&self, x: f64, y: f64) -> (f64, f64) {
        match self {
            Self::Degrees(dy, dx) => (y * dy, wrap(x * dx)),
            Self::Cone(l) => l.ll(x, y),
            Self::Mercator(scale, central) => (
                (2. * ((y / scale).exp().atan() - FRAC_PI_4)).to_degrees(),
                wrap(central + (x / scale).to_degrees()),
            ),
        }
    }
}

pub(super) struct Projection {
    map: Map,
    spacing: f64,
    origin: (f64, f64),
    width: usize,
    height: usize,
}
impl Projection {
    pub fn new(grid: &Grid) -> Result<Self> {
        let [
            pole,
            _,
            reference,
            meridian,
            km,
            orientation,
            cone,
            i,
            j,
            lat,
            lon,
            _,
        ] = grid.projection;
        ensure!(
            orientation == 0.
                && pole.abs() <= 90.
                && cone.abs() <= 90.
                && reference.abs() < 90.
                && lat.abs() <= 90.
                && lon.abs() <= 360.
                && meridian.abs() <= 360.
                && km >= 0.,
            "unsupported ARL projection, select a native column and row"
        );
        let (map, spacing) = if km == 0. {
            ensure!(reference > 0. && meridian > 0., "invalid ARL axis spacing");
            (Map::Degrees(reference, meridian), 1.)
        } else if cone == 0. {
            (
                Map::Mercator(RADIUS_KM * reference.to_radians().cos(), lon),
                km,
            )
        } else if cone.abs() == 90. {
            (
                Map::Cone(Lambert::polar(
                    RADIUS_KM,
                    reference,
                    meridian,
                    if cone < 0. { 128 } else { 0 },
                )?),
                km,
            )
        } else {
            let phi = cone.to_radians();
            let mut l = Lambert::spherical(RADIUS_KM, phi, phi, meridian)?;
            let r = reference.to_radians();
            // Scale the cone to unit map scale at the reference parallel.
            l.k = RADIUS_KM * r.cos() * (FRAC_PI_4 + r / 2.).tan().powf(l.n) / l.n;
            (Map::Cone(l), km)
        };
        let (x, y) = map.xy(lat, lon);
        let origin = (x - (i - 1.) * spacing, y - (j - 1.) * spacing);
        ensure!(
            origin.0.is_finite() && origin.1.is_finite(),
            "invalid ARL grid origin"
        );
        Ok(Self {
            map,
            origin,
            spacing,
            width: grid.width,
            height: grid.height,
        })
    }
    pub fn nearest(&self, lat: f64, lon: f64) -> Result<(usize, usize)> {
        let (x, y) = self.map.xy(lat, lon);
        let mut u = (x - self.origin.0) / self.spacing;
        let v = (y - self.origin.1) / self.spacing;
        if let Map::Degrees(_, dx) = self.map {
            let cycle = 360. / dx;
            u += ((0.5 * (self.width - 1) as f64 - u) / cycle).round() * cycle;
            if (cycle - self.width as f64).abs() < 1e-5 {
                u = u.round().rem_euclid(cycle);
            }
        }
        ensure!(
            u >= -0.5 && v >= -0.5 && u <= self.width as f64 - 0.5 && v <= self.height as f64 - 0.5,
            "point outside ARL grid"
        );
        Ok((
            (u.round() as usize).min(self.width - 1),
            (v.round() as usize).min(self.height - 1),
        ))
    }
    pub fn coordinates(&self, col: usize, row: usize) -> (f64, f64) {
        self.map.ll(
            self.origin.0 + col as f64 * self.spacing,
            self.origin.1 + row as f64 * self.spacing,
        )
    }
}
