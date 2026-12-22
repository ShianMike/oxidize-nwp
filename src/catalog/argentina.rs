//! SMN Argentina's deterministic WRF archive.
use super::*;

pub(crate) const ROOT: &str = "https://smn-ar-wrf.s3.amazonaws.com/";

pub(super) fn model() -> Model {
    Model::new(
        "wrf-ar", "WRF Argentina 4 km", "SMN Argentina",
        "https://odp-aws-smn.github.io/documentation_wrf_det_en/",
        &["01H", "10M", "24H"], resolve,
    )
    .aliases(&["smn-wrf", "wrfdetar"])
    .lead(72, 1)
    .note("NetCDF. 10M groups subhourly steps by forecast hour. For 24H use multiples of 24 for the UTC day offset. The first and last days vary by cycle and archive date.")
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let lead = if q.product == "24H" {
        ensure!(
            q.hour.is_multiple_of(24),
            "WRF daily files use 24-hour lead intervals"
        );
        ensure!(
            q.hour < 72 || q.run.hour() >= 12,
            "day 3 requires a 12 or 18 UTC cycle"
        );
        q.hour / 24
    } else {
        q.hour
    };
    let dir = q.run.format("%Y/%m/%d/%H");
    let file = format!(
        "WRFDETAR_{}_{}_{}_{lead:03}.nc",
        q.product,
        q.date(),
        q.cycle()
    );
    Ok(vec![
        Source::new("aws", format!("{ROOT}DATA/WRF/DET/{dir}/{file}")).format(Format::Netcdf),
    ])
}
