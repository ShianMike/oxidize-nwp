//! Sample every GeoSphere time series at two Austrian cities without storing model files.
//! Pass dataset IDs to check only a subset. Write CSV to stdout.
use anyhow::{Context, Result, ensure};
use futures_util::{StreamExt, stream};
use oxidize_nwp::{
    Client, Location,
    geosphere::{Dataset, Mode, Query},
};

async fn check(client: &Client, d: &Dataset) -> Result<String> {
    let product = client.geosphere_metadata(d).await?;
    let m = &product.metadata;
    let variable = ["2t", "2t_p50", "t2m", "T2M", "o3surf", "RR"]
        .iter()
        .find_map(|&v| m.parameters.iter().find(|p| p.name == v))
        .or_else(|| m.parameters.first())
        .context("no variables")?
        .name
        .clone();
    let time = match d.mode {
        Mode::Forecast => None,
        Mode::Historical => {
            let date = "2022-01-01T00:00:00Z".parse()?;
            let start = m.start_time.context("missing archive start")?;
            let end = m.end_time.context("missing archive end")?;
            Some(
                if (start..=end).contains(&date) && m.frequency != "QS-DEC" {
                    date
                } else {
                    start
                },
            )
        }
    };
    let values = client
        .geosphere(
            &product,
            &Query {
                locations: vec![
                    Location {
                        id: "Vienna".into(),
                        latitude: 48.208,
                        longitude: 16.374,
                    },
                    Location {
                        id: "Salzburg".into(),
                        latitude: 47.8,
                        longitude: 13.04,
                    },
                ],
                variables: vec![variable.clone()],
                start: time,
                end: time,
                ..Default::default()
            },
        )
        .await?;
    let counts: Vec<_> = values
        .points
        .iter()
        .map(|p| p.parameters[&variable].data.iter().flatten().count())
        .collect();
    ensure!(
        counts.iter().all(|n| *n > 0),
        "no finite data at one or more locations"
    );
    Ok(format!(
        "{},{},{},{},{},{},{},{},{},{}",
        d.id,
        d.mode.name(),
        variable,
        values
            .reference_time
            .map(|t| t.to_rfc3339())
            .unwrap_or_default(),
        values.timestamps[0].to_rfc3339(),
        values.timestamps.last().unwrap().to_rfc3339(),
        values.timestamps.len(),
        counts[0],
        counts[1],
        values.bytes
    ))
}
#[tokio::main]
async fn main() -> Result<()> {
    let c = Client::new(2)?.retries(1);
    let mut all = c.geosphere_datasets().await?;
    let filter: Vec<String> = std::env::args().skip(1).collect();
    for f in &filter {
        ensure!(all.iter().any(|d| d.id == *f), "unknown dataset {f}");
    }
    all.retain(|d| filter.is_empty() || filter.contains(&d.id));
    let mut jobs = stream::iter(&all).map(|d| check(&c, d)).buffered(2);
    let mut errors = 0;
    println!(
        "id,mode,variable,reference_time,first_valid,last_valid,times,finite_vienna,finite_salzburg,data_bytes"
    );
    for d in &all {
        match jobs.next().await.context("missing response")? {
            Ok(row) => println!("{row}"),
            Err(e) => {
                errors += 1;
                eprintln!("{}  {e:#}", d.id);
            }
        }
    }
    eprintln!("{errors} errors across {} datasets", all.len());
    ensure!(errors == 0, "GeoSphere checks failed");
    Ok(())
}
