//! Real loopback HTTP. No credentials, fixtures or network outside localhost.
use oxidize_nwp::{Client, Download, Source, receipt_path, verify};
use std::{
    fs,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::Duration,
};
use tiny_http::{Header, Request, Response, Server};

#[tokio::test]
async fn known_run_recovers_while_preferred_mirror_is_stalled() {
    let server = Server::http("127.0.0.1:0").unwrap();
    let root = format!("http://{}", server.server_addr());
    let sources = [
        Source::new("unindexed", format!("{root}/skip")),
        Source::new("stalled", format!("{root}/slow")).idx(),
        Source::new("working", format!("{root}/fast")).idx(),
    ];
    let responder = std::thread::spawn(move || {
        let recv = || {
            server
                .recv_timeout(Duration::from_secs(5))
                .unwrap()
                .expect("missing probe")
        };
        let slow = recv();
        assert_eq!(slow.url(), "/slow");
        let fast = recv();
        assert_eq!(fast.url(), "/fast");
        fast.respond(
            Response::from_data(b"GRIB\0\0\0\x02\0\0\0\0\0\0\0\x18")
                .with_status_code(206)
                .with_header(Header::from_bytes("Content-Range", "bytes 0-15/24").unwrap()),
        )
        .unwrap();
        let idx = recv();
        assert_eq!(idx.url(), "/fast.idx");
        idx.respond(Response::from_string("1:0:d=2025010100:TMP:surface:"))
            .unwrap();
        drop(slow);
    });
    let client = Client::new(2).unwrap().retries(0);
    let a = client.probe_mirrors(&sources, true).await.unwrap();
    assert_eq!(a.source.name, "working");
    responder.join().unwrap();
    assert!(client.probe_mirrors(&sources[..1], true).await.is_err());
}

#[tokio::test]
async fn probe_reports_all_mirror_errors_without_private_urls() {
    let (one, a) = serve(1, |r| r.respond(Response::empty(503)).unwrap());
    let (two, b) = serve(1, |r| r.respond(Response::empty(404)).unwrap());
    let sources = [
        Source::new("primary", format!("{}?secret=hide", one.url)),
        Source::new("backup", two.url),
    ];
    let err = Client::new(2)
        .unwrap()
        .retries(0)
        .probe_mirrors(&sources, false)
        .await
        .unwrap_err()
        .to_string();
    a.join().unwrap();
    b.join().unwrap();
    assert!(err.contains("primary - HTTP 503") && err.contains("backup - HTTP 404"));
    assert!(!err.contains("secret"));
}

fn serve(
    n: usize,
    handle: impl Fn(Request) + Send + Sync + 'static,
) -> (Source, thread::JoinHandle<()>) {
    let server = Server::http("127.0.0.1:0").unwrap();
    let src = Source::new("mock", format!("http://{}/data", server.server_addr())).idx();
    let task = thread::spawn(move || {
        let handle = Arc::new(handle);
        let mut jobs = vec![];
        for _ in 0..n {
            let req = server
                .recv_timeout(Duration::from_secs(6))
                .unwrap()
                .expect("missing request");
            let h = handle.clone();
            jobs.push(thread::spawn(move || h(req)));
        }
        for job in jobs {
            job.join().unwrap();
        }
    });
    (src, task)
}

const INDEX: &str =
    "1:0:d=2025010100:T:2 m:\n2:24:d=2025010100:V:2 m:\n3:48:d=2025010100:T:10 m:\n";

fn grib(i: u8) -> Vec<u8> {
    let mut b = b"GRIB\0\0\0\x02".to_vec();
    b.extend_from_slice(&24u64.to_be_bytes());
    b.extend_from_slice(&[i; 4]);
    b.extend_from_slice(b"7777");
    b
}
fn range(req: &Request) -> &str {
    req.headers()
        .iter()
        .find(|h| h.field.equiv("Range"))
        .unwrap()
        .value
        .as_str()
}
fn part(req: Request, span: &str, body: Vec<u8>, etag: &str) {
    let r = Response::from_data(body)
        .with_status_code(206)
        .with_header(Header::from_bytes("Content-Range", format!("bytes {span}/72")).unwrap())
        .with_header(Header::from_bytes("ETag", etag).unwrap());
    let _ = req.respond(r);
}
fn selected() -> Download {
    Download {
        pattern: Some(":T:".into()),
        ..Default::default()
    }
}

fn aifs_index() -> String {
    ["em", "ep", "es"]
        .iter()
        .map(|ty| {
            serde_json::json!({"model":"aifs-ens","stream":"enfo","date":"20261218",
            "time":"0000","type":ty,"param":"2t","_offset":0,"_length":24})
            .to_string()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[tokio::test]
async fn confirms_each_aifs_section_against_the_same_object() {
    for fail in [false, true] {
        let (mut src, task) = serve(4, move |req| {
            if req.url().ends_with(".idx") {
                req.respond(Response::from_string(aifs_index())).unwrap();
            } else {
                let span = range(&req).strip_prefix("bytes=").unwrap().to_owned();
                assert!(matches!(span.as_str(), "0-15" | "24-39" | "48-63"));
                let mut header = grib(1)[..16].to_vec();
                if fail && span == "48-63" {
                    header[15] = 23;
                }
                part(req, &span, header, "stable");
            }
        });
        src.url
            .push_str("/aifs-ens/0p25/enfo/xx-240h-enfo-ep.grib2");
        let result = Client::new(3).unwrap().inventory(&[src]).await;
        task.join().unwrap();
        if fail {
            assert!(result.unwrap_err().to_string().contains("byte 48"));
        } else {
            let inv = result.unwrap().1;
            assert_eq!(
                inv.plan("type=ep:").unwrap().ranges[0].header(),
                "bytes=24-47"
            );
            assert_eq!(
                inv.plan("type=es:").unwrap().ranges[0].header(),
                "bytes=48-71"
            );
        }
    }
}

#[tokio::test]
async fn budget_is_shared_by_parallel_files_but_cached_files_are_free() {
    let (src, server) = serve(2, |req| {
        let _ = req.respond(Response::from_data(grib(1)));
    });
    let dir = tempfile::tempdir().unwrap();
    let a = dir.path().join("a");
    let b = dir.path().join("b");
    let c = Client::new(2).unwrap().with_download_budget(24);
    let other = c.clone();
    let sources = [src];
    let opts = Download::default();
    let (one, two) = tokio::join!(
        c.fetch(&sources, &a, &opts),
        other.fetch(&sources, &b, &opts)
    );
    server.join().unwrap();
    let (saved, err) = if one.is_ok() { (one, two) } else { (two, one) };
    assert!(
        err.unwrap_err()
            .to_string()
            .contains("shared download limit")
    );
    let file = saved.unwrap().path;
    assert_ne!(a.exists(), b.exists());
    assert!(c.fetch(&sources, file, &opts).await.unwrap().cached);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
}

#[tokio::test]
async fn invalid_mirror_releases_reservation_before_retry() {
    let (bad, first) = serve(1, |req| {
        req.respond(Response::from_data(vec![0; 24])).unwrap();
    });
    let (good, second) = serve(1, |req| {
        req.respond(Response::from_data(grib(2))).unwrap();
    });
    let dir = tempfile::tempdir().unwrap();
    let c = Client::new(1).unwrap().with_download_budget(24);
    let r = c
        .fetch(
            &[bad, good],
            dir.path().join("fields"),
            &Download::default(),
        )
        .await
        .unwrap();
    first.join().unwrap();
    second.join().unwrap();
    assert_eq!(r.receipt.bytes, 24);
}

#[tokio::test]
async fn parallel_ranges_are_ordered_and_cache_is_verified() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("fields");
    let (tx, rx) = std::sync::mpsc::channel();
    let rx = std::sync::Mutex::new(rx);
    let (src, worker) = serve(3, move |req| {
        if req.url() == "/data.idx" {
            req.respond(Response::from_string(INDEX)).unwrap();
            return;
        }
        match range(&req) {
            "bytes=0-23" => {
                rx.lock()
                    .unwrap()
                    .recv_timeout(Duration::from_secs(3))
                    .expect("expected concurrent requests");
                part(req, "0-23", grib(1), "v1");
            }
            "bytes=48-" => {
                part(req, "48-71", grib(3), "v1");
                tx.send(()).unwrap();
            }
            _ => panic!("unexpected range"),
        }
    });
    let c = Client::new(2).unwrap();
    let list = [src];
    // Only one request for the inventory across discovery and retrieval.
    assert_eq!(c.inventory(&list).await.unwrap().1.fields.len(), 3);
    let saved = c.fetch(&list, &out, &selected()).await.unwrap();
    worker.join().unwrap();
    assert!(!saved.cached);
    assert_eq!(saved.receipt.remote_bytes, Some(72));
    assert_eq!(fs::read(&out).unwrap(), [grib(1), grib(3)].concat());
    assert_eq!(verify(&out).unwrap().bytes, 48);
    assert!(
        c.fetch(
            &list,
            &out,
            &Download {
                offline: true,
                ..selected()
            }
        )
        .await
        .unwrap()
        .cached
    );
    assert!(c.fetch(&list, &out, &Download::default()).await.is_err());
    fs::write(&out, [grib(2), grib(3)].concat()).unwrap();
    assert!(verify(&out).is_err());
    assert!(c.fetch(&list, &out, &selected()).await.is_err());
}

#[tokio::test]
async fn refuses_to_publish_over_an_invalid_receipt_path() {
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("existing");
    fs::write(&out, b"existing").unwrap();
    fs::create_dir(receipt_path(&out)).unwrap();
    let error = Client::new(1)
        .unwrap()
        .fetch(
            &[Source::new("unused", "invalid")],
            &out,
            &Download {
                overwrite: true,
                ..Default::default()
            },
        )
        .await
        .unwrap_err();
    assert!(error.to_string().contains("cannot replace"));
    assert_eq!(fs::read(&out).unwrap(), b"existing");
}

#[tokio::test]
async fn rejects_ignored_malformed_short_or_corrupt_ranges_without_publishing() {
    for mode in 0..4 {
        let (src, worker) = serve(2, move |req| {
            if req.url().ends_with(".idx") {
                req.respond(Response::from_string(INDEX)).unwrap();
                return;
            }
            assert_eq!(range(&req), "bytes=24-47");
            match mode {
                0 => req.respond(Response::from_data(grib(2))).unwrap(),
                1 => part(req, "0-23", grib(1), "v1"),
                2 => part(req, "24-47", vec![0; 12], "v1"),
                _ => part(req, "24-47", vec![0; 24], "v1"),
            }
        });
        let dir = tempfile::tempdir().unwrap();
        let output = dir.path().join("data");
        let opts = Download {
            pattern: Some(":V:".into()),
            ..Default::default()
        };
        assert!(
            Client::new(1)
                .unwrap()
                .fetch(&[src], &output, &opts)
                .await
                .is_err()
        );
        worker.join().unwrap();
        assert!(!receipt_path(&output).exists());
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}

#[tokio::test]
async fn rejects_changed_object_and_preserves_original() {
    let (src, worker) = serve(3, |req| {
        if req.url().ends_with(".idx") {
            req.respond(Response::from_string(INDEX)).unwrap();
            return;
        }
        if range(&req) == "bytes=0-23" {
            part(req, "0-23", grib(1), "first");
        } else {
            part(req, "48-71", grib(3), "second");
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let out = dir.path().join("original");
    fs::write(&out, b"original").unwrap();
    let opts = Download {
        overwrite: true,
        ..selected()
    };
    let err = Client::new(2)
        .unwrap()
        .fetch(&[src], &out, &opts)
        .await
        .unwrap_err();
    assert!(err.to_string().contains("object changed"));
    worker.join().unwrap();
    assert_eq!(fs::read(&out).unwrap(), b"original");
}

#[tokio::test]
async fn mirror_replans_its_own_offsets() {
    let (bad, t1) = serve(2, |req| {
        if req.url().ends_with(".idx") {
            req.respond(Response::from_string(INDEX)).unwrap();
        } else {
            assert_eq!(range(&req), "bytes=24-47");
            req.respond(Response::empty(404)).unwrap();
        }
    });
    let (good, t2) = serve(2, |req| {
        if req.url().ends_with(".idx") {
            req.respond(Response::from_string("1:0:d=x:V:lev:\n2:24:d=x:T:lev:"))
                .unwrap();
        } else {
            assert_eq!(range(&req), "bytes=0-23");
            part(req, "0-23", grib(2), "v2");
        }
    });
    let dir = tempfile::tempdir().unwrap();
    let opts = Download {
        pattern: Some(":V:".into()),
        ..Default::default()
    };
    let saved = Client::new(2)
        .unwrap()
        .fetch(&[bad, good.clone()], dir.path().join("data"), &opts)
        .await
        .unwrap();
    assert_eq!(saved.receipt.source, good);
    t1.join().unwrap();
    t2.join().unwrap();
}

#[tokio::test]
async fn transient_failure_retries_and_limit_is_enforced() {
    let count = AtomicUsize::new(0);
    let (mut src, t) = serve(2, move |req| {
        if count.fetch_add(1, Ordering::Relaxed) == 0 {
            req.respond(Response::empty(503)).unwrap();
        } else {
            req.respond(Response::from_data(grib(8))).unwrap();
        }
    });
    src.url.push_str("?access=private");
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("data");
    let c = Client::new(1).unwrap().retries(1);
    let saved = c.fetch(&[src], &path, &Download::default()).await.unwrap();
    assert!(
        !serde_json::to_string(&saved.receipt)
            .unwrap()
            .contains("private")
    );
    t.join().unwrap();

    let (src, t) = serve(1, |req| req.respond(Response::from_data(grib(1))).unwrap());
    let opts = Download {
        max_bytes: Some(23),
        ..Default::default()
    };
    assert!(
        c.fetch(&[src], dir.path().join("limited"), &opts)
            .await
            .is_err()
    );
    t.join().unwrap();
}
