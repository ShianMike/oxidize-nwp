# Finding data

Choose a workflow by how the provider publishes its forecasts. All dates, cycles and valid times are UTC. A published run may have only part of its forecast horizon available.

| Need | Start with | What gets downloaded |
| --- | --- | --- |
| A nearshore wave grid shared by several sites | [`models nwps` and `grib nwps`](#nearshore-waves-and-surface-conditions) | Offline footprint lookup, then the selected GRIB2 message |
| Norwegian hindcasts and polar ocean data | [`nc`](#norwegian-hindcasts-and-regional-seas) | NetCDF coordinates and data ranges, or a constrained MET Nordic array |
| Station forecasts by ID, airport or location | [`stations` and `mos`](#station-guidance) | A station file or hourly archive, plus any lookup |
| Canadian seasonal, land or river fields | [`cansips`, `hrepa`, `nsrps-caldas` and `ohps`](#canadian-grids) | GRIB messages or NetCDF ranges |
| A station profile or ensemble member | [`bufkit`](#station-soundings) | Part of a station file or one compressed BUZ file |
| A GRIB field inside a remote tar | [`archive --message`](#global-analyses-forecasts-and-reanalysis-at-nsf-ncar) | Tar and GRIB headers plus the requested message |
| A few fields from a large grid | `inventory`, `plan`, `fetch -s` | Selected GRIB messages |
| GRIB sites, metadata or a pressure profile without a local file | `grib -s` or `grib --message` | Selected messages plus skipped headers or a bzip2 prefix |
| A regional GRIB2 file | [`crop`](workflows.md#regional-grib2-output) | Selected messages in memory, only the cropped grid on disk |
| A few cells in one GRIB2 field | `grib --sparse` | Section headers, bitmap, packed cells or prefix and terminator |
| Austrian forecasts and gridded analyses | `geosphere` | Catalog, metadata and selected time series |
| One provider variable | `show`, `urls`, `fetch -v` | One provider file |
| A NetCDF time series or array slice | `nc --field` | Metadata and the required pages of the remote file |
| A CPTEC GrADS point | `grads --field` | A control file and one four-byte float |
| A forecast at one grid cell | `om-read` | Selected compressed blocks and the file directory |
| Spread between models, runs or members | `compare` | One series per input, sharing ranges for adjacent ensemble members |
| Historical values, including seasonal series | `history` | Selected blocks from annual or rolling files |
| NOAA reanalysis points and pressure profiles | `reanalysis` | A station time series or profiles for the requested UTC window |
| A storage estimate | `batch --dry-run` | Metadata and probes only, with no output files |
| A sequence of cycles, members or hours | `batch --runs --members --hours` | One file per distinct object in that batch |
| An additional model collection | `om` or `om --spatial` | An OM file per variable or valid time |
| Hourly values at a location | `point` | Open-Meteo API time series |
| A new dataset or a local mirror | `discover`, `get` | Direct object or indexed subset |

## Provider examples

```sh
oxinwp inventory hrrr -r 2025010100 -f 1 -s ':TMP:2 m above ground:'
oxinwp fetch ifs -f 6 -s ':2t:' -o ifs.grib2
oxinwp plan ifs -p enfo -f 6 -s ':2t:.*number=1:'
oxinwp probe icon -v T -l 850
oxinwp probe gdps -v AirTemp -l AGL-2m
oxinwp urls hafs -r 2026121500 --storm 05s --region storm.atm
oxinwp urls nam -r 2025010100 -p conusnest.hires
oxinwp urls era5 -r 2025010100 -p pl -v 128_130_t
oxinwp probe nwm-medium --member 2 -p channel_rt -f 3
oxinwp probe aurora -p ifs
```

[NOAA](https://www.nco.ncep.noaa.gov/pmb/products/) and [ECMWF](https://www.ecmwf.int/en/forecasts/datasets/open-data) indexes use different names. NOAA rows contain fields such as `:TMP:2 m above ground:`. ECMWF JSON records become searchable rows such as `:t:850 pl:step=6:type=fc:number=:` followed by the original JSON. A match on one submessage retrieves the entire GRIB message that holds it. The final text-index record may require an open-ended range. A plan with unknown size reports `null` for bytes.

[DWD](https://opendata.dwd.de/weather/nwp/v1/m/), [ECCC](https://eccc-msc.github.io/open-data/msc-data/nwp/readme_nwp_en/) and [Met Office](https://registry.opendata.aws/met-office-global-deterministic/) name files by parameter. Use the native spelling and level convention for each. [MeteoSwiss](https://opendatadocs.meteoswiss.ch/e-forecast-data/e2-e3-numerical-weather-forecasting-model) uses a catalog search followed by a temporary asset URL. The receipt stores the search. The [NOAA AI collection](https://registry.opendata.aws/aiwp/) packages all leads in a NetCDF file. Use `-p gfs` or `-p ifs` to select the initialization and check the file size first.

Some JMA and Météo-France products hold a block of leads. A request selects the file covering that lead and preserves its contents. For archives and monthly products such as ERA5, the requested date selects the corresponding file. Check the actual field times when reading a multi-time object.

### NOAA model archives

The [NCEI model store](https://www.ncei.noaa.gov/oa/prod-model/index.html) lists available dates under each prefix. Select an explicit UTC run and check the inventory for that grid. The archive has gaps. Whole-file availability and index availability can differ.

```sh
oxinwp discover ncei-store north-american-mesoscale-model/access/
oxinwp inventory nam-ncei -r 2025010100 -p 218anl -s ':TMP:2 m above ground:'
oxinwp grib gfs-ncei -p 0p50-fcst -r 2023010100 -s ':TMP:2 m above ground:' --lat 39.1 --lon -94.6 --max-bytes 750000
oxinwp grib gefs-ncei -p b-2p50 -r 2020090100 -f 90 --member 1 -s ':PRES:mean sea level:' --lat 39.1 --lon -94.6 --max-bytes 200000
oxinwp grib eta-ncei -p meso-eta_211 -r 2004010100 --message 2 --lat 39.1 --lon -94.6 --max-bytes 500000
```

* `nam-ncei` selects [NAM](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-mesoscale) grid 218. Use `218` for a forecast through hour 84 or `218anl` for leads 0, 1, 2, 3 and 6. The historical collection uses a separate file naming convention and includes GRIB1 analyses.
* `gfs-ncei` offers half-degree and one-degree analyses and forecasts. The `ncei-store` source provides text inventories for field selection.
* `gefs-ncei` has separate A and B files at 1° and 2.5°. Member 0 is the control. Perturbations run from 1 through 20. Try September 2020. The 2.5° B grid uses 00 and 12 UTC, with leads from 90 through 384 in six-hour steps.
* `eta-ncei` reads Early Eta grid 212 and Meso Eta grids 211, 212, 215 and 218. Use a message number to select a GRIB1 bulletin. These files span June 2003 to May 2005.

### Global analyses, forecasts and reanalysis at NSF NCAR

Start with [GDEX](https://tds.gdex.ucar.edu/thredds/catalog/catalog.html). The archive dates below describe the file naming rules. Use `probe` for a particular date. A product can have gaps.

| Grid ID | Dataset | Selection |
| --- | --- | --- |
| `fnl` | [NCEP Final](https://gdex.ucar.edu/datasets/d083002/) | One-degree analyses from 30 July 1999 at 18 UTC. GRIB2 starts at 12 UTC on 6 December 2007. Earlier files use GRIB1. |
| `gdas-fnl` | [Quarter-degree GDAS Final](https://gdex.ucar.edu/datasets/d083003/) | From 8 July 2015, leads 0, 3, 6 and 9 hours |
| `gdas-sflux` | [GDAS surface fluxes](https://gdex.ucar.edu/datasets/d084004/) | February 2015 to October 2025, three-hour steps to hour 9 |
| `gfs-gdex` | [Main](https://gdex.ucar.edu/datasets/d084001/) and [auxiliary](https://gdex.ucar.edu/datasets/d084003/) GFS files | `0p25` and `0p25b`. Three-hour steps through hour 240. Later leads use 12-hour steps, except the main product uses six-hour steps from 29 August 2022. |
| `core-gdex` | [NOAA CORe](https://gdex.ucar.edu/datasets/d090004/) | Pressure and flux files every three hours, daily or monthly. Use 00 UTC for days, the first day at 00 UTC for months. |
| `cfsr` | [CFS reanalysis](https://gdex.ucar.edu/datasets/d093000/) | 1979–2010, 41 tar products. Choose a day at 00 UTC. Each month has blocks starting on days 1, 6, 11, 16, 21 and 26. The last block extends through the last day of the month. |
| `cfsv2-gdex` | [CFSv2](https://gdex.ucar.edu/datasets/d094000/) | Daily tar files from 2011, 16 products. Select the day at 00 UTC. |
| `ifs-gdex` | [IFS high-resolution fields](https://gdex.ucar.edu/datasets/d113001/) | Pressure analyses by cycle, daily surface analyses and forecasts at 00 UTC, TOGA surface forecasts at 12 UTC. Use `--select` for indices inside these files. |

```sh
oxinwp discover gdex --contains d084001
oxinwp grib gdas-sflux -r 2025010100 -f 9 --message 1 --lat 39.1 --lon -94.6 --max-bytes 1500000
oxinwp archive cfsr -r 2009010100 --limit 3
oxinwp archive cfsr -r 2009010100 --offset 0 --message 1 --lat 39.1 --lon -94.6 --max-bytes 250000
oxinwp nc ifs-gdex -r 2025010100 -p an.pl --field T --select level=0..1 --lat 14.6 --lon 120.98 --max-bytes 500000
```

For a tar archive, the date identifies the container. List its members first and choose the header offset that names the desired run. Offset zero selects the first entry, which can be from a different day. `--message` counts GRIB messages within one regular file starting at 1. The byte budget includes the 512-byte tar header, skipped GRIB headers and the selected message. This operation creates no files. To save the entire member, use `--output` and omit `--message`.

For IFS, `-v` selects the file code and `--field` names a variable inside it. For example, the default `an.pl` file uses code `128_130_t` and field `T`. List variables by omitting `--field`. A dimension selection is inclusive and zero-based. Read the returned coordinates to identify the actual pressure or forecast hour. Small Float32 selections from these grids use [OPeNDAP](https://docs.opendap.org/index.php/ProgrammerGuideChapter6) so one sample can avoid a whole compressed volume. The client reads coordinates from the file, checks the dataset, field, dimensions and both array counts in the response, then rechecks the file size and validator. `transfer.subset_requests` counts these server-side subsets. The server can limit simultaneous requests. Use `-j 1` and retry later if it returns HTTP 429.

### NAVGEM single-field archive

Use `navgem-godae` for [US Navy 0.5° files](https://nrlgodae1.nrlmry.navy.mil/ftp/outgoing/fnmoc/models/navgem_0.5/) and `navgem` for the operational multi-field bundle. The archive stores one field per object. Most fields are GRIB1. The top-of-atmosphere infrared flux is GRIB2. The archive cycles at 00 and 12 UTC. File retention varies by level, variable and lead.

```sh
oxinwp discover godae 2025/2025010100/ --contains air_temp
oxinwp show navgem-godae
oxinwp grib navgem-godae -r 2025010100 -p 2m --message 1 --lat 14.6 --lon 120.98 --max-bytes 950000
oxinwp grib navgem-godae -r 2025010100 -p pressure -v geop_ht -l 500 --message 1 --lat 14.6 --lon 120.98 --max-bytes 950000
oxinwp grib navgem-godae -r 2025010100 -p 10m -v wnd_ucmp -f 1 --message 1 --lat 14.6 --lon 120.98 --max-bytes 950000
```

Use hPa for `pressure` and metres for `visibility`. Pressure defaults to 500 hPa, or 850 hPa for aerosol concentrations. Visibility levels range from 1,000 through 18,000 m in 1,000 m steps. Select `2m`, `10m` or `19.5m` directly for near-surface fields. Use three-hour leads through 180 hours where available. The archive also has early hourly 10 m winds. The catalog validates level combinations and precipitation intervals. The live `index.asc` listing is the best guide to which leads are present for a specific run.

### National Digital Forecast Database

The [NWS digital forecast grids](https://vlab.noaa.gov/web/mdl/ndfd-grid-data) carry forecaster-produced guidance. The [public archive](https://registry.opendata.aws/noaa-ndfd/) uses a different issue minute for each element and region. A file holds multiple forecast times.

| Input | Meaning |
| --- | --- |
| `-p auto` or `-p auto-extended` | Pick a common grid for all sites that carries the requested element. Automatic selection defaults to temperature. |
| `-p conus`, `alaska`, `hawaii`, `puertori`, `guam`, `oceanic` | Choose a sector. Add `-extended` for days 4 through 7. The oceanic default is wind direction. |
| `-p conus-5km`, `alaska-6km`, `puertori-88` | Select alternate archive files. The first two also accept `-extended`. |
| `-p conus-14d`, `alaska-30d`, `conus-5km-90d` | Choose one of the 14-, 30- or 90-day outlook periods for CONUS or Alaska at either resolution. |
| `-r 202501010047` | Use the exact UTC issue minute. Omit to look for the latest publication. |
| `--as-of 202501010048` | Find the newest issue at or before this cutoff. The lookup checks this UTC day and its predecessor, or two calendar months for 30- and 90-day outlooks. |
| `--valid 2025010106` or `--message 2` | Choose the actual validity or interval end in the GRIB header, or a one-based message number. Without either, list the available times or sample the first message at the supplied sites. |

```sh
oxinwp show ndfd
oxinwp discover ndfd wmo/temp/2025/01/01/
oxinwp ndfd -p guam -r 202501010047
oxinwp ndfd -p auto --as-of 202501010048 --valid 2025010106 --lat 13.5 --lon 144.8
oxinwp ndfd -p conus-30d -v tmpabv30d --as-of 202501161800 --lat 35.22 --lon -97.44
oxinwp grib ndfd -r 202501010047 --message 1 --sparse --lat 35.22 --lon -97.44
oxinwp fetch ndfd -p guam -r 202501010047 -o guam.grib2 --max-bytes 25000
```

The dedicated command accepts `--points` with an array of `id`, `latitude` and `longitude` objects. Automatic selection checks projected cell bounds. A site inside a grid can still fall on a missing value. Split a request if its sites need different sectors. Use `show ndfd` for the element codes, including `temp`, `td`, `wspd`, `wdir`, `qpf` and `pop12`. See the [352 checked combinations](ndfd-checks-2026-12-21.csv) for dated examples. Publication schedules and availability can change.

The reader follows [NWS bulletin lengths](https://graphical.weather.gov/docs/grib_design.html) and reads at most 128 messages. The default range budget is 4 MiB, with a 128 MiB maximum. It covers skipped headers, selected data ranges and sampled message trailers. Archive listings are separate. The reader verifies the source version across requests. A full `fetch` checks every message and removes the outer bulletin headings, producing a normal GRIB2 file. Point values use native units. Treat categorical weather codes as codes. GRIB2 probability templates carry an event code and thresholds in JSON. An all-missing field returns null at every site.

### NOAA CPC seasonal guidance

The [Climate Prediction Center](https://www.cpc.ncep.noaa.gov/products/NMME/) publishes individual systems, ensemble means and combined North American Multi-Model Ensemble guidance. Browse [the file tree](https://ftp.cpc.ncep.noaa.gov/NMME/) with `oxinwp discover cpc realtime/` or `oxinwp discover cpc realtime_anom/`. The `cpc-` prefix selects this distribution. The separate `nmme-` entries below use the NCEI archive.

Use the eighth of the issue month at 00 UTC as the key. Leave the forecast hour at zero and select a target within the file. The six current entries `cpc-canesm5`, `cpc-gem52`, `cpc-cfsv2`, `cpc-ccsm4`, `cpc-cesm1` and `cpc-nmme` can search backward one month per attempt. Give an explicit run for historical entries and GRIB1 products. Coverage varies by system and month. A directory can exist before a file appears.

| Product | Selection |
| --- | --- |
| `forecast`, `anomaly` | For the ensemble use `--field fcst --select ensmem=0,target=0`. Indices start at zero. |
| `mean`, `mean-anomaly` | Select `--field fcst --select target=0` for the first target. |
| `climatology` | The issue month selects the file, independent of year. Use `--field clim`. |
| `monthly`, `seasonal`, `monthly-adjusted`, `seasonal-adjusted` | Use `cpc-nmme` and choose `prob_above`, `prob_norm` or `prob_below`. |
| `grib-member`, `grib-mean`, `grib-mean-anomaly` | Use `grib --message 1` for the first GRIB1 message. Individual member filenames use one-based `--member`. |

```sh
oxinwp show cpc-cfsv2
oxinwp nc cpc-canesm5 -r 2026120800 -v tmp2m --field fcst --select ensmem=0,target=0 --lat 14.6 --lon 120.98
oxinwp nc cpc-nmme -r 2026120800 -p seasonal-adjusted --field prob_above --select target=0 --lat 35.22 --lon -97.44
oxinwp grib cpc-cfsv1 -r 2012010800 --message 1 --lat 14.6 --lon 120.98
```

Omit `--field` to inspect dimensions and units. The variable flag `-v` chooses the file, usually `tmp2m`, `prate` or `tmpsfc`. Read [the dated file samples](cpc-checks-2026-12-21.csv) for exact paths. The reader preserves the provider's values and unit labels. In the December 2026 adjusted seasonal example, the three probability values summed to approximately 1 even though the file labels them as percent. Check the scale before converting or plotting.

### NOAA ARL archives and forecasts

Use `arl` to inspect or sample [NOAA READY meteorological data](https://www.ready.noaa.gov/archives.php) in the [ARL packed format](https://www.ready.noaa.gov/hysplitusersguide/S141.htm). No transport model or external decoder is required. The CLI accepts a model ID, a local file or a direct HTTP(S) URL.

```sh
oxinwp discover arl gdas1/2025/ --contains jan25.w1
oxinwp arl gdas-arl -r 2025010100 --time 2025010409
oxinwp arl ngm -r 1995010100 --slot 8 --field MSLP --lat 39.1 --lon -94.6 --verify-field --max-bytes 8192
oxinwp arl mm5 -r 1984010100 --time 198401010030 --field PRSS --lat 38.8 --lon -77.2
oxinwp arl rrfs-arl -p ak -r 2026120100 --field T02M --cell 1,1 --max-bytes 8192
oxinwp arl gefs-ready --member 30 -f 360 --field T02M --lat 14.6 --lon 120.98
```

**Archives.** Use `-r` to select the file. A daily, weekly or monthly file can start before that date. Choose a record with `--time` (exact UTC including optional minutes) or `--slot` (zero-based). Omit both to read the first record. The index reports the time, lead, grid, level coordinates and available fields. There is no interpolation across missing times. Dates in the file use two digits for the year and are interpreted in the range 1948–2047.

| Archive IDs | File selection |
| --- | --- |
| `ngm-arl`, `edas-arl`, `fnl-arl` | Days 1–15 or 16–end of month. Choose `nh` or `sh` for FNL. |
| `gdas-arl`, `gfs-arl` | GDAS `1p00` starts on days 1, 8, 15, 22 and 29. GDAS `0p50` and both GFS products use daily files. |
| `nam-arl`, `hrrr-arl`, `rrfs-arl` | NAM uses daily files. HRRR and RRFS use six-hour blocks except for daily RRFS Hawaii and Puerto Rico files. |
| `narr-arl`, `reanalysis-arl` | Monthly North American and global reanalysis. |
| `wrf27-arl`, `mm5-arl` | Daily average or instantaneous WRF output and monthly 1984 MM5 files with half-hourly records. |
| `armr-arl` | One 17-record Argentina case starting at `2008072912`. Coordinates use the file's rounded 0.33° increment. |
| `cfsr-arl`, `wrf-costex`, `wrf-captex` | Limited experiments. See `show` for dates. Use `--cell` for CAPTEX. |

**Recent forecasts.** For [READY forecast files](https://www.ready.noaa.gov/data/forecast/) use `-f` to select both the segment and the exact valid time. Do not supply `--slot` or `--time`. Use `discover ready forecast/YYYYMMDD/` with an actual UTC date to check retention. The index lead can exceed the two-digit field label.

| Forecast ID | Selection |
| --- | --- |
| `gfs-ready` | `0p25` every three hours through 357. `1p00` every three hours through 240, then six-hourly through 384. |
| `gefs-ready` | Control member 0 and perturbations 1–30 through 360 hours. Six-hourly after 240. |
| `hrrr-ready` | Hourly sigma and pressure grids through hour 18. |
| `rrfs-ready` | CONUS, Alaska, Hawaii and Puerto Rico through 48 hours, North America through 84 and moving fire weather nest hours 1–36. |
| `refs-ready` | Members 1–5 through 35 hours. The client switches CONUS and Alaska files at hours 6, 17 and 30. |

**Fields and coordinates.** Use `--field` for a comma-separated list of native codes. Each code is read at every requested `--z` index, starting with surface index 0 by default. Check the printed coordinate and vertical type before interpreting the level. The reader returns the stored quantity without unit conversion or wind rotation. Specify `--lat` and `--lon`, a JSON `--points` file or a zero-based `--cell column,row`. Geographic selection uses the header of the selected time record for regular latitude/longitude, Lambert conformal, polar stereographic and Mercator grids. A cell on an unsupported projection has no geographic coordinates. Model search combines regional product footprints and does not predict moving nest positions.

**Bytes and integrity.** The client reads a fixed-size index, the required time headers and one prefix per selected field through the last requested cell. All sites share that read. The default 16 MiB payload limit covers index and field reads for the successful file. The maximum is 128 MiB. Time records must have equal sizes and sorted timestamps. Remote files must allow range requests and supply an ETag or last-modified timestamp. A changed validator or size stops the read. Prefixes cannot establish the checksum of a complete field. Use `--verify-field` to require a nonzero checksum and a full read of each chosen field. Inspect `fields[].checksum_verified` and `transfer` in JSON. Whole-file downloads require an explicit byte limit.

See [Python examples](workflows.md#python) for `Client.arl`. In Rust, build an [arl::Selection](../src/arl/reader.rs) and use `arl::read` locally or `Client::arl` on resolved sources. Call `selection.select_forecast(&query)?` before reading a READY forecast.

### Japanese forecasts and daily grids

[Kyoto University's Research Institute for Sustainable Humanosphere](https://database.rish.kyoto-u.ac.jp/arch/jmadata/) serves JMA data. The [recent forecasts](https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/latest/) bundle leads by cycle. The [daily grids](https://database.rish.kyoto-u.ac.jp/arch/jmadata/data/gpv/netcdf/) assemble analyses and short forecasts by UTC day. Daily data may arrive more than a day later. Check the source's terms and attribution guidance.

| Model | Products | Time selection |
| --- | --- | --- |
| `msm-nc` | `surface`, `pressure` | Recent MSM cycles every 3 h. Hours 0–33 in one file, hourly for surface and every 3 h for pressure. |
| `msm-daily` | `surface`, `pressure`, `r1h` | Use 00 UTC. The pressure series starts 1 July 2002. The other two start 2 July 2002. |
| `rsm-daily` or `rsm` | `surface`, `pressure`, `r1h` | Use 00 UTC from 1 July 2002 through 20 November 2007 for the Regional Spectral Model. |

```sh
oxinwp nc msm-nc -p pressure --field temp --select time=@33,p=@850 --lat 35.68 --lon 139.69 --json
oxinwp nc msm-daily -p pressure -r 2025010100 --field temp --select time=@6,p=@850 --lat 35.68 --lon 139.69
oxinwp nc rsm-daily -p r1h -r 2005010100 --field r1h --select time=@24 --lat 35.68 --lon 139.69
```

For these files leave `-f` at zero and select the time inside the file. The daily surface axis spans 00–23 UTC, pressure spans 00–21 UTC every three hours and hourly precipitation spans 01–24 UTC. Check `timestamps` and `units` in JSON before combining series. For example, 850 hPa was at index 4 in the January 2005 MSM sample, 5 in January 2025 and 2 in the 2005 RSM sample. Early temperature files report Celsius and recent files use kelvin. The reader preserves the source units. For longer forecast leads see the original `msm` GRIB2 bundles.

### DWD wave grids

The [DWD maritime directory](https://opendata.dwd.de/weather/maritime/wave_models/) publishes one compressed GRIB2 message per cycle, field and lead. Use `--message 1`. A point read downloads the compressed field and decodes it in memory. The rolling directories can still hold the preceding run during publication. Check the returned reference time.

| Grid | Coverage | Runs UTC | Lead hours |
| --- | --- | --- | --- |
| `cwam` | North Sea and Baltic coastal waters | 00, 12 | 0–78 hourly |
| `ewam` | European waters | 00, 12 | 0–78 hourly |
| `gwam` | Global ocean | 00, 12 | 0–174 every 3 hours |

```sh
oxinwp grib cwam -p swh --message 1 --lat 55 --lon 7 --max-bytes 500000
oxinwp grib ewam -p shww --message 1 -f 6 --lat 55 --lon 7 --max-bytes 1000000
oxinwp grib gwam -p mpts --message 1 -f 24 --lat 55 --lon 7 --max-bytes 1800000
```

All three grids include combined waves (`swh`, `mwd`, `tm10`), swell (`shts`, `mdts`, `mpts`, `ppts`), wind waves (`shww`, `mdww`, `mpww`, `ppww`) and 10 m wind direction and speed (`dd_10m`, `sp_10m`). The [GRIB2 parameter table](https://www.nco.ncep.noaa.gov/pmb/docs/grib2/grib2_doc/grib2_table4-2-10-0.shtml) distinguishes wind-wave height in metres (`WVHGT`) from mean wind-wave period in seconds (`WVPER`). A grid can contain missing values on land.

### WRF and Japanese case archives

```sh
oxinwp nc wrf-nardda -r 2025010100 --field LU_INDEX --lat 39.1 --lon -94.6 --max-bytes 70000
oxinwp nc wrf-nardda -r 2025010100 --field U --select bottom_top=0 --lat 39.1 --lon -94.6 --max-bytes 230000
oxinwp grib msm-2011 -p hybrid -r 2011031100 --message 1 --sparse --lat 35.68 --lon 139.69 --max-bytes 4096
oxinwp grib jma-precip-2011 -r 201103110030 --message 1 --lat 35.68 --lon 139.69 --max-bytes 150000
```

The [NARDDA archive](https://www.ready.noaa.gov/data/archives/NARDDA/) holds hourly WRF subsets in gzip-compressed classic NetCDF, organized by year from 1980. For `nc`, use `wrf-nardda`, the alias `nardda` or a direct URL ending in `.gz`. A single gzip member can contain up to 128 MiB of uncompressed data. The client reads the compressed prefix and size footer and keeps previously inflated bytes in memory. The transfer limit counts the compressed bytes. A late variable may require nearly all of the object. A prefix cannot establish the CRC of the entire stream. Use `fetch` with an explicit byte limit and `unpack` to save a complete file.

Where geographic arrays are incomplete, the client uses the file's WRF Lambert projection, grid spacing and centre. It validates the dimensions and accounts for the half-cell offset of staggered wind fields. The component values keep their native orientation. Use dimension indices on a cropped grid whose dimensions differ from the declared domain.

The [March 2011 Japan case](https://www.ready.noaa.gov/data/archives/JMA/) covers 11–31 March. `msm-2011` selects three-hourly `land`, `sst` and `hybrid` analyses. Use `--sparse` and a subfield number to avoid transferring the full GRIB2 message. `jma-precip-2011` uses half-hourly timestamps and run-length packing. Omit `--sparse` for this product. See [sample results](performance.md#compressed-wrf-and-japanese-archive-reads).

### Station guidance

Use `oxinwp models --mos` for the offline list. A station forecast is a time series. Use [BUFKIT](#station-soundings) for vertical profiles. The [Iowa State MOS archive](https://mesonet.agron.iastate.edu/mos/) and [DWD station feeds](https://opendata.dwd.de/weather/local_forecasts/) publish different variables and schedules.

| ID | Forecast | Selection |
| --- | --- | --- |
| `gfs`, `mex`, `lav` | GFS MOS, extended GFS and LAMP guidance | Four-character US station, latest or archived issue |
| `nbs`, `nbe` | National Blend short and extended guidance | Station and issue. Historical cycle hours vary |
| `avn`, `eta`, `nam` | Archived US guidance | Station and explicit `-r` |
| `swsmos` | Hourly DWD road weather | Up to 16 road stations or a coordinate, explicit larger budget |
| `mosmix-l` | DWD station blend, typically 247 hours | Individual station file, 03, 09, 15 or 21 UTC |
| `mosmix-s` | Hourly DWD blend, 240 hours | One all-station archive, explicit larger budget |
| `mosmix-snow` | Hourly DWD snow guidance, 48 hours | Selected mountain stations |
| `dmo-icon`, `dmo-icon-3h` | Direct global ICON station output | Hourly leads 1–78 or three-hourly leads 78–168 |
| `dmo-icon-eu` | Direct ICON European nest | Hourly leads 1–78 |

```sh
oxinwp stations Berlin
oxinwp stations --lat 14.6 --lon 120.98 --limit 3
oxinwp mos mosmix-l --icao KORD --inventory
oxinwp mos mosmix-l --lat 14.6 --lon 120.98 --max-distance-km 35 -f 1 --field TTT,Td
oxinwp mos dmo-icon-3h 98429 -f 168 --field TTT,FF
oxinwp mos dmo-icon-eu 10384 -f 24 --field TTT
oxinwp mos mosmix-snow Z901,Z905 --field TTT --json
oxinwp mos avn KDSM -r 2002060100 -f 6 --field tmp,dpt
oxinwp mos eta KDSM -r 2005010100 --inventory
oxinwp mos nbe KDSM -r 2025010101 --field tmp,wsp
```

The [DWD station directory](https://www.dwd.de/DE/leistungen/met_verfahren_mosmix/mosmix_stationskatalog.cfg?view=nasPublication&nn=16102) lists IDs, names, elevation and some ICAO codes. Its 5,649 entries on 21 December 2026 covered only part of the 6,045 MOSMIX-L station folders. Use a known ID directly to skip lookup. Codes shared by several sites return the candidate IDs. Coordinate queries for individual files use the nearest directory entry. The station has to exist for that product. The two hourly blends search the stations in the actual file. Distances refer to the returned station coordinates. Always set a distance limit if a distant site would be unsuitable.

DWD keeps a short rolling history. Direct ICON files use 00 and 12 UTC runs. For the latest, the client checks the station's [issue directory](https://opendata.dwd.de/weather/local_forecasts/dmo/icon/single_stations/98429/kmz/) and validates the full timestamp inside the file, including across month boundaries. The two global ICON ranges overlap at hour 78. Each has its own accumulation intervals.

Use `--inventory` to see lead hours and nonempty counts before choosing native field names. The US reader drops columns that are empty for the entire issue. Choose `-f` for elapsed hours from issue or `--valid` for an exact UTC match. Field names are case-insensitive. Missing values stay null in JSON. Categorical strings and zeros are preserved. DWD's [field definitions](https://opendata.dwd.de/weather/lib/MetElementDefinition.xml) include temperature and dewpoint in kelvin (`TTT`, `Td`) and wind in m/s (`FF`). US `tmp` and `dpt` use Fahrenheit and `wsp` uses knots. A null unit means the reader has no unit mapping. Check provider definitions before combining columns.

The default 1 MiB payload limit includes directory requests. The client shares the parsed station directory across lookups. The hourly global feed requires one large compressed file. Request up to 16 comma-separated station IDs together to pay for it once. The reader processes XML incrementally in memory and checks the archive size and checksum. This command allows up to 64 MiB.

```sh
oxinwp mos mosmix-s 01025,01089,01210,02226 --field TTT,FF --max-bytes 67108864 --json
```

#### Road weather

[DWD SWSMOS](https://www.dwd.de/DE/leistungen/swis_swsmos/swis_swsmos_beschreibung.pdf?__blob=publicationFile) reports air temperature (`TL`), pavement temperature (`TS`), dewpoint (`TD`) in °C and road condition (`RC`) as a code. Use `stations --road` to find road IDs. Directory membership and current forecast availability differ. Coordinate requests search the actual issue. The reader streams bzip2 rows, checks issue and valid times, and converts `---` to null. It limits compressed transfers to 8 MiB and expansion to 64 MiB.

```sh
oxinwp stations --road Boeglum
oxinwp mos swsmos A006,V689 -f 1 --field TL,TS,RC --max-bytes 4000000
oxinwp mos swsmos --lat 54.89 --lon 8.91 --max-distance-km 10 --inventory --max-bytes 4000000
```

### Local grids in Germany

[WarnMOS](https://opendata.dwd.de/weather/local_forecasts/warnmos/) bundles multiple lead times in a single bzip2 GRIB2 file. The extended runs at 04, 09, 16 and 21 UTC use `warnmos-long`. Other full hours use `warnmos`. Select the first physical message to inspect its threshold, reference time and validity. The sampled first messages were 10 m gust probabilities above 12.5 m/s.

[SNOW4](https://www.dwd.de/DE/leistungen/snow/snow4_output_metadaten_datenformate_pdf.pdf?__blob=publicationFile) publishes a 671 × 910 cutout. Each `obdn` (snow depth, cm), `obwn` (water equivalent, mm) and `obnd` (water supply, mm) archive contains six consecutive hours ending at the issue. Append `-6h`, `-12h`, `-18h` or `-24h` to select an earlier block from the same issue. Daily `gdn` and `gwn` are interpolated observations at 06 UTC issued at 12 UTC. Specify the last field with `--valid` or the file issue with `--run`. The latest issue uses the provider's short rolling archive. Missing cells stay null.

```sh
oxinwp grib warnmos --message 1 --lat 51 --lon 10 --max-bytes 1500000
oxinwp snow4 --lat 52.52 --lon 13.40 -p obdn-6h
oxinwp snow4 --points sites.json -p gwn --json
oxinwp fetch snow4 -p obwn --max-bytes 2000000 -o water.asc.zip
oxinwp unpack water.asc.zip -o water.asc --max-bytes 32000000
```

Use `Client.snow4(run, [("Berlin", 52.52, 13.40)], product="obdn")` in Python. The Rust and Python readers and the `snow4` command share the projected nearest-cell calculation, read one ZIP per batch and check the member name, CRC and hourly timestamps. Use `Client.stations(road=True, near=(54.89, 8.91))` for the road directory.

### Seasonal and subseasonal forecasts

Find these stores with `oxinwp models --all Planette`. To see the available fields, run `oxinwp zarr STORE`. Use `--field NAME --runs --json` to read initialization times, member numbers, lead hours and pressure levels. The table describes the arrays observed on 22 December 2026. Forecasts and historical runs share some field names.

| Store | Grid | Fields | Members | Daily lead hours |
| --- | --- | ---: | ---: | ---: |
| `seas5`, `seas5-pl` | 1° single level, pressure | 21, 5 | 0–50 | 24–5160 |
| `seas5-hindcast`, `seas5-hindcast-pl` | 1° single level, pressure | 21, 5 | 0–24 | 24–5160 |
| `ifs-46`, `ifs-46-pl` | 1.5° single level, pressure | 24, 5 | 1–100 | 0–1080 |
| `ifs-46-reforecast`, `ifs-46-reforecast-pl` | 1.5° single level, pressure | 24, 5 | 1–10 | 0–1080 |
| `ifs-46-reforecast-ocean` | 1° ocean | 3 | 1–10 | 0–1080 |

```sh
oxinwp zarr seas5 --field t2m --runs --json
oxinwp zarr seas5-hindcast-pl --field t -r 2005010100 -f 24 --level 850 --member 0 --lat 35.22 --lon -97.44
oxinwp zarr ifs-46-reforecast-ocean --field ssh -r 2006010300 -f 24 --member 1 --lat 0.1 --lon -155.1
```

Use exact UTC initialization and hour coordinates. For multiple leads, use zero-based indices such as `--select lead=0..2` in place of `-f`. An omitted lead, member or pressure level selects the first coordinate. Check the units in the field metadata. The SEAS5 data here are daily forecasts. The [monthly MMSF files](#combined-ensemble-and-seasonal-archives) are a separate product.

Each request pins one Icechunk snapshot. A zero status permits sampling that run for that field. A nonzero status stops the read before downloading a forecast chunk. A missing status has code 255. Within a valid run a masked cell returns null. [Transfer counters and limits](performance.md#seasonal-icechunk-reads) include metadata. The implementation supports these named stores with regular Zarr v3 arrays, native Zstandard chunks and one manifest per array. It rejects external chunk references and unsupported layouts.

The [sample table](seasonal-checks-2026-12-22.csv) contains modified Copernicus Climate Change Service information from [C3S seasonal forecasts](https://cds.climate.copernicus.eu/datasets/seasonal-original-single-levels) via [Planette C3S](https://registry.opendata.aws/planette_c3s_seasonal_forecast_data/), and samples of [ECMWF S2S](https://ecds.ecmwf.int/datasets/s2s-reforecasts?tab=overview) from [Planette IFS](https://registry.opendata.aws/ifs-s2s-forecast-data/) and its [forecast store](https://planette-ifs-46-day.s3.us-east-2.amazonaws.com/README.txt). Accessed 22 December 2026. The Copernicus licence and [CC BY 4.0](https://creativecommons.org/licenses/by/4.0/) respectively govern reuse. Neither the European Commission nor ECMWF is responsible for use of the Copernicus information.

### Station soundings

The [Iowa State archive](https://mesonet.agron.iastate.edu/archive/) stores BUFKIT profiles by station and initialization. These are separate from the gridded products. Check the station directory for each cycle. Examples use Chicago O'Hare.

```sh
oxinwp models --bufkit
oxinwp discover mtarchive 2025/01/01/bufkit/00/gfs/ --contains kord
oxinwp bufkit gfs KORD -r 2025010100 -f 180 --pressure 925,850 --diagnostics --json
oxinwp bufkit sref KORD -r 2014030303 --inventory
oxinwp bufkit sref KORD -r 2014030303 --member mean --shear 925,500
```

Supported station sources are `gfs`, `hrrr`, `nam`, `nam4km`, `rap`, `rrfs`, `ruc` and `sref`. With `--inventory`, inspect each member's fields, index and actual forecast hours. Select by zero-based index, exact label or `mean`. Without a member selector the reader chooses the deterministic profile or the SREF ensemble mean. An absent lead returns an error. The station file may use a different schedule from the gridded forecast.

JSON preserves the native `sounding.fields` order and units in `sounding.levels`. A missing value of −9999 becomes null. The converted profile uses hPa, °C and wind components in m/s. Pressure and height interpolation, shear and diagnostics use that profile. Time, station, location and the original member label stay with the sounding.

A plain station file can be sampled in ranges. The reader checks the requested forecast hour inside a complete profile before returning it. If the estimated offset misses, it reads the gaps and reuses the bytes already fetched. Inventories and compressed SREF BUZ files require the complete object. The default payload limit is 4 MiB and the maximum is 8 MiB. Inflation of the single ZIP member is limited to 32 MiB in memory.

Use `--hours all` or `--hours 0,6,12` to get an ordered series of native soundings from one full station file. For just one hour use `-f` to retain sparse reads. Series reject duplicate hours, missing requested leads, changes of station or run and mixed members. For an existing file, replace the model, station and run with `--file PATH`. Local files use the same size limits. A file URI appears in local output.

```sh
oxinwp bufkit gfs KORD -r 2025010100 --hours 0,6,12 --json
oxinwp bufkit --file station.buf --inventory
oxinwp bufkit --file station.buf --hours all --json
oxinwp bufkit --file ensemble.buz --member mean -f 0 --diagnostics
```

### Canadian grids

The [Canadian weather data directory](https://dd.weather.gc.ca/today/) separates current regional NetCDF files by run and seasonal GRIB2 files by year and month. For files with short retention, omit `-r` to find a recent cycle.

```sh
oxinwp discover msc today/model_cansips/100km/forecast/2026/12/
oxinwp latest cansips
oxinwp grib cansips -r 2026120100 -p P01M-P03M --message 1 --lat 14.6 --lon 120.98 --max-bytes 100000
oxinwp urls cansips -p P01M-P03M --valid 2027040100 -v PrecipAccum-ProbGT70Pct
oxinwp grib cansips-hindcast -r 2010010100 -p P11M --message 1 --lat 14.6 --lon 120.98 --max-bytes 400000
oxinwp nc hrepa --field Precip-Accum06h --select ensemble=0 --lat 45.4 --lon -75.69
oxinwp nc nsrps-caldas --field tt --lat 45.4 --lon -75.69
oxinwp nc ohps -f 48 --field WaterLvlRiver --lat 46.8 --lon -71.202
```

**Seasonal forecasts.** The [CanSIPS archive](https://eccc-msc.github.io/open-data/msc-data/nwp_cansips/readme_cansips-datamart_en/) has separate files for member fields and probability products. `cansips` supports the layout from November 2023. `cansips-hindcast` covers 1990–2020. Use the first of the issue month at 00 UTC. Select one of 12 lead months (`P00M` through `P11M`) or one of ten three-month windows for forecasts. Leave the hour at zero. The valid time is the **exclusive end** of the interval. For a December 2026 initialization, `P00M` ends January 1, 2027 and `P01M-P03M` covers January through March, ending April 1.

Monthly files default to `AirTemp` at `AGL-2m`. Other member fields include `AirTemp -l ISBL-0850`, `WindV -l ISBL-0200`, `GeopotentialHeight`, `PrecipRate`, `Pressure`, `WaterTemp` and `SeaSfcHeight-Geoid`. Select the individual GRIB message with `--message`. The three-month default is `AirTemp-ProbAboveNormal`. Other probability variables use suffixes such as `-ProbNearNormal`, `-ProbBelowNormal` and `-ProbGT70Pct`. Available variables and periods vary by issue. Use the provider's filename for the threshold if the GRIB metadata leaves the limits empty. Some probability files leave the end timestamp zero. For a single Canadian monthly probability message with an explicit month offset and duration, the reader recovers the end in memory. Saved bytes remain unchanged. Use a full message read for compressed packing outside the supported sparse templates.

**Land, precipitation and rivers.** HREPA provides six-hour precipitation analyses at 00, 06, 12 and 18 UTC. The default variable has an ensemble dimension. [NSRPS-CaLDAS](https://eccc-msc.github.io/open-data/msc-data/nwp_caldas-nsrps/readme_caldas-nsrps-datamart_en/) provides 1.5 m air temperature, soil and snow fields every three hours. [OHPS](https://eccc-msc.github.io/open-data/msc-data/nwp_ohps/readme_ohps_en/) covers the St. Lawrence with hourly analyses and forecasts through 48 hours at 00, 06, 12 and 18 UTC. Use `-v` and `-l` for the file parameter and level. Use `--field` for the NetCDF variable inside. On land the water-level value can be null.

When the field declares a supported [CF mapping](https://cfconventions.org/cf-conventions/cf-conventions.html) for rotated latitude/longitude, spherical Lambert conformal conic or polar stereographic coordinates, the reader projects the requested coordinates and chooses the nearest position on each native axis. It returns the selected indices, axis coordinates, and geographic cell center. This skips reading the full auxiliary coordinate arrays. Supported polar grids include spheres and ellipsoids with a standard parallel. Axis units can be meters, kilometers or the 100 km units used by TOPAZ5. Unknown mappings fall back to auxiliary geographic coordinates when available. A compressed data chunk can still span an entire field.

### Seasonal forecasts

The [North American Multi-Model Ensemble](https://www.ncei.noaa.gov/products/weather-climate-models/north-american-multi-model) archive supplies one NetCDF file per initialization, variable and, where applicable, member. Use `-v` for the file code and `--field` for the variable inside the file. For example, the default file code `g500` contains a field named `g`. Leave the lead at zero and select forecast steps inside the file. Field and dimension names are case-sensitive.

| Archive | Sample UTC run | Members | Time dimension |
| --- | --- | --- | --- |
| `nmme-cancm3` | 2019010100 | 1–10 | `time` |
| `nmme-cancm4` | 2024010100 | 1–10 | `time` |
| `nmme-gemnemo` | 2024010100 | 1–10 | `time` |
| `nmme-ccsm4` | 2024010100 | 1–10 | `TIME` |
| `nmme-geos5` | 2025010109 | 1–4 | `time` |
| `nmme-cfsv2` | 2025020100 | Select by run | `forecast_time` |

```sh
oxinwp discover ncei-store north-american-multi-model-ensemble/access/
oxinwp show nmme-geos5
oxinwp nc nmme-ccsm4 -r 2024010100 -v g500 --member 1 --field g --select TIME=0..7 --lat 14.6 --lon 120.98 --values --max-bytes 260000
oxinwp nc nmme-cfsv2 -r 2025020100 --field g --select forecast_time=0..7 --lat 14.6 --lon 120.98 --values --max-bytes 260000
```

Daily products use the first day of the month. GEOS-5 uses 09 UTC. The older `geos` directory provides an alternate source for 2018. CFSv2 has six-hour steps and selected runs on the first and final days of the month. Its February files use the 28th in 2016 and 2024 and the 29th in 2020. January 1 runs can appear under the previous year's directory. Use `nc` without a field to inspect a file before reading a slice.

### Rapid Update Cycle grids

The [NOAA RUC archive](https://www.ncei.noaa.gov/products/weather-climate-models/rapid-refresh-update) holds separate analysis and forecast products. Supply an explicit run. The table lists the observed date range of the [historical forecast folders](https://www.ncei.noaa.gov/oa/prod-model/index.html). Some days, hours and inventories are absent. Lead availability varies by cycle.

| Product | Grid | Forecast dates | Encoding |
| --- | --- | --- | --- |
| `211` | 81 km | 2002-05-01 through 2005-07-05 | GRIB1 with WMO headings |
| `236` | 40 km | 2002-05-01 through 2005-07-05 | GRIB1 with WMO headings |
| `252` | 20 km | 2009-11-24 through 2012-05-01 | GRIB1 |
| `130` | 13 km | 2011-06-20 through 2012-05-01 | GRIB2 |

```sh
oxinwp grib ruc -p 211 -r 2005050100 -f 3 -s ':TMP:2 m above' --lat 35.2 --lon -97.4
oxinwp plan ruc -p 236 -r 2005050100 -f 3 -s ':TMP:2 m above'
oxinwp inventory ruc -p 252 -r 2012010100 -f 3
oxinwp grib ruc -p 130 -r 2012010100 -f 3 -s ':TMP:2 m above' --lat 35.2 --lon -97.4
oxinwp inventory ruc -p 130anl -r 2010010100
```

Forecast leads end at 12 h. Grid 211 uses 3, 6, 9 and 12 h. NOAA documents missing and mislabeled early grid 211 records. For analyses use `130anl` or `252anl` at 0 or 1 h. Both analysis products support the indexed `ncei-store` mirror in addition to the original `ncei` download. The text inventory suffix is `.inv`. Match `:TMP:2 m above` to accommodate both `gnd` and `ground` in these files.

Old bulletins have 21-byte headings between fields. Their inventory offsets point directly at the GRIB bytes. A byte range may include the next heading. The transfer budget includes these bytes. The reader removes the headings before decoding and `fetch` saves a normal GRIB file. Use `--message` with `grib` to read a physical message when an inventory is absent.

### Archived IFS and AIFS runs

```sh
oxinwp inventory ifs-04 -r 2023120106 -p oper
oxinwp urls ifs -r 2024020106 -p wave
oxinwp urls aifs -r 2025010100
```

The `ifs-04` entry covers the 0.4° archive from 2023011800 through 2025022500. The 0.25° `ifs` archive starts at 2024013106. The resolver follows [ECMWF open data](https://www.ecmwf.int/en/forecasts/datasets/open-data) object names, including the older directory layout before 2024022806. For 06 and 18 UTC, choose `oper` or `wave`. The resolver selects `scda` or `scwv` automatically for runs before 2026051206.

The older deterministic products end at 90 hours for 06 and 18 UTC and 240 hours for 00 and 12 UTC. For 0.25° runs from 2024111206 these limits rise to 144 and 360 hours respectively. Experimental `aifs` runs from 2024022806 through 2025022500 support `oper` only. The resolver uses the `aifs-single` directory starting at 2025022506. Individual dates can have gaps.

### RRFS retrospective periods and GDAS ensemble files

```sh
oxinwp discover rrfs-retro retro_output_final/
oxinwp grib rrfs-retro -r 2024052000 -s ':TMP:2 m above ground:' --lat 21.3099 --lon -157.8581
oxinwp nc enkfgdas -r 2026121900 -f 3 --member 80 --field tmp2m --select time=0 --select grid_yt=320 --select grid_xt=516 --max-bytes 6000000
```

The [NOAA RRFS archive](https://registry.opendata.aws/noaa-rrfs/) contains three retrospective periods. Use explicit UTC runs in 2023070118–2023073118, 2024010812–2024020818 or 2024050212–2024053118. The four regions are `conus`, `ak`, `hi` and `pr`. Point requests select the region automatically. The Hawaiʻi and Puerto Rico products use [GRIB2 Mercator coordinates](https://codes.ecmwf.int/grib/format/grib2/templates/3/10/).

Use `enkfgdas` for [NOAA GDAS](https://registry.opendata.aws/noaa-gfs-bdp-pds/) ensemble surface forecasts in NetCDF. It accepts members 1 through 80 at leads 3, 6 and 9 hours. Use a recent run if the sample date has expired. Omit the field and selections to inspect variable names, dimensions and units.

### ECMWF fine grids and ensemble statistics

```sh
oxinwp inventory ifs-01 -p oper-pl -f 6 -s ':t:850 pl:'
oxinwp grib ifs-01 -p oper-sfc -s ':2t:' --lat 14.6 --lon 120.98
oxinwp inventory aifs-ens -p enfo-ep -f 240 -s ':2t:sfc:step=12:type=es:'
```

For the 0.1° IFS files, choose `-sfc` for surface fields or `-pl` for pressure levels. Use `show ifs-01` to see the available streams. Statistical products with `-ep` contain multiple steps. The lead of 240 or 360 hours selects the bundle. Select the actual forecast step and statistic in the index.

Some AIFS `enfo-ep` indexes restart byte offsets at zero for each of the mean, probability and spread sections. The client recognizes only this ordered sequence for the specific AIFS product. It checks contiguous offsets in each section, the combined file length, a common HTTP validator and three GRIB2 headers before exposing absolute offsets. This adds three 16-byte checks when loading such an index. Other overlapping inventories remain errors.

### Italy and German reanalysis

```sh
oxinwp discover italy
oxinwp grib icon-2i -p pressure -v T -l 850 --message 2 --lat 44.5 --lon 11.34
oxinwp probe shyfem -p ECMWF-assim
oxinwp discover italy SUBSEASONAL/
oxinwp urls italy-seasonal -r 2026120100 -p m2
oxinwp discover dwd-rea
oxinwp probe icon-dream-eu -p daily -r 2025010100 -v T_2M
oxinwp probe cosmo-rea6 -p hourly -r 2018010100
oxinwp nc cosmo-r6g2 -r 2025010100 -p monthly -v tas
```

[ItaliaMeteo](https://meteohub.agenziaitaliameteo.it/ui/user-guide?lang=en) distributes multi-step files. Use lead zero for the file. Use `--message` to choose a physical GRIB message or `nc --select` for NetCDF. For ICON-2I, MOLOCH AIM and WRF, `-v` takes the provider's variable name, `-l` takes pressure in hPa for `pressure` or a depth index for `soil`. Seasonal `m0` denotes the issue month. Subseasonal `w1` starts on the first Monday after the issue date.

The [DWD reanalysis archive](https://opendata.dwd.de/climate_environment/REA/) contains [ICON-DREAM](https://opendata.dwd.de/climate_environment/REA/ICON-DREAM-EU/Readme_intro_ICON.pdf), COSMO-REA6 and COSMO-R6G2. A UTC midnight selects the interval. ICON-DREAM provides monthly files, a native grid and constant fields. COSMO-REA6 runs from January 1995 to August 2019. Its hourly 3D files are bzip2-compressed tar archives. `unpack` removes the compression layer. COSMO-R6G2 daily and monthly products use complete annual files. Inspect partial years with `discover dwd-rea` and verify the size with `probe` before any whole-file transfer.

### NASA forecasts, analyses and seasonal ensembles

```sh
oxinwp nc geos-fp -r 2026121800 -f 1 --field T2M --lat 14.6 --lon 120.98
oxinwp nc geos-cf -r 2026121809 -p aqc -f 1 --field O3 --lat 14.6 --lon 120.98
oxinwp urls geos-fp-das -r 2026121800 -p inst3_3d_asm_Np
oxinwp urls geos-cf-ana -r 2026121700 -p htf -l 15
oxinwp discover gmao geos-s2s-3/NRT/SubC/
oxinwp nc geos-s2s -r 2026121200 -p subc --member 1 --field T2M --select time=0..1 --lat 14.6 --lon 120.98
```

The [NASA data portal](https://portal.nccs.nasa.gov/datashare/gmao/) distributes [GEOS-FP](https://portal.nccs.nasa.gov/datashare/gmao/geos-fp/) and [GEOS-CF v2](https://gmao.gsfc.nasa.gov/gmao-products/geos-cf/data-access_geos-cf/) in NetCDF. For forecast means, specify the lead at the **end** of an interval. `urls` reports the file's centre time. For example, `-f 1` on the default 00 UTC GEOS-FP forecast selects 00:30 UTC. For analyses, use the start of the interval. Instantaneous collections use the requested timestamp. Three-hourly products require a multiple of three hours. For half-hourly `inst_30mn_met_c0720sfc` and quarter-hourly `htf`, `-l` sets minutes after the hour.

[GEOS-S2S v3](https://gmao.gsfc.nasa.gov/gmao-products/geos-s2s-3/overview_geos-s2s-3/) files contain multiple times. Use `-v` to choose the file and `--field` to select a variable inside it. Run `nc` without `--field` to see the actual names and dimensions. These can change by issue month. In the checked NMME `z500` files, November 2026 used `.nc4` with field `z500`, and December used `.nc` with field `H`. The client probes the available names before reading a slice. Use `discover gmao geos-s2s-3/NRT/` to check dates.

| Product | Selection | Time convention |
| --- | --- | --- |
| `subc` | Members 1–5, default `tas_2m` | Exact initialization date |
| `nmme` | Members 1–40, default `z500` | Issue month |
| `atm-river` | `H500`, `UFLXQV` or `VFLXQV`. Up to 15 members depending on date | Initialization date in the next month's publication directory |
| `pm25` | Ensemble mean PM2.5 anomaly | Issue month |

### NOAA guidance, analyses and land data

```sh
oxinwp grib 557ww -s ':PRES:surface:.*mean all members' --sparse --lat 14.6 --lon 120.98 --max-bytes 1024
oxinwp latest glmp-subh -p 30 -f 1
oxinwp urls glmp-subh -r 202612192345 -p 30 -f 1
oxinwp latest glmp -p alaska -f 12
oxinwp latest glmp-fields -v td
oxinwp latest cip
oxinwp latest uvi -p noontime -f 48
oxinwp latest stage4 -p pr.24h
oxinwp latest ccpa -p 03h -v hrap
oxinwp latest nldas-noah -p streamflow
```

The [Gridded LAMP](https://vlab.noaa.gov/web/mdl/gridded-lamp) subhourly files use quarter-hour initializations. In `glmp-subh`, `-f` sets whole hours and `-p` adds 00, 15, 30 or 45 minutes. The example starting at 23:45 UTC is valid at 01:15 the next day. Leads range from 15 minutes to six hours. `glmp` uses the nominal hour for the HH30 issuance. `glmp-fields` contains all leads for one selected variable, or use `-p analysis` for the initial field. Use `show` to list variable codes. The [557th Weather Wing inventory](https://nomads.ncep.noaa.gov/gribfilter.php?ds=557ww) can contain a mean and spread for the same variable and level. Narrow the pattern for sparse reads.

For Stage IV and CCPA, set `--run` to the UTC accumulation end. The resolver handles the midnight rollover in CCPA directories. For [NLDAS](https://www.emc.ncep.noaa.gov/emc/pages/numerical_forecast_systems/nldas.php) use the file's date and hour. `latest` checks the two newest eligible daily listings before probing files because production lags by several days. For a specific file use `nldas` with `force-a` or `force-b`, or the `land` and `streamflow` products on `nldas-mosaic`, `nldas-noah`, `nldas-sac` and `nldas-vic`.

### Product and cycle selection

For commands that normally take a model and initialization, `--valid` can select an exact valid timestamp with the forecast lead. It accounts for subhourly offsets and averaging conventions. For example, `urls glmp-subh --valid 202501010100 -p 15` uses the 00:45 UTC cycle. Invalid cycle and lead combinations fail instead of rounding the time. Use an explicit run for daily files that share timestamps across cycles. For [batches](workflows.md#batch-downloads), `--valid` derives a separate cycle for each lead. A file can contain many valid times. Check its inventory before selecting messages.

```sh
oxinwp urls gdas-wave -p global.0p16 -r 2026121900
oxinwp inventory gfs -p sfluxgrb -r 2026121900 -s ':TMP:'
oxinwp inventory cfs-time -r 2026121900 --member 1 -v tmp2m -s ':24 hour fcst:'
oxinwp urls cfs-monthly -r 2026121900 -f 744 --level 06Z
oxinwp urls nam -p firewxnest.hires -r 2025010100
oxinwp urls rrfs-awips -r 2026121900 -f 3
oxinwp urls rrfs-firewx -p prslev -r 2026121900
oxinwp urls urma -r 2026121900 -p pcp_06_mask
oxinwp urls geps-prob -r 2026121900 -v TEMP -l TGL_2m -f 3
oxinwp probe gfs-ncei -r 2025010100 -p 0p50-anl
```

The [CFS archive](https://noaa-cfs-pds.s3.amazonaws.com/?list-type=2&delimiter=/&max-keys=10) groups several lead times in each `daily` object. The tested `tmp2m` inventory contains six-hour steps. For monthly means, the lead chooses a calendar month through month +9 and the optional level chooses a UTC clock. Use `show cfs-time` for variable codes. `rrfs-firewx` moves with the event. Inspect the grid before using a site. The [GFS analysis collection](https://www.ncei.noaa.gov/thredds/catalog/model-gfs-g4-anl-files/catalog.html) and separate 1° forecast archive have different date ranges. In Canada, use `hrdps` for the continental grid and `caps` for the coupled Arctic system. [ECCC retired HRDPS North in June 2025](https://eccc-msc.github.io/open-data/msc-data/nwp_caps/changelog_caps_en/).

### NSSL research archives

The [NSSL catalog](https://data.nssl.noaa.gov/thredds/catalog/customConfig/FRDD.html) includes MPAS, WRF, FV3 and [individual HREF inputs](https://data.nssl.noaa.gov/thredds/catalog/customConfig/FRDD/HREF.html). Availability depends on the experiment and date. Select each contributor by its own initialization. Combined HREF means, spreads and probabilities are separate products. The current regional ensemble uses `refs`.

```sh
oxinwp discover nssl customConfig/FRDD.xml
oxinwp grib href-members -r 2025010100 -p hiresw_conusarw --message 1 --lat 35.2 --lon -97.4 --max-bytes 2000000
oxinwp archive nssl-wrf -r 2026010100 --limit 2 --json
oxinwp archive nssl-wrf -r 2026010100 --offset 512 --output reflectivity.grib.bz2 --max-bytes 467173
oxinwp verify reflectivity.grib.bz2
oxinwp unpack reflectivity.grib.bz2 -o reflectivity.grib
```

For `nssl-wrf`, `nssl-mpas` and `nssl-fv3`, use `archive` to list at most 64 headers per page. Continue with `--offset` set to `next_offset`, or extract one member with its header offset and a new local path. Offsets are specific to the exact object. Check the member name, size and date first. Extraction verifies the tar checksum, object size and HTTP validator across reads, then writes a receipt. The limit counts stored member bytes. Headers and subsequent decompression are separate. A normal full-file `fetch` can require several gigabytes.

### Radar volume lookup

```sh
oxinwp nexrad KTLX --at 202501010000 --within 15 --json
oxinwp discover nexrad 2025/01/01/KTLX/
```

The first command finds the most recent [Level II volume](https://registry.opendata.aws/noaa-nexrad/) starting at or before the requested UTC instant. The default search spans 15 minutes and permits up to 180. It crosses hour and date boundaries, skips metadata objects and understands older gzip names. Only `--output PATH` saves the original bytes. The default download limit is 64 MiB. These are observations and are excluded from the forecast catalog count.

### Nearshore waves and surface conditions

[NOAA's Nearshore Wave Prediction System](https://www.nco.ncep.noaa.gov/pmb/products/nwps/) publishes a separate set of grids for each forecast office. The catalog covers 36 offices and 144 products observed on [NOMADS](https://nomads.ncep.noaa.gov/pub/data/nccf/com/nwps/prod/).

```sh
oxinwp models nwps --lat 18.47 --lon -66.10 --json
oxinwp grib nwps --message 1 --lat 18.47 --lon -66.10 --max-bytes 300000
oxinwp latest nwps -p hfo-cg3
oxinwp grib nsst -p 0.5 --message 1 --lat 16.5 --lon -66.1 --max-bytes 480000
oxinwp grib seaice-analysis --message 1 --lat 81 --lon 4 --max-bytes 100000
oxinwp show dustcs
```

At the San Juan site, `nwps_products` lists `sju-cg2`, `sju-cg1` and `sju-cg0`. Without `-p`, point requests choose the smallest angular cell area among wave grids containing all sites. Explicit products take precedence. Select CG0 explicitly for tracking guidance. Split a points file if there is no shared grid. The footprint uses the outer cell centers from GRIB2 section 3 in the sampled runs. Coastal masks, land points and later grid changes can affect the result.

The `latest` search reads the chosen office's run directories for up to three UTC days. Only probes of published cycles count against `--attempts`. Each file bundles multiple times. Choose a message number and inspect its attributes before interpreting a value. Use `-r` to repeat a particular issue while it remains online.

The separate `nsst` entry includes the 0.083°, AWIPS and 0.5° real-time SST grids with inventories. `seaice-analysis` has seven daily products. `dustcs` has surface and boundary-layer dust guidance on two grids at 06 and 12 UTC. Check each product for its own units and missing-value convention.

### NOAA coastal and Great Lakes grids

```sh
oxinwp models --lat 42.1 --lon -81.4
oxinwp nc leofs -p regulargrid -r 2026121900 --field temp --select Depth=0 --lat 42.1 --lon -81.4 --max-bytes 500000
oxinwp latest cbofs -p met.forecast
oxinwp latest wcofs -p 2ds -f 1
oxinwp discover nosofs leofs/netcdf/2026/12/19/ --contains regulargrid.f120
```

The [NOAA operational forecast systems](https://tidesandcurrents.noaa.gov/ofs/ofs_faq.html) use different cycles, grid layouts and lead intervals. `regulargrid` on the [public archive](https://registry.opendata.aws/noaa-ofs/) has geographic coordinates. For up to eight sites, the reader checks a 3 × 3 neighbourhood against the expected spacing and uses spherical distance to pick the cell. An unknown layout or mismatched coordinates use the standard scan under the same data cap. Geographic search uses the outer grid centres. A candidate can still have masked cells.

Use `fields` for the native model grid. Some native meshes require dimension indices. `2ds` provides hourly surfaces on systems with three-hourly fields. Select lead zero for bundled station files and meteorological forcing. `met.forecast`, `met.nowcast` and Great Lakes heat flux files use NOMADS and have shorter retention. `nyofs` and `sjrofs` publish bundled fields and station series. Older archives may use different names or paths. Browse them with `discover nosofs`.

### NOAA reanalysis

For points and vertical profiles, `reanalysis` uses the [NetCDF Subset Service](https://docs.unidata.ucar.edu/tds/current/userguide/netcdf_subset_service_ref.html) to select the location and times on the server. This also works for projected grids such as NARR.

```sh
oxinwp reanalysis 20cr --field air --lat 14.6 --lon 120.98 --start 1980123118 --end 1981010106
oxinwp reanalysis ncep-r1 -p pressure --field air --lat 39.7 --lon -104.9 --start 2025010100 --end 2025010106
oxinwp reanalysis narr --field air --lat 39.7 --lon -104.9 --start 2025010100 --end 2025010106
oxinwp reanalysis godas --field sshg --lat 13 --lon 132 --start 2025010100 --end 2025010600
```

Use `--start` and `--end` for the inclusive UTC window. `--field` selects the variable in the file. The optional `-v` selects the filename stem. Supply `--vertical` in the source's vertical units for a single level. The reader checks the returned level. If a response includes a profile, each time can have many levels. The result contains the provider's coordinates and units. Missing data appears as `null` in JSON. No values are interpolated.

The request can span up to 32 distinct files, with a combined limit of 65,536 observations. `--max-bytes` defaults to 1 MiB across all responses with a hard limit of 16 MiB. The client merges adjacent intervals in the same file and rejects changes in cell location or units across files. Server-side extraction depends on the provider's support for the selected field and grid. For direct file inspection and explicit array indices, use `nc` instead.

```sh
oxinwp discover psl NARR/pressure/ --contains air.202501.nc
oxinwp nc ncep-r1 -r 2025010100 -p surface -v air.sig995 --field air --select time=0..2 --lat 14.6 --lon 120.98
oxinwp urls ncep-r2 -r 2025010100 -p daily-gaussian
oxinwp urls narr -r 2024021200 -p daily-pressure
oxinwp urls 20cr -r 1900010100 -p spread -l prs -v air
oxinwp urls godas -r 2025010100 -v sshg
```

The [Physical Sciences Laboratory](https://psl.noaa.gov/data/gridded/reanalysis/) provides a [THREDDS server](https://psl.noaa.gov/thredds/catalog/Datasets/catalog.html) and a [download directory](https://downloads.psl.noaa.gov/Datasets/). Use `--source thredds` or `--source psl` to pin a host. These products need an explicit date at 00 UTC. The date selects an annual, monthly or multi-year file. Inspect the time axis and select indices within that file. NARR has a projected grid. Use dimension indices when it lacks independent latitude and longitude axes.

For `20cr-v3`, `-l` selects the provider's group, including `2m`, `10m`, `prs`, `sfc`, `subsfc`, `sig995`, `tropo` and `accums`. The client selects the `SI` directory through 1980 and `MO` from 1981. Monthly means span the matching period. For `20cr-v2` and `20cr-v2c` choose `gaussian`, `monolevel`, `pressure` or `subsurface`. Use `-v` for the file stem. The default group selects `air.2m`. Check the product dates and variable coverage before comparing versions.

### Denmark

```sh
oxinwp discover dmi forecastdata/
oxinwp plan harmonie-dini -s ':TMP:2 m above ground:'
oxinwp inventory harmonie-ig -p PL -f 6
oxinwp probe harmonie-dini-eps -p PROBABILITIES -f 3
oxinwp show dkss
oxinwp show dmi-wam
```

The [DMI forecast bucket](https://registry.opendata.aws/dmi-opendata/) includes [HARMONIE forecasts](https://www.dmi.dk/friedata/dokumentation/data/forecast-data-weather-model-harmonie-for-dini-and-ig) for Northwestern Europe and for Iceland and Greenland. Choose surface (`SF`), pressure (`PL`) or model levels (`ML`). The DINI ensemble publishes means, percentiles and probabilities. Probability products use three-hour forecast leads. Storm surge and wave files use GRIB1 and provider parameter tables. Consult the inventory for the exact level, period and statistic before selecting a field.

## Experimental NOAA guidance

The [EAGLE archive](https://registry.opendata.aws/noaa-nws-graphcastgfs-pds/) holds experimental deterministic and ensemble output. Use `eagle` for surface or pressure fields and `eagle-ens` for members 0 through 30. Publication can lag by several days. The operational products have separate identifiers, `aigfs` and `aigefs`. Inspect the actual cycle before comparing runs.

```sh
oxinwp discover eagle EAGLE_ensemble/
oxinwp latest eagle-ens --member 30 --attempts 16
oxinwp grib eagle-ens -r 2026121600 --member 30 -f 6 -s ':TMP:2 m above ground:' --lat 14.6 --lon 120.98
oxinwp grib pmlgefs -r 2025121500 -f 384 --member 30 -s ':TMP:2 m above ground:' --lat 14.6 --lon 120.98
oxinwp nc pmlgefs -r 2025121500 --member 30 -p input
```

`pmlgefs` uses member 0 for the control and 1 through 30 for perturbations. Select `input` at hour zero for the corresponding NetCDF input file. Some later `graphcastgfs` archive runs extend to 384 hours. Try `2026050100`. Earlier runs may end sooner.

## Short-lived WIS2 forecasts

The [WMO global cache](https://registry.opendata.aws/wis2-global-cache/) retains recent files. Omit `-r` to find a published cycle. The two Chinese products have different grids and lead intervals. [CMA GEPS](https://wis2-gdc.weather.gc.ca/collections/wis2-discovery-metadata/items/urn%3Awmo%3Amd%3Acn-cma%3Adata.core.weather.prediction.forecast.medium-range.probabilistic.global?f=html) provides a global GRIB2 bundle at each lead, every three hours through 78 h and every six hours through 360 h. `cma-dust` provides a NetCDF file for Asia every hour through 72 h and every three hours through 168 h.

```sh
oxinwp grib cma-geps --message 1 --lat 39.9 --lon 116.4
oxinwp nc cma-dust --field sconc_dust --lat 39.9 --lon 116.4 --max-bytes 500000
oxinwp grib wipps-it --message 1 --lat 41.9 --lon 12.5
oxinwp grib wrf-cyprus -p W10m --message 2 --lat 35.17 --lon 33.36
oxinwp show ukmo-wis
oxinwp grib ukmo-wis --message 1 --lat 14.6 --lon 120.98 -f 3
oxinwp urls ukmo-wis -p analysis --region australia -r 2026121900
```

`wipps-it` publishes Italian regional forecasts every hour through 48 h. The day and month in the object name repeat each year. `wrf-cyprus` overwrites its four files with the latest cycle. Each holds multiple forecast steps. `W10m` pairs two messages under a single heading. Probes, remote GRIB reads and downloads check the reference time inside these files. This prevents a current object from satisfying a request for an old run. The [GRIB1 Mercator reader](../src/grid/projected1.rs) uses spherical [grid definition 1](https://codes.ecmwf.int/grib/format/grib1/grids/1/) and projects the two corners to interpolate rows, including decreasing latitudes.

`ukmo-wis` has 32 analysis variables and 40 forecast variables. The default field is temperature at 1.5 m. Specify `-v` for another variable. Forecasts start at 3 h, switch from three-hour to six-hour intervals after 72 h and end at 144 h. Select `-p analysis` at 0 h. Accumulation and extrema windows vary. The CLI, Python point API and local HTTP service select the tile from the coordinates. Rust callers can use `query.for_location(latitude, longitude)?`. Supply a single tile per batch. Without coordinates, the default is `europe`.

| Northern tile | Southern tile | Longitudes |
| --- | --- | --- |
| `americas` | `south-america` | 170° W to 50° W |
| `europe` | `africa` | 50° W to 70° E |
| `asia` | `australia` | 70° E eastward to 170° W |

## Argentina

The [SMN WRF archive](https://odp-aws-smn.github.io/documentation_wrf_det_en/Data_structure/) publishes NetCDF forecasts for southern South America. The `wrf-ar` resolver accepts 00, 06, 12 and 18 UTC. Use `discover smn` to check which files are present.

```sh
oxinwp discover smn DATA/WRF/DET/2026/12/19/00/
oxinwp nc wrf-ar -r 2026121900 -f 1 --field T2 --lat -34.6 --lon -58.38
oxinwp nc wrf-ar -r 2026121900 -p 10M -f 1 --field PP --lat -34.6 --lon -58.38
oxinwp nc wrf-ar -r 2026121900 -p 24H -f 24 --field Tmin --lat -34.6 --lon -58.38
```

The default `01H` and `10M` keys use an hour offset from initialization, up to 72. The example `10M` file contains six ten-minute steps starting at 01 UTC. Use `--select time=0` for the first one. The `24H` product uses UTC calendar days. Pass `-f 0`, `24`, `48` or `72` to select day 0 through day 3. Day 3 requires a 12 or 18 UTC run. Edge days vary by cycle and archive date. For the daily product, `valid_time` reports the selected date at midnight UTC. Check the [variable definitions](https://odp-aws-smn.github.io/documentation_wrf_det_en/Data_format/) for the time windows of minimum and maximum temperature. Some coordinate and data chunks span most of a file.

## Poland

```sh
oxinwp urls alaro-pl -f 99
oxinwp urls arome-pl -f 42
oxinwp urls cosmo-pl -p 01 -f 60
oxinwp urls cosmo-pl -p 00c -f 0
```

The [IMGW-PIB public store](https://danepubliczne.imgw.pl/pl/datastore?product=ALARO_pub) rotates its GRIB1 forecasts frequently. ALARO uses three-hour steps and AROME uses hourly steps. [COSMO 2k8](https://danepubliczne.imgw.pl/pl/datastore?product=COSMO%20HVD%2000%2F00) has two provider directories, `00` and `01`. Use `00c` or `01c` for the constant fields at hour zero. The embedded reference time is checked against the requested run. The server returned whole files without a size or range support in the December checks. Use `fetch` with a byte limit when saving a file. An unknown length in a preview does not imply a zero-byte download.

## Ireland

[Met Éireann](https://opendata2.met.ie/nwp/) publishes [HARMONIE-AROME forecasts](https://www.met.ie/met-eireanns-new-open-data-portal-now-live) in hourly directories. Each GRIB2 file holds a single field and time. The sibling JSON file describes the units, validity period, ensemble member and licence. Use a recent complete cycle in the examples or omit the run to look for the latest available file.

```sh
oxinwp discover metie
oxinwp discover metie 2026121900/
oxinwp grib harmonie-ie -f 1 --message 1 --lat 53.35 --lon -6.26 --max-bytes 300000
oxinwp grib harmonie-ie -r 2026121900 -f 1 --member 1 --message 1 --lat 53.35 --lon -6.26
oxinwp urls harmonie-ie-wide -p ws10m -r 2026121900 -f 6
```

Both grids use 2 km spacing and leads 0 through 60 in whole hours. Run `oxinwp show harmonie-ie` or `oxinwp show harmonie-ie-wide` for the product list.

| Grid | Size | Members | Meaning of `rain` |
| --- | --- | --- | --- |
| `harmonie-ie` | 229 × 386 | Control 0 and five rotating members. Only the control has `tmin2m` and `tmax2m`. | Accumulated |
| `harmonie-ie-wide` | 1909 × 1609 | Control only | Instantaneous |

The control is the default. The [ensemble cycle](https://www.met.ie/index.php/new-met-eireann-weather-and-climate-supercomputer-becomes-operational-in-unique-collaboration-with-three-other-national-meteorological-services) repeats every six hours. Member numbers depend on the initialization hour in UTC.

| UTC runs | Additional members |
| --- | --- |
| 00, 06, 12, 18 | 1–5 |
| 01, 07, 13, 19 | 6–10 |
| 02, 08, 14, 20 | 11–15 |
| 03, 09, 15, 21 | 16–20 |
| 04, 10, 16, 22 | 21–25 |
| 05, 11, 17, 23 | 26–30 |

## ERA5 hourly archives

[ARCO-ERA5](https://github.com/google-research/arco-era5) provides hourly fields on a regular 0.25° grid and on the native [N320 reduced Gaussian grid](https://www.ecmwf.int/en/forecasts/documentation-and-support/gaussian_n320). Use `oxinwp zarr STORE` to list arrays, dimensions, units and the dates advertised in the store metadata. Use `oxinwp models --all arco` to list the aliases.

| Store | Spatial grid | Example field | Selection |
| --- | --- | --- | --- |
| `arco-era5` | Regular | `2m_temperature`, `temperature` | Hourly, 37 pressure levels in hPa for upper-air fields |
| `arco-era5-ml` | Regular | `temperature` | Hourly, model levels 1–137 |
| `arco-era5-sfc` | N320 | `t2m` | Hourly surface analysis |
| `arco-era5-fc` | N320 | `tp` | 06 or 18 UTC initialization and hours 0–18 |
| `arco-era5-moisture` | N320 | `q` | Hourly, model levels 1–137 |

```sh
oxinwp zarr arco-era5 --field temperature -r 2025010100 --level 850 --lat 14.6 --lon 120.98 --max-bytes 1000000
oxinwp zarr arco-era5-ml --field temperature -r 2025010100 --level 137 --lat 14.6 --lon 120.98
oxinwp zarr arco-era5-fc --field tp -r 2025010106 --select step=0..3 --lat 89 --lon -179.8 --max-bytes 2400000
```

Supply a UTC run for each field and a level where applicable, or use inclusive index ranges such as `--select time=1095744..1095745` and `--select hybrid=135..136`. A physical level and its index range cannot be combined. Forecast hour defaults to zero. Select at most 128 time, step and level combinations. Check the field attributes for units and accumulation conventions. A model level is an index in the vertical coordinate system. Its pressure depends on surface pressure.

The time dimension includes space reserved for future writes. Requests are checked against published dates, including preliminary ERA5T when advertised. The JSON `coverage` object gives both cutoffs. The reader checks the stored coordinates at calculated time, forecast and model-level indices. For N320 it compares the nearest longitude on every latitude row, then confirms both coordinates in the archive. The two spectral coefficient stores require a spectral transform and are excluded from geographic point selection.

## Pacific Island forecasts

The [PacIOOS THREDDS catalog](https://pae-paha.pacioos.hawaii.edu/thredds/catalog.html) exposes daily 00 UTC run collections. Each request selects one field and an exact valid time. Run retention and publication lag vary by grid. Omit the run to find a recently published cycle, or pin a retained run with `-r YYYYMMDD00`. Use `show` to list case-sensitive fields and `urls` to see the provider query. The table lists forecast hours from initialization.

| Grids | Examples | Hours and spacing |
| --- | --- | --- |
| `ncep-pac` | `tmp2m`, `ugrd10m` | 15–207 every 3 h |
| `wrf-hi`, `wrf-maui-oahu`, `wrf-oahu`, `wrf-cnmi`, `wrf-guam`, `wrf-samoa` | `Tair`, `Pair`, `rain`, `Uwind` | Hourly from 6 to 72 for Oahu, 144 for CNMI and Guam, 168 elsewhere |
| `ww3-pacioos` (global), `ww3-nwhi`, `ww3-hawaii`, `ww3-mariana`, `ww3-samoa` | `Thgt`, `Tper`, `Tdir` | 6–186 hourly |
| `swan-kauai`, `swan-oahu`, `swan-maui`, `swan-big-island`, `swan-saipan`, `swan-rota`, `swan-guam`, `swan-apra`, `swan-tutuila`, `swan-manua` | `shgt`, `mper`, `mdir` | Hourly from 6 to 186, ending at 185 for Tutuila |
| `roms-hi`, `roms-oahu`, `roms-south-shore`, `roms-guam`, `roms-samoa`, `roms-wpac` | `zeta`, `temp`, `salt`, `u`, `v` | Every 3 h from 0 to 72 for South Shore, 144 for Guam, 168 elsewhere |
| `roms-waikiki`, `roms-kaneohe` | `temp`, `salt` | 0–72 hourly |

```sh
oxinwp models --lat 21.3 --lon -157.9
oxinwp show wrf-oahu
oxinwp nc wrf-oahu --field Tair -f 6 --lat 21.3 --lon -157.9
oxinwp nc swan-oahu --field shgt -f 6 --lat 21.24 --lon -157.94
oxinwp nc roms-hi --field temp -l 1 --lat 20.5 --lon -158.1 --max-bytes 80000
```

For ROMS, `--level` selects a published depth in metres below the surface. Omit it for the full depth axis of a 3-D field. The shallowest level is 0.25 m. The deepest varies by grid. Sea surface height (`zeta`) has no depth. South Shore and Waikiki also provide `turbidity`.

For `nc`, the field selects the product unless you specify `--product`. Sites share a padded bounding box in the grid's longitude convention. The provider sees this area. Use `--region full` to omit the box or `--region west_south_east_north` for a specific box within the domain. A box must be ordered after longitude conversion. Oahu, Waikiki and Kaneohe ROMS use two-dimensional coordinates, so automatic point queries retain the horizontal slice. WW3 global queries near the 0° seam also use the whole slice. Land masks, grid edges and absent wave components can yield null. Inspect the returned units and time before combining fields.

## Central Europe and Finland

```sh
oxinwp show aladin
oxinwp grib aladin -p pressure -v TEMPERATUR -l 850 --message 1 --lat 50.08 --lon 14.43 --profile
oxinwp grib aladin-cz -v CLSTEMPERATURE --message 1 --lat 50.08 --lon 14.43
oxinwp grib hirlam -r 2021010100 --message 1 --lat 50.08 --lon 14.43
oxinwp nc silam -v O3 --field O3 --select time=0 --lat 60.17 --lon 24.94
```

The [Czech Hydrometeorological Institute](https://opendata.chmi.cz/meteorology/weather/nwp_aladin/) publishes multi-step bzip2 files. `aladin` covers Central Europe on a 2.3 km Lambert grid and `aladin-cz` covers Czechia at 1 km. `show` lists provider codes by product. There are 35 regional surface codes, 31 Czech surface codes and seven regional pressure codes on 17 levels. Enter pressure in hPa. The five-digit provider filename wraps 1000 hPa to `P00000`. Inspect the valid time on the selected message. Forecast lead and message number have different meanings.

The Finnish Meteorological Institute publishes [HIRLAM 7.4](https://registry.opendata.aws/hirlam/) surface and pressure files and [SILAM](https://registry.opendata.aws/silam/) global atmospheric composition data. The HIRLAM archive spans April 2017 through November 2022. Some pressure files are several gigabytes. For SILAM, `-f 0`, `24`, `48`, `72` and `96` select the five daily bundles. Use the internal time coordinate for the actual validity instant.

The [NOAA/CIRA archive](https://registry.opendata.aws/aiwp/) includes an early FourCastNet GFS reforecast. Try `oxinwp nc fourcastnet-v1 -r 2021010100 --field t2 --select time=1 --lat 14.6 --lon 120.98`. One object holds a ten-day forecast with a six-hour interval. Availability varies by cycle and date.

### Finnish forecast grids

The [Finnish Meteorological Institute](https://en.ilmatieteenlaitos.fi/open-data-manual-forecast-models) generates one field for a requested run, forecast hour and region. Use `show` to list supported parameter names for GRIB2 and NetCDF. With no explicit run, the client checks recent cycles. The service keeps only a few runs.

| ID | UTC initialization | Forecast hours | Default variable |
| --- | --- | --- | --- |
| `fmi-harmonie` | Every three hours | 0–66 | `Temperature` |
| `fmi-nemo` | 00 and 12 | 0–120 | `TemperatureSea` |
| `fmi-wam` | 00, 06, 12 and 18 | 6–66 | `SigWaveHeight` |

```sh
oxinwp show fmi-harmonie
oxinwp grib fmi-harmonie -f 6 --message 1 --lat 60.17 --lon 24.94 --max-bytes 128000
oxinwp grib fmi-wam -f 6 --message 1 --lat 59.65 --lon 24.5
oxinwp nc fmi-harmonie -p netcdf -f 6 --field air_temperature_4 --lat 60.17 --lon 24.94
oxinwp nc fmi-nemo -p netcdf -f 6 --field sea_surface_temperature_61 --lat 59.65 --lon 24.5
oxinwp urls fmi-wam -p netcdf --region 23_58_27_61
```

For a custom box, pass `--region west_south_east_north` in degrees. For a western longitude use `--region=-5_56_1_60`. With no region, `grib` and `nc` point queries request a coarse 4° by 2° area around the rounded site or group centre. They use the full domain for widely spaced points or locations close to the envelope boundary. The provider receives the box coordinates. Supply `--region full` to disable automatic cropping. Use `Query::for_locations` for this behavior from Rust.

GRIB2 uses the native grid. Cropping changes local row and column numbers. Grid rounding and repacking can also change the returned coordinates and last digits of a value. For the [example comparisons](performance.md#finnish-server-side-subsets), the native and cropped results agreed within 0.00011° and 0.000001 in the source units. The NetCDF request asks FMI for a geographic grid. Reprojection, variable names and units can differ. Inspect the NetCDF field list before comparing data. The sea temperature example has units of kelvin in NetCDF, while the GRIB2 source uses a local parameter code.

The server streams the generated response without HTTP range support. `--max-bytes` applies to the complete requested subset. For GRIB use `--message 1`. The `--sparse` option needs a range-addressable file. Avoid polling a large region frequently and observe [FMI service limits](https://en.ilmatieteenlaitos.fi/open-data-manual-forecast-models).

## Hungary and Slovenia

[HungaroMet](https://odp.met.hu/weather/nwp/) publishes one classic NetCDF file per compressed field. Use `oxinwp discover hungaromet AROME/nc/00/` to see the current run. These directories roll over. Inspect the variable name and units with `oxinwp nc MODEL -p PRODUCT`. A matching `--field` selects the product automatically. Use `--field T_p850` for temperature at 850 hPa. This selects the same array as `-p T_p850 --field T`. An explicit `-p` takes precedence. The Rust, Python and local HTTP interfaces use the same selection rules.

| ID | Products | UTC runs | Lead selection |
| --- | ---: | --- | --- |
| [arome-hu](https://odp.met.hu/weather/nwp/AROME/) | 48 | 00, 06, 12, 18 | Hourly through 48 h. Land mask and surface geopotential only at 0 h |
| [wrf-hu](https://odp.met.hu/weather/nwp/WRF/) | 36 | 00, 06, 12, 18 | Hourly through 36 h |
| [focus-hu](https://odp.met.hu/weather/nwp/FOCUS/) | 57 | 00 | Hourly to 36 h, then every 3 h through 72 h and every 6 h through 168 h |
| [meander](https://odp.met.hu/weather/nwp/MEANDER/) | 13 | Hourly | 0–120 minutes. Combine whole hours with `-l 00`, `15`, `30` or `45` |
| [chimere-hu](https://odp.met.hu/weather/nwp/CHIMERE/) | 5 | 00 | Hourly through 48 h. The national grid is `hun` |

The Hungarian fields store their origin, dimensions and signed resolution as global attributes. Point queries check the dimensions before converting the location into row and column indices. CHIMERE counts rows northward. A point or group within Budapest, Miskolc or Pécs uses the corresponding city grid. Use `--region hun` to request the national grid or select `bud`, `mis` or `pec` explicitly. FOCUS reports its 2 m temperature in °C, while AROME and WRF use K. Some fields, including daily maxima and precipitation totals, can contain only missing values at initialization. Check `missing` and choose a later lead such as `-f 24` when you need the completed interval. The reader keeps the requested lead even when the value is missing.

[ARSO](https://www.meteo.si/uploads/meteo/help/sl/NumericniRezultatiGRIB.html) publishes Slovenian GRIB1 fields. Use `oxinwp discover arso model/data/` and `oxinwp discover arso nowcast/data/` to list retained runs.

* `aladin-si` selects one hourly member with `-f 0` through `-f 72` from a 00, 06, 12 or 18 UTC ZIP. Use `--message` to select the physical field within that hour.
* `inca-si` groups forecast times inside a single member. Keep `-f 0` and choose the message. The default `hourly` product contains temperature and wind. Use `-p 30min` for the half-hourly product. Supply minutes in `-r YYYYMMDDHHMM` for a half-hour cycle.

The following positions were observed on 21 December 2026. Use `oxinwp inspect` on the saved member to confirm the field order and valid times for a particular run. The ALADIN product named `surface` also contains pressure levels.

| Requested field | ALADIN message | INCA hourly messages |
| --- | ---: | ---: |
| Surface pressure | 1 | — |
| Temperature at 2 m | 3 | 1–7 |
| U wind at 10 m | 5 | 8–14 |
| V wind at 10 m | 4 | 15–21 |
| Temperature at 925, 850, 700 and 500 hPa | 11, 16, 21, 26 | — |
| Total precipitation | 28 | Use `-p 30min`, messages 1–3 |

Each group of seven INCA hourly messages covers forecast hours 0 through 6. The three precipitation messages have valid times at 0, 30 and 60 minutes. ALADIN wind component order differs from INCA's. Check the variable before combining components.

```sh
oxinwp grib aladin-si -f 3 --message 16 --lat 46 --lon 14 --max-bytes 550000
oxinwp fetch aladin-si -f 3 --max-bytes 550000 -o slovenia.grib
oxinwp inspect slovenia.grib
oxinwp grib inca-si -p 30min --message 2 --lat 46 --lon 14
```

`fetch` saves the checked NetCDF or GRIB member and its receipt. Different leads in a shared archive have distinct cache identities. Remote point reads stay in memory. The ZIP reader accepts stored or deflated members and checks names, lengths and CRC. It limits input to 16 MiB and expanded data to 64 MiB. The caller's `--max-bytes` also limits network payload and, for `fetch`, output size. A multi-member read requires HTTP ranges and consistent validators across requests.

## GeoSphere Austria

```sh
oxinwp models --all geosphere
oxinwp geosphere
oxinwp geosphere ensemble-v2-1h-1km
oxinwp geosphere ensemble-v2-1h-1km -v 2t_p50 --lat 48.208 --lon 16.374 --offset 1
oxinwp geosphere nowcast-v1-15min-1km -v t2m --lat 48.208 --lon 16.374
oxinwp geosphere inca-v1-1h-1km -v T2M --lat 48.208 --lon 16.374 --start 2025010100 --end 2025010102 --json
```

The command discovers gridded [time series](https://dataset.api.hub.geosphere.at/v1/docs/user-guide/type.html) from the [live catalog](https://dataset.api.hub.geosphere.at/v1/datasets). Omit variables to inspect the dataset's current bounds, available times, native units and case-sensitive codes. These data include analyses, climate summaries, atmospheric chemistry and ensemble statistics. Several products share models and differ in grid spacing, generation or aggregation period. Review the provider's [dataset details](https://data.hub.geosphere.at/en/dataset/nwp-v2-1h-1km) for terms and interpretation.

For forecasts, `--run` selects an exact published initialization. Use `--offset 0` for the latest published run or `--offset 1` for its predecessor. The client maps the requested time to a [provider offset](https://dataset.api.hub.geosphere.at/v1/docs/user-guide/mode.html) and checks the returned reference time. If the run list changes during a request, refresh it and try again. The latest cycle can be old. Check the returned dates before operational use. Historical mode requires `--start` and `--end`. Use whole minutes in UTC, e.g. `2026-12-19T12:15:00Z`, or `YYYYMMDDHH` for whole hours.

For multiple sites, replace the coordinate pair with `--points sites.json`. A single request can include up to 100 sites in the client. Use a smaller window or fewer sites for large responses. The client caps individual data responses at 4 MiB by default. Lower the cap with `--max-bytes`. Catalog and metadata responses have separate limits of 4 MiB each. The JSON report includes the site's ID, the provider's nearest grid coordinates, actual timestamps, units and nullable values. No forecast files are written.

```json
[
  {"id": "Vienna", "latitude": 48.208, "longitude": 16.374},
  {"id": "Salzburg", "latitude": 47.8, "longitude": 13.04}
]
```

For repeated reads in Rust, call `Client::geosphere_product` once and reuse it with `Client::geosphere`. Refresh the product when new cycles arrive. The [live example](../examples/check_geosphere.rs) shows how to check both cities in one call per dataset.

## Remote reads

### GRIB

```sh
oxinwp grib gfs -r 2025010100 -f 3 -s ':TMP:2 m above ground:' --points examples/locations.json
oxinwp grib gfs -r 2025010100 -f 3 -s ':(HGT|TMP|RH|UGRD|VGRD):(500|700|850) mb:' --lat 14.6 --lon 120.98 --profile
oxinwp grib icon-2i --message 2
```

Select an inventory regex with `-s` or a one-based physical message with `--message`. A direct HTTP(S) GRIB URL also works. Supply `--index URL` for regex selection on direct URLs. Message selection works without an index. Each skipped message in a raw object costs a 16-byte header. Cyprus bulletins use 50 bytes per skipped message to allow for a transport header. A physical message can contain several fields. Check the reported valid times, especially for accumulations and multi-step files.

For bzip2 GRIB data, `--message` reads up to 512 KiB initially and then up to 1 MiB per range. It inflates preceding messages, checks boundaries and stops when the requested message is complete. The maximum expanded prefix is 256 MiB and the maximum message is 128 MiB. The transfer budget applies to compressed data. Reading a prefix cannot validate later blocks or the checksum of a whole stream. Direct bzip2 URLs should end in `.bz2`.

The reader accepts raw GRIB1 and GRIB2 objects with byte-range support. It checks every selected message length and terminator. Multiple reads of one object require a consistent length and ETag or Last-Modified. The reader permits up to 128 disjoint ranges or a message number from 1 through 128. It reads up to four ranges concurrently, subject to `-j`. Unindexed, compressed or wrapped downloads can also be handled with `fetch` and the appropriate local tools.

The `--max-bytes` limit defaults to 64 MiB and cannot exceed 128 MiB. It covers selected GRIB data and skipped message headers. Reservations for failed mirrors stay charged. `transfer.bytes` counts the successful mirror and `transfer.prior_reserved_bytes` records previous reservations. Discovery, inventory checks and HTTP overhead are additional. Omit sites for metadata only. Point and profile reads can address individual packed values for simple, row-major grids without bitmaps. Other supported formats decode one field for all requested sites. Memory use can exceed the encoded payload size.

The [GRIB1 projection reader](../src/grid/projected1.rs) uses [grid definition 3](https://codes.ecmwf.int/grib/format/grib1/grids/3/) with northern spherical geometry, simple grid packing, explicit increments and rows scanned along the i axis. It supports explicit missing-value bitmaps. Pressure profiles accept GRIB1 standard tables 1 through 3, a 28-byte product section, level type 100 in hPa and [instantaneous time indicators](https://codes.ecmwf.int/grib/format/grib1/ctable/5/) 0, 1 and 10. Extended product sections are skipped because they may contain local member identifiers.

#### Read a few GRIB2 cells

```sh
oxinwp grib msm -r 2026121800 -p pressure --message 1 --sparse --subfield 4 --lat 35.68 --lon 139.69 --max-bytes 1024
oxinwp grib ukmo-wis -f 3 --message 1 --sparse --lat 14.6 --lon 120.98 --max-bytes 10000
oxinwp grib gfs -r 2025010100 -f 3 -s ':TMP:2 m above ground:' --lat 40.7 --lon -74 --sparse --max-bytes 320000
oxinwp grib hrrr-ak -r 2025010100 -f 3 -s ':TMP:2 m above ground:' --lat 61.2181 --lon -149.9003 --sparse --max-bytes 360000
```

`Client::grib_sparse` and `grib --sparse` support uncompressed GRIB2 objects with simple, complex or JPEG 2000 packing (templates 5.0, 5.2, 5.3 and 5.40), row-major scanning and a supported sampling grid. Use `--points` to share headers and merge reads for nearby sites. Sparse mode returns a single field. `--subfield` selects fields 1 through 128 within a physical message and defaults to 1. An inventory regex must match one field with a unique offset. The inventory is a separate metadata transfer.

JPEG 2000 requires the selected field’s full codestream. The decoder requests the smallest rectangular window covering the selected packed positions. Widely separated sites can still span most of the grid. Scaling happens only at the requested points.

The reader skips earlier data sections by length, checks the selected field and the message terminator, and requires a stable object for multiple requests. It accepts dense fields and explicit bitmaps up to 4 MiB. Missing cells return null. It stops on reused or predefined bitmaps, unsupported packing, excessive disjoint ranges or an insufficient budget. This operation cannot check the content of skipped sections. For profiles, compressed files and other packing types, use the ordinary GRIB reader.

Simple packing allows direct access to a fixed-width value. For [complex packing](https://www.nco.ncep.noaa.gov/pmb/docs/grib2/grib2_doc/grib2_temp7-2.shtml), the group table locates each value. With [spatial differencing](https://www.nco.ncep.noaa.gov/pmb/docs/grib2/grib2_doc/grib2_temp7-3.shtml), earlier values affect later values. The reader restores the sequence once through the last requested cell in scan order. Points near the end can cost nearly the whole field. Both orders of differencing and primary and secondary missing codes are supported. The grouped decoder limits each field to 33,554,432 encoded values and 2,097,152 groups. Row-by-row splitting requires complete rows. The [timings](performance.md#grouped-grib2-point-reads) separate data transfer from processing time.

### NetCDF

```sh
oxinwp nc aurora -r 2026121800
oxinwp nc aurora -r 2026121800 --field t2 --select time=1..3 --lat 14.6 --lon 120.98 --json
oxinwp nc era5 -r 2025010100 --field VAR_2T --select time=0 --lat 14.6 --lon 120.98
oxinwp nc ukmo -r 2026121800 -v temperature_at_screen_level --field air_temperature --lat 14.6 --lon 120.98
oxinwp nc model.nc --field air_temperature --select projection_y_coordinate=0..3,projection_x_coordinate=8..14 --values
```

Use a model ID, a local file or an HTTP(S) object URL. A query without `--field` lists root-level variables, shapes, data types and units. For providers with one file per parameter, `-v` selects the file. `--field` selects the internal variable. Names are case sensitive. Select time explicitly in multi-time files. The model lead `-f` resolves the file and does not pick an internal index.

Use `--select p=@850,time=@6` to match numeric values in each coordinate's own units. A 1D axis of the same name must have exactly one match. Missing and duplicate values fail the request. There is no unit conversion or interpolation. On an axis measured in Pa, use `p=@85000` for 850 hPa. In Rust, use `netcdf::Selection::new("temp").coordinate("p", 850.0)?`.

Use `--select time=@2023-01-01T06:00:00Z` for one instant or `--select time=@2023-01-01T06:00:00Z..@2023-01-01T12:00:00Z` for a closed interval. Both endpoints must occur on the same strictly monotonic CF time axis. Use an RFC 3339 offset or `Z`. The reader converts offsets to UTC, preserves file order on descending axes and rejects non-Gregorian calendars. For a 360-day calendar, use indices or numeric coordinates. Rust callers can use `Selection::utc_range`. Code that constructs `Selection` directly needs the `coordinates` and `timestamps` maps. A struct update with `..Selection::new("temp")` supplies both defaults.

Dimension indices start at zero and include both endpoints. An omitted dimension spans the entire axis. Supply `--lat` and `--lon` together or use `--points` with a [JSON site list](../examples/galicia.json). A batch reads the coordinate arrays once, uses a single remote page cache and returns results in input order. The shared limit is 4,096 sites and 65,536 output values. An invalid site fails the request.

On independent latitude and longitude axes, the reader picks the closest entry on each axis and normalizes longitude. On a structured grid with auxiliary latitude and longitude arrays, it finds the nearest cell centre by spherical distance. The coordinates must match the field dimensions unambiguously. The scan supports up to 4,194,304 cells. For time-dependent coordinates such as native WRF `XLAT` and `XLONG`, select one time index. The domain check estimates half-cell boundaries from adjacent centres. Use explicit dimension indices for unstructured, degenerate or ambiguous grids and for projected grids without geographic coordinates.

The selected cell centre is in `selection.point` in degrees. Projected axes retain their native units. The reader applies packing scales and offsets and excludes missing values from statistics. Values appear in file dimension order for point reads or with `--values`. JSON uses `null` for missing values. Short numeric axes include coordinates and convertible CF time axes also include timestamps.

One selection is limited to 16,777,216 cells and 65,536 printed values. Large HDF5 chunks and unsupported compression can prevent even a single-point read. The remote payload cap defaults to 67,108,864 bytes and can be lowered with `--max-bytes`. The reader reuses pages in memory and combines adjacent reads. It checks the returned ranges and object size and requires a consistent ETag or Last-Modified value for multiple requests. If a server ignores the range, the read fails. Inspect `transfer` in JSON for payload bytes and request count. Separate probes for automatic run selection are excluded.

### Regional archives

#### Australia

##### Australian forecast archives

The [Bureau of Meteorology](https://www.bom.gov.au/nwp/doc/access/NWPData.shtml) archives [APS3 NetCDF files at NCI](https://thredds.nci.org.au/thredds/catalog/catalogs/wr45/ops_aps3/ops_aps3.html). Pick the run with `-r`. Leave the file lead at zero and select the valid time within it. `--field` also picks the matching filename for ACCESS when possible. Supply `-v` to read a different variable from that file, such as its time axis.

```sh
oxinwp discover nci catalogs/wr45/ops_aps3/ops_aps3.xml
oxinwp discover nci wr45/ops_aps3/access-sy/1/20230101/0000/an/pl
oxinwp show access-ge
oxinwp nc access-ge -r 2023010106 --member 34 --field mslp --select time=@2023-01-01T09:00:00Z --lat 14.6 --lon 120.98
oxinwp nc access-sy -r 2023010101 -p analysis-pl --field air_temp --select time=@2023-01-01T01:00:00Z,lvl=@85000 --lat -33.87 --lon 151.21
oxinwp nc access-ad -r 2023010100 -p forecast-10min --field temp_scrn --select time=@2023-01-01T00:40:00Z --lat -34.93 --lon 138.6
```

| Family | IDs | Archived products |
| --- | --- | --- |
| Global | `access-g`, `access-g-4003` | Surface forecasts plus surface, pressure and model level analyses. The 4003 series has fewer fields. |
| Regional | `access-ad`, `access-bn`, `access-dn`, `access-nq`, `access-ph`, `access-sy`, `access-vt` | Hourly analyses, surface forecasts and ten-minute forecasts on surface and model levels |
| Global ensemble | `access-ge` | Control and perturbations 1–17 at 00 and 12 UTC, 18–34 at 06 and 18 UTC |
| Regional ensembles | `access-bne`, `access-nqe`, `access-phe`, `access-sye`, `access-vte` | Control and perturbations 1–11 at 00 and 12 UTC, 18–28 at 06 and 18 UTC. Ten-minute products have a `-10min` suffix. |

Forecast cycles start at 00, 06, 12 and 18 UTC. A nonzero member selects `perturbed` if the product is omitted. Check the directory before choosing a date. The regional collections mostly end in September 2023 and the global collections in 2025. [The field list](../src/catalog/access.json) uses the 1 January 2023 00 UTC directories. Run `python tools/check_access.py` with `oxinwp` on PATH to [compare all 72 products](../tools/check_access.py) against those directories.

For small selections of supported floating-point fields, the reader requests an OPeNDAP subset from the same NCI server. It reads the axes from the original file, checks the response identity and dimensions and rechecks the file version. See [transfer measurements](performance.md#australian-archive-reads). The byte limit includes the subset and file checks.

##### Australian seasonal hindcasts

[ACCESS-S2](https://s2dprediction.nci.org.au/access-s/reference/hindcast_data.html/) provides research hindcasts. The [NCI archive](https://thredds.nci.org.au/thredds/catalog/catalogs/ux62/access-s2/access-s2.html) separates raw atmosphere, calibrated Australian fields, ocean and sea ice.

```sh
oxinwp nc access-s2 -r 2019010100 --field tas --select time=0 --lat 14.6 --lon 120.98
oxinwp nc access-s2-calibrated -r 2005010100 --field pr --select time=0 --lat -33.87 --lon 150.94
oxinwp nc access-s2-ocean -r 2005010100 -v sst --field temp --select time_counter=0,deptht=0,y=660,x=200 --values
oxinwp nc access-s2-ice -r 2005010100 --field aice --select time=0,nj=36,ni=460 --values
```

All four default to monthly files, member 1, initialized at 00 UTC. All have daily files. Only the raw atmosphere supports `hourly`. Read its time axis for the actual interval.

* From 1981 through 2018, monthly members 1–3 use days 1, 6, 11, 16, 21 and the last eight days of each month. Shorter series also allow days 14 and 15. Members 4–9 use days 1, 14, 15, 16 and the final two days for non-monthly products.
* From 2019 through 26 October 2020, the raw extension uses days 1, 6, 11, 16, 21 and 26 with members 1–3. It has a smaller field list. The calibrated archive ends in 2018.

##### AUSWAVE

[NCI wave files](https://thredds.nci.org.au/thredds/catalog/rr6/waves/catalog.html) cover 00 and 12 UTC runs between 1 January 2023 and 9 December 2024, with gaps and changes in product availability. The files describe preliminary research output. Consult the Bureau about permitted use and redistribution. Do not use this archive for operational guidance.

```sh
oxinwp discover nci rr6/waves/20241209/0000
oxinwp nc auswave-g -r 2024120900 --field hs --select time=@2024-12-09T01:00:00Z --lat -19 --lon 178
oxinwp nc auswave-g -p FJ01.spec -r 2024120900 --field efth --select time=0,station=0,frequency=10,direction=5 --values
oxinwp nc auswave-nat -r 2024120900 --field hs --select time=0,node=0 --values
```

With coordinates, `auswave-g` chooses a shared regular grid for Fiji, South Australia or the wider Pacific. An explicit product wins. Spectra use station indices. The national mesh uses node indices. A regional bounding box can include land and gaps.

##### BARRA reanalysis

```sh
oxinwp discover bom
oxinwp discover bom BARRA2/output/reanalysis/
oxinwp show barra-c2
oxinwp nc barra-r2 -r 2025010100 --field tas --select time=0 --lat -33.87 --lon 151.21
oxinwp nc barra-re2 -r 2025010100 --field tas --select time=0 --lat -33.87 --lon 151.21
oxinwp urls barra-c2 -r 2025010100 -v CAPE
```

The Bureau of Meteorology publishes [BARRA2](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-2/) in five collections. `barra-r2` and `barra-re2` cover the wider Australasian region. `barra-c2` covers Australia at 4.4 km. Use `barra-r2-convective` and `barra-re2-convective` for Australian convective diagnostics. Use UTC midnight within a month to select the monthly file and `--select` to pick times or realizations inside it. `fx` is time independent. Some high-frequency files have many scattered HDF5 index pages. Check `transfer.requests` as well as the byte count.

`show` lists case-sensitive variable codes per product. The [revision table](../src/catalog/barra2.json) covers 2,050 combinations of domain, product and variable. [Refresh it](../tools/barra2.py) by running `python tools/barra2.py` with `requests` installed and reviewing the JSON on stdout. The script lists metadata only. The same bucket also lists BARPA projections under their own prefix.

The earlier [BARRA archive](https://registry.opendata.aws/australian-bureau-of-meteorology-barra-1/) uses `barra-r` for the region and `barra-sy`, `barra-ad`, `barra-ph` and `barra-ta` for Sydney, Adelaide, Perth and Tasmania. The [variable index](../src/catalog/barra1.json) contains 350 dated and 95 static field choices. Files vary by revision. For a dated file, the client tries the primary name and an alternate revision at the same initialization. Choose a 00, 06, 12 or 18 UTC cycle in 1990–2019. Availability varies by domain. Read the returned time coordinates to identify valid times. In the 1 January 2010 00 UTC screen temperature files, the first regional value is valid at 01 UTC. The four local grids start at 04 UTC despite the same `PT1H` filename marker. Use `--field forecast_period --values` to inspect the lead times. The `an-*` products are regional analyses.

```sh
oxinwp show barra-r
oxinwp nc barra-sy -r 2010010100 --field temp_scrn --select time=0 --lat -33.87 --lon 151.21
oxinwp urls barra-r -r 2010010100 -p an-prs -v air_temp
```

To refresh the file naming rules, run `python tools/barra1.py` with `requests` installed. The [index builder](../tools/barra1.py) lists the static directories and January 2010 metadata. It requires exactly one file for each variable at the reference cycle before printing JSON. Review it against `src/catalog/barra1.json`.

#### Spain and the western Mediterranean

```sh
oxinwp discover galicia
oxinwp nc wrf-galicia --field temp --select time=0 --points examples/galicia.json
oxinwp nc wrf-galicia -p raw-04km --field T2 --select Time=0 --lat 42.88 --lon -8.54
oxinwp discover socib operational_models/oceanographical/hydrodynamics/wmop_surface/2026/12
oxinwp nc wmop -r 2026121800 --field temp --select ocean_time=0 --lat 39.3 --lon 2.7
```

[MeteoGalicia](https://thredds.meteogalicia.gal/thredds/catalog/catalog.html) publishes WRF deterministic and ensemble output, WW3, SWAN, ROMS, MOHID, SWAT and CHIMERE. The default WRF product is 4 km surface output. `raw-*` selects native WRF and `grib-*` selects GRIB1. SWAN Rías uses the 12 UTC run. [SOCIB](https://thredds.socib.es/thredds/catalog/catalog.html) supplies WMOP ocean fields and SAPO wave products. These files contain multiple times. Lead zero identifies the file. Read the time axis for each value's valid time.

#### Nordic and Arctic data

```sh
oxinwp discover metno metno.xml
oxinwp discover metno aromearcticarchive/2026/12/18/00/member_00
oxinwp urls meps-member -r 2026121801 -p pl -f 6 --member 3 -l 2
oxinwp nc arome-arctic-member -r 2026121800 --field air_temperature_2m --lat 78.22 --lon 15.63
oxinwp nc bris-nordic
```

[MET Norway](https://thredds.met.no/thredds/catalog/metno.html) publishes BRIS ensemble files on a rolling basis. The 6-hourly product uses 00 and 12 UTC cycles. Individual MEPS and AROME Arctic files cover leads 0 to 66. The default member depends on UTC cycle hour modulo three. Use `show` for the available groups. Height and model levels (`hl` and `ml`) require member zero.

MEPS advertises OPeNDAP access only. `meps` and `meps-member` resolve binary DAP grids for a four-dimensional field with a zero-based vertical index (`-l`). Use a DAP reader for those responses. Direct NetCDF files such as `arome-arctic-member` work with `nc`. Use `discover` to confirm retention and archive gaps before planning a batch.

#### Norwegian hindcasts and regional seas

```sh
oxinwp nc nora3 -r 2025010100 -f 3 --field air_temperature_2m --select time=0 --lat 59.91 --lon 10.75 --max-bytes 650000
oxinwp nc nora3-atmos -r 2025010100 --field air_temperature_2m --select time=0 --lat 59.91 --lon 10.75 --max-bytes 650000
oxinwp nc nora10 -r 2010010100 --field air_temperature_2m --select time=0 --lat 59.91 --lon 10.75 --max-bytes 500000
oxinwp nc nora10ei -r 2010010100 --field significant_wave_height --select time=0 --lat 65 --lon 2 --max-bytes 500000
oxinwp nc met-nordic-v4 -r 2025010100 --field air_temperature_2m --select time=0 --lat 59.91 --lon 10.75 --max-bytes 650000
```

The [MET Norway catalog](https://thredds.met.no/thredds/catalog/metno.html) groups atmospheric and marine data into several archives. Run `show MODEL` to list the product names. For a monthly or annual object, `-r` selects the file and `--select time=...` selects positions inside it. File sizes can exceed 60 GB. Inspect a field or request a point with a byte cap before downloading an object.

| Grid entries | File selection |
| --- | --- |
| `nora3` | Choose a 00, 06, 12 or 18 UTC run. The default `fp` product covers leads 3 through 9. `model` and `sfx` cover 3, 6 and 9. `full-sfx` requires 6. |
| `nora3-atmos`, `nora3-wave` | First day of the month at 00 UTC. Atmospheric fields include hourly, three-hourly and wind subsets. Wave products include an unlimited time dimension variant. |
| `nora3-ocean`, `nora3-sealevel` | Daily 2.4 km subsets for 2017–18 and annual sea level files starting January 1. |
| `nora10` | 41 monthly products. Start with January 2010 to test all fields. Variable coverage differs by year. |
| `nora10ei`, `nora10ei-annual`, `nora10ei-wind` | WAM files start on days 1, 11 and 21. Annual WAM and five wind heights use January 1, 1979–2017. |
| `norac-wave`, `windsurfer` | Monthly WW3 fields and spectra, or daily MyWave WAM 3 km hindcasts. |
| `norkyst-v3`, `norshelf` | Daily coastal analyses. NorKyst has 800 m and 160 m products with different member choices. |
| `barents-eps`, `barents-eps-archive`, `barents-depth` | Choose a 96-hour surface member or the control at depth. The surface ensemble has members 0–24 at 00 and 12 UTC and only member 0 at 06 and 18. The older archive uses six members per cycle and daily statistics. |
| `topaz5`, `aice-v2` | For TOPAZ5, select the base day and add a lead of 0–239 hours. AICE v2 uses 12 UTC. |
| `ww3-4km`, `ww3-4km-archive` | Rolling and dated 4 km wave grids, point spectra and six spectral groups. |
| `mywave-wam3`, `mywave-wam800` | 3 km fields and spectra, or forecasts and analyses for five 800 m coastal regions. |

For `met-nordic-v3`, `met-nordic-v4` and `met-nordic-ltc`, the reader uses the file's native coordinates and requests small three-dimensional Float32 selections from the same provider's OPeNDAP endpoint. It checks the dataset, shape and element counts and checks the original object version again after the request. The byte limit includes this final check. A separate OPeNDAP request can be needed for each unique cell.

### Brazil

The [CPTEC/INPE model archive](https://dataserver.cptec.inpe.br/dataserver_modelos/) has several file layouts. BAM publishes GRIB1 with a wgrib inventory. BRAMS 8 km and WRF 7 km publish GRIB2 with text inventories. Eta's binary index files are for GrADS and cannot be used as text inventories. MONAN and the BESM ocean archive use NetCDF.

```sh
oxinwp discover cptec
oxinwp plan bam -r 2026121800 -s ':topo:'
oxinwp plan wrf-cptec -r 2026121800 -s ':REFC:'
oxinwp nc monan -r 2026121800
oxinwp grads ww3-cptec -r 2026121800
oxinwp grads ww3-cptec -r 2026121800 -f 6 --field hs --lat 21.5 --lon 122.5
oxinwp grads cptec-soil -r 2026121800 --field us --z 3 --lat -15 --lon -55
```

`grads` supports the catalogued CPTEC WAVEWATCH III, BRAMS 15 km, BRAMS gases, BESM atmosphere and soil moisture grids. It reads the accompanying [GrADS descriptor](https://sources.debian.org/data/main/g/grads/2.0.a9-4/doc/descriptorfile.html), checks its file name and time axis, computes a cell offset and verifies the remote data size. The reader supports these providers' float32 layouts with linear or explicit axes, optional sequential record markers, reversed rows and big- or little-endian data. A vertical index `--z` starts at zero. Use `--field` with the descriptor's variable name. A missing cell produces `null` in JSON. Raw GrADS files have no standard signature, so a successful `probe` alone establishes availability only.

## Time series and archives

```sh
oxinwp point --lat 14.6 --lon 120.98 --api reanalysis --start 2025-01-01 --days 3 --models era5,era5_land
oxinwp point --lat 14.6 --lon 120.98 --api historical --start 2026-12-01 --models ncep_gfs_global,ecmwf_ifs025
oxinwp point --lat 14.6 --lon 120.98 --api single-run -r 2026121800 --models ecmwf_ifs025,ncep_gfs_global
oxinwp point --lat 14.6 --lon 120.98 --api seasonal --days 14 --summary
oxinwp point --lat 14.6 --lon 120.98 --api air-quality --models cams_global --hourly pm2_5
oxinwp point --lat 55 --lon 7 --api marine --models ewam,gwam --hourly wave_height
```

The [historical forecast](https://open-meteo.com/en/docs/historical-forecast-api) service combines forecast runs into a time series. Use [single-run](https://open-meteo.com/en/docs/single-runs-api) to keep an explicit initialization, or [reanalysis](https://open-meteo.com/en/docs/historical-weather-api) to compare reconstructed weather. `--start` is the first UTC date. `--days` counts that date as day one.

[Seasonal](https://open-meteo.com/en/docs/seasonal-forecast-api) output can have six-hourly steps. Check the returned timestamps. [Air quality](https://open-meteo.com/en/docs/air-quality-api) uses one CAMS domain per request. Preserve the attribution returned with the data. All free API calls are subject to the provider's [non-commercial terms and limits](https://open-meteo.com/en/terms).

The provider can accept an ID yet return no values for a period. The CLI reports fully empty series in `missing_series` and keeps missing values as null. `--summary` uses linear interpolation for the 10th, 50th and 90th percentiles and weights each finite series equally. Comparing a deterministic forecast and an ensemble this way assigns each ensemble member its own weight.

## Dynamic grid collections

The [Open-Meteo public bucket](https://registry.opendata.aws/open-meteo/) has [three storage layouts](https://github.com/open-meteo/open-data/blob/main/README.md). No account is needed to browse it. `models --all` searches the live collection names, offline grid entries and suggested API identifiers together. Punctuation and case are ignored. Each result shows the command or service that understands its ID.

```sh
oxinwp models --all 'ECMWF IFS-025'
oxinwp om --json
oxinwp om cma_grapes_global
oxinwp om cma_grapes_global -v temperature_2m
oxinwp om --spatial
oxinwp om ncep_gefs025 --spatial --json
oxinwp om ncep_gefs025 -f 3
oxinwp discover om data/
```

- `om MODEL` reads metadata for the latest available run. `-r` specifies a dated run. Check the reference time because some collections stop updating. `-v` selects a full series for one variable.
- `--spatial` lists valid times that have both a published file and a metadata entry. `-f` selects an integer forecast hour and `--valid` accepts an exact timestamp from that list, including quarter hours.
- A selected object prints its URL unless `-o FILE.om` is supplied. Use `om-read` on the downloaded forecast or read it from the provider by range. Retain provider attribution under the database's [CC BY 4.0 license](https://registry.opendata.aws/open-meteo/).
- The `data/` prefix holds rolling and historical datasets. Use `history` to list directories, `history MODEL` to check variables and `discover om data/MODEL/VARIABLE/` to inspect stored objects. A directory can contain only static metadata.

### Read a forecast cell

```sh
oxinwp om-read cma_grapes_global -v temperature_2m --lat 14.6 --lon 120.98 --steps 0..3
oxinwp om-read ecmwf_ifs_europe_ensemble -v temperature_2m --member 7 --lat 51.5 --lon -0.1
oxinwp om-read ncep_gefs025 -v precipitation_probability -f 12 --lat 14.6 --lon 120.98
oxinwp om-read dwd_icon_d2_native_15min -v precipitation --row 0 --column 201000 --json
oxinwp om-read temperature.om --row 150 --column 200 --steps 0..5
```

For a dated forecast, add `-r YYYYMMDDHH`. By default the reader selects the named variable's time series. `--steps` is a zero-based index or inclusive index range. Use the returned embedded timestamps because step spacing can change within a run. A spatial file uses `-f` or `--valid` and requires a field name. An ensemble dimension requires a zero-based `--member`. A direct URL or local single-variable file may have an unnamed root, in which case only a recognized provider path supplies a label.

Geographic lookup supports regular latitude/longitude, recognized spherical Lambert conformal, Lambert azimuthal and rotated grids, global [O320 and O1280](https://confluence.ecmwf.int/spaces/FCST/pages/47300374/Introducing%2Bthe%2Boctahedral%2Breduced%2BGaussian%2Bgrid), and the European O1280 and [N320](https://confluence.ecmwf.int/spaces/UDOC/pages/108117223/N320) subsets. Check the reported cell coordinates.

For public DWD native ICON collections, use `--lat` and `--lon` on the D2, EU, global, EU ensemble and global ensemble meshes. For example, `oxinwp om-read dwd_icon_d2_native -v temperature_2m --lat 52.52 --lon 13.405 --steps 0..1` reads the Berlin area. The reader checks mesh identity, searches nearby [latitude bands](https://github.com/open-meteo/open-meteo/blob/main/Sources/ReducedLatLon/ReducedLatLonArtifact.swift) and selects the nearest cell centre on the sphere. It rejects points farther away than one band width. It does not adjust for elevation or land cover. Local files and other native meshes require zero-based `--row 0 --column N`.

The grid lookup and forecast share the same byte limit. JSON lists the lookup separately in `transfer.grid`. Add its byte and request counts to those of the forecast. A client shares up to 64 mesh and coordinate lookups across clones, including concurrent requests. Only the first lookup pays for those grid bytes.

The Rust reader handles the tested [OM v3](https://github.com/open-meteo/om-file-format) float32 arrays with 16- or 32-bit packed deltas and the logarithmic variant. It rejects other codecs and unknown dimensions. It checks returned HTTP ranges and requires a matching file size and validator across requests. The default remote data budget is 1,048,576 bytes per selection with an absolute limit of 16 MiB per object. Catalogs, manifests and HTTP headers are separate. Each response reports actual object bytes and range counts in `transfer`. No forecast file is created.

### Compare forecasts and members

```sh
oxinwp compare -m ncep_gfs013,cma_grapes_global,ecmwf_ifs025,ecmwf_ifs --lat 14.6 --lon 120.98 --limit 4
oxinwp compare -m 'ncep_gfs013@2026121818,ncep_gfs013@2026121900' --lat 14.6 --lon 120.98
oxinwp compare -m 'ecmwf_ifs_europe_ensemble#0..50' -r 2026121900 --lat 51.5 --lon -0.1 --above 8 --limit 4
```

Supply two to 64 forecasts from the variable layout. Each ID can include a run and a member or inclusive member range, for example `ecmwf_ifs_europe_ensemble@2026121900#1..5`. An unqualified ID uses `-r` or the latest manifest. `-v` defaults to `temperature_2m`. A member range shares the download budget, offset pages and data ranges. Its first JSON column reports the transfer for the group. `-j` limits concurrent requests across sources.

The join uses equal UTC valid times without interpolation. It requires the same variable and unit and rejects a repeated model, run and member. Verify that quantities such as accumulated rain cover comparable periods. Each finite member or deterministic input gets one vote. `--min-models` sets the minimum finite count per time, default two. A failed source raises an error. `--limit` restricts displayed times after alignment.

More than six inputs or `--above` selects a compact table with the count, minimum, 10th percentile, median, mean, 90th percentile and maximum. `--above` adds the percentage strictly above the threshold in the native unit. This is an empirical share. The JSON output includes individual values, coordinates, units, source cycles and the number of times below minimum coverage.

### Read across archive boundaries

```sh
oxinwp history copernicus_era5
oxinwp history copernicus_era5 -v temperature_2m --start 2020123121 --end 2021010103 --lat 14.6 --lon 120.98 --json
oxinwp history ecmwf_ec46_weekly -v cloud_cover_anomaly --start 2026122100 --end 2027012500 --lat 14.6 --lon 120.98
oxinwp history ecmwf_seas5_monthly -v cloud_cover_anomaly --start 2026120100 --end 2027060100 --lat 14.6 --lon 120.98
```

`--start` and `--end` are inclusive UTC valid times. Omit `--end` for one step. Use RFC 3339 for subhourly steps. Most archives use fixed intervals. EC46 weekly anomalies start on Monday at 00 UTC, and SEAS5 monthly anomalies use the first day of each calendar month. Check `history MODEL` for the last expected step. Older, discontinued and partially published series are possible.

`history` resolves annual files and numbered chunks for the requested window, up to 65,536 steps and 128 objects. An unavailable object or an off-grid date produces an error. Missing cells appear as `null`. Rolling files can combine several runs. Use `om-read -r` for an individual initialization. `--max-bytes` is shared across segments. The output includes the source and row and column for each segment. If the provider omits units the reader leaves them unspecified. Check the variable's documentation before interpreting or combining values.

## Live directories and custom sources

```sh
oxinwp discover nomads --contains refs
oxinwp discover metno
oxinwp discover galicia
oxinwp discover socib
oxinwp discover nci
oxinwp discover bom
oxinwp discover dwd
oxinwp discover msc
oxinwp discover jma 2025/01/01/
oxinwp discover chmi Lambert_2.3km/00/
oxinwp discover hirlam 2021/01/01/00/
oxinwp discover hirlam-pl 2021/01/01/00/
oxinwp discover silam global/20261218/
oxinwp discover aiwp FOUR_v100_GFS/2021/0101/
oxinwp discover ndfd opnl/AR.conus/VP.001-003/
oxinwp discover gfs gfs.20250101/00/atmos/ --contains pgrb2.0p25.f003
oxinwp discover s3://noaa-nwm-pds nwm.20250101/short_range/ --json
```

`discover` lists a single directory or one page of an S3 prefix. Use the returned continuation token with `--token` for the next page. `--contains` filters the current page. `ndfd` browses the National Digital Forecast Database. Its operational files can contain bulletin headers and require a separate reader. Radar and precipitation observations are available via `nexrad` and `mrms`. Directory listings are excluded from the model counts.

`metno`, `galicia`, `socib` and `nci` browse [THREDDS catalogs](https://docs.unidata.ucar.edu/tds/current/userguide/client_catalog_references.html). Supply a relative folder or the returned XML catalog path. The client lists same-provider subcatalogs and recognized data files with HTTP download service. It skips external catalog links, virtual aggregations and DAP-only downloads. Each command requests one catalog. Availability of an individual object still depends on the server.

For a new source, `get` accepts a URL and an optional field index. Here the same dated template is expanded in both URLs.

```sh
oxinwp get 'https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.{date}/{cycle}/atmos/gfs.t{cycle}z.pgrb2.0p25.f{f03}' --index 'https://noaa-gfs-bdp-pds.s3.amazonaws.com/gfs.{date}/{cycle}/atmos/gfs.t{cycle}z.pgrb2.0p25.f{f03}.idx' -r 2025010100 -f 3 -s ':TMP:2 m above ground:' -o direct.grib2
```

| Placeholder | Meaning for that request |
| --- | --- |
| `{year}`, `{month}`, `{day}` | `2025`, `01`, `01` |
| `{date}`, `{cycle}`, `{run}` | `20250101`, `00`, `2025010100` |
| `{hour}`, `{f02}`, `{f03}` | `3`, `03`, `003` |
| `{valid}` | `2025010103` |

Use `--format grib`, `netcdf`, `om`, `gzip`, `bzip2` or `other`. GRIB validation checks the entire sequence of message boundaries and terminators. Other recognized formats receive signature checks. `other` accepts nonempty payloads without format validation. Use `unpack INPUT -o OUTPUT` for gzip, bzip2 or a single SNOW4 ASCII ZIP. The output must be new. Keep credentials out of command lines and paths. Receipts strip URL query strings, fragments and embedded credentials, and retain a hash of the original source for cache matching.

## Local model catalogs

Load a trusted JSON file to use a new provider in `models`, `show`, `urls`, `probe`, `plan`, `grib`, `fetch` and other commands. The [example catalog](../examples/models.json) describes two NOAA GFS products and two mirrors. Its alias `demo-global` resolves to `demo-gfs`.

```sh
oxinwp --catalog examples/models.json show demo-global
oxinwp --catalog examples/models.json urls demo-gfs -r 2025010100 -f 3
oxinwp --catalog examples/models.json plan demo-global --valid 2025010103 -f 3 -s ':TMP:2 m above ground:' --source aws
```

Rust accepts a path through `oxidize_nwp::catalog::load_catalog` or JSON bytes through `register_catalog` in the same module. In Python, call `oxidize_nwp.load_catalog("examples/models.json")` once before querying models. Each process can install one catalog. Installation performs no network requests. Validation covers the whole document before making any of its models available.

Set `version` to 1 and put 1 to 256 definitions in `models`. Keep the file within 1 MiB. Unknown fields are rejected.

| Definition | Meaning |
| --- | --- |
| `id`, `name`, `provider`, `docs` | Lowercase model ID, display name, provider label and HTTPS documentation URL. Optional `aliases` must be unique across all registered names, ignoring case. |
| `products` | One or more unique product codes. The first is the default. With multiple products each data URL must contain `{product}`. |
| `cycles` | Increasing UTC hours from 0 to 23. An empty array allows every hour. |
| `first_hour`, `max_hour`, `step` | Inclusive leads in hours. The first defaults to zero. Both endpoints must be multiples of the positive step. |
| `options` | Optional object with code lists for `member`, `region`, `variable` or `level`. The first entry in each list is the default. Use the matching placeholder, such as `{region}`, in each data URL. |
| `bounds` | Optional west, south, east, north coverage in degrees. Supply bounds for geographic model discovery. A western longitude greater than the eastern longitude crosses the date line. |
| `archive`, `notes` | Optional archive flag and display notes. |
| `mirrors` | One to eight objects with a unique `name` and a data `url`. The optional `format` defaults to `grib`. Only GRIB sources may supply an `index` URL. |

Product and option codes accept ASCII letters, digits, underscores, periods and hyphens, up to 100 characters. A single period or any double period is invalid. The same date and lead tokens used by `get` also work in mirror URLs. Use a fixed HTTPS host. Use only trusted endpoints and keep secrets out of catalogs. Placeholders cannot change the host, embed credentials or execute code. Use `urls` to inspect the expanded paths before transferring data.

## Combined ensemble and seasonal archives

The first three entries below describe archive layouts whose public endpoints did not yield an object in the December check. The fourth entry, WMOP, has public samples and an optional mirror setting. Use a preserved copy under an HTTPS directory ending in `/`. Each root replaces the public candidates for that family. Use `urls` to inspect the data and inventory paths offline. A source without an inventory can still be fetched as a whole object or sampled by message number.

| Entry | Environment variable | Example relative object |
| --- | --- | --- |
| `href-ensemble` | `OXINWP_HREF_ROOT` | `href.20261017/ensprod/href.t00z.conus.mean.f01.grib2` |
| `sref-ensemble` or `sref` | `OXINWP_SREF_ROOT` | `sref.20261029/03/ensprod/sref.t03z.pgrb212.prob_1hrly.grib2` |
| `mmsf` | `OXINWP_MMSF_ROOT` | `20261201/00z/ifs/0p25/mmsf/20261201000000-1m-mmsf-fc.grib2` |
| `wmop` | `OXINWP_SOCIB_ROOT` | `hydrodynamics/wmop_surface/2026/12/roms_wmop_surface_20261220.nc` |

Use `href-members` or its existing alias `href` for the individual [NSSL inputs](#nssl-research-archives). Combined HREF selects a CONUS statistic and lead. SREF files carry several forecast steps. For example, `212-1h-prob` requests grid 212, hourly output, probability. Filter the inventory for the desired forecast hour. NOAA sidecars append `.idx`. The [ECMWF seasonal stream](https://confluence.ecmwf.int/pages/viewpage.action?pageId=663003981) uses `1m` through `7m` and replaces `.grib2` with `.index`. The first month starts on the first of the run month. Valid times use the exclusive end of the selected calendar month.

```sh
oxinwp urls href-ensemble -r 2026101700 -f 1 -p mean
oxinwp urls sref-ensemble -r 2026102903 -p 212-1h-prob
oxinwp urls mmsf -p 7m --valid 2027070100
```

For WMOP the client also tries [SOCIB's aggregation files](https://thredds.socib.es/thredds/catalog/operational_models/oceanographical/hydrodynamics/model_run_aggregation/wmop_surface/files/2026/03/catalog.html) under `hydrodynamics/model_run_aggregation/wmop_surface/files/`. Both public locations depend on one host. WMOP latest-run discovery has an 18-second deadline. A healthy large transfer can continue beyond that deadline. The root also covers SAPO under `wave/`.

## Provider credentials

Set `OXINWP_AUTH_FILE` to the path of a trusted JSON file before creating a client, or use `Client::with_auth_file` in Rust. Keep the file outside the checkout. Each entry names an environment variable holding a credential. Never put its value in a URL, a catalog, a command argument or the JSON file.

```json
[
  {"scope":"https://api.dataplatform.knmi.nl/open-data/","header":"authorization","env":"KNMI_API_KEY"},
  {"scope":"https://weather.example/archive/","header":"bearer","env":"ARCHIVE_TOKEN"},
  {"scope":"https://weather.example/archive/private/","header":"x-api-key","env":"PRIVATE_ARCHIVE_KEY"}
]
```

The [KNMI Open Data API](https://developer.dataplatform.knmi.nl/open-data-api) uses the raw `Authorization` header. The `bearer` mode adds the `Bearer` prefix. Other raw key names are `x-api-key`, `apikey` and `private-token`. Rules match the exact HTTPS origin and the longest directory prefix. They apply to metadata, inventories and data requests. Authenticated requests stop at redirects. Use a direct endpoint and configure any additional host separately. A missing variable fails only when its scope is used. Provider registration, token issuance and licenses remain with the provider.

## Availability limits

A model ID describes how to request data. It cannot guarantee that a provider has published a particular lead, cycle, region or member. Retention windows change. Some providers require subscriptions, separate credentials or negotiated licenses. This client handles public HTTP(S) and directly accessible URLs. The data providers' terms apply to downloads and redistribution.

The [NOAA transition to RRFS and REFS](https://www.weather.gov/media/notification/pdf_2026/scn26-48_RRFS_and_REFS_Implementation.pdf) affects older regional products. Use `rrfs`, `rrfs-ens` and `refs` for current runs. `nam` uses historical objects. For earlier HREF input grids, use [the NSSL member archive](#nssl-research-archives). The [SREF station reader](#station-soundings) accepts archived BUZ files. The Iowa State archive returned HTTP 403 from the test connection on 22 December 2026. A public archive for combined HREF and SREF ensemble grids remains unconfirmed. Use the [archive roots](#combined-ensemble-and-seasonal-archives) for a preserved copy.

On 21 December 2026, the [Navy single-field archive](#navgem-single-field-archive) served all 15 sampled products. Its server uses an anonymous session during redirects. The client keeps those cookies in memory in a separate HTTP client restricted to the same origin.

The ECMWF seasonal `mmsf` stream still lacks a verified public object path in the catalog. On 21 December 2026, IFS listings on the public S3 mirror for the first day of each month in 2026 at 00 UTC showed `oper`, `enfo`, `wave` and `waef` at 0.25°. None listed `mmsf`. The December 0.1° directory also listed those four streams. On 22 December the 24 listings for the fifth of each month in 2026 at 00 and 12 UTC showed the same streams at 0.25°. For daily ensemble values, see [SEAS5 and IFS](#seasonal-and-subseasonal-forecasts). Use `discover ecmwf` to check a different run or use the [CPC seasonal files](#noaa-cpc-seasonal-guidance) for other systems.

If a provider changes a path, use `discover` to inspect current names and `urls` to compare the built-in request. Source resolvers live in [src/catalog](../src/catalog). After adding a product, regenerate [catalog.md](catalog.md) with `cargo run --quiet --locked --example catalog > docs/catalog.md` and run the offline and live checks described in [performance.md](performance.md).
