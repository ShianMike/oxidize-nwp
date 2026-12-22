#![cfg(feature = "grid")]

use oxidize_nwp::{
    Client, Format, Source,
    om::{self, Cell, Read},
};
use std::{io::Write, thread, time::Duration};
use tiny_http::{Header, Response, Server};

// A two-by-two, two-time OM v3 grid. The data and its directory are separated
// to force the same random accesses as in a large forecast. No external fixture.
fn fixture() -> Vec<u8> {
    fn add(b: &mut Vec<u8>, v: &[u8]) -> (u64, u64) {
        let span = (b.len() as u64, v.len() as u64);
        b.extend(v);
        span
    }
    fn tag(kind: u8, codec: u8, name: &str, count: u32) -> Vec<u8> {
        let mut h = vec![kind, codec];
        h.extend((name.len() as u16).to_le_bytes());
        h.extend(count.to_le_bytes());
        h
    }
    fn attr(b: &mut Vec<u8>, name: &str, value: &str) -> (u64, u64) {
        let mut data = tag(11, 4, name, 0);
        data.extend((value.len() as u64).to_le_bytes());
        data.extend(value.as_bytes());
        data.extend(name.as_bytes());
        add(b, &data)
    }
    let mut b = b"OM\x03".to_vec();
    b.extend([10, 0xc2, 2]); // constant signed delta +1
    b.resize(8192, 0);
    let time = b.len() as u64;
    b.extend([0, 13, 32, 28]); // epoch seconds 0, 3600
    let lut = b.len() as u64;
    b.extend([3, 0xc2, 3]);
    let tlut = b.len() as u64;
    b.extend([0xa0, 0, 0xc3, 4]); // 8192, 8196
    let mut clock = tag(18, 2, "time", 0);
    for word in [4, tlut, 1, 1f32.to_bits() as u64, 2, 2] {
        clock.extend(word.to_le_bytes());
    }
    clock.extend(b"time");
    assert_eq!(time, 8192);
    let mut date = tag(7, 4, "forecast_reference_time", 0);
    date.extend(0u64.to_le_bytes());
    date.extend(b"forecast_reference_time");
    let children = [
        add(&mut b, &date),
        add(&mut b, &clock),
        attr(&mut b, "unit", "K"),
        attr(&mut b, "coordinates", "lat lon time"),
        attr(
            &mut b,
            "crs_wkt",
            r#"GEOGCRS["WGS 84",BBOX[10,120,11,121]]"#,
        ),
    ];
    let mut a = tag(20, 0, "t", children.len() as u32);
    for word in [3, lut, 3, 2f32.to_bits() as u64] {
        a.extend(word.to_le_bytes());
    }
    for (_, n) in children {
        a.extend(n.to_le_bytes());
    }
    for (pos, _) in children {
        a.extend(pos.to_le_bytes());
    }
    for _ in 0..6 {
        a.extend(2u64.to_le_bytes());
    }
    a.extend(b"t");
    let (pos, n) = add(&mut b, &a);
    b.extend(b"OM\x03\0\0\0\0\0");
    b.extend(pos.to_le_bytes());
    b.extend(n.to_le_bytes());
    b
}

fn query() -> Read {
    Read::new(Cell::Point {
        lat: 10.9,
        lon: 121.1,
    })
}

#[tokio::test]
async fn invalid_member_ranges_fail_before_opening_a_connection() {
    let c = Client::new(1).unwrap();
    let mut q = query();
    q.variable = Some("t".into());
    for (start, end) in [(0, 64), (usize::MAX, 0), (0, usize::MAX)] {
        let err = c
            .om_members("test", None, &q, start..=end, 4096)
            .await
            .unwrap_err();
        assert!(err.to_string().contains("consecutive members"));
    }
    q.member = Some(0);
    assert!(
        c.om_members("test", None, &q, 0..=1, 4096)
            .await
            .unwrap_err()
            .to_string()
            .contains("single member")
    );
}

#[tokio::test]
async fn anonymous_arrays_do_not_inherit_unverified_labels() {
    let mut data = fixture();
    let trailer = data.len() - 24;
    let pos = u64::from_le_bytes(data[trailer + 8..trailer + 16].try_into().unwrap()) as usize;
    data[pos + 2] = 0;
    data.remove(trailer - 1);
    data[trailer + 15..].copy_from_slice(&((trailer - pos - 1) as u64).to_le_bytes());
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(&data).unwrap();
    let mut q = query();
    q.variable = Some("incorrect_label".into());
    assert_eq!(om::read(f.path(), &q).await.unwrap().variable, None);
}

#[tokio::test]
async fn repeated_cached_descriptors_are_rejected() {
    let mut data = fixture();
    let trailer = data.len() - 24;
    let pos = u64::from_le_bytes(data[trailer + 8..trailer + 16].try_into().unwrap()) as usize;
    let offsets = pos + 40 + 5 * 8;
    data.copy_within(offsets..offsets + 8, offsets + 8);
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(&data).unwrap();
    let error = om::read(f.path(), &query()).await.unwrap_err();
    assert!(error.to_string().contains("overlapping"));
}

#[tokio::test]
async fn local_and_geographic_reads_use_actual_embedded_times() {
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(&fixture()).unwrap();
    let s = om::read(f.path(), &query()).await.unwrap();
    assert_eq!(s.variable.as_deref(), Some("t"));
    assert_eq!(s.units.as_deref(), Some("K"));
    assert_eq!(s.values, [Some(26.), Some(28.)]);
    assert_eq!(s.times[1].timestamp(), 3600);
    assert_eq!((s.latitude, s.longitude), (Some(11.), Some(121.)));
    let mut q = Read::new(Cell::Index { row: 0, column: 1 });
    q.steps = Some((1, 1));
    assert_eq!(om::read(f.path(), &q).await.unwrap().values, [Some(12.)]);
    q.steps = Some((1, 2));
    assert!(om::read(f.path(), &q).await.is_err());
}

async fn remote(tags: &'static [&'static str], budget: u64) -> anyhow::Result<om::Series> {
    let server = Server::http("127.0.0.1:0").unwrap();
    let src = Source::new(
        "test",
        format!("http://{}/a.om?secret=key", server.server_addr()),
    )
    .format(Format::Om);
    let job = thread::spawn(move || {
        let data = fixture();
        let n = data.len();
        for (i, &tag) in tags.iter().enumerate() {
            let req = server
                .recv_timeout(Duration::from_secs(4))
                .unwrap()
                .unwrap();
            let range = req
                .headers()
                .iter()
                .find(|h| h.field.equiv("Range"))
                .unwrap()
                .value
                .as_str();
            let (start, end) = if i == 0 {
                assert_eq!(range, "bytes=-4096");
                (n - 4096, n - 1)
            } else {
                assert_eq!(range, "bytes=3-5");
                (3, 5)
            };
            let mut r = Response::from_data(data[start..=end].to_owned());
            if tag != "ignored" {
                let first = if tag == "wrong" { start + 1 } else { start };
                r = r
                    .with_status_code(206)
                    .with_header(
                        Header::from_bytes("Content-Range", format!("bytes {first}-{end}/{n}"))
                            .unwrap(),
                    )
                    .with_header(Header::from_bytes("ETag", tag).unwrap());
            }
            let _ = req.respond(r);
        }
    });
    let result = Client::new(1)?.om_read(&src, &query(), budget).await;
    job.join().unwrap();
    result
}

#[tokio::test]
async fn remote_reads_only_tail_and_cell_chunk() {
    let result = remote(&["a", "a"], 4099).await.unwrap();
    assert_eq!(result.values, [Some(26.), Some(28.)]);
    let t = result.transfer.unwrap();
    assert_eq!((t.requests, t.bytes), (2, 4099));
    assert!(!t.url.contains("secret"));
}

#[tokio::test]
async fn refuses_changed_objects_bad_suffix_ranges_and_excess_data() {
    for (tags, budget, msg) in [
        (&["a", "b"][..], 4099, "changed"),
        (&["a"][..], 4096, "limit"),
        (&["ignored"][..], 4096, "ignored"),
        (&["wrong"][..], 4096, "wrong Content-Range"),
    ] {
        let error = remote(tags, budget).await.unwrap_err();
        let text = format!("{error:#}");
        assert!(text.contains(msg), "{text}");
        assert!(!text.contains("secret"));
    }
}
