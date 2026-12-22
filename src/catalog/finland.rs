//! FMI Binary Download Service. Each request identifies one cycle, variable,
//! forecast time and optional bounding box. The server returns a new stream.
use super::*;
use crate::Location;

const DOCS: &str = "https://en.ilmatieteenlaitos.fi/open-data-manual-forecast-models";
const PRODUCTS: List = &["grib2", "netcdf"];
const HARMONIE: List = &[
    "Temperature",
    "Pressure",
    "GeopHeight",
    "DewPoint",
    "Humidity",
    "WindDirection",
    "WindSpeedMS",
    "WindUMS",
    "WindVMS",
    "PrecipitationAmount",
    "CAPE",
    "TotalCloudCover",
    "LowCloudCover",
    "MediumCloudCover",
    "HighCloudCover",
    "RadiationGlobal",
    "Visibility",
    "WindGust",
    "RadiationGlobalAccumulation",
    "RadiationNetSurfaceLWAccumulation",
    "RadiationNetSurfaceSWAccumulation",
    "RadiationSWAccumulation",
];
const NEMO: List = &[
    "TemperatureSea",
    "Salinity",
    "SeaWaterVelocityU",
    "SeaWaterVelocityV",
];
const WAM: List = &["SigWaveHeight", "WaveDirection", "SigWaveHeightSwell0"];

pub(super) fn variables(id: &str, product: &str) -> List {
    match id {
        "fmi-harmonie" => HARMONIE,
        "fmi-nemo" => NEMO,
        "fmi-wam" if product == "netcdf" => &WAM[..2],
        "fmi-wam" => WAM,
        _ => &[],
    }
}

pub(super) fn models() -> Vec<Model> {
    let model = |id, name| {
        Model::new(id, name, "FMI", DOCS, PRODUCTS, resolve).options(&["variable", "region"])
    };
    vec![
        model("fmi-harmonie","HARMONIE Scandinavia surface").aliases(&["harmonie-fmi"]).cycles(THREE).lead(66,1)
            .note("One variable per response, default Temperature. Use --region west_south_east_north or full. Short run retention."),
        model("fmi-nemo","NEMO Baltic Sea surface").aliases(&["nemo-fmi"]).cycles(TWICE).lead(120,1)
            .note("Surface level only. Default TemperatureSea. Use --region west_south_east_north or full."),
        model("fmi-wam","WAM Baltic Sea waves").aliases(&["wam-fmi"]).lead(66,1).first(6)
            .note("Default SigWaveHeight. Use --region west_south_east_north or full."),
    ]
}

// The geographic envelope can include masked cells near the projected edges.
pub(crate) fn bounds(id: &str) -> Option<[f64; 4]> {
    match id {
        "fmi-harmonie" => Some([-18.118180, 49.765786, 54.237, 75.227024]),
        "fmi-nemo" => Some([9.041, 53.025, 30.291, 65.875]),
        "fmi-wam" => Some([2.708762, 53., 36.2, 66.838964]),
        _ => None,
    }
}

/// Use coarse boxes to avoid sending individual coordinates to the provider.
/// Leave space for surrounding cells and for rotation of the native axes.
pub(super) fn region(id: &str, sites: &[Location]) -> Result<Option<String>> {
    let Some([west, south, east, north]) = bounds(id) else {
        return Ok(None);
    };
    let (mut w, mut s, mut e, mut n) = (east, north, west, south);
    for loc in sites {
        let x = (loc.longitude + 180.).rem_euclid(360.) - 180.;
        let y = loc.latitude;
        ensure!(
            (west..=east).contains(&x) && (south..=north).contains(&y),
            "location {:?} is outside the {id} envelope",
            loc.id
        );
        w = w.min(x);
        s = s.min(y);
        e = e.max(x);
        n = n.max(y);
    }
    // Servers clip between the SW and NE corner pixels. Near boundaries,
    // or when the sites are far apart, keep the original complete grid.
    if e - w > 1.
        || n - s > 0.5
        || w - west < 2.5
        || east - e < 2.5
        || s - south < 1.5
        || north - n < 1.5
    {
        return Ok(Some("full".into()));
    }
    let x = ((w + e) * 0.5).round() as i32;
    let y = ((s + n) * 0.5).round() as i32;
    Ok(Some(format!("{}_{}_{}_{}", x - 2, y - 1, x + 2, y + 1)))
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let producer = match q.model.as_str() {
        "fmi-harmonie" => "harmonie_scandinavia_surface",
        "fmi-nemo" => "nemo",
        "fmi-wam" => "wam",
        _ => unreachable!(),
    };
    let variable = central::code(q, variables(&q.model, &q.product)[0])?;
    let fmt = "%Y-%m-%dT%H:00:00Z";
    let run = q.run.format(fmt);
    let valid = q.valid_time()?.format(fmt).to_string();
    let mut url = format!(
        "https://opendata.fmi.fi/download?producer={producer}&param={variable}&origintime={run}&starttime={valid}&endtime={valid}&format={}&levels=0",
        q.product
    );
    if q.product == "netcdf" {
        url.push_str("&projection=EPSG:4326");
    }
    if !q.region.is_empty() && q.region != "full" {
        let v = q
            .region
            .split('_')
            .map(str::parse::<f64>)
            .collect::<Result<Vec<_>, _>>()?;
        let [w, s, e, n] = v.as_slice() else {
            bail!("FMI region must be west_south_east_north")
        };
        ensure!(
            (-180.0..=180.).contains(w)
                && (-90.0..=90.).contains(s)
                && e > w
                && n > s
                && *e <= 180.
                && *n <= 90.,
            "invalid FMI region"
        );
        let [west, south, east, north] = bounds(&q.model).context("unknown grid")?;
        ensure!(
            *e > west && *w < east && *s < north && *n > south,
            "region outside FMI forecast grid"
        );
        url.push_str(&format!("&bbox={w},{s},{e},{n}"));
    }
    let mut src = Source::new("fmi", url);
    src.generated = true;
    if q.product == "netcdf" {
        src.format = Format::Netcdf;
    } else {
        src.single_message = true;
        src.expected_run = Some(q.run);
    }
    Ok(vec![src])
}
