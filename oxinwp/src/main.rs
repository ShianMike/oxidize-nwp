#![forbid(unsafe_code)]
mod args;
mod austria;
mod batch;
mod operations;
mod preview;
mod service;

use anyhow::{Context, Result, ensure};
use args::*;
use clap::Parser;
use futures_util::{StreamExt, TryStreamExt, stream};
use oxidize_nwp::{
    Client, Download, Format, Query, Saved, Source, grid, model, models, netcdf,
    om::{self, Layout},
    point::{PointQuery, Service},
    unpack, verify,
};
use serde::Serialize;
use serde_json::json;
use std::{
    io::{self, Write},
    path::{Path, PathBuf},
};

macro_rules! line {
    ($($t:tt)*) => {writeln!(io::stdout().lock(),$($t)*)?};
}
fn json_out(data: &impl Serialize) -> Result<()> {
    line!("{}", serde_json::to_string(data)?);
    Ok(())
}

#[derive(Serialize)]
struct GribFields<'a, T> {
    transfer: &'a grid::Transfer,
    fields: Vec<T>,
}

fn print_fields(fields: Vec<grid::Metadata>) -> Result<()> {
    for m in fields {
        line!(
            "{:>4}  {:<12} {:<13} {:<20} {}x{}  {}  {}",
            m.field,
            m.variable,
            level(&m),
            m.grid,
            m.width,
            m.height,
            m.valid_time.as_deref().unwrap_or("-"),
            if m.probability.is_some() {
                format!("Probability (%) of {}", m.description)
            } else {
                m.description
            }
        );
    }
    Ok(())
}

fn print_profile(
    mut p: grid::Profile,
    a: Analysis,
    json: bool,
    transfer: Option<serde_json::Value>,
    sounding: Option<&oxidize_nwp::bufkit::Sounding>,
) -> Result<()> {
    let column = grid::Column::new(&p.levels)?;
    let k_index = a.diagnostics.then(|| column.k_index_c()).flatten();
    let shear = match a.shear.as_slice() {
        [] => None,
        [bottom, top] => Some(column.shear(*bottom, *top)?),
        _ => anyhow::bail!("--shear expects bottom,top pressures in hPa"),
    };
    if !a.pressure.is_empty() {
        p.levels = a
            .pressure
            .iter()
            .map(|&x| column.pressure(x))
            .collect::<Result<_>>()?;
    } else if !a.height.is_empty() {
        p.levels = a
            .height
            .iter()
            .map(|&x| column.height(x))
            .collect::<Result<_>>()?;
    }
    if json {
        let mut result = serde_json::to_value(&p)?;
        if a.diagnostics {
            result["k_index_c"] = json!(k_index);
            for (i, l) in p.levels.iter().enumerate() {
                result["levels"][i]["diagnostics"] = json!(l.diagnostics());
            }
        }
        if let Some(s) = shear {
            result["bulk_shear"] = json!(s);
        }
        return match transfer {
            Some(t) => {
                let mut out = json!({"transfer":t,"profile":result});
                if let Some(p) = sounding {
                    out["sounding"] = json!(p);
                }
                json_out(&out)
            }
            None => json_out(&result),
        };
    }
    line!(
        "{:.5},{:.5}    run {}    valid {}",
        p.latitude,
        p.longitude,
        p.reference_time,
        p.valid_time
    );
    if let Some(k) = k_index {
        line!("K index {k:.2} °C");
    }
    line!(
        "     hPa       gpm        °C      RH %     q g/kg     U m/s     V m/s    WS m/s{}",
        if a.diagnostics {
            "     Td °C   Theta K Theta-e K      Tv K    r g/kg  LCL hPa   LCL °C  VPD hPa"
        } else {
            ""
        }
    );
    let show = |v: Option<f64>| v.map_or_else(|| "-".into(), |x| format!("{x:.2}"));
    for r in p.levels {
        let mut extra = String::new();
        if a.diagnostics {
            let d = r.diagnostics();
            for x in [
                d.dewpoint_c,
                d.potential_temperature_k,
                d.equivalent_potential_temperature_k,
                d.virtual_temperature_k,
                d.mixing_ratio_g_kg,
                d.lcl_pressure_hpa,
                d.lcl_temperature_c,
                d.vapor_pressure_deficit_hpa,
            ] {
                extra.push_str(&format!(" {:>8}", show(x)));
            }
        }
        line!(
            "{:>8.2} {:>9} {:>9} {:>9} {:>10} {:>9} {:>9} {:>9}{}",
            r.pressure_hpa,
            show(r.height_gpm),
            show(r.temperature_c),
            show(r.relative_humidity_percent),
            show(r.specific_humidity_g_kg),
            show(r.u_ms),
            show(r.v_ms),
            show(r.wind_speed_ms),
            extra
        );
    }
    if let Some(s) = shear {
        line!(
            "{} to {} hPa bulk shear  {:.2} m/s   Δu {:.2}   Δv {:.2}",
            s.bottom_hpa,
            s.top_hpa,
            s.magnitude_ms,
            s.delta_u_ms,
            s.delta_v_ms
        );
    }
    Ok(())
}

fn print_sites(fields: Vec<grid::FieldSamples>) -> Result<()> {
    for field in fields {
        let m = field.metadata;
        let level = level(&m);
        for point in field.points {
            line!(
                "{:<14} {:>4}  {:<12} {:<13} {:<12}  {:.5},{:.5}  {}",
                point.id,
                m.field,
                m.variable,
                level,
                point
                    .value
                    .map(|v| if m.probability.is_some() {
                        format!("{v}%")
                    } else {
                        v.to_string()
                    })
                    .unwrap_or_else(|| "missing".into()),
                point.latitude,
                point.longitude,
                m.valid_time.as_deref().unwrap_or_default()
            );
        }
    }
    Ok(())
}

fn print_netcdf(report: &netcdf::Report, json: bool) -> Result<()> {
    if json {
        return json_out(report);
    }
    if let Some(r) = &report.transfer {
        line!(
            "{}  {} of {} bytes in {} ranges",
            r.source,
            r.bytes,
            r.object_bytes,
            r.requests
        );
    }
    line!(
        "NetCDF {}   {} variable{}",
        report.format,
        report.variables.len(),
        if report.variables.len() == 1 { "" } else { "s" }
    );
    for v in &report.variables {
        let dims = v
            .dimensions
            .iter()
            .zip(&v.shape)
            .map(|(k, n)| format!("{k}={n}"))
            .collect::<Vec<_>>()
            .join(", ");
        line!(
            "{:<26} {:<10} {:<14} {}  {}",
            v.name,
            v.data_type,
            v.units.as_deref().unwrap_or("-"),
            dims,
            v.description.as_deref().unwrap_or("")
        );
    }
    if let Some(s) = &report.selection {
        print_subset(s)?;
    }
    Ok(())
}

fn print_nc_sites(report: &netcdf::PointReport, json: bool) -> Result<()> {
    if json {
        return json_out(report);
    }
    if let Some(r) = &report.transfer {
        line!(
            "{}  {} of {} bytes in {} ranges",
            r.source,
            r.bytes,
            r.object_bytes,
            r.requests
        );
    }
    line!(
        "NetCDF {}  {} {}  {} sites",
        report.format,
        report.variable.name,
        report.variable.units.as_deref().unwrap_or(""),
        report.points.len()
    );
    for p in &report.points {
        line!(
            "{}  requested {:.6} {:.6}",
            p.site.id,
            p.site.latitude,
            p.site.longitude
        );
        print_subset(&p.selection)?;
    }
    Ok(())
}

fn print_subset(s: &netcdf::Subset) -> Result<()> {
    if let Some(p) = s.point {
        line!("cell {:.6} {:.6}", p.latitude, p.longitude);
    }
    for a in &s.dimensions {
        let coords = if let Some(times) = &a.timestamps {
            serde_json::to_string(times)?
        } else if let Some(values) = &a.coordinates {
            format!(
                "{} {}",
                serde_json::to_string(values)?,
                a.units.as_deref().unwrap_or("")
            )
        } else {
            String::new()
        };
        line!("{} [{}..{}]  {coords}", a.name, a.first, a.last);
    }
    let show = |x: Option<f64>| x.map_or_else(|| "-".into(), |n| n.to_string());
    line!(
        "count={} missing={} min={} mean={} max={}",
        s.count,
        s.missing,
        show(s.min),
        show(s.mean),
        show(s.max)
    );
    if let Some(v) = &s.values {
        line!("{}", serde_json::to_string(v)?);
    }
    Ok(())
}

fn level(m: &grid::Metadata) -> String {
    match (m.edition, m.level_type, m.level) {
        (_, Some(1), _) => "surface".into(),
        (2, Some(100), Some(p)) => format!("{} hPa", p / 100.),
        (1, Some(100), Some(p)) => format!("{p} hPa"),
        (2, Some(103), Some(h)) => format!("{h} m AGL"),
        (_, Some(code), Some(v)) => format!("L{code}={v}"),
        (_, Some(code), None) => format!("L{code}"),
        _ => "-".into(),
    }
}

fn default_output(root: &Path, q: &Query, s: &Source, pattern: Option<&str>) -> Result<PathBuf> {
    let key = blake3::hash(&serde_json::to_vec(&(q, pattern))?).to_hex();
    let filename = format!(
        "{}_{}_f{:03}_{}.{}",
        q.model,
        q.product,
        q.hour,
        &key[..12],
        s.format.extension()
    );
    Ok(root.join(&q.model).join(q.run_id()).join(filename))
}

fn print_saved(s: &Saved) -> Result<()> {
    let r = &s.receipt;
    let action = if s.cached { "Verified cache" } else { "Saved" };
    let amount = match r.remote_bytes {
        Some(n) if n > 0 && r.plan.is_some() => format!(
            "{} of {n} bytes ({:.2}%)",
            r.bytes,
            100. * r.bytes as f64 / n as f64
        ),
        _ => format!("{} bytes", r.bytes),
    };
    line!(
        "{action}  {}  {amount}  {}",
        s.path.display(),
        r.source.name
    );
    Ok(())
}

fn main() -> Result<()> {
    let args = Cli::parse();
    if let Some(path) = &args.catalog {
        oxidize_nwp::catalog::load_catalog(path)?;
    }
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    if let Err(e) = runtime.block_on(run(args)) {
        if e.downcast_ref::<io::Error>()
            .is_some_and(|e| e.kind() == io::ErrorKind::BrokenPipe)
        {
            return Ok(());
        }
        return Err(e);
    }
    Ok(())
}
async fn grib_sources(
    client: &Client,
    mut t: Target,
    index: Option<String>,
    indexed: bool,
    sites: Option<&[grid::Location]>,
) -> Result<Vec<Source>> {
    if t.model.starts_with("https://") || t.model.starts_with("http://") {
        t.plain_input()?;
        ensure!(
            !indexed || index.is_some(),
            "a direct --match requires --index URL"
        );
        let mut source = Source::new("direct", t.model);
        source.index = index;
        if url::Url::parse(&source.url)?.path().ends_with(".bz2") {
            source.format = Format::Bzip2;
        }
        Ok(vec![source])
    } else {
        ensure!(index.is_none(), "--index requires a direct data URL");
        if let Some(points) = sites {
            t.select_region(points)?;
        }
        let q = t.resolve(client, indexed).await?;
        t.sources(&q)
    }
}

async fn run(cli: Cli) -> Result<()> {
    use Command::*;
    use DeliveryCommand::*;
    use DiscoveryCommand::*;
    use GuidanceCommand::*;
    use LocalCommand::*;
    use RemoteCommand::*;
    use ServicesCommand::*;
    let json = cli.json;
    let http = || Client::new(cli.jobs).map(|c| c.retries(cli.retries));
    match cli.command {
        Services(Geosphere(args)) => return austria::execute(http()?, args, json).await,
        Discovery(Archive {
            target,
            message,
            lat,
            lon,
            offset,
            limit,
            output,
            max_bytes,
        }) => {
            let client = http()?;
            let q = target.resolve(&client, false).await?;
            let src = &target.sources(&q)?[0];
            if let Some(number) = message {
                let location = lat.zip(lon).map(|(latitude, longitude)| grid::Location {
                    id: "point".into(),
                    latitude,
                    longitude,
                });
                if let Some(point) = &location {
                    grid::validate_locations(std::slice::from_ref(point))?;
                }
                let (member, data) = client.tar_grib(src, offset, number, max_bytes).await?;
                if !json {
                    line!(
                        "{}  message {}  {} of {} bytes",
                        member.name,
                        number,
                        data.transfer.bytes,
                        data.transfer.object_bytes
                    );
                }
                if let Some(point) = location {
                    let fields = data.sample_many(&[point])?;
                    if json {
                        return json_out(
                            &json!({"member":member,"transfer":data.transfer,"fields":fields}),
                        );
                    }
                    return print_sites(fields);
                }
                let fields = data.inspect();
                if json {
                    return json_out(
                        &json!({"member":member,"transfer":data.transfer,"fields":fields}),
                    );
                }
                return print_fields(fields);
            }
            if let Some(path) = output {
                let receipt = client.tar_extract(src, offset, path, max_bytes).await?;
                if json {
                    return json_out(&receipt);
                }
                line!(
                    "{} bytes  {}",
                    receipt.bytes,
                    receipt.pattern.unwrap_or_default()
                );
            } else {
                ensure!(
                    (1..=64).contains(&limit) && max_bytes >= 512,
                    "expected 1..64 headers and a budget of at least 512 bytes"
                );
                let limit = limit.min((max_bytes / 512).min(64) as usize);
                let page = client.tar_list(src, offset, limit).await?;
                if json {
                    return json_out(&page);
                }
                for e in page.files {
                    line!("offset {}  {} bytes  {}", e.offset, e.bytes, e.name);
                }
                line!(
                    "{} header bytes out of {}",
                    page.header_bytes,
                    page.archive_bytes
                );
                if let Some(next) = page.next_offset {
                    line!("Next page --offset {next}");
                }
            }
        }
        Discovery(Zarr {
            store,
            runs,
            field,
            points,
            lat,
            lon,
            run,
            hour,
            level,
            member,
            select,
            max_bytes,
        }) => {
            let client = http()?;
            let store = store.unwrap_or_default();
            if runs {
                let name = field.context("--runs requires --field")?;
                let data = client.seasonal_runs(&store, &name, max_bytes).await?;
                if json {
                    return json_out(&data);
                }
                line!(
                    "{store} {name}  {} members  {} leads  {} pressure levels",
                    data.members.len(),
                    data.lead_hours.len(),
                    data.pressure_levels_hpa.len()
                );
                line!("Initialization (UTC)  Status (0 = valid)");
                for run in data.runs {
                    line!(
                        "{:<22}{}",
                        run.time.format("%Y%m%d%H").to_string(),
                        run.status
                    );
                }
                return Ok(());
            }
            if field.is_none()
                && !matches!(store.as_str(), "hrrr" | "hrrr-anl" | "hrrr-prs")
                && !oxidize_nwp::zarr::arco_stores().any(|id| id == store.trim_end_matches('/'))
                && !oxidize_nwp::zarr::seasonal_stores().any(|id| id == store.trim_end_matches('/'))
                && !store.trim_end_matches('/').ends_with(".zarr")
                && !store.contains("://")
            {
                let paths = client.weatherbench(&store).await?;
                if json {
                    return json_out(&paths);
                }
                for p in paths {
                    line!("{p}");
                }
                return Ok(());
            }
            let sites: Option<Vec<grid::Location>> = points
                .map(|path| -> Result<_> {
                    let file = std::fs::File::open(path)?;
                    Ok(serde_json::from_reader(io::BufReader::new(file))?)
                })
                .transpose()?;
            let query = if let Some(name) = field {
                let (y, x) = if sites.is_some() {
                    (0., 0.)
                } else {
                    lat.zip(lon)
                        .context("--field requires --lat and --lon or --points")?
                };
                let mut q = oxidize_nwp::zarr::Selection {
                    run,
                    hour,
                    level,
                    member,
                    ..oxidize_nwp::zarr::Selection::new(name, y, x)
                };
                for part in select {
                    let (d, range) = part.split_once('=').context("use dimension=first..last")?;
                    let (a, b) = parse_steps(range)?;
                    q = q.select(d, a, b)?;
                }
                Some(q)
            } else {
                None
            };
            if let Some(sites) = sites {
                let data = client
                    .zarr_points(
                        &store,
                        query.as_ref().context("--points requires --field")?,
                        &sites,
                        max_bytes,
                    )
                    .await?;
                if json {
                    return json_out(&data);
                }
                for series in data.points {
                    for p in series.samples {
                        line!(
                            "{}  {}  {}  {}",
                            series.site.id,
                            p.valid_time.map(|t| t.to_rfc3339()).unwrap_or_default(),
                            serde_json::to_string(&p.coordinates)?,
                            p.value.map_or("-".into(), |v| v.to_string())
                        );
                    }
                }
                let t = data.transfer;
                line!(
                    "{} bytes in {} requests, {} field bytes out of {} across {} chunks",
                    t.bytes,
                    t.requests,
                    t.field_bytes,
                    t.field_object_bytes,
                    t.chunks
                );
                return Ok(());
            }
            let data = client.zarr(&store, query.as_ref(), max_bytes).await?;
            if json {
                return json_out(&data);
            }
            if let Some(window) = &data.coverage {
                line!(
                    "ERA5  {} through {}",
                    window.valid_time_start,
                    window.valid_time_stop
                );
                if let Some(end) = window.valid_time_stop_era5t
                    && end > window.valid_time_stop
                {
                    line!("Preliminary ERA5T through {end}");
                }
            }
            for (name, a) in data.arrays {
                line!(
                    "{}  {}  {}  {:?}  chunks {:?}  {}",
                    name,
                    a.dtype,
                    a.dimensions.join(","),
                    a.shape,
                    a.chunks,
                    a.units.unwrap_or_default()
                );
            }
            for p in data.points {
                line!(
                    "{}  {}  {}",
                    p.valid_time.map(|t| t.to_rfc3339()).unwrap_or_default(),
                    serde_json::to_string(&p.coordinates)?,
                    p.value.map_or("-".into(), |v| v.to_string())
                );
            }
            let t = data.transfer;
            line!(
                "{} bytes in {} requests, {} field bytes out of {} across {} chunks",
                t.bytes,
                t.requests,
                t.field_bytes,
                t.field_object_bytes,
                t.chunks
            );
        }
        Discovery(Serve { port, max_requests }) => {
            service::serve(http()?, port, max_requests, cli.jobs).await?
        }
        Delivery(Monitor {
            target,
            all_products,
            expect,
            max_age,
        }) => operations::monitor(http()?, target, all_products, expect, max_age, json).await?,
        Delivery(Watch {
            target,
            pattern,
            whole: _,
            directory,
            interval,
            polls,
            max_bytes,
            max_total,
        }) => {
            let watch = operations::Watch {
                target,
                directory,
                pattern,
                interval,
                polls,
                max_bytes,
                max_total,
            };
            watch.run(http()?, json).await?;
        }
        Guidance(Snow4 {
            product,
            run,
            valid,
            lat,
            lon,
            points,
            max_bytes,
        }) => {
            let locations: Vec<grid::Location> = match (lat, lon, points) {
                (Some(latitude), Some(longitude), None) => vec![grid::Location {
                    id: "point".into(),
                    latitude,
                    longitude,
                }],
                (None, None, Some(path)) => {
                    serde_json::from_reader(io::BufReader::new(std::fs::File::open(path)?))?
                }
                _ => anyhow::bail!("supply both --lat and --lon, or --points"),
            };
            grid::validate_locations(&locations)?;
            let c = http()?;
            let mut q = oxidize_nwp::Query::new("snow4", run.unwrap_or_else(chrono::Utc::now), 0)
                .product(product);
            if let Some(t) = valid {
                q = q.at_valid(t)?;
            } else if run.is_none() {
                q = c.latest(&q, q.run, 8, None, false).await?.0;
            }
            let result = c.snow4(&q, &locations, max_bytes).await?;
            if json {
                return json_out(&result);
            }
            line!(
                "SNOW4 {}  {}  {} bytes",
                result.product,
                result.run,
                result.bytes
            );
            for p in result.sites {
                for (t, v) in result.valid.iter().zip(p.values) {
                    line!(
                        "{}  {:.4} {:.4}  {}  {} {}",
                        p.id,
                        p.latitude,
                        p.longitude,
                        t,
                        v.map(|x| x.to_string()).unwrap_or_else(|| "missing".into()),
                        result.unit
                    );
                }
            }
        }
        Guidance(Stations {
            road,
            search,
            lat,
            lon,
            limit,
            max_bytes,
        }) => {
            let report = http()?
                .find_stations(
                    search.as_deref().unwrap_or_default(),
                    lat.zip(lon),
                    limit,
                    max_bytes,
                    road,
                )
                .await?;
            if json {
                return json_out(&report);
            }
            line!("ID    ICAO  LATITUDE   LONGITUDE  DISTANCE    STATION");
            for s in &report.stations {
                line!(
                    "{:<5} {:<4} {:>9.4} {:>11.4}  {:>9}   {}",
                    s.id,
                    s.icao.as_deref().unwrap_or("-"),
                    s.latitude.unwrap(),
                    s.longitude.unwrap(),
                    s.distance_km
                        .map(|d| format!("{d:.1} km"))
                        .unwrap_or_default(),
                    s.name.as_deref().unwrap_or_default()
                );
            }
            line!(
                "Showing {} of {} matches, {} bytes",
                report.stations.len(),
                report.matches,
                report.bytes
            );
        }
        Guidance(Mos {
            model,
            station,
            icao,
            lat,
            lon,
            max_distance_km,
            run,
            hour,
            valid,
            field,
            inventory,
            max_bytes,
        }) => {
            let q = oxidize_nwp::mos::Request {
                station: station.as_deref().unwrap_or_default(),
                icao: icao.as_deref(),
                near: lat.zip(lon),
                max_distance_km,
                run,
                hour,
                valid,
                fields: &field,
                inventory,
            };
            let report = http()?.mos(&model, &q, max_bytes).await?;
            if json {
                return json_out(&report);
            }
            line!("{}   issued {}   {} bytes", model, report.run, report.bytes);
            for s in &report.series {
                let station = &s.station;
                line!(
                    "{}  {}  {}",
                    station.id,
                    station.name.as_deref().unwrap_or_default(),
                    station
                        .distance_km
                        .map(|d| format!("{d:.2} km"))
                        .unwrap_or_default()
                );
                if inventory {
                    line!(
                        "Lead hours  {}",
                        report
                            .hours
                            .iter()
                            .map(u16::to_string)
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                    for (k, c) in &s.fields {
                        line!(
                            "{k:<12} {:<10} {}/{}",
                            c.unit.unwrap_or("-"),
                            c.present,
                            report.hours.len()
                        );
                    }
                } else {
                    let mut out = io::stdout().lock();
                    write!(out, "VALID UTC          LEAD")?;
                    for (k, c) in &s.fields {
                        let title = c
                            .unit
                            .map(|u| format!("{k} [{u}]"))
                            .unwrap_or_else(|| k.clone());
                        write!(out, " {title:>14}")?;
                    }
                    writeln!(out)?;
                    for (i, t) in report.valid.iter().enumerate() {
                        write!(
                            out,
                            "{}  {:>4}h",
                            t.format("%Y-%m-%d %H:%M"),
                            report.hours[i]
                        )?;
                        for c in s.fields.values() {
                            let v = &c.values[i];
                            let text = if v.is_null() {
                                "-".to_owned()
                            } else {
                                v.to_string()
                            };
                            write!(out, " {text:>14}")?;
                        }
                        writeln!(out)?;
                    }
                }
            }
        }
        Guidance(Bufkit {
            file,
            model,
            station,
            run,
            hour,
            member,
            hours,
            inventory,
            analysis,
            max_bytes,
        }) => {
            use oxidize_nwp::bufkit::{Data, Selection, StationFile};
            let local = file.map(|p| StationFile::open(p, max_bytes)).transpose()?;
            let remote = || -> Result<_> {
                Ok((
                    model.as_deref().context("missing model")?,
                    run.context("missing run")?,
                    station.as_deref().context("missing station")?,
                ))
            };
            if let Some(value) = hours {
                let selected = if value == "all" {
                    vec![]
                } else {
                    value
                        .split(',')
                        .map(str::parse::<u16>)
                        .collect::<Result<Vec<_>, _>>()?
                };
                let report = if let Some(f) = local {
                    f.series(member.as_deref(), &selected)?
                } else {
                    let (model, run, station) = remote()?;
                    http()?
                        .bufkit_series(model, run, station, member.as_deref(), &selected, max_bytes)
                        .await?
                };
                if json {
                    return json_out(&report);
                }
                line!(
                    "{}  {} bytes  {} HTTP requests",
                    report.transfer.url,
                    report.transfer.bytes,
                    report.transfer.requests
                );
                for p in report.soundings {
                    line!(
                        "{} f{:03}  {}  {} levels",
                        p.member,
                        p.hour,
                        p.valid_time,
                        p.levels.len()
                    );
                }
                return Ok(());
            }
            let q = (!inventory).then_some(Selection {
                hour: hour.unwrap_or_default(),
                member: member.as_deref(),
            });
            let report = if let Some(f) = local {
                f.read(q)?
            } else {
                let (model, run, station) = remote()?;
                http()?.bufkit(model, run, station, q, max_bytes).await?
            };
            if json && !analysis.requested() {
                return json_out(&report);
            }
            if !json {
                line!(
                    "{}  {} of {} bytes",
                    match &model {
                        Some(_) => {
                            let (model, run, station) = remote()?;
                            format!("{model}  {}  {run}", station.to_uppercase())
                        }
                        None => report.transfer.url.clone(),
                    },
                    report.transfer.bytes,
                    report.transfer.object_bytes
                );
            }
            match &report.data {
                Data::Inventory(members) => {
                    for m in members {
                        line!(
                            "{}  {}  {}  {:?}",
                            m.index,
                            m.label,
                            m.fields.join(" "),
                            m.hours
                        );
                    }
                }
                Data::Sounding(p) => {
                    if !json {
                        line!(
                            "{}  f{:03}  {}  {:.4},{:.4}",
                            p.member,
                            p.hour,
                            p.valid_time,
                            p.latitude,
                            p.longitude
                        );
                    }
                    if analysis.requested() {
                        return print_profile(
                            p.profile()?,
                            analysis,
                            json,
                            Some(json!(report.transfer)),
                            Some(p),
                        );
                    }
                    line!(
                        "{}",
                        p.fields
                            .iter()
                            .map(|s| format!("{s:>10}"))
                            .collect::<String>()
                    );
                    for row in &p.levels {
                        line!(
                            "{}",
                            row.iter()
                                .map(|v| v.map_or_else(
                                    || format!("{:>10}", "-"),
                                    |x| format!("{x:>10.2}")
                                ))
                                .collect::<String>()
                        );
                    }
                }
            }
        }
        Guidance(Nexrad {
            station,
            at,
            within,
            output,
            max_bytes,
        }) => {
            let c = http()?;
            let volume = c
                .nexrad(&station, at.unwrap_or_else(chrono::Utc::now), within)
                .await?;
            let saved = if let Some(path) = output {
                ensure!(
                    volume.object.bytes.is_some_and(|n| n <= max_bytes),
                    "scan exceeds --max-bytes"
                );
                let format = if volume.object.path.ends_with(".gz") {
                    Format::Gzip
                } else {
                    Format::Other
                };
                let src = Source::new("nexrad", volume.object.url.clone()).format(format);
                let opts = Download {
                    max_bytes: Some(max_bytes),
                    ..Default::default()
                };
                Some(c.fetch(&[src], path, &opts).await?)
            } else {
                None
            };
            if json {
                return json_out(&json!({"volume":volume, "saved":saved}));
            }
            line!("{}", volume.object.url);
            if let Some(saved) = saved {
                print_saved(&saved)?;
            }
        }
        Discovery(Discover {
            provider,
            prefix,
            contains,
            token,
        }) => {
            let mut listing = http()?
                .discover(&provider, &prefix, token.as_deref())
                .await?;
            if let Some(s) = contains {
                listing.entries.retain(|e| e.path.contains(&s));
            }
            if json {
                return json_out(&listing);
            }
            for entry in listing.entries {
                if entry.directory {
                    line!("{}", entry.path);
                } else {
                    line!("{}", entry.url);
                }
            }
            if let Some(next) = listing.continuation {
                eprintln!("Next page  --token {next}");
            }
        }
        Discovery(History {
            collection,
            variable,
            start,
            end,
            lat,
            lon,
            row,
            column,
            max_bytes,
        }) => {
            let client = http()?;
            let Some(id) = collection else {
                let ids = client.om_archives().await?;
                if json {
                    return json_out(&ids);
                }
                for name in ids {
                    line!("{name}");
                }
                return Ok(());
            };
            let cell = match (lat.zip(lon), row.zip(column)) {
                (Some((lat, lon)), None) => Some(om::Cell::Point { lat, lon }),
                (None, Some((row, column))) => Some(om::Cell::Index { row, column }),
                _ => None,
            };
            ensure!(
                variable.is_none() || cell.is_some(),
                "provide --lat and --lon or --row and --column"
            );
            let archive = client.om_archive(&id).await?;
            let Some(name) = variable else {
                if json {
                    return json_out(&archive);
                }
                if let Some(meta) = archive.metadata.as_ref() {
                    let cadence = match (&*id, meta.temporal_resolution_seconds) {
                        ("ecmwf_ec46_weekly", 604800) => "Mondays at 00 UTC".to_owned(),
                        ("ecmwf_seas5_monthly", 2678400) => {
                            "first of each month at 00 UTC".to_owned()
                        }
                        (_, dt) => format!("{dt} seconds per step"),
                    };
                    line!(
                        "{}   {}   reported end {}   {} variables",
                        id,
                        cadence,
                        meta.data_end_time,
                        archive.variables.len()
                    );
                    if let Ok(t) = archive.last_time() {
                        line!("Last expected step {t}");
                    }
                    for v in archive.variables {
                        line!("{v}");
                    }
                } else {
                    line!("{id}   static files only");
                }
                return Ok(());
            };
            let start = start.context("missing start")?;
            let period = om::Period {
                start,
                end: end.unwrap_or(start),
            };
            let data = client
                .om_history(
                    &archive,
                    &name,
                    cell.context("missing location")?,
                    period,
                    max_bytes,
                )
                .await?;
            if json {
                return json_out(&data);
            }
            line!("{}   {}   {} times", id, name, data.times.len());
            for chunk in data.segments {
                line!(
                    "{} to {}   row {}, column {}   {}   {} bytes   {}",
                    chunk.first,
                    chunk.last,
                    chunk.row,
                    chunk.column,
                    chunk.units.as_deref().unwrap_or("unit unspecified"),
                    chunk.transfer.total_bytes(),
                    chunk.transfer.url
                );
            }
            for (time, value) in data.times.iter().zip(data.values) {
                line!(
                    "{}  {}",
                    time,
                    value
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "missing".into())
                );
            }
        }
        Discovery(Compare {
            models,
            run,
            variable,
            lat,
            lon,
            min_models,
            above,
            limit,
            max_bytes,
        }) => {
            let specs = forecasts(&models, run, min_models)?;
            ensure!(above.is_none_or(f32::is_finite), "threshold must be finite");
            ensure!(limit != Some(0), "output limit must be positive");
            ensure!(
                (-90.0..=90.).contains(&lat) && (-180.0..=360.).contains(&lon),
                "invalid coordinates"
            );
            let client = http()?;
            let mut q = om::Read::new(om::Cell::Point { lat, lon });
            q.variable = Some(variable);
            let groups: Vec<_> = stream::iter(specs)
                .map(|spec| {
                    let (client, q) = (&client, &q);
                    async move {
                        let model = spec.id;
                        let data = match spec.members {
                            Some(range) => {
                                client
                                    .om_members(model, spec.run, q, range, max_bytes)
                                    .await
                            }
                            None => client
                                .om_series(model, spec.run, q, max_bytes)
                                .await
                                .map(|s| vec![s]),
                        }
                        .with_context(|| format!("reading {model}"))?;
                        Ok::<_, anyhow::Error>(data.into_iter().map(move |s| (model.to_owned(), s)))
                    }
                })
                .buffered(cli.jobs)
                .try_collect()
                .await?;
            let series = groups.into_iter().flatten().collect();
            let mut comparison = om::align(series, min_models)?;
            if let Some(n) = limit {
                comparison.rows.truncate(n);
            }
            if let Some(threshold) = above {
                comparison = comparison.with_threshold(threshold)?;
            }
            if json {
                return json_out(&comparison);
            }
            line!(
                "{}  {}   {} times below minimum coverage",
                comparison.variable,
                comparison.units,
                comparison.skipped_times
            );
            if comparison.columns.len() > 6 || above.is_some() {
                let sources = comparison.columns.iter().filter(|c| c.transfer.is_some());
                for (name, c) in models.iter().zip(sources) {
                    line!(
                        "{}   run {}   ({:.5}, {:.5})   {} bytes",
                        name,
                        c.reference_time,
                        c.latitude.context("missing latitude")?,
                        c.longitude.context("missing longitude")?,
                        c.transfer
                            .as_ref()
                            .context("missing transfer")?
                            .total_bytes()
                    );
                }
                let extra = above.map(|t| format!("   % > {t}")).unwrap_or_default();
                line!(
                    "Valid UTC            N     Min     P10  Median    Mean     P90     Max{extra}"
                );
                for r in comparison.rows {
                    let share = r
                        .above_percent
                        .map(|v| format!("{v:>9.2}"))
                        .unwrap_or_default();
                    line!(
                        "{}{:>6}{:>8.2}{:>8.2}{:>8.2}{:>8.2}{:>8.2}{:>8.2}{share}",
                        r.valid_time.format("%Y-%m-%d %H:%M"),
                        r.count,
                        r.min,
                        r.p10,
                        r.median,
                        r.mean,
                        r.p90,
                        r.max
                    );
                }
                return Ok(());
            }
            let mut header = String::new();
            for (i, c) in comparison.columns.iter().enumerate() {
                let name = format!("M{}", i + 1);
                let member = c.member.map(|m| format!("#{m}")).unwrap_or_default();
                header.push_str(&format!("{name:>10}"));
                line!(
                    "{}  {}{}   run {}   ({:.5}, {:.5})",
                    name,
                    c.model,
                    member,
                    c.reference_time,
                    c.latitude.context("missing latitude")?,
                    c.longitude.context("missing longitude")?
                );
            }
            line!("Valid UTC        {header}    Median     Range");
            for r in comparison.rows {
                let values = r
                    .values
                    .iter()
                    .map(|v| {
                        v.map(|x| format!("{x:>10.2}"))
                            .unwrap_or_else(|| format!("{:>10}", "-"))
                    })
                    .collect::<String>();
                line!(
                    "{} {values}{:>10.2}{:>10.2}",
                    r.valid_time.format("%Y-%m-%d %H:%M"),
                    r.median,
                    r.range
                );
            }
        }
        Discovery(OmRead {
            input,
            variable,
            run,
            hour,
            valid,
            lat,
            lon,
            row,
            column,
            member,
            steps,
            max_bytes,
        }) => {
            let cell = match (lat.zip(lon), row.zip(column)) {
                (Some((lat, lon)), None) => om::Cell::Point { lat, lon },
                (None, Some((row, column))) => om::Cell::Index { row, column },
                _ => anyhow::bail!("provide --lat and --lon or --row and --column"),
            };
            let query = om::Read {
                cell,
                variable,
                member,
                steps,
            };
            let url = input.starts_with("https://") || input.starts_with("http://");
            let report = if url || Path::new(&input).is_file() {
                ensure!(
                    run.is_none() && hour.is_none() && valid.is_none(),
                    "run and lead options require a collection ID"
                );
                if url {
                    http()?
                        .om_read(
                            &Source::new("direct", input).format(Format::Om),
                            &query,
                            max_bytes,
                        )
                        .await?
                } else {
                    om::read(input, &query).await?
                }
            } else {
                let name = query
                    .variable
                    .as_deref()
                    .context("provide a collection variable with -v")?;
                let layout = if hour.is_some() || valid.is_some() {
                    Layout::Spatial
                } else {
                    Layout::Variable
                };
                let client = http()?;
                let r = client.om_run(&input, layout, run).await?;
                let src = if let Some(h) = hour {
                    r.hour(h)?
                } else if let Some(t) = valid.as_deref() {
                    r.valid_time(t)?
                } else {
                    r.variable(name)?
                };
                let data = client.om_read(&src, &query, max_bytes).await?;
                ensure!(
                    data.reference_time == r.metadata.reference_time,
                    "OM file belongs to a different model cycle"
                );
                if let Some(h) = hour {
                    ensure!(
                        data.times[0] - data.reference_time == chrono::Duration::hours(h.into()),
                        "wrong OM forecast hour"
                    );
                }
                if let Some(t) = valid {
                    ensure!(
                        data.times[0].format("%Y-%m-%dT%H:%MZ").to_string() == t,
                        "wrong OM valid time"
                    );
                }
                data
            };
            if json {
                return json_out(&report);
            }
            if let Some(ref t) = report.transfer {
                line!(
                    "{} of {} bytes in {} ranges",
                    t.bytes,
                    t.object_bytes,
                    t.requests
                );
                if let Some(grid) = &t.grid {
                    line!(
                        "ICON grid   {} bytes in {} ranges   {} bytes total",
                        grid.bytes,
                        grid.requests,
                        t.total_bytes()
                    );
                }
            }
            let coordinates = report
                .latitude
                .zip(report.longitude)
                .map(|(y, x)| format!("  ({y:.5}, {x:.5})"))
                .unwrap_or_default();
            line!(
                "{}  {}   run {}   row {}, column {}{}",
                report.variable.as_deref().unwrap_or("OM"),
                report.units.as_deref().unwrap_or(""),
                report.reference_time,
                report.row,
                report.column,
                coordinates
            );
            for (time, value) in report.times.iter().zip(&report.values) {
                line!(
                    "{}  {}",
                    time,
                    value
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "missing".into())
                );
            }
        }
        Discovery(Om {
            model,
            run,
            spatial,
            variable,
            hour,
            valid,
            output,
            max_bytes,
            overwrite,
        }) => {
            let client = http()?;
            let layout = if spatial || hour.is_some() || valid.is_some() {
                Layout::Spatial
            } else {
                Layout::Variable
            };
            let Some(id) = model else {
                let ids = client.om_models(layout).await?;
                if json {
                    return json_out(&ids);
                }
                for id in ids {
                    line!("{id}");
                }
                return Ok(());
            };
            let r = client.om_run(&id, layout, run).await?;
            let source = if let Some(v) = variable {
                r.variable(&v)?
            } else if let Some(f) = hour {
                r.hour(f)?
            } else if let Some(time) = valid {
                r.valid_time(&time)?
            } else {
                ensure!(
                    output.is_none(),
                    "select a variable with -v or a forecast hour with -f"
                );
                if json {
                    return json_out(&r);
                }
                let m = &r.metadata;
                line!(
                    "{}  {}  {} valid times  {} variables",
                    id,
                    m.reference_time,
                    m.valid_times.len(),
                    m.variables.len()
                );
                line!("{}", m.valid_times.join(" "));
                for var in &m.variables {
                    line!("{var}");
                }
                return Ok(());
            };
            if let Some(path) = output {
                let opts = Download {
                    max_bytes: (max_bytes > 0).then_some(max_bytes),
                    overwrite,
                    ..Default::default()
                };
                let saved = client.fetch(&[source], path, &opts).await?;
                if json {
                    return json_out(&saved);
                }
                print_saved(&saved)?;
            } else if json {
                return json_out(&source);
            } else {
                line!("{}", source.url);
            }
        }
        Discovery(Models {
            search,
            bufkit,
            mos,
            point,
            all,
            lat,
            lon,
        }) => {
            let term = search.unwrap_or_default().to_lowercase();
            if bufkit || mos {
                let models = if mos {
                    oxidize_nwp::mos::MODELS
                } else {
                    oxidize_nwp::bufkit::MODELS
                };
                let ids = models
                    .iter()
                    .copied()
                    .filter(|id| id.contains(&term))
                    .collect::<Vec<_>>();
                if json {
                    return json_out(&ids);
                }
                for id in ids {
                    line!("{id}");
                }
                return Ok(());
            }
            if let (Some(y), Some(x)) = (lat, lon) {
                let mut report = om::coverage(y, x)?;
                report.grids.retain(|id| {
                    let m = model(id).expect("catalog member");
                    [m.id, m.name, m.provider]
                        .iter()
                        .chain(m.aliases)
                        .any(|s| s.to_lowercase().contains(&term))
                });
                report.collections.retain(|id| id.contains(&term));
                if !report.grids.contains(&"nwps") {
                    report.nwps_products.clear();
                }
                if json {
                    return json_out(&report);
                }
                for id in &report.grids {
                    line!("grid  {id:<36} {}", model(id)?.name);
                    if *id == "nwps" {
                        line!("      products  {}", report.nwps_products.join(", "));
                    }
                }
                for id in &report.collections {
                    line!("om    {id}");
                }
                line!(
                    "{} grid candidates, {} OM collections. Check the chosen product and time.",
                    report.grids.len(),
                    report.collections.len()
                );
                return Ok(());
            }
            if all {
                let data = http()?.search(&term).await?;
                if json {
                    return json_out(&data);
                }
                for m in &data.grids {
                    line!("grid     {:<40} {}   {}", m.id, m.provider, m.name);
                }
                for id in &data.bufkit {
                    line!("bufkit   {id:<40} Iowa State station soundings");
                }
                for id in &data.mos {
                    let provider = if id.starts_with("mosmix-") || id.starts_with("dmo-") {
                        "DWD"
                    } else {
                        "Iowa State"
                    };
                    line!("mos      {id:<40} {provider} station guidance");
                }
                for warning in &data.warnings {
                    eprintln!("Catalog unavailable  {warning}");
                }
                for entry in data
                    .arco
                    .iter()
                    .copied()
                    .chain(data.seasonal.iter().copied())
                    .chain(data.weatherbench.iter().map(String::as_str))
                {
                    line!("zarr     {entry:<40} browse with 'zarr {entry}'");
                }
                for d in &data.geosphere {
                    line!("geosphere {:<39} Austria {}", d.id, d.mode.name());
                }
                for c in &data.collections {
                    let modes = c
                        .layouts
                        .iter()
                        .map(|v| match v {
                            Layout::Variable => "variable",
                            Layout::Spatial => "spatial",
                        })
                        .collect::<Vec<_>>();
                    line!("om       {:<40} {}", c.id, modes.join(", "));
                }
                for a in &data.archive_prefixes {
                    line!("history  {a:<40} check variables with 'history {a}'");
                }
                for p in &data.point_selectors {
                    let names = p.services.iter().map(|s| s.name()).collect::<Vec<_>>();
                    line!("point    {:<40} {}", p.id, names.join(", "));
                }
                line!(
                    "{} grid entries, {} live OM collections, {} archive prefixes, {} suggested API IDs, {} Zarr sources, {} GeoSphere datasets, {} BUFKIT station models, {} MOS products. Coverage overlaps.",
                    data.grids.len(),
                    data.collections.len(),
                    data.archive_prefixes.len(),
                    data.point_selectors.len(),
                    data.weatherbench.len() + data.arco.len() + data.seasonal.len(),
                    data.geosphere.len(),
                    data.bufkit.len(),
                    data.mos.len()
                );
                return Ok(());
            }
            if let Some(api) = point {
                let ids: Vec<_> = Service::from(api)
                    .models()
                    .iter()
                    .filter(|s| s.contains(&term))
                    .collect();
                if json {
                    return json_out(&ids);
                }
                for s in ids {
                    line!("{s}");
                }
            } else {
                let list: Vec<_> = models()
                    .iter()
                    .filter(|m| {
                        [m.id, m.name, m.provider]
                            .iter()
                            .chain(m.aliases)
                            .any(|s| s.to_lowercase().contains(&term))
                    })
                    .collect();
                if json {
                    return json_out(&list);
                }
                line!("{:<18} {:<12} {:<11} NAME", "MODEL", "PROVIDER", "PRODUCTS");
                for m in &list {
                    line!(
                        "{:<18} {:<12} {:<11} {}{}",
                        m.id,
                        m.provider,
                        m.products.len(),
                        m.name,
                        if m.archive { " (archive)" } else { "" }
                    );
                }
                line!(
                    "{} grid entries. Use 'oxinwp show <model>' for options.",
                    list.len()
                );
            }
        }
        Discovery(Show { model: id }) => {
            let m = model(&id)?;
            if json {
                let mut data = serde_json::to_value(m)?;
                for &product in m.products {
                    if !m.variables(product).is_empty() {
                        data["variables"][product] = json!(m.variables(product));
                    }
                    if !m.pressure_levels(product).is_empty() {
                        data["levels_hpa"][product] = json!(m.pressure_levels(product));
                    }
                }
                return json_out(&data);
            }
            line!("{}   {}   {}", m.id, m.name, m.provider);
            if m.archive {
                line!("Archived data. Supply --run.");
            }
            let cycles = if m.cycle_minutes < 60 {
                format!("Every {} minutes", m.cycle_minutes)
            } else if m.cycles.is_empty() {
                "Hourly".into()
            } else {
                m.cycles
                    .iter()
                    .map(|c| format!("{c:02}"))
                    .collect::<Vec<_>>()
                    .join(", ")
            };
            line!("Runs UTC      {cycles}");
            if m.max_hour > 0 {
                line!(
                    "Leads         {}..{} h, step {} h (varies by product and cycle)",
                    m.first_hour,
                    m.max_hour,
                    m.step
                );
            } else {
                line!("Leads         Use -f 0 for the run file");
            }
            line!(
                "Products      {} (default {})",
                m.products.join(", "),
                m.products[0]
            );
            if !m.options.is_empty() {
                line!("Options       --{}", m.options.join(" --"));
            }
            if !m.aliases.is_empty() {
                line!("Aliases       {}", m.aliases.join(", "));
            }
            for &product in m.products {
                if !m.variables(product).is_empty() {
                    line!("{product} fields  {}", m.variables(product).join(", "));
                }
                if !m.pressure_levels(product).is_empty() {
                    line!("Levels (hPa)  {:?}", m.pressure_levels(product));
                }
            }
            if !m.notes.is_empty() {
                line!("{}", m.notes);
            }
            line!("{}", m.docs);
        }
        Discovery(Urls(t)) => {
            ensure!(
                t.dated(),
                "provide --run or --valid to resolve offline, or use 'latest'"
            );
            let q = t.query()?.normalized()?;
            let sources = t.sources(&q)?;
            if json {
                return json_out(
                    &json!({"query":q,"valid_time":q.valid_time()?,"sources":sources}),
                );
            }
            for s in sources {
                line!("{:<10} {}", s.name, s.url);
                if let Some(body) = s.stac {
                    line!("  POST     {body}");
                }
                if let Some(index) = s.index {
                    line!("  index    {index}");
                }
            }
        }
        Discovery(Latest { target: t, indexed }) => {
            ensure!(
                t.valid.is_none(),
                "latest uses an upper bound, supply --run"
            );
            let q = t.query()?;
            let (q, a) = http()?
                .latest(&q, q.run, t.attempts, t.source.as_deref(), indexed)
                .await?;
            if json {
                return json_out(&json!({"query":q,"valid_time":q.valid_time()?,"availability":a}));
            }
            line!(
                "{} {}  {}  f{:03}  valid {}",
                q.model,
                q.run_id(),
                q.product,
                q.hour,
                q.valid_time()?
            );
            line!("{}  {}", a.source.name, a.source.url);
        }
        Delivery(Probe(t)) => {
            let c = http()?;
            let q = t.resolve(&c, false).await?;
            let sources = t.sources(&q)?;
            let mut found = false;
            let mut reports = vec![];
            for s in sources {
                match c.probe(&s).await {
                    Ok(a) => {
                        found = true;
                        if !json {
                            line!(
                                "{:<10} available  {}  ranges={}",
                                s.name,
                                a.bytes
                                    .map(|n| format!("{n} bytes"))
                                    .unwrap_or_else(|| "size unknown".into()),
                                a.ranges
                            );
                        }
                        reports.push(json!(a));
                    }
                    Err(e) => {
                        if !json {
                            line!("{:<10} unavailable  {e:#}", s.name);
                        }
                        reports.push(json!({"source":s,"error":format!("{e:#}")}));
                    }
                }
            }
            if json {
                json_out(&json!({"query":q,"mirrors":reports}))?;
            }
            ensure!(found, "no available mirrors");
        }
        Delivery(Inventory { target: t, pattern }) => {
            let c = http()?;
            let q = t.resolve(&c, true).await?;
            let (s, inv) = c.inventory(&t.sources(&q)?).await?;
            let fields = inv.select(pattern.as_deref().unwrap_or(""))?;
            if json {
                return json_out(&json!({"query":q,"source":s,"fields":fields}));
            }
            for field in fields {
                line!("{}", field.description);
            }
        }
        Delivery(Plan { target: t, pattern }) => {
            let c = http()?;
            let q = t.resolve(&c, true).await?;
            let (s, inv) = c.inventory(&t.sources(&q)?).await?;
            let p = inv.plan(&pattern)?;
            if json {
                return json_out(&json!({"query":q,"source":s,"plan":p}));
            }
            line!(
                "{} matching fields in {} HTTP ranges on {}  {}",
                p.matches,
                p.ranges.len(),
                s.name,
                p.bytes
                    .map(|n| format!("{n} bytes"))
                    .unwrap_or_else(|| "final range extends to EOF".into())
            );
            for r in p.ranges {
                line!("{}", r.header());
            }
        }
        Delivery(Fetch {
            target: t,
            options: o,
            output,
        }) => {
            ensure!(
                !o.offline || t.dated(),
                "supply --run or --valid for offline access"
            );
            let c = http()?;
            let q = t.resolve(&c, o.pattern.is_some()).await?;
            let sources = t.sources(&q)?;
            let output = match output {
                Some(p) => p,
                None => default_output(Path::new("data"), &q, &sources[0], o.pattern.as_deref())?,
            };
            let saved = c.fetch(&sources, output, &o.download()).await?;
            if json {
                return json_out(&saved);
            }
            print_saved(&saved)?;
        }
        Delivery(Get {
            url,
            run,
            hour,
            output,
            index,
            format,
            options: o,
        }) => {
            let mut s = Source::new("direct", url).format(format.into());
            s.index = index;
            if let Some(run) = run {
                s = s.at(run, hour.unwrap_or_default())?;
            } else {
                ensure!(
                    !std::iter::once(&s.url)
                        .chain(&s.index)
                        .any(|v| v.contains(['{', '}'])),
                    "supply --run for a URL template"
                );
            }
            let saved = http()?.fetch(&[s], output, &o.download()).await?;
            if json {
                return json_out(&saved);
            }
            print_saved(&saved)?;
        }
        Delivery(Batch {
            target: t,
            options: o,
            hours,
            runs,
            members,
            max_total_bytes,
            dry_run,
            directory,
        }) => {
            ensure!(
                !o.offline || t.dated() || runs.is_some(),
                "supply --run, --runs or --valid for offline access"
            );
            let schedule = batch::Schedule::new(
                &t,
                runs.as_deref(),
                members.as_deref(),
                parse_hours(&hours)?,
            )?;
            let c = http()?;
            let c = if max_total_bytes == 0 {
                c
            } else {
                c.with_download_budget(max_total_bytes)
            };
            let opts = o.download();
            let tasks = schedule
                .plan(&c, t, &directory, o.pattern.as_deref())
                .await?;
            if dry_run {
                let estimate = preview::batch(&c, &tasks, &opts, max_total_bytes, cli.jobs).await?;
                if json {
                    return json_out(&estimate);
                }
                for (row, task) in estimate.files.iter().zip(&tasks) {
                    let size = row
                        .new_bytes
                        .map(|n| format!("{n} bytes"))
                        .unwrap_or_else(|| "size unknown".into());
                    line!(
                        "{}  {}  {}  {}{}",
                        task.label(),
                        row.source,
                        row.path.display(),
                        size,
                        if row.cached { " (verified cache)" } else { "" }
                    );
                }
                line!(
                    "Dry run   {} known new bytes   {} unknown sizes   {}",
                    estimate.known_bytes,
                    estimate.unknown_sizes,
                    match estimate.within_limits {
                        Some(true) => "within limits",
                        Some(false) => "exceeds limits",
                        None => "total size unknown",
                    }
                );
                return Ok(());
            }
            let mut results = stream::iter(tasks.iter().enumerate())
                .map(|(index, file)| {
                    let task = c.fetch(&file.sources, &file.path, &opts);
                    async move { (index, file, task.await) }
                })
                .buffer_unordered(cli.jobs);
            let mut reports = vec![serde_json::Value::Null; tasks.len()];
            let mut failures = 0;
            while let Some((index, file, result)) = results.next().await {
                reports[index] = match result {
                    Ok(saved) => {
                        if !json {
                            line!("{}", file.label());
                            print_saved(&saved)?;
                        }
                        json!({"hours":file.hours,"requests":file.requests,"result":saved})
                    }
                    Err(e) => {
                        failures += file.requests.len();
                        if !json {
                            eprintln!("{}  {e:#}", file.label());
                        }
                        json!({"hours":file.hours,"requests":file.requests,"error":format!("{e:#}")})
                    }
                };
            }
            if json {
                json_out(&reports)?;
            }
            ensure!(failures == 0, "{failures} forecast requests failed");
        }
        Remote(Grib {
            target: t,
            pattern,
            message,
            sparse,
            subfield,
            index,
            lat,
            lon,
            points,
            profile,
            gefs_pair,
            analysis,
            max_bytes,
        }) => {
            if gefs_pair {
                let client = http()?;
                let q = t.resolve(&client, true).await?;
                let (p, transfers) = client
                    .gefs_profile(
                        &q,
                        t.source.as_deref(),
                        lat.context("missing --lat")?,
                        lon.context("missing --lon")?,
                        max_bytes,
                    )
                    .await?;
                if !json {
                    for transfer in &transfers {
                        line!("{}    {} GRIB bytes", transfer.url, transfer.bytes);
                    }
                }
                return print_profile(p, analysis, json, Some(json!(transfers)), None);
            }
            ensure!(
                profile || !analysis.requested(),
                "supply --profile for vertical analysis"
            );
            let selection = match (pattern.as_deref(), message) {
                (Some(s), None) => grid::Selection::Fields(s),
                (None, Some(n)) => grid::Selection::Message(n),
                _ => anyhow::bail!("use --match or --message"),
            };
            let sites: Option<Vec<grid::Location>> = match (lat, lon, points) {
                (Some(latitude), Some(longitude), None) => Some(vec![grid::Location {
                    id: "point".into(),
                    latitude,
                    longitude,
                }]),
                (None, None, Some(path)) => Some(serde_json::from_reader(io::BufReader::new(
                    std::fs::File::open(path)?,
                ))?),
                (None, None, None) => None,
                _ => anyhow::bail!("supply both --lat and --lon, or --points"),
            };
            if let Some(locations) = &sites {
                grid::validate_locations(locations)?;
            }
            ensure!(
                !sparse || sites.is_some(),
                "supply --lat and --lon or --points for --sparse"
            );
            let client = http()?;
            let sources =
                grib_sources(&client, t, index, pattern.is_some(), sites.as_deref()).await?;
            if sparse {
                let report = client
                    .grib_sparse(
                        &sources,
                        selection,
                        subfield.unwrap_or(1),
                        sites.as_deref().context("missing sample locations")?,
                        max_bytes,
                    )
                    .await?;
                if json {
                    return json_out(&report);
                }
                let t = &report.transfer;
                line!(
                    "{}    {} of {} GRIB bytes    {} data requests    subfield {}",
                    t.source,
                    t.bytes,
                    t.object_bytes,
                    t.requests,
                    report.subfield
                );
                return print_sites(report.fields);
            }
            let data = client.grib(&sources, selection, max_bytes).await?;
            let transfer = &data.transfer;
            if !json {
                line!(
                    "{}    {} of {} GRIB bytes    {} data requests",
                    transfer.source,
                    transfer.bytes,
                    transfer.object_bytes,
                    transfer.requests
                );
            }
            if let Some(locations) = sites {
                if profile {
                    let p = data.profile(locations[0].latitude, locations[0].longitude)?;
                    print_profile(p, analysis, json, Some(json!(transfer)), None)?;
                } else {
                    let fields = data.sample_many(&locations)?;
                    if json {
                        return json_out(&GribFields { transfer, fields });
                    }
                    print_sites(fields)?;
                }
            } else {
                let fields = data.inspect();
                if json {
                    return json_out(&GribFields { transfer, fields });
                }
                print_fields(fields)?;
            }
        }
        Remote(Ndfd {
            product,
            variable,
            run,
            as_of,
            message,
            valid,
            lat,
            lon,
            points,
            max_bytes,
        }) => {
            let locations = if let Some(path) = points {
                let sites: Vec<grid::Location> =
                    serde_json::from_reader(io::BufReader::new(std::fs::File::open(path)?))?;
                grid::validate_locations(&sites)?;
                sites
            } else if let Some((latitude, longitude)) = lat.zip(lon) {
                vec![grid::Location {
                    id: "point".into(),
                    latitude,
                    longitude,
                }]
            } else {
                vec![]
            };
            let selection = grid::NdfdQuery {
                product: &product,
                variable: &variable,
                run,
                as_of,
                message,
                valid,
            };
            let report = http()?.ndfd(&selection, &locations, max_bytes).await?;
            if json {
                return json_out(&report);
            }
            line!(
                "NDFD {} {}  issue {}  {} of {} bytes",
                report.product,
                report.variable,
                report.issue,
                report.transfer.bytes,
                report.transfer.object_bytes
            );
            if locations.is_empty() {
                print_fields(report.fields.into_iter().map(|f| f.metadata).collect())?;
            } else {
                print_sites(report.fields)?;
            }
        }
        Remote(Arl {
            target: t,
            slot,
            time,
            field,
            z,
            lat,
            lon,
            points,
            cell,
            verify_field,
            max_bytes,
        }) => {
            use oxidize_nwp::arl::{self, Selection};
            let locations = if let Some(path) = points {
                serde_json::from_reader(io::BufReader::new(std::fs::File::open(path)?))?
            } else if let Some((latitude, longitude)) = lat.zip(lon) {
                vec![grid::Location {
                    id: "point".into(),
                    latitude,
                    longitude,
                }]
            } else {
                vec![]
            };
            let mut select = Selection {
                slot,
                valid_time: time,
                locations,
                cells: cell.into_iter().collect(),
                fields: arl::fields(&field, &z)?,
                verify: verify_field,
            };
            let report = if Path::new(&t.model).is_file() {
                t.plain_input()?;
                arl::read(&t.model, &select, max_bytes).await?
            } else if t.model.starts_with("https://") || t.model.starts_with("http://") {
                t.plain_input()?;
                let src = Source::new("direct", t.model).format(Format::Arl);
                http()?.arl(&[src], &select, max_bytes).await?
            } else {
                let client = http()?;
                let query = t.resolve(&client, false).await?;
                select.select_forecast(&query)?;
                client.arl(&t.sources(&query)?, &select, max_bytes).await?
            };
            if json {
                return json_out(&report);
            }
            let idx = &report.index;
            line!(
                "{}  {}  slot {} of {} (zero-based)  {} × {}  vertical type {}",
                idx.model,
                idx.valid_time,
                report.slot,
                report.slots,
                idx.grid.width,
                idx.grid.height,
                idx.vertical_type
            );
            if report.fields.is_empty() {
                for lev in &idx.levels {
                    line!(
                        "{:3}  {:>10}  {}",
                        lev.index,
                        lev.coordinate,
                        lev.fields
                            .iter()
                            .map(|f| f.name.as_str())
                            .collect::<Vec<_>>()
                            .join(" ")
                    );
                }
            } else {
                for field in &report.fields {
                    for p in &field.points {
                        let xy = p
                            .latitude
                            .zip(p.longitude)
                            .map(|(y, x)| format!("  {y:.6},{x:.6}"))
                            .unwrap_or_default();
                        line!(
                            "{}  z={} ({})  {}  cell {},{}{}  {}{}",
                            field.name,
                            field.level_index,
                            field.coordinate,
                            p.id,
                            p.column,
                            p.row,
                            xy,
                            p.value,
                            if field.checksum_verified {
                                "  checksum verified"
                            } else {
                                ""
                            }
                        );
                    }
                }
            }
            line!(
                "{}  {} of {} bytes in {} reads",
                report.transfer.source,
                report.transfer.bytes,
                report.transfer.object_bytes,
                report.transfer.requests
            );
        }
        Remote(Grads {
            target: t,
            field,
            z,
            lat,
            lon,
        }) => {
            let client = http()?;
            let query = t.resolve(&client, false).await?;
            t.sources(&query)?;
            let selection = field
                .as_deref()
                .zip(lat)
                .zip(lon)
                .map(|((name, y), x)| (name, z.unwrap_or(0), y, x));
            let report = client.grads(&query, selection).await?;
            if json {
                return json_out(&report);
            }
            line!(
                "{}   {} × {}   {}",
                report.valid_time,
                report.width,
                report.height,
                report.descriptor
            );
            if let Some(s) = report.sample {
                let value = s
                    .value
                    .map(|x| x.to_string())
                    .unwrap_or_else(|| "missing".into());
                let level = s
                    .level
                    .map(|x| format!(" at level {x}"))
                    .unwrap_or_default();
                line!(
                    "{}{}  ({}, {})  {}   4 of {} data bytes",
                    s.field,
                    level,
                    s.latitude,
                    s.longitude,
                    value,
                    s.object_bytes
                );
            } else {
                for f in report.fields {
                    line!("{:14} {:>3}  {}", f.name, f.levels, f.description);
                }
                line!("Vertical coordinates  {:?}", report.levels);
            }
        }
        Remote(Reanalysis {
            model,
            product,
            variable,
            level,
            field,
            vertical,
            lat,
            lon,
            start,
            end,
            max_bytes,
        }) => {
            let request = netcdf::Reanalysis {
                model,
                product,
                variable,
                level,
                field,
                vertical,
                latitude: lat,
                longitude: lon,
                start,
                end,
            };
            let result = http()?.reanalysis(&request, max_bytes).await?;
            if json {
                return json_out(&result);
            }
            line!(
                "{}  {}  {:.5},{:.5}    {} bytes    {} files",
                result.field,
                result.units.as_deref().unwrap_or(""),
                result.latitude,
                result.longitude,
                result.bytes,
                result.files.len()
            );
            line!(
                "{:<20} {:>14}    Value",
                "UTC",
                result.vertical_units.as_deref().unwrap_or("Level")
            );
            let show = |x: Option<f64>| x.map_or_else(|| "-".to_string(), |v| v.to_string());
            for r in result.observations {
                line!(
                    "{} {:>14}    {}",
                    r.time.format("%Y-%m-%dT%H:%M:%SZ"),
                    show(r.vertical),
                    show(r.value)
                );
            }
        }
        Remote(Nc {
            target: mut t,
            field,
            select,
            lat,
            lon,
            points,
            values,
            max_bytes,
        }) => {
            let mut selection = field.map(|name| {
                if let Ok(m) = model(&t.model)
                    && !Path::new(&t.model).is_file()
                {
                    let (product, variable) = m.netcdf_field(&t.product, &name);
                    t.variable = m.netcdf_variable(product, &t.variable, variable).to_owned();
                    let selection = netcdf::Selection::new(variable);
                    t.product = product.to_owned();
                    selection
                } else {
                    netcdf::Selection::new(name)
                }
            });
            if let Some(q) = selection.take() {
                let mut q = select.iter().try_fold(q, |q, range| q.parse_range(range))?;
                q.values = values;
                q.point = lat.zip(lon);
                selection = Some(q);
            }
            let sites = if let Some(path) = points {
                let sites: Vec<grid::Location> =
                    serde_json::from_reader(io::BufReader::new(std::fs::File::open(path)?))?;
                grid::validate_locations(&sites)?;
                Some((
                    selection.as_ref().context("--points requires --field")?,
                    sites,
                ))
            } else {
                None
            };
            let url = t.model.starts_with("https://") || t.model.starts_with("http://");
            if !url && Path::new(&t.model).is_file() {
                t.plain_input()?;
                if let Some((q, list)) = sites {
                    return print_nc_sites(&netcdf::read_points(t.model, q, &list)?, json);
                }
                return print_netcdf(&netcdf::read(t.model, selection.as_ref())?, json);
            }
            let client = http()?;
            if !url {
                if let Some((_, list)) = &sites {
                    t.select_region(list)?;
                } else if let Some((latitude, longitude)) = lat.zip(lon) {
                    t.select_region(&[grid::Location {
                        id: "point".into(),
                        latitude,
                        longitude,
                    }])?;
                }
            }
            let src = if url {
                t.plain_input()?;
                let path = t.model.split(['?', '#']).next().unwrap_or_default();
                let format = if path.ends_with(".nc.zip") {
                    Format::ZipNetcdf
                } else if path.ends_with(".gz") {
                    Format::GzipNetcdf
                } else {
                    Format::Netcdf
                };
                Source::new("direct", t.model).format(format)
            } else if !t.dated() {
                let q = t.query()?;
                client
                    .latest(&q, q.run, t.attempts, t.source.as_deref(), false)
                    .await?
                    .1
                    .source
            } else {
                let q = t.query()?.normalized()?;
                client.netcdf_source(t.sources(&q)?).await?
            };
            if let Some((q, list)) = sites {
                let report = client.netcdf_points(&src, q, &list, max_bytes).await?;
                return print_nc_sites(&report, json);
            }
            let report = client.netcdf(&src, selection.as_ref(), max_bytes).await?;
            print_netcdf(&report, json)?;
        }
        Local(Index { path, output }) => {
            let inv = grid::local_inventory(path)?;
            if let Some(path) = output {
                let parent = path
                    .parent()
                    .filter(|d| !d.as_os_str().is_empty())
                    .unwrap_or(Path::new("."));
                let mut file = tempfile::NamedTempFile::new_in(parent)?;
                for field in &inv.fields {
                    writeln!(file, "{}", field.description)?;
                }
                file.flush()?;
                file.persist_noclobber(path)?;
                if json {
                    return json_out(&inv.fields);
                }
                line!("{} fields indexed", inv.fields.len());
            } else if json {
                return json_out(&inv.fields);
            } else {
                for field in inv.fields {
                    line!("{}", field.description);
                }
            }
        }
        Local(Crop {
            target: t,
            index,
            bbox,
            fields,
            pattern,
            message,
            output,
            max_bytes,
            max_output_bytes,
        }) => {
            let (report, transfer) = if Path::new(&t.model).is_file() {
                t.plain_input()?;
                ensure!(
                    pattern.is_none() && message.is_none() && index.is_none(),
                    "select local fields with --fields"
                );
                (
                    grid::crop(&t.model, bbox, &fields, &output, max_output_bytes)?,
                    None,
                )
            } else {
                ensure!(
                    !output.try_exists()? && !oxidize_nwp::receipt_path(&output).try_exists()?,
                    "output or receipt already exists"
                );
                let selection = match (pattern.as_deref(), message) {
                    (Some(s), None) => grid::Selection::Fields(s),
                    (None, Some(n)) => grid::Selection::Message(n),
                    _ => anyhow::bail!(
                        "supply an existing local file or select a remote field with --match or --message"
                    ),
                };
                let client = http()?;
                let sites = bbox.sites();
                let sources =
                    grib_sources(&client, *t, index, pattern.is_some(), Some(&sites)).await?;
                let remote = client.grib(&sources, selection, max_bytes).await?;
                (
                    remote.crop(bbox, &fields, &output, max_output_bytes)?,
                    Some(remote.transfer),
                )
            };
            if json {
                return json_out(&serde_json::json!({"crop":report,"transfer":transfer}));
            }
            if let Some(t) = transfer {
                line!(
                    "{}    {} of {} GRIB bytes",
                    t.source,
                    t.bytes,
                    t.object_bytes
                );
            }
            line!(
                "{} fields, {} bytes written to {}",
                report.fields.len(),
                report.bytes,
                output.display()
            );
        }
        Local(Subset {
            path,
            pattern,
            output,
            max_bytes,
        }) => {
            let plan = grid::subset_local(path, &pattern, output, max_bytes)?;
            if json {
                return json_out(&plan);
            }
            line!(
                "{} matching fields, {} bytes",
                plan.matches,
                plan.bytes.unwrap_or_default()
            );
        }
        Local(Inspect { path }) => {
            if netcdf::is_netcdf(&path)? {
                return print_netcdf(&netcdf::read(path, None)?, json);
            }
            let fields = grid::inspect(path)?;
            if json {
                return json_out(&fields);
            }
            print_fields(fields)?;
        }
        Local(Export {
            path,
            bbox,
            fields,
            output,
        }) => {
            ensure!(!output.try_exists()?, "choose a new output path");
            let parent = output
                .parent()
                .filter(|p| !p.as_os_str().is_empty())
                .unwrap_or(Path::new("."));
            let mut temp = tempfile::NamedTempFile::new_in(parent)?;
            let ext = output
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or_default()
                .to_ascii_lowercase();
            if matches!(ext.as_str(), "arrow" | "ipc" | "parquet") {
                #[cfg(not(feature = "columnar"))]
                anyhow::bail!("build oxinwp with --features columnar to write Arrow or Parquet");
                #[cfg(feature = "columnar")]
                {
                    use oxidize_nwp::columnar::{self, Format};
                    let kind = if ext == "parquet" {
                        Format::Parquet
                    } else {
                        Format::Arrow
                    };
                    let rows = columnar::export(&path, bbox, &fields, temp.as_file_mut(), kind)?;
                    temp.persist_noclobber(&output)?;
                    if json {
                        return json_out(&json!({"path":output,"rows":rows}));
                    }
                    line!("Saved  {}  {rows} rows", output.display());
                    return Ok(());
                }
            }
            let mut w = io::BufWriter::new(temp.as_file_mut());
            writeln!(
                w,
                "field,variable,level_type,level,reference_time,valid_time,row,column,latitude,longitude,value"
            )?;
            let mut last = 0;
            let mut prefix = String::new();
            let rows = grid::visit_cells(&path, bbox, &fields, |m, cell, v| {
                if last != m.field {
                    last = m.field;
                    prefix = format!(
                        "{},{},{},{},{},{}",
                        m.field,
                        m.variable,
                        m.level_type.map(|n| n.to_string()).unwrap_or_default(),
                        m.level.map(|n| n.to_string()).unwrap_or_default(),
                        m.reference_time,
                        m.valid_time.as_deref().unwrap_or_default()
                    );
                }
                write!(
                    w,
                    "{prefix},{},{},{:.7},{:.7},",
                    cell.row, cell.column, cell.latitude, cell.longitude
                )?;
                if let Some(value) = v {
                    write!(w, "{value}")?;
                }
                writeln!(w)?;
                Ok(())
            })?;
            w.flush()?;
            drop(w);
            temp.persist_noclobber(&output)?;
            if json {
                return json_out(&json!({"path":output,"rows":rows}));
            }
            line!("Saved  {}  {rows} rows", output.display());
        }
        Local(Stats { path }) => {
            let rows = grid::stats(path)?;
            if json {
                return json_out(&rows);
            }
            for r in rows {
                let show = |x: Option<f64>| x.map_or_else(|| "-".into(), |x| format!("{x:.5}"));
                line!(
                    "{:>4}  {:<12} {:<13} min={}  mean={}  max={}  missing={}",
                    r.metadata.field,
                    r.metadata.variable,
                    level(&r.metadata),
                    show(r.min.map(f64::from)),
                    show(r.mean),
                    show(r.max.map(f64::from)),
                    r.missing
                );
            }
        }
        Local(Profile {
            path,
            lat,
            lon,
            analysis,
        }) => {
            let p = grid::profile(path, lat, lon)?;
            print_profile(p, analysis, json, None, None)?;
        }
        Local(Sample {
            path,
            points: Some(file),
            ..
        }) => {
            let locations: Vec<grid::Location> =
                serde_json::from_reader(std::io::BufReader::new(std::fs::File::open(file)?))?;
            let fields = grid::sample_many(path, &locations)?;
            if json {
                return json_out(&fields);
            }
            print_sites(fields)?;
        }
        Local(Sample {
            path,
            lat: Some(lat),
            lon: Some(lon),
            ..
        }) => {
            let rows = grid::sample(path, lat, lon)?;
            if json {
                return json_out(&rows);
            }
            for row in rows {
                line!(
                    "{:>4}  {:<12} {:<13} {:<12}  {:.5},{:.5}  {}",
                    row.metadata.field,
                    row.metadata.variable,
                    level(&row.metadata),
                    row.value
                        .map(|v| v.to_string())
                        .unwrap_or_else(|| "missing".into()),
                    row.latitude,
                    row.longitude,
                    row.metadata.valid_time.unwrap_or_default()
                );
            }
        }
        Local(Sample { .. }) => anyhow::bail!("supply --lat and --lon, or --points"),
        Local(Verify { path }) => {
            let r = verify(&path)?;
            if json {
                return json_out(&r);
            }
            line!(
                "Verified {}  {} bytes  BLAKE3 {}",
                path.display(),
                r.bytes,
                r.blake3
            );
        }
        Local(Unpack {
            path,
            output,
            max_bytes,
        }) => {
            let n = unpack(&path, &output, max_bytes)?;
            if json {
                return json_out(&json!({"bytes":n,"path":output}));
            }
            line!("Saved {}  {n} bytes", output.display());
        }
        Services(Point {
            lat,
            lon,
            api,
            mut models,
            mut hourly,
            days,
            start,
            run,
            summary,
            above,
        }) => {
            if hourly.is_empty() {
                hourly.push(
                    match api {
                        Api::Marine => "wave_height",
                        Api::AirQuality => "pm2_5",
                        _ => "temperature_2m",
                    }
                    .into(),
                );
            }
            if models.is_empty() {
                models.push(
                    match api {
                        Api::Ensemble => "ncep_gefs025",
                        Api::Seasonal => "ecmwf_seasonal_seamless",
                        Api::AirQuality => "auto",
                        Api::SingleRun => "ecmwf_ifs",
                        _ => "best_match",
                    }
                    .into(),
                );
            }
            let query = PointQuery {
                latitude: lat,
                longitude: lon,
                service: api.into(),
                models,
                hourly,
                days,
                start,
                run,
            };
            ensure!(
                !summary || query.hourly.len() == 1,
                "choose one --hourly variable for a summary"
            );
            ensure!(above.is_none_or(f64::is_finite), "threshold must be finite");
            let value = http()?.point(&query).await?;
            if !json
                && let Some(series) = value["missing_series"].as_array()
                && !series.is_empty()
            {
                eprintln!(
                    "No data at this location and time for {}",
                    series
                        .iter()
                        .filter_map(|v| v.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            if summary {
                let dist = oxidize_nwp::point::summarize(&value, &query.hourly[0], above)?;
                if json {
                    return json_out(&dist);
                }
                line!(
                    "{}  {}  {} series",
                    dist.variable,
                    dist.unit,
                    dist.series.len()
                );
                let extra = above.map(|t| format!("\t% > {t}")).unwrap_or_default();
                line!("UTC\tcount\tmin\tp10\tmedian\tmean\tp90\tmax{extra}");
                for r in dist.rows {
                    let show = |x: Option<f64>| x.map_or_else(|| "-".into(), |x| format!("{x:.2}"));
                    let mut cells = vec![
                        r.time,
                        r.count.to_string(),
                        show(r.min),
                        show(r.p10),
                        show(r.median),
                        show(r.mean),
                        show(r.p90),
                        show(r.max),
                    ];
                    if above.is_some() {
                        cells.push(show(r.above_percent));
                    }
                    line!("{}", cells.join("\t"));
                }
                line!("{}", dist.attribution);
                return Ok(());
            }
            if json {
                return json_out(&value);
            }
            let table = value["hourly"].as_object().unwrap();
            let cols: Vec<_> = table.keys().filter(|k| *k != "time").collect();
            line!(
                "UTC\t{}",
                cols.iter()
                    .map(|k| format!(
                        "{} ({})",
                        k,
                        value["hourly_units"][k].as_str().unwrap_or("")
                    ))
                    .collect::<Vec<_>>()
                    .join("\t")
            );
            for (i, t) in table["time"].as_array().unwrap().iter().enumerate() {
                line!(
                    "{}\t{}",
                    t.as_str().unwrap_or_default(),
                    cols.iter()
                        .map(|k| table[*k][i].to_string())
                        .collect::<Vec<_>>()
                        .join("\t")
                );
            }
            line!("{}", value["attribution"].as_str().unwrap_or_default());
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn cli_is_consistent() {
        use clap::CommandFactory;
        Cli::command().debug_assert();
    }
    #[tokio::test]
    async fn batch_groups_multi_hour_files() {
        for (id, groups) in [("arome", 2), ("msm", 1), ("gfs", 4)] {
            let Command::Delivery(DeliveryCommand::Batch {
                target,
                hours,
                directory,
                ..
            }) = Cli::parse_from([
                "oxinwp",
                "batch",
                id,
                "-r",
                "2026121800",
                "--hours",
                "0..9:3",
            ])
            .command
            else {
                unreachable!()
            };
            let files = batch::Schedule::new(&target, None, None, parse_hours(&hours).unwrap())
                .unwrap()
                .plan(&Client::new(1).unwrap(), target, &directory, None)
                .await
                .unwrap();
            assert_eq!(files.len(), groups);
            assert_eq!(
                files.into_iter().flat_map(|f| f.hours).collect::<Vec<_>>(),
                [0, 3, 6, 9]
            );
        }
    }
    #[test]
    fn utc_and_leads() {
        assert_eq!(
            parse_time("2025010100").unwrap(),
            parse_time("2025-01-01T08:00:00+08:00").unwrap()
        );
        assert!(parse_time("2025022906").is_err());
        assert_eq!(parse_hours("3,0..9:3,10").unwrap(), [0, 3, 6, 9, 10]);
        for bad in ["", "5..1", "2..5:0", "x"] {
            assert!(parse_hours(bad).is_err());
        }
    }
}
