#![cfg(feature = "grid")]
//! Synthetic 2 × 2 GRIB1 and GRIB2 messages. No external tools or provider data.
use oxidize_nwp::{Format, grid, validate};
use std::io::Write;
use tempfile::NamedTempFile;

fn section(buf: &mut Vec<u8>, number: u8, data: &[u8]) {
    buf.extend_from_slice(&((data.len() + 5) as u32).to_be_bytes());
    buf.push(number);
    buf.extend_from_slice(data);
}

fn message(
    category: u8,
    number: u8,
    pressure: u32,
    lead: u8,
    base: f32,
    member: Option<u8>,
) -> Vec<u8> {
    let mut buf = vec![0; 16];
    buf[..4].copy_from_slice(b"GRIB");
    buf[7] = 2;
    section(
        &mut buf,
        1,
        &[0, 7, 0, 0, 2, 1, 1, 7, 233, 1, 1, 0, 0, 0, 0, 1],
    );
    let mut g = [0u8; 67];
    g[1..5].copy_from_slice(&4u32.to_be_bytes());
    g[9] = 6;
    for (offset, n) in [
        (25, 2u32),
        (29, 2),
        (41, 1_000_000),
        (54, 1_000_000),
        (58, 1_000_000),
        (62, 1_000_000),
    ] {
        g[offset..offset + 4].copy_from_slice(&n.to_be_bytes());
    }
    g[49] = 48;
    section(&mut buf, 3, &g);
    let mut product = vec![
        0, 0, 0, 0, category, number, 2, 0, 1, 0, 0, 0, 1, 0, 0, 0, lead, 100, 0,
    ];
    product.extend_from_slice(&pressure.to_be_bytes());
    product.extend_from_slice(&[255; 6]);
    if let Some(n) = member {
        product[3] = 1;
        product.extend_from_slice(&[3, n, 10]);
    }
    section(&mut buf, 4, &product);
    let mut packing = vec![0, 0, 0, 4, 0, 0];
    packing.extend_from_slice(&base.to_be_bytes());
    packing.extend_from_slice(&[0, 0, 0, 0, 8, 0]);
    section(&mut buf, 5, &packing);
    section(&mut buf, 6, &[255]);
    section(&mut buf, 7, &[0, 1, 2, 3]);
    buf.extend_from_slice(b"7777");
    let size = buf.len() as u64;
    buf[8..16].copy_from_slice(&size.to_be_bytes());
    buf
}

fn file(messages: &[Vec<u8>]) -> NamedTempFile {
    let mut temp = NamedTempFile::new().unwrap();
    temp.write_all(&messages.concat()).unwrap();
    temp.flush().unwrap();
    validate(temp.path(), Format::Grib).unwrap();
    temp
}

#[test]
fn pressure_dewpoint_supplies_diagnostics_without_using_two_metre_dewpoint() {
    let mut surface = message(0, 6, 2, 6, 290., None);
    surface[131] = 103; // Section 4, octet 23. Height above ground in metres.
    let input = file(&[
        message(0, 0, 85000, 6, 283., None),
        message(0, 6, 85000, 6, 275.95575, None),
        message(0, 0, 70000, 6, 270., None),
        surface,
    ]);
    let profile = grid::profile(input.path(), 1., 0.).unwrap();
    assert_eq!(profile.levels.len(), 2);
    let level = &profile.levels[0];
    assert_eq!(level.pressure_hpa, 850.);
    assert!((level.dewpoint_c.unwrap() - 2.80575).abs() < 0.0001);
    let d = level.diagnostics();
    assert!((d.dewpoint_c.unwrap() - 2.80575).abs() < 0.0001);
    assert!(d.equivalent_potential_temperature_k.is_some());
    assert!(profile.levels[1].diagnostics().dewpoint_c.is_none());
}

#[test]
fn complementary_gefs_fields_keep_a_single_member_and_cycle() {
    let a = file(&[
        message(0, 0, 50000, 6, 255., Some(7)),
        message(2, 2, 40000, 6, 15.63, Some(7)),
        message(2, 3, 40000, 6, 16.96, Some(7)),
        message(3, 5, 30000, 6, 9332., Some(7)),
    ]);
    let b = file(&[
        message(3, 5, 40000, 6, 7312., Some(7)),
        message(0, 0, 40000, 6, 247., Some(7)),
        message(0, 0, 30000, 6, 233., Some(7)),
    ]);
    let profile = grid::profile_pair(a.path(), b.path(), 1., 0.).unwrap();
    assert_eq!(profile.perturbation_number, Some(7));
    assert_eq!(profile.levels.len(), 3);
    assert_eq!(profile.levels[0].pressure_hpa, 500.);
    let low = &profile.levels[1];
    assert_eq!(low.pressure_hpa, 400.);
    assert_eq!(low.height_gpm, Some(7312.));
    assert!(low.wind_speed_ms.is_some());
    assert!((low.temperature_c.unwrap() + 26.15).abs() < 0.001);
    assert!(low.diagnostics().dewpoint_c.is_none());
    assert_eq!(profile.levels[2].pressure_hpa, 300.);
    assert_eq!(profile.levels[2].height_gpm, Some(9332.));
    assert!(profile.levels[2].temperature_c.is_some());
    assert!(grid::profile_pair(a.path(), a.path(), 1., 0.).is_err());
    let mut shifted = message(0, 0, 40000, 6, 247., Some(7));
    shifted[83..87].copy_from_slice(&2_000_000u32.to_be_bytes()); // First latitude.
    let other = file(&[shifted]);
    assert!(grid::profile_pair(a.path(), other.path(), 1., 0.).is_err());
    for (lead, member) in [(6, 8), (9, 7)] {
        let other = file(&[message(0, 0, 40000, lead, 247., Some(member))]);
        assert!(grid::profile_pair(a.path(), other.path(), 1., 0.).is_err());
    }
}

#[test]
fn geographic_boxes_select_a_shared_model_region() {
    let run = "2024-05-20T00:00:00Z".parse().unwrap();
    let query = oxidize_nwp::Query::new("rrfs-retro", run, 0);
    let hi = grid::Bounds::new(-158., 21., -157.5, 21.5).unwrap();
    assert_eq!(query.for_locations(&hi.sites()).unwrap().region, "hi");
    let b = grid::Bounds::new(178., 1., -178., 2.).unwrap();
    assert_eq!(b.sites()[4].longitude, -180.);
    let split = grid::Bounds::new(-52., 1., -48., 2.).unwrap();
    assert!(
        oxidize_nwp::Query::new("ukmo-wis", run, 0)
            .for_locations(&split.sites())
            .is_err()
    );
}

#[test]
fn crop_shared_fields_roundtrip_and_atomic_limits() {
    let mut a = message(0, 0, 50000, 3, 260., None);
    let b = message(0, 0, 85000, 3, 285., None);
    a.truncate(a.len() - 4);
    a.extend_from_slice(&b[109..]);
    let n = a.len() as u64;
    a[8..16].copy_from_slice(&n.to_be_bytes());
    let f = file(&[a]);
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("local.grib2");
    let b = grid::Bounds::new(1., 0., 1., 1.).unwrap();
    let run = |ids: &[usize], limit| grid::crop(f.path(), b, ids, &path, limit);
    for ids in [&[0][..], &[2, 2], &[3]] {
        assert!(run(ids, 1000).is_err());
    }
    assert!(run(&[], 210).is_err());
    assert!(
        grid::crop(
            f.path(),
            grid::Bounds::new(120., 0., 130., 1.).unwrap(),
            &[],
            &path,
            1000
        )
        .is_err()
    );
    assert_eq!(std::fs::read_dir(dir.path()).unwrap().count(), 0);
    let r = run(&[2, 1], 1000).unwrap();
    assert_eq!(r.fields.len(), 2);
    assert_eq!(r.bytes, path.metadata().unwrap().len());
    assert_eq!((r.fields[1].width, r.fields[1].height), (1, 2));
    assert!(run(&[], 1000).is_err());
    let ds = grid::arrays(&path, &[], 4).unwrap();
    assert_eq!(ds.x, [1.]);
    assert_eq!(ds.y, [1., 0.]);
    assert_eq!(ds.fields[0].values, [261., 263.]);
    assert_eq!(ds.fields[1].values, [286., 288.]);
    assert_eq!(ds.fields[1].metadata.level, Some(85000.));
    let one = dir.path().join("one.grib2");
    let r = grid::crop(f.path(), b, &[2], &one, r.bytes / 2).unwrap();
    assert_eq!(r.fields[0].field, 2);
    assert_eq!(
        grid::arrays(one, &[], 2).unwrap().fields[0].values,
        [286., 288.]
    );
}

#[test]
fn crop_rebuilds_bitmap_and_wraps_longitude() {
    let mut a = message(0, 0, 50000, 3, 260., None);
    // Grid longitudes 179 and 181 with the northeast cell missing.
    for (pos, n) in [(50, 179_000_000u32), (59, 181_000_000), (63, 2_000_000)] {
        a[37 + pos..41 + pos].copy_from_slice(&n.to_be_bytes());
    }
    let offset = a.len() - 19;
    a[offset - 16..offset - 12].copy_from_slice(&3u32.to_be_bytes());
    a.truncate(offset);
    section(&mut a, 6, &[0, 0b1011_0000]);
    section(&mut a, 7, &[0, 2, 3]);
    a.extend_from_slice(b"7777");
    let f = file(&[a]);
    let dir = tempfile::tempdir().unwrap();
    for (name, w, e, expected) in [
        ("all", 178., -178., vec![260., 262., 263.]),
        ("east", -179., -178., vec![263.]),
    ] {
        let path = dir.path().join(name);
        let r = grid::crop(
            f.path(),
            grid::Bounds::new(w, 0., e, 1.).unwrap(),
            &[],
            &path,
            1024,
        )
        .unwrap();
        assert_eq!(r.fields[0].missing, 1);
        let ds = grid::arrays(&path, &[], 4).unwrap();
        let values = &ds.fields[0].values;
        assert_eq!(values.iter().filter(|x| x.is_nan()).count(), 1);
        assert_eq!(
            values
                .iter()
                .copied()
                .filter(|x| x.is_finite())
                .collect::<Vec<_>>(),
            expected
        );
    }
}

#[test]
fn local_index_subset_and_bounded_arrays() {
    let a = message(0, 0, 50000, 3, 260., None);
    let b = message(2, 2, 50000, 3, 3., None);
    let pair = file(&[a.clone(), b.clone()]);
    let idx = grid::local_inventory(pair.path()).unwrap();
    assert_eq!(idx.fields[0].level, "500 mb");
    assert_eq!(idx.fields[1].offset, a.len() as u64);
    let text = idx
        .fields
        .iter()
        .map(|v| v.description.as_str())
        .collect::<Vec<_>>()
        .join("\n");
    let parsed = oxidize_nwp::Inventory::parse(&text).unwrap();
    assert_eq!(parsed.fields[0].length, Some(a.len() as u64));
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("wind.grib2");
    let n = b.len() as u64;
    assert!(grid::subset_local(pair.path(), ":UGRD:", &out, n - 1).is_err());
    assert!(!out.exists());
    assert_eq!(
        grid::subset_local(pair.path(), ":UGRD:", &out, n)
            .unwrap()
            .bytes,
        Some(n)
    );
    assert!(grid::subset_local(pair.path(), ":TMP:", &out, n).is_err());
    assert_eq!(std::fs::read(out).unwrap(), b);
    let ds = grid::arrays(pair.path(), &[2], 4).unwrap();
    assert_eq!(ds.fields[0].metadata.field, 2);
    assert_eq!(ds.fields[0].units, Some("m s-1"));
    assert_eq!(ds.fields[0].values, [3., 4., 5., 6.]);
    assert!(ds.mapping.is_none());
    for ids in [&[][..], &[0], &[3], &[2, 2]] {
        assert!(grid::arrays(pair.path(), ids, 7).is_err());
    }
}

#[test]
fn shared_message_copied_once_even_when_both_fields_match() {
    let mut a = message(0, 0, 50000, 3, 260., None);
    let b = message(0, 0, 85000, 3, 285., None);
    a.truncate(a.len() - 4);
    a.extend_from_slice(&b[109..]);
    let n = a.len() as u64;
    a[8..16].copy_from_slice(&n.to_be_bytes());
    let input = file(&[a.clone(), b]);
    let idx = grid::local_inventory(input.path()).unwrap();
    assert_eq!(idx.fields.len(), 3);
    assert!(idx.fields[1].description.starts_with("1.2:0:"));
    assert_eq!(idx.fields[2].offset, n);
    let dir = tempfile::tempdir().unwrap();
    for (pat, matches) in [("^1\\.2:", 1), ("^1[.:]", 2)] {
        let path = dir.path().join(format!("selected{matches}"));
        let plan = grid::subset_local(input.path(), pat, &path, n).unwrap();
        assert_eq!((plan.matches, plan.bytes), (matches, Some(n)));
        assert_eq!(std::fs::read(path).unwrap(), a);
    }
}

fn lambert1(bitmap: bool) -> Vec<u8> {
    let mut buf = b"GRIB\0\0\0\x01".to_vec();
    buf.extend([
        0,
        0,
        28,
        1,
        89,
        2,
        255,
        if bitmap { 192 } else { 128 },
        11,
        100,
        3,
        82,
        26,
        12,
        18,
        0,
        0,
        1,
        0,
        0,
        1,
        0,
        0,
        0,
        21,
        0,
        0,
        0,
    ]);
    buf.extend([
        0, 0, 42, 0, 255, 3, 0, 2, 0, 2, 0, 150, 199, 0, 5, 54, 136, 0, 66, 104, 0, 9, 21, 0, 9,
        21, 0, 64, 0, 180, 164, 0, 180, 164, 0, 0, 0, 0, 0, 0, 0, 0,
    ]);
    if bitmap {
        buf.extend([0, 0, 8, 12, 0, 0, 0b01110000, 0]);
    }
    if bitmap {
        buf.extend([0, 0, 14, 0, 0, 0, 0, 0, 0, 0, 8, 1, 2, 3]);
    } else {
        buf.extend([0, 0, 16, 8, 0, 0, 0, 0, 0, 0, 8, 1, 2, 3, 4, 0]);
    }
    buf.extend(b"7777");
    buf[6] = buf.len() as u8;
    buf
}

#[test]
fn profile1_uses_hpa_and_rejects_mixed_grids_and_intervals() {
    let temp = lambert1(false);
    let mut next = temp.clone();
    next[18..20].copy_from_slice(&700_u16.to_be_bytes());
    let column = |m| grid::profile(file(&[temp.clone(), m]).path(), 38.599, 1.334);
    let p = column(next.clone()).unwrap();
    assert_eq!(p.levels.len(), 2);
    assert_eq!(p.levels[0].pressure_hpa, 850.);
    assert_eq!(p.levels[1].pressure_hpa, 700.);
    assert_eq!(p.levels[1].temperature_c, Some(1. - 273.15));
    next[28] = 3;
    assert_eq!(column(next.clone()).unwrap().levels.len(), 1);
    next[28] = 1;
    next[36 + 14] = 96;
    assert!(column(next).is_err());
}

#[test]
fn lambert1_respects_bitmap_and_row_order() {
    let f = file(&[lambert1(false), lambert1(true)]);
    let v = grid::sample(f.path(), 38.599, 1.334).unwrap();
    assert_eq!((v[0].metadata.width, v[0].metadata.height), (2, 2));
    assert_eq!(v[0].metadata.grid, "lambert_conformal");
    assert_eq!(v[0].value, Some(1.));
    assert_eq!(v[1].value, None);
    let stats = grid::stats(f.path()).unwrap();
    assert_eq!((stats[1].mean, stats[1].missing), (Some(2.), 1));
    let mut values = vec![];
    grid::visit_cells(
        f.path(),
        grid::Bounds::new(1., 38., 2., 39.).unwrap(),
        &[2],
        |_, _, v| {
            values.push(v);
            Ok(())
        },
    )
    .unwrap();
    assert_eq!(values, [None, Some(1.), Some(2.), Some(3.)]);
}

#[test]
fn grib1_mercator_endpoints_and_reverse_scan() {
    // A small 2x2 Mercator field, from 36N, 31E to 34N, 33E.
    let mut data = lambert1(false);
    let g = &mut data[36..78];
    g[5] = 1;
    g[16] = 128;
    for (k, raw) in [
        (10, 36000u32),
        (13, 31000),
        (17, 34000),
        (20, 33000),
        (23, 0),
        (28, 222000),
        (31, 271000),
    ] {
        g[k..k + 3].copy_from_slice(&raw.to_be_bytes()[1..]);
    }
    g[26] = 0;
    g[27] = 0;
    let f = file(&[data.clone()]);
    let last = grid::sample(f.path(), 34., 33.).unwrap();
    assert_eq!(last[0].metadata.grid, "mercator");
    assert_eq!(
        (last[0].row, last[0].column, last[0].value),
        (1, 1, Some(4.))
    );
    assert!(grid::sample(f.path(), 30., 33.).is_err());
    data[36 + 27] = 0x40;
    assert!(grid::sample(file(&[data]).path(), 34., 33.).is_err());
}

#[test]
fn lambert1_does_not_depend_on_the_direction_increment_flag() {
    let mut a = lambert1(false);
    a[36 + 16] = 0x08;
    let values = grid::sample(file(&[a.clone()]).path(), 38.599, 1.334).unwrap();
    a[36 + 16] = 0x88;
    let flagged = grid::sample(file(&[a.clone()]).path(), 38.599, 1.334).unwrap();
    assert_eq!(
        serde_json::to_value(values).unwrap(),
        serde_json::to_value(flagged).unwrap()
    );
    a[36 + 16] = 0x08;
    a[36 + 20..36 + 23].fill(0);
    assert!(grid::sample(file(&[a]).path(), 38.599, 1.334).is_err());
}

#[test]
fn lambert1_rejects_unsupported_geometry_and_mixed_geometries() {
    for (index, value) in [(27, 0x60), (26, 0x80), (16, 0xc0), (10, 0x7f), (7, 0)] {
        let mut msg = lambert1(false);
        msg[36 + index] = value;
        assert!(grid::sample(file(&[msg]).path(), 38.599, 1.334).is_err());
    }
    let mut moved = lambert1(false);
    moved[36 + 14] = 99;
    let f = file(&[lambert1(false), moved]);
    let site = grid::Location {
        id: "site".into(),
        latitude: 38.599,
        longitude: 1.334,
    };
    assert!(grid::sample_many(f.path(), &[site]).is_err());
}

fn compressed(data: &[u8]) -> Vec<u8> {
    let mut encoder = bzip2::write::BzEncoder::new(Vec::new(), bzip2::Compression::fast());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

async fn compressed_read(
    payload: Vec<u8>,
    target: usize,
    limit: u64,
) -> anyhow::Result<grid::Remote> {
    use tiny_http::{Header, Response, Server};
    let server = Server::http("127.0.0.1:0").unwrap();
    let src = oxidize_nwp::Source::new("fixture", format!("http://{}/a.bz2", server.server_addr()))
        .format(Format::Bzip2);
    let task = std::thread::spawn(move || {
        let req = server
            .recv_timeout(std::time::Duration::from_secs(5))
            .unwrap()
            .unwrap();
        let n = payload.len().min(limit as usize);
        let range = format!("bytes 0-{}/{}", n - 1, payload.len());
        req.respond(
            Response::from_data(payload[..n].to_vec())
                .with_status_code(206)
                .with_header(Header::from_bytes("Content-Range", range).unwrap()),
        )
        .unwrap();
    });
    let result = oxidize_nwp::Client::new(1)?
        .grib(&[src], grid::Selection::Message(target), limit)
        .await;
    task.join().unwrap();
    result
}

#[tokio::test]
async fn compressed_reads_stop_after_selected_message_and_enforce_limits() {
    let first = compressed(&lambert1(false));
    let second = compressed(&message(0, 0, 85000, 0, 288., None));
    let data = [first.clone(), second].concat();
    let one = compressed_read(data.clone(), 1, first.len() as u64)
        .await
        .unwrap();
    assert_eq!(one.inspect()[0].edition, 1);
    assert_eq!(one.transfer.bytes, first.len() as u64);
    assert!(one.transfer.bytes < one.transfer.object_bytes);
    let two = compressed_read(data.clone(), 2, 8192).await.unwrap();
    assert_eq!(two.inspect()[0].edition, 2);
    assert!(
        compressed_read(data.clone(), 2, first.len() as u64)
            .await
            .is_err()
    );
    assert!(compressed_read(data, 3, 8192).await.is_err());
    let mut broken = lambert1(false);
    *broken.last_mut().unwrap() = 0;
    assert!(compressed_read(compressed(&broken), 1, 8192).await.is_err());
}

fn remote_fixture(
    requests: usize,
    mode: &'static str,
) -> (oxidize_nwp::Source, u64, std::thread::JoinHandle<()>) {
    use tiny_http::{Header, Response, Server};
    let server = Server::http("127.0.0.1:0").unwrap();
    let url = format!("http://{}/a", server.server_addr());
    let src =
        oxidize_nwp::Source::new("mock", format!("{url}?key=private")).index(format!("{url}.idx"));
    let mut payload = [
        message(0, 0, 50000, 3, 260., None),
        message(0, 0, 70000, 3, 275., None),
        message(0, 0, 85000, 3, 290., None),
    ]
    .concat();
    let n = payload.len() / 3;
    if matches!(
        mode,
        "bitmap"
            | "second"
            | "bad-count"
            | "bad-length"
            | "bad-scan"
            | "alternating"
            | "bad-end"
            | "constant"
            | "unsupported"
            | "groups"
            | "diff1"
            | "diff2"
            | "bad-groups"
    ) {
        // Extend the first grid to 256 x 2. The second field can reuse its
        // predecessor's Section 3 without repeating the grid definition.
        let mut field = payload[109..164].to_vec();
        payload.truncate(109);
        payload[43..47].copy_from_slice(&512u32.to_be_bytes());
        payload[67..71].copy_from_slice(&256u32.to_be_bytes());
        payload[96..100].copy_from_slice(&255_000_000u32.to_be_bytes());
        if mode == "bad-scan" {
            payload[108] = 0x20;
        } else if mode == "alternating" {
            payload[108] = 0x10;
        }
        field[39..43].copy_from_slice(&512u32.to_be_bytes());
        if mode == "second" {
            payload.extend(&field);
            section(&mut payload, 6, &[255]);
            section(&mut payload, 7, &[12; 512]);
            field[21] = 9;
        }
        if mode == "constant" {
            field[53] = 0;
        }
        if mode == "unsupported" {
            field[44] = 40;
        }
        if mode != "bad-count" {
            field[39..43].copy_from_slice(&256u32.to_be_bytes());
        }
        let mut samples: Vec<_> = (0..=255u8).collect();
        if matches!(mode, "groups" | "diff1" | "diff2" | "bad-groups") {
            // Two 128-value groups after an alternating bitmap. An order-1
            // or order-2 stream reconstructs the sequence 10, 11, 12, ...
            let order = match mode {
                "diff1" => 1,
                "diff2" => 2,
                _ => 0,
            };
            let section_len = if order == 0 { 47u32 } else { 49 };
            field.resize(34 + section_len as usize, 0);
            let section = &mut field[34..];
            section[..4].copy_from_slice(&section_len.to_be_bytes());
            section[10] = if order == 0 { 2 } else { 3 };
            section[21] = 1;
            section[34] = 2;
            section[35] = 8;
            section[40] = 128;
            section[41] = 1;
            section[45] = if mode == "bad-groups" { 127 } else { 128 };
            samples = if order == 0 {
                vec![5, 7]
            } else {
                section[47] = order;
                section[48] = 1;
                if order == 1 {
                    vec![10, 0x81, 0, 0]
                } else {
                    vec![10, 11, 0x82, 0, 0]
                }
            };
            samples.extend((0..256).map(|i| if i < usize::from(order) { 0 } else { 2 }));
        }
        payload.extend(field);
        let mut bitmap = vec![0];
        bitmap.extend([0xaa_u8; 64]);
        section(&mut payload, 6, &bitmap);
        let count = match mode {
            "constant" => 0,
            "bad-length" => 255,
            _ => samples.len(),
        };
        section(&mut payload, 7, &samples[..count]);
        payload.extend(if mode == "bad-end" { b"7770" } else { b"7777" });
        let size = payload.len() as u64;
        payload[8..16].copy_from_slice(&size.to_be_bytes());
    }
    if mode == "ndfd" {
        let wrap = |body: &[u8]| {
            let mut msg =
                format!("****{:010}****\nYETZ98 KWBN 010047\r\r\n", body.len() + 21).into_bytes();
            msg.extend(body);
            msg
        };
        payload[n + 108] = 0x10;
        payload = wrap(&[wrap(&payload[..n]), wrap(&payload[n..2 * n])].concat());
    }
    if mode == "tile" || mode == "generated" {
        payload.truncate(n);
    }
    if mode == "corrupt" {
        payload[n - 1] = 0;
    }
    if mode.starts_with("tar") {
        let length = if mode == "tar-short" {
            2 * n - 1
        } else {
            2 * n
        };
        let mut header = [0u8; 512];
        header[..9].copy_from_slice(b"file.grb2");
        header[257..262].copy_from_slice(b"ustar");
        header[124..135].copy_from_slice(format!("{length:011o}").as_bytes());
        header[156] = b'0';
        header[148..156].fill(32);
        let sum = header.iter().map(|&c| usize::from(c)).sum::<usize>();
        header[148..156].copy_from_slice(format!("{sum:06o}\0 ").as_bytes());
        // Leave the full second message in the response even when its
        // last byte lies outside the declared member.
        payload.truncate(2 * n);
        payload.resize(payload.len().next_multiple_of(512) + 1024, 0);
        payload.splice(0..0, header);
        payload.splice(0..0, [0u8; 1024]);
    }
    let task = std::thread::spawn(move || {
        for i in 0..requests {
            let req = server
                .recv_timeout(std::time::Duration::from_secs(5))
                .unwrap()
                .expect("missing request");
            if req.url().ends_with(".idx") {
                let index = format!(
                    "1:0:d=2025010100:TMP:500 mb:\n2:{n}:d=2025010100:TMP:700 mb:\n3:{}:d=2025010100:TMP:850 mb:",
                    2 * n
                );
                req.respond(Response::from_string(index)).unwrap();
                continue;
            }
            if mode.starts_with("generated") {
                assert!(!req.headers().iter().any(|h| h.field.equiv("Range")));
                let _ = req.respond(Response::from_data(payload.clone()));
                continue;
            }
            let header = req
                .headers()
                .iter()
                .find(|h| h.field.equiv("Range"))
                .unwrap();
            let span = header.value.as_str().strip_prefix("bytes=").unwrap();
            let (a, b) = span.split_once('-').unwrap();
            let end = b.parse::<usize>().unwrap().min(payload.len() - 1);
            let data = payload[a.parse::<usize>().unwrap()..=end].to_vec();
            let mut resp = Response::from_data(data)
                .with_status_code(if mode == "ignored" { 200 } else { 206 })
                .with_header(
                    Header::from_bytes(
                        "Content-Range",
                        format!("bytes {a}-{end}/{}", payload.len()),
                    )
                    .unwrap(),
                );
            if mode != "missing" {
                resp = resp.with_header(
                    Header::from_bytes(
                        "ETag",
                        if matches!(mode, "changed" | "tar-changed") && i > 0 {
                            "b"
                        } else {
                            "a"
                        },
                    )
                    .unwrap(),
                );
            }
            req.respond(resp).unwrap();
        }
    });
    (src, n as u64, task)
}

#[tokio::test]
async fn archive_grib_checks_member_bounds_version_and_whole_transfer_cost() {
    let c = oxidize_nwp::Client::new(1).unwrap().retries(0);
    for (mode, count, capped) in [
        ("tar", 4, false),
        ("tar", 3, true),
        ("tar-short", 3, false),
        ("tar-changed", 2, false),
    ] {
        let (source, n, thread) = remote_fixture(count, mode);
        let budget = 512 + 16 + n;
        let res = c
            .tar_grib(
                &source.format(Format::Tar),
                1024,
                2,
                budget - u64::from(capped),
            )
            .await;
        thread.join().unwrap();
        if count < 4 {
            assert!(res.is_err(), "{mode}");
            continue;
        }
        let (entry, r) = res.unwrap();
        assert_eq!(entry.name, "file.grb2");
        assert_eq!(entry.offset, 1024);
        assert_eq!(entry.bytes, n * 2);
        assert_eq!(r.transfer.bytes, budget);
        assert_eq!(r.transfer.requests, 4);
        assert_eq!(r.transfer.message, Some(2));
        assert_eq!(r.inspect()[0].level, Some(70000.));
    }
}

#[tokio::test]
async fn sparse_groups_read_only_requested_values_or_the_minimum_prefix() {
    let client = oxidize_nwp::Client::new(3).unwrap().retries(0);
    let sites = [(0., 120.), (1., 1.), (1., 2.), (0., 120.)]
        .into_iter()
        .enumerate()
        .map(|(i, (latitude, longitude))| grid::Location {
            id: i.to_string(),
            latitude,
            longitude,
        })
        .collect::<Vec<_>>();
    for (mode, requests, bytes, early, late) in [
        ("groups", 6, 273, 267., 269.),
        ("diff1", 5, 464, 271., 458.),
        ("diff2", 5, 465, 271., 458.),
    ] {
        let (src, _, task) = remote_fixture(requests, mode);
        let result = client
            .grib_sparse(&[src], grid::Selection::Message(1), 1, &sites, bytes)
            .await
            .unwrap_or_else(|e| panic!("{mode} - {e}"));
        assert_eq!(result.transfer.bytes, bytes);
        assert_eq!(result.transfer.requests, requests);
        assert_eq!(
            result.fields[0]
                .points
                .iter()
                .map(|p| p.value)
                .collect::<Vec<_>>(),
            [Some(late), None, Some(early), Some(late)]
        );
        task.join().unwrap();
    }
    for (mode, cap, why) in [
        ("diff2", 464, "transfer limit"),
        ("bad-groups", 512, "group lengths"),
    ] {
        let (src, _, task) = remote_fixture(3, mode);
        let error = client
            .grib_sparse(&[src], grid::Selection::Message(1), 1, &sites, cap)
            .await
            .unwrap_err();
        assert!(error.to_string().contains(why), "{error}");
        task.join().unwrap();
    }
}

#[tokio::test]
async fn sparse_bitmap_and_shared_grids_keep_order_and_skip_missing_cells() {
    let client = oxidize_nwp::Client::new(3).unwrap().retries(0);
    let sites = [(0., 120.), (1., 1.), (1., 2.), (0., 120.)]
        .into_iter()
        .enumerate()
        .map(|(i, (latitude, longitude))| grid::Location {
            id: i.to_string(),
            latitude,
            longitude,
        })
        .collect::<Vec<_>>();
    for (mode, field, requests, values) in [
        ("bitmap", 1, 5, [Some(448.), None, Some(261.), Some(448.)]),
        ("second", 2, 4, [Some(448.), None, Some(261.), Some(448.)]),
        ("constant", 1, 2, [Some(260.), None, Some(260.), Some(260.)]),
    ] {
        let (src, _, task) = remote_fixture(requests, mode);
        let r = client
            .grib_sparse(&[src], grid::Selection::Message(1), field, &sites, 480)
            .await
            .unwrap_or_else(|e| panic!("{mode} - {e}"));
        assert_eq!(r.transfer.requests, requests);
        assert!(r.transfer.bytes < r.transfer.object_bytes || mode == "constant");
        assert_eq!(r.fields[0].metadata.field, field);
        assert_eq!(
            r.fields[0]
                .points
                .iter()
                .map(|p| p.value)
                .collect::<Vec<_>>(),
            values
        );
        assert_eq!(
            r.fields[0].metadata.valid_time.as_deref(),
            Some(if field == 1 {
                "2025-01-01T03:00:00Z"
            } else {
                "2025-01-01T09:00:00Z"
            })
        );
        task.join().unwrap();
    }
}

#[tokio::test]
async fn sparse_indexed_reads_reject_ambiguity_and_checked_ranges_share_the_cap() {
    let c = oxidize_nwp::Client::new(2).unwrap().retries(0);
    let sites = [grid::Location {
        id: "x".into(),
        latitude: 0.,
        longitude: 1.,
    }];
    let (src, n, task) = remote_fixture(2, "ok");
    let r = c
        .grib_sparse(&[src], grid::Selection::Fields("700 mb"), 1, &sites, n)
        .await
        .unwrap();
    assert_eq!(r.transfer.bytes, n);
    assert_eq!(r.fields[0].points[0].value, Some(278.));
    task.join().unwrap();
    let (src, _, task) = remote_fixture(1, "ok");
    assert!(
        c.grib_sparse(&[src], grid::Selection::Fields("TMP"), 1, &sites, 1024)
            .await
            .unwrap_err()
            .to_string()
            .contains("matched 3")
    );
    task.join().unwrap();
    let (bad, _, a) = remote_fixture(1, "ignored");
    let (ok, _, b) = remote_fixture(2, "ok");
    let r = c
        .grib_sparse(&[bad, ok], grid::Selection::Message(2), 1, &sites, n + 32)
        .await
        .unwrap();
    assert_eq!(r.transfer.prior_reserved_bytes, 16);
    assert_eq!(r.transfer.bytes, n + 16);
    assert!(!r.transfer.url.contains("private"));
    b.join().unwrap();
    a.join().unwrap();
}

#[tokio::test]
async fn sparse_rejects_unstable_unsupported_and_invalid_messages() {
    let c = oxidize_nwp::Client::new(1).unwrap().retries(0);
    let sites = [grid::Location {
        id: "x".into(),
        latitude: 0.,
        longitude: 1.,
    }];
    for (mode, requests, n, limit) in [
        ("changed", 2, 2, 400),
        ("missing", 2, 2, 400),
        ("bad-scan", 1, 1, 512),
        ("bad-count", 2, 1, 512),
        ("bad-length", 2, 1, 512),
        ("bad-end", 3, 1, 512),
        ("unsupported", 1, 1, 512),
        ("bitmap", 2, 1, 238),
        ("corrupt", 1, 1, 224),
    ] {
        let (src, _, task) = remote_fixture(requests, mode);
        let err = c
            .grib_sparse(&[src], grid::Selection::Message(n), 1, &sites, limit)
            .await
            .unwrap_err();
        assert!(!err.to_string().contains("private"));
        task.join()
            .unwrap_or_else(|_| panic!("unexpected request count for {mode} - {err}"));
    }
}

#[tokio::test]
async fn generated_grib_is_bounded_and_requires_one_message_and_the_requested_run() {
    let client = oxidize_nwp::Client::new(1).unwrap().retries(0);
    let good = "2025-01-01T00:00:00Z";
    for (mode, delta, run, ok) in [
        ("generated", 0, good, true),
        ("generated", -1, good, false),
        ("generated", 0, "2025-01-01T06:00:00Z", false),
        ("generated-extra", 512, good, false),
    ] {
        let (mut src, n, task) = remote_fixture(1, mode);
        src.generated = true;
        src.single_message = true;
        src.expected_run = Some(run.parse().unwrap());
        let result = client
            .grib(
                &[src],
                grid::Selection::Message(1),
                n.checked_add_signed(delta).unwrap(),
            )
            .await;
        assert_eq!(result.is_ok(), ok);
        if let Ok(data) = result {
            assert_eq!(data.transfer.bytes, n);
            assert_eq!(data.transfer.requests, 1);
            assert!(!data.transfer.url.contains("private"));
        }
        task.join().unwrap();
    }
}

#[tokio::test]
async fn small_tiles_need_one_bounded_request_and_reject_extra_messages() {
    let client = oxidize_nwp::Client::new(1).unwrap().retries(0);
    for (mode, delta, ok) in [
        ("tile", 512, true),
        ("tile", 0, true),
        ("tile", -1, false),
        ("ok", 512, false),
    ] {
        let (mut src, n, task) = remote_fixture(1, mode);
        src.single_message = true;
        let res = client
            .grib(
                &[src],
                grid::Selection::Message(1),
                n.checked_add_signed(delta).unwrap(),
            )
            .await;
        assert_eq!(res.is_ok(), ok);
        if let Ok(tile) = res {
            assert_eq!(tile.transfer.requests, 1);
            assert_eq!(tile.transfer.bytes, n);
        }
        task.join().unwrap();
    }
}

#[tokio::test]
async fn remote_open_ended_range_reuses_header_and_keeps_grid_order() {
    let (src, n, task) = remote_fixture(4, "ok");
    let data = oxidize_nwp::Client::new(2)
        .unwrap()
        .grib(&[src], grid::Selection::Fields("500|850"), 2 * n)
        .await
        .unwrap();
    task.join().unwrap();
    assert_eq!(
        (
            data.transfer.bytes,
            data.transfer.requests,
            data.transfer.object_bytes
        ),
        (2 * n, 3, 3 * n)
    );
    assert!(!data.transfer.url.contains("private"));
    assert_eq!(data.inspect().len(), 2);
    let sites = [grid::Location {
        id: "a".into(),
        latitude: 0.05,
        longitude: 0.1,
    }];
    let values = data.sample_many(&sites).unwrap();
    assert_eq!(values[0].points[0].value, Some(262.));
    assert_eq!(values[1].points[0].value, Some(292.));
    assert_eq!(
        data.profile(0.05, 0.1).unwrap().levels[0].pressure_hpa,
        850.
    );
}

#[tokio::test]
async fn remote_skips_message_bodies_and_shares_failed_mirror_budget() {
    let (bad, _, a) = remote_fixture(1, "ignored");
    let (src, n, b) = remote_fixture(3, "ok");
    let c = oxidize_nwp::Client::new(2).unwrap();
    let data = c
        .grib(&[bad, src], grid::Selection::Message(2), n + 32)
        .await
        .unwrap();
    a.join().unwrap();
    b.join().unwrap();
    assert_eq!(data.transfer.prior_reserved_bytes, 16);
    assert_eq!((data.transfer.bytes, data.transfer.requests), (n + 16, 3));
    assert_eq!(data.inspect()[0].level, Some(70000.));
    let (bad, _, a) = remote_fixture(1, "ignored");
    let (src, _, b) = remote_fixture(2, "ok");
    let err = c
        .grib(&[bad, src], grid::Selection::Message(2), n + 31)
        .await
        .err()
        .unwrap();
    a.join().unwrap();
    b.join().unwrap();
    assert!(err.to_string().contains("transfer limit"));
}

#[tokio::test]
async fn remote_bails_on_invalid_responses_and_oversized_plans() {
    use grid::Selection::{Fields, Message};
    let c = oxidize_nwp::Client::new(1).unwrap();
    for (selection, mode, budget, requests, expected) in [
        (Message(1), "changed", 1024, 2, "changed"),
        (Message(1), "missing", 1024, 2, "validator"),
        (Message(1), "corrupt", 1024, 2, "terminator"),
        (Message(4), "ok", 1024, 3, "ends after"),
        (Message(1), "ignored", 1024, 1, "ignored"),
        (Fields(":500 mb:"), "ok", 20, 1, "transfer limit"),
        (Fields(":850 mb:"), "ok", 20, 2, "transfer limit"),
        (Fields("TMP"), "ok", 0, 0, "limit"),
        (Message(0), "ok", 120, 0, "message"),
        (Message(129), "ok", 120, 0, "message"),
    ] {
        let (src, _, task) = remote_fixture(requests, mode);
        let err = c.grib(&[src], selection, budget).await.err().unwrap();
        task.join().unwrap();
        assert!(err.to_string().contains(expected), "{selection:?} {err}");
    }
}

#[test]
fn decodes_grid_and_assembles_pressure_levels() {
    let f = file(&[
        message(0, 0, 50000, 3, 260., None),
        message(0, 0, 85000, 3, 290., None),
        message(2, 2, 85000, 3, 1., None),
        message(2, 3, 85000, 3, 2., None),
    ]);
    let sample = grid::sample(f.path(), 0.05, 0.1).unwrap();
    assert_eq!(
        (sample[0].row, sample[0].column, sample[0].value),
        (1, 0, Some(262.))
    );
    assert!(grid::sample(f.path(), 30., 120.).is_err());
    let rows = grid::stats(f.path()).unwrap();
    assert_eq!(
        (rows[0].min, rows[0].mean, rows[0].max),
        (Some(260.), Some(261.5), Some(263.))
    );
    let profile = grid::profile(f.path(), 0.05, 0.1).unwrap();
    assert_eq!(profile.valid_time, "2025-01-01T03:00:00Z");
    assert_eq!(profile.levels.len(), 2);
    assert_eq!(profile.levels[0].pressure_hpa, 850.);
    assert_eq!(profile.levels[0].wind_speed_ms, Some(5.));
    assert_eq!(profile.levels[1].wind_speed_ms, None);
    assert!((profile.levels[0].temperature_c.unwrap() - 18.85).abs() < 1e-5);
}

#[test]
fn box_selects_only_requested_fields_and_cells() {
    let f = file(&[
        message(0, 0, 50000, 3, 260., None),
        message(0, 0, 70000, 3, 275., None),
    ]);
    let bounds = grid::Bounds::new(-0.5, -0.5, 0.5, 1.5).unwrap();
    let mut rows = vec![];
    let n = grid::visit_cells(f.path(), bounds, &[2, 2], |m, c, v| {
        rows.push((m.field, c.row, c.column, v));
        Ok(())
    })
    .unwrap();
    assert_eq!(n, 2);
    assert_eq!(rows, [(2, 0, 0, Some(275.)), (2, 1, 0, Some(277.))]);
    for invalid in [0, 3] {
        assert!(grid::visit_cells(f.path(), bounds, &[invalid], |_, _, _| Ok(())).is_err());
    }
    let outside = grid::Bounds::new(145., 0., 155., 20.).unwrap();
    assert!(grid::visit_cells(f.path(), outside, &[], |_, _, _| Ok(())).is_err());
}

#[test]
fn many_sites_keep_order_and_match_single_lookups() {
    let f = file(&[
        message(0, 0, 50000, 3, 260., None),
        message(0, 0, 70000, 3, 275., None),
    ]);
    let mut sites = [
        grid::Location {
            id: "north".into(),
            latitude: 0.9,
            longitude: 0.1,
        },
        grid::Location {
            id: "south".into(),
            latitude: 0.1,
            longitude: 0.9,
        },
    ];
    let fields = grid::sample_many(f.path(), &sites).unwrap();
    for (i, site) in sites.iter().enumerate() {
        let rows = grid::sample(f.path(), site.latitude, site.longitude).unwrap();
        for (field, row) in fields.iter().zip(rows) {
            let point = &field.points[i];
            assert_eq!(point.id, site.id);
            assert_eq!(
                (point.row, point.column, point.value),
                (row.row, row.column, row.value)
            );
        }
    }
    sites[0].latitude = 30.;
    assert!(
        grid::sample_many(f.path(), &sites)
            .unwrap_err()
            .to_string()
            .contains("north")
    );
    sites[0].latitude = 0.9;
    sites[1].id = "north".into();
    assert!(grid::sample_many(f.path(), &sites).is_err());
    assert!(grid::sample_many(f.path(), &[]).is_err());
}

#[cfg(feature = "columnar")]
#[test]
fn typed_grid_subsets() {
    use oxidize_nwp::columnar::{self, Format};
    let input = file(&[
        message(0, 0, 50000, 3, 260., None),
        message(0, 0, 70000, 3, 275., None),
    ]);
    let bounds = grid::Bounds::new(-0.5, -0.5, 0.5, 1.5).unwrap();
    let mut ipc = Vec::new();
    let count = columnar::export(input.path(), bounds, &[2], &mut ipc, Format::Arrow).unwrap();
    assert_eq!(count, 2);
    let mut batches =
        arrow_ipc::reader::FileReader::try_new(std::io::Cursor::new(ipc), None).unwrap();
    let b = batches.next().unwrap().unwrap();
    assert_eq!(b.num_columns(), 11);
    assert_eq!(
        b.column(10)
            .as_any()
            .downcast_ref::<arrow_array::Float32Array>()
            .unwrap()
            .values()
            .as_ref(),
        &[275., 277.]
    );
    assert!(batches.next().is_none());
    let mut pq = NamedTempFile::new().unwrap();
    columnar::export(
        input.path(),
        bounds,
        &[2],
        pq.as_file_mut(),
        Format::Parquet,
    )
    .unwrap();
    let mut reader = parquet::arrow::arrow_reader::ParquetRecordBatchReaderBuilder::try_new(
        pq.reopen().unwrap(),
    )
    .unwrap()
    .build()
    .unwrap();
    assert_eq!(reader.next().unwrap().unwrap(), b);
}

#[test]
fn refuses_ambiguous_columns() {
    for other in [
        message(0, 0, 85000, 3, 288., Some(1)),
        message(0, 0, 50000, 6, 260., Some(1)),
        message(0, 0, 50000, 3, 260., Some(2)),
    ] {
        let f = file(&[message(0, 0, 85000, 3, 290., Some(1)), other]);
        let error = grid::profile(f.path(), 0., 0.).unwrap_err().to_string();
        assert!(
            error.contains("duplicate") || error.contains("mixed"),
            "{error}"
        );
    }
}

#[test]
fn missing_outlook_and_constant_zero_have_distinct_values() {
    for management in [0, 1] {
        let mut raw = message(0, 0, 50000, 3, 0., None);
        raw.truncate(143);
        let mut pack = [0; 42];
        pack[3] = 4;
        pack[5] = 2;
        pack[16] = 1;
        pack[17] = management;
        pack[29] = 1;
        pack[35] = 4;
        pack[36] = 1;
        pack[40] = 4;
        section(&mut raw, 5, &pack);
        section(&mut raw, 6, &[255]);
        section(&mut raw, 7, &[]);
        raw.extend(b"7777");
        let n = raw.len() as u64;
        raw[8..16].copy_from_slice(&n.to_be_bytes());
        let f = file(&[raw]);
        let v = grid::sample(f.path(), 0., 0.).unwrap();
        assert_eq!(v[0].value, (management == 0).then_some(0.));
        let grid = grid::arrays(f.path(), &[], 4).unwrap();
        assert!(grid.fields[0].values.iter().all(|x| if management == 0 {
            *x == 0.
        } else {
            x.is_nan()
        }));
    }
}

#[tokio::test]
async fn alternate_rows_are_reversed_before_applying_the_bitmap() {
    let points = [(0., 121.), (1., 2.), (0., 120.), (0., 121.)]
        .into_iter()
        .enumerate()
        .map(|(i, (latitude, longitude))| grid::Location {
            id: i.to_string(),
            latitude,
            longitude,
        })
        .collect::<Vec<_>>();
    let (src, _, task) = remote_fixture(5, "alternating");
    let samples = oxidize_nwp::Client::new(3)
        .unwrap()
        .retries(0)
        .grib_sparse(&[src], grid::Selection::Message(1), 1, &points, 480)
        .await
        .unwrap();
    let values = samples.fields[0]
        .points
        .iter()
        .map(|p| p.value)
        .collect::<Vec<_>>();
    assert_eq!(values, [Some(455.), Some(261.), None, Some(455.)]);
    task.join().unwrap();
}

#[tokio::test]
async fn bulletin_headers_count_toward_the_sparse_and_full_limits() {
    let c = oxidize_nwp::Client::new(2).unwrap().retries(0);
    let sites = [grid::Location {
        id: "site".into(),
        latitude: 0.,
        longitude: 0.,
    }];
    for sparse in [true, false] {
        let (src, n, task) = remote_fixture(2, "ndfd");
        let src = src.format(Format::Ndfd);
        let pick = grid::Selection::Message(2);
        let limit = 96 + 40 + n;
        let (points, charged) = if sparse {
            let r = c.grib_sparse(&[src], pick, 1, &sites, limit).await.unwrap();
            (r.fields, r.transfer.bytes)
        } else {
            let r = c.grib(&[src], pick, limit).await.unwrap();
            (r.sample_many(&sites).unwrap(), r.transfer.bytes)
        };
        assert_eq!(charged, limit);
        assert_eq!(points[0].points[0].value, Some(278.));
        task.join().unwrap();
    }
    let (src, n, task) = remote_fixture(2, "ndfd");
    assert!(
        c.grib_sparse(
            &[src.format(Format::Ndfd)],
            grid::Selection::Message(2),
            1,
            &sites,
            96 + 40 + n - 1
        )
        .await
        .is_err()
    );
    task.join().unwrap();
}
