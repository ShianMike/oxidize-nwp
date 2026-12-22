//! Time five independent local lookups versus one pass over the same GRIB file.
use anyhow::{Context, Result, ensure};
use oxidize_nwp::grid;
use std::time::Instant;

fn main() -> Result<()> {
    let path = std::env::args_os()
        .nth(1)
        .context("supply a global GRIB path")?;
    let sites: Vec<grid::Location> = serde_json::from_str(include_str!("locations.json"))?;
    let mut timings = [vec![], vec![]];
    for round in 0..6 {
        let mut expected = vec![];
        let mut fields = vec![];
        for mode in [round % 2, 1 - round % 2] {
            let start = Instant::now();
            if mode == 0 {
                for site in &sites {
                    expected.push(grid::sample(&path, site.latitude, site.longitude)?);
                }
            } else {
                fields = grid::sample_many(&path, &sites)?;
            }
            if round > 0 {
                timings[mode].push(start.elapsed());
            }
        }
        for (i, rows) in expected.iter().enumerate() {
            ensure!(rows.len() == fields.len(), "different field counts");
            for (row, field) in rows.iter().zip(&fields) {
                let p = &field.points[i];
                ensure!(
                    p.id == sites[i].id
                        && (p.row, p.column, p.value) == (row.row, row.column, row.value),
                    "different results"
                );
            }
        }
    }
    let [single, many] = timings.map(|mut samples| {
        samples.sort_unstable();
        samples[2].as_secs_f64() * 1000.
    });
    println!(
        "{} sites, repeated {single:.2} ms, one pass {many:.2} ms, ratio {:.2}x",
        sites.len(),
        single / many
    );
    Ok(())
}
