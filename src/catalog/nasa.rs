//! NASA GMAO forecasts and analyses on the public NCCS data portal.
use super::*;
use chrono::Months;

pub(crate) const ROOT: &str = "https://portal.nccs.nasa.gov/datashare/gmao/";
const FP: &str = "https://portal.nccs.nasa.gov/datashare/gmao/geos-fp/";
const CF: &str = "https://gmao.gsfc.nasa.gov/gmao-products/geos-cf/data-access_geos-cf/";

const FORECAST: List = &[
    "tavg1_2d_slv_Nx",
    "inst1_2d_hwl_Nx",
    "inst1_2d_lfo_Nx",
    "inst1_2d_smp_Nx",
    "inst1_2d_wwi_Nx",
    "inst3_2d_met_Nx",
    "inst3_2d_smp_Nx",
    "inst3_3d_aer_Np",
    "inst3_3d_aer_Nv",
    "inst3_3d_asm_Cp",
    "inst3_3d_asm_Np",
    "inst3_3d_asm_Nv",
    "inst3_3d_chm_Np",
    "inst3_3d_ext_Np",
    "inst3_3d_tag_Np",
    "inst_30mn_met_c0720sfc",
    "tavg1_2d_flx_Nx",
    "tavg1_2d_lfo_Nx",
    "tavg1_2d_lnd_Nx",
    "tavg1_2d_rad_Nx",
    "tavg3_2d_adg_Nx",
    "tavg3_2d_aer_Nx",
    "tavg3_2d_smp_Nx",
    "tavg3_3d_asm_Nv",
];
const ASSIMILATION: List = &[
    "tavg1_2d_slv_Nx",
    "inst1_2d_lfo_Nx",
    "inst1_2d_smp_Nx",
    "inst3_2d_asm_Nx",
    "inst3_2d_smp_Nx",
    "inst3_3d_aer_Nv",
    "inst3_3d_asm_Np",
    "inst3_3d_asm_Nv",
    "inst3_3d_chm_Nv",
    "inst_1hr_ctm_c0720_v72",
    "tavg1_2d_flx_Nx",
    "tavg1_2d_lfo_Nx",
    "tavg1_2d_lnd_Nx",
    "tavg1_2d_mdt_Nx",
    "tavg1_2d_ocn_Nx",
    "tavg1_2d_rad_Nx",
    "tavg3_2d_adg_Nx",
    "tavg3_2d_aer_Nx",
    "tavg3_2d_chm_Nx",
    "tavg3_2d_smp_Nx",
    "tavg3_3d_asm_Nv",
    "tavg3_3d_cld_Nv",
    "tavg3_3d_lsf_Ne",
    "tavg3_3d_lsf_Nv",
    "tavg3_3d_mst_Ne",
    "tavg3_3d_mst_Nv",
    "tavg3_3d_nav_Ne",
    "tavg3_3d_nav_Nv",
    "tavg3_3d_odt_Nv",
    "tavg3_3d_qdt_Nv",
    "tavg3_3d_rad_Nv",
    "tavg3_3d_tdt_Nv",
    "tavg3_3d_trb_Ne",
    "tavg3_3d_udt_Nv",
    "tavg_1hr_ctm_c0720_v72",
];

pub(super) fn models() -> Vec<Model> {
    let entry =
        |id, name, docs, products: List| Model::new(id, name, "NASA GMAO", docs, products, resolve);
    vec![
        entry("geos-fp","GEOS Forward Processing forecast",FP,FORECAST).lead(240,1).options(&["level"])
            .note("Forecast horizons at 00/06/12/18 UTC are 240/30/120/30 h. For averages use the end of the interval. inst_30mn accepts -l 0 or 30 minutes."),
        entry("geos-fp-das","GEOS Forward Processing assimilation",FP,ASSIMILATION).cycles(&[]).lead(0,1)
            .note("Use the start hour of the averaging interval or the observation hour for instantaneous products. Three-hourly collections require hours divisible by three."),
        entry("geos-cf","GEOS Composition Forecast v2",CF,&["aqc","chm-p23","chm","ems","ghg","htf","met-p23","met","sat","xgc"])
            .cycles(&[9]).lead(120,1).options(&["level"])
            .note("09 UTC. Hourly means use the end of the interval. htf takes a minute offset of 0, 15, 30 or 45 with -l. Default 15."),
        entry("geos-cf-ana","GEOS Composition Forecast v2 analysis",CF,&["aqc","chm-p23","chm-v72","chm","ems","ghg","htf","met-p23","met-v72","met","oxi","sat","str","xgc"])
            .cycles(&[]).lead(0,1).options(&["level"])
            .note("Select the start hour for hourly means. htf accepts -l 0, 15, 30 or 45 minutes. Default 0."),
        Model::new("geos-s2s","GEOS Subseasonal to Seasonal v3","NASA GMAO",
            "https://gmao.gsfc.nasa.gov/gmao-products/geos-s2s-3/overview_geos-s2s-3/",
            &["subc","nmme","atm-river","pm25"],seasonal)
            .aliases(&["geos-s2s-3"]).cycles(&[0]).lead(0,1).archived().options(&["member","variable"])
            .note("Use an explicit issue date. Defaults are tas_2m for SubC, z500 for monthly NMME and H500 for atmospheric rivers. pm25 selects the ensemble mean anomaly. Check the available dates with discover gmao geos-s2s-3/NRT/."),
    ]
}

fn seasonal(q: &Query) -> Result<Vec<Source>> {
    let date = q.date();
    let year = q.run.format("%Y");
    let ym = q.run.format("%Y%m");
    let month = q.run.format("%b").to_string().to_ascii_lowercase();
    let file = |name: &str, path: String| {
        Source::new(name, format!("{ROOT}geos-s2s-3/NRT/{path}")).format(Format::Netcdf)
    };
    let var = |fallback: &str| {
        if q.variable.is_empty() {
            fallback.to_owned()
        } else {
            q.variable.clone()
        }
    };
    let path = match q.product.as_str() {
        "subc" => format!(
            "SubC/{date}/{}_GMAOGEOS_{date}_ens{:02}.nc4",
            var("tas_2m"),
            q.member_id(1, 5)?
        ),
        "nmme" => {
            let base = format!(
                "NMME/monthly/{month}{year}/{}.NASA_GEOS-S2S-3.{ym}.ens{:02}.nc",
                var("z500"),
                q.member_id(1, 40)?
            );
            // NCCS publishes either extension, depending on the issue month.
            return Ok(vec![
                file("nccs", base.clone()),
                file("nccs-nc4", format!("{base}4")),
            ]);
        }
        "atm-river" => {
            let issue = q
                .run
                .checked_add_months(Months::new(1))
                .context("invalid issue month")?
                .format("%Y%b")
                .to_string()
                .to_ascii_lowercase();
            let field = var("H500");
            ensure!(
                matches!(field.as_str(), "H500" | "UFLXQV" | "VFLXQV"),
                "choose H500, UFLXQV or VFLXQV"
            );
            format!(
                "AtmRiver/{issue}/{field}_{date}_ens{:02}.nc4",
                q.member_id(1, 15)?
            )
        }
        "pm25" => {
            ensure!(
                q.member.is_empty() && q.variable.is_empty(),
                "PM25 is an ensemble mean anomaly"
            );
            format!("PM25/{year}/PM25_anom.{year}{month}.ensmean.nc4")
        }
        _ => unreachable!(),
    };
    Ok(vec![file("nccs", path)])
}

fn cf_product(p: &str) -> Result<String> {
    let (field, interval, levels) = match p {
        "aqc" | "chm" | "ems" | "met" | "xgc" => (p, "tavg_1hr", "slv"),
        "chm-p23" | "met-p23" => (&p[..3], "inst_1hr", "p23"),
        "chm-v72" | "met-v72" => (&p[..3], "inst_1hr", "v72"),
        "oxi" | "sat" => (p, "inst_1hr", "v72"),
        "str" => (p, "inst_1hr", "p28"),
        "ghg" => (p, "inst_3hr", "v72"),
        "htf" => (p, "inst_15mn", "slv"),
        _ => bail!("unknown GEOS-CF collection"),
    };
    Ok(format!("{field}_{interval}_glo_L1440x721_{levels}"))
}

// The file name contains a centre time for averaged data. Forecast leads
// select completed intervals. An analysis hour selects a starting interval.
pub(super) fn time(q: &Query, m: &Model) -> Result<DateTime<Utc>> {
    let p = if q.product.is_empty() {
        m.products[0]
    } else {
        &q.product
    };
    let forecast = matches!(m.id, "geos-fp" | "geos-cf");
    let cf = m.id.starts_with("geos-cf");
    let three = p.starts_with("inst3") || p.starts_with("tavg3") || p == "ghg";
    let mean = p.starts_with("tavg") || (cf && cf_product(p)?.contains("_tavg_"));
    let hour = if forecast {
        u32::from(q.hour)
    } else {
        q.run.hour()
    };
    ensure!(
        !three || hour.is_multiple_of(3),
        "collection requires a three-hour interval"
    );
    let mut minutes = i64::from(q.hour) * 60;
    if p == "htf" || p.starts_with("inst_30mn") {
        let minute = if q.level.is_empty() {
            if p == "htf" && forecast { 15 } else { 0 }
        } else {
            q.level.parse::<u8>()?
        };
        let step = if p == "htf" { 15 } else { 30 };
        ensure!(
            minute < 60 && minute.is_multiple_of(step),
            "expected minutes in steps of {step}"
        );
        minutes += i64::from(minute);
    } else {
        ensure!(
            q.level.is_empty(),
            "only subhourly GEOS fields accept a minute offset"
        );
    }
    if forecast {
        let max = if cf {
            120
        } else {
            match q.run.hour() {
                0 => 240,
                12 => 120,
                _ => 30,
            }
        };
        ensure!(
            minutes <= max * 60,
            "forecast ends at {max} hours for this cycle"
        );
        if cf {
            ensure!(minutes > 0, "GEOS-CF forecasts start after initialization");
        }
        if p == "inst3_2d_met_Nx" {
            ensure!(
                TWICE.contains(&q.run.hour()),
                "meteorology collection requires 00 or 12 UTC"
            );
        }
    }
    if mean {
        let half = if three { 90 } else { 30 };
        ensure!(
            !forecast || minutes >= 2 * half,
            "choose the end of a complete averaging interval"
        );
        minutes += if forecast { -half } else { half };
    }
    q.run
        .checked_add_signed(Duration::minutes(minutes))
        .context("GEOS timestamp out of range")
}

fn resolve(q: &Query) -> Result<Vec<Source>> {
    let p = &q.product;
    let t = q.valid_time()?;
    let date = q.run.format("Y%Y/M%m/D%d");
    let run = q.run.format("%Y%m%d_%H");
    let stamp = t.format("%Y%m%d_%H%M");
    let path = match q.model.as_str() {
        "geos-fp" => format!(
            "geos-fp/forecast/{date}/H{}/GEOS.fp.fcst.{p}.{run}%2B{stamp}.V01.nc4",
            q.cycle()
        ),
        "geos-fp-das" => format!("geos-fp/das/{date}/GEOS.fp.asm.{p}.{stamp}.V01.nc4"),
        "geos-cf" => format!(
            "geos-cf/v2/fcst/{date}/GEOS.cf.fcst.{}.{run}z%2B{stamp}z.R0.nc4",
            cf_product(p)?
        ),
        "geos-cf-ana" => format!(
            "geos-cf/v2/ana/{date}/GEOS.cf.ana.{}.{stamp}z.R0.nc4",
            cf_product(p)?
        ),
        _ => unreachable!(),
    };
    Ok(vec![
        Source::new("nccs", format!("{ROOT}{path}")).format(Format::Netcdf),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn seasonal_members_and_next_month_directory() {
        let q = Query::new("geos-s2s", "2026-12-12T00:00:00Z".parse().unwrap(), 0);
        assert!(
            q.resolve().unwrap()[0]
                .url
                .ends_with("20261212/tas_2m_GMAOGEOS_20261212_ens01.nc4")
        );
        assert!(q.clone().member("6").resolve().is_err());
        assert!(
            q.clone().product("atm-river").resolve().unwrap()[0]
                .url
                .contains("/2027jan/H500_20261212_")
        );
        let monthly = q.clone().product("nmme").member("40").resolve().unwrap();
        assert_eq!(monthly.len(), 2);
        assert!(
            monthly[1]
                .url
                .ends_with("dec2026/z500.NASA_GEOS-S2S-3.202612.ens40.nc4")
        );
        assert!(q.product("pm25").member("1").resolve().is_err());
    }
    #[test]
    fn averages_and_instantaneous_fields_use_provider_timestamps() {
        let run = "2026-12-31T12:00:00Z".parse().unwrap();
        let q = Query::new("geos-fp", run, 15).product("tavg3_2d_aer_Nx");
        assert_eq!(
            q.valid_time().unwrap().to_rfc3339(),
            "2027-01-01T01:30:00+00:00"
        );
        assert!(
            q.resolve().unwrap()[0]
                .url
                .ends_with("20261231_12%2B20270101_0130.V01.nc4")
        );
        assert!(Query::new("geos-fp", run, 121).resolve().is_err());
        assert!(
            Query::new("geos-fp", run, 4)
                .product("inst3_3d_asm_Np")
                .resolve()
                .is_err()
        );
        assert!(
            Query::new("geos-fp-das", run, 0).resolve().unwrap()[0]
                .url
                .ends_with("20261231_1230.V01.nc4")
        );
        assert!(Query::new("geos-fp", run, 1).level("30").resolve().is_err());
    }
    #[test]
    fn composition_forecast_minutes_and_three_hour_intervals() {
        let run = "2026-12-18T09:00:00Z".parse().unwrap();
        let q = Query::new("geos-cf", run, 0).product("htf");
        assert!(
            q.resolve().unwrap()[0]
                .url
                .ends_with("20261218_09z%2B20261218_0915z.R0.nc4")
        );
        assert!(q.clone().level("5").resolve().is_err());
        assert!(q.level("0").resolve().is_err());
        assert!(
            Query::new("geos-cf", run, 2)
                .product("ghg")
                .resolve()
                .is_err()
        );
        assert!(
            Query::new("geos-cf", run, 1).resolve().unwrap()[0]
                .url
                .contains("aqc_tavg_1hr_glo_L1440x721_slv.20261218_09z%2B20261218_0930z")
        );
    }
}
