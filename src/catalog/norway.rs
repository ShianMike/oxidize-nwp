//! MET Norway reanalyses, hindcasts and marine forecasts. Preserve the
//! provider's distinction between initialization time and file time.
use super::*;
use chrono::Datelike;
use nordic::ROOT;

const DOCS: &str = "https://thredds.met.no/thredds/catalog/metno.html";
const NORA10: List = &[
    "ta_2m",
    "ta_10m",
    "ta_30m",
    "td_10m",
    "td_30m",
    "hur_2m",
    "pr",
    "ps",
    "psl",
    "albedo",
    "cloudcov",
    "fog",
    "heatfluxes",
    "rls",
    "rss",
    "sic",
    "sn",
    "tos",
    "ts_0m",
    "th_850hPa",
    "th_925hPa",
    "winddir_10m",
    "windspeed_10m",
    "xy_wind_10m",
    "xywind_850hPa",
    "xywind_925hPa",
    "z1000",
    "z500",
    "z850",
    "z925",
    "windspeed_030m",
    "windspeed_050m",
    "windspeed_080m",
    "windspeed_100m",
    "windspeed_150m",
    "windspeed_200m",
    "winddir_030m",
    "winddir_050m",
    "winddir_080m",
    "winddir_150m",
    "winddir_200m",
];
const WW3: List = &["wave", "poi", "c0", "c1", "c2", "c3", "c4", "c5"];

pub(super) fn models() -> Vec<Model> {
    let file = |id, name, products: List| {
        Model::new(id, name, "MET Norway", DOCS, products, resolve)
            .cycles(&[0])
            .lead(0, 1)
    };
    let monthly = |id, name, products| {
        file(id, name, products)
            .archived()
            .note("Monthly NetCDF. Use the first day at 00 UTC.")
    };
    vec![
        file(
            "nora3",
            "NORA3 AROME 3 km hindcast",
            &["fp", "model", "sfx", "full-sfx"],
        )
        .cycles(SYNOPTIC)
        .first(3)
        .lead(9, 1)
        .archived()
        .note("Hourly fp at f003–009. Model and sfx at f003/006/009, full-sfx at f006."),
        monthly(
            "nora3-atmos",
            "NORA3 atmospheric subsets",
            &["hourly", "3hourly", "wind", "wind-150m", "hourly-v1"],
        ),
        monthly(
            "nora3-wave",
            "NORA3 wave subsets",
            &["wave", "time-unlimited"],
        ),
        file("nora3-ocean", "NORA3 ocean 2.4 km", &["surface", "zdepth"])
            .archived()
            .note("Daily subsets for 2017 and 2018."),
        file("nora3-sealevel", "NORA3 sea level", &["zeta"])
            .archived()
            .note("Annual NetCDF. Use January 1 at 00 UTC, e.g. 2010010100."),
        monthly("nora10", "NORA10 atmospheric hindcast", NORA10)
            .note("Monthly fields with different end dates. Sample all fields at 2010010100."),
        file("nora10ei-annual","NORA10EI annual wave hindcast",&["wam","time"]).archived()
            .note("Use January 1 at 00 UTC, 1979–2017."),
        file("nora10ei", "NORA10EI wave hindcast", &["wam"])
            .archived()
            .note("Files start on day 1, 11 and 21 at 00 UTC, 1979–2017."),
        file(
            "nora10ei-wind",
            "NORA10EI winds",
            &["030m", "050m", "080m", "150m", "200m"],
        )
        .archived()
        .note("Annual wind speed by height. Use January 1 at 00 UTC, 1979–2017."),
        monthly("norac-wave", "NORAC WAVEWATCH III", &["field", "spec"]),
        file(
            "windsurfer",
            "MyWave WAM 3 km hindcast",
            &["wave", "spectra"],
        )
        .archived(),
        file(
            "norkyst-v3",
            "NorKyst coastal ocean v3",
            &["zdepth", "sdepth", "160-zdepth", "160-sdepth"],
        )
        .archived()
        .options(&["member"])
        .note("Daily analyses. 800 m member 0, also 70/71 at z-depth. 160 m members 70/71."),
        file("norshelf", "NorShelf ocean analyses", &["avg", "qck"]).archived(),
        file("barents-eps","Barents Sea 2.5 km surface ensemble",&["member"])
            .cycles(SYNOPTIC).options(&["member"])
            .note("96 hours per file. Choose member 0–24 at 00 or 12 UTC. Only member 0 at 06 and 18 UTC."),
        file("barents-eps-archive","Barents Sea legacy surface ensemble",&["member","mean","std"])
            .cycles(SYNOPTIC).options(&["member"]).archived()
            .note("Sample 2025010100. Six members per cycle, starting with the UTC hour. Daily statistics at 00 UTC."),
        file(
            "barents-depth",
            "Barents Sea 2.5 km control",
            &["forecast", "analysis"],
        ),
        file("topaz5", "TOPAZ5 Arctic ocean and sea ice", &["hourly"])
            .lead(239, 1)
            .note("Latest base day, one file per valid hour. Set the lead from 0 to 239."),
        file("aice-v2", "MET Arctic sea ice v2", &["ice"]).cycles(&[12]),
        file("ww3-4km", "MET WAVEWATCH III 4 km", WW3)
            .cycles(SYNOPTIC)
            .note("Rolling wave fields, point spectra and six spectral groups."),
        file("ww3-4km-archive", "MET WAVEWATCH III 4 km archive", WW3)
            .cycles(SYNOPTIC)
            .archived(),
        file(
            "mywave-wam3",
            "MyWave WAM 3 km forecast",
            &["wave", "spectra"],
        )
        .cycles(&[6, 18]),
        file(
            "mywave-wam800",
            "MyWave WAM 800 m with currents",
            &[
                "finnmark",
                "nordnorge",
                "midtnorge",
                "vestlandet",
                "skagerak",
                "finnmark-an",
                "nordnorge-an",
                "midtnorge-an",
                "vestlandet-an",
                "skagerak-an",
            ],
        )
        .cycles(&[18])
        .note("Choose a region for forecasts. Products ending in -an are analyses."),
    ]
}

pub(super) fn scheduled(id: &str, run: DateTime<Utc>) -> bool {
    match id {
        "nora3-atmos" | "nora3-wave" | "nora10" | "norac-wave" => run.day() == 1,
        "nora10ei" => matches!(run.day(), 1 | 11 | 21),
        "nora3-sealevel" | "nora10ei-wind" | "nora10ei-annual" => run.ordinal() == 1,
        _ => true,
    }
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let p = q.product.as_str();
    let date = q.date();
    let ym = q.run.format("%Y%m");
    let year = q.run.year();
    let folder = q.run.format("%Y/%m/%d");
    let month = q.run.format("%Y/%m");
    let stamp = q.run.format("%Y%m%dT%HZ");
    let path = match q.model.as_str() {
        "nora3" => {
            let suffix = match p {
                "fp" => "_fp",
                "model" | "sfx" => {
                    ensure!(q.hour.is_multiple_of(3), "{p} requires f003, f006 or f009");
                    if p == "model" { "" } else { "_sfx" }
                }
                _ => {
                    ensure!(q.hour == 6, "full-sfx requires f006");
                    "_full_sfx"
                }
            };
            format!(
                "nora3/{folder}/{}/fc{}_{:03}{suffix}.nc",
                q.cycle(),
                q.run_id(),
                q.hour
            )
        }
        "nora3-atmos" => {
            let (dir, stem, suffix) = match p {
                "hourly" => ("atm_hourly_v2", "arome3km_1hr", ""),
                "hourly-v1" => ("atm_hourly", "arome3km_1hr", ""),
                "3hourly" => ("atm_3hourly", "arome3km_3hr", ""),
                "wind" => ("wind_hourly_v2", "arome3kmwind_1hr", ""),
                _ => ("wind_hourly_v2", "arome3kmwind_1hr", "_150m"),
            };
            format!("nora3_subset_atmos/{dir}/{stem}_{ym}{suffix}.nc")
        }
        "nora3-wave" => {
            let (dir, extra) = if p == "wave" {
                ("wave", "")
            } else {
                ("wave_tser", "_time_unlimited")
            };
            format!("nora3_subset_wave/{dir}/{ym}_NORA3wave_sub{extra}.nc")
        }
        "nora3-ocean" => format!("nora3_subset_ocean/{p}/{month}/ocean_{p}_2_4km-{date}.nc"),
        "nora3-sealevel" => format!("nora3_subset_sealevel/sealevel/zeta_nora3era5_N4_{year}.nc"),
        "nora10" => {
            let group = match p.split_once('_') {
                Some((kind @ ("windspeed" | "winddir"), height)) if height != "10m" => {
                    let dir = if kind == "windspeed" {
                        "windinlevels"
                    } else {
                        "winddirinlevels"
                    };
                    format!("{dir}/{height}")
                }
                _ => p.to_owned(),
            };
            format!("nora10/{group}/{p}_{ym}.nc")
        }
        "nora10ei-annual" => {
            let suffix = if p == "wam" { "" } else { "_time" };
            format!("nora10ei/annual/wam10ei_{year}{suffix}.nc")
        }
        "nora10ei" => format!("nora10ei/wam10ei_{date}.nc"),
        "nora10ei-wind" => format!("nora10ei_wind/annual/{p}/windspeed_{p}_{year}.nc4"),
        "norac-wave" => {
            let prefix = if p == "field" { "ww3" } else { "ww3_spec" };
            format!("norac_wave/{p}/{prefix}.{ym}.nc")
        }
        "windsurfer" if p == "wave" => {
            format!("windsurfer/mywavewam3km_files/{month}/{date}_MyWam3km_hindcast.nc")
        }
        "windsurfer" => format!("windsurfer/mywavewam3km_spectra/{month}/SPC{date}00.nc"),
        "norkyst-v3" => {
            let (scale, depth) = p.split_once('-').unwrap_or(("800", p));
            let dir = if depth == "zdepth" { "his" } else { "sdh" };
            let choices: &[u16] = match (scale, depth) {
                ("160", _) => &[70, 71],
                (_, "zdepth") => &[0, 70, 71],
                _ => &[0],
            };
            let member = q.member_id(choices[0], 71)?;
            ensure!(
                choices.contains(&member),
                "choose a member from {choices:?} for {p}"
            );
            format!(
                "fou-hi/norkystv3_{dir}_files/{folder}/norkyst{scale}_his_{depth}_{stamp}_m{member:02}_AN.nc"
            )
        }
        "norshelf" => format!("sea_norshelf_files/{month}/norshelf_{p}_an_{stamp}.nc"),
        "barents-eps" | "barents-eps-archive" => {
            let base = format!("fou-hi/barents_eps_surface/{folder}");
            let cycle = q.cycle();
            if q.model == "barents-eps" {
                let member = q.member_id(0, if TWICE.contains(&q.run.hour()) { 24 } else { 0 })?;
                format!("{base}/T{cycle}Z/barents2500_his_sfc_{stamp}_m{member:02}_96h.nc")
            } else if p == "member" {
                let first = q.run.hour() as u16;
                let member = q.member_id(first, first + 5)?;
                format!("{base}/T{cycle}Z/barents_sfc_{stamp}m{member:02}.nc")
            } else {
                ensure!(
                    q.member.is_empty(),
                    "ensemble statistics do not accept a member"
                );
                format!("{base}/barents2500_his_sfc_{date}_ens{p}_96h.nc")
            }
        }
        "barents-depth" => {
            let kind = if p == "forecast" { "FC" } else { "AN" };
            format!("fou-hi/barents_eps_zdepth/barents2500_his_zdepth_{stamp}_ctrl_{kind}.nc")
        }
        "topaz5" => {
            let valid = q.valid_time()?.format("%Y%m%dT%H").to_string();
            format!(
                "fou-hi/topaz5-arc-1hr_files/{valid}_hr-metno-MODEL-topaz5-ARC-b{date}-fv02.0.nc"
            )
        }
        "aice-v2" => format!("aice_v2_files/METAICE_v2_{date}T120000Z.nc"),
        "ww3-4km" | "ww3-4km-archive" => {
            let base = if q.model == "ww3-4km" {
                "ww3_4km_latest_files/ww3".into()
            } else {
                format!("ww3_4km_archive_files/{folder}/ww3_4km")
            };
            let extra = if p == "wave" {
                String::new()
            } else {
                format!("_{}_SPC", p.to_ascii_uppercase())
            };
            format!("{base}{extra}_{stamp}.nc")
        }
        "mywave-wam3" => {
            let kind = if p == "wave" { "WAVE" } else { "SPC" };
            format!("fou-hi/mywavewam3_latest/MyWave_wam3_{kind}_{stamp}.nc")
        }
        "mywave-wam800" => {
            let (p, kind) = p
                .strip_suffix("-an")
                .map_or((p, "fc"), |region| (region, "an"));
            format!(
                "fou-hi/mywavewam800{}_currhf/mywavewam800_{p}.{kind}.{}.nc",
                &p[..1],
                q.run_id()
            )
        }
        _ => bail!("unknown MET Norway collection"),
    };
    Ok(vec![
        Source::new("met", format!("{ROOT}fileServer/{path}")).format(Format::Netcdf),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    fn q(id: &str, date: &str, h: u16) -> Query {
        Query::new(id, date.parse().unwrap(), h)
    }

    #[test]
    fn hindcast_cadence_and_product_specific_leads() {
        let base = "2025-01-01T00:00:00Z";
        assert!(
            q("nora3", base, 4).resolve().unwrap()[0]
                .url
                .ends_with("/nora3/2025/01/01/00/fc2025010100_004_fp.nc")
        );
        assert!(q("nora3", base, 4).product("model").resolve().is_err());
        assert!(q("nora3", base, 9).product("full-sfx").resolve().is_err());
        assert!(
            q("nora3", base, 6).product("full-sfx").resolve().unwrap()[0]
                .url
                .ends_with("006_full_sfx.nc")
        );
        assert!(q("nora10", "2010-01-02T00:00:00Z", 0).resolve().is_err());
        assert!(q("nora10ei", "2010-01-11T00:00:00Z", 0).resolve().is_ok());
        assert!(q("nora10ei", "2010-01-31T00:00:00Z", 0).resolve().is_err());
        assert!(
            q("nora10ei-wind", "2010-02-01T00:00:00Z", 0)
                .resolve()
                .is_err()
        );
        assert!(
            q("nora10", "2010-01-01T00:00:00Z", 0)
                .product("winddir_030m")
                .resolve()
                .unwrap()[0]
                .url
                .ends_with("winddirinlevels/030m/winddir_030m_201001.nc")
        );
    }
    #[test]
    fn marine_base_day_and_member_constraints() {
        let base = "2026-12-31T00:00:00Z";
        assert!(
            q("topaz5", base, 25).resolve().unwrap()[0]
                .url
                .ends_with("20270101T01_hr-metno-MODEL-topaz5-ARC-b20261231-fv02.0.nc")
        );
        assert!(q("topaz5", base, 240).resolve().is_err());
        assert!(q("barents-eps", base, 0).member("24").resolve().is_ok());
        assert!(
            q("barents-eps", "2026-12-20T06:00:00Z", 0)
                .member("1")
                .resolve()
                .is_err()
        );
        assert!(
            q("barents-eps-archive", "2025-01-01T18:00:00Z", 0)
                .member("23")
                .resolve()
                .unwrap()[0]
                .url
                .ends_with("T18Z/barents_sfc_20250101T18Zm23.nc")
        );
        assert!(
            q("barents-eps-archive", base, 0)
                .member("1")
                .product("mean")
                .resolve()
                .is_err()
        );
        assert!(
            q("norkyst-v3", base, 0)
                .product("160-zdepth")
                .member("0")
                .resolve()
                .is_err()
        );
    }
}
