//! Opt-in smoke test for live metadata and one object per layout and collection.
use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, stream};
use oxidize_nwp::{Client, om::Layout};
use std::time::Duration;

async fn check(client: &Client, layout: Layout, model: &str) -> Result<String> {
    let run = client.om_run(model, layout, None).await?;
    let m = &run.metadata;
    let source = match layout {
        Layout::Variable => run.variable(m.variables.first().context("no variables")?)?,
        Layout::Spatial => run.valid_time(m.valid_times.first().context("no valid times")?)?,
    };
    client.probe(&source).await?;
    Ok(format!(
        "{}  {} variables  {} steps",
        m.reference_time,
        m.variables.len(),
        m.valid_times.len()
    ))
}

#[tokio::main]
async fn main() -> Result<()> {
    let client = Client::new(3)?.retries(1);
    let mut total = 0;
    let mut passed = 0;
    for layout in [Layout::Variable, Layout::Spatial] {
        let names = client.om_models(layout).await?;
        let shared = &client;
        let mut stream = stream::iter(&names)
            .map(|name| async move {
                let result = check(shared, layout, name).await;
                tokio::time::sleep(Duration::from_millis(250)).await;
                (name, result)
            })
            .buffer_unordered(3);
        while let Some((id, r)) = stream.next().await {
            total += 1;
            match r {
                Ok(summary) => {
                    passed += 1;
                    println!("{layout:?} {id} OK {summary}");
                }
                Err(e) => println!("{layout:?} {id} failed {e:#}"),
            }
        }
    }
    println!("{passed}/{total} probes succeeded");
    ensure!(total > 0 && total == passed, "some collections failed");
    Ok(())
}
