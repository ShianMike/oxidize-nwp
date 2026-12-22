//! Opt-in live benchmark: alternate concurrency on identical archived data,
//! verify byte equality, and measure a verified cache hit separately.
use anyhow::{Result, ensure};
use oxidize_nwp::{Client, Download, Query};
use std::time::{Duration, Instant};

fn median(samples: &mut [Duration]) -> f64 {
    samples.sort_unstable();
    let mid = samples.len() / 2;
    (samples[(samples.len() - 1) / 2].as_secs_f64() + samples[mid].as_secs_f64()) / 2.
}
#[tokio::main]
async fn main() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("fields.grib2");
    let q = Query::new("gfs", "2025-01-01T00:00:00Z".parse()?, 3);
    let sources = q.resolve()?;
    let aws = &sources[..1];
    let pattern = ":(TMP:2 m above ground|[UV]GRD:10 m above ground|HGT:500 mb|RH:700 mb|VVEL:850 mb|TMP:300 mb):";
    let opts = Download {
        pattern: Some(pattern.into()),
        overwrite: true,
        max_bytes: Some(12_000_000),
        offline: false,
    };
    let mut timings = [Vec::new(), Vec::new(), Vec::new()];
    let mut reference = None;
    let cache = Download {
        overwrite: false,
        offline: true,
        ..opts.clone()
    };
    for round in 0..6 {
        for i in [round % 2, 1 - round % 2] {
            // A new client for each sample gives both modes a cold index cache.
            let client = Client::new([1, 4][i])?;
            let start = Instant::now();
            let saved = client.fetch(aws, &path, &opts).await?;
            let elapsed = start.elapsed();
            let r = &saved.receipt;
            let plan = r.plan.as_ref().unwrap();
            ensure!(
                r.blake3 == *reference.get_or_insert_with(|| r.blake3.clone()),
                "different data"
            );
            println!(
                "round {round}, jobs {}, {} fields in {} requests, {} of {} bytes, {:.3}s",
                [1, 4][i],
                plan.matches,
                plan.ranges.len(),
                r.bytes,
                r.remote_bytes.unwrap_or(0),
                elapsed.as_secs_f64()
            );
            let start = Instant::now();
            ensure!(client.fetch(aws, &path, &cache).await?.cached);
            if round > 0 {
                timings[i].push(elapsed);
                timings[2].push(start.elapsed());
            }
        }
    }
    let [serial, parallel, cache] = timings.map(|mut values| median(&mut values));
    println!(
        "Medians after warmup: serial {serial:.3}s, parallel {parallel:.3}s, ratio {:.2}x, verified cache {:.2}ms",
        serial / parallel,
        cache * 1000.
    );
    println!("BLAKE3 {}", reference.unwrap());
    Ok(())
}
