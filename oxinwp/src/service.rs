//! Read-only local service. No caller-supplied URLs, file paths, or CORS.
use crate::args::parse_time;
use anyhow::{Context, Result, ensure};
use chrono::Utc;
use oxidize_nwp::{Client, Query, grid, model, models, om};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use tiny_http::{Header, Method, Request, Response, Server};
use tokio::task::JoinSet;

async fn route(client: &Client, url: &str) -> Result<Value> {
    ensure!(url.len() <= 4096, "query too long");
    let (path, query) = url.split_once('?').unwrap_or((url, ""));
    let mut args = BTreeMap::new();
    for (k, v) in url::form_urlencoded::parse(query.as_bytes()) {
        ensure!(
            args.insert(k.into_owned(), v.into_owned()).is_none(),
            "repeated parameter"
        );
    }
    if path == "/v1/health" {
        ensure!(args.is_empty(), "unexpected parameter");
        return Ok(json!({"status":"ok","version":env!("CARGO_PKG_VERSION")}));
    }
    let location = match (args.remove("lat"), args.remove("lon")) {
        (None, None) => None,
        (Some(a), Some(b)) => Some((a.parse::<f64>()?, b.parse::<f64>()?)),
        _ => anyhow::bail!("supply lat and lon"),
    };
    if path == "/v1/models" {
        ensure!(args.is_empty(), "unexpected parameter");
        return match location {
            Some((y, x)) => Ok(json!(om::coverage(y, x)?)),
            None => Ok(json!(models())),
        };
    }
    if path == "/v1/zarr" {
        use oxidize_nwp::zarr::{Selection, arco_stores, seasonal_stores};
        let mut stores = arco_stores().chain(seasonal_stores());
        let Some(store) = args.remove("store") else {
            ensure!(args.is_empty() && location.is_none(), "missing store");
            return Ok(json!(stores.collect::<Vec<_>>()));
        };
        ensure!(stores.any(|name| name == store), "unknown Zarr store");
        if let Some(mode) = args.remove("runs") {
            let field = args.remove("field").context("missing field")?;
            ensure!(
                mode == "1" && args.is_empty() && location.is_none(),
                "use runs=1 with only store and field"
            );
            return Ok(json!(
                client
                    .seasonal_runs(&store, &field, 2 * 1024 * 1024)
                    .await?
            ));
        }
        let sites = args
            .remove("points")
            .map(|s| serde_json::from_str::<Vec<grid::Location>>(&s))
            .transpose()?;
        ensure!(
            location.is_some() != sites.is_some(),
            "supply either lat and lon or points"
        );
        let (lat, lon) = location.unwrap_or_default();
        let q = Selection {
            run: Some(parse_time(&args.remove("run").context("missing run")?)?),
            level: args.remove("level").map(|s| s.parse()).transpose()?,
            member: args.remove("member").map(|s| s.parse()).transpose()?,
            hour: args.remove("hour").map(|s| s.parse()).transpose()?,
            ..Selection::new(args.remove("field").context("missing field")?, lat, lon)
        };
        ensure!(args.is_empty(), "unexpected parameter");
        ensure!(
            (-90.0..=90.).contains(&lat) && (-180.0..=360.).contains(&lon),
            "invalid coordinates"
        );
        if let Some(sites) = sites {
            return Ok(json!(
                client
                    .zarr_points(&store, &q, &sites, 2 * 1024 * 1024)
                    .await?
            ));
        }
        return Ok(json!(client.zarr(&store, Some(&q), 2 * 1024 * 1024).await?));
    }
    if path == "/v1/geosphere" {
        let Some(id) = args.remove("dataset") else {
            ensure!(args.is_empty() && location.is_none(), "missing dataset");
            return Ok(json!(client.geosphere_datasets().await?));
        };
        let Some((latitude, longitude)) = location else {
            ensure!(
                args.is_empty(),
                "unexpected parameter, supply lat and lon to sample"
            );
            return Ok(json!(client.geosphere_product(&id).await?));
        };
        let q = oxidize_nwp::geosphere::Query {
            locations: vec![grid::Location {
                id: "point".into(),
                latitude,
                longitude,
            }],
            variables: args
                .remove("variable")
                .context("missing variable")?
                .split(',')
                .map(str::to_owned)
                .collect(),
            start: args
                .remove("start")
                .as_deref()
                .map(parse_time)
                .transpose()?,
            end: args.remove("end").as_deref().map(parse_time).transpose()?,
            run: args.remove("run").as_deref().map(parse_time).transpose()?,
            offset: args.remove("offset").map(|s| s.parse()).transpose()?,
            max_bytes: Some(1_048_576),
        };
        ensure!(args.is_empty(), "unexpected parameter");
        grid::validate_locations(&q.locations)?;
        let product = client.geosphere_product(&id).await?;
        return Ok(json!(client.geosphere(&product, &q).await?));
    }
    ensure!(
        matches!(path, "/v1/urls" | "/v1/latest" | "/v1/sample" | "/v1/nc"),
        "unknown endpoint"
    );
    ensure!(
        matches!(path, "/v1/sample" | "/v1/nc") || location.is_none(),
        "unexpected location"
    );
    let m = model(&args.remove("model").context("missing model")?)?;
    let product = args.remove("product").unwrap_or_default();
    let hour = args
        .remove("hour")
        .map(|x| x.parse::<u16>())
        .transpose()?
        .unwrap_or_else(|| m.first_lead(&product));
    let run = args.remove("run").as_deref().map(parse_time).transpose()?;
    let q = Query::new(m.id, run.unwrap_or_else(Utc::now), hour)
        .product(product)
        .member(args.remove("member").unwrap_or_default())
        .level(args.remove("level").unwrap_or_default())
        .region(args.remove("region").unwrap_or_default())
        .variable(args.remove("variable").unwrap_or_default());
    if path == "/v1/nc" {
        ensure!(run.is_some(), "supply run");
        let (lat, lon) = location.context("missing lat and lon")?;
        ensure!(
            (-90.0..=90.0).contains(&lat) && (-180.0..=360.0).contains(&lon),
            "invalid coordinates"
        );
        let field = args.remove("field").context("missing field")?;
        let (product, variable) = m.netcdf_field(&q.product, &field);
        let product = product.to_owned();
        let file = m
            .netcdf_variable(&product, &q.variable, variable)
            .to_owned();
        let mut selection = oxidize_nwp::netcdf::Selection::new(variable).at(lat, lon);
        let q = q.variable(file);
        if let Some(ranges) = args.remove("select") {
            for range in ranges.split(',') {
                selection = selection.parse_range(range)?;
            }
        }
        ensure!(args.is_empty(), "unexpected parameter");
        let source = client
            .netcdf_source(q.product(product).for_location(lat, lon)?.resolve()?)
            .await?;
        return Ok(json!(
            client
                .netcdf(&source, Some(&selection), 8 * 1024 * 1024)
                .await?
        ));
    }
    let pattern = args.remove("match");
    let sparse = if path == "/v1/sample" {
        args.remove("sparse")
            .map(|s| s.parse::<bool>())
            .transpose()?
            .unwrap_or(false)
    } else {
        false
    };
    let message = args
        .remove("message")
        .map(|s| s.parse::<usize>())
        .transpose()?;
    let subfield = if sparse && message.is_some() {
        args.remove("subfield")
            .map(|s| s.parse::<usize>())
            .transpose()?
            .unwrap_or(1)
    } else {
        1
    };
    ensure!((1..=128).contains(&subfield), "subfield must be 1 to 128");
    ensure!(
        args.is_empty() && ((pattern.is_none() && message.is_none()) || path == "/v1/sample"),
        "unexpected parameter"
    );
    match path {
        "/v1/urls" => {
            ensure!(run.is_some(), "supply run");
            Ok(json!(q.resolve()?))
        }
        "/v1/latest" => {
            let (q, a) = client.latest(&q, q.run, 6, None, false).await?;
            Ok(json!({"query":q,"availability":a}))
        }
        _ => {
            let (latitude, longitude) = location.context("missing lat and lon")?;
            let sites = [grid::Location {
                id: "point".into(),
                latitude,
                longitude,
            }];
            grid::validate_locations(&sites)?;
            let q = q.for_location(latitude, longitude)?;
            let selection = match (pattern.as_deref(), message) {
                (Some(s), None) if (1..=256).contains(&s.len()) => grid::Selection::Fields(s),
                (None, Some(n @ 1..=128)) => grid::Selection::Message(n),
                _ => anyhow::bail!("supply an inventory match or a message number 1 to 128"),
            };
            let q = if run.is_some() {
                q.normalized()?
            } else {
                client
                    .latest(&q, q.run, 6, None, pattern.is_some())
                    .await?
                    .0
            };
            if sparse {
                let report = client
                    .grib_sparse(&q.resolve()?, selection, subfield, &sites, 8 * 1024 * 1024)
                    .await?;
                return Ok(
                    json!({"query":q,"transfer":report.transfer,"subfield":report.subfield,"fields":report.fields}),
                );
            }
            let data = client
                .grib(&q.resolve()?, selection, 8 * 1024 * 1024)
                .await?;
            let fields = data.sample_many(&sites)?;
            Ok(json!({"query":q,"transfer":data.transfer,"fields":fields}))
        }
    }
}

async fn respond(request: Request, client: Client, port: u16) -> Result<()> {
    let host = request
        .headers()
        .iter()
        .find(|h| h.field.equiv("Host"))
        .map(|h| h.value.as_str())
        .unwrap_or_default();
    let allowed = (host == format!("127.0.0.1:{port}") || host == format!("localhost:{port}"))
        && !request.headers().iter().any(|h| {
            h.field.equiv("Origin")
                || h.field.equiv("Sec-Fetch-Site") && h.value.as_str() == "cross-site"
        });
    let (status, body) = if !allowed {
        (403, json!({"error":"local clients only"}))
    } else if request.method() != &Method::Get {
        (405, json!({"error":"GET only"}))
    } else {
        let url = request.url().to_string();
        match tokio::time::timeout(std::time::Duration::from_secs(90), route(&client, &url)).await {
            Ok(Ok(value)) => (200, value),
            Ok(Err(e)) => (400, json!({"error":format!("{e:#}")})),
            Err(_) => (504, json!({"error":"request timeout"})),
        }
    };
    let response = Response::from_data(serde_json::to_vec(&body)?)
        .with_status_code(status)
        .with_header(Header::from_bytes("Content-Type", "application/json").unwrap())
        .with_header(Header::from_bytes("Cache-Control", "no-store").unwrap());
    tokio::task::spawn_blocking(move || request.respond(response)).await??;
    Ok(())
}

pub async fn serve(client: Client, port: u16, limit: u64, jobs: usize) -> Result<()> {
    let server = Server::http(("127.0.0.1", port)).map_err(|e| anyhow::anyhow!("{e}"))?;
    let addr = server.server_addr().to_ip().context("not a TCP listener")?;
    let server = std::sync::Arc::new(server);
    eprintln!("Listening at http://{addr}");
    let mut tasks = JoinSet::new();
    let mut count = 0;
    loop {
        while tasks.len() >= jobs || (limit != 0 && count >= limit) {
            let Some(task) = tasks.join_next().await else {
                return Ok(());
            };
            if let Err(e) = task? {
                eprintln!("HTTP response failed - {e}");
            }
        }
        let receiver = server.clone();
        let request = tokio::task::spawn_blocking(move || receiver.recv()).await??;
        tasks.spawn(respond(request, client.clone(), addr.port()));
        count += 1;
    }
}

#[tokio::test]
async fn local_routes() {
    let c = Client::new(1).unwrap();
    let stores = route(&c, "/v1/zarr").await.unwrap();
    assert!(stores.as_array().unwrap().contains(&json!("arco-era5-fc")));
    assert!(stores.as_array().unwrap().contains(&json!("seas5-pl")));
    let v = route(&c, "/v1/models?lat=14&lon=121").await.unwrap();
    assert!(v["grids"].as_array().unwrap().contains(&json!("gfs")));
    let v = route(&c, "/v1/urls?model=gfs&run=2025010100&hour=6")
        .await
        .unwrap();
    assert!(v[0]["url"].as_str().unwrap().ends_with("f006"));
    for path in [
        "/v1/urls?model=gfs",
        "/v1/models?lat=0",
        "/v1/models?lat=0&lat=1&lon=2",
        "/v1/urls?model=gfs&run=2025010100&url=http://localhost",
        "/v1/urls?model=gfs&run=2025010100&message=1",
        "/v1/sample?model=gfs&lat=10&lon=20&match=TMP&message=1",
        "/v1/sample?model=gfs&lat=10&lon=20&message=0",
        "/v1/geosphere?lat=10&lon=20",
        "/v1/nc?model=gfs&field=temp&run=2025010100&lat=10&lon=20",
        "/v1/nc?model=wmop&run=2025010100&lat=10&lon=20&field=temp&url=http://localhost",
        "/v1/nc?model=wmop&run=2025010100&lat=10&lon=20&field=temp&select=time=-1",
        "/v1/nc?model=wmop&lat=10&lon=20&field=temp",
        "/v1/geosphere?dataset=inca-v1-1h-1km&url=http://localhost",
        "/v1/zarr?store=arco-era5&field=t2m&runs=1",
        "/v1/zarr?store=seas5&field=t2m&runs=1&run=2025010100",
        "/v1/zarr?store=ifs-46&field=t2m&runs=yes",
        "/v1/zarr?store=arco-era5&field=t2m&run=2025010100&points=%5B%5D",
        "/v1/zarr?store=arco-era5&field=t2m&run=2025010100&lat=0&lon=0&points=%5B%5D",
        "/v1/zarr?store=arco-era5&field=t2m&run=2025010100&points=wrong",
        "/v1/zarr?store=http://localhost&field=t2m&run=2025010100&lat=0&lon=10",
        "/v1/zarr?store=arco-era5&run=2025010100&lat=0&lon=10",
        "/v1/zarr?store=arco-era5-fc&field=tp&run=2025010106&lat=0&lon=10&url=other",
        "/v1/read?path=file",
    ] {
        assert!(route(&c, path).await.is_err());
    }
}
