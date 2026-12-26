# ![oxidize-nwp — Numerical weather prediction in Rust](assets/banner.svg)

**oxidize-nwp** lets you compare forecasts, read a grid cell and download selected weather fields from the `oxinwp` CLI, Rust or Python. The built-in [catalog](docs/catalog.md) lists **415 grids and 2,074 products** across 35 provider groups, including NOAA GFS, HRRR, ECMWF IFS and ERA5. [Availability](docs/sources.md#availability-limits) depends on the provider and date.

[Download v0.1.0](https://github.com/ShianMike/oxidize-nwp/releases/tag/v0.1.0) · [Website](https://oxinwp.pages.dev/) · [Search models](https://oxinwp.pages.dev/models/) · [CLI commands](#cli-commands) · [Rust](#rust-library) · [Python](#python) · [Recipes](docs/recipes.md)

## Start with a small forecast

Try `npx oxinwp` to open the CLI help or `npx oxinwp show gfs` to list GFS products. To install [oxinwp from npm](https://www.npmjs.com/package/oxinwp) for the examples below, run

```sh
npm i -g oxinwp
oxinwp --version
```

Both npm and npx use Node.js 20+ and `tar` on Windows x64, Linux x64 or Apple silicon. The first run downloads, verifies and caches the native CLI. You can also extract the [standalone archive](https://github.com/ShianMike/oxidize-nwp/releases/tag/v0.1.0) to a directory on your PATH or [build from source](#build-from-source).

### Compare forecasts at one location

Compare 2 m air temperatures near Manila. The CLI matches the forecasts by valid time in UTC. Add `--json` for structured results.

```sh
oxinwp compare -m ncep_gfs013,cma_grapes_global,ecmwf_ifs025 --lat 14.6 --lon 120.98 --limit 3
```

Output from the 21 December 2026 run with `oxinwp` v0.1.0. The command uses the latest available runs, so your results will change.

```text
temperature_2m  °C   160 times below minimum coverage
M1  ncep_gfs013   run 2026-12-21 18:00:00 UTC   (14.58509, 120.93750)
M2  cma_grapes_global   run 2026-12-21 18:00:00 UTC   (14.56250, 121.00000)
M3  ecmwf_ifs025   run 2026-12-21 18:00:00 UTC   (14.50000, 121.00000)
Valid UTC                M1        M2        M3    Median     Range
2026-12-21 18:00      26.25     23.85     25.30     25.30      2.40
2026-12-21 21:00      25.90     23.75     25.35     25.35      2.15
2026-12-22 00:00      26.40     26.15     26.35     26.35      0.25
```

### Read a point without saving a file

Read the three-hour GFS forecast for 2 m temperature near New York. `--sparse` reads the ranges needed for the selected cell. The 320,000-byte cap applies to GRIB data.

```sh
oxinwp grib gfs -r 2025010100 -f 3 -s ':TMP:2 m above ground:' --lat 40.7 --lon -74 --sparse --max-bytes 320000
```

```text
aws    312825 of 534316976 GRIB bytes    4 data requests    subfield 1
point             1  TMP          2 m AGL       281.6243      40.75000,-74.00000  2025-01-01T03:00:00Z
```

This request read **312,825 of 534,316,976 GRIB bytes**. The nearest grid point was 40.75°N, 74°W. GFS reports this temperature in kelvin. See [sparse reads](docs/recipes.md#read-grib-without-saving-a-file) for packing limits.

### Save one field and sample it offline

Use `fetch` when several places need the same field. Only the first command needs a network connection.

```sh
oxinwp fetch gfs -r 2025010100 -f 3 -s ':TMP:2 m above ground:' --max-bytes 10000000 -o temperature.grib2
oxinwp sample temperature.grib2 --lat 14.6 --lon 120.98 --json
oxinwp verify temperature.grib2
```

## CLI commands

Use `oxinwp <command> --help` for flags. The [recipe guide](docs/recipes.md) shows complete requests.

| Task | Commands |
| --- | --- |
| Find models, products and providers | `models`, `show`, `discover`, `om` |
| Resolve runs and check availability | `urls`, `latest`, `probe`, `monitor` |
| Inspect fields and estimate bytes | `inventory`, `plan` |
| Retrieve data and watch new cycles | `fetch`, `get`, `batch`, `watch`, `archive` |
| Read remote grids | `grib`, `nc`, `zarr`, `om-read`, `arl`, `grads` |
| Compare forecasts and read past weather | `compare`, `point`, `history`, `reanalysis` |
| Find stations and local guidance | `stations`, `mos`, `bufkit`, `ndfd`, `snow4`, `geosphere`, `nexrad` |
| Inspect and check local files | `inspect`, `index`, `stats`, `verify`, `unpack` |
| Sample, crop and convert fields | `sample`, `profile`, `crop`, `subset`, `export` |
| Start a local HTTP API | `serve` |

## Rust library

Resolve a GFS forecast to its source URLs offline. Add the library to a Rust project with the tagged Git dependency.

```sh
cargo add oxidize-nwp --git https://github.com/ShianMike/oxidize-nwp --tag v0.1.0
```

```rust
use oxidize_nwp::Query;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let run = "2025-01-01T00:00:00Z".parse()?;
    for source in Query::new("gfs", run, 3).resolve()? {
        println!("{} {}", source.name, source.url);
    }
    Ok(())
}
```

See [Rust download and time series examples](docs/recipes.md#rust-library) for async reads and shared byte limits.

## Python

Install the [Windows x64 wheel](https://github.com/ShianMike/oxidize-nwp/releases/tag/v0.1.0) or run `python -m pip install ./python` from the repository with CPython 3.10 or newer and the [build tools](#build-from-source). This reads the same GFS point near New York.

```python
import oxidize_nwp as nwp

sample = nwp.Client().point(
    "gfs", "2025010100", ":TMP:2 m above ground:", 40.7, -74,
    hour=3, sparse=True, max_bytes=320000,
)
point = sample["fields"][0]["points"][0]
print(point["value"], "K", sample["transfer"]["bytes"], "GRIB bytes")
```

See the [Python guide](docs/workflows.md#python) for multiple locations, xarray, interpolation and plots.

## Guides

- [Recipes](docs/recipes.md) cover regional forecasts, historical archives, station soundings, seasonal products and file operations.
- [Workflows](docs/workflows.md) cover batch downloads, cycle watchers, derived variables and the local HTTP API.
- The [data sources guide](docs/sources.md) describes coverage, credentials and provider limits. [Performance and validation](docs/performance.md) records measured transfers and timings.
- [Agent guide](https://oxinwp.pages.dev/llms.txt) and [model catalog as JSON](https://oxinwp.pages.dev/models.json) provide machine-readable instructions and grid metadata.

## Build from source

Use Rust 1.89 or newer, Cargo and a C toolchain for the default GRIB codecs and Zstandard. On Windows, use MSVC Rust with Visual Studio C++ Build Tools. For a retrieval-only **library** dependency, pass `--no-default-features` to `cargo add`. The CLI uses the decoding features.

```sh
cargo install --git https://github.com/ShianMike/oxidize-nwp --tag v0.1.0 --locked oxinwp
```

From a checkout, run `cargo install --path oxinwp --locked` or `cargo build --release --locked -p oxinwp`. Add `--features columnar` for Arrow IPC and Parquet export. The prebuilt CLI archives include both.

## Contributing

**Create an issue before opening a pull request**, including drafts. Link your issue in the [PR template](.github/pull_request_template.md) and complete the AI disclosure. If you used AI, name the tools and models, describe their role and explain how you reviewed the results. Otherwise write `No AI used.`

[Report an issue](https://github.com/ShianMike/oxidize-nwp/issues) or check the [release notes](CHANGELOG.md). Read the [contribution guide](CONTRIBUTING.md) and [Code of Conduct](CODE_OF_CONDUCT.md). Follow the [security policy](SECURITY.md) to report suspected vulnerabilities privately.

## Development

The [npm launcher](npm/README.md) runs the same native CLI as the standalone archives. See the [contribution guide](CONTRIBUTING.md#npm-launcher) for package checks.

```sh
cargo fmt --all -- --check
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo test --workspace --all-features --locked
cargo test -p oxidize-nwp --no-default-features --locked
cargo doc --workspace --no-deps --locked
```

Tests use synthetic GRIB, NetCDF, OM and Zarr fixtures, local files and loopback HTTP. To run the Python tests, install the bindings and use `python python/test_bindings.py`. Local provider checks and the [download benchmark](docs/performance.md) are opt-in. The provider workflow also performs daily compatibility checks when enabled on GitHub. Development and test profiles disable incremental build caches and debug symbols to conserve disk space.

## License

The software is available under the [MIT License](LICENSE). Weather data and third-party materials retain their own licenses and attribution requirements.

The [banner](assets/banner.svg) shows a stylized subset of [NOAA HRRR](https://registry.opendata.aws/noaa-hrrr-pds/) composite reflectivity for 26 April 2024 at 22 UTC, accessed 22 December 2026. The [logo](assets/logo.svg) marks a selected grid cell.
