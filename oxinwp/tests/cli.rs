use serde_json::Value;
use std::process::{Command, Output};

fn invoke(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_oxinwp"))
        .args(args)
        .output()
        .unwrap()
}

#[test]
fn constrained_commands_reject_invalid_input_locally() {
    for args in [
        vec!["watch", "gfs"],
        vec!["watch", "gfs", "-s", "["],
        vec!["watch", "gfs", "-s", "TMP", "--source", "no-such-mirror"],
        vec!["watch", "gfs", "--whole", "--run", "2025010100"],
        vec!["watch", "gfs", "--whole", "--interval", "1"],
        vec!["watch", "ncep-r1", "--whole"],
        vec!["monitor", "gfs", "--max-age", "12", "--run", "2025010100"],
        vec!["models", "--lat", "40"],
        vec!["models", "--lat", "40", "--lon", "-97", "--all"],
        vec!["grib", "gfs", "--message", "1", "--diagnostics"],
        vec!["zarr", "foo", "--field", "tmp", "--lat", "40"],
        vec![
            "zarr",
            "foo",
            "--field",
            "tmp",
            "--lat",
            "40",
            "--lon",
            "1",
            "--select",
            "time=4..0",
        ],
    ] {
        let r = invoke(&args);
        assert!(!r.status.success());
        let err = String::from_utf8_lossy(&r.stderr);
        assert!(
            !err.contains("panicked")
                && !err.contains("HTTP ")
                && !err.contains("error sending request"),
            "{args:?} {err}"
        );
    }
}

#[test]
fn local_grid_candidates() {
    let value = json(&[
        "models", "hrrr", "--lat", "35.2", "--lon", "-97.4", "--json",
    ]);
    assert_eq!(value["grids"][0], "hrrr");
    assert!(
        value["collections"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x == "ncep_hrrr_conus")
    );
}
fn json(args: &[&str]) -> Value {
    let r = invoke(args);
    assert!(r.status.success(), "{}", String::from_utf8_lossy(&r.stderr));
    serde_json::from_slice(&r.stdout).unwrap()
}

#[test]
fn remote_grib_rejects_ambiguous_arguments_before_network() {
    for args in [
        vec!["grib", "gfs"],
        vec!["grib", "gfs", "--message", "1", "-s", "TMP"],
        vec!["grib", "gfs", "--message", "1", "--lat", "14.6"],
        vec!["grib", "gfs", "--message", "1", "--profile"],
        vec!["grib", "gfs", "--message", "1", "--lat", "91", "--lon", "0"],
        vec!["grib", "https://example.invalid/a", "-s", "TMP"],
        vec![
            "grib",
            "gfs",
            "--index",
            "https://example.invalid/a",
            "-s",
            "TMP",
        ],
    ] {
        let output = invoke(&args);
        assert!(
            !output.status.success() && output.stdout.is_empty(),
            "{args:?}"
        );
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(
            !stderr.contains("panicked") && !stderr.contains("error sending request"),
            "{stderr}"
        );
    }
}

#[test]
fn forecast_end_hour_and_file_centre_are_distinct() {
    let out = json(&["urls", "geos-fp", "-r", "2026121800", "--json"]);
    assert_eq!(out["query"]["hour"], 1);
    assert_eq!(out["valid_time"], "2026-12-18T00:30:00Z");
}
#[test]
fn reports_explicit_run_and_normalized_alias_without_network() {
    let report = json(&[
        "urls",
        "ecmwf",
        "--json",
        "--run",
        "2025-01-01T08:00:00+08:00",
        "-f",
        "6",
        "--source",
        "aws",
    ]);
    assert_eq!(report["query"]["model"], "ifs");
    assert_eq!(report["valid_time"], "2025-01-01T06:00:00Z");
    assert_eq!(report["sources"].as_array().unwrap().len(), 1);
    assert!(
        report["sources"][0]["index"]
            .as_str()
            .unwrap()
            .ends_with(".index")
    );
}

#[test]
fn searchable_catalog_matches_library() {
    let catalog = json(&["models", "--json"]);
    assert_eq!(
        catalog.as_array().unwrap().len(),
        oxidize_nwp::models().len()
    );
    let list = json(&["models", "--point", "ensemble", "--json", "gefs025"]);
    assert!(
        list.as_array()
            .unwrap()
            .contains(&Value::from("ncep_gefs025"))
    );
    let filtered = json(&["models", "--json", "hrrrak"]);
    assert_eq!(filtered[0]["id"], "hrrr-ak");
}

#[test]
fn rejects_mistakes_before_transfer() {
    for args in [
        &["urls", "bogus", "-r", "2025010100"][..],
        &["urls", "gfs", "-r", "2025010101"],
        &["urls", "hrrr", "-r", "2025010100", "--region", "ak"],
        &[
            "urls",
            "gfs",
            "-r",
            "2025010100",
            "--source",
            "no-such-mirror",
        ],
        &["batch", "gfs", "-r", "2025010100", "--hours", "0..2:0"],
        &["fetch", "gfs", "--offline"],
        &[
            "fetch",
            "gfs",
            "--overwrite",
            "--offline",
            "-r",
            "2025010100",
        ],
        &["om", "test", "--spatial", "--variable", "temperature_2m"],
        &["compare", "-m", "test#0..64", "--lat", "1", "--lon", "1"],
        &["compare", "-m", "test#7..2", "--lat", "1", "--lon", "1"],
        &[
            "compare",
            "-m",
            "test#0..1",
            "--lat",
            "1",
            "--lon",
            "1",
            "--min-models",
            "3",
        ],
        &[
            "history",
            "test",
            "-v",
            "field",
            "--start",
            "2024120100",
            "--lat",
            "1",
        ],
        &[
            "om-read", "test", "--row", "1", "--column", "0", "--steps", "2..0",
        ],
        &[
            "point",
            "--lat",
            "1",
            "--lon",
            "1",
            "--hourly",
            "a,b",
            "--summary",
        ],
    ] {
        let report = invoke(args);
        assert!(!report.status.success(), "{args:?}");
        assert!(!report.stderr.is_empty());
    }
}

#[test]
fn offline_cache_miss_never_creates_files() {
    let dir = tempfile::tempdir().unwrap();
    let output = dir.path().join("field.grib2");
    let report = invoke(&[
        "fetch",
        "gfs",
        "--offline",
        "--run",
        "2025010100",
        "-o",
        output.to_str().unwrap(),
    ]);
    assert!(!report.status.success());
    assert!(String::from_utf8_lossy(&report.stderr).contains("unavailable offline"));
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
}

#[test]
fn archive_overrides_use_provider_layouts_and_reject_embedded_secrets() {
    for (key, args, suffix) in [
        (
            "HREF",
            vec!["href-ensemble", "-r", "2026101700", "-f", "7"],
            "href.20261017/ensprod/href.t00z.conus.mean.f07.grib2",
        ),
        (
            "SREF",
            vec!["sref", "-r", "2026102903", "-p", "212-1h-prob"],
            "sref.20261029/03/ensprod/sref.t03z.pgrb212.prob_1hrly.grib2",
        ),
        (
            "MMSF",
            vec!["mmsf", "--valid", "2027070100", "-p", "7m"],
            "20261201/00z/ifs/0p25/mmsf/20261201000000-7m-mmsf-fc.grib2",
        ),
        (
            "SOCIB",
            vec!["wmop", "-r", "2026122000"],
            "hydrodynamics/wmop_surface/2026/12/roms_wmop_surface_20261220.nc",
        ),
    ] {
        let invoke = |root: &str| {
            Command::new(env!("CARGO_BIN_EXE_oxinwp"))
                .args(["--json", "urls"])
                .args(&args)
                .env(format!("OXINWP_{key}_ROOT"), root)
                .output()
                .unwrap()
        };
        let base = "https://weather.example/archive/";
        let out = invoke(base);
        assert!(out.status.success(), "{key}: {:?}", out.stderr);
        let report: Value = serde_json::from_slice(&out.stdout).unwrap();
        let sources = report["sources"].as_array().unwrap();
        assert_eq!(sources[0]["url"], format!("{base}{suffix}"));
        assert!(
            sources
                .iter()
                .all(|s| s["url"].as_str().unwrap().starts_with(base))
        );
        if key == "SOCIB" {
            assert_eq!(
                sources[1]["url"],
                format!(
                    "{base}hydrodynamics/model_run_aggregation/wmop_surface/files/2026/12/roms_wmop_surface_20261220.nc"
                )
            );
        } else {
            assert_eq!(sources.len(), 1);
            assert!(sources[0]["index"].as_str().unwrap().starts_with(base));
        }
        let bad = invoke("https://weather.example/archive/?key=private-example");
        assert!(!bad.status.success());
        assert!(!String::from_utf8_lossy(&bad.stderr).contains("private-example"));
    }
}
