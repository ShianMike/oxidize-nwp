use super::{default_output, json_out, print_saved};
use crate::args::Target;
use anyhow::{Result, ensure};
use chrono::Utc;
use oxidize_nwp::{Client, Download, model};
use serde_json::json;
use std::{
    io::{self, Write},
    path::PathBuf,
    time::Duration,
};

pub async fn monitor(
    client: Client,
    mut t: Target,
    all: bool,
    expect: Vec<String>,
    max_age: Option<u32>,
    json: bool,
) -> Result<()> {
    let m = model(&t.model)?;
    let products = if all {
        m.products.iter().map(|p| p.to_string()).collect()
    } else {
        vec![t.query()?.product]
    };
    let mut reports = vec![];
    let mut failed = 0;
    for product in products {
        t.product = if product.is_empty() {
            m.products[0].to_string()
        } else {
            product
        };
        let check = async {
            let q = t.query()?;
            let (q, available) = if t.dated() {
                let q = q.normalized()?;
                let sources = t.sources(&q)?;
                (q, client.probe_mirrors(&sources, !expect.is_empty()).await?)
            } else {
                client
                    .latest(
                        &q,
                        q.run,
                        t.attempts,
                        t.source.as_deref(),
                        !expect.is_empty(),
                    )
                    .await?
            };
            if let Some(limit) = max_age {
                ensure!(
                    Utc::now() - q.run <= chrono::Duration::hours(limit.into()),
                    "stale cycle {}, older than {limit} h",
                    q.run
                );
            }
            let data = client.compatibility(&available, &expect).await?;
            Ok::<_, anyhow::Error>((q.run, data))
        }
        .await;
        let report = match check {
            Ok((run, data)) => {
                if !json {
                    writeln!(
                        io::stdout(),
                        "OK    {} {}  {}  {}  {} fields",
                        m.id,
                        t.product,
                        run,
                        data.source,
                        data.fields.map_or("-".into(), |n| n.to_string())
                    )?;
                }
                json!({"model":m.id,"product":t.product,"ok":true,"run":run,"check":data})
            }
            Err(error) => {
                failed += 1;
                if !json {
                    writeln!(io::stdout(), "FAIL  {} {}  {error:#}", m.id, t.product)?;
                }
                json!({"model":m.id,"product":t.product,"ok":false,"error":format!("{error:#}")})
            }
        };
        reports.push(report);
    }
    if json {
        json_out(&reports)?;
    }
    ensure!(failed == 0, "{failed} compatibility checks failed");
    Ok(())
}

pub struct Watch {
    pub target: Target,
    pub directory: PathBuf,
    pub pattern: Option<String>,
    pub interval: u64,
    pub polls: u32,
    pub max_bytes: u64,
    pub max_total: u64,
}

impl Watch {
    pub async fn run(self, client: Client, json: bool) -> Result<()> {
        let t = &self.target;
        ensure!(
            !t.dated() && !model(&t.model)?.archive,
            "watch needs a live model without --run"
        );
        ensure!(
            (1..=96).contains(&t.attempts),
            "attempts must be between 1 and 96"
        );
        let base = t.query()?;
        let client = client.with_download_budget(self.max_total);
        let options = Download {
            pattern: self.pattern.clone(),
            max_bytes: Some(self.max_bytes),
            ..Default::default()
        };
        options.validate()?;
        let m = model(&base.model)?;
        let mut trial = base.clone();
        trial.run = base
            .run
            .date_naive()
            .and_hms_opt(*m.cycles.first().unwrap_or(&0), 0, 0)
            .unwrap()
            .and_utc();
        trial.normalized()?;
        if let Ok(sources) = trial.resolve() {
            ensure!(
                sources
                    .iter()
                    .any(|s| t.source.as_ref().is_none_or(|name| name == &s.name)
                        && (s.index.is_some() || options.pattern.is_none())),
                "no suitable mirror or inventory for this product"
            );
        }
        let mut last = None;
        let mut remaining = self.max_total;
        let mut failed = 0u64;
        let mut poll = 0u64;
        loop {
            poll += 1;
            let check = async {
                let (q, _) = client
                    .latest(
                        &base,
                        Utc::now(),
                        t.attempts,
                        t.source.as_deref(),
                        options.pattern.is_some(),
                    )
                    .await?;
                if last.is_some_and(|run| q.run <= run) {
                    return Ok::<_, anyhow::Error>(None);
                }
                let sources = t.sources(&q)?;
                let path =
                    default_output(&self.directory, &q, &sources[0], options.pattern.as_deref())?;
                let saved = client.fetch(&sources, path, &options).await?;
                if !saved.cached {
                    remaining -= saved.receipt.bytes;
                }
                last = Some(q.run);
                Ok(Some(saved))
            }
            .await;
            match check {
                Ok(Some(s)) if json => {
                    json_out(&json!({"poll":poll,"run":last,"remaining_bytes":remaining,"file":s}))?
                }
                Ok(Some(s)) => print_saved(&s)?,
                Ok(None) if json => json_out(&json!({"poll":poll,"run":last,"unchanged":true}))?,
                Ok(None) => eprintln!("Cycle unchanged"),
                Err(error) => {
                    failed += 1;
                    if json {
                        json_out(&json!({"poll":poll,"error":format!("{error:#}")}))?;
                    }
                    eprintln!("Poll {poll} failed - {error:#}");
                }
            }
            if remaining == 0 || poll == u64::from(self.polls) {
                break;
            }
            tokio::time::sleep(Duration::from_secs(self.interval)).await;
        }
        ensure!(failed == 0, "{failed} polls failed");
        Ok(())
    }
}
