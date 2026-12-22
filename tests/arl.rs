//! Small ARL files with known row differentials, calendar and level layout.
use oxidize_nwp::{Format, Query, arl};

fn label(hour: usize, z: usize, name: &str) -> String {
    let lead = if name == "T02M" { 6 } else { hour };
    let label = format!(
        "25 1 1{hour:2}{lead:2}{z:2}99{name:4}{:4}{:>14}{:>14}",
        7, "0.5", "280.0"
    );
    assert_eq!(label.len(), 50);
    label
}
fn frame(hour: usize) -> Vec<u8> {
    let mut data = vec![127u8; 16 * 12];
    data[1] = 129;
    data[2] = 125;
    data[16] = 132;
    data[17] = 130;
    data[18] = 133;
    data[32] = 124;
    let c = (data.iter().map(|&v| usize::from(v)).sum::<usize>() - 1) % 255 + 1;
    let mut b = label(hour, 0, "INDX");
    b.push_str(&format!("TEST{hour:3} 0"));
    for arg in [90, 365, 1, 1, 0, 0, 0, 1, 1, -5, 350, 0] {
        b.push_str(&format!("{arg:7}"));
    }
    let dir = format!("{:6} 2T02M{c:3} PRSS{c:3} {:6} 1TEMP{c:3} ", 0, 850);
    b.push_str(&format!(" 16 12  2 2{:4}{dir}", 108 + dir.len()));
    let mut b = b.into_bytes();
    b.resize(242, b' ');
    for (z, name) in [(0, "T02M"), (0, "PRSS"), (1, "TEMP")] {
        b.extend(label(hour, z, name).as_bytes());
        b.extend(&data);
    }
    b
}

#[test]
fn directory_records_and_framing_are_checked() {
    let mut b = frame(0);
    let report = arl::parse(&b).unwrap();
    assert_eq!(report.slot_bytes, b.len() as u64);
    assert_eq!(report.record_bytes, 242);
    assert_eq!(report.levels[1].fields[0].record, 3);
    assert_eq!(report.levels[1].coordinate, 850.);
    assert!(arl::parse(&b[..157]).is_err());
    assert!(arl::parse(&b[..197]).is_err());
    let file = tempfile::NamedTempFile::new().unwrap();
    std::fs::write(file.path(), &b).unwrap();
    oxidize_nwp::validate(file.path(), Format::Arl).unwrap();
    std::fs::write(file.path(), &b[..b.len() - 1]).unwrap();
    assert!(oxidize_nwp::validate(file.path(), Format::Arl).is_err());
    for i in [0, 2, 14, 76, 154, 165, 194] {
        let mut bad = b.clone();
        bad[i] = 255;
        assert!(arl::parse(&bad).is_err());
    }
    b[12..14].copy_from_slice(b"A@");
    assert_eq!(arl::parse(&b).unwrap().grid.width, 1016);
    b[154..158].copy_from_slice(b" 156");
    assert!(arl::parse(&b).is_err());
}

#[test]
fn year_boundary_and_subhourly_archives() {
    use chrono::{Datelike, Timelike};
    for (yy, year) in [("48", 1948), ("99", 1999), ("00", 2000), ("47", 2047)] {
        let mut b = frame(0);
        b[..2].copy_from_slice(yy.as_bytes());
        b[57..59].copy_from_slice(b"30");
        let t = arl::parse(&b).unwrap().valid_time;
        assert_eq!((t.year(), t.minute()), (year, 30));
    }
}

fn q(model: &str, date: &str, lead: u16) -> Query {
    Query::new(model, date.parse().unwrap(), lead)
}
#[test]
fn related_archives_select_the_right_clock_and_format() {
    let precip = q("jma-precip-2011", "2011-03-11T00:30:00Z", 0)
        .resolve()
        .unwrap();
    assert_eq!(precip[0].format, Format::Grib);
    assert!(
        precip[0]
            .url
            .contains("/Precip/11/Z__C_RJTD_20110311003000_")
    );
    let n = q("nardda", "1980-02-29T23:00:00Z", 0).resolve().unwrap();
    assert_eq!(n[0].format, Format::GzipNetcdf);
    assert!(
        n[0].url
            .ends_with("wrf-arp-uwor4-1980/wrfout_d01_1980-02-29_23_00_00-subset.gz")
    );
    for (id, date) in [
        ("armr-arl", "2008-07-30T12:00:00Z"),
        ("msm-2011", "2011-03-11T01:00:00Z"),
        ("jma-precip-2011", "2011-03-11T00:45:00Z"),
        ("jma-precip-2011", "2011-04-01T00:00:00Z"),
        ("nardda", "1979-12-31T23:00:00Z"),
    ] {
        assert!(q(id, date, 0).resolve().is_err());
    }
}

#[test]
fn archive_file_boundaries_and_segments() {
    let url = |q: Query| q.resolve().unwrap()[0].url.clone();
    for (day, part) in [(1, 1), (7, 1), (8, 2), (28, 4), (29, 5)] {
        let t = format!("2024-02-{day:02}T00:00:00Z");
        assert!(url(q("gdas-arl", &t, 0)).ends_with(&format!("gdas1/2024/gdas1.feb24.w{part}")));
    }
    for (day, part) in [(15, 1), (16, 2)] {
        let t = format!("1995-01-{day}T00:00:00Z");
        assert!(url(q("ngm", &t, 0)).ends_with(&format!("ngm.jan95.00{part}")));
    }
    let t = "2026-12-19T00:00:00Z";
    for (lead, suffix) in [
        (84, "gefs.gep30"),
        (87, "gefsmrf.gep30"),
        (240, "gefsmrf.gep30"),
        (246, "gefslrf.gep30"),
    ] {
        assert!(url(q("gefs-ready", t, lead).member("30")).ends_with(suffix));
    }
    for (lead, start) in [
        (5, 0),
        (6, 6),
        (16, 6),
        (17, 17),
        (29, 17),
        (30, 30),
        (35, 30),
    ] {
        assert!(
            url(q("refs-ready", t, lead).member("2"))
                .ends_with(&format!("refsf{start:02}.conus.m002"))
        );
    }
    assert!(url(q("gfs-ready", t, 357)).ends_with("gfs0p25f336"));
    assert!(url(q("rrfs-ready", t, 48)).ends_with("rrfsf42.conus"));
    assert!(url(q("hrrr-ready", t, 17)).ends_with("hrrrf12"));
    assert!(url(q("hrrr-arl", "2025-01-01T18:00:00Z", 0)).ends_with("/20250101_18-23_hrrr"));
    for bad in [
        q("ngm", t, 0),
        q("edas", t, 0),
        q("gfs-ready", t, 360),
        q("gefs-ready", t, 243),
        q("gefs-ready", t, 3).member("31"),
        q("refs-ready", t, 2).member("0"),
        q("rrfs-ready", t, 0).product("firewx"),
        q("rrfs-ready", t, 49).product("ak"),
        q("rrfs-arl", "2026-12-01T06:00:00Z", 0).product("pr"),
    ] {
        assert!(bad.resolve().is_err(), "{bad:?}");
    }
}

#[cfg(feature = "grid")]
mod point {
    use super::*;
    use arl::Selection;
    use oxidize_nwp::Location;

    #[tokio::test]
    async fn sites_share_a_sparse_prefix_and_preserve_order_and_duplicates() {
        let f = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(f.path(), [frame(0), frame(3), frame(9)].concat()).unwrap();
        let mut q = Selection {
            valid_time: Some("2025-01-01T03:00:00Z".parse().unwrap()),
            fields: vec![("t02m".into(), 0)],
            locations: [
                ("b", -4., -8.),
                ("c", -5., 351.),
                ("a", -4., -10.),
                ("d", -4., -8.),
                ("e", -3., 350.),
            ]
            .into_iter()
            .map(|(name, latitude, longitude)| Location {
                id: name.into(),
                latitude,
                longitude,
            })
            .collect(),
            ..Default::default()
        };
        let r = arl::read(f.path(), &q, 4096).await.unwrap();
        assert_eq!((r.slot, r.slots), (1, 3));
        let field = &r.fields[0];
        assert_eq!(r.index.forecast_hour, 3);
        assert_eq!(field.label_hour, 6);
        assert_eq!(
            field.points.iter().map(|p| p.value).collect::<Vec<_>>(),
            [294., 282., 285., 294., 282.]
        );
        assert!(!field.checksum_verified);
        assert_eq!(r.transfer.bytes, 198 + 158 + 198 + 50 + 33);
        assert!(arl::read(f.path(), &q, r.transfer.bytes - 1).await.is_err());
        q.verify = true;
        let full = arl::read(f.path(), &q, 4096).await.unwrap();
        assert!(full.fields[0].checksum_verified);
        assert_eq!(full.transfer.bytes - r.transfer.bytes, 192 - 33);
        q.valid_time = Some("2025-01-01T06:00:00Z".parse().unwrap());
        assert!(arl::read(f.path(), &q, 4096).await.is_err());
        q.valid_time = None;
        q.locations.clear();
        q.cells = vec![(16, 0)];
        assert!(arl::read(f.path(), &q, 4096).await.is_err());
        q.cells = vec![(0, 0)];
        q.slot = Some(2);
        q.fields = vec![("TEMP".into(), 1)];
        let upper = arl::read(f.path(), &q, 4096).await.unwrap();
        assert_eq!(upper.fields[0].coordinate, 850.);
        assert_eq!(upper.fields[0].points[0].value, 280.);
        q.slot = Some(3);
        assert!(arl::read(f.path(), &q, 4096).await.is_err());
    }

    #[tokio::test]
    async fn refuses_wrong_time_grid_level_field_and_damaged_payload() {
        let file = tempfile::NamedTempFile::new().unwrap();
        let q = Selection {
            fields: vec![("PRSS".into(), 0)],
            cells: vec![(0, 0)],
            verify: true,
            ..Default::default()
        };
        for (pos, value) in [(7, b'9'), (11, b'2'), (12, b'3'), (15, b'X'), (100, 128)] {
            let mut bytes = frame(0);
            bytes[484 + pos] = value;
            std::fs::write(file.path(), bytes).unwrap();
            assert!(arl::read(file.path(), &q, 1024).await.is_err(), "{pos}");
        }
    }

    #[tokio::test]
    async fn parallel_fields_require_one_version_and_return_in_query_order() {
        use std::time::Duration;
        use tiny_http::{Header, Response, Server};
        for mode in ["ok", "changed", "short"] {
            let server = Server::http("127.0.0.1:0").unwrap();
            let src =
                oxidize_nwp::Source::new("mock", format!("http://{}/data", server.server_addr()))
                    .format(Format::Arl);
            let worker = std::thread::spawn(move || {
                let data = frame(0);
                let receive = || {
                    server
                        .recv_timeout(Duration::from_secs(4))
                        .unwrap()
                        .unwrap()
                };
                let send = |req: tiny_http::Request, start: usize, end: usize, tag: &str| {
                    let range = req
                        .headers()
                        .iter()
                        .find(|h| h.field.equiv("Range"))
                        .unwrap();
                    assert_eq!(range.value.as_str(), format!("bytes={start}-{end}"));
                    req.respond(
                        Response::from_data(data[start..=end].to_vec())
                            .with_status_code(206)
                            .with_header(
                                Header::from_bytes(
                                    "Content-Range",
                                    format!("bytes {start}-{end}/{}", data.len()),
                                )
                                .unwrap(),
                            )
                            .with_header(Header::from_bytes("ETag", tag).unwrap()),
                    )
                    .unwrap();
                };
                send(receive(), 0, 157, "a");
                send(receive(), 158, 197, "a");
                if mode == "short" {
                    assert!(
                        server
                            .recv_timeout(Duration::from_millis(250))
                            .unwrap()
                            .is_none()
                    );
                    return;
                }
                // A serial reader would time out waiting for the first response.
                let mut requests = [receive(), receive()];
                requests.sort_by_key(|r| {
                    r.headers()
                        .iter()
                        .find(|h| h.field.equiv("Range"))
                        .unwrap()
                        .value
                        .to_string()
                });
                let [temp, pressure] = requests;
                send(temp, 242, 310, if mode == "changed" { "b" } else { "a" });
                send(pressure, 484, 552, "a");
            });
            let q = Selection {
                fields: vec![("PRSS".into(), 0), ("T02M".into(), 0)],
                cells: vec![(2, 1)],
                ..Default::default()
            };
            let c = oxidize_nwp::Client::new(2).unwrap().retries(0);
            let result = c
                .arl(&[src], &q, if mode == "short" { 335 } else { 336 })
                .await;
            worker.join().unwrap();
            if mode != "ok" {
                let msg = result.unwrap_err().to_string();
                assert!(
                    msg.contains(if mode == "short" { "limit" } else { "changed" }),
                    "{msg}"
                );
                continue;
            }
            let r = result.unwrap();
            assert_eq!((r.transfer.bytes, r.transfer.requests), (336, 4));
            assert_eq!(
                r.fields.iter().map(|f| f.name.as_str()).collect::<Vec<_>>(),
                ["PRSS", "T02M"]
            );
        }
    }

    #[tokio::test]
    async fn range_reader_pins_versions_and_honors_byte_limit() {
        use tiny_http::{Header, Response, Server};
        for mode in ["normal", "changed", "short", "missing"] {
            let server = Server::http("127.0.0.1:0").unwrap();
            let src = oxidize_nwp::Source::new(
                "mock",
                format!("http://{}/data?api_key=private", server.server_addr()),
            )
            .format(Format::Arl);
            let worker = std::thread::spawn(move || {
                let data = frame(0);
                let count = match mode {
                    "normal" => 3,
                    "missing" => 1,
                    _ => 2,
                };
                for (i, (start, end)) in [(0, 157), (158, 197), (242, 310)]
                    .into_iter()
                    .take(count)
                    .enumerate()
                {
                    let req = server
                        .recv_timeout(std::time::Duration::from_secs(5))
                        .unwrap()
                        .unwrap();
                    let range = req
                        .headers()
                        .iter()
                        .find(|h| h.field.equiv("Range"))
                        .unwrap();
                    assert_eq!(range.value.as_str(), format!("bytes={start}-{end}"));
                    let mut reply = Response::from_data(data[start..=end].to_vec())
                        .with_status_code(206)
                        .with_header(
                            Header::from_bytes(
                                "Content-Range",
                                format!("bytes {start}-{end}/{}", data.len()),
                            )
                            .unwrap(),
                        );
                    if mode != "missing" {
                        reply = reply.with_header(
                            Header::from_bytes(
                                "ETag",
                                if mode == "changed" && i > 0 { "b" } else { "a" },
                            )
                            .unwrap(),
                        );
                    }
                    req.respond(reply).unwrap();
                }
            });
            let q = Selection {
                fields: vec![("T02M".into(), 0)],
                cells: vec![(2, 1), (2, 1)],
                ..Default::default()
            };
            let c = oxidize_nwp::Client::new(1).unwrap().retries(0);
            let result = c
                .arl(&[src], &q, if mode == "short" { 266 } else { 267 })
                .await;
            worker.join().unwrap();
            if mode != "normal" {
                let err = result.unwrap_err().to_string();
                assert!(
                    err.contains(match mode {
                        "short" => "limit",
                        "changed" => "changed",
                        _ => "validator",
                    }),
                    "{err}"
                );
                continue;
            }
            let r = result.unwrap();
            assert_eq!(r.transfer.bytes, 267);
            assert_eq!(r.transfer.requests, 3);
            assert!(!r.transfer.url.unwrap().contains("private"));
            assert_eq!(r.fields[0].points[1].value, 294.);
        }
    }
}
