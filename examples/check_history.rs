//! Verify one archive cell at the last expected time step in each manifest.
//! Limit to selected collections by passing names. No forecast files are saved.
mod support;
use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, stream};
use oxidize_nwp::{Client, om::Period};
async fn check(c: &Client, id: &str) -> Result<String> {
    let a = c.om_archive(id).await?;
    if a.metadata.is_none() {
        return Ok(format!("{id},static,,,,,,,"));
    }
    let v = support::variable(&a.variables).context("missing variable")?;
    let t = a.last_time()?;
    let data = c
        .om_history(
            &a,
            v,
            support::sample(id),
            Period { start: t, end: t },
            1_048_576,
        )
        .await?;
    ensure!(
        data.values.len() == 1 && data.times == [t],
        "incorrect time or shape"
    );
    let segment = &data.segments[0];
    let transfer = &segment.transfer;
    Ok(format!(
        "{id},read,{v},{},{},{},{},{},{}",
        t.to_rfc3339(),
        segment.row,
        segment.column,
        data.values[0].is_some(),
        transfer.total_bytes(),
        transfer.object_bytes
    ))
}
#[tokio::main]
async fn main() -> Result<()> {
    let client = Client::new(3)?.retries(1);
    let mut names = client.om_archives().await?;
    let filter: Vec<_> = std::env::args().skip(1).collect();
    for id in &filter {
        ensure!(names.contains(id), "unknown archive {id}");
    }
    names.retain(|s| filter.is_empty() || filter.contains(s));
    let mut jobs = stream::iter(names.iter())
        .map(|name| {
            let client = &client;
            async move { (name, check(client, name).await) }
        })
        .buffered(3);
    let mut errors = 0;
    println!("collection,status,variable,valid_time,row,column,finite,payload_bytes,object_bytes");
    while let Some((id, result)) = jobs.next().await {
        match result {
            Ok(line) => println!("{line}"),
            Err(e) => {
                errors += 1;
                eprintln!("{id}: {e:#}");
                println!("{id},failed,,,,,,,");
            }
        }
    }
    eprintln!("{errors} errors in {} directories", names.len());
    ensure!(
        !names.is_empty() && errors == 0,
        "some archive checks failed"
    );
    Ok(())
}
