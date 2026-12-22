//! Combined grids retain the exact statistic and interval in their file names.
use super::*;

pub(super) const MONTHS: List = &["1m", "2m", "3m", "4m", "5m", "6m", "7m"];
const SREF: List = &[
    "212-3h-mean",
    "212-3h-spread",
    "212-3h-prob",
    "212-3h-min",
    "212-3h-max",
    "212-3h-mod",
    "212-3h-p10",
    "212-3h-p25",
    "212-3h-p50",
    "212-3h-p75",
    "212-3h-p90",
    "212-1h-mean",
    "212-1h-spread",
    "212-1h-prob",
    "212-1h-min",
    "212-1h-max",
    "212-1h-mod",
    "212-1h-p10",
    "212-1h-p25",
    "212-1h-p50",
    "212-1h-p75",
    "212-1h-p90",
    "132-3h-mean",
    "132-3h-spread",
    "132-3h-prob",
    "132-3h-min",
    "132-3h-max",
    "132-3h-mod",
    "132-3h-p10",
    "132-3h-p25",
    "132-3h-p50",
    "132-3h-p75",
    "132-3h-p90",
    "216-3h-mean",
    "216-3h-spread",
    "216-3h-prob",
    "216-3h-min",
    "216-3h-max",
    "216-3h-mod",
    "216-3h-p10",
    "216-3h-p25",
    "216-3h-p50",
    "216-3h-p75",
    "216-3h-p90",
];
const NCEP: &str = "https://nomads.ncep.noaa.gov/pub/data/nccf/com/";
pub(super) fn models() -> Vec<Model> {
    vec![
        Model::new("href-ensemble","HREF combined ensemble grids, CONUS","NOAA",
             "https://www.emc.ncep.noaa.gov/users/meg/href/", &["mean","avrg","pmmn","lpmm","prob","sprd","eas","ffri"],resolve)
            .cycles(TWICE).first(1).lead(48,1).archived()
            .note("Historical combined grids. Set OXINWP_HREF_ROOT to a preserved HTTPS archive. NOMADS retention has expired."),
        Model::new("sref-ensemble","SREF combined ensemble grids","NOAA",
             "https://www.nco.ncep.noaa.gov/pmb/products/sref/",SREF,resolve)
            .aliases(&["sref"]).cycles(&[3,9,15,21]).lead(0,1).archived()
            .note("Set OXINWP_SREF_ROOT to a preserved HTTPS archive. Products encode grid, interval and statistic. Each file spans multiple lead times."),
        Model::new("mmsf","IFS seasonal multi-model stream, monthly forecast","ECMWF",
             "https://confluence.ecmwf.int/pages/viewpage.action?pageId=663003981",MONTHS,resolve)
            .cycles(&[0]).lead(0,1)
            .note("First of the month at 00 UTC. Valid time denotes the end of the selected month. Public paths unconfirmed. Set OXINWP_MMSF_ROOT for a mirror.")
    ]
}

/// A mirror replaces the default root. It must contain the provider's relative paths.
pub(super) fn root(key: &str, default: &str) -> Result<(String, bool)> {
    match std::env::var(key) {
        Ok(raw) => Ok((
            crate::auth::https_directory(&raw)
                .with_context(|| format!("invalid {key}"))?
                .into(),
            true,
        )),
        Err(std::env::VarError::NotPresent) => Ok((default.into(), false)),
        Err(_) => bail!("invalid {key}"),
    }
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let (d, c, p) = (q.date(), q.cycle(), q.product.as_str());
    if q.model == "mmsf" {
        let path = format!("{d}/00z/ifs/0p25/mmsf/{d}000000-{p}-mmsf-fc");
        let (base, custom) = root("OXINWP_MMSF_ROOT", "https://data.ecmwf.int/forecasts/")?;
        let entry = |name: &str, base: &str| {
            Source::new(name, format!("{base}{path}.grib2")).index(format!("{base}{path}.index"))
        };
        let mut sources = vec![entry(if custom { "mirror" } else { "ecmwf" }, &base)];
        if !custom {
            sources.push(entry(
                "aws",
                "https://ecmwf-forecasts.s3.eu-central-1.amazonaws.com/",
            ));
            sources.push(entry(
                "google",
                "https://storage.googleapis.com/ecmwf-open-data/",
            ));
        }
        return Ok(sources);
    }
    let (key, model, path) = if q.model == "href-ensemble" {
        (
            "OXINWP_HREF_ROOT",
            "href",
            format!("href.{d}/ensprod/href.t{c}z.conus.{p}.f{:02}.grib2", q.hour),
        )
    } else {
        let (grid, rest) = p.split_once('-').context("missing SREF grid")?;
        let (interval, stat) = rest.split_once('-').context("missing SREF interval")?;
        (
            "OXINWP_SREF_ROOT",
            "sref",
            format!("sref.{d}/{c}/ensprod/sref.t{c}z.pgrb{grid}.{stat}_{interval}rly.grib2"),
        )
    };
    let (base, custom) = root(key, &format!("{NCEP}{model}/prod/"))?;
    Ok(vec![
        Source::new(
            if custom { "mirror" } else { "nomads" },
            format!("{base}{path}"),
        )
        .idx(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn archived_statistics_and_month_end() {
        let t = "2026-10-17T00:00:00Z".parse().unwrap();
        let h = Query::new("href-ensemble", t, 7)
            .product("pmmn")
            .resolve()
            .unwrap();
        assert!(
            h[0].url
                .ends_with("/href.20261017/ensprod/href.t00z.conus.pmmn.f07.grib2")
        );
        assert_eq!(h[0].index, Some(format!("{}.idx", h[0].url)));
        let s = Query::new("sref", t + Duration::hours(3), 0).product("212-1h-p75");
        assert!(
            s.resolve().unwrap()[0]
                .url
                .ends_with("/sref.20261017/03/ensprod/sref.t03z.pgrb212.p75_1hrly.grib2")
        );
        assert!(s.product("132-1h-p75").resolve().is_err());
        let end = "2028-03-01T00:00:00Z".parse().unwrap();
        let m = Query::new("mmsf", t, 0)
            .product("3m")
            .at_valid(end)
            .unwrap();
        assert_eq!(m.run_id(), "2027120100");
        assert!(
            m.resolve().unwrap()[0]
                .url
                .ends_with("/20271201/00z/ifs/0p25/mmsf/20271201000000-3m-mmsf-fc.grib2")
        );
        assert_eq!(m.valid_time().unwrap(), end);
        assert!(m.product("8m").resolve().is_err());
    }
}
