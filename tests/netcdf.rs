#![cfg(feature = "netcdf")]

use oxidize_nwp::{
    Client, Format, Source,
    netcdf::{Selection, read},
};
use std::{io::Write, thread, time::Duration};
use tiny_http::{Header, Response, Server};

const PAGE: usize = 128 * 1024;

// Write a tiny, self-contained classic NetCDF fixture. The last field spans a
// page boundary so remote tests exercise a real multi-page range and EOF.
fn fixture() -> Vec<u8> {
    with_epoch("hours since 2025-01-01 00:00:00")
}
fn with_epoch(time_unit: &str) -> Vec<u8> {
    classic(time_unit, 1)
}
fn word(b: &mut Vec<u8>, n: u32) {
    b.extend(n.to_be_bytes());
}
fn string(b: &mut Vec<u8>, s: &str) {
    word(b, s.len() as u32);
    b.extend(s.as_bytes());
    b.resize(b.len().next_multiple_of(4), 0);
}

fn classic(time_unit: &str, rank: usize) -> Vec<u8> {
    timed_classic(time_unit, rank, None, None)
}

fn timed_classic(
    time_unit: &str,
    rank: usize,
    calendar: Option<&str>,
    days: Option<[f64; 2]>,
) -> Vec<u8> {
    let (time_kind, time_size) = if days.is_some() { (6, 16) } else { (4, 8) };
    let mut b = b"CDF\x01".to_vec();
    for n in [0, 10, 3] {
        word(&mut b, n);
    }
    let (y, x) = if rank == 1 {
        ("latitude", "longitude")
    } else {
        ("y", "x")
    };
    for (name, len) in [("time", 2), (y, 2), (x, 3)] {
        string(&mut b, name);
        word(&mut b, len);
    }
    for n in [0, 0, 11, 4] {
        word(&mut b, n);
    }
    let mut starts = vec![];
    let (ydims, xdims, nlat, nlon) = match rank {
        1 => (&[1][..], &[2][..], 8, 12),
        2 => (&[1, 2][..], &[1, 2][..], 24, 24),
        _ => (&[0, 1, 2][..], &[0, 1, 2][..], 48, 48),
    };
    for (name, dims, unit, kind, size) in [
        ("time", &[0][..], time_unit, time_kind, time_size),
        ("latitude", ydims, "degrees_north", 5, nlat),
        ("longitude", xdims, "degrees_east", 5, nlon),
        ("t", &[0, 1, 2][..], "K", 3, 24),
    ] {
        string(&mut b, name);
        word(&mut b, dims.len() as u32);
        for &i in dims {
            word(&mut b, i);
        }
        word(&mut b, 12);
        word(
            &mut b,
            if name == "t" {
                4
            } else {
                1 + u32::from(name == "time" && calendar.is_some())
            },
        );
        string(&mut b, "units");
        word(&mut b, 2);
        string(&mut b, unit);
        if name == "time"
            && let Some(calendar) = calendar
        {
            string(&mut b, "calendar");
            word(&mut b, 2);
            string(&mut b, calendar);
        }
        if name == "t" {
            string(&mut b, "_FillValue");
            word(&mut b, 3);
            word(&mut b, 1);
            b.extend((-9999i16).to_be_bytes());
            b.extend([0, 0]);
            for (key, value) in [("scale_factor", 0.5f32), ("add_offset", 270.)] {
                string(&mut b, key);
                word(&mut b, 5);
                word(&mut b, 1);
                word(&mut b, value.to_bits());
            }
        }
        word(&mut b, kind);
        word(&mut b, size);
        starts.push(b.len());
        word(&mut b, 0);
    }
    let header = b.len();
    for (index, pos) in starts.into_iter().zip([
        header,
        header + time_size as usize,
        header + time_size as usize + nlat as usize,
        2 * PAGE - 4,
    ]) {
        b[index..index + 4].copy_from_slice(&(pos as u32).to_be_bytes());
    }
    if let Some(values) = days {
        for x in values {
            b.extend(x.to_be_bytes());
        }
    } else {
        word(&mut b, 0);
        word(&mut b, 6);
    }
    if rank == 1 {
        for x in [20.0f32, 10., 358., 359., 0.] {
            word(&mut b, x.to_bits());
        }
    } else {
        for values in [
            [10.0f32, 10.1, 10.2, 9., 9.1, 9.2],
            [178., 179., -180., 178.2, 179.2, -179.8],
        ] {
            for t in 0..rank - 1 {
                for value in values {
                    word(&mut b, (value + t as f32).to_bits());
                }
            }
        }
    }
    b.resize(2 * PAGE - 4, 0);
    for x in [0i16, 2, 4, 6, 8, 10, 12, 14, 16, 18, -9999, 22] {
        b.extend(x.to_be_bytes());
    }
    b
}

#[test]
fn curvilinear_points_and_moving_grids() {
    for rank in [2, 3] {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(&classic("hours since 2025-01-01 00:00:00", rank))
            .unwrap();
        let q = Selection::new("t").at(9.21, 180.15);
        let first = q.clone().select("time", 0, 0).unwrap();
        let s = read(file.path(), Some(&first)).unwrap().selection.unwrap();
        let p = s.point.unwrap();
        assert!((p.longitude + 179.8).abs() < 1e-5 && (p.latitude - 9.2).abs() < 1e-5);
        assert_eq!(s.dimensions[1].first, 1);
        assert_eq!(s.dimensions[2].first, 2);
        assert!(s.dimensions[1].coordinates.is_none());
        assert_eq!(s.values.unwrap(), [Some(275.)]);
        assert!(read(file.path(), Some(&first.clone().at(60., 10.))).is_err());
        assert!(read(file.path(), Some(&first.select("x", 0, 0).unwrap())).is_err());
        if rank == 3 {
            assert!(read(file.path(), Some(&q)).is_err());
            let q = q.at(10.21, 181.15).select("time", 1, 1).unwrap();
            assert_eq!(
                read(file.path(), Some(&q))
                    .unwrap()
                    .selection
                    .unwrap()
                    .values
                    .unwrap(),
                [Some(281.)]
            );
        } else {
            assert_eq!(
                read(file.path(), Some(&q))
                    .unwrap()
                    .selection
                    .unwrap()
                    .values
                    .unwrap(),
                [Some(275.), Some(281.)]
            );
        }
    }
}

#[test]
fn utc_suffix_on_cf_time_axis() {
    for suffix in [
        "2026-12-16 00:00:00 UTC",
        "2026-12-16T00:00:00Z",
        "2026-12-16 00:00:00 GMT",
        "2026-12-16 00:00:00+00:00",
        "2026-12-16 00:00:00 +00:00",
    ] {
        let mut file = tempfile::NamedTempFile::new().unwrap();
        file.write_all(&with_epoch(&format!("seconds since {suffix}")))
            .unwrap();
        let q = Selection::new("t").at(10.1, -1.1);
        let subset = read(file.path(), Some(&q)).unwrap().selection.unwrap();
        assert_eq!(
            subset.dimensions[0].timestamps.as_ref().unwrap()[1],
            "2026-12-16T00:00:06Z"
        );
    }
}

// A subset from an unstretched WRF Lambert domain. CLAT has no paired
// longitude. The two wind component grids are offset by half a cell.
fn wrf_lambert(stagger: bool, cols: u32) -> Vec<u8> {
    let mut b = b"CDF\x01".to_vec();
    for n in [0, 10, 2] {
        word(&mut b, n);
    }
    string(&mut b, "south_north");
    word(&mut b, 174);
    string(
        &mut b,
        if stagger {
            "west_east_stag"
        } else {
            "west_east"
        },
    );
    let width = 216 + u32::from(stagger);
    word(&mut b, width);
    let attrs = [
        ("MAP_PROJ", 1f32),
        ("POLE_LAT", 90.),
        ("POLE_LON", 0.),
        ("CEN_LAT", 37.000008),
        ("CEN_LON", -98.),
        ("STAND_LON", -98.),
        ("DX", 27000.),
        ("DY", 27000.),
        ("TRUELAT1", 25.),
        ("TRUELAT2", 50.),
        ("WEST-EAST_GRID_DIMENSION", cols as f32),
        ("SOUTH-NORTH_GRID_DIMENSION", 175.),
    ];
    word(&mut b, 12);
    word(&mut b, attrs.len() as u32);
    for (key, v) in attrs {
        string(&mut b, key);
        word(&mut b, 5);
        word(&mut b, 1);
        word(&mut b, v.to_bits());
    }
    let size = 174 * width * 4;
    word(&mut b, 11);
    word(&mut b, 2);
    for (name, unit, offset) in [("CLAT", "degree_north", 1024), ("field", "K", 1024 + size)] {
        string(&mut b, name);
        for n in [2, 0, 1, 12, 1] {
            word(&mut b, n);
        }
        string(&mut b, "units");
        word(&mut b, 2);
        string(&mut b, unit);
        for n in [5, size, offset] {
            word(&mut b, n);
        }
    }
    b.resize(1024 + size as usize, 0);
    for i in 0..174 * width {
        word(&mut b, (i as f32).to_bits());
    }
    b
}

#[test]
fn wrf_lambert_with_incomplete_auxiliary_axes() {
    let f = tempfile::NamedTempFile::new().unwrap();
    let q = Selection::new("field").at(39.1, -94.6);
    // Independent spherical LCC inverse at cell centres.
    for (stagger, width, col, lat, lon) in [
        (false, 216, 118, 39.06736728465, -94.63568174989),
        (true, 217, 119, 39.06278029217, -94.47562483265),
    ] {
        std::fs::write(f.path(), wrf_lambert(stagger, 217)).unwrap();
        let s = read(f.path(), Some(&q)).unwrap().selection.unwrap();
        assert_eq!(s.values.unwrap(), [Some(f64::from(95 * width + col))]);
        let p = s.point.unwrap();
        assert!((p.latitude - lat).abs() < 1e-8 && (p.longitude - lon).abs() < 1e-8);
        assert!(read(f.path(), Some(&q.clone().at(14.6, 120.98))).is_err());
    }
    std::fs::write(f.path(), wrf_lambert(false, 245)).unwrap();
    assert!(read(f.path(), Some(&q)).is_err());
}

#[test]
fn local_cf_coordinates_scaling_and_missing_values() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&fixture()).unwrap();
    assert!(oxidize_nwp::netcdf::is_netcdf(file.path()).unwrap());
    let report = read(file.path(), None).unwrap();
    assert_eq!(report.variables.len(), 4);
    assert_eq!(report.variables[3].shape, [2, 2, 3]);
    let query = Selection::new("t").at(10.1, -1.1);
    let subset = read(file.path(), Some(&query)).unwrap().selection.unwrap();
    assert_eq!(subset.values.unwrap(), [Some(274.), None]);
    assert_eq!(
        (subset.count, subset.missing, subset.mean),
        (1, 1, Some(274.))
    );
    assert_eq!(
        subset.dimensions[0].timestamps.as_ref().unwrap()[1],
        "2025-01-01T06:00:00Z"
    );
    assert_eq!(
        subset.dimensions[2].coordinates.as_ref().unwrap(),
        &[Some(-1.)]
    );
    let s = Selection::new("t")
        .parse_range("time=1")
        .unwrap()
        .parse_range("longitude=0..1")
        .unwrap();
    let subset = read(file.path(), Some(&s)).unwrap().selection.unwrap();
    assert_eq!(
        (subset.min, subset.max, subset.count),
        (Some(276.), Some(279.), 3)
    );
    assert!(subset.values.is_none());
}

#[test]
fn invalid_selections_are_rejected() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&fixture()).unwrap();
    let q = Selection::new("t");
    for range in ["time=1..0", "time=-1", "time", "time=1..", "=1"] {
        assert!(q.clone().parse_range(range).is_err());
    }
    assert!(
        q.clone()
            .select("time", 0, 0)
            .unwrap()
            .select("time", 1, 1)
            .is_err()
    );
    for invalid in [
        q.clone().select("pressure", 0, 0).unwrap(),
        q.clone().select("time", 2, 2).unwrap(),
        q.clone().at(10., 0.).select("latitude", 0, 0).unwrap(),
        q.at(89., 0.),
        Selection::new("missing"),
    ] {
        assert!(read(file.path(), Some(&invalid)).is_err());
    }
}

// One two-byte cell per 128 KiB plane. Include a second record variable
// to ensure record stride accounts for interleaved variables.
fn planes(records: bool) -> Vec<u8> {
    let mut b = b"CDF\x01".to_vec();
    for n in [if records { 3 } else { 0 }, 10, 2] {
        word(&mut b, n);
    }
    string(&mut b, "time");
    word(&mut b, if records { 0 } else { 3 });
    string(&mut b, "slot");
    word(&mut b, (PAGE / 2) as u32);
    for n in [0, 0, 11, 2] {
        word(&mut b, n);
    }
    let start = PAGE as u32;
    string(&mut b, if records { "extra" } else { "time" });
    for n in [1, 0, 12, 1] {
        word(&mut b, n);
    }
    string(&mut b, "units");
    word(&mut b, 2);
    string(&mut b, "hours since 2025-02-01 00Z");
    for n in [
        4,
        if records { 4 } else { 12 },
        if records { start } else { start - 12 },
    ] {
        word(&mut b, n);
    }
    string(&mut b, "t");
    for n in [2, 0, 1, 12, 2] {
        word(&mut b, n);
    }
    string(&mut b, "scale_factor");
    for n in [5, 1, 0.5f32.to_bits()] {
        word(&mut b, n);
    }
    string(&mut b, "_FillValue");
    for n in [3, 1, (-9999i16 as u16 as u32) << 16] {
        word(&mut b, n);
    }
    for n in [
        3,
        if records { start } else { start * 3 },
        if records { start + 4 } else { start },
    ] {
        word(&mut b, n);
    }
    if !records {
        b.resize(PAGE - 12, 0);
        for i in [0, 6, 12] {
            word(&mut b, i);
        }
    }
    b.resize(PAGE, 0);
    for value in [4i16, -9999, 10] {
        if records {
            word(&mut b, 0);
        }
        b.resize(b.len() + 14, 0);
        b.extend(value.to_be_bytes());
        b.resize(b.len() + PAGE - 16, 0);
    }
    b
}

#[tokio::test]
async fn sparse_planes_fetch_only_selected_cells_and_preserve_unpacking() {
    let client = Client::new(3).unwrap().retries(0);
    let mut selection = Selection::new("t").select("slot", 7, 7).unwrap();
    selection.values = true;
    let limit = PAGE as u64 + 6;
    for records in [false, true] {
        let (src, task) = remote_batches(vec![(1, "v1"), (3, "v1")], planes(records));
        let report = client.netcdf(&src, Some(&selection), limit).await.unwrap();
        task.join().unwrap();
        let transfer = report.transfer.unwrap();
        assert_eq!((transfer.bytes, transfer.requests), (limit, 4));
        let data = report.selection.unwrap();
        assert_eq!(data.values.unwrap(), [Some(2.), None, Some(5.)]);
        if !records {
            assert_eq!(
                data.dimensions[0].timestamps.as_ref().unwrap()[2],
                "2025-02-01T12:00:00Z"
            );
        }
    }
    for (batches, cap, msg) in [
        (vec![(1, "v1")], limit - 1, "exceeds"),
        (vec![(1, "")], limit, "ETag"),
        (
            vec![(1, "v1"), (3, "v2")],
            limit,
            "remote NetCDF object changed during read",
        ),
    ] {
        let (src, task) = remote_batches(batches, planes(false));
        let err = client
            .netcdf(&src, Some(&selection), cap)
            .await
            .unwrap_err();
        task.join().unwrap();
        assert!(format!("{err:#}").contains(msg), "{err:#}");
    }
}

fn remote(tags: &[&'static str]) -> (Source, thread::JoinHandle<()>) {
    remote_data(tags, fixture())
}

fn remote_data(tags: &[&'static str], data: Vec<u8>) -> (Source, thread::JoinHandle<()>) {
    remote_batches(tags.iter().map(|&tag| (1, tag)).collect(), data)
}

fn remote_batches(
    batches: Vec<(usize, &'static str)>,
    data: Vec<u8>,
) -> (Source, thread::JoinHandle<()>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let src = Source::new(
        "local",
        format!("http://{}/file.nc?key=secret", server.server_addr()),
    )
    .format(Format::Netcdf);
    let handle = thread::spawn(move || {
        let respond = |req: tiny_http::Request, tag: &str| {
            if tag == "generated" {
                assert!(!req.headers().iter().any(|h| h.field.equiv("Range")));
                let _ = req.respond(Response::from_data(data.clone()));
                return;
            }
            let header = req
                .headers()
                .iter()
                .find(|h| h.field.equiv("Range"))
                .unwrap();
            let (a, b) = header
                .value
                .as_str()
                .strip_prefix("bytes=")
                .unwrap()
                .split_once('-')
                .unwrap();
            let start = a.parse::<usize>().unwrap();
            let end = b.parse::<usize>().unwrap().min(data.len() - 1);
            let mut response = Response::from_data(data[start..=end].to_owned());
            if tag != "ignore" {
                response = response.with_status_code(206).with_header(
                    Header::from_bytes(
                        "Content-Range",
                        format!("bytes {start}-{end}/{}", data.len()),
                    )
                    .unwrap(),
                );
            }
            if !tag.is_empty() {
                response = response.with_header(Header::from_bytes("ETag", tag).unwrap());
            }
            let _ = req.respond(response);
        };
        for (count, tag) in batches {
            // Accept the whole batch before a changed ETag can cancel sibling reads.
            let mut requests = Vec::with_capacity(count);
            for _ in 0..count {
                let req = server
                    .recv_timeout(Duration::from_secs(4))
                    .unwrap()
                    .expect("timed out waiting for the NetCDF request batch");
                requests.push(req);
            }
            for req in requests {
                respond(req, tag);
            }
        }
    });
    (src, handle)
}

#[tokio::test]
async fn gzip_classic_ranges_count_the_footer_and_pin_the_stream() {
    use flate2::{Compression, write::GzEncoder};
    let client = Client::new(2).unwrap().retries(0);
    // Use stored blocks so the last variable requires an additional range.
    let encode = |compression| {
        let mut stream = GzEncoder::new(vec![], compression);
        stream.write_all(&fixture()).unwrap();
        stream.finish().unwrap()
    };
    let packed = encode(Compression::none());
    let size = packed.len() as u64;
    let source = |tags| {
        let (src, task) = remote_data(tags, packed.clone());
        (src.format(Format::GzipNetcdf), task)
    };
    // Classic reads 64 KiB of decoded header. Stored gzip blocks need a
    // little more than 64 KiB of input to supply that prefix.
    let cap = 65536 + 256 + 4;
    let (src, worker) = source(&["a", "a", "a"]);
    let index = client.netcdf(&src, None, cap).await.unwrap();
    worker.join().unwrap();
    let t = index.transfer.unwrap();
    assert_eq!((t.bytes, t.requests, t.object_bytes), (cap, 3, size));
    assert!(!t.url.contains("secret"));
    let q = Selection::new("t");
    for (tags, budget, reason) in [
        (&["a", "a", "a", "a"][..], size, None),
        (&["a", "b"][..], size, Some("changed")),
        (&["a", "a", "b"][..], size, Some("changed")),
        (&["a", "a", "a"][..], cap, Some("limit")),
        (&[""][..], cap, Some("validator")),
    ] {
        let (src, worker) = source(tags);
        let result = client.netcdf(&src, Some(&q), budget).await;
        worker.join().unwrap();
        if let Some(reason) = reason {
            let err = result.unwrap_err();
            assert!(format!("{err:#}").contains(reason), "{err:#}");
        } else {
            let r = result.unwrap();
            assert_eq!(r.transfer.unwrap().bytes, size);
            assert_eq!(r.selection.unwrap().missing, 1);
        }
    }
    for mode in ["small", "crc", "size", "split"] {
        let mut data = encode(Compression::fast());
        let len = data.len();
        if mode == "crc" {
            data[len - 8] ^= 42;
        }
        if mode == "size" {
            data[len - 4..].copy_from_slice(&u32::MAX.to_le_bytes())
        }
        let tags = if mode == "split" {
            &["x", "x"][..]
        } else {
            &["x"][..]
        };
        let (src, worker) = remote_data(tags, data);
        let limit = if mode == "split" { len as u64 + 2 } else { cap };
        let result = client
            .netcdf(&src.format(Format::GzipNetcdf), Some(&q), limit)
            .await;
        worker.join().unwrap();
        assert_eq!(
            result.is_ok(),
            matches!(mode, "small" | "split"),
            "{mode} {result:?}"
        );
    }
}

#[tokio::test]
async fn generated_netcdf_obeys_the_exact_payload_limit() {
    let (mut src, task) = remote(&["generated", "generated"]);
    src.generated = true;
    let client = Client::new(1).unwrap().retries(0);
    let n = fixture().len() as u64;
    let q = Selection::new("t").at(20.1, -2.);
    let result = client.netcdf(&src, Some(&q), n).await.unwrap();
    let transfer = result.transfer.unwrap();
    assert_eq!((transfer.bytes, transfer.requests), (n, 1));
    assert!(!transfer.url.contains("secret"));
    assert_eq!(
        result.selection.unwrap().values.unwrap(),
        [Some(270.), Some(276.)]
    );
    assert!(client.netcdf(&src, Some(&q), n - 1).await.is_err());
    task.join().unwrap();
}

#[tokio::test]
async fn multiple_sites_share_transfer_and_normalize_longitude() {
    // The first location straddles two pages at different time indices.
    // The second location reuses both the header and the last data page.
    let (s, handle) = remote(&["v1", "v1", "v1"]);
    let c = Client::new(1).unwrap().retries(0);
    let a = oxidize_nwp::Location {
        id: "A".into(),
        latitude: 20.1,
        longitude: -2.,
    };
    let b = oxidize_nwp::Location {
        id: "B".into(),
        latitude: 10.,
        longitude: 359.,
    };
    let q = Selection::new("t");
    let sites = [a, b];
    let report = c
        .netcdf_points(&s, &q, &sites, 3 * PAGE as u64)
        .await
        .unwrap();
    handle.join().unwrap();
    assert_eq!(report.transfer.unwrap().requests, 3);
    assert_eq!(
        report.points[0].selection.values.as_deref().unwrap(),
        [Some(270.), Some(276.)]
    );
    assert_eq!(
        report.points[1].selection.values.as_deref().unwrap(),
        [Some(274.), None]
    );
    assert_eq!(report.points[1].selection.point.unwrap().longitude, -1.);
    assert!(
        c.netcdf_points(&s, &q, &[sites[0].clone(), sites[0].clone()], 10)
            .await
            .unwrap_err()
            .to_string()
            .contains("duplicate")
    );
}

#[tokio::test]
async fn remote_coalesces_adjacent_pages_and_redacts_url() {
    let (s, handle) = remote(&["v1", "v1"]);
    let client = Client::new(1).unwrap();
    let report = client
        .netcdf(&s, Some(&Selection::new("t")), 3 * PAGE as u64)
        .await
        .unwrap();
    handle.join().unwrap();
    let r = report.transfer.unwrap();
    assert_eq!(r.requests, 2);
    assert_eq!(r.bytes, fixture().len() as u64);
    assert!(!r.url.contains("secret"));
    assert_eq!(report.selection.unwrap().missing, 1);
}

#[tokio::test]
async fn remote_refuses_ignored_ranges_changes_and_over_budget_reads() {
    let c = Client::new(1).unwrap();
    for (tags, limit, expected) in [
        (&["ignore"][..], 3 * PAGE, "ignored"),
        (&["v1", "v2"][..], 3 * PAGE, "changed"),
        (&[""][..], 3 * PAGE, "ETag"),
        (&["v1"][..], PAGE, "exceeds"),
    ] {
        let (s, handle) = remote(tags);
        let err = c
            .netcdf(&s, Some(&Selection::new("t")), limit as u64)
            .await
            .unwrap_err();
        handle.join().unwrap();
        let text = format!("{err:#}");
        assert!(text.contains(expected), "{text}");
        assert!(!text.contains("secret"));
    }
}

#[test]
fn hungaromet_signed_row_direction_and_header_shape() {
    fn field(dy: f32, nx: f32) -> Vec<u8> {
        let mut b = b"CDF\x01".to_vec();
        for n in [0, 10, 2] {
            word(&mut b, n);
        }
        for (name, n) in [("maxLatPoints", 2), ("maxLonPoints", 3)] {
            string(&mut b, name);
            word(&mut b, n);
        }
        for n in [12, 6] {
            word(&mut b, n);
        }
        for (name, value) in [
            ("Lo1", 19.),
            ("La1", 47.),
            ("Dx", 0.25),
            ("Dy", dy),
            ("Nx", nx),
            ("Ny", 2.),
        ] {
            string(&mut b, name);
            for n in [5, 1, value.to_bits()] {
                word(&mut b, n);
            }
        }
        for n in [11, 1] {
            word(&mut b, n);
        }
        string(&mut b, "T2");
        for n in [2, 0, 1, 0, 0, 5, 24, 512] {
            word(&mut b, n);
        }
        b.resize(512, 0);
        for n in 0..6 {
            word(&mut b, (n as f32).to_bits());
        }
        b
    }
    let f = tempfile::NamedTempFile::new().unwrap();
    for dy in [0.5, -0.5] {
        std::fs::write(f.path(), field(dy, 3.)).unwrap();
        let q = Selection::new("T2").at(47. - dy as f64, 19.24);
        let s = read(f.path(), Some(&q)).unwrap().selection.unwrap();
        assert_eq!(s.values.unwrap(), [Some(4.)]);
        assert_eq!(s.point.unwrap().longitude, 19.25);
        assert!(read(f.path(), Some(&Selection::new("T2").at(46., 18.))).is_err());
        std::fs::write(f.path(), field(dy, 4.)).unwrap();
        assert!(read(f.path(), Some(&q)).is_err());
    }
}

#[test]
fn physical_coordinates_resolve_before_slicing() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&fixture()).unwrap();
    let q = Selection::new("t")
        .parse_range("time=@6")
        .unwrap()
        .at(20., -2.);
    let s = read(file.path(), Some(&q)).unwrap().selection.unwrap();
    assert_eq!(s.dimensions[0].first, 1);
    assert_eq!(s.values.unwrap(), [Some(276.)]);
    assert!(q.clone().select("time", 0, 0).is_err());
    assert!(q.clone().coordinate("time", 6.).is_err());
    assert!(
        q.clone()
            .coordinate("latitude", 20.)
            .and_then(|q| read(file.path(), Some(&q)))
            .is_err()
    );
    for invalid in [
        "time=@5",
        "time=@NaN",
        "time=@1..2",
        "time=@inf",
        "p=@850",
        "time=@",
    ] {
        assert!(
            Selection::new("t")
                .parse_range(invalid)
                .and_then(|q| read(file.path(), Some(&q)))
                .is_err(),
            "{invalid}"
        );
    }
    let mut data = fixture();
    let time = data
        .windows(8)
        .position(|v| v == [0, 0, 0, 6, 65, 160, 0, 0])
        .unwrap();
    data[time + 3] = 0;
    let mut duplicate = tempfile::NamedTempFile::new().unwrap();
    duplicate.write_all(&data).unwrap();
    let q = Selection::new("t").coordinate("time", 0.).unwrap();
    assert!(
        read(duplicate.path(), Some(&q))
            .unwrap_err()
            .to_string()
            .contains("ambiguous")
    );
}

#[test]
fn utc_selection_is_exact_and_preserves_storage_order() {
    let mut file = tempfile::NamedTempFile::new().unwrap();
    file.write_all(&with_epoch("hours since 2025-01-01 00:00:00+00:00"))
        .unwrap();
    let point = Selection::new("t").at(20., -2.);
    let single = point
        .clone()
        .parse_range("time=@2025-01-01T14:00:00+08:00")
        .unwrap();
    let s = read(file.path(), Some(&single)).unwrap().selection.unwrap();
    assert_eq!(s.values.unwrap(), [Some(276.)]);
    assert_eq!(
        s.dimensions[0].timestamps.as_ref().unwrap(),
        &["2025-01-01T06:00:00Z"]
    );
    let both = point
        .clone()
        .parse_range("time=@2025-01-01T00:00:00Z..@2025-01-01T06:00:00Z")
        .unwrap();
    assert_eq!(
        read(file.path(), Some(&both))
            .unwrap()
            .selection
            .unwrap()
            .values
            .unwrap(),
        [Some(270.), Some(276.)]
    );
    for duplicate in ["time=0", "time=@0", "time=@2025-01-01T00:00:00Z"] {
        assert!(single.clone().parse_range(duplicate).is_err());
    }
    for err in [
        "time=@2025-01-01T05:59:59Z",
        "time=@2025-01-01T06:00:00",
        "time=@2025-01-01T06:00:00Z..@2025-01-01T00:00:00Z",
        "time=@2025-01-01T00:00:00Z..@2025-01-01T03:00:00Z",
        "latitude=@2025-01-01T06:00:00Z",
    ] {
        assert!(
            point
                .clone()
                .parse_range(err)
                .and_then(|q| read(file.path(), Some(&q)))
                .is_err(),
            "{err}"
        );
    }
    let mut data = fixture();
    let offset = data
        .windows(8)
        .position(|b| b == [0, 0, 0, 6, 65, 160, 0, 0])
        .unwrap();
    data[offset - 1] = 6;
    data[offset + 3] = 0;
    std::fs::write(file.path(), &data).unwrap();
    assert_eq!(
        read(file.path(), Some(&single))
            .unwrap()
            .selection
            .unwrap()
            .dimensions[0]
            .first,
        0
    );
    data[offset + 3] = 6;
    std::fs::write(file.path(), data).unwrap();
    assert!(
        read(file.path(), Some(&single))
            .unwrap_err()
            .to_string()
            .contains("strictly monotonic")
    );
}

#[test]
fn utc_selection_roundtrips_whole_seconds_in_fractional_days() {
    let file = tempfile::NamedTempFile::new().unwrap();
    let q = Selection::new("t")
        .at(20., -2.)
        .parse_range("time=@2024-12-09T01:00:00Z")
        .unwrap();
    let epoch = "days since 2000-01-01 00:00:00";
    let days = ("2024-12-09T00:00:00Z"
        .parse::<chrono::DateTime<chrono::Utc>>()
        .unwrap()
        - "2000-01-01T00:00:00Z"
            .parse::<chrono::DateTime<chrono::Utc>>()
            .unwrap())
    .num_days() as f64;
    for (calendar, offset, ok) in [
        ("gregorian", 3600., true),
        ("proleptic_gregorian", 3600., true),
        ("standard", 3600.0002, false),
        ("360_day", 3600., false),
        ("noleap", 3600., false),
    ] {
        let data = timed_classic(
            epoch,
            1,
            Some(calendar),
            Some([days, days + offset / 86400.]),
        );
        std::fs::write(file.path(), data).unwrap();
        let value = read(file.path(), Some(&q));
        if ok {
            assert_eq!(
                value.unwrap().selection.unwrap().values.unwrap(),
                [Some(276.)]
            );
        } else {
            let msg = value.unwrap_err().to_string();
            assert!(
                msg.contains(if calendar == "standard" {
                    "no exact time"
                } else {
                    "Gregorian calendar"
                }),
                "{msg}"
            );
        }
    }
}
