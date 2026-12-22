//! NOAA Nearshore Wave Prediction System. Each forecast office runs
//! its own set of computational grids, including occasional off-cycle runs.
use super::*;

// GRIB2 section 3 from the 2026-12-20 cycles. Bounds are the outer
// cell centres [south, west, north, east] in degrees east. Rank shared
// grids by angular cell area (Di × Dj in squared microdegrees).
struct Footprint {
    id: &'static str,
    bounds: [f64; 4],
    area: u64,
}

macro_rules! grids {
    ($($id:literal => $bounds:expr, $area:literal;)+) => {
        const GRIDS: List = &[$($id,)+];
        const FOOTPRINTS: &[Footprint] = &[$(Footprint {id:$id,bounds:$bounds,area:$area},)+];
    };
}

grids! {
    "aer-cg1" => [55., 202., 61.6, 217.15], 3567069842;
    "aer-cg0" => [55., 202., 61.6, 217.15], 20489806875;
    "aer-cg2" => [58.8, 205.6, 61.6, 211.1], 157228398;
    "aer-cg3" => [59.65, 211.23, 61.35, 214.67], 162023431;
    "afg-cg1" => [61., 183.5, 73., 221.], 9593953470;
    "afg-cg2" => [62.24, 193.33, 65.08, 199.59], 567576817;
    "afg-cg3" => [65.92, 193.82, 68.23, 199.97], 649678848;
    "ajk-cg1" => [53.9, 215.5, 60.25, 230.], 2216791280;
    "ajk-cg0" => [53.9, 215.5, 59.95, 230.], 20448670000;
    "ajk-cg2" => [57., 222.6, 59.7, 227.5], 149508205;
    "ajk-cg3" => [54.5, 224., 57.25, 230.], 140169265;
    "alu-cg1" => [53.15, 183., 62., 207.6], 7658712670;
    "alu-cg0" => [53.15, 183., 62., 207.6], 19909393498;
    "alu-cg2" => [53.82, 193.25, 54.09, 193.7], 1379504;
    "alu-cg3" => [57.8, 200.8, 59.13, 203.3], 38213775;
    "akq-cg1" => [35.8, 282.7, 39.5, 285.75], 325651114;
    "akq-cg0" => [35.8, 282.7, 39.5, 285.75], 905166612;
    "box-cg1" => [40.45, 287.5, 43.25, 291.15], 428176630;
    "box-cg0" => [40.45, 287.5, 43.25, 291.15], 972752256;
    "box-cg2" => [41.9, 288.8, 43.2, 289.7], 27454148;
    "car-cg1" => [43.3, 290.8, 45.05, 293.7], 361478832;
    "car-cg0" => [43.3, 290.8, 45.05, 293.7], 1822900000;
    "car-cg2" => [44.27, 291.83, 44.42, 292.04], 1137232;
    "car-cg3" => [44.16, 291.58, 44.3, 291.78], 1137232;
    "chs-cg1" => [30.67, 278.3, 33.58, 281.9], 306428193;
    "chs-cg0" => [30.67, 278.3, 33.58, 281.9], 1522693875;
    "chs-cg2" => [32.61, 279.99, 32.83, 280.39], 24781104;
    "chs-cg3" => [31.88, 278.87, 32.38, 279.56], 23912540;
    "gyx-cg1" => [42.4, 288.25, 44.7, 292.15], 687075950;
    "gyx-cg0" => [42.4, 288.25, 44.7, 292.15], 1350295499;
    "gyx-cg2" => [43.76, 289.36, 43.93, 289.54], 1132155;
    "gyx-cg3" => [43.47, 288.5, 43.73, 288.81], 1120623;
    "ilm-cg1" => [32.5, 279.6, 34.8, 283.5], 602378150;
    "ilm-cg0" => [32.5, 279.6, 34.8, 283.5], 872138629;
    "lwx-cg1" => [36.75, 282.2, 39.7, 284.6], 409797558;
    "lwx-cg0" => [36.75, 282.2, 39.7, 284.6], 914844392;
    "mhx-cg1" => [33.85, 282., 36.6, 285.25], 318609067;
    "mhx-cg0" => [33.85, 282., 36.6, 285.25], 2441956694;
    "mhx-cg2" => [36., 284.2, 36.3, 284.5], 25734906;
    "mhx-cg3" => [36., 284.32, 36.05, 284.37], 253462;
    "mhx-cg4" => [34.4, 282.73, 34.77, 283.1], 24925299;
    "mhx-cg5" => [34.6, 282.85, 34.68, 283.], 806379;
    "okx-cg1" => [39.75, 285.55, 41.4, 288.95], 345021103;
    "okx-cg0" => [39.75, 285.55, 41.4, 288.95], 957994433;
    "okx-cg2" => [40.4, 285.7, 40.73, 286.18], 26791446;
    "okx-cg3" => [40.54, 286.22, 40.8, 287.22], 110549830;
    "okx-cg4" => [40.83, 287.25, 41.37, 288.31], 107199000;
    "phi-cg1" => [38.2, 284.25, 40.6, 286.65], 335529730;
    "phi-cg0" => [38.2, 284.25, 40.6, 286.65], 948636759;
    "phi-cg2" => [38.5, 284.3, 39.85, 285.35], 103862539;
    "phi-cg3" => [39.4, 285.4, 40.4, 286.2], 106002650;
    "gum-cg1" => [12.34, 143.67, 16.81, 148.29], 1332407089;
    "gum-cg0" => [12.34, 143.67, 16.81, 148.29], 4740890000;
    "gum-cg2" => [14.72, 145.32, 15.38, 145.98], 84054432;
    "gum-cg3" => [13.12, 144.52, 13.78, 145.08], 84398028;
    "gum-cg4" => [14.02, 145.02, 14.28, 145.38], 87975564;
    "hfo-cg1" => [18.07, 198.5, 23.09, 206.1], 623602710;
    "hfo-cg0" => [18.07, 198.5, 23.09, 206.1], 5529304000;
    "hfo-cg2" => [21.55, 199.96, 22.4, 200.91], 21801806;
    "hfo-cg3" => [21.2, 201.65, 21.81, 202.4], 21867441;
    "hfo-cg4" => [20.4, 203.1, 21.4, 204.1], 21660040;
    "hfo-cg5" => [19.4, 204.8, 19.9, 205.4], 21624000;
    "bro-cg1" => [25.26, 262., 28.26, 264.59], 291695179;
    "bro-cg0" => [25.26, 262., 28.26, 264.59], 1440233670;
    "crp-cg1" => [26., 261.5, 29.5, 265.], 292352568;
    "crp-cg0" => [26., 261.5, 29.5, 265.], 1451578860;
    "hgx-cg1" => [27., 262.6, 30.5, 266.63], 295496144;
    "hgx-cg0" => [27., 262.6, 30.5, 266.63], 1468789974;
    "hgx-cg2" => [29., 264.82, 29.8, 265.54], 23246360;
    "jax-cg1" => [28.7, 278.3, 32., 280.7], 300136734;
    "jax-cg0" => [28.7, 278.3, 32., 280.7], 1153866084;
    "jax-cg2" => [30.93, 278.53, 31.29, 278.75], 24147000;
    "jax-cg3" => [30.62, 278.51, 30.78, 278.74], 3803529;
    "jax-cg4" => [30.38, 278.57, 30.43, 278.64], 3929944;
    "jax-cg5" => [29.87, 278.68, 29.96, 278.76], 8729600;
    "key-cg1" => [23., 276.5, 26., 281.], 1084801808;
    "key-cg0" => [23., 276.5, 26., 281.], 1414353850;
    "key-cg2" => [24.3, 276.8, 25.4, 279.9], 89024841;
    "lch-cg1" => [27.41, 264.97, 30.3, 269.57], 296371944;
    "lch-cg0" => [27.41, 264.97, 30.3, 269.57], 1470576500;
    "lix-cg1" => [27.5, 268.2, 30.6, 272.6], 296345598;
    "lix-cg0" => [27.5, 268.2, 30.6, 272.6], 1468590827;
    "lix-cg2" => [29.3, 269.4, 30.4, 271.2], 146865950;
    "mfl-cg1" => [24.1, 276.46, 27.7, 281.59], 355158000;
    "mfl-cg0" => [24.1, 276.46, 27.7, 281.59], 802647404;
    "mfl-cg2" => [25.72, 279.8, 26., 279.97], 3615807;
    "mfl-cg3" => [26.67, 278.87, 27.23, 279.43], 22792782;
    "mfl-cg4" => [26.72, 279.86, 27., 280.02], 3660982;
    "mfl-cg5" => [26., 279.86, 26.32, 280.], 3668432;
    "mlb-cg1" => [26.5, 278.6, 30., 281.49], 294540108;
    "mlb-cg0" => [26.5, 278.6, 30., 281.49], 1468681728;
    "mlb-cg2" => [28.2, 279.2, 28.8, 279.7], 23024736;
    "mob-cg1" => [28.5, 270.9, 31., 274.1], 300296532;
    "mob-cg0" => [28.5, 270.9, 31., 274.1], 1486454032;
    "mob-cg2" => [30.15, 271.55, 30.85, 272.35], 53315668;
    "mob-cg3" => [30.08, 272.32, 30.55, 272.8], 53603628;
    "mob-cg4" => [30.1, 272.68, 30.65, 273.22], 53153157;
    "mob-cg5" => [30.15, 273.2, 30.55, 273.93], 53223000;
    "sju-cg1" => [17., 292., 19.5, 296.], 275166300;
    "sju-cg0" => [17., 292., 19.5, 296.], 770899206;
    "sju-cg2" => [17.55, 292.6, 18.8, 295.6], 84839962;
    "sju-cg3" => [18.33, 292.7, 18.52, 292.9], 854148;
    "tae-cg1" => [28.35, 272.65, 30.6, 277.4], 298037268;
    "tae-cg0" => [28.35, 272.65, 30.6, 277.4], 1486002920;
    "tae-cg2" => [29.95, 274.13, 30.37, 274.63], 34093750;
    "tae-cg3" => [29.6, 274.54, 29.95, 275.15], 34044525;
    "tae-cg4" => [29.85, 275.5, 30.15, 276.35], 34093750;
    "tae-cg5" => [29., 276.45, 29.6, 277.25], 52963173;
    "tbw-cg1" => [25.45, 275.2, 29.7, 278.5], 290941570;
    "tbw-cg0" => [25.45, 275.2, 29.7, 278.5], 1449468148;
    "tbw-cg2" => [27.48, 276.8, 28.05, 277.62], 11182500;
    "eka-cg1" => [38.4, 233.73, 42.2, 236.65], 1677452850;
    "eka-cg0" => [38.4, 233.73, 42.2, 236.65], 943544966;
    "eka-cg2" => [40.74, 235.74, 40.78, 235.79], 271180;
    "eka-cg3" => [38.4, 233.73, 42.2, 236.65], 2642002839;
    "lox-cg1" => [32.6, 236.64, 36.1, 242.7], 1550811257;
    "lox-cg0" => [32.6, 236.64, 36.1, 242.7], 1179517524;
    "lox-cg2" => [33.52, 241.59, 33.77, 242.19], 24575676;
    "lox-cg3" => [32.6, 236.64, 36.1, 242.7], 2437706195;
    "mfr-cg1" => [41., 232.7, 44.45, 236.35], 430928991;
    "mfr-cg0" => [41., 232.7, 44.45, 236.35], 972072360;
    "mfr-cg2" => [43.15, 235.3, 43.75, 235.9], 17926785;
    "mfr-cg3" => [42.22, 234.9, 43.03, 235.75], 27528116;
    "mfr-cg4" => [42., 235.55, 42.15, 235.82], 9954472;
    "mfr-cg5" => [41., 232.7, 44.45, 236.35], 2716300615;
    "mtr-cg1" => [35., 234.2, 39.4, 239.26], 620560065;
    "mtr-cg0" => [35., 234.2, 39.4, 239.26], 1222706030;
    "mtr-cg2" => [37.3, 236.7, 38.4, 237.7], 102469188;
    "mtr-cg3" => [36.2, 237.8, 37., 238.3], 25393360;
    "mtr-cg4" => [35., 234.2, 39.4, 239.26], 620560065;
    "pqr-cg1" => [43.5, 233.72, 47.15, 236.7], 448750380;
    "pqr-cg0" => [43.5, 233.72, 47.15, 236.7], 1007128250;
    "pqr-cg2" => [46.59, 235.76, 46.79, 236.01], 29908134;
    "pqr-cg3" => [46.13, 235.8, 46.38, 236.05], 29908134;
    "pqr-cg4" => [45.37, 235.8, 45.77, 236.1], 29649012;
    "pqr-cg5" => [43.5, 233.72, 47.15, 236.7], 2797629208;
    "sew-cg1" => [46.1, 233., 49.42, 238.09], 117150670;
    "sew-cg0" => [46.1, 233., 49.42, 238.09], 1065497802;
    "sew-cg2" => [46.84, 235.74, 47.01, 235.9], 7558178;
    "sew-cg3" => [46.1, 233., 49.42, 238.09], 2967888360;
    "sgx-cg1" => [32.08, 241., 33.82, 243.5], 387316368;
    "sgx-cg0" => [32.08, 241., 33.82, 243.5], 871370537;
    "sgx-cg2" => [32.68, 242.66, 32.89, 242.76], 1389489;
    "sgx-cg3" => [31.95, 240.8, 33.6, 243.1], 2451614826;
}

impl Footprint {
    fn contains(&self, lat: f64, lon: f64) -> bool {
        let [s, w, n, e] = self.bounds;
        (s..=n).contains(&lat) && (w..=e).contains(&lon.rem_euclid(360.))
    }
}

fn matching(test: impl Fn(&Footprint) -> bool) -> Vec<&'static str> {
    let mut candidates: Vec<_> = FOOTPRINTS.iter().filter(|g| test(g)).collect();
    candidates.sort_by_key(|g| (g.id.ends_with("-cg0"), g.area));
    candidates.into_iter().map(|g| g.id).collect()
}

#[cfg(feature = "grid")]
pub(crate) fn at(lat: f64, lon: f64) -> Vec<&'static str> {
    matching(|g| g.contains(lat, lon))
}

pub(super) fn shared(sites: &[crate::Location]) -> Result<&'static str> {
    matching(|g| sites.iter().all(|s| g.contains(s.latitude, s.longitude)))
        .into_iter()
        .find(|id| !id.ends_with("-cg0"))
        .context("no shared NWPS wave grid, check coverage or split the locations")
}

pub(super) fn model() -> Model {
    Model::new("nwps", "Nearshore Wave Prediction System", "NOAA",
        "https://www.nco.ncep.noaa.gov/pmb/products/nwps/", GRIDS, resolve)
    .cycles(&[]).lead(0,1)
    .note("Use office-grid, e.g. sju-cg1. Point requests can select the finest shared wave grid. CG0 holds tracking guidance. Run times depend on the forecast office. Each GRIB2 contains all steps.")
}

fn office_path(product: &str, run: DateTime<Utc>) -> Result<String> {
    let (office, _) = product.split_once('-').context("expected office-grid")?;
    let region = match office {
        "aer" | "afg" | "ajk" | "alu" => "ar",
        "akq" | "box" | "car" | "chs" | "gyx" | "ilm" | "lwx" | "mhx" | "okx" | "phi" => "er",
        "gum" | "hfo" => "pr",
        "bro" | "crp" | "hgx" | "jax" | "key" | "lch" | "lix" | "mfl" | "mlb" | "mob" | "sju"
        | "tae" | "tbw" => "sr",
        "eka" | "lox" | "mfr" | "mtr" | "pqr" | "sew" | "sgx" => "wr",
        _ => bail!("unknown NWPS forecast office"),
    };
    Ok(format!(
        "nwps/prod/{region}.{}/{office}/",
        run.format("%Y%m%d")
    ))
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let dir = office_path(&q.product, q.run)?;
    let (office, grid) = q.product.split_once('-').context("expected office-grid")?;
    let cycle = q.cycle();
    let folder = grid.to_ascii_uppercase();
    let field = if grid == "cg0" { "cg0_trkng" } else { grid };
    let url = format!(
        "{}/{dir}{cycle}/{folder}/nwps.t{cycle}z.{field}.{office}.grib2",
        america::ROOT
    );
    Ok(vec![Source::new("nomads", url)])
}

// Offices can issue an off-cycle run or skip a nominal cycle. Discover
// published directories and count only real candidate files as attempts.
pub(crate) async fn latest(
    client: &crate::Client,
    query: &Query,
    before: DateTime<Utc>,
    attempts: usize,
) -> Result<(Query, crate::Availability)> {
    let mut q = query.clone();
    q.run = before;
    let mut q = q.normalized()?;
    let mut last = String::new();
    let mut tried = 0;
    let mut day = before;
    // NOMADS has short retention. Search back across UTC midnight without
    // issuing a request per missing hour.
    for _ in 0..3 {
        let dir = office_path(&q.product, day)?;
        match client.discover("nomads", &dir, None).await {
            Ok(listing) => {
                for hour in (0..24).rev() {
                    q.run = day.with_hour(hour).context("invalid NWPS hour")?;
                    if q.run > before {
                        continue;
                    }
                    let path = format!("{dir}{hour:02}/");
                    if !listing
                        .entries
                        .iter()
                        .any(|e| e.directory && e.path == path)
                    {
                        continue;
                    }
                    tried += 1;
                    match client.probe(&q.resolve()?[0]).await {
                        Ok(a) => return Ok((q, a)),
                        Err(e) => last = e.to_string(),
                    }
                    if tried >= attempts {
                        break;
                    }
                }
            }
            Err(e) => last = e.to_string(),
        }
        if tried >= attempts {
            break;
        }
        day = day
            .checked_sub_signed(Duration::days(1))
            .context("NWPS date out of range")?;
    }
    bail!(
        "no published NWPS {} grid after {tried} candidate runs ({last})",
        q.product
    )
}

#[test]
fn nearshore_selection_keeps_explicit_grids_and_finds_a_shared_grid() {
    let run = "2026-12-20T12:00:00Z".parse().unwrap();
    let q = Query::new("nwps", run, 0);
    let point = q.clone().for_location(18.47, -66.10).unwrap();
    assert_eq!(point.product, "sju-cg2");
    assert!(
        point.resolve().unwrap()[0]
            .url
            .ends_with("nwps/prod/sr.20261220/sju/12/CG2/nwps.t12z.cg2.sju.grib2")
    );
    let override_grid = q
        .clone()
        .product("sju-cg0")
        .for_location(18.47, 293.90)
        .unwrap();
    assert!(
        override_grid.resolve().unwrap()[0]
            .url
            .ends_with("CG0/nwps.t12z.cg0_trkng.sju.grib2")
    );
    let location = |id: &str, longitude| crate::Location {
        id: id.into(),
        latitude: 18.47,
        longitude,
    };
    let sites = [location("east", -66.1), location("west", -67.7)];
    assert_eq!(q.clone().for_locations(&sites).unwrap().product, "sju-cg1");
    assert!(q.for_location(43., -100.).is_err());
    for g in FOOTPRINTS {
        let [s, w, n, e] = g.bounds;
        assert!(s < n && w < e && g.area > 0);
        assert!(g.contains(s, w) && g.contains(n, e));
    }
}
