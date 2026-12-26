use oxidize_nwp::{Format, Query, Source, ZipMember, models};

fn query(model: &str, hour: u16) -> Query {
    Query::new(model, "2025-01-01T00:00:00Z".parse().unwrap(), hour)
}

#[test]
fn nam_cutoff_applies_to_initialization_only() {
    let nam = oxidize_nwp::model("nam").unwrap();
    let last = "2026-11-03T06:00:00Z".parse().unwrap();
    let retired = "2026-11-03T12:00:00Z".parse().unwrap();
    assert_eq!(nam.last_run, Some(last));
    for (product, key) in [
        ("awphys", "awphys12"),
        ("conusnest.hires", "conusnest.hiresf12"),
    ] {
        let sources = Query::new("nam", last, 12)
            .product(product)
            .resolve()
            .unwrap();
        assert!(
            sources[0]
                .url
                .ends_with(&format!("nam.20261103/nam.t06z.{key}.tm00.grib2"))
        );
        assert!(!nam.scheduled(product, retired));
        let error = Query::new("nam", retired, 0)
            .product(product)
            .resolve()
            .unwrap_err();
        assert!(error.to_string().contains("2026-11-03 06Z"));
    }
    assert!(Query::new("hiresw", retired, 0).resolve().is_ok());
}

#[test]
fn gdex_uses_archived_cycles_and_actual_forecast_spacing() {
    let at = |id: &str, t: &str, h| Query::new(id, t.parse().unwrap(), h);
    for (t, edition) in [("2007-12-06T06:00:00Z", 1), ("2007-12-06T12:00:00Z", 2)] {
        let s = &at("fnl", t, 0).resolve().unwrap()[0];
        assert!(
            s.url
                .contains(&format!("/d083002/grib{edition}/2007/2007.12/"))
        );
        assert!(s.url.ends_with(&format!(".grib{edition}")));
    }
    assert!(at("fnl", "1999-07-30T12:00:00Z", 0).resolve().is_err());
    assert!(
        query("gdas-fnl", 9).resolve().unwrap()[0]
            .url
            .ends_with("gdas1.fnl0p25.2025010100.f09.grib2")
    );
    assert!(query("gdas-fnl", 12).resolve().is_err());
    assert!(
        at("gdas-sflux", "2025-10-14T18:00:00Z", 0)
            .resolve()
            .is_err()
    );
    for (date, aux, h, ok) in [
        ("2022-08-28T18:00:00Z", false, 246, false),
        ("2022-08-29T00:00:00Z", false, 246, true),
        ("2022-08-29T00:00:00Z", true, 246, false),
        ("2022-08-29T00:00:00Z", true, 252, true),
        ("2022-08-29T00:00:00Z", true, 237, true),
        ("2022-08-29T00:00:00Z", false, 243, false),
    ] {
        let q = at("gfs-gdex", date, h).product(if aux { "0p25b" } else { "0p25" });
        assert_eq!(q.resolve().is_ok(), ok, "{q:?}");
    }
    assert!(
        at("core-gdex", "2000-01-02T00:00:00Z", 0)
            .product("month_flx")
            .resolve()
            .is_err()
    );
    assert!(
        at("core-gdex", "2000-01-01T03:00:00Z", 0)
            .product("day_pgb")
            .resolve()
            .is_err()
    );
    assert!(
        query("core-gdex", 0)
            .product("month_flx")
            .resolve()
            .unwrap()[0]
            .url
            .ends_with("month_flx/2025/flx.202501.grb")
    );
}

#[test]
fn gdex_tar_periods_and_netcdf_variables_are_unambiguous() {
    let at = |id: &str, t: &str| Query::new(id, t.parse().unwrap(), 0);
    for (date, range) in [
        ("2000-02-29", "20000226-20000229"),
        ("1999-02-27", "19990226-19990228"),
        ("2000-04-26", "20000426-20000430"),
        ("2000-04-25", "20000421-20000425"),
        ("2010-12-31", "20101226-20101231"),
    ] {
        let s = &at("cfsr", &format!("{date}T00:00:00Z")).resolve().unwrap()[0];
        assert_eq!(s.format, Format::Tar);
        assert!(s.url.ends_with(&format!("/pgbhnl.gdas.{range}.tar")));
    }
    assert!(query("cfsr", 0).resolve().is_err());
    assert!(
        query("cfsv2-gdex", 0).resolve().unwrap()[0]
            .url
            .ends_with("/cdas1.20250101.pgrbanl.tar")
    );
    let ifs = || query("ifs-gdex", 0);
    assert!(ifs().product("toga.fc.sfc").resolve().is_err());
    assert!(
        ifs()
            .product("an.pl")
            .variable("128_131_u")
            .resolve()
            .unwrap()[0]
            .url
            .ends_with("ec.oper.an.pl.128_131_u.regn1280uv.2025010100.nc")
    );
    assert!(ifs().product("an.pl").variable("bad").resolve().is_err());
    let src = &ifs().product("fc.sfc").resolve().unwrap()[0];
    assert_eq!(src.format, Format::Netcdf);
    assert!(
        src.url
            .ends_with("ec.oper.fc.sfc.128_167_2t.regn1280sc.20250101.nc")
    );
}

#[test]
fn ncei_archives_choose_grid_and_inventory_by_date() {
    let at = |id: &str, t: &str, h| Query::new(id, t.parse().unwrap(), h);
    for (date, suffix) in [
        (
            "2012-01-01T00:00:00Z",
            "historical/analysis/201201/20120101/namanl_218_20120101_0000_000.grb",
        ),
        (
            "2019-01-01T00:00:00Z",
            "historical/analysis/201901/20190101/namanl_218_20190101_0000_000.grb2",
        ),
        (
            "2025-01-01T00:00:00Z",
            "analysis/202501/20250101/nam_218_20250101_0000_000.grb2",
        ),
    ] {
        let src = &at("nam-ncei", date, 0).product("218anl").resolve().unwrap()[0];
        assert!(src.url.ends_with(suffix));
        let stem = if suffix.starts_with("historical") {
            suffix.split_once('.').unwrap().0
        } else {
            suffix
        };
        assert!(
            src.index
                .as_ref()
                .unwrap()
                .ends_with(&format!("{stem}.inv"))
        );
    }
    assert!(query("nam-ncei", 4).product("218anl").resolve().is_err());
    assert!(query("nam-ncei", 37).resolve().is_err());
    assert!(query("nam-ncei", 39).resolve().is_ok());
    let a = at("gefs-ncei", "2020-09-01T00:00:00Z", 90)
        .product("b-2p50")
        .member("20");
    assert!(
        a.resolve().unwrap()[0]
            .url
            .ends_with("/2.5-degree-grid/202009/20200901/gens-b_2_20200901_0000_090_20.grb2")
    );
    assert!(a.clone().member("21").resolve().is_err());
    assert!(Query { hour: 84, ..a }.resolve().is_err());
    let g = query("gfs-ncei", 6).resolve().unwrap();
    assert_eq!(g.len(), 2);
    assert!(
        g[1].index
            .as_ref()
            .unwrap()
            .ends_with("gfs_4_20250101_0000_006.grb2.inv")
    );
    let eta = at("eta-ncei", "2004-01-01T06:00:00Z", 48);
    let src = &eta.resolve().unwrap()[0];
    assert!(matches!(src.format, Format::Wmo));
    assert_eq!(src.expected_run, Some(eta.run));
    assert!(eta.clone().product("early-eta_212").resolve().is_err());
    assert!(Query { hour: 51, ..eta }.resolve().is_err());
    assert!(
        at("eta-ncei", "2004-01-01T00:00:00Z", 3)
            .product("meso-eta_211")
            .resolve()
            .is_err()
    );
}

#[test]
fn nmme_uses_calendar_seasons_and_source_specific_members() {
    let at = |id: &str, t: &str| Query::new(id, t.parse().unwrap(), 0);
    let q = at("nmme-ccsm4", "2023-03-01T00:00:00Z")
        .member("10")
        .variable("pr");
    assert!(
        q.resolve().unwrap()[0]
            .url
            .ends_with("/ccsm4/2023/pr_day_ccsm4_20230301_r10i1p1_20230301-20240229.nc")
    );
    assert!(q.clone().member("11").resolve().is_err());
    assert!(q.variable("bad").resolve().is_err());
    assert!(at("nmme-cancm4", "2024-01-02T00:00:00Z").resolve().is_err());
    assert!(at("nmme-cancm3", "2024-01-01T00:00:00Z").resolve().is_err());
    let q = at("nmme-geos5", "2018-09-01T09:00:00Z");
    let urls = q.resolve().unwrap();
    assert_eq!(urls.len(), 2);
    assert!(
        urls[1]
            .url
            .ends_with("geos/2018/g500_daily_geos-2011.2018090109_E1_2018090109-2019060100.nc")
    );
    assert!(q.member("5").resolve().is_err());
    let cfs = at("nmme-cfsv2", "2025-01-01T06:00:00Z").variable("hus850");
    assert!(
        cfs.resolve().unwrap()[0].url.ends_with(
            "cfsv2-2011/2024/hus850_6hour_cfsv2-2011.2025010106_2025010106-2025070100.nc"
        )
    );
    assert!(cfs.member("1").resolve().is_err());
    assert!(at("nmme-cfsv2", "2024-02-14T00:00:00Z").resolve().is_err());
}

#[test]
fn archived_paths_and_forecast_limits_follow_the_run() {
    let at = |id: &str, t: &str, h| Query::new(id, t.parse().unwrap(), h);
    let path = |q: Query| {
        let src = q.resolve().unwrap();
        assert!(
            src.iter()
                .all(|s| s.index.as_deref() == Some(s.url.replace(".grib2", ".index").as_str()))
        );
        src[0].url.clone()
    };
    assert!(at("ifs-04", "2023-01-17T18:00:00Z", 0).resolve().is_err());
    assert!(
        path(at("ifs-0p4", "2023-12-01T06:00:00Z", 90))
            .ends_with("/06z/0p4-beta/scda/20231201060000-90h-scda-fc.grib2")
    );
    assert!(at("ifs-04", "2023-12-01T06:00:00Z", 93).resolve().is_err());
    assert!(path(at("ifs-04", "2025-02-25T00:00:00Z", 240)).contains("/ifs/0p4-beta/oper/"));
    assert!(at("ifs-04", "2025-02-25T06:00:00Z", 0).resolve().is_err());
    assert!(at("ifs", "2024-01-31T00:00:00Z", 0).resolve().is_err());
    assert!(path(at("ifs", "2024-01-31T06:00:00Z", 0).product("wave")).contains("/06z/0p25/scwv/"));
    assert!(path(at("ifs", "2024-02-28T06:00:00Z", 0)).contains("/06z/ifs/0p25/scda/"));
    assert!(at("ifs", "2024-11-12T00:00:00Z", 246).resolve().is_err());
    assert!(path(at("ifs", "2024-11-12T06:00:00Z", 144)).contains("144h-scda-fc"));
    assert!(path(at("ifs", "2026-05-12T06:00:00Z", 144)).contains("144h-oper-fc"));
    assert!(at("ifs", "2026-05-12T06:00:00Z", 150).resolve().is_err());
    assert!(path(query("aifs", 6)).contains("/aifs/0p25/oper/"));
    assert!(query("aifs", 6).product("wave").resolve().is_err());
    assert!(path(at("aifs", "2025-02-25T06:00:00Z", 6)).contains("/aifs-single/0p25/oper/"));
}

#[test]
fn rapid_update_forecast_and_analysis_filenames() {
    let q = |p: &str, t: &str, h| {
        Query::new("ruc", t.parse().unwrap(), h)
            .product(p)
            .resolve()
    };
    for (p, run, file, format) in [
        (
            "211",
            "2005-05-01T00:00:00Z",
            "forecast/200505/20050501/ruc_211_20050501_0000_003.grb",
            Format::Wmo,
        ),
        (
            "236",
            "2005-05-01T00:00:00Z",
            "forecast/200505/20050501/ruc2_236_20050501_0000_003.grb",
            Format::Wmo,
        ),
        (
            "252",
            "2012-01-01T00:00:00Z",
            "forecast/201201/20120101/ruc2_252_20120101_0000_003.grb",
            Format::Grib,
        ),
        (
            "130",
            "2012-01-01T00:00:00Z",
            "forecast-130-13km/201201/20120101/ruc2_130_20120101_0000_003.grb2",
            Format::Grib,
        ),
    ] {
        let a = &q(p, run, 3).unwrap()[0];
        assert!(a.url.ends_with(file));
        assert_eq!(a.format, format);
        assert_eq!(
            a.index.as_ref().unwrap(),
            &format!("{}.inv", a.url.rsplit_once('.').unwrap().0)
        );
        assert!(q(p, "2012-05-02T00:00:00Z", 3).is_err());
        assert!(q(p, run, 13).is_err());
    }
    let a = q("252anl", "2010-01-01T00:00:00Z", 0).unwrap();
    assert_eq!(a.len(), 2);
    assert!(
        a[1].index
            .as_ref()
            .unwrap()
            .ends_with("/analysis/201001/20100101/ruc2anl_252_20100101_0000_000.inv")
    );
    assert!(q("211", "2005-05-01T00:00:00Z", 4).is_err());
    assert!(q("130anl", "2010-01-01T00:00:00Z", 3).is_err());
}

#[test]
fn regional_retrospectives_and_gdas_members_are_bounded() {
    let s = query("enkf-gdas", 9).member("80").resolve().unwrap();
    assert_eq!(s[0].format, Format::Netcdf);
    assert!(
        s[0].url
            .ends_with("enkfgdas.20250101/00/atmos/mem080/gdas.t00z.sfcf009.nc")
    );
    assert!(query("enkfgdas", 0).resolve().is_err());
    assert!(query("enkfgdas", 3).member("81").resolve().is_err());
    let retro = |t: &str| Query::new("rrfs-retro", t.parse().unwrap(), 3);
    assert!(retro("2023-07-01T12:00:00Z").resolve().is_err());
    assert!(retro("2024-02-09T00:00:00Z").resolve().is_err());
    for (stamp, season) in [
        ("2023-07-01T18:00:00Z", "summer"),
        ("2024-01-08T12:00:00Z", "winter"),
        ("2024-05-31T18:00:00Z", "spring"),
    ] {
        let q = retro(stamp);
        let src = q.clone().region("ak").resolve().unwrap();
        assert!(
            src[0]
                .url
                .contains(&format!("/retro_output_final/{season}/"))
        );
        assert!(src[0].url.ends_with(".f003.ak.grib2"));
        assert!(src[0].index.is_some());
        assert!(q.region("na").resolve().is_err());
    }
}

#[test]
fn exact_valid_time_inverts_forecast_and_subhour_offsets() {
    let time = query("gfs", 0).run;
    assert_eq!(
        query("gfs", 6).at_valid(time).unwrap().run_id(),
        "2024123118"
    );
    assert!(query("gfs", 3).at_valid(time).is_err());
    let q = query("glmp-subh", 0).at_valid(time).unwrap();
    assert_eq!(q.run_id(), "202412312345");
    assert_eq!(q.valid_time().unwrap(), time);
    assert!(query("wrf-ar", 24).product("24H").at_valid(time).is_err());
}

#[test]
fn archive_products_preserve_run_member_grid_and_cycle() {
    let path = |q: Query| q.resolve().unwrap()[0].url.clone();
    assert!(
        path(query("href", 3))
            .ends_with("/HREF/2025/20250101/hiresw_conusarw_2025010100f003.grib2")
    );
    assert!(query("href-members", 49).resolve().is_err());
    assert!(path(query("nssl-wrf", 0)).ends_with("/NSSL-WRF/2025/25010100.tar"));
    assert!(query("nssl-wrf", 0).product("1km").resolve().is_err());
    assert!(path(query("gfs-ncei", 6)).ends_with("gfs_4_20250101_0000_006.grb2"));
    assert!(query("gfs-ncei", 9).resolve().is_err());
    assert!(path(query("geps-prob", 3)).ends_with("P003_all-products.grib2"));
    assert!(query("geps-prob", 0).resolve().is_err());
    assert!(
        path(query("cfs-time", 0).member("2"))
            .ends_with("/time_grib_02/tmp2m.02.2025010100.daily.grb2")
    );
    assert!(path(query("cfs-monthly", 744).level("06Z")).ends_with(".202502.avrg.grib.06Z.grb2"));
    assert!(query("cfs-monthly", 7344).resolve().is_err());
    assert!(query("cfs-monthly", 0).level("03Z").resolve().is_err());
    assert!(path(query("gdas", 3).product("sfluxgrb")).ends_with("sfluxgrbf003.grib2"));
    assert!(
        query("nam", 37)
            .product("firewxnest.hires")
            .resolve()
            .is_err()
    );
    assert!(query("rrfs-awips", 63).resolve().is_err());
    assert!(path(query("rrfs-firewx", 6)).ends_with("1p5km.f006.firewx_lcc.grib2"));
}

#[test]
fn metie_control_and_rotating_members_use_distinct_grids() {
    let run = "2026-12-31T23:00:00Z".parse().unwrap();
    let q = Query::new("harmonie-ie", run, 60).member("30");
    let src = &q.resolve().unwrap()[0];
    assert_eq!(
        src.url,
        "https://opendata2.met.ie/nwp/2026123123/mbr030/fc202612312300_60_instant_t_sfc_2_geo_49.8765_349.019_229x386x2000m.grib2"
    );
    assert!(src.single_message && !src.generated);
    assert_eq!(src.expected_run, Some(run));
    assert_eq!(
        q.valid_time().unwrap(),
        "2027-01-03T11:00:00Z"
            .parse::<chrono::DateTime<chrono::Utc>>()
            .unwrap()
    );
    assert!(q.member("25").resolve().is_err());
    for h in 0..24 {
        let q = Query::new("harmonie-ie", run - chrono::Duration::hours(23 - h), 0);
        assert!(q.resolve().unwrap()[0].url.contains("/mbr000/"));
        for m in 1..=31 {
            assert_eq!(
                q.clone().member(m.to_string()).resolve().is_ok(),
                (m - 1) / 5 == h % 6
            );
        }
    }
    assert!(query("harmonie-ie", 61).resolve().is_err());
    for product in ["tmin2m", "tmax2m"] {
        let q = query("harmonie-ie", 0).product(product);
        assert!(
            q.resolve().unwrap()[0]
                .url
                .ends_with("_229x386x2000m.grib2")
        );
        assert!(q.member("1").resolve().is_err());
        assert!(
            query("harmonie-ie-wide", 0)
                .product(product)
                .resolve()
                .is_err()
        );
    }
    assert!(query("harmonie-ie-wide", 0).member("1").resolve().is_err());
    assert!(
        query("harmonie-ie", 1).product("rain").resolve().unwrap()[0]
            .url
            .contains("_1_accum_rain_sfc_0_")
    );
    let wide = &query("harmonie-ie-wide", 1)
        .product("rain")
        .resolve()
        .unwrap()[0];
    assert!(
        wide.url
            .ends_with("_1_instant_rain_sfc_0_geo_39.639_334.553_1909x1609x2000m.grib2")
    );
}

#[test]
fn fmi_limits_output_to_one_variable_one_time_and_a_shared_box() {
    let run = "2026-12-31T21:00:00Z".parse().unwrap();
    let q = Query::new("harmonie-fmi", run, 6)
        .variable("dewpoint")
        .for_location(60.17, 24.94)
        .unwrap();
    let src = &q.resolve().unwrap()[0];
    assert!(src.generated && src.single_message);
    assert_eq!(src.expected_run, Some(run));
    assert!(src.url.ends_with("producer=harmonie_scandinavia_surface&param=DewPoint&origintime=2026-12-31T21:00:00Z&starttime=2027-01-01T03:00:00Z&endtime=2027-01-01T03:00:00Z&format=grib2&levels=0&bbox=23,59,27,61"));
    let q = query("fmi-nemo", 120)
        .product("netcdf")
        .region("23.5_58_25_60")
        .for_location(59., 24.)
        .unwrap();
    let src = &q.resolve().unwrap()[0];
    assert_eq!(src.format, Format::Netcdf);
    assert!(src.generated && !src.single_message && src.expected_run.is_none());
    assert!(
        src.url
            .ends_with("&projection=EPSG:4326&bbox=23.5,58,25,60")
    );
    assert!(query("fmi-wam", 5).resolve().is_err());
    assert!(query("fmi-harmonie", 67).resolve().is_err());
    assert!(
        query("fmi-wam", 6)
            .variable("SigWaveHeightSwell0")
            .resolve()
            .is_ok()
    );
    assert!(
        query("fmi-wam", 6)
            .product("netcdf")
            .variable("SigWaveHeightSwell0")
            .resolve()
            .is_err()
    );
    assert!(query("fmi-harmonie", 1).for_location(0., 0.).is_err());
    for bad in [
        "25_59_24_60",
        "23_59_25",
        "23_NaN_25_60",
        "1_1_2_2",
        "full&other",
    ] {
        assert!(query("fmi-wam", 6).region(bad).resolve().is_err());
    }
}

#[test]
fn argentina_wrf_uses_hourly_keys_and_daily_offsets() {
    let src = &query("smn-wrf", 12).product("10M").resolve().unwrap()[0];
    assert_eq!(src.format, Format::Netcdf);
    assert_eq!(
        src.url,
        "https://smn-ar-wrf.s3.amazonaws.com/DATA/WRF/DET/2025/01/01/00/WRFDETAR_10M_20250101_00_012.nc"
    );
    let daily = Query::new("wrf-ar", "2026-12-31T12:00:00Z".parse().unwrap(), 72).product("24H");
    assert_eq!(
        daily.valid_time().unwrap().to_rfc3339(),
        "2027-01-03T00:00:00+00:00"
    );
    assert!(
        daily.resolve().unwrap()[0]
            .url
            .ends_with("WRFDETAR_24H_20261231_12_003.nc")
    );
    for h in [1, 25, 72] {
        assert!(query("wrf-ar", h).product("24H").resolve().is_err());
    }
    assert!(query("wrf-ar", 73).resolve().is_err());
}

#[test]
fn polish_files_use_reference_time_and_roll_the_valid_date() {
    let run = "2024-12-31T18:00:00Z".parse().unwrap();
    let src = &Query::new("cosmo-pl", run, 60)
        .product("01")
        .resolve()
        .unwrap()[0];
    assert_eq!(src.expected_run, Some(run));
    assert!(
        src.url
            .ends_with("COSMO/COSMO_HVD_18/01/202412311800_202501030600_lfff02120000")
    );
    assert!(
        query("cosmo-pl", 0).product("00c").resolve().unwrap()[0]
            .url
            .ends_with("lfff00000000c")
    );
    assert!(query("cosmo-pl", 1).product("01c").resolve().is_err());
    assert!(
        query("alaro-pl", 99).resolve().unwrap()[0]
            .url
            .ends_with("ALARO_pub/fc20250101_00+099gl")
    );
    assert!(query("alaro-pl", 1).resolve().is_err());
    assert!(
        query("arome-pl", 42).resolve().unwrap()[0]
            .url
            .ends_with("AROME_pub/fc20250101_00+042gl")
    );
    assert!(query("arome-pl", 43).resolve().is_err());
}

#[test]
fn quarter_hour_runs_keep_their_valid_time_and_stamp() {
    let run = "2026-12-31T23:45:00Z".parse().unwrap();
    let q = Query::new("glmp-subh", run, 0);
    assert_eq!(q.run_id(), "202612312345");
    assert_eq!(
        q.valid_time().unwrap().to_rfc3339(),
        "2027-01-01T00:00:00+00:00"
    );
    assert!(
        q.resolve().unwrap()[0]
            .url
            .ends_with("glmp.20261231/glmp.t2345z.subh.f0015.co.grib2")
    );
    assert!(Query::new("glmp", run, 0).resolve().is_err());
    assert!(
        Query::new("glmp-subh", "2026-12-31T23:46:00Z".parse().unwrap(), 0)
            .resolve()
            .is_err()
    );
    assert!(q.product("00").resolve().is_err());
    let end = Query::new("glmp-subh", run, 6);
    assert!(end.resolve().is_err());
    assert!(
        end.product("00").resolve().unwrap()[0]
            .url
            .ends_with("f0600.co.grib2")
    );
    assert!(query("glmp-fields", 0).variable("visp5").resolve().is_ok());
    assert!(
        query("glmp-fields", 0)
            .product("analysis")
            .variable("visp5")
            .resolve()
            .is_err()
    );
}

#[test]
fn guidance_respects_accumulation_end_and_delayed_files() {
    let run = "2024-12-31T21:00:00Z".parse().unwrap();
    let q = Query::new("ccpa", run, 0).variable("hrap");
    assert!(
        q.clone().product("03h").resolve().unwrap()[0]
            .url
            .ends_with("ccpa.20250101/00/ccpa.t21z.03h.hrap.conus.gb2")
    );
    assert!(q.product("06h").resolve().is_err());
    assert!(
        query("ccpa", 0).resolve().unwrap()[0]
            .url
            .ends_with("ccpa.20250101/00/ccpa.t00z.01h.0p125.conus.gb2")
    );
    assert!(query("stage4", 0).product("pr.24h").resolve().is_err());
    assert!(
        Query::new("stage4", run, 0)
            .product("ak.06h")
            .resolve()
            .is_err()
    );
    let noon = "2026-12-19T12:00:00Z".parse().unwrap();
    assert!(
        Query::new("uvi", noon, 120)
            .product("noontime")
            .resolve()
            .is_err()
    );
    assert!(
        Query::new("uvi", noon, 96)
            .product("noontime")
            .resolve()
            .unwrap()[0]
            .url
            .ends_with("t12z.d4.grib2")
    );
    assert!(
        Query::new("nldas-noah", run, 0)
            .product("streamflow")
            .resolve()
            .unwrap()[0]
            .url
            .ends_with("nldas.20241231/noah.t12z.STRM.grbf21")
    );
    assert!(
        query("557ww", 384).resolve().unwrap()[0]
            .index
            .as_ref()
            .unwrap()
            .ends_with(".0384.idx")
    );
}

#[test]
fn coastal_grids_and_forcing_have_distinct_sources_and_intervals() {
    assert_eq!(oxidize_nwp::model("wcofs").unwrap().first_lead(""), 3);
    let q = query("gomofs", 1);
    assert!(q.clone().resolve().is_err());
    assert_eq!(q.product("2ds").resolve().unwrap().len(), 2);
    let regular = query("gomofs", 72)
        .product("regulargrid")
        .resolve()
        .unwrap();
    assert_eq!(regular.len(), 1);
    assert!(
        regular[0]
            .url
            .ends_with("/gomofs/netcdf/2025/01/01/gomofs.t00z.20250101.regulargrid.f072.nc")
    );
    assert_eq!(regular[0].format, Format::Netcdf);
    assert!(query("cbofs", 1).product("met.forecast").resolve().is_err());
    let met = query("cbofs", 0).product("met.forecast").resolve().unwrap();
    assert_eq!(met.len(), 1);
    assert!(
        met[0]
            .url
            .ends_with("/nosofs/prod/cbofs.20250101/cbofs.t00z.20250101.met.forecast.nc")
    );
    assert!(query("ngofs2", 0).resolve().is_err());
    let q = Query::new("nyofs", "2025-01-01T05:00:00Z".parse().unwrap(), 0);
    assert!(
        q.region("fg").resolve().unwrap()[0]
            .url
            .ends_with("/nyofs_fg.t05z.20250101.fields.forecast.nc")
    );
}

#[test]
fn wis2_tile_boundaries_and_mixed_steps() {
    let m = oxidize_nwp::model("ukmo-wis").unwrap();
    for (lat, lon, tile) in [
        (51., -1., "europe"),
        (0., -50., "europe"),
        (-35., 151., "australia"),
        (35., -170., "americas"),
        (42., 289., "americas"),
        (-1., 36., "africa"),
        (-12., -77., "south-america"),
        (2., -179., "asia"),
        (2., 70., "asia"),
    ] {
        assert_eq!(m.region_at(lat, lon).unwrap(), Some(tile));
    }
    assert_eq!(m.variables("analysis").len(), 32);
    assert_eq!(
        query(m.id, 3).for_location(14.6, 120.98).unwrap().region,
        "asia"
    );
    assert_eq!(
        query(m.id, 3)
            .region("africa")
            .for_location(14.6, 120.98)
            .unwrap()
            .region,
        "africa"
    );
    assert_eq!(m.variables("forecast").len(), 40);
    let f = query(m.id, 78)
        .region("asia")
        .variable("precipitation-accumulation-6h")
        .resolve()
        .unwrap();
    assert!(f[0].url.ends_with("20250101T000000Z.global.forecast.70_0_-170_90.2025-01-04T06_00_00Z.precipitation-accumulation-6h.grib2"));
    for (id, ok, invalid) in [
        ("cma-geps", 78, 81),
        ("cma-dust", 75, 76),
        ("ukmo-wis", 78, 75),
    ] {
        assert!(query(id, ok).resolve().is_ok());
        assert!(query(id, invalid).resolve().is_err());
    }
    assert!(
        query(m.id, 72)
            .variable("precipitation-accumulation-6h")
            .resolve()
            .is_err()
    );
    assert!(
        query(m.id, 0)
            .product("analysis")
            .variable("precipitation-accumulation-3h")
            .resolve()
            .is_err()
    );
    assert!(query(m.id, 3).product("analysis").resolve().is_err());
    for id in ["wrf-cyprus", "wipps-it"] {
        let a = query(id, 0).resolve().unwrap();
        let b = Query::new(id, "2026-01-01T00:00:00Z".parse().unwrap(), 0)
            .resolve()
            .unwrap();
        assert_eq!(a[0].url, b[0].url);
        assert_ne!(a[0].id(), b[0].id());
    }
}

#[test]
fn first_generation_barra_files_and_revisions() {
    let cycle = "2010-01-01T00:00:00Z".parse().unwrap();
    let mut paths = std::collections::HashSet::new();
    for id in ["barra-r", "barra-ad", "barra-ph", "barra-sy", "barra-ta"] {
        let m = oxidize_nwp::model(id).unwrap();
        for &product in m.products {
            let base = Query::new(id, cycle, 0).product(product);
            assert!(base.clone().resolve().is_ok());
            assert!(base.clone().variable("unknown").resolve().is_err());
            for &var in m.variables(product) {
                let files = base.clone().variable(var).resolve().unwrap();
                let f = &files[0];
                assert_eq!(f.format, Format::Netcdf);
                assert!(paths.insert(f.url.clone()), "{}", f.url);
                if product == "static" {
                    assert_eq!(files.len(), 1);
                    assert!(f.url.ends_with("-v1.nc"));
                    if var == "height_theta" {
                        assert!(f.url.contains("-mdl-"))
                    }
                } else {
                    assert_eq!(files.len(), 2);
                    assert!(f.url.contains("/2010/01/") && f.url.contains("-20100101T0000Z."));
                    assert_eq!(
                        files[0].url.replace("-v1.1-", "-v1-"),
                        files[1].url.replace("-v1.1-", "-v1-")
                    );
                    assert_ne!(files[0].name, files[1].name);
                }
            }
        }
        assert!(query(id, 0).resolve().is_err());
    }
    assert_eq!(paths.len(), 445);
}

#[test]
fn experimental_ai_outputs_and_inputs() {
    let ens = query("eagle-ens", 384)
        .product("pres")
        .member("30")
        .resolve()
        .unwrap();
    assert!(ens[0].url.ends_with(
        "EAGLE_ensemble/aigefs.20250101/00/mem030/model/atmos/grib2/aigefs.t00z.pres.f384.grib2"
    ));
    assert!(ens[0].index.as_ref().unwrap().ends_with(".grib2.idx"));
    assert!(query("eagle-ens", 0).member("31").resolve().is_err());
    assert!(query("eagle", 0).member("1").resolve().is_err());
    assert!(query("graphcastgfs", 384).resolve().is_ok());
    let ctl = query("pmlgefs", 0).product("input").resolve().unwrap();
    assert!(ctl[0].url.ends_with("forecasts_13_levels_c00_model_0/input/source-gec00_date-2025010100_res-0.25_levels-13_steps-2.nc"));
    assert!(ctl[0].index.is_none());
    assert!(query("pmlgefs", 6).product("input").resolve().is_err());
    assert!(
        query("pmlgefs", 6).member("7").resolve().unwrap()[0]
            .url
            .ends_with("forecasts_13_levels_p07_model_7/pmlgefsp07.t00z.pgrb2.0p25.f006")
    );
}

#[test]
fn australian_revisions_and_case_sensitive_fields() {
    let mut paths = std::collections::HashSet::new();
    for m in models()
        .iter()
        .filter(|m| m.id.starts_with("barra-") && !m.products.contains(&"static"))
    {
        for p in m.products {
            for code in m.variables(p) {
                let s = query(m.id, 0)
                    .product(*p)
                    .variable(*code)
                    .resolve()
                    .unwrap()
                    .remove(0);
                assert_eq!(s.format, Format::Netcdf);
                assert!(s.url.contains(&format!("/{p}/{code}/v")));
                assert_eq!(s.url.ends_with("_202501-202501.nc"), *p != "fx");
                assert!(paths.insert(s.url));
            }
        }
    }
    assert_eq!(paths.len(), 2050);
    let q = query("barra-c2", 0);
    assert!(
        q.clone().variable("CAPE").resolve().unwrap()[0]
            .url
            .contains("/v20250212/")
    );
    assert!(
        q.clone().variable("tas").resolve().unwrap()[0]
            .url
            .contains("/v20250528/")
    );
    assert!(q.variable("cape").resolve().is_err());
    assert!(query("barra-re2", 0).product("20min").resolve().is_err());
}

#[test]
fn norwegian_rotation_and_dap_dimensions() {
    let cycle = "2026-12-18T01:00:00Z".parse().unwrap();
    let q = Query::new("meps-member", cycle, 6);
    let s = q
        .clone()
        .product("pl")
        .level("2")
        .resolve()
        .unwrap()
        .remove(0);
    assert_eq!(s.format, Format::Dap);
    assert!(s.url.ends_with(
        "/01/member_03/meps_pl_06_20261218T01Z.nc.dods?air_temperature_pl%5B0%5D%5B2%5D"
    ));
    assert!(q.clone().member("13").resolve().is_ok());
    assert!(q.clone().member("0").resolve().is_err());
    assert!(q.clone().product("ml").resolve().is_err());
    assert!(q.product("pl").level("13").resolve().is_err());
    assert!(
        query("meps", 4).product("det_vc").resolve().unwrap()[0]
            .url
            .ends_with("?air_temperature_ml%5B4%5D%5B0%5D")
    );
    let s = Query::new("arome-arctic-member", cycle, 66)
        .resolve()
        .unwrap()
        .remove(0);
    assert!(
        s.url
            .ends_with("/01/member_01/arome_arctic_sfc_66_20261218T01Z.nc")
    );
    assert_eq!(s.format, Format::Netcdf);
    assert!(
        Query::new("bris", "2026-12-18T03:00:00Z".parse().unwrap(), 0)
            .product("6h")
            .resolve()
            .is_err()
    );
}

#[test]
fn galician_cycles_formats_and_balearic_folders() {
    let wrf = query("wrf-galicia", 0);
    assert!(
        wrf.clone().resolve().unwrap()[0]
            .url
            .ends_with("/20250101/wrf_arw_det_history_d03_20250101_0000.nc4")
    );
    assert_eq!(
        wrf.clone().product("grib-12km").resolve().unwrap()[0].format,
        Format::Grib
    );
    assert!(
        wrf.product("raw-04km").resolve().unwrap()[0]
            .url
            .contains("/wrf_4km/")
    );
    assert!(query("swan-rias", 0).resolve().is_err());
    let t = "2026-12-18T12:00:00Z".parse().unwrap();
    assert!(
        Query::new("sapo", t, 0).product("ib").resolve().unwrap()[0]
            .url
            .ends_with("/sapo_ib/2026/12/sapo_ib_swan_20261218120000.nc")
    );
}

#[test]
fn chmi_variables_and_pressure_codes() {
    let q = query("chmi-aladin", 0).product("pressure");
    let profile = oxidize_nwp::model("aladin").unwrap();
    let mut paths = std::collections::HashSet::new();
    for &code in profile.variables("pressure") {
        for &pressure in profile.pressure_levels("pressure") {
            let s = q
                .clone()
                .variable(code)
                .level(pressure.to_string())
                .resolve()
                .unwrap();
            assert_eq!(s[0].format, Format::Bzip2);
            assert!(paths.insert(s[0].url.clone()));
        }
    }
    assert_eq!(paths.len(), 119);
    assert!(
        q.clone().level("1000").resolve().unwrap()[0]
            .url
            .ends_with("P00000TEMPERATUR.grb.bz2")
    );
    assert!(q.clone().level("999").resolve().is_err());
    assert!(q.variable("unknown").resolve().is_err());
    assert!(query("aladin", 0).level("850").resolve().is_err());
    assert!(query("aladin-cz", 0).product("pressure").resolve().is_err());
}

#[test]
fn fmi_and_early_ai_archives() {
    let r = "2021-01-01T00:00:00Z".parse().unwrap();
    for id in ["hirlam", "fourcastnet-v1"] {
        assert!(query(id, 0).resolve().is_err());
        assert!(Query::new(id, r, 0).resolve().is_ok());
    }
    assert!(
        Query::new("hirlam", r, 0)
            .product("pressure")
            .variable("WindUMS")
            .resolve()
            .unwrap()[0]
            .url
            .ends_with("numerical-hirlam74-forecast-WindUMS-20210101T000000Z.grb2")
    );
    assert!(
        query("silam", 96).variable("pm25").resolve().unwrap()[0]
            .url
            .ends_with("_PM25_d4.nc")
    );
    assert!(query("silam", 1).resolve().is_err());
}

#[test]
fn known_mirror_paths_and_default_products() {
    let gfs = query("GFS", 3).resolve().unwrap();
    assert_eq!(
        gfs[0].url,
        "https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.20250101/00/atmos/gfs.t00z.pgrb2.0p25.f003"
    );
    assert_eq!(
        gfs[0].index.as_ref().unwrap(),
        &format!("{}.idx", gfs[0].url)
    );
    assert!(
        query("gfs", 0)
            .product("sfc")
            .resolve()
            .unwrap()
            .iter()
            .all(|s| s.format == Format::Netcdf && s.index.is_none())
    );
    let ecmwf = query("ecmwf", 6).product("enfo").resolve().unwrap();
    assert!(ecmwf.iter().all(|s| {
        s.index
            .as_ref()
            .unwrap()
            .ends_with("20250101000000-6h-enfo-ef.index")
    }));
    assert!(
        query("hrrrak", 1).resolve().unwrap()[0]
            .url
            .ends_with("wrfsfcf01.ak.grib2")
    );
    assert!(
        query("gefs", 12).member("7").resolve().unwrap()[0]
            .url
            .contains("gep07.t00z")
    );
    assert!(
        query("icon", 3)
            .variable("T")
            .level("850")
            .resolve()
            .unwrap()[0]
            .url
            .contains("/lv1/85000/")
    );
    assert_eq!(
        query("gdps", 0).resolve().unwrap(),
        query("gem", 0)
            .variable("AirTemp")
            .level("AGL-2m")
            .resolve()
            .unwrap()
    );
}

#[test]
fn checks_temporal_and_product_constraints() {
    for q in [
        query("gfs", 121),
        query("gfs", 6).product("pgrb2.0p25.anl"),
        query("gfs", 3).member("1"),
        query("hrrr", 49),
        query("gefs", 1),
        query("gefs", 6).member("31"),
        query("refs", 0),
        query("ifs", 147),
        query("gdps", 1).level("a/b"),
        query("icon", 1).variable(".."),
        query("hafs", 0),
        query("hafs", 0).storm("x1s"),
        query("aifs", 3),
        query("rrfs", 0).product("subh"),
        query("nwm-long", 6).product("land"),
        query("nwm-medium", 207).member("2"),
        query("core", 0).product("f003"),
        Query::new("gfs", "2025-01-01T00:01:00Z".parse().unwrap(), 3),
    ] {
        assert!(q.resolve().is_err(), "{q:?} should be invalid");
    }
}

#[test]
fn dates_cross_months_and_years() {
    assert!(
        query("core", 0).resolve().unwrap()[0]
            .url
            .contains("core.20241231/18/post/nceppost/core.t00z.")
    );
    assert_eq!(
        query("gtgn", 0)
            .product("45")
            .valid_time()
            .unwrap()
            .to_rfc3339(),
        "2025-01-01T00:45:00+00:00"
    );
    let q = Query::new("era5", "2024-02-02T00:00:00Z".parse().unwrap(), 0);
    assert!(
        q.resolve().unwrap()[0]
            .url
            .ends_with(".2024020100_2024022923.nc")
    );
    let direct = Source::new(
        "direct",
        "https://example.org/{date}/f{f03}/{cycle}/{valid}",
    )
    .idx()
    .at("2024-12-31T18:00:00Z".parse().unwrap(), 6)
    .unwrap();
    assert_eq!(
        direct.url,
        "https://example.org/20241231/f006/18/2025010100"
    );
    assert_eq!(direct.index.unwrap(), format!("{}.idx", direct.url));
    assert!(
        Source::new("direct", "https://example.org/{missing}")
            .at(q.run, 0)
            .is_err()
    );
}

#[test]
fn fine_resolution_ifs_and_statistical_files_are_distinct() {
    let q = Query::new("ifs01", "2026-12-18T00:00:00Z".parse().unwrap(), 12);
    let sources = q.clone().product("enfo-pl").resolve().unwrap();
    assert!(sources.iter().all(|s| {
        s.url
            .ends_with("/ifs/0p1/enfo/20261218000000-12h-enfo-ef-pl.grib2")
            && s.index.as_ref().unwrap().ends_with("-12h-enfo-ef-pl.index")
    }));
    assert!(
        q.clone().resolve().unwrap()[0]
            .url
            .ends_with("12h-oper-fc-sfc.grib2")
    );
    assert!(q.product("enfo-ep-pl").resolve().is_err());
    assert!(
        query("ifs-01", 240)
            .product("waef-ep-sfc")
            .resolve()
            .unwrap()[0]
            .url
            .ends_with("240h-waef-ep-sfc.grib2")
    );
    assert!(
        query("aifs-ens", 360).product("enfo-ep").resolve().unwrap()[0]
            .url
            .ends_with("360h-enfo-ep.grib2")
    );
    assert!(query("ifs", 246).product("enfo-ep").resolve().is_err());
    let cycle = "2026-12-18T06:00:00Z".parse().unwrap();
    assert!(Query::new("ifs-01", cycle, 150).resolve().is_err());
    assert!(Query::new("aifs-ens", cycle, 150).resolve().is_ok());
}

#[test]
fn products_are_unique_and_defaults_are_consistent() {
    for m in models() {
        let names = m.products.iter().collect::<std::collections::HashSet<_>>();
        assert_eq!(names.len(), m.products.len(), "{}", m.id);
        assert!(m.step > 0 && m.first_hour <= m.max_hour);
        assert_eq!(m.first_lead(""), m.first_lead(m.products[0]));
        assert!(m.cycles.iter().all(|&c| c < 24));
    }
}

#[test]
fn canadian_water_land_and_precipitation_use_native_leads() {
    for (id, h, end) in [
        (
            "hrepa",
            0,
            "/model_hrepa/2.5km/00/20250101T00Z_MSC_HREPA_Precip-Accum06h_Sfc_RLatLon0.0225_PT0H.nc",
        ),
        (
            "caldas",
            0,
            "/model_nsrps-caldas/2.5km/00/20250101T00Z_MSC_NSRPS-CaLDAS_AirTemp_AGL-1.5m_RLatLon0.0225_PT0H.nc",
        ),
        (
            "ohps",
            0,
            "/model_ohps/slfe/100m/00/000/20250101T00Z_MSC_OHPS-SLFE_WaterLvlRiver_Sfc_PS100m_PT0H.nc",
        ),
        (
            "ohps",
            48,
            "/model_ohps/slfe/100m/00/048/20250101T00Z_MSC_OHPS-SLFE_WaterLvlRiver_Sfc_PS100m_PT048H.nc",
        ),
    ] {
        let s = &query(id, h).resolve().unwrap()[0];
        assert_eq!(s.format, Format::Netcdf);
        assert!(s.url.ends_with(end), "{}", s.url);
    }
    assert!(query("ohps", 49).resolve().is_err());
    assert!(
        Query::new("ohps", "2026-12-20T23:00:00Z".parse().unwrap(), 1)
            .resolve()
            .is_err()
    );
    assert!(query("hrepa", 1).resolve().is_err());
    let q = query("nsrps-caldas", 0).variable("SnowDepth").level("Sfc");
    assert!(q.resolve().unwrap()[0].url.contains("_SnowDepth_Sfc_"));
}

#[test]
fn cansips_months_are_calendar_offsets() {
    let init = "2024-12-01T00:00:00Z".parse().unwrap();
    let valid = "2025-05-01T00:00:00Z".parse().unwrap();
    let q = Query::new("cansips", init, 0).product("P02M-P04M");
    assert_eq!(q.valid_time().unwrap(), valid);
    assert_eq!(
        query("cansips", 0)
            .product("P02M-P04M")
            .at_valid(valid)
            .unwrap()
            .run,
        init
    );
    assert!(q.resolve().unwrap()[0].url.ends_with("/forecast/2024/12/202412_MSC_CanSIPS_AirTemp-ProbAboveNormal_AGL-2m_LatLon1.0_P02M-P04M.grib2"));
    assert!(q.clone().variable("AirTemp").resolve().is_err());
    assert!(query("cansips", 0).level("Sfc").resolve().is_err());
    assert!(
        query("cansips", 0)
            .variable("SeaSfcHeight-Geoid")
            .resolve()
            .unwrap()[0]
            .url
            .ends_with("_SeaSfcHeight-Geoid_LatLon1.0_P00M.grib2")
    );
    assert!(query("cansips", 0).product("P12M").resolve().is_err());
    assert!(query("cansips-hindcast", 0).resolve().is_err());
    let h = Query::new(
        "cansips-hindcast",
        "1990-01-01T00:00:00Z".parse().unwrap(),
        0,
    )
    .variable("WindV")
    .level("ISBL-0850")
    .product("P11M");
    assert!(h.resolve().unwrap()[0].url.ends_with(
        "hindcast/1990/01/199001_MSC_CanSIPS-Hindcast_WindV_ISBL-0850_LatLon1.0_P11M.grib2"
    ));
    assert!(h.variable("AirTemp-ProbAboveNormal").resolve().is_err());
}

#[test]
fn central_europe_cycle_and_member_identity() {
    let model = oxidize_nwp::model("arome-hu").unwrap();
    assert_eq!(model.netcdf_field("", "T_p850"), ("T_p850", "T"));
    assert_eq!(
        model.netcdf_field("", "u_pbl_h100"),
        ("u_pbl_h100", "u_pbl")
    );
    assert_eq!(model.netcdf_field("T_p700", "T"), ("T_p700", "T"));
    assert_eq!(model.netcdf_field("T_p700", "T_p850"), ("T_p700", "T_p850"));
    assert_eq!(model.netcdf_field("", "T_p999"), ("", "T_p999"));
    let mut q = query("meander", 1);
    q.level = "45".into();
    assert_eq!(
        q.valid_time().unwrap().to_rfc3339(),
        "2025-01-01T01:45:00+00:00"
    );
    assert!(
        q.resolve().unwrap()[0]
            .url
            .ends_with("/MEANDER/nc/00/MEANDER-T2-20250101_0000+00145.nc.zip")
    );
    q.hour = 2;
    assert!(q.resolve().is_err());
    q.level = "12".into();
    assert!(q.valid_time().is_err());
    for (h, ok) in [
        (36, true),
        (37, false),
        (39, true),
        (72, true),
        (75, false),
        (168, true),
        (169, false),
    ] {
        assert_eq!(query("focus-hu", h).resolve().is_ok(), ok);
    }
    assert!(query("arome-hu", 1).product("lsmask").resolve().is_err());
    let a = &query("aladin-si", 0).resolve().unwrap()[0];
    let b = &query("aladin-si", 72).resolve().unwrap()[0];
    assert_eq!(a.url, b.url);
    assert_ne!(a.id(), b.id());
    assert_eq!(
        b.zip_member,
        Some(ZipMember::Indexed("nwp_2025010100_0072.grb".into()))
    );
    assert_eq!(b.format, Format::ZipGrib);
    let half = Query::new("inca-si", "2025-01-01T01:30:00Z".parse().unwrap(), 0);
    assert!(half.resolve().is_err());
    let src = &half.product("30min").resolve().unwrap()[0];
    assert_eq!(
        src.zip_member,
        Some(ZipMember::Single(
            "public_inca_30min_20250101-0130.grb".into()
        ))
    );
    let q = query("chimere-hu", 3).for_location(47.50, 19.04).unwrap();
    assert_eq!(q.region, "bud");
    assert!(
        q.resolve().unwrap()[0]
            .url
            .ends_with("/CHIMERE/BUD/nc/00/CHIMERE_BUD-NO2-20250101_0000+00300.nc.zip")
    );
    assert_eq!(q.for_location(48.1, 20.7).unwrap().region, "bud");
}

#[test]
fn pacific_subsets_bind_the_run_field_and_exact_valid_time() {
    let domains: Vec<_> = models()
        .iter()
        .filter(|m| m.provider == "PacIOOS")
        .collect();
    assert_eq!(domains.len(), 30);
    assert_eq!(domains.iter().map(|m| m.products.len()).sum::<usize>(), 196);
    for m in domains {
        for &var in m.products {
            assert_eq!(m.netcdf_field("", var), (var, var));
            for hour in [m.first_lead(var), m.max_hour] {
                let src = &query(m.id, hour).product(var).resolve().unwrap()[0];
                assert!(src.generated && src.format == Format::Netcdf);
                assert!(
                    src.url
                        .contains(&format!("_RUN_2025-01-01T00:00:00Z?var={var}&"))
                );
            }
        }
    }
    let src = &query("wrf-oahu", 30).resolve().unwrap()[0];
    assert!(src.url.ends_with("/wrf_oa/runs/WRF_Oahu_Regional_Atmospheric_Model_RUN_2025-01-01T00:00:00Z?var=Tair&time_start=2025-01-02T06:00:00Z&time_end=2025-01-02T06:00:00Z&accept=netcdf"));
    for (id, h) in [
        ("wrf-oahu", 5),
        ("wrf-oahu", 73),
        ("swan-tutuila", 186),
        ("ncep-pac", 16),
        ("roms-hi", 1),
    ] {
        assert!(query(id, h).resolve().is_err());
    }
}

#[test]
fn pacific_boxes_follow_native_longitude_and_depth_axes() {
    let sample = |lon| {
        query("swan-oahu", 6)
            .for_location(21.24, lon)
            .unwrap()
            .resolve()
            .unwrap()
    };
    assert_eq!(sample(-157.94)[0].url, sample(202.06)[0].url);
    let sources = sample(-157.94);
    let parameter = |name: &str| {
        sources[0]
            .url
            .split('&')
            .find_map(|p| p.strip_prefix(name))
            .unwrap()
            .parse::<f64>()
            .unwrap()
    };
    let (west, east) = (parameter("west="), parameter("east="));
    assert!((201.65..202.06).contains(&west) && (202.06..=202.4).contains(&east));
    assert!(east - west < 0.07);
    let curved = query("roms-oahu", 3)
        .product("temp")
        .level("0.25")
        .for_location(21.25, -157.9)
        .unwrap();
    assert_eq!(curved.region, "full");
    assert!(
        curved.resolve().unwrap()[0]
            .url
            .ends_with("&vertCoord=0.25&accept=netcdf")
    );
    assert!(query("roms-hi", 0).level("1").resolve().is_err());
    assert!(
        query("roms-waikiki", 0)
            .product("u")
            .level("300")
            .resolve()
            .is_err()
    );
    assert!(query("wrf-oahu", 6).for_location(0., 0.).is_err());
    for area in [
        "NaN_21_202_21.5",
        "202_21.25_201_21.3",
        "201.9_21.2_202_23",
        "1_2_3",
    ] {
        assert!(query("swan-oahu", 6).region(area).resolve().is_err());
    }
    let seam = query("ww3-pacioos", 6).for_location(12., -0.01).unwrap();
    assert_eq!(seam.region, "full");
    assert!(seam.for_location(12., 0.).unwrap().resolve().is_ok());
}

#[cfg(feature = "grid")]
#[test]
fn pacific_candidates_cross_the_date_line() {
    let here = oxidize_nwp::om::coverage(21.3, -157.9).unwrap();
    for id in [
        "ww3-pacioos",
        "swan-oahu",
        "wrf-oahu",
        "roms-oahu",
        "ncep-pac",
    ] {
        assert!(here.grids.contains(&id), "{id}");
    }
    let east = oxidize_nwp::om::coverage(14., 179.).unwrap();
    let west = oxidize_nwp::om::coverage(14., -179.).unwrap();
    for c in [east, west] {
        assert!(c.grids.contains(&"ncep-pac") && !c.grids.contains(&"wrf-hi"));
    }
}

#[test]
fn japan_recent_forecasts_bundle_leads_by_cycle() {
    for (product, suffix) in [("surface", "S"), ("pressure", "P")] {
        let q =
            Query::new("jma-msm-nc", "2026-12-20T03:00:00Z".parse().unwrap(), 0).product(product);
        let src = &q.resolve().unwrap()[0];
        assert_eq!(src.format, Format::Netcdf);
        assert!(
            src.url
                .ends_with(&format!("/latest/20261220/MSM2026122003{suffix}.nc"))
        );
    }
    assert!(query("msm-nc", 3).resolve().is_err());
    assert!(query("msm-nc", 0).product("r1h").resolve().is_err());
    let off_cycle = Query::new("msm-nc", "2026-12-20T02:00:00Z".parse().unwrap(), 0);
    assert!(off_cycle.resolve().is_err());
}

#[test]
fn japan_daily_archives_have_product_specific_start_and_end_dates() {
    for (id, day, product, name) in [
        ("msm-daily", "2002-07-01", "pressure", "MSM-P/2002/0701.nc"),
        ("msm-daily", "2002-07-02", "r1h", "MSM-S/r1h/2002/0702.nc"),
        ("rsm", "2007-11-20", "surface", "RSM-S/2007/1120.nc"),
    ] {
        let q = Query::new(id, format!("{day}T00:00:00Z").parse().unwrap(), 0).product(product);
        let src = &q.resolve().unwrap()[0];
        assert!(src.url.ends_with(name));
        assert_eq!(src.format, Format::Netcdf);
    }
    for (id, day) in [
        ("msm-daily", "2002-07-01"),
        ("rsm", "2007-11-21"),
        ("rsm", "2002-06-30"),
    ] {
        let q = Query::new(id, format!("{day}T00:00:00Z").parse().unwrap(), 0);
        assert!(q.resolve().is_err());
    }
    assert!(query("msm-daily", 1).resolve().is_err());
}

#[test]
fn dwd_marine_grids_keep_field_cycle_and_step_in_the_filename() {
    for (id, last, step) in [("cwam", 78, 1), ("ewam", 78, 1), ("gwam", 174, 3)] {
        let m = oxidize_nwp::model(id).unwrap();
        assert_eq!(m.products.len(), 13);
        assert_eq!(m.cycles, &[0, 12]);
        assert_eq!(m.step, step);
        for &f in m.products {
            let src = &query(id, last).product(f).resolve().unwrap()[0];
            assert!(src.format == Format::Bzip2 && src.single_message);
            assert!(src.url.ends_with(&format!(
                "/{id}/grib/00/{f}/{}_{}_2025010100_{last:03}.grib2.bz2",
                id.to_ascii_uppercase(),
                f.to_ascii_uppercase()
            )));
        }
        assert!(query(id, last + step).resolve().is_err());
    }
    assert!(query("gwam", 1).resolve().is_err());
    assert!(query("cwam", 0).product("foo").resolve().is_err());
}

#[cfg(feature = "grid")]
#[test]
fn wave_and_japan_grids_respect_geographic_boundaries() {
    let near = oxidize_nwp::om::coverage(55., 7.).unwrap();
    for d in ["cwam", "ewam", "gwam"] {
        assert!(near.grids.contains(&d));
    }
    for lon in [-7., 353.] {
        let c = oxidize_nwp::om::coverage(50., lon).unwrap();
        assert!(c.grids.contains(&"ewam") && !c.grids.contains(&"cwam"));
    }
    let tokyo = oxidize_nwp::om::coverage(35.68, 139.69).unwrap();
    for id in ["rsm-daily", "msm-daily", "msm-nc", "gwam"] {
        assert!(tokyo.grids.contains(&id));
    }
    assert!(!tokyo.grids.contains(&"ewam"));
    assert!(
        !oxidize_nwp::om::coverage(-89., 0.)
            .unwrap()
            .grids
            .contains(&"gwam")
    );
}

#[test]
fn australian_archives_use_product_schedules_and_cycle_specific_members() {
    let at = |id: &str, hour| {
        Query::new(
            id,
            format!("2023-01-01T{hour:02}:00:00Z").parse().unwrap(),
            0,
        )
    };
    let sy = at("access-sy", 1);
    assert!(sy.resolve().is_err());
    let file = &sy.product("analysis-pl").resolve().unwrap()[0];
    assert_eq!(file.format, Format::Netcdf);
    assert!(
        file.url
            .ends_with("access-sy/1/20230101/0100/an/pl/air_temp.nc")
    );
    let file = &at("access-g-4003", 6).resolve().unwrap()[0];
    assert!(
        file.url
            .ends_with("access-g/4003/20230101/0600/fc/sfc/temp_scrn.nc")
    );
    assert!(at("access-g", 6).variable("bad").resolve().is_err());
    assert!(
        at("access-ge", 6).member("34").resolve().unwrap()[0]
            .url
            .ends_with("0600/pf/034/sfc/temp_scrn.nc")
    );
    assert!(at("access-ge", 6).member("17").resolve().is_err());
    assert!(at("access-ge", 12).member("18").resolve().is_err());
    assert!(
        at("access-ge", 12).member("0").resolve().unwrap()[0]
            .url
            .contains("/cf/sfc/")
    );
    assert!(
        at("access-bne", 18)
            .product("perturbed-10min")
            .resolve()
            .unwrap()[0]
            .url
            .contains("/pf/018/fcmm/sfc/")
    );
    assert!(at("access-vte", 18).member("29").resolve().is_err());
    assert!(
        at("access-vte", 12)
            .member("11")
            .product("control-10min")
            .resolve()
            .is_err()
    );
    assert!(query("access-sy", 0).resolve().is_err());
    assert!(query("access-g", 1).resolve().is_err());
    let m = oxidize_nwp::model("access-bn").unwrap();
    assert_eq!(m.netcdf_variable("", "", "dewpt_scrn"), "dewpt_scrn");
    assert_eq!(m.netcdf_variable("", "temp_scrn", "time"), "temp_scrn");
}

#[test]
fn access_seasonal_launch_dates_change_for_short_runs_and_the_extension() {
    let at = |day: &str| Query::new("access-s2", format!("{day}T00:00:00Z").parse().unwrap(), 0);
    let feb = at("2004-02-14");
    assert!(feb.resolve().is_err());
    assert!(
        feb.product("hourly").member("e09").resolve().unwrap()[0]
            .url
            .ends_with("raw_model/atmos/tas/hourly/e09/ha_tas_20040214_e09.nc")
    );
    assert!(at("2004-02-22").resolve().is_ok());
    assert!(
        at("2004-02-27")
            .product("daily")
            .member("4")
            .resolve()
            .is_err()
    );
    assert!(
        at("2004-02-28")
            .product("daily")
            .member("4")
            .resolve()
            .is_ok()
    );
    assert!(at("2005-01-01").member("4").resolve().is_err());
    assert!(at("2005-01-01").variable("clt").resolve().is_ok());
    assert!(at("2019-01-01").variable("clt").resolve().is_err());
    assert!(at("2019-01-31").resolve().is_err());
    assert!(
        at("2020-10-26").member("3").resolve().unwrap()[0]
            .url
            .ends_with("extension/hindcast/raw_model/atmos/tas/monthly/e03/ma_tas_20201026_e03.nc")
    );
    assert!(at("2020-11-01").resolve().is_err());
    let cal = |day: &str| {
        Query::new(
            "access-s2-calibrated",
            format!("{day}T00:00:00Z").parse().unwrap(),
            0,
        )
    };
    assert!(
        cal("2005-01-01").resolve().unwrap()[0]
            .url
            .ends_with("maq5_pr_20050101_e01.nc")
    );
    assert!(cal("2019-01-01").resolve().is_err());
}

#[test]
fn auswave_prefers_a_shared_grid_and_respects_explicit_products() {
    let q = || Query::new("auswave-g", "2024-12-09T12:00:00Z".parse().unwrap(), 0);
    let point = |lon| oxidize_nwp::Location {
        id: format!("site{lon}"),
        latitude: -19.,
        longitude: lon,
    };
    let fiji = q().for_locations(&[point(178.)]).unwrap();
    assert!(
        fiji.resolve().unwrap()[0]
            .url
            .ends_with("20241209/1200/FJ01.grid.20241209T1200Z.nc")
    );
    assert_eq!(
        q().for_locations(&[point(178.), point(-160.)])
            .unwrap()
            .product,
        "AIS.grid"
    );
    assert_eq!(
        q().product("FJ01.spec")
            .for_locations(&[point(178.)])
            .unwrap()
            .product,
        "FJ01.spec"
    );
    assert!(q().for_locations(&[point(151.)]).is_err());
    assert!(query("auswave-nat", 0).resolve().is_err());
}
