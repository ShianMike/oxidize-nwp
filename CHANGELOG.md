# Changelog

## Unreleased

- Combine complementary half-degree GEFS pressure fields with `grib --profile --gefs-pair`. The Rust reader checks the column identity across both files, shares one transfer limit and reports both sources.
- Compute pressure-level moisture diagnostics from direct dewpoints when RH and specific humidity are unavailable.
- Expose the final NAM run in the catalog and reject initialization times after 06Z on 3 November 2026.

## [v0.1.0](https://github.com/ShianMike/oxidize-nwp/releases/tag/v0.1.0) — 2026-12-22

First public release of the `oxidize-nwp` Rust library, `oxinwp` CLI and Python bindings.

- Search 415 grid entries and 2,074 product definitions by name or location. Browse additional live catalogs, station soundings and MOS guidance.
- Inspect inventories and request selected GRIB fields, points, profiles or time series with explicit download limits. Read OM, NetCDF, GrADS, Zarr and NOAA ARL data.
- Sample daily SEAS5 and 46-day IFS ensembles with per-field availability checks. Use the same snapshot for all sites in a request.
- Read BUFKIT and BUZ files, interpolate levels and compute thermodynamic and wind diagnostics. Plot labeled arrays and time sections in Python.
- Export Arrow IPC and Parquet with the `columnar` feature. Watch new forecast cycles or serve a local read-only HTTP API.

See [provider coverage](docs/sources.md#availability-limits) for archive and credential requirements. The historical combined HREF and SREF grids and the monthly ECMWF MMSF stream need a suitable mirror. See [measured results](docs/performance.md#live-coverage-checks) for the dated public availability checks.
