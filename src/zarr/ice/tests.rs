use super::*;
use tiny_http::{Header, Response, Server};
use zstd::bulk::compress;

#[test]
fn identifiers_header_and_bounds() {
    assert_eq!(key([0; 12]), "00000000000000000000");
    assert_eq!(key([255; 12]), "ZZZZZZZZZZZZZZZZZZZG");
    let mut v = vec![0; 39];
    v[..12].copy_from_slice("ICE🧊CHUNK".as_bytes());
    v[36..39].copy_from_slice(&[2, 6, 1]);
    v.extend(compress(b"metadata", 1).unwrap());
    assert_eq!(decode(&v, 6).unwrap(), b"metadata");
    assert!(decode(&v, 2).is_err());
    assert!(stream::unpack(&v[39..], 7).is_err());
    for n in 0..v.len() {
        assert!(decode(&v[..n], 6).is_err());
    }
    v.push(0);
    assert!(decode(&v, 6).is_err());

    // Single table with one inline byte, an absent field and a default scalar.
    let mut table = *b"\x10\0\0\0Ichk\x06\0\x05\0\x04\0\0\0\x08\0\0\0\x09";
    let t = Table::root(&table).unwrap();
    assert_eq!(t.number::<1>(0).unwrap(), [9]);
    assert_eq!(t.number::<4>(1).unwrap(), [0; 4]);
    assert!(t.id::<8>(0).is_err() && t.child(0).is_err());
    for n in 0..table.len() {
        assert!(Table::root(&table[..n]).is_err());
    }
    table[16..20].copy_from_slice(&i32::MIN.to_le_bytes());
    assert!(Table::root(&table).is_err());
    table[0..4].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(Table::root(&table).is_err());
}

#[tokio::test]
async fn seasonal_targets_are_fixed_and_bounded() {
    let client = Client::new(1).unwrap();
    for store in [
        "seas5/../x",
        "seas5-pl?x",
        "https://example.com",
        "arco-era5",
    ] {
        assert!(client.seasonal_runs(store, "t2m", 4096).await.is_err());
    }
    assert!(client.seasonal_runs("seas5", "t2m", 0).await.is_err());
    assert!(client.zarr("ifs-46", None, 129 << 20).await.is_err());
}

#[tokio::test]
async fn bounded_prefix_reads_duplicate_cells_and_validator_changes() {
    // Incompressible first half followed by zeros makes the proportional
    // estimate short for later cells. A second range is then required.
    let mut state = 1u32;
    let mut raw = vec![0u8; 2 << 20];
    for x in raw[..1 << 20].as_chunks_mut::<4>().0 {
        state = state.wrapping_mul(1664525).wrapping_add(1013904223);
        x.copy_from_slice(&state.to_le_bytes());
    }
    raw[..4].copy_from_slice(&f32::NAN.to_le_bytes());
    let off = 900_000;
    raw[off..off + 4].copy_from_slice(&(-23.5f32).to_le_bytes());
    let encoded = compress(&raw, 1).unwrap();
    let len = encoded.len();
    let a: Array = serde_json::from_value(serde_json::json!({
        "shape":[524288],"chunks":[524288],"dtype":"<f4","order":"C",
        "compressor":null,"filters":null,"fill_value":"NaN","zarr_format":3
    }))
    .unwrap();
    let client = Client::new(1).unwrap();
    for (cell, budget, changed, expected) in [
        (4, len, false, 1),
        (off, len, false, 2),
        (off, len, true, 2),
        (off, 1024, false, 1),
    ] {
        let server = Server::http("127.0.0.1:0").unwrap();
        let url = format!("http://{}/test", server.server_addr());
        let data = encoded.clone();
        let task = std::thread::spawn(move || {
            let mut start = 0;
            for i in 0..expected {
                let req = server
                    .recv_timeout(std::time::Duration::from_secs(5))
                    .unwrap()
                    .unwrap();
                let range = req
                    .headers()
                    .iter()
                    .find(|h| h.field.equiv("range"))
                    .unwrap()
                    .value
                    .as_str();
                let (s, e) = range
                    .strip_prefix("bytes=")
                    .unwrap()
                    .split_once('-')
                    .unwrap();
                assert_eq!(s.parse::<usize>().unwrap(), start);
                let end = e.parse::<usize>().unwrap();
                let tag = if i > 0 && changed { "changed" } else { "fixed" };
                req.respond(
                    Response::from_data(data[start..=end].to_vec())
                        .with_status_code(206)
                        .with_header(
                            Header::from_bytes(
                                "Content-Range",
                                format!("bytes {start}-{end}/{len}"),
                            )
                            .unwrap(),
                        )
                        .with_header(Header::from_bytes("ETag", tag).unwrap()),
                )
                .unwrap();
                start = end + 1;
            }
        });
        let mut r = Reader::new(&client, url.clone(), budget as u64);
        let mut out = [None; 3];
        let result = stream::sample(
            &mut r,
            &url,
            0..len,
            raw.len(),
            &a,
            &[(0, 2), (cell, 1), (cell, 0)],
            &mut out,
        )
        .await;
        task.join().unwrap();
        assert_eq!(r.transfer.requests, expected);
        assert!(r.transfer.bytes <= budget as u64);
        if changed || budget < len {
            assert!(result.is_err());
        } else {
            result.unwrap();
            assert!(out[2].is_none());
            assert_eq!(out[0], out[1]);
            if cell == off {
                assert_eq!(out[0], Some(-23.5));
            } else {
                assert!(r.transfer.field_bytes < len as u64 / 4);
            }
        }
    }
}
