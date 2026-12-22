# ![oxidize-nwp — Numerical weather prediction in Rust](assets/banner.svg)

**oxidize-nwp** is a Rust library with a command-line tool (`oxinwp`) and Python bindings for numerical weather prediction data. Search NOAA GFS, HRRR and GEFS, ECMWF IFS, ERA5 and other grids. Read GRIB2, NetCDF and Zarr data, select individual fields and return point forecasts as JSON. On supported archives you can sample a location without downloading the full grid.

[Website](https://oxinwp.pages.dev/) · [Search weather models](https://oxinwp.pages.dev/models/) · [Agent guide](https://oxinwp.pages.dev/llms.txt) · [Model catalog as JSON](https://oxinwp.pages.dev/models.json)

[Download v0.1.0](https://github.com/ShianMike/oxidize-nwp/releases/tag/v0.1.0) · [Release notes](CHANGELOG.md) · [Report an issue](https://github.com/ShianMike/oxidize-nwp/issues)

[Grid catalog](docs/catalog.md) · [Performance and validation](docs/performance.md) · [Data sources](docs/sources.md) · [Analysis, automation and Python](docs/workflows.md)

## Start with a small forecast

Download and extract the [CLI archive](https://github.com/ShianMike/oxidize-nwp/releases/tag/v0.1.0) for your platform. Start with `./oxinwp --version` or `.\oxinwp.exe --version` on Windows. The release builds include Arrow and Parquet export. See the [Python guide](docs/workflows.md#python) for bindings and plotting.

To build from source, install stable Rust, Cargo and a C toolchain for the GRIB codecs and Zstandard. On Windows, use MSVC Rust with Visual Studio C++ Build Tools.

```sh
cargo install --path oxinwp --locked
oxinwp models
oxinwp show gfs
```

To keep the executable inside the checkout, use `cargo build --release --locked -p oxinwp`. Add `--features columnar` to enable Parquet and Arrow IPC export. The executable is `target/release/oxinwp` or `target\release\oxinwp.exe` on Windows. A full workspace build includes the optional Python package.

## Find models for a location

```sh
oxinwp models --lat 14.6 --lon 120.98
oxinwp grib ukmo-wis --message 1 --lat 14.6 --lon 120.98 --max-bytes 131072
oxinwp models --all gencast
oxinwp zarr fuxi/2020-1440x721.zarr --field 2m_temperature --lat 14.6 --lon 120.98 -r 2020010100 -f 6
```

The first command checks known domains offline. The next reads a forecast near Manila from the appropriate UK Met Office tile, with a 128 KiB payload cap. The last two commands search live catalogs and read a historical forecast into memory. See the [workflow guide](docs/workflows.md) for coverage limits, pressure and height interpolation, derived variables, provider monitoring, cycle watchers, the local HTTP API and Python.

## Read local guidance for Germany

```sh
oxinwp stations --road --lat 54.89 --lon 8.91 --limit 3
oxinwp mos swsmos A006,V689 -f 1 --field TL,TS,RC --max-bytes 4000000
oxinwp grib warnmos-long --message 1 --lat 51 --lon 10 --max-bytes 1500000
oxinwp snow4 -p obwn --lat 51 --lon 9 --json
```

The [road forecast](docs/sources.md#station-guidance) includes pavement temperature and road condition. [WarnMOS and SNOW4](docs/sources.md#local-grids-in-germany) return point values without saving a grid. Use `--points` to read several sites from one file.

## Get a station forecast

```sh
oxinwp models --mos
oxinwp stations --lat 14.6 --lon 120.98 --limit 3
oxinwp mos mosmix-l 98429 --field TTT,Td,FF -f 6
oxinwp mos dmo-icon 98429 --field TTT,Td,FF -f 6
oxinwp mos gfs KDSM -r 2025010100 --valid 2025010106 --field tmp,dpt,wsp,cld
```

The two Manila airport requests return postprocessed and direct model forecasts. Check the issue and valid times before comparing them. To select a station automatically, replace the ID with `--lat 14.6 --lon 120.98 --max-distance-km 35`. See [station guidance](docs/sources.md#station-guidance) for all 15 products, their units, and the multi-station hourly feeds.

## Get a forecast without saving any files

Find collections, check 2 m temperature near Manila and compare the next available forecasts.

```sh
oxinwp models --all gfs
oxinwp om-read cma_grapes_global -v temperature_2m --lat 14.6 --lon 120.98 --steps 0..3
oxinwp om-read dwd_icon_d2_native -v temperature_2m --lat 52.52 --lon 13.405 --steps 0..1
oxinwp compare -m ncep_gfs013,cma_grapes_global,ecmwf_ifs025,ecmwf_ifs --lat 14.6 --lon 120.98 --limit 8
```

`compare` joins the actual UTC valid times. It prints each source's initialization and grid coordinates, then shows the forecasts, median and range. Add `-r YYYYMMDDHH` for a common run, `--min-models 4` to require four values, or `--json` for individual values, percentiles and transfer details. The four-source [benchmark](docs/performance.md#forecast-comparisons) used **19,809 data bytes**. The median fell from **3.87 s to 1.29 s** when concurrency increased from one to four.

For ensemble spread near London, request members 0 through 50. For a historical point, give an inclusive window in UTC.

```sh
oxinwp compare -m 'ecmwf_ifs_europe_ensemble#0..50' --lat 51.5 --lon -0.1 --above 5 --limit 8
oxinwp history copernicus_era5 -v temperature_2m --lat 14.6 --lon 120.98 --start 2021010100 --end 2021010103 --json
```

The ensemble example reads 51 series from one file. The final column is the percentage of finite members above 5 in the displayed unit. In a [measured run](docs/performance.md#forecast-comparisons), 7,395 temperatures took **10,836 bytes** of OM data. Four ERA5 values took **7,982 bytes**. These counts exclude metadata and listings. All three commands use memory only and default to a 1 MiB data limit per selection. See [grid types, time axes and limits](docs/sources.md#dynamic-grid-collections).

## Choose a valid time or a small forecast slice

Find the cycle that predicts 03 UTC at a three-hour lead. Then read one HRRR temperature near Dallas or inspect two headers in a multi-gigabyte research archive.

```sh
oxinwp urls gfs --valid 2025010103 -f 3 --source aws
oxinwp zarr hrrr -r 2025010100 -f 3 --field 2m_above_ground/TMP --lat 32.78 --lon -96.8 --max-bytes 100000
oxinwp archive nssl-wrf -r 2026010100 --limit 2
```

These commands leave no forecast files on disk. The [HRRR example](docs/performance.md#selective-reads-and-point-search) used 91,321 bytes including metadata and coordinates. See [research archives](docs/sources.md#nssl-research-archives) for member extraction and [labeled Python arrays](docs/workflows.md#labeled-grib-arrays) for regional grids, wind, terrain and multi-cycle sampling.

## Read a seasonal forecast at one location

```sh
oxinwp zarr seas5 --field t2m --runs --json
oxinwp zarr seas5 --field t2m -r 2025010100 -f 24 --member 0 --lat 35.22 --lon -97.44 --max-bytes 1000000
oxinwp zarr ifs-46-pl --field t --level 850 -r 2026080100 -f 24 --member 1 --lat 35.22 --lon -97.44
```

The first command checks run dates and quality flags without reading the forecast. The second reads a 2 m temperature from a 215-day ensemble. The third reads an 850 hPa temperature from a 46-day ensemble. See [all nine forecast and historical stores](docs/sources.md#seasonal-and-subseasonal-forecasts) and [what the reader transfers](docs/performance.md#seasonal-icechunk-reads).

## Sample ERA5 and Pacific Island forecasts

```sh
oxinwp zarr arco-era5 --field temperature --level 850 -r 2025010100 --lat 14.6 --lon 120.98 --max-bytes 1000000
oxinwp zarr arco-era5 --field temperature --level 850 -r 2025010100 --points examples/locations.json --max-bytes 1000000 --json
oxinwp nc wrf-oahu --field Tair -f 6 --lat 21.3 --lon -157.9
oxinwp nc swan-oahu --field shgt -f 6 --lat 21.24 --lon -157.94
oxinwp nc roms-hi --field temp -l 1 --lat 20.5 --lon -158.1
```

The first command reads 850 hPa air temperature near Manila. It [transferred 442,217 bytes](docs/performance.md#era5-and-pacific-island-point-reads) including coordinates and metadata. The encoded field chunk alone was 84,926,263 bytes. The second command reads [five cities together](docs/performance.md#multi-site-zarr-reads) in **8 requests and 728,467 bytes**. Separate queries used 35 requests and 2,172,148 bytes. See [ERA5 levels and forecast times](docs/sources.md#era5-hourly-archives) for the five stores and [Pacific Island forecasts](docs/sources.md#pacific-island-forecasts) for the 30 atmospheric, wave and ocean grids. The last example selects water temperature at a depth of one metre.

## Read forecasts for Hungary and Slovenia

```sh
oxinwp nc arome-hu --field U10 --lat 47.5 --lon 19.04
oxinwp nc wrf-hu --field T_p850 --lat 47.5 --lon 19.04
oxinwp nc meander -f 1 -l 15 --field T2 --lat 47.5 --lon 19.04
oxinwp nc chimere-hu --field NO2 --lat 47.5 --lon 19.04
oxinwp grib aladin-si -f 3 --message 1 --lat 46 --lon 14 --max-bytes 550000
oxinwp grib inca-si -p 30min --message 1 --lat 46 --lon 14
```

MEANDER's `-f 1 -l 15` selects a forecast 75 minutes after initialization. ALADIN stores 73 hourly grids in one ZIP. The CLI reads the directory and the requested hour. One [measured read](docs/performance.md#hungarian-and-slovenian-grids) transferred 450,833 bytes of a 32,020,647-byte archive. See [field selection and cycle limits](docs/sources.md#hungary-and-slovenia).

## Query Austrian forecasts and analyses

```sh
oxinwp geosphere
oxinwp geosphere nwp-v2-1h-1km
oxinwp geosphere nwp-v2-1h-1km -v 2t,10u,10v --lat 48.208 --lon 16.374
oxinwp geosphere inca-v1-1h-1km -v T2M --lat 48.208 --lon 16.374 --start 2025010100 --end 2025010102
```

The [GeoSphere reader](docs/sources.md#geosphere-austria) lists native parameters and available cycles. Use `--points sites.json` to share one data request across sites. Always check the reference time. Some datasets retain older forecasts after updates stop.

## Look up historical weather by date

Read 2 m temperatures from January 1900 or temperatures at 850 hPa from January 2025. The [NOAA archive reader](docs/sources.md#noaa-reanalysis) asks the provider for the selected location and times. The first query returned three values and their coordinates in **1,972 bytes**.

```sh
oxinwp reanalysis 20cr --field air --start 1900010100 --end 1900010106 --lat 14.6 --lon 120.98
oxinwp reanalysis ncep-r1 -p pressure --field air --vertical 850 --start 2025010100 --end 2025010106 --lat 14.6 --lon 120.98
```

Omit `--vertical` to request all published levels for a pressure field. The result includes the UTC times, selected coordinates, values and source units. These are estimates from a reanalysis grid.

## Read GRIB without saving a file

Sample multiple sites, build a pressure profile or read a message from an unindexed forecast.

```sh
oxinwp grib gfs -r 2025010100 -f 3 -s ':(TMP:2 m above ground|[UV]GRD:10 m above ground|HGT:500 mb):' --points examples/locations.json --max-bytes 3561191
oxinwp grib gfs -r 2025010100 -f 3 -s ':(HGT|TMP|RH|UGRD|VGRD):(500|700|850) mb:' --lat 14.6 --lon 120.98 --profile
oxinwp grib icon-2i --message 2 --lat 44.50 --lon 11.34
oxinwp grib msm -r 2026121800 -p pressure --message 1 --subfield 4 --sparse --lat 35.68 --lon 139.69 --max-bytes 1024
oxinwp grib gfs -r 2025010100 -f 3 -s ':TMP:2 m above ground:' --lat 40.7 --lon -74 --sparse --max-bytes 320000
oxinwp grib hrrr-ak -r 2025010100 -f 3 -s ':TMP:2 m above ground:' --lat 61.2181 --lon -149.9003 --sparse --max-bytes 360000
oxinwp grib fmi-harmonie -f 6 --message 1 --lat 60.17 --lon 24.94 --max-bytes 128000
oxinwp grib aladin -p pressure -l 850 --message 1 --lat 50.08 --lon 14.43 --profile
```

Omit the coordinates to list field metadata. `--message` counts physical GRIB messages from one. It reads the 16-byte header of each skipped message in raw files. For bzip2 objects it inflates a prefix in memory. The [remote reader](docs/sources.md#grib) checks requested byte ranges, file identity and message boundaries. The default GRIB payload limit is 64 MiB. For repeated work on the same fields, save a verified subset with `fetch`.

For one GRIB2 field, `--sparse` reads selected cells in simple and complex packing. Spatially differenced fields need the packed values up to the last requested site. JPEG 2000 reads the selected field’s compressed stream and decodes the rectangle around the requested cells. The example for Japan returned a temperature near Tokyo using [710 data bytes](docs/performance.md#sparse-grib2-reads). It stops on unsupported packing. Use `--message` and `--subfield` for a multi-field message, or `-s` for one unambiguous inventory entry. Multiple small HTTP requests can cost more time on a high-latency connection.

Ordinary point reads and profiles also use the [grouped decoder](docs/performance.md#grouped-grib2-point-reads) for supported dense fields. The [Finnish feeds](docs/sources.md#finnish-forecast-grids) can crop a grid on the server. Point queries send a rounded geographic box when possible. Use `--region full` to request the original extent.

## Download selected GRIB fields

The example uses an archived GFS cycle. It retrieves temperature at 2 m, both wind components at 10 m and geopotential height at 500 hPa. The point is near Manila.

```sh
oxinwp plan gfs -r 2025010100 -f 3 -s ':(TMP:2 m above ground|[UV]GRD:10 m above ground|HGT:500 mb):'
oxinwp fetch gfs -r 2025010100 -f 3 -s ':(TMP:2 m above ground|[UV]GRD:10 m above ground|HGT:500 mb):' -o manila.grib2
oxinwp inspect manila.grib2
oxinwp sample manila.grib2 --lat 14.6 --lon 120.98 --json
oxinwp sample manila.grib2 --points examples/locations.json --json
oxinwp export manila.grib2 --bbox 120,14,122,15 --fields 2 -o manila.csv
oxinwp verify manila.grib2
```

These four fields used **3,561,191 of 534,316,976 bytes** of GRIB payload in three range requests, plus the field index. `sample` reports the actual grid point and values in native units. This selection limits fields across the full model grid. It does not crop the grid to Manila.

For several locations, supply a [JSON array of sites](examples/locations.json) with unique IDs. The library decodes each field once, reuses cell lookups across matching grids and returns the points in input order. A location outside a regional grid produces an error with its ID.

`export` selects cell centres from the downloaded file. Give `--bbox` in west, south, east, north order, using longitudes from −180 to 180. A box such as `170,-20,-170,20` crosses the date line. Use field numbers from `inspect` or omit `--fields` to include every field. CSV values and numeric levels retain the source units. Row and column indices start at zero. A missing value leaves the final cell blank.

## Save a regional GRIB2 file

```sh
oxinwp crop gfs --valid 2025010103 -f 3 -s ':TMP:2 m above ground:' --bbox=119,12,124,17 --max-bytes 900000 --max-output-bytes 4096 -o luzon.grib2
oxinwp crop luzon.grib2 --fields 1 --bbox=120,14,122,16 -o manila-area.grib2
oxinwp inspect manila-area.grib2
```

The first command selects one message from the provider index, decodes it in memory and writes a 21 by 21 grid. The second reads that new file locally. Use a new destination for each run. [Regional GRIB2 output](docs/workflows.md#regional-grib2-output) covers the supported grids, Python calls and how to preserve or change packing.

## Find a run

```sh
oxinwp models NOAA
oxinwp show gefs
oxinwp latest hrrr --indexed
oxinwp urls gefs -r 2025010100 -f 6 --member 7 -p atmos.25
oxinwp probe ifs -f 12
oxinwp inventory gfs -r 2025010100 -f 3 -s ':TMP:'
oxinwp plan ifs -f 6 -s ':(2t|10u|10v):'
oxinwp grib ifs-01 -p oper-sfc -s ':2t:' --lat 14.6 --lon 120.98
```

- `-r` or `--run` accepts `YYYYMMDDHH` in UTC or an RFC 3339 timestamp. `-f` is the lead in hours. Pass `--valid` in place of the run to calculate the initialization from a lead and any product-specific offset.
- `models`, `show` and `urls` run locally. Add `--all` to `models` to search live collections, archive directories and point services too. `urls` needs an explicit run or valid time. For temporary Swiss links it prints the reproducible catalog search.
- Without `-r` or `--valid`, model downloads look back up to eight published cycle candidates. Set `--attempts` to change the search depth. Archived products require a date. For `latest`, an explicit run sets the upper bound.
- `probe` checks each mirror. `--source aws` pins a mirror when available. `latest --indexed` requires range support and a readable field index.
- `-s` or `--match` is a Rust regular expression over the complete inventory row. Use `inventory` to see provider spelling. Omit it for a whole file. Without a remote index, choose a provider variable or a whole object.
- `--json` gives machine-readable output. Diagnostics go to standard error. A failed batch returns a nonzero status and preserves successful files.

## Read a vertical profile

```sh
oxinwp fetch gfs -r 2025010100 -f 3 -s ':(HGT|TMP|RH|UGRD|VGRD):(500|700|850) mb:' -o column.grib2
oxinwp profile column.grib2 --lat 14.6 --lon 120.98
oxinwp stats column.grib2
```

`profile` assembles instantaneous GRIB2 and standard GRIB1 pressure fields in descending pressure order. It reports temperature in °C, height in geopotential metres, relative humidity in percent, specific humidity in g/kg and wind in m/s. Missing values stay empty. The input must represent one run, valid time, grid, generating process and ensemble member. Wind components retain their source orientation. A single ALADIN message supplies one variable at one level.

`inspect` lists GRIB or NetCDF metadata. For GRIB, `stats` computes finite minima, means and maxima and counts missing cells. `sample` and `profile` support regular latitude/longitude, regular Gaussian, spherical Lambert conformal and GRIB2 spherical polar stereographic grids. Unsupported projections return an error. Local GRIB decoding depends on the template and packing. OPeNDAP payloads can be retrieved for use with other readers.

## Read archived stations and grids

```sh
oxinwp bufkit gfs KORD -r 2025010100 -f 180 --pressure 925,850 --diagnostics --json
oxinwp bufkit sref KORD -r 2014030303 --inventory
oxinwp bufkit gfs KORD -r 2025010100 --hours 0,3,6,9,12 --json
oxinwp archive cfsr -r 2009010100 --message 1 --lat 39.1 --lon -94.6 --max-bytes 250000
oxinwp nc ifs-gdex -p an.pl -r 2025010100 --field T --select level=0..1 --lat 14.6 --lon 120.98 --max-bytes 500000
```

Use [BUFKIT](docs/sources.md#station-soundings) for native station soundings, including individual historical SREF members and their mean. For a saved file, run `oxinwp bufkit --file station.buf --hours all --json` or [plot a time section in Python](docs/workflows.md#station-time-sections). The [NSF NCAR archive](docs/sources.md#global-analyses-forecasts-and-reanalysis-at-nsf-ncar) provides global analyses, forecasts and reanalysis. All four examples read into memory. The CFSR command selects one GRIB message from a tar file without extracting the member.

## Read a single Navy forecast field

The [NAVGEM archive](docs/sources.md#navgem-single-field-archive) stores each variable and level separately. This example reads 500 hPa geopotential height near Manila from a single GRIB1 field.

```sh
oxinwp grib navgem-godae -r 2025010100 -p pressure -v geop_ht -l 500 --message 1 --lat 14.6 --lon 120.98 --max-bytes 950000
```

## Read a digital forecast or seasonal outlook

To find a forecast issued by the US National Weather Service, choose a location and a time. The first command finds a Guam bulletin available at 00:48 UTC and reads its forecast for 06 UTC. The second lists the valid times in that file. Neither command saves a grid.

```sh
oxinwp ndfd -p auto --as-of 202501010048 --valid 2025010106 --lat 13.5 --lon 144.8 --max-bytes 4096
oxinwp ndfd -p guam -r 202501010047
oxinwp show ndfd
```

For monthly forecasts, choose an ensemble member and a target month inside the file. These examples read a CanESM5 temperature near Manila and the combined seasonal probability of above-normal temperature near Norman, Oklahoma.

```sh
oxinwp nc cpc-canesm5 --field fcst --select ensmem=0,target=0 --lat 14.6 --lon 120.98 --max-bytes 262144
oxinwp nc cpc-nmme -p seasonal-adjusted -r 2026120800 --field prob_above --select target=0 --lat 35.22 --lon -97.44 --max-bytes 262144
```

See [NWS regions and times](docs/sources.md#national-digital-forecast-database), [seasonal file conventions](docs/sources.md#noaa-cpc-seasonal-guidance) and [measured transfers](docs/performance.md#digital-forecast-and-seasonal-reads).

## Sample packed weather grids

```sh
oxinwp arl gdas-arl -r 2025010100
oxinwp arl gdas-arl -r 2025010100 --time 2025010409 --field TEMP --z 3 --lat 14.6 --lon 120.98 --max-bytes 65000
oxinwp arl gdas-arl -r 2025010100 --field TEMP,HGTS,UWND,VWND --z 1,2,3,4 --lat 14.6 --lon 120.98 --max-bytes 800000
```

The first command lists the native fields and levels. The second read a single temperature near Manila using [41,438 bytes from a 598,888,640-byte archive](docs/performance.md#packed-grid-reads). The third reads four variables at four levels in parallel. Use `--verify-field` to read each selected field in full and check its checksum. See [NOAA ARL archives and forecasts](docs/sources.md#noaa-arl-archives-and-forecasts) for time selection, ensemble members and geographic coverage.

## Find a coastal grid or read a hindcast

```sh
oxinwp models nwps --lat 18.47 --lon -66.10
oxinwp grib nwps --message 1 --lat 18.47 --lon -66.10 --max-bytes 300000
oxinwp nc nora3-atmos -r 2025010100 --field air_temperature_2m --select time=0 --lat 59.91 --lon 10.75 --max-bytes 650000
```

The [nearshore wave reader](docs/sources.md#nearshore-waves-and-surface-conditions) chooses a grid covering the requested sites. The [Norwegian archive](docs/sources.md#norwegian-hindcasts-and-regional-seas) example reads one temperature near Oslo. It transferred [454,006 bytes](docs/performance.md#nordic-and-coastal-point-reads) from a 19.8 GB monthly file.

## Sample a Japan forecast or an offshore wave grid

```sh
oxinwp nc msm-nc -p pressure --field temp --select time=@6,p=@850 --lat 35.68 --lon 139.69 --max-bytes 600000
oxinwp nc rsm-daily -r 2005010100 -p pressure --field temp --select time=0,p=@850 --lat 35.68 --lon 139.69
oxinwp grib ewam -p swh --message 1 -f 6 --lat 55 --lon 7 --max-bytes 1000000
```

The first command requests hour 6 at 850 hPa near Tokyo. The second reads the first time on an archived day. The `@` prefix matches a numeric coordinate in the file's units. It handles [changes in the pressure axis](docs/sources.md#japanese-forecasts-and-daily-grids) between runs. The last command returns [significant wave height](docs/sources.md#dwd-wave-grids) in metres in the North Sea.

## Read NetCDF and GrADS points

Select exact forecast times with `@` and a UTC timestamp. This [ACCESS-G](docs/sources.md#australian-forecast-archives) example returns seven hourly temperatures per city, including both endpoints. The five-city [measurement](docs/performance.md#australian-archive-reads) used 164,856 bytes of a 1.17 GB file.

```sh
oxinwp nc access-g -r 2023010100 --field temp_scrn --select time=@2023-01-01T06:00:00Z..@2023-01-01T12:00:00Z --points examples/locations.json --max-bytes 600000 --json
```

Use the same syntax for a single time, or select a range by index.

```sh
oxinwp nc nmme-ccsm4 -r 2024010100 --field g --select TIME=0..7 --lat 14.6 --lon 120.98 --values --max-bytes 260000
oxinwp nc aurora -r 2026121800
oxinwp nc aurora -r 2026121800 --field t2 --select time=1..3 --lat 14.6 --lon 120.98 --max-bytes 6000000
oxinwp nc wrf-galicia --field temp --select time=0 --points examples/galicia.json --max-bytes 2000000
oxinwp nc barra-r2 -r 2025010100 --field tas --select time=0 --lat -33.87 --lon 151.21 --max-bytes 3000000
oxinwp grads ww3-cptec -r 2026121800 -f 6 --field hs --lat 21.5 --lon 122.5
```

The [WRF archive examples](docs/sources.md#wrf-and-japanese-case-archives) show how to sample gzip-compressed NetCDF in memory. A first-level U wind sample used **196,612 of 57,805,911 bytes**. Transfer size depends on the position of the variable in the file.

The [seasonal CCSM4 example](docs/sources.md#seasonal-forecasts) read eight daily heights over Manila using [244,444 bytes](docs/performance.md#seasonal-point-reads). The Aurora example read three 2 m temperatures in six ranges, using **4,787,904 of 4,711,075,520 bytes**. For four Galician sites, one `--points` call used 8 requests and 329,973 bytes. [Four separate calls](docs/performance.md#regional-netcdf-reads) used 32 requests and 1,319,892 bytes on the same run. The BARRA example reads the first hour of a monthly file. The wave example reads the grid descriptor and **four data bytes** for one offshore cell.

All of these commands work in memory. Use `--json` to retain coordinates and source details. See [remote reads](docs/sources.md#remote-reads) for dimension selection and limits, and [regional archives](docs/sources.md#regional-archives) for release schedules and variable names.

## Work with multiple runs, hours or members

```sh
oxinwp batch gefs-ncei -p b-1p00 --runs 2020090100..2020090106 --members 0..1 --hours 90,96 -s ':PRES:mean sea level:' --dry-run
oxinwp batch gfs --valid 2025010100 --hours 0,6,12 -s ':TMP:2 m above ground:' --directory data --dry-run --json
oxinwp batch gfs -r 2025010100 --hours 0..6:3 -s ':TMP:2 m above ground:' --directory data --dry-run
oxinwp batch gfs -r 2025010100 --hours 0..6:3 -s ':TMP:2 m above ground:' --directory data -j 4 --max-total-bytes 10000000
oxinwp batch gfs -r 2025010100 --hours 0..6:3 -s ':TMP:2 m above ground:' --directory data --offline
oxinwp point --lat 14.6 --lon 120.98 --models ncep_gfs_global,ecmwf_ifs025,jma_gsm --hourly temperature_2m --summary
oxinwp point --lat 14.6 --lon 120.98 --api ensemble --summary --above 30 --json
```

Use `--runs` for a list or inclusive cycle range, `--members` for an ensemble, or `--valid` to find the run for each lead at a shared valid time. The first example checks eight fields across two cycles, two members and two leads. Without a date, the longest lead of the first member selects a single available run. Archives require dates.

The [batch planner](docs/workflows.md#batch-downloads) validates up to 4,096 combinations before writing. Requests for one object share a transfer. `-j` limits concurrent transfers across all files and ranges. The default is four.

`--dry-run` reports new data bytes, checks limits and creates no output files. It uses provider metadata, small probes and local checksums. It counts a verified cache hit as zero new bytes. If a size is missing, the preview labels the total as unknown unless the known portion already exceeds the limit. Estimates can change when mirrors or files change.

`point` queries the [Open-Meteo API](https://open-meteo.com/en/docs) for hourly time series in UTC. The free API is for non-commercial use under its [terms](https://open-meteo.com/en/terms). Preserve attribution. Use `models --point forecast`, `models --point ensemble` or `models --point marine` for identifiers. `--summary` computes equal-weight statistics for one variable across all returned series, excluding missing values at each time. `--above` reports the share strictly above the threshold in the displayed unit. This empirical fraction has no probability calibration.

The [point query recipes](docs/sources.md#time-series-and-archives) also cover archived runs, reanalysis, seasonal forecasts and air quality. For series with no values at the requested place and time, check the warning or the JSON `missing_series` list.

## Reuse a local GRIB file

```sh
oxinwp index manila.grib2
oxinwp subset manila.grib2 -s ':[UV]GRD:10 m above ground:' -o wind.grib2 --max-bytes 2000000
oxinwp inspect wind.grib2
```

`index` prints field descriptions and byte offsets. Use `-o manila.grib2.idx` for a reusable inventory. `subset` copies matching packed messages into a new file. If several fields share a message, selecting any one keeps the whole message once. Use [Python](docs/workflows.md#labeled-grib-arrays) to select individual decoded fields by number.

## Coverage and extension

The [built-in catalog](docs/catalog.md) contains **415 grid entries and 2,074 products** across 35 provider groups. These entries include regions, analyses, archives, ensembles and ocean products. The [December 2026 checks](docs/performance.md#live-coverage-checks) reached a representative public object for **2,015 products** and parsed 235 remote inventories. Another 59 [ensemble and seasonal layouts](docs/sources.md#combined-ensemble-and-seasonal-archives) support configured HTTPS mirrors. Their public availability remains unconfirmed.

Separate checks read values from 113 [seasonal and subseasonal arrays](docs/seasonal-checks-2026-12-22.csv) in nine groups, 353 [ERA5 arrays](docs/arco-checks-2026-12-21.csv) across five stores, 28 GeoSphere datasets, 91 dated OM collections and 107 OM time-series archives. The OM reads covered 111 distinct identifiers. Coverage overlaps across these sources and the point API.

```sh
oxinwp models --all hrrr
oxinwp history
oxinwp history copernicus_era5
oxinwp om
oxinwp om --spatial
oxinwp om cma_grapes_global -v temperature_2m
oxinwp om chmi_aladin_cz_1km -v temperature_2m -o temperature.om
oxinwp om-read temperature.om --row 150 --column 200 --steps 0..3
oxinwp discover nomads
oxinwp discover ncei-store north-american-multi-model-ensemble/access/
oxinwp discover nosofs leofs/netcdf/
oxinwp discover smn DATA/WRF/DET/2026/12/19/00/
oxinwp nc wrf-ar -r 2026121900 -f 1 --field T2 --lat -34.6 --lon -58.38
oxinwp discover metno metno.xml
oxinwp discover bom BARRA2/output/reanalysis/
oxinwp discover eagle EAGLE_ensemble/
oxinwp discover wis2 data/cn-cma/data/core/weather/prediction/forecast/
oxinwp discover gmao geos-s2s-3/NRT/SubC/
oxinwp nc geos-fp --field T2M --lat 14.6 --lon 120.98 --max-bytes 6000000
oxinwp nc ncep-r1 -r 2025010100 --field air --select time=0..2 --lat 14.6 --lon 120.98
oxinwp discover nexrad 2025/01/01/KTLX/ --contains 000329
```

To add a provider without rebuilding, try `oxinwp --catalog examples/models.json show demo-global`. The [local catalog guide](docs/sources.md#local-model-catalogs) covers templates, allowed options, regional coverage and mirror selection.

`om` lists additional collections in the [Open-Meteo AWS database](https://registry.opendata.aws/open-meteo/). `discover` browses live provider directories and public S3 buckets. `get` handles direct URLs, index URLs and dated templates. See [source recipes](docs/sources.md) for examples, limitations and coverage checks. No static list can guarantee access to every national, private, retired or newly released system.

## Files and recovery

By default `fetch` writes to `data/<model>/<run>/`. Each file has a `.oxinwp.json` receipt with the source, pattern, ranges, byte counts, retrieval time, available ETag and BLAKE3 digest. Repeat an identical request to verify and reuse a file. `--offline` requires a matching receipt and explicit model run. It does not query the provider for changes. Use `--overwrite` to refresh.

File downloads default to **1,000,000,000 bytes per file** with `--max-bytes` and **1,000,000,000 bytes of new data per batch** with `--max-total-bytes`. Set either download limit to zero to disable that limit. The batch budget is shared by concurrent transfers. A partial batch can leave successful files in place. Receipts, filesystem overhead and temporary copies during format conversion need additional space. In-memory reads have separate limits.

HTTP retries default to two for transient request failures. A failed range never silently expands into a whole-file transfer. Each mirror is replanned against its own index. Downloads are checked in a temporary file before publication. The data file and receipt are separate filesystem operations. After an interrupted publication, verify both or use a fresh path.

## Rust library

From a neighboring crate use `cargo add oxidize-nwp --path ../oxidize-nwp` and add Tokio with the runtime and macro features. The library imports as `oxidize_nwp`.

```rust
use oxidize_nwp::{Client, Download, Query, grid};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let run = "2025-01-01T00:00:00Z".parse()?;
    let sources = Query::new("gfs", run, 3).resolve()?;
    let client = Client::new(4)?;
    let options = Download {
        pattern: Some(":TMP:2 m above ground:".into()),
        max_bytes: Some(10_000_000),
        ..Default::default()
    };
    let saved = client.fetch(&sources, "temperature.grib2", &options).await?;
    for row in grid::sample(&saved.path, 14.6, 120.98)? {
        println!("{} {:?}", row.metadata.variable, row.value);
    }
    Ok(())
}
```

For an in-memory point, supply a byte limit and reuse the client across requests.

```rust
use oxidize_nwp::{Client, om::{Cell, Read}};

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let client = Client::new(4)?;
    let mut q = Read::new(Cell::Point { lat: 14.6, lon: 120.98 });
    q.variable = Some("temperature_2m".into());
    q.steps = Some((0, 3));
    let data = client.om_series("cma_grapes_global", None, &q, 1_048_576).await?;
    for (time, value) in data.times.iter().zip(data.values) {
        println!("{time} {value:?}");
    }
    Ok(())
}
```

Use `Client::om_members` for a range of members and `om::align` to compare series. `Client::om_archive` lists the available variables for `Client::om_history`. The library leaves byte limits unset by default for `fetch`. Use `Client::new(4)?.with_download_budget(50_000_000)` to share an aggregate limit across downloads and clones. The default features are `grid` for GRIB, CPTEC GrADS and OM value reads, `netcdf` for NetCDF and `zarr` for cloud arrays. Use `--no-default-features` for a retrieval-only library build.

## Contributing

**Create an issue before opening a pull request**, including drafts. Link your issue in the [PR template](.github/pull_request_template.md) and complete the AI disclosure. If you used AI, name the tools and models, describe their role and explain how you reviewed the results. Otherwise write `No AI used.`

Read the [contribution guide](CONTRIBUTING.md) and [Code of Conduct](CODE_OF_CONDUCT.md). Follow the [security policy](SECURITY.md) to report suspected vulnerabilities privately.

## Development

See the [website build guide](site/README.md) to preview the landing page and searchable catalog locally.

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
