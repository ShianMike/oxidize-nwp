use crate::{args::parse_time, json_out};
use anyhow::{Result, bail};
use chrono::{DateTime, Utc};
use oxidize_nwp::{
    Client, Location,
    geosphere::{Mode, Query},
};
use std::{
    io::{self, Write},
    path::PathBuf,
};

#[derive(clap::Args)]
pub struct Args {
    /// Omit to list datasets. Supply only the ID to see variables and available runs.
    dataset: Option<String>,
    /// Case-sensitive provider codes, e.g. 2t,10u,10v
    #[arg(short, long, requires = "dataset", value_delimiter = ',')]
    variable: Vec<String>,
    #[arg(long,requires_all=["variable","lon"],allow_hyphen_values=true)]
    lat: Option<f64>,
    #[arg(long,requires_all=["variable","lat"],allow_hyphen_values=true)]
    lon: Option<f64>,
    /// JSON file of sites with id, latitude and longitude
    #[arg(long,requires="variable",conflicts_with_all=["lat","lon"])]
    points: Option<PathBuf>,
    /// Exact forecast run in UTC, YYYYMMDDHH or RFC 3339
    #[arg(short,long,value_parser=parse_time,requires="variable",conflicts_with="offset")]
    run: Option<DateTime<Utc>>,
    /// Previous forecast cycle, 0 for latest and 1 for previous
    #[arg(long, requires = "variable")]
    offset: Option<usize>,
    /// First valid time in UTC, required for archives
    #[arg(long,value_parser=parse_time,requires="variable")]
    start: Option<DateTime<Utc>>,
    /// Last valid time in UTC, required for archives
    #[arg(long,value_parser=parse_time,requires="variable")]
    end: Option<DateTime<Utc>>,
    /// Limit the data response, defaults to 4194304
    #[arg(long, requires = "variable")]
    max_bytes: Option<usize>,
}

pub async fn execute(client: Client, args: Args, json: bool) -> Result<()> {
    let mut out = io::stdout();
    let Some(id) = args.dataset else {
        let listings = client.geosphere_datasets().await?;
        if json {
            return json_out(&listings);
        }
        for d in listings {
            writeln!(out, "{:<12} {}", d.mode.name(), d.id)?;
        }
        return Ok(());
    };
    let product = client.geosphere_product(&id).await?;
    let m = &product.metadata;
    if args.variable.is_empty() {
        if json {
            return json_out(&product);
        }
        writeln!(
            out,
            "{}  {}  {}  {}",
            product.id,
            m.title,
            m.mode.name(),
            m.frequency
        )?;
        writeln!(
            out,
            "Bounds S W N E  {:?}    spacing {:?} {}",
            m.bbox_outer, m.spatial_resolution, m.spatial_resolution_unit
        )?;
        if m.mode == Mode::Forecast {
            for (i, run) in m.available_forecast_reftimes.iter().enumerate() {
                writeln!(out, "--offset {i}    {run}")?;
            }
        } else if let (Some(a), Some(b)) = (m.start_time, m.end_time) {
            writeln!(out, "{a} to {b}")?;
        }
        for v in &m.parameters {
            writeln!(
                out,
                "{:<24} {:<16} {}",
                v.name,
                v.unit.as_deref().unwrap_or("-"),
                v.long_name
            )?;
        }
        return Ok(());
    }
    let locations = match (args.lat, args.lon, args.points) {
        (Some(latitude), Some(longitude), None) => vec![Location {
            id: "point".into(),
            latitude,
            longitude,
        }],
        (None, None, Some(path)) => {
            serde_json::from_reader(io::BufReader::new(std::fs::File::open(path)?))?
        }
        _ => bail!("supply --lat and --lon, or --points"),
    };
    let q = Query {
        locations,
        variables: args.variable,
        run: args.run,
        offset: args.offset,
        start: args.start,
        end: args.end,
        max_bytes: args.max_bytes,
    };
    let report = client.geosphere(&product, &q).await?;
    if json {
        return json_out(&report);
    }
    writeln!(
        out,
        "{}  {}  {} data bytes",
        product.id,
        m.mode.name(),
        report.bytes
    )?;
    if let Some(run) = report.reference_time {
        writeln!(out, "Forecast issued {run}")?;
        if report.timestamps.last().is_some_and(|t| *t < Utc::now()) {
            writeln!(out, "All returned valid times are in the past.")?;
        }
    }
    for p in report.points {
        writeln!(out, "{}  grid {:.6}, {:.6}", p.id, p.latitude, p.longitude)?;
        write!(out, "{:<24}", "Valid time")?;
        for v in &q.variables {
            write!(
                out,
                "  {v} [{}]",
                p.parameters[v].unit.as_deref().unwrap_or("-")
            )?;
        }
        writeln!(out)?;
        for (i, t) in report.timestamps.iter().enumerate() {
            write!(out, "{t}")?;
            for v in &q.variables {
                match p.parameters[v].data[i] {
                    Some(x) => write!(out, "  {x}")?,
                    None => write!(out, "  -")?,
                }
            }
            writeln!(out)?;
        }
    }
    Ok(())
}
