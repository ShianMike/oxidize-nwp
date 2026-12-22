//! Expand forecast requests before any output is opened. Keep the exact
//! run/member/lead mapping even when several requests share one object.
use super::{Target, default_output, parse_hours, parse_time};
use anyhow::{Context, Result, ensure};
use chrono::{DateTime, Duration, Utc};
use oxidize_nwp::{Client, Query, Source, model};
use serde::Serialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
};

const MAX_REQUESTS: usize = 4096;

#[derive(Clone, Debug, Serialize)]
pub(super) struct Request {
    run: String,
    hour: u16,
    member: String,
    valid_time: DateTime<Utc>,
}

pub(super) struct BatchFile {
    pub hours: Vec<u16>,
    pub requests: Vec<Request>,
    pub sources: Vec<Source>,
    pub path: PathBuf,
}

impl BatchFile {
    pub fn label(&self) -> String {
        let first = &self.requests[0];
        let member = if first.member.is_empty() {
            String::new()
        } else {
            format!(" member {}", first.member)
        };
        let other = if self
            .requests
            .iter()
            .any(|r| r.run != first.run || r.member != first.member)
        {
            format!(" ({} requests)", self.requests.len())
        } else {
            String::new()
        };
        format!("{}{} hours {:?}{}", first.run, member, self.hours, other)
    }
}

fn runs(id: &str, product: &str, expr: &str) -> Result<Vec<DateTime<Utc>>> {
    let m = model(id)?;
    let mut result = BTreeSet::new();
    let mut examined = 0;
    for part in expr.split(',') {
        let (a, b) = part.split_once("..").unwrap_or((part, part));
        let (mut start, end) = (parse_time(a)?, parse_time(b)?);
        ensure!(start <= end, "run range must be increasing");
        for boundary in [start, end] {
            ensure!(
                m.scheduled(product, boundary),
                "invalid {} cycle {boundary}",
                m.id
            );
        }
        loop {
            if m.scheduled(product, start) {
                examined += 1;
                ensure!(examined <= MAX_REQUESTS, "too many cycles in batch");
                result.insert(start);
            }
            if start >= end {
                break;
            }
            start = start
                .checked_add_signed(Duration::minutes(m.cycle_minutes.into()))
                .context("run out of range")?;
        }
    }
    Ok(result.into_iter().collect())
}

fn members(expr: &str) -> Result<Vec<String>> {
    let mut ordered = Vec::new();
    let mut seen = BTreeSet::new();
    let mut push = |v: String| -> Result<()> {
        if seen.insert(v.clone()) {
            ensure!(ordered.len() < MAX_REQUESTS, "too many members");
            ordered.push(v);
        }
        Ok(())
    };
    for item in expr.split(',') {
        ensure!(!item.is_empty(), "empty member code");
        if item.contains("..") {
            for n in parse_hours(item).context("invalid member range")? {
                push(n.to_string())?;
            }
        } else {
            push(item.to_string())?;
        }
    }
    Ok(ordered)
}

pub(super) struct Schedule {
    runs: Vec<DateTime<Utc>>,
    members: Vec<String>,
    leads: Vec<u16>,
}
impl Schedule {
    pub fn new(
        t: &Target,
        cycles: Option<&str>,
        ensemble: Option<&str>,
        leads: Vec<u16>,
    ) -> Result<Self> {
        let runs = cycles
            .map(|s| runs(&t.model, &t.product, s))
            .transpose()?
            .unwrap_or_default();
        let members = ensemble.map(members).transpose()?.unwrap_or_default();
        let size = runs
            .len()
            .max(1)
            .checked_mul(members.len().max(1))
            .and_then(|n| n.checked_mul(leads.len()));
        ensure!(
            size.is_some_and(|n| (1..=MAX_REQUESTS).contains(&n)),
            "batch must contain 1..={MAX_REQUESTS} run, member and lead combinations"
        );
        Ok(Self {
            runs,
            members,
            leads,
        })
    }

    pub async fn plan(
        mut self,
        client: &Client,
        mut t: Target,
        directory: &Path,
        pattern: Option<&str>,
    ) -> Result<Vec<BatchFile>> {
        ensure!(t.hour.is_none(), "use --hours only for batches");
        if let Some(&run) = self.runs.first() {
            t.run = Some(run);
        }
        if let Some(member) = self.members.first() {
            t.member.clone_from(member);
        }
        t.hour = self.leads.last().copied();
        let base = t.resolve(client, pattern.is_some()).await?;
        if self.runs.is_empty() {
            self.runs.push(base.run);
        }
        if self.members.is_empty() {
            self.members.push(base.member.clone());
        }
        self.expand(&t, &base, directory, pattern)
    }

    fn expand(
        self,
        t: &Target,
        base: &Query,
        directory: &Path,
        pattern: Option<&str>,
    ) -> Result<Vec<BatchFile>> {
        let mut unique = BTreeMap::new();
        let mut files = Vec::<BatchFile>::new();
        for run in self.runs {
            for member in &self.members {
                for &hour in &self.leads {
                    let q = Query {
                        run,
                        hour,
                        member: member.clone(),
                        ..base.clone()
                    };
                    let q = match t.valid {
                        Some(valid) => q.at_valid(valid),
                        None => q.normalized(),
                    }
                    .with_context(|| {
                        format!("invalid request at {run}, member {member:?}, lead {hour}")
                    })?;
                    let sources = t.sources(&q).with_context(|| {
                        format!(
                            "cannot resolve {}, member {member:?}, lead {hour}",
                            q.run_id()
                        )
                    })?;
                    let key = sources[0].id();
                    let index = *unique.entry(key).or_insert(files.len());
                    if index == files.len() {
                        let path = default_output(directory, &q, &sources[0], pattern)?;
                        files.push(BatchFile {
                            hours: Vec::new(),
                            requests: Vec::new(),
                            sources,
                            path,
                        });
                    }
                    let file = &mut files[index];
                    if !file.hours.contains(&hour) {
                        file.hours.push(hour);
                    }
                    file.requests.push(Request {
                        run: q.run_id(),
                        hour,
                        member: q.member.clone(),
                        valid_time: q.valid_time()?,
                    });
                }
            }
        }
        Ok(files)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Cli, Command, DeliveryCommand};
    use clap::Parser;

    async fn plan(args: &[&str]) -> Result<Vec<BatchFile>> {
        let cli = Cli::try_parse_from(["oxinwp", "batch"].into_iter().chain(args.iter().copied()))?;
        let Command::Delivery(DeliveryCommand::Batch {
            target,
            runs,
            members,
            hours,
            directory,
            ..
        }) = cli.command
        else {
            unreachable!()
        };
        Schedule::new(
            &target,
            runs.as_deref(),
            members.as_deref(),
            parse_hours(&hours)?,
        )?
        .plan(&Client::new(1)?, target, &directory, None)
        .await
    }

    #[test]
    fn cycle_boundaries_and_member_order() {
        assert_eq!(
            runs("gefs-ncei", "b-2p50", "2020090100..2020090112")
                .unwrap()
                .len(),
            2
        );
        assert_eq!(
            runs("gefs-ncei", "a-2p50", "2020090100..2020090112")
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            runs("nmme-ccsm4", "", "2024010100..2024030100")
                .unwrap()
                .len(),
            3
        );
        assert_eq!(
            runs("nmme-cfsv2", "", "2024022800..2024030100")
                .unwrap()
                .len(),
            5
        );
        assert!(runs("eta-ncei", "early-eta_212", "2004010106").is_err());
        let cycles = runs("gfs", "", "2024022818..2024022906,2024022900").unwrap();
        assert_eq!(cycles.len(), 3);
        assert_eq!(cycles[1], parse_time("2024022900").unwrap());
        assert!(runs("gfs", "", "2025010100..2025010101").is_err());
        assert!(runs("gfs", "", "2025010200..2025010100").is_err());
        assert!(runs("gfs", "", "2019010100..2025010100").is_err());
        assert_eq!(
            members("avg,0..4:2,2,spr").unwrap(),
            ["avg", "0", "2", "4", "spr"]
        );
        assert!(members("0,,avg").is_err());
    }

    #[tokio::test]
    async fn common_valid_time_inverts_each_lead() {
        let files = plan(&["gfs", "--valid", "2025010100", "--hours", "0,6,12"])
            .await
            .unwrap();
        let requests: Vec<_> = files.iter().flat_map(|f| &f.requests).collect();
        assert_eq!(
            requests.iter().map(|r| r.run.as_str()).collect::<Vec<_>>(),
            ["2025010100", "2024123118", "2024123112"]
        );
        assert!(
            requests
                .iter()
                .all(|r| r.valid_time == parse_time("2025010100").unwrap())
        );
        assert!(
            plan(&["gfs", "--valid", "2025010100", "--hours", "0,1,6"])
                .await
                .is_err()
        );
    }

    #[tokio::test]
    async fn matrix_groups_equivalent_files_and_rejects_invalid_members() {
        let files = plan(&[
            "gefs",
            "--runs",
            "2025010100..2025010106",
            "--hours",
            "0,6",
            "--members",
            "0,c00,1..2,avg",
        ])
        .await
        .unwrap();
        assert_eq!(files.len(), 16);
        assert_eq!(files.iter().map(|f| f.requests.len()).sum::<usize>(), 20);
        assert_eq!(files[0].requests[1].member, "c00");
        assert_eq!(files[0].hours, [0]);
        assert_eq!(
            files.iter().map(|f| &f.path).collect::<BTreeSet<_>>().len(),
            files.len()
        );
        for args in [
            vec!["--members", "0,31"],
            vec!["--members", "0..1024"],
            vec!["--members", "0,2", "--member", "1"],
            vec!["--valid", "2025010100"],
            vec!["--run", "2025010100"],
        ] {
            let mut input = vec!["gefs", "--runs", "2025010100..2025010106", "--hours", "0,6"];
            input.extend(args);
            assert!(plan(&input).await.is_err());
        }
    }
}
