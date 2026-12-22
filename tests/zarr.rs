#![cfg(feature = "zarr")]
use oxidize_nwp::{Client, zarr::Selection};
use serde_json::json;
use std::time::Duration;
use tiny_http::{Header, Response, Server};

fn dataset(change: bool) -> (String, std::thread::JoinHandle<()>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/sample.zarr", server.server_addr());
    let thread = std::thread::spawn(move || {
        let mut data = json!({"zarr_consolidated_format":1,"metadata":{}});
        for name in ["lat", "lon", "time"] {
            data["metadata"][format!("{name}/.zarray")] = json!({"zarr_format":2,"dtype":"<f4","chunks":[2],"shape":[2],"order":"C","fill_value":null,"compressor":null,"filters":null});
            data["metadata"][format!("{name}/.zattrs")] = json!({"_ARRAY_DIMENSIONS":[name]});
        }
        data["metadata"]["time/.zattrs"]["units"] = json!("hours since 2020-01-01");
        data["metadata"]["t/.zarray"] = json!({"zarr_format":2,"dtype":">i4","chunks":[2,2,2],"shape":[2,2,2],"order":"C","fill_value":-999,"compressor":null,"filters":null});
        data["metadata"]["t/.zattrs"] =
            json!({"_ARRAY_DIMENSIONS":["time","lon","lat"],"scale_factor":0.5,"add_offset":1.0});
        for _ in 0..7 {
            let Some(req) = server.recv_timeout(Duration::from_secs(3)).unwrap() else {
                return;
            };
            let body = match req.url().strip_prefix("/sample.zarr/").unwrap() {
                ".zmetadata" => serde_json::to_vec(&data).unwrap(),
                "time/0" => [0f32, 6.].map(f32::to_le_bytes).concat(),
                "lat/0" => [52f32, 51.].map(f32::to_le_bytes).concat(),
                "lon/0" => [357f32, 358.].map(f32::to_le_bytes).concat(),
                "t/0.0.0" => {
                    let h = req
                        .headers()
                        .iter()
                        .find(|h| h.field.equiv("range"))
                        .unwrap()
                        .value
                        .as_str();
                    let (start, v) = match h {
                        "bytes=0-3" => (0, 0i32),
                        "bytes=8-15" => (8, 12),
                        "bytes=24-31" => (24, 16),
                        "bytes=12-15" => (12, 42),
                        "bytes=28-31" => (28, -999),
                        _ => panic!("unexpected {h}"),
                    };
                    let mut payload = v.to_be_bytes().to_vec();
                    match start {
                        8 => payload.extend(42i32.to_be_bytes()),
                        24 => payload.extend((-999i32).to_be_bytes()),
                        _ => {}
                    }
                    let cr = format!("bytes {start}-{}/32", start + payload.len() - 1);
                    let tag = if change && start > 0 {
                        "different"
                    } else {
                        "same"
                    };
                    req.respond(
                        Response::from_data(payload)
                            .with_status_code(206)
                            .with_header(Header::from_bytes("Content-Range", cr).unwrap())
                            .with_header(Header::from_bytes("ETag", tag).unwrap()),
                    )
                    .unwrap();
                    if change && start > 0 {
                        return;
                    }
                    continue;
                }
                _ => panic!("unexpected URL"),
            };
            req.respond(Response::from_data(body)).unwrap();
        }
    });
    (url, thread)
}

#[tokio::test]
async fn sparse_read_and_validator() {
    let client = Client::new(1).unwrap();
    let query = Selection::new("t", 51.1, -2.1)
        .select("time", 0, 1)
        .unwrap();
    let (url, thread) = dataset(false);
    let r = client.zarr(&url, Some(&query), 4096).await.unwrap();
    thread.join().unwrap();
    assert_eq!(r.points.len(), 2);
    assert_eq!(r.points[0].value, Some(22.));
    assert_eq!(r.points[1].value, None);
    assert_eq!(r.points[1].valid_time.unwrap().timestamp(), 1577858400);
    assert_eq!(r.transfer.field_bytes, 12);
    assert_eq!(r.transfer.requests, 7);
    let (url, thread) = dataset(true);
    let err = client.zarr(&url, Some(&query), 4096).await.unwrap_err();
    assert!(err.to_string().contains("changed"));
    thread.join().unwrap();
}

#[tokio::test]
async fn rejects_bad_targets_before_network() {
    let c = Client::new(1).unwrap();
    for path in [
        "../foo",
        "https://example.org/a?x=1",
        "https://user@example.org/a",
    ] {
        assert!(c.zarr(path, None, 4096).await.is_err());
    }
    assert!(c.zarr("some/path", None, 0).await.is_err());
    assert!(Selection::new("t", 0., 0.).select("time", 2, 1).is_err());
}

#[tokio::test]
async fn sites_share_requests_and_keep_order_across_missing_values() {
    use oxidize_nwp::Location;
    let c = Client::new(3).unwrap();
    let q = Selection::new("t", 0., 0.).select("time", 0, 1).unwrap();
    let site = |id: &str, latitude, longitude| Location {
        id: id.into(),
        latitude,
        longitude,
    };
    let sites = [
        site("south", 51.1, -2.1),
        site("north", 52., 358.),
        site("same", 51., 358.),
    ];
    for invalid in [
        &sites[..0],
        &[sites[0].clone(), sites[0].clone()],
        &[site("bad", 91., 10.)],
    ] {
        let err = c
            .zarr_points("bad url", &q, invalid, 4096)
            .await
            .unwrap_err();
        assert!(!err.to_string().contains("dataset path"));
    }
    let (url, handle) = dataset(false);
    let result = c.zarr_points(&url, &q, &sites, 4096).await.unwrap();
    handle.join().unwrap();
    assert_eq!(result.transfer.requests, 7);
    assert_eq!(result.transfer.chunks, 1);
    assert_eq!(result.transfer.field_bytes, 20);
    assert_eq!(result.points.len(), 3);
    for (row, expected) in result.points.iter().zip(&sites) {
        assert_eq!(row.site.id, expected.id);
        assert_eq!(row.samples.len(), 2);
        assert_eq!(row.samples[1].valid_time.unwrap().timestamp(), 1577858400);
    }
    assert_eq!(result.points[0].samples[1].value, None);
    assert_eq!(result.points[1].samples[0].value, Some(7.));
    assert_eq!(result.points[1].samples[1].value, Some(9.));
    assert_eq!(result.points[2].samples[0].value, Some(22.));
    assert_eq!(result.points[2].samples[1].value, None);
    let (url, handle) = dataset(true);
    assert!(
        c.zarr_points(&url, &q, &sites, 4096)
            .await
            .unwrap_err()
            .to_string()
            .contains("changed")
    );
    handle.join().unwrap();
}
