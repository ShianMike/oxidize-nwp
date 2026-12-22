//! Offline catalogue of domain candidates from the public grid manifests.
//! A model can have multiple products, grids and land or sea masks.
use crate::{geo::wrap, models};
use anyhow::{Result, ensure};
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

#[derive(Deserialize)]
struct Domain {
    bounds: [f64; 4],
    projection: Option<String>,
    collections: Vec<String>,
}
static DOMAINS: LazyLock<Vec<Domain>> =
    LazyLock::new(|| serde_json::from_str(include_str!("domains.json")).expect("domain data"));

/// Candidate grid IDs and OM collections. No availability or land mask implied.
#[derive(Debug, Serialize)]
pub struct Coverage {
    pub latitude: f64,
    pub longitude: f64,
    pub grids: Vec<&'static str>,
    /// Matching nearshore grids, finest wave product first, tracking last.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub nwps_products: Vec<&'static str>,
    pub collections: Vec<&'static str>,
}

fn footprint(id: &str) -> Option<&'static str> {
    Some(match id {
        "aladin-cz" => "chmi_aladin_cz_1km",
        "aladin" => "chmi_aladin_central_europe_2km",
        "hrrr" | "href-ensemble" | "href-members" | "hrrr-arl" | "hrrr-ready" => "ncep_hrrr_conus",
        "nam" | "nam-ncei" => "ncep_nam_conus",
        "nbm" => "ncep_nbm_conus",
        "rrfs" | "rrfs-ens" => "ncep_rrfs_conus",
        "hrdps" => "cmc_gem_hrdps",
        "rdps" => "cmc_gem_rdps_10km",
        "harmonie-dini" | "harmonie-dini-eps" => "dmi_harmonie_arome_europe",
        "icon-ch1" | "kenda-ch1" => "meteoswiss_icon_ch1",
        "icon-ch2" => "meteoswiss_icon_ch2",
        "met-nordic" | "met-nordic-v3" | "met-nordic-v4" | "met-nordic-ltc" | "bris-nordic"
        | "meps" | "meps-member" => "metno_nordic_pp",
        "icon-d2" | "icon-d2-eps" | "icon-d2-ruc" | "icon-d2-ruc-eps" => "dwd_icon_d2",
        "icon-eu" | "icon-eu-eps" | "icon-art-eu" | "icon-art-eu-eps" => "dwd_icon_eu",
        "icon-2i" | "icon-2i-ruc" => "italia_meteo_arpae_icon_2i",
        "arpege-europe" => "meteofrance_arpege_europe",
        "arome" | "arome-hd" | "arome-ifs" => "meteofrance_arome_france0025",
        "ukv" => "ukmo_uk_deterministic_2km",
        "mogreps-uk" => "ukmo_uk_ensemble_2km",
        "msm" => "jma_msm",
        _ => return None,
    })
}

// Project both points on the GRIB sphere. An axis-aligned geographic envelope
// can include sites hundreds of kilometres beyond a curved grid edge.
fn on_grid(
    projection: Result<crate::grid::Lambert>,
    first: (f64, f64),
    span: (f64, f64),
    site: (f64, f64),
) -> bool {
    let Ok(projection) = projection else {
        return false;
    };
    let (x0, y0) = projection.xy(first.0, first.1);
    let (x, y) = projection.xy(site.0, site.1);
    // Normalizing a longitude across 360 degrees can round the first cell.
    let inside = |d: f64, end: f64| (end.min(0.) - 1e-6..=end.max(0.) + 1e-6).contains(&d);
    inside(x - x0, span.0) && inside(y - y0, span.1)
}

// RRFS retrospective pressure grids, checked against Section 3 in all
// three archived experiments. Prefer the island grids where domains overlap.
pub(crate) fn retro_region(lat: f64, lon: f64) -> Option<&'static str> {
    use crate::grid::Lambert;
    let x = lon.rem_euclid(360.);
    if (18.072699..=23.087844).contains(&lat) && (198.474999..=206.131029).contains(&x) {
        return Some("hi");
    }
    if (15.0..=22.005361).contains(&lat) && (284.5..=297.491325).contains(&x) {
        return Some("pr");
    }
    if on_grid(
        Lambert::polar(6_371_229., 60., 210., 0),
        (40.53, 181.429),
        (1648. * 2976., 1104. * 2976.),
        (lat, lon),
    ) {
        return Some("ak");
    }
    let phi = 38.5f64.to_radians();
    on_grid(
        Lambert::spherical(6_371_229., phi, phi, -97.5),
        (21.138123, 237.280472),
        (1798. * 3000., 1058. * 3000.),
        (lat, lon),
    )
    .then_some("conus")
}

// First and last cell centres from NDFD GRIB2 section 3. Prefer the
// small island grids when they overlap the continental projections.
pub(crate) fn ndfd_contains(sector: &str, lat: f64, lon: f64) -> bool {
    use crate::grid::Lambert;
    let x = lon.rem_euclid(360.);
    match sector {
        "guam" => (12.349879..=16.7944).contains(&lat) && (143.686538..=148.28).contains(&x),
        "puertori" => (16.977481..=19.522).contains(&lat) && (291.972167..=296.0156).contains(&x),
        "hawaii" => {
            (18.072654..=23.087799).contains(&lat) && (198.475021..=206.130999).contains(&x)
        }
        "oceanic" => (-30.4192..=80.01).contains(&lat) && (x >= 129.906005 || x <= 10.71),
        "conus" => {
            let phi = 25f64.to_radians();
            on_grid(
                Lambert::spherical(6371200., phi, phi, -95.),
                (20.191999, 238.445999),
                (2144. * 2539.703, 1376. * 2539.703),
                (lat, lon),
            )
        }
        "alaska" => on_grid(
            Lambert::polar(6371200., 60., 210., 0),
            (40.530101, 181.429),
            (1648. * 2976.562, 1104. * 2976.562),
            (lat, lon),
        ),
        _ => false,
    }
}

// Outer cell centres, in 0..360 longitude. Some grids cross the antimeridian.
fn regional(id: &str, lat: f64, lon: f64) -> bool {
    if let Some(inside) = crate::catalog::pacific::covers(id, lat, lon) {
        return inside;
    }
    if let Some([w, s, e, n]) = crate::catalog::pannonian::bounds(id) {
        return (w..=e).contains(&lon) && (s..=n).contains(&lat);
    }
    use crate::grid::Lambert;
    if id == "ndfd" {
        return ["oceanic", "conus", "alaska", "hawaii", "puertori", "guam"]
            .iter()
            .any(|p| ndfd_contains(p, lat, lon));
    }
    if id == "fmi-nemo"
        && let Some([west, south, east, north]) = crate::catalog::finland::bounds(id)
    {
        return (west..=east).contains(&wrap(lon)) && (south..=north).contains(&lat);
    }
    if let Some(g) = crate::catalog::ofs::GRIDS.iter().find(|g| g.id == id) {
        return g.contains(lat, wrap(lon));
    }
    let (south, west, north, east) = match id {
        "inca-si" => {
            let p = 46.12_f64.to_radians();
            return on_grid(
                Lambert::spherical(6_367_470., p, p, 14.815),
                (44.688, 12.235),
                (400_000., 300_000.),
                (lat, lon),
            );
        }
        "alaro-pl" => (47.127, 8.690, 57.873, 26.310),
        "arome-pl" => (47.019, 9.234, 57.981, 25.766),
        "cosmo-pl" => return super::projection::cosmo_pl(lat, lon),
        "harmonie-ie" | "harmonie-ie-wide" => {
            let (first, span) = if id == "harmonie-ie" {
                ((49.876454, -10.981296), (228. * 2000., 385. * 2000.))
            } else {
                ((39.639006, -25.446761), (1908. * 2000., 1608. * 2000.))
            };
            let p = 55.5f64.to_radians();
            return on_grid(
                Lambert::spherical(6_371_229., p, p, -8.),
                first,
                span,
                (lat, lon),
            );
        }
        "fmi-harmonie" => {
            let p = 63.3f64.to_radians();
            return on_grid(
                Lambert::spherical(6_371_220., p, p, 15.),
                (50.32, 0.279),
                (948. * 2499.96, 1068. * 2499.889),
                (lat, lon),
            );
        }
        "nora3-atmos" => {
            // Hourly 3 km subset, x/y in metres relative to 66.3 N, 42 W.
            let p = 66.3f64.to_radians();
            let Ok(grid) = Lambert::spherical(6_371_000., p, p, -42.) else {
                return false;
            };
            let (x, y) = grid.xy(lat, lon);
            let (_, y0) = grid.xy(66.3, -42.);
            return (778360.9..=3442360.8).contains(&x)
                && (-1270477.0..=3193523.0).contains(&(y - y0));
        }
        "snow4" => return crate::snow4::contains(lat, lon),
        "warnmos" | "warnmos-long" => {
            return on_grid(
                Lambert::polar(6_371_229., 0., 10., 0),
                (46.957001, 3.594),
                (899_000., 899_000.),
                (lat, lon),
            );
        }
        "fmi-wam" => {
            return on_grid(
                Lambert::polar(6_371_220., 60., 20., 0),
                (53., 9.01),
                (774. * 1894.183, 763. * 1925.183),
                (lat, lon),
            );
        }
        "rrfs-retro" | "rrfs-arl" | "refs-ready" | "rrfs-ready" => {
            return retro_region(lat, lon).is_some();
        }
        "hrrr-ak" => {
            return on_grid(
                Lambert::polar(6_371_229., 60., 225., 0),
                (41.612949, 185.117126),
                (1298. * 3000., 918. * 3000.),
                (lat, lon),
            );
        }
        "jma-precip-2011" => (20.004167, 118.00625, 47.995833, 149.99375),
        "cwam" => (53.229168, 6.173611, 56.445835, 14.909722),
        "ewam" => return (30.0..=66.).contains(&lat) && (-10.5..=42.).contains(&wrap(lon)),
        "gwam" => return (-85.25..=89.25).contains(&lat),
        "msm-daily" | "msm-nc" => (22.4, 120., 47.6, 150.),
        "rsm-daily" => (20.2, 120., 50., 149.75),
        "msm-2011" => {
            return on_grid(
                Lambert::spherical(6_371_000., 30f64.to_radians(), 60f64.to_radians(), 140.),
                (44.105295, 107.55098),
                (718. * 5000., -574. * 5000.),
                (lat, lon),
            );
        }
        "wrf-nardda" => {
            let Ok(projection) =
                Lambert::spherical(6_370_000., 25f64.to_radians(), 50f64.to_radians(), -98.)
            else {
                return false;
            };
            let (_, yc) = projection.xy(37., -98.);
            let (x, y) = projection.xy(lat, lon);
            return x.abs() <= 107.5 * 27000. && (y - yc).abs() <= 86.5 * 27000.;
        }
        "wrf-ar" => {
            let Ok(projection) = crate::grid::Lambert::spherical(
                6_370_000.,
                -35f64.to_radians(),
                -35f64.to_radians(),
                -65.,
            ) else {
                return false;
            };
            let (_, y0) = projection.xy(-34.99999, -65.);
            let (x, y) = projection.xy(lat, lon);
            return x.abs() <= 1_996_000. && (y - y0).abs() <= 2_496_000.;
        }
        "cma-dust" => (15.0, 25.0, 60.0, 150.1),
        "wipps-it" => (35.2, 6.0, 47.58, 19.2),
        "wrf-cyprus" => (33.531, 31.279, 36.240, 35.533),
        "auswave-g" => return crate::catalog::access::wave_grid(&[(lat, lon)]).is_some(),
        "auswave-nat" => (-44.79729, 112.0562, -7.92841, 154.84201),
        "access-s2-calibrated" => (-44.5, 112., -10., 156.25),
        "access-ad" => (-39.5, 130., -29.4695, 142.0285),
        "access-bn" => (-31.5, 145., -21.4695, 157.0285),
        "access-dn" => (-18., 127., -7.9695, 139.0285),
        "access-nq" => (-22.5, 139., -12.4695, 151.0285),
        "access-ph" => (-37., 112., -26.9695, 124.0285),
        "access-sy" => (-38., 144., -27.9695, 156.0285),
        "access-vt" => (-46., 139., -32.9995, 151.0015),
        "access-sye" => (-38., 144., -28.001, 155.979),
        "access-bne" => (-31.5, 145., -21.501, 156.979),
        "access-nqe" => (-22.5, 139., -12.501, 150.979),
        "access-phe" => (-37., 112., -27.001, 123.979),
        "access-vte" => (-46., 139., -33.031, 150.979),
        "barra-r" => (-64.945, 65.055, 19.425, 196.945),
        "barra-sy" => (-38.0085, 146.9905, -28.005, 154.996),
        "barra-ad" => (-39.5, 131.0, -29.4965, 142.0025),
        "barra-ph" => (-37.0005, 112.0005, -26.997, 124.002),
        "barra-ta" => (-46.0, 142.5005, -39.1555, 150.506),
        "barra-r2" => (-57.97, 88.48, 12.98, 207.39),
        "barra-re2" => (-56.49, 89.53, 11.71, 206.13),
        "barra-c2" => (-45.69, 108.02, -5.01, 159.90),
        "barra-r2-convective" => (-45.76, 107.95, -4.95, 159.98),
        _ => return false,
    };
    (south..=north).contains(&lat) && (west..=east).contains(&lon.rem_euclid(360.))
}

fn global(id: &str) -> bool {
    if crate::catalog::cpc::is_global(id) {
        return true;
    }
    matches!(
        id,
        "nsst"
            | "access-s2"
            | "access-s2-ocean"
            | "access-s2-ice"
            | "access-g"
            | "access-g-4003"
            | "access-ge"
            | "20cr-v2"
            | "20cr-v2c"
            | "20cr-v3"
            | "aicon"
            | "aifs"
            | "aifs-ens"
            | "aigefs"
            | "aigfs"
            | "arpege"
            | "aurora"
            | "bam"
            | "besm-atmos"
            | "cfs"
            | "cfs-monthly"
            | "cfs-time"
            | "ukmo-wis"
            | "cma-geps"
            | "era5"
            | "fourcastnet"
            | "fourcastnet-v1"
            | "fourcastnet-v2"
            | "enkfgdas"
            | "gdas"
            | "gdps"
            | "gdps-geml"
            | "mmsf"
            | "cansips"
            | "cansips-hindcast"
            | "fnl"
            | "gdas-fnl"
            | "gdas-arl"
            | "gfs-arl"
            | "reanalysis-arl"
            | "cfsr-arl"
            | "gfs-ready"
            | "gefs-ready"
            | "fnl-arl"
            | "gdas-sflux"
            | "gfs-gdex"
            | "core-gdex"
            | "cfsr"
            | "cfsv2-gdex"
            | "ifs-gdex"
            | "gefs-ncei"
            | "nmme-ccsm4"
            | "nmme-cancm3"
            | "nmme-cancm4"
            | "nmme-geos5"
            | "nmme-cfsv2"
            | "nmme-gemnemo"
            | "gefs"
            | "gefs-chem"
            | "gefs-reforecast"
            | "geos-cf"
            | "geos-cf-ana"
            | "geos-fp"
            | "geos-fp-das"
            | "geos-s2s"
            | "geps"
            | "geps-prob"
            | "gfs"
            | "gfs-ncei"
            | "graphcast"
            | "graphcastgfs"
            | "eagle"
            | "557ww"
            | "eagle-ens"
            | "pmlgefs"
            | "gsm"
            | "hgefs"
            | "icon"
            | "icon-art"
            | "icon-art-eps"
            | "icon-dream-global"
            | "icon-eps"
            | "ifs"
            | "ifs-01"
            | "ifs-04"
            | "mogreps-g"
            | "monan"
            | "naefs"
            | "navgem"
            | "navgem-godae"
            | "ncep-r1"
            | "ncep-r2"
            | "nogaps"
            | "pangu"
            | "smna"
            | "silam"
            | "ukmo"
    )
}

pub fn coverage(latitude: f64, longitude: f64) -> Result<Coverage> {
    ensure!(
        (-90.0..=90.).contains(&latitude) && (-180.0..=360.).contains(&longitude),
        "invalid latitude or longitude"
    );
    let longitude = wrap(longitude);
    let mut collections = Vec::new();
    for d in DOMAINS.iter() {
        let [s, w, n, e] = d.bounds;
        let inside = if let Some(wkt) = &d.projection {
            super::projection::contains(wkt, d.bounds, latitude, longitude)?
        } else {
            (s.min(n)..=s.max(n)).contains(&latitude)
                && (e - w >= 359.5 || (w..=e).contains(&longitude))
        };
        if inside {
            collections.extend(d.collections.iter().map(String::as_str));
        }
    }
    collections.sort_unstable();
    let nwps_products = crate::catalog::nwps::at(latitude, longitude);
    let grids = models()
        .iter()
        .map(|m| m.id)
        .filter(|id| {
            (*id == "nwps" && !nwps_products.is_empty())
                || global(id)
                || crate::catalog::custom::covers(id, latitude, longitude)
                || crate::arl::covers(id, latitude, longitude)
                || regional(id, latitude, longitude)
                || footprint(id).is_some_and(|key| collections.contains(&key))
        })
        .collect();
    Ok(Coverage {
        latitude,
        longitude,
        grids,
        nwps_products,
        collections,
    })
}

#[test]
fn packed_regional_products_include_islands_and_small_experiments() {
    for (lat, lon, ids) in [
        (
            61.2,
            -149.9,
            &["rrfs-arl", "nam-arl", "refs-ready", "rrfs-ready"][..],
        ),
        (21.31, -157.86, &["nam-arl", "rrfs-arl", "refs-ready"]),
        (18.47, -66.1, &["rrfs-ready", "rrfs-arl"]),
        (
            38.8,
            -77.2,
            &["mm5-arl", "ngm-arl", "narr-arl", "edas-arl", "wrf27-arl"],
        ),
        (39.6, -105.4, &["wrf-costex", "wrf-nardda"]),
        (-34.6, -58.38, &["armr-arl"]),
        (35.68, 139.69, &["msm-2011", "jma-precip-2011"]),
    ] {
        let c = coverage(lat, lon).unwrap();
        for id in ids {
            assert!(c.grids.contains(id), "{id} at {lat},{lon}");
        }
    }
    let c = coverage(14.6, 120.98).unwrap();
    assert!(c.grids.contains(&"gdas-arl"));
    assert!(!c.grids.contains(&"rrfs-ready") && !c.grids.contains(&"mm5-arl"));
}

#[test]
fn ireland_and_baltic_grids_follow_native_edges() {
    let dublin = coverage(53.35, 353.74).unwrap();
    let london = coverage(51.5, -0.1).unwrap();
    assert!(dublin.grids.contains(&"harmonie-ie") && dublin.grids.contains(&"harmonie-ie-wide"));
    assert!(!london.grids.contains(&"harmonie-ie") && london.grids.contains(&"harmonie-ie-wide"));
    assert!(
        coverage(49.876454, 349.018704)
            .unwrap()
            .grids
            .contains(&"harmonie-ie")
    );
    assert!(
        !coverage(50., -11.25)
            .unwrap()
            .grids
            .contains(&"harmonie-ie")
    );
    let baltic = coverage(59.65, 24.5).unwrap();
    for id in ["fmi-nemo", "fmi-wam", "fmi-harmonie"] {
        assert!(baltic.grids.contains(&id));
    }
    assert!(!coverage(50., -15.).unwrap().grids.contains(&"fmi-harmonie"));
    assert!(!coverage(53.5, 3.).unwrap().grids.contains(&"fmi-wam"));
}

#[test]
fn forecast_domains() {
    let us = coverage(35.2, -97.4).unwrap();
    assert!(
        coverage(61.2181, -149.9003)
            .unwrap()
            .grids
            .contains(&"hrrr-ak")
    );
    assert!(coverage(52.8, 173.).unwrap().grids.contains(&"hrrr-ak"));
    assert!(!us.grids.contains(&"hrrr-ak"));
    assert!(us.grids.contains(&"hrrr") && us.grids.contains(&"gfs") && !us.grids.contains(&"ukv"));
    assert_eq!(us.grids, coverage(35.2, 262.6).unwrap().grids);
    let london = coverage(51.5, -0.1).unwrap();
    let germany = coverage(51., 10.).unwrap();
    for id in ["snow4", "warnmos", "warnmos-long"] {
        assert!(germany.grids.contains(&id) && !london.grids.contains(&id));
    }
    let warsaw = coverage(52.23, 21.012).unwrap();
    for id in ["arome-pl", "alaro-pl", "cosmo-pl"] {
        assert!(warsaw.grids.contains(&id) && !london.grids.contains(&id));
    }
    assert!(!coverage(48., 10.).unwrap().grids.contains(&"cosmo-pl"));
    assert!(coverage(-34.6, 301.62).unwrap().grids.contains(&"wrf-ar"));
    assert!(!coverage(-34.6, -91.).unwrap().grids.contains(&"wrf-ar"));
    assert!(london.grids.contains(&"ukv") && !london.grids.contains(&"hrrr"));
    let m = coverage(14.6, 120.98).unwrap();
    assert!(m.grids.contains(&"ifs") && !m.grids.contains(&"hrrr") && !m.grids.contains(&"msm"));
    assert!(coverage(35.7, 139.7).unwrap().grids.contains(&"msm"));
    let lake = coverage(42.1, 278.6).unwrap();
    assert!(lake.grids.contains(&"leofs") && !lake.grids.contains(&"cbofs"));
    assert!(m.grids.contains(&"557ww") && !m.grids.contains(&"leofs"));
    assert!(coverage(38.5, -76.35).unwrap().grids.contains(&"cbofs"));
    assert!(coverage(91., 0.).is_err());
    let sydney = coverage(-33.87, 151.21).unwrap();
    assert!(sydney.grids.contains(&"barra-sy") && !sydney.grids.contains(&"barra-ta"));
    assert!(sydney.grids.contains(&"barra-r2") && sydney.grids.contains(&"barra-c2"));
    let fiji = coverage(-17.7, -179.5).unwrap();
    assert!(fiji.grids.contains(&"barra-re2") && !fiji.grids.contains(&"barra-c2"));
    let oslo = coverage(59.91, 10.75).unwrap();
    assert!(oslo.grids.contains(&"meps") && oslo.grids.contains(&"nora3-atmos"));
    assert!(!sydney.grids.contains(&"nora3-atmos"));
    let coast = coverage(18.47, 293.9).unwrap();
    assert!(coast.grids.contains(&"nwps"));
    assert_eq!(coast.nwps_products, ["sju-cg2", "sju-cg1", "sju-cg0"]);
    assert!(!oslo.grids.contains(&"nwps") && oslo.nwps_products.is_empty());
    assert!(!us.grids.contains(&"barra-r2"));
    for id in models().iter().filter_map(|m| footprint(m.id)) {
        assert!(
            DOMAINS
                .iter()
                .any(|d| d.collections.iter().any(|s| s == id)),
            "{id}"
        );
    }
}
