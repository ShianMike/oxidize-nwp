use oxidize_nwp::bufkit::{self, Data, Selection};
use std::io::Write;

const COLUMNS: &str = "SNPARM = PRES;TMPC;DWPC;DRCT;SKNT;HGHT\nSTNPRM = SHOW;LIFT\n";

fn block(hour: u16) -> String {
    let date = if hour < 24 { "250101" } else { "250102" };
    format!(
        "STID = KORD STNM = 725300 TIME = {date}/{:02}00\nSLAT = 41.98 SLON = -87.9 SELV = 196\nSTIM = {hour}\n\nSHOW = -9999 LIFT = -2.5\nPRES TMPC DWPC DRCT SKNT\nHGHT\n990 10 4 270 10\n200\n850 2 -9999 0 0\n1500\n",
        hour % 24
    )
}

fn sample() -> String {
    format!(
        "{COLUMNS}{}{}\nSTN YYMMDD/HHMM PMSL PRES\n725300 250101/0000 1014 990\n",
        block(0),
        block(27)
    )
}

#[test]
fn preserves_native_values_and_missing_fields() {
    let text = sample().replace('\n', "\r\n");
    let Data::Sounding(s) = bufkit::parse(
        text.as_bytes(),
        Some(Selection {
            hour: 27,
            member: None,
        }),
    )
    .unwrap() else {
        panic!()
    };
    assert_eq!(
        s.run,
        "2025-01-01T00:00:00Z"
            .parse::<chrono::DateTime<chrono::Utc>>()
            .unwrap()
    );
    assert_eq!(s.valid_time.to_rfc3339(), "2025-01-02T03:00:00+00:00");
    assert_eq!(s.station, "KORD");
    assert_eq!(s.fields, ["PRES", "TMPC", "DWPC", "DRCT", "SKNT", "HGHT"]);
    assert_eq!(s.parameters["SHOW"], None);
    assert_eq!(s.parameters["LIFT"], Some(-2.5));
    assert_eq!(s.levels.len(), 2);
    assert_eq!(s.levels[1][2], None);
    #[cfg(feature = "grid")]
    {
        let p = s.profile().unwrap();
        let level = &p.levels[0];
        assert!((level.u_ms.unwrap() - 18520. / 3600.).abs() < 1e-9);
        assert!(level.v_ms.unwrap().abs() < 1e-9);
        assert!((level.diagnostics().dewpoint_c.unwrap() - 4.).abs() < 1e-8);
        assert_eq!(p.levels[1].specific_humidity_g_kg, None);
        assert_eq!(p.levels[1].u_ms, Some(0.));
        assert_eq!(
            oxidize_nwp::grid::Column::new(&p.levels)
                .unwrap()
                .pressure(850.)
                .unwrap()
                .temperature_c,
            Some(2.)
        );
    }
}

fn zipped(text: &str) -> Vec<u8> {
    use flate2::{Compression, Crc, write::DeflateEncoder};
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::fast());
    encoder.write_all(text.as_bytes()).unwrap();
    let packed = encoder.finish().unwrap();
    let mut crc = Crc::new();
    crc.update(text.as_bytes());
    let name = b"sref_kord.buf";
    let mut b = b"PK\x03\x04".to_vec();
    for n in [20u16, 0, 8, 0, 0] {
        b.extend(n.to_le_bytes());
    }
    for n in [crc.sum(), packed.len() as u32, text.len() as u32] {
        b.extend(n.to_le_bytes());
    }
    b.extend((name.len() as u16).to_le_bytes());
    b.extend([0, 0]);
    let mut central = b"PK\x01\x02\x14\x00".to_vec();
    central.extend_from_slice(&b[4..]);
    central.extend([0; 14]);
    central.extend(name);
    b.extend(name);
    b.extend(packed);
    let start = b.len() as u32;
    b.extend_from_slice(&central);
    b.extend(b"PK\x05\x06\x00\x00\x00\x00\x01\x00\x01\x00");
    b.extend((central.len() as u32).to_le_bytes());
    b.extend(start.to_le_bytes());
    b.extend([0, 0]);
    b
}

#[test]
fn buz_member_selection_and_checksum() {
    let mut b = zipped(&format!(
        "CTL 0 ARW KF # RAP\n{}\nSREF ENS MEAN\n{}",
        sample(),
        sample()
    ));
    let Data::Inventory(m) = bufkit::parse(&b, None).unwrap() else {
        panic!()
    };
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].hours, [0, 27]);
    let mut f = tempfile::NamedTempFile::new().unwrap();
    f.write_all(&b).unwrap();
    let size = b.len() as u64;
    assert!(bufkit::StationFile::open(f.path(), size - 1).is_err());
    let file = bufkit::StationFile::open(f.path(), size).unwrap();
    let result = file.series(Some("mean"), &[27, 0]).unwrap();
    assert_eq!(result.transfer.requests, 0);
    assert_eq!(result.soundings[1].hour, 27);
    assert_eq!(result.soundings[0].member_index, 1);
    assert_eq!(result.soundings[1].member, "SREF ENS MEAN");
    for (member, index) in [
        (Some("0"), 0),
        (Some("CTL 0 ARW KF # RAP"), 0),
        (None, 1),
        (Some("mean"), 1),
    ] {
        let Data::Sounding(s) = bufkit::parse(&b, Some(Selection { hour: 0, member })).unwrap()
        else {
            panic!()
        };
        assert_eq!(s.member_index, index);
    }
    for n in [0, 2, 21, 33, b.len() - 1] {
        assert!(bufkit::parse(&b[..n], None).is_err());
    }
    let i = b.windows(4).position(|w| w == b"PK\x01\x02").unwrap();
    b[14] ^= 1;
    b[i + 16] ^= 1;
    assert!(
        bufkit::parse(&b, None)
            .unwrap_err()
            .to_string()
            .contains("checksum")
    );
    b[22..26].copy_from_slice(&u32::MAX.to_le_bytes());
    b[i + 24..i + 28].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(bufkit::parse(&b, None).is_err());
}

#[test]
fn invalid_fields_hours_and_archive_paths_are_rejected() {
    for bad in [
        sample().replace("990 10", "990 NaN"),
        sample().replace("270 10", "270"),
        sample().replace("PRES TMPC", "PRES DWPC"),
        sample().replace(";TMPC;", ";PRES;"),
    ] {
        assert!(bufkit::parse(bad.as_bytes(), Some(Selection::default())).is_err());
    }
    for q in [
        Selection {
            hour: 1,
            member: None,
        },
        Selection {
            hour: 27,
            member: Some("3"),
        },
    ] {
        assert!(bufkit::parse(sample().as_bytes(), Some(q)).is_err());
    }
    let t = "2025-01-01T00:00:00Z".parse().unwrap();
    assert!(
        bufkit::url("gfs", t, "A#1")
            .unwrap()
            .ends_with("/00/gfs/gfs3_a%231.buf")
    );
    assert!(bufkit::url("sref", t, "KORD").is_err());
    for bad in ["", "..", "a/b", "x?x", "K%23"] {
        assert!(bufkit::url("gfs", t, bad).is_err());
    }
    assert!(bufkit::url("bad", t, "KORD").is_err());
}

#[test]
fn zip_streaming_descriptor_must_match_central_directory() {
    let mut b = zipped(&sample());
    let offset = b.windows(4).position(|s| s == b"PK\x01\x02").unwrap();
    b[6] |= 8;
    b[offset + 8] |= 8;
    let mut descriptor = b"PK\x07\x08".to_vec();
    descriptor.extend_from_slice(&b[14..26]);
    b[14..26].fill(0);
    b.splice(offset..offset, descriptor);
    let pos = b.len() - 6;
    b[pos..pos + 4].copy_from_slice(&((offset + 16) as u32).to_le_bytes());
    assert!(bufkit::parse(&b, None).is_ok());
    b[offset + 5] ^= 1;
    assert!(bufkit::parse(&b, None).is_err());
}
