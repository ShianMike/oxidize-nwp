//! Regenerate the reference with `cargo run --quiet --example catalog > docs/catalog.md`.
use oxidize_nwp::{Model, models, point::Service};
use std::collections::BTreeMap;

fn cycles(m: &Model) -> String {
    if m.cycle_minutes < 60 {
        return format!("Every {} min", m.cycle_minutes);
    }
    if m.cycles.is_empty() {
        return "Hourly".into();
    }
    m.cycles
        .iter()
        .map(|h| format!("{h:02}"))
        .collect::<Vec<_>>()
        .join(" ")
}
fn codes(values: &[&str]) -> String {
    values
        .iter()
        .map(|v| format!("`{v}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
fn main() {
    let mut providers: BTreeMap<_, Vec<_>> = BTreeMap::new();
    for m in models() {
        providers.entry(m.provider).or_default().push(m);
    }
    let total: usize = models().iter().map(|m| m.products.len()).sum();
    println!("# Grid catalog\n");
    println!(
        "The library contains {} grid entries and {total} products. A grid entry may describe a region, forecast range, archive or configuration of a model. The first product in each row is the default. Click a model name for provider information.\n",
        models().len()
    );
    println!(
        "Run `oxinwp show MODEL` for options and `oxinwp urls MODEL -r YYYYMMDDHH` for resolved sources. Times are UTC. Archived entries need a date. Lead ranges are outer limits across products and cycles. A single file can hold many forecast hours. Confirm publication with `probe` or `latest`.\n"
    );
    println!(
        "Search across these products, [BUFKIT station models](sources.md#station-soundings), [station guidance](sources.md#station-guidance), the point API, ARCO-ERA5, [SEAS5 and IFS 46-day stores](sources.md#seasonal-and-subseasonal-forecasts), WeatherBench, [GeoSphere Austria](sources.md#geosphere-austria) and the [Open-Meteo public database](https://registry.opendata.aws/open-meteo/) with `oxinwp models --all TERM`. Use `om`, `om --spatial` and `history` to browse variable files, spatial files and archive directories. These lists update independently. See the [examples and coverage limits](sources.md#dynamic-grid-collections).\n"
    );
    for (provider, items) in providers {
        println!("## {provider}\n");
        println!("| ID | Name | UTC cycles | Lead hours | Products |");
        println!("| --- | --- | --- | --- | --- |");
        for m in items {
            let archive = if m.archive { " (archive)" } else { "" };
            let leads = if m.max_hour == 0 {
                "0".into()
            } else {
                format!("{}–{} / {} h", m.first_hour, m.max_hour, m.step)
            };
            println!(
                "| `{}` | [{}]({}){} | {} | {} | {} |",
                m.id,
                m.name,
                m.docs,
                archive,
                cycles(m),
                leads,
                codes(m.products)
            );
        }
        println!();
    }
    println!("## Point time series\n");
    println!(
        "These identifiers are suggestions for the [Open-Meteo API](https://open-meteo.com/en/docs). Several identify blends, ensemble statistics or regions. The CLI accepts new provider identifiers as they become available. Each service has its own geographic coverage, variables and time limits. See [terms of use](https://open-meteo.com/en/terms)."
    );
    println!(
        "\nHistorical and single-run requests use forecast identifiers. Region and date determine which series have values."
    );
    for (s, name) in [
        (Service::Forecast, "forecast"),
        (Service::Ensemble, "ensemble"),
        (Service::Marine, "marine"),
        (Service::Seasonal, "seasonal"),
        (Service::AirQuality, "air-quality"),
        (Service::Reanalysis, "reanalysis"),
    ] {
        println!("\n### `--api {name}`\n\n{}", codes(s.models()));
    }
}
