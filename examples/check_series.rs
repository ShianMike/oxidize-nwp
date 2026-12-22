//! Read one grid cell per live collection, preferring variable files. Use
//! --all-layouts to read both layouts. Pass collection IDs to filter.
mod support;
use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, stream};
use oxidize_nwp::{
    Client,
    om::{Layout, Read},
};
use std::collections::BTreeMap;
use std::time::Duration;

async fn check(client: &Client, id: &str, layout: Layout) -> Result<String> {
    let r = client.om_run(id, layout, None).await?;
    let vars = &r.metadata.variables;
    let var = support::variable(vars).context("no variable")?;
    let src = match layout {
        Layout::Variable => r.variable(var)?,
        Layout::Spatial => {
            r.valid_time(&r.metadata.valid_times[r.metadata.valid_times.len() / 2])?
        }
    };
    let mut q = Read::new(support::sample(id));
    q.variable = Some(var.into());
    let data = match client.om_read(&src, &q, 1024 * 1024).await {
        Err(e) if e.to_string().contains("provide a zero-based member") => {
            q.member = Some(0);
            client.om_read(&src, &q, 1024 * 1024).await?
        }
        v => v?,
    };
    ensure!(
        data.reference_time == r.metadata.reference_time,
        "wrong reference time"
    );
    ensure!(
        !data.values.is_empty() && data.values.len() == data.times.len(),
        "invalid result shape"
    );
    ensure!(
        data.times.iter().all(|t| r
            .metadata
            .valid_times
            .contains(&t.format("%Y-%m-%dT%H:%MZ").to_string())),
        "unexpected times"
    );
    let transfer = data.transfer.unwrap();
    Ok(format!(
        "{layout:?},{id},{},{var},{},{},{},{},{},{},{},{}",
        data.reference_time.to_rfc3339(),
        data.member.map(|v| v.to_string()).unwrap_or_default(),
        data.row,
        data.column,
        data.times.len(),
        data.values.iter().flatten().count(),
        transfer.total_requests(),
        transfer.total_bytes(),
        transfer.object_bytes
    ))
}

#[tokio::main]
async fn main() -> Result<()> {
    let client = Client::new(3)?.retries(1);
    let mut ids = BTreeMap::new();
    let mut filter: Vec<_> = std::env::args().skip(1).collect();
    let all = filter.iter().any(|id| id == "--all-layouts");
    filter.retain(|id| id != "--all-layouts");
    for layout in [Layout::Spatial, Layout::Variable] {
        for id in client.om_models(layout).await? {
            ids.insert((id, all && layout == Layout::Spatial), layout);
        }
    }
    for id in &filter {
        ensure!(
            ids.keys().any(|(key, _)| key == id),
            "unknown collection {id}"
        );
    }
    ids.retain(|(id, _), _| filter.is_empty() || filter.contains(id));
    let mut jobs = stream::iter(ids.iter())
        .map(|((id, _), &layout)| {
            let client = &client;
            async move {
                let result = check(client, id, layout).await;
                tokio::time::sleep(Duration::from_millis(200)).await;
                (id, layout, result)
            }
        })
        .buffered(3);
    let mut passed = 0;
    println!(
        "layout,collection,reference_time,variable,member,row,column,steps,finite_values,requests,payload_bytes,object_bytes"
    );
    while let Some((id, layout, result)) = jobs.next().await {
        match result {
            Ok(row) => {
                passed += 1;
                println!("{row}");
            }
            Err(e) => eprintln!("{id} ({layout:?}) failed {e:#}"),
        }
    }
    eprintln!("{passed}/{} collection reads succeeded", ids.len());
    ensure!(passed > 0 && passed == ids.len(), "some reads failed");
    Ok(())
}
