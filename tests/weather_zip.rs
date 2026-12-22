//! Sparse ZIP reads over loopback, independent of live grid publication.
use oxidize_nwp::{Client, Download, Format, Source, ZipMember, verify};
use std::{fs, thread, time::Duration};
use tiny_http::{Header, Response, Server};

fn stored(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut b = vec![];
    let mut dir: Vec<u8> = vec![];
    for &(name, data) in entries {
        let start = b.len() as u32;
        let mut crc = flate2::Crc::new();
        crc.update(data);
        let mut common = vec![];
        for n in [20_u16, 0, 0, 0, 0] {
            common.extend(n.to_le_bytes());
        }
        for n in [crc.sum(), data.len() as u32, data.len() as u32] {
            common.extend(n.to_le_bytes());
        }
        common.extend((name.len() as u16).to_le_bytes());
        common.extend([0, 0]);
        b.extend(b"PK\x03\x04");
        b.extend(&common);
        b.extend(name.as_bytes());
        b.extend(data);
        dir.extend(b"PK\x01\x02\x14\x00");
        dir.extend(common);
        dir.extend([0; 10]);
        dir.extend(start.to_le_bytes());
        dir.extend(name.as_bytes());
    }
    let start = b.len() as u32;
    b.extend(&dir);
    b.extend(b"PK\x05\x06\x00\x00\x00\x00");
    for _ in 0..2 {
        b.extend((entries.len() as u16).to_le_bytes());
    }
    b.extend((dir.len() as u32).to_le_bytes());
    b.extend(start.to_le_bytes());
    b.extend([0, 0]);
    b
}

fn remote(
    data: Vec<u8>,
    name: &str,
    requests: Vec<(&'static str, &'static str)>,
) -> (Source, thread::JoinHandle<()>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let mut src = Source::new("test", format!("http://{}/test.zip", server.server_addr()))
        .format(Format::ZipGrib);
    src.zip_member = Some(ZipMember::Indexed(name.into()));
    let worker = thread::spawn(move || {
        let size = data.len();
        for (range, tag) in requests {
            let req = server
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .unwrap();
            let header = req
                .headers()
                .iter()
                .find(|h| h.field.equiv("Range"))
                .unwrap();
            assert_eq!(header.value.as_str(), range);
            let (a, b) = range[6..].split_once('-').unwrap();
            let (start, end) = if a.is_empty() {
                (size.saturating_sub(b.parse().unwrap()), size - 1)
            } else {
                (a.parse().unwrap(), b.parse().unwrap())
            };
            let response = Response::from_data(data[start..=end].to_vec())
                .with_status_code(206)
                .with_header(
                    Header::from_bytes("Content-Range", format!("bytes {start}-{end}/{size}"))
                        .unwrap(),
                )
                .with_header(Header::from_bytes("ETag", tag).unwrap());
            req.respond(response).unwrap();
        }
    });
    (src, worker)
}

const GRIB: &[u8] = b"GRIB\x00\x00\x14\x01abcdefgh7777";
const TAIL: (&str, &str) = ("bytes=-16384", "one");
#[tokio::test]
async fn selective_read_pins_ranges_and_caches_only_the_correct_lead() {
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("field.grib");
    let client = Client::new(1).unwrap().retries(0);
    let data = stored(&[("f0.grb", GRIB), ("f1.grb", &[1; 20000])]);
    let opts = Download {
        max_bytes: Some(16384 + 56),
        ..Default::default()
    };
    let (src, server) = remote(data.clone(), "f0.grb", vec![TAIL, ("bytes=0-55", "one")]);
    let list = [src.clone()];
    client.fetch(&list, &file, &opts).await.unwrap();
    server.join().unwrap();
    assert_eq!(fs::read(&file).unwrap(), GRIB);
    assert_eq!(verify(&file).unwrap().remote_bytes, Some(data.len() as u64));
    assert!(client.fetch(&list, &file, &opts).await.unwrap().cached);
    let mut other = src;
    other.zip_member = Some(ZipMember::Indexed("f1.grb".into()));
    assert!(client.fetch(&[other], &file, &opts).await.is_err());

    let file = dir.path().join("missing");
    for (reqs, limit) in [
        (vec![TAIL], 16384 + 55),
        (vec![TAIL, ("bytes=0-55", "changed")], 16384 + 56),
    ] {
        let (src, server) = remote(data.clone(), "f0.grb", reqs);
        let options = Download {
            max_bytes: Some(limit),
            ..Default::default()
        };
        assert!(client.fetch(&[src], &file, &options).await.is_err());
        server.join().unwrap();
        assert!(!file.exists());
    }
}

#[tokio::test]
async fn suffix_only_rejects_unsafe_or_corrupt_entries() {
    let dir = tempfile::tempdir().unwrap();
    let client = Client::new(1).unwrap().retries(0);
    let mut bad = stored(&[("f.grb", GRIB)]);
    bad[44] ^= 1;
    for (i, (name, zip, ok)) in [
        ("b.grb", stored(&[("a.grb", GRIB), ("b.grb", GRIB)]), true),
        ("f.grb", bad, false),
        ("f.grb", stored(&[("f.grb", GRIB), ("f.grb", GRIB)]), false),
        ("../f.grb", stored(&[("../f.grb", GRIB)]), false),
        ("f.grb", stored(&[("g.grb", GRIB)]), false),
        ("f.grb", stored(&[("f.grb", b"bad")]), false),
        ("f.grb", vec![0; 19], false),
    ]
    .into_iter()
    .enumerate()
    {
        let (src, server) = remote(zip, name, vec![TAIL]);
        let file = dir.path().join(i.to_string());
        assert_eq!(
            client
                .fetch(&[src], &file, &Download::default())
                .await
                .is_ok(),
            ok
        );
        server.join().unwrap();
        assert_eq!(file.exists(), ok);
    }
}
