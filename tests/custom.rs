//! One installation per process. Invalid documents must never change the registry.
use oxidize_nwp::{Query, catalog::register_catalog, models};
use serde_json::{Value, json};

#[test]
fn validate_before_registering_models() {
    let count = models().len();
    let mut doc: Value = serde_json::from_str(include_str!("../examples/models.json")).unwrap();
    doc["models"].as_array_mut().unwrap().push(json!({
        "id":"pacific-demo", "name":"Pacific", "provider":"Test",
        "docs":"https://example.org/","products":["sfc"],"cycles":[0,12],
        "step":3,"first_hour":3,"max_hour":12,
        "bounds":[170,-30,-170,30],
        "options":{"variable":["t","u"],"region":["se","nw"]},
        "mirrors":[{"name":"origin","url":"https://example.org/{region}/{variable}/{date}/{cycle}/{f03}"}]
    }));
    let install = |d: &Value| register_catalog(&serde_json::to_vec(d).unwrap());
    for (path, wrong) in [
        ("/version", json!(2)),
        ("/models/1/id", json!("gfs")),
        ("/models/1/id", json!("demo-global")),
        ("/models/1/options/region", json!([".."])),
        ("/models/1/bounds", json!([0, 30, 0, 0])),
        ("/models/1/step", json!(0)),
        ("/models/1/cycles", json!([6, 6])),
        (
            "/models/1/mirrors/0/url",
            json!("https://{region}.example.org/{variable}"),
        ),
        (
            "/models/1/mirrors/0/url",
            json!("https://x@y.org/{region}/{variable}"),
        ),
        (
            "/models/1/mirrors/0/url",
            json!("https://example.org/{region}/{variable}/{bad}"),
        ),
        ("/models/0/mirrors/0/index", json!("http://example.org/a")),
        ("/models/0/mirrors/1/name", json!("aws")),
    ] {
        let mut bad = doc.clone();
        *bad.pointer_mut(path).unwrap() = wrong;
        assert!(install(&bad).is_err(), "{path}");
        assert_eq!(models().len(), count);
    }
    assert!(register_catalog(&vec![0; 1_048_577]).is_err());
    assert_eq!(install(&doc).unwrap(), 2);
    assert!(install(&doc).is_err());
    assert_eq!(models().len(), count + 2);
    let q = |id, h| Query::new(id, "2025-01-01T00:00:00Z".parse().unwrap(), h);
    let sources = q("DEMO-GLOBAL", 3).resolve().unwrap();
    assert_eq!(sources.len(), 2);
    assert!(
        sources[0]
            .url
            .ends_with("/gfs.20250101/00/atmos/gfs.t00z.pgrb2.0p25.f003")
    );
    assert_eq!(sources[1].index, Some(format!("{}.idx", sources[1].url)));
    let run = q("pacific-demo", 6);
    assert_eq!(
        run.resolve().unwrap()[0].url,
        "https://example.org/se/t/20250101/00/006"
    );
    assert!(
        run.clone().variable("u").region("nw").resolve().unwrap()[0]
            .url
            .contains("/nw/u/")
    );
    assert!(run.clone().region("xx").resolve().is_err());
    assert!(run.clone().member("x").resolve().is_err());
    assert!(q("pacific-demo", 0).resolve().is_err());
    assert!(q("pacific-demo", 4).resolve().is_err());
    assert!(q("pacific-demo", 15).resolve().is_err());
    #[cfg(feature = "grid")]
    for (lon, expected) in [(175., true), (-175., true), (180., true), (30., false)] {
        assert_eq!(
            oxidize_nwp::om::coverage(0., lon)
                .unwrap()
                .grids
                .contains(&"pacific-demo"),
            expected
        );
    }
}
