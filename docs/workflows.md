# Analysis and automation

## Select by location

```sh
oxinwp models --lat 35.2 --lon -97.4
oxinwp models --lat 61.2181 --lon -149.9003
oxinwp models --lat 52.23 --lon 21.012
oxinwp models --lat -34.6 --lon -58.38
oxinwp models harmonie-ie --lat 53.35 --lon -6.26
oxinwp models icon --lat 51.5 --lon -0.1 --json
oxinwp models --all neuralgcm
```

Location search works offline. The result separates built-in grid candidates from OM collections. The [footprint snapshot](../src/om/domains.json) groups 77 collections by their public [Open-Meteo database](https://registry.opendata.aws/open-meteo/) grid definitions. It uses the opposite corner cell centres in projected space for Lambert and rotated grids. Geographic and reduced Gaussian grids use their published extents. Some native meshes lack extents and are omitted. Global atmospheric systems and mapped regional equivalents are candidates for the built-in list. The [mapping](../src/om/domains.rs) does not cover every catalog entry. Boundaries, masks, grid resolution, variable availability and the region of a selected product can differ. A model on the list can still have no usable values at a particular point.

Refresh the snapshot with `python tools/footprints.py docs/om-checks-2026-12-19.csv` and review changes to the manifest projections and collection names. Use `models --all` without coordinates for a live search. Unavailable listings are identified in `warnings`.

The Alaska, Warsaw and Buenos Aires examples include `hrrr-ak`, the [Polish models](sources.md#poland) and [SMN WRF](sources.md#argentina) respectively. Dublin falls inside both [Irish grids](sources.md#ireland). The search checks native projected bounds for these two grids, Alaska HRRR, Polish COSMO, SMN WRF and the [Finnish HARMONIE and WAM grids](sources.md#finnish-forecast-grids). A domain match alone does not establish that a provider supports HTTP range requests.

## Read a Zarr point without downloading the entire chunk

```sh
oxinwp zarr
oxinwp zarr fuxi
oxinwp zarr fuxi/2020-1440x721.zarr
oxinwp zarr fuxi/2020-1440x721.zarr --field 2m_temperature --lat 14.6 --lon 120.98 -r 2020010100 --select prediction_timedelta=0..3 --json
oxinwp zarr gencast/2020-1440x721.zarr --field 2m_temperature --lat 14.6 --lon 120.98 --select sample=0..2 -f 12
oxinwp discover wis2 data/
```

The first two commands list folders in [WeatherBench 2](https://weatherbench2.readthedocs.io/en/latest/data-guide.html). Check each dataset's terms, forecast period and initialization convention. Some folders are climatologies, reanalyses or alternate resolutions of the same forecasts. A listing alone does not establish that a dataset is readable. `discover wis2` browses the separate [WMO global cache](https://registry.opendata.aws/wis2-global-cache/).

The [five ARCO-ERA5 stores](sources.md#era5-hourly-archives) also support reduced Gaussian coordinates, require explicit time and vertical selections and limit queries to 128 time, step and level combinations. The following defaults apply to ordinary WeatherBench stores.

Use an HTTPS store root in place of a dataset name for another public store. The reader uses consolidated `.zmetadata` and named dimensions with 1D latitude and longitude. Supply `--run`, `--hour`, `--member` or `--level` to match coordinate values exactly. Level uses the array's own units. For reforecasts, `--run` selects the nominal forecast date. The historical initialization comes from the auxiliary time coordinate. `--select` accepts zero-based inclusive index ranges. Unspecified non-spatial dimensions default to index zero. JSON includes indices, coordinates, source attributes, UTC times when available, and transfer totals. Check the actual longitude convention and field units in each dataset.

Supported [Zarr v2](https://zarr-specs.readthedocs.io/en/latest/v2/v2.0.html) arrays are C order with 32-bit or 64-bit signed integers and 16-bit, 32-bit or 64-bit floats, either byte order, uncompressed or [Blosc v1](https://github.com/Blosc/c-blosc/blob/main/README_CHUNK_FORMAT.rst) LZ4 with optional byte shuffle. Additional filters, bit shuffle, curvilinear grids and missing objects produce errors. In-band fill values and non-finite values become null. The reader groups requested elements by chunk and compressed block. It requires HTTP ranges and a consistent ETag or Last-Modified for multi-request chunks. The default 8 MiB limit includes metadata, coordinates and successful field responses. Queries are bounded at 1,024 output values, 128 field chunks and 512 requests.

### Sample several sites in one read

```sh
oxinwp zarr arco-era5 -r 2025010100 --field temperature --level 850 --points examples/locations.json --max-bytes 1000000 --json
oxinwp zarr fuxi/2020-1440x721.zarr -r 2020010100 --field 2m_temperature --select prediction_timedelta=0..2 --points examples/locations.json --json
```

Choose either a single `--lat` and `--lon` pair or `--points` with a [JSON array of sites](../examples/locations.json). Give each site a unique ID. The result keeps the original site order in `points[].site` and returns each site's selected values and grid coordinates in `points[].samples`. Two sites that share a grid cell keep their own IDs. Metadata, axes, chunks, byte limits and request counts are shared across the call. Multiply the number of sites by the number of selected time, level, lead and member combinations to check the 1,024-sample limit. See [measurements for nine stores](performance.md#multi-site-zarr-reads).

The Rust API is `Client::zarr_points(store, &selection, &locations, max_bytes)`. Supply `Location` values for all sites. The reader uses the field and dimension selectors from `selection` and takes coordinates from the site list. Single-site `Client::zarr` keeps its flat point list.

## Daily ensemble forecasts

The [SEAS5 and IFS stores](sources.md#seasonal-and-subseasonal-forecasts) support the same sites, point selectors and byte budgets as the other Zarr commands. Check the field's dates before choosing a run. Array index zero corresponds to the first published coordinate, which depends on the system.

```sh
oxinwp models --all Planette
oxinwp zarr ifs-46-pl --field t --runs --json
oxinwp zarr seas5 --field t2m -r 2025010100 --select lead=0..2,number=0..1 --points examples/locations.json --max-bytes 21000000 --json
```

The last command reads three daily leads for two members at five locations. The reader shares the axes and compressed chunk across the 30 samples. The run or `init_time` index is mandatory. A requested hour like `-f 6` will fail on a daily time axis. Avoid mixing coordinate and index selection on the same dimension.

```python
import oxidize_nwp as nwp

client = nwp.Client()
print(nwp.SEASONAL_STORES)
info = client.seasonal_runs("seas5", "t2m")
ready = [row["time"] for row in info["runs"] if row["status"] == 0]
print(ready[-3:], info["lead_hours"][:3])
data = client.zarr("seas5", "t2m", 35.22, -97.44, run="2025010100",
                   hour=24, member=0, max_bytes=1_000_000)
print(data["transfer"]["snapshot"], data["points"][0])
```

The Rust equivalents are `zarr::seasonal_stores`, `Client::seasonal_runs`, `Client::zarr` and `Client::zarr_points`. The `snapshot` field in `zarr::Transfer` identifies the immutable version used for the read.

## HRRR forecast and analysis stores

```sh
oxinwp discover hrrrzarr sfc/20250101/20250101_00z_fcst.zarr/
oxinwp zarr hrrr -r 2025010100 --field 2m_above_ground/TMP -f 3 --lat 32.78 --lon -96.8 --max-bytes 100000
oxinwp zarr hrrr -r 2025010100 --field 2m_above_ground/TMP --select time=0..4 --lat 32.78 --lon -96.8
oxinwp zarr hrrr-anl -r 2025010100 --field 2m_above_ground/TMP --lat 32.78 --lon -96.8
oxinwp zarr hrrr-prs -r 2025010100 --field 850mb/TMP --lat 32.78 --lon -96.8
```

These [Utah HRRR stores](https://registry.opendata.aws/noaa-hrrr-pds/) use separate level and variable paths. The reader checks initialization, projects the site onto the Lambert grid, then reads the selected compressed blocks. Use a positive forecast hour or a zero-based inclusive time range. Forecast index zero is the first available lead. Use an analysis store for hour zero. The `prs` store contains analyses. For a pressure-level forecast, use `grib hrrr -p prs` with an inventory pattern.

## Pressure columns and thermodynamics

```sh
oxinwp grib gfs -r 2025010100 -f 3 -s ':(TMP|RH|HGT|UGRD|VGRD):(850|700|500) mb:' --lat 14.6 --lon 120.98 --profile --diagnostics --pressure 800 --shear 850,500
oxinwp profile profile.grib2 --lat 14.6 --lon 120.98 --height 2000,3000 --diagnostics --json
```

Select one run, member, valid time and grid. Wind components retain their original frame. Pressure interpolation is linear in log pressure. Heights are geopotential metres above mean sea level. Height interpolation is linear for observed quantities and logarithmic for pressure. The reader does not extrapolate or cross missing heights. It interpolates wind components before computing speed. Missing endpoints produce missing fields. The [log-pressure interpolation reference](https://unidata.github.io/MetPy/latest/api/generated/metpy.interpolate.log_interpolate_1d.html) describes the coordinate transformation.

`--diagnostics` computes dry potential temperature, dewpoint, equivalent potential temperature, mixing ratio, virtual temperature and a parcel lifting condensation level (LCL). The dry exponent is 2/7. Specific humidity takes precedence over RH. The RH fallback uses saturation over liquid water and can differ from an ice-relative provider. The approximations follow [Bolton's dewpoint inversion](https://unidata.github.io/MetPy/latest/api/generated/metpy.calc.dewpoint.html) and [equivalent potential temperature](https://unidata.github.io/MetPy/latest/api/generated/metpy.calc.equivalent_potential_temperature.html). For zero water vapour, dewpoint and LCL are undefined. Bulk shear is the upper wind vector minus the lower wind vector. Supply the two pressures from bottom to top. Diagnostics are evaluated after interpolation. The GRIB reader accepts instantaneous pressure surfaces. For model or hybrid levels supply the actual pressure per level to Rust `grid::Column` or Python `analyze`. The reader does not reconstruct pressure from hybrid coefficients.

The [vapour pressure deficit](https://www.fao.org/4/X0490E/x0490e07.htm) in `vapor_pressure_deficit_hpa` is liquid-water saturation pressure at air temperature minus actual vapour pressure. Negative values indicate supersaturation with respect to liquid water. The [K index](https://forecast.weather.gov/glossary.php?word=k-index) in `k_index_c` is `(T850 − T500) + Td850 − (T700 − Td700)`, in °C. The calculation uses the original column before narrowing the output to requested levels. It interpolates input fields in log pressure and derives dewpoint at 850 and 700 hPa. Missing inputs or a level outside the column yield null.

## Station time sections

Read all forecast hours for one location and member in one pass. The example uses a local file. For a remote station, use `nwp.Client().bufkit("gfs", "2025010100", "KORD", hours=[])`. An explicit list like `hours=[0, 3, 6]` selects three leads. See [station file limits](sources.md#station-soundings).

```python
import oxidize_nwp as nwp
import matplotlib.pyplot as plt

station = nwp.bufkit_file("station.buf", hours=[])
section = nwp.time_height(station["profiles"], heights=range(0, 12001, 250))
nwp.plot_time_height(section, "vapor_pressure_deficit_hpa", cmap="viridis")
plt.show()
```

Use `pressures=range(1000, 200, -25)` in place of `heights` for a pressure section. The xarray dataset uses UTC valid times and geopotential metres above mean sea level or hPa. Times are sorted. Duplicate valid times and inconsistent run, location or member metadata are rejected. Missing heights break interpolation, and levels outside each column remain masked. Use `section.k_index_c` for the column diagnostic over time. Install the Python `plot` extra to render the plot.

## Regional GRIB2 output

Use `crop` to save only the grid area you need. Use `subset` to keep original packed messages intact. Both require a new destination. `crop` writes a temporary file beside the requested output, validates message boundaries and publishes it only when all selected fields fit.

```sh
oxinwp crop rrfs-retro -r 2024052000 -s ':TMP:2 m above ground:' --bbox=-158.1,21.1,-157.6,21.6 -o oahu.grib2
oxinwp crop input.grib2 --bbox=179,-2,-179,2 --fields 2,4 -o dateline.grib2
```

For a model ID, supply an inventory regex with `-s` or a one-based physical `--message` number. For a direct HTTP(S) data URL, use `--index URL` with `-s`, or select a message by number. The four corners and centre of the box guide automatic region selection on supported models. Split requests that span different tiles or specify `--region` to use one grid. With a local file, omit network options. `--fields` selects one-based logical field numbers within the local file or the fetched messages. Output follows input order. Each selected subfield gets its own message.

Bounds are inclusive west, south, east, north in degrees. West greater than east crosses the date line. Regular latitude/longitude and unrotated spherical Mercator grids retain the rows and columns inside the box. On supported Lambert conformal and polar stereographic grids, the smallest enclosing grid rectangle can include other cells. Those cells and missing source data receive a GRIB bitmap. The writer preserves the grid spacing, product definition and time metadata. It stores finite values as single-precision floats using [GRIB2 template 5.4](https://codes.ecmwf.int/grib/format/grib2/templates/5/4/). It requires consistent row scans and microdegree coordinates. An empty selection, an unsupported grid or a disconnected set of columns fails the entire operation.

Remote input defaults to 64 MiB of GRIB payload. Metadata requests are separate. A crop decodes up to 16,777,216 input cells per field and reuses the geographic selection on consecutive identical grids. A region does not reduce the size of the incoming messages. Set `--max-output-bytes` separately from `--max-bytes` because large regions may exceed the original compressed size. The default output cap is 100,000,000 bytes. Add `--json` for per-field dimensions, missing counts, output size and remote transfer details.

```python
import oxidize_nwp as nwp

area = (119, 12, 124, 17)
report = nwp.Client().crop(
    "gfs", "2025010100", ":TMP:2 m above ground:", area, "luzon.grib2",
    hour=3, max_bytes=900_000, max_output_bytes=4096,
)
print(report["transfer"]["bytes"], report["crop"]["bytes"])
nwp.crop("luzon.grib2", (120, 14, 122, 16), "city.grib2", fields=[1], max_bytes=4096)
```

The local Python call uses `max_bytes` for output. Both Python calls work without NumPy or xarray. Rust exposes `grid::crop` for a file and `Remote::crop` for an existing in-memory selection.

## Export Arrow and Parquet

```sh
cargo build --release --locked -p oxinwp --features columnar
oxinwp export profile.grib2 --bbox 117,11,125,18 -o points.parquet
oxinwp export profile.grib2 --bbox 117,11,125,18 -o points.arrow
```

Use `.arrow` or `.ipc` for Arrow IPC files and `.parquet` for Snappy-compressed Parquet. Other names select CSV. The eleven columns have the same order as CSV and retain native GRIB units and nullable values. `columnar::batches` feeds Arrow consumers in groups of up to 16,384 rows. The decoder keeps one field and the selected cell coordinates in memory. Use a small bounding box or `--fields 1,2` to control output size. A completed file is installed only at a new path.

## Batch downloads

Use a preview to inspect the schedule, output paths and storage estimate. The following commands select mean sea level pressure from two initialization times and two GEFS members. The third command reuses the four fields valid at 00 UTC on September 5.

```sh
oxinwp batch gefs-ncei -p b-1p00 --runs 2020090100..2020090106 --members 0..1 --hours 90,96 -s ':PRES:mean sea level:' --directory data --max-total-bytes 1500000 --dry-run --json
oxinwp batch gefs-ncei -p b-1p00 --runs 2020090100..2020090106 --members 0..1 --hours 90,96 -s ':PRES:mean sea level:' --directory data --max-total-bytes 1500000
oxinwp batch gefs-ncei -p b-1p00 --valid 2020090500 --members 0..1 --hours 90,96 -s ':PRES:mean sea level:' --directory data --offline --dry-run --json
```

* `--runs` accepts a comma-separated list, an inclusive range or both. Ranges follow the product schedule. Specify valid endpoints. Use `--run` for one initialization or `--valid` for a single valid time shared by all leads.
* `--members` accepts provider codes, comma-separated numbers and inclusive ranges with optional steps. For example, `0..4:2,avg` requests members 0, 2, 4 and the mean on products supporting `avg`. Use `--member` for a single member.
* The planner checks the entire matrix before writing. A maximum of 4,096 combinations applies before grouping. One file can represent several requests. JSON lists each file's `requests` with UTC run, member, lead and valid time in planning order.
* `--max-total-bytes` applies across all new data files. Each file still has its own `--max-bytes` limit. Verified cache hits cost zero new data bytes. Preview probes and inventories involve network traffic unless `--offline` is set. A provider may be missing an otherwise valid run. Successfully saved files remain available if a later request fails.

## Check providers

```sh
oxinwp monitor gfs --source aws --max-age 18 --expect ':TMP:2 m above ground:' --expect ':UGRD:10 m above ground:' --json
oxinwp monitor hrrr --all-products
oxinwp monitor ncep-r1 -r 2025010100
```

The monitor checks a reachable mirror, data signature where supported, freshness if requested, range support for indexed data, index parseability, field offsets and each required pattern. Pin `--source` to test one provider explicitly. For an exact or latest run with multiple mirrors, a second probe can start after 750 ms while the first is still pending. At most two probes compete, subject to `--jobs`. An indexed probe needs a readable inventory and functioning ranges on the same mirror. A schema failure on that mirror remains visible.

JSON includes the inventory field count and a digest of unique variable/level pairs for comparison over time. The exit status is nonzero if any requested product fails. A failure may also mean a provider is late or unavailable. The [daily workflow](../.github/workflows/providers.yml) runs 94 representative checks at 11:23 UTC and saves JSON reports for 14 days. Each command gets 120 seconds. Repeated checks for the same model keep separate reports. A timeout records a failed result and the workflow continues with the next provider. It supports manual dispatch. Scheduled runs require an enabled workflow on the default branch. It does not probe every mirror or every product daily.

## Watch cycles with a storage limit

```sh
oxinwp watch gfs -s ':TMP:2 m above ground:' --polls 4 --interval 900 --max-bytes 2000000 --max-total 6000000 -o data
```

The first poll finds the newest published cycle, then later polls save a new cycle only when its initialization advances. Each invocation defaults to one poll. Choose `--polls 0` for continuous polling and stop with Ctrl+C. Polling can skip intermediate cycles. A restart verifies the matching file and receipt. A failed download can be retried on the next poll. The process reports a nonzero exit if any poll fails. Use `--whole` explicitly for whole objects. Default limits are 16 MiB per file and 64 MiB of newly saved data per process. Metadata, receipts, existing cache files and filesystem overhead are separate. Nothing expires automatically.

## Local HTTP API

```sh
oxinwp serve --port 8765
```

The service binds only to `127.0.0.1`. Use a local script or another local backend. Requests from external hosts or with an Origin header are rejected. There is no authentication between local users. The API accepts only GET requests for catalog queries and memory-only reads. It accepts neither local paths nor direct download URLs.

| GET endpoint | Result |
| --- | --- |
| `/v1/health` | Status and version |
| `/v1/models?lat=14.6&lon=120.98` | Location candidates. Omit coordinates for the catalog |
| `/v1/urls?model=gfs&run=2025010100&hour=3` | Mirror URLs |
| `/v1/latest?model=hrrr` | Latest query and availability |
| `/v1/sample?model=ukmo-wis&message=1&lat=14.6&lon=120.98` | Temperature from the tile covering Manila |
| `/v1/sample?model=msm&product=pressure&run=2026121800&message=1&subfield=4&sparse=true&lat=35.68&lon=139.69` | One field from the pressure file over Japan |
| `/v1/sample?model=hrrr-ak&run=2025010100&hour=3&lat=61.2181&lon=-149.9003&match=%3ATMP%3A2%20m%20above%20ground%3A&sparse=true` | Alaska HRRR temperature on a polar stereographic grid |
| `/v1/sample?model=fmi-harmonie&hour=6&message=1&lat=60.17&lon=24.94` | A recent Finnish forecast cropped on the server |
| `/v1/sample?model=gfs&run=2025010100&hour=3&lat=14.6&lon=120.98&match=%3ATMP%3A2%20m%20above%20ground%3A` | Indexed GRIB sample with an 8 MiB data cap |
| `/v1/sample?model=aladin&product=pressure&level=850&message=1&lat=50.08&lon=14.43` | First message in a compressed pressure forecast with an 8 MiB data cap |
| `/v1/zarr` | List five ERA5 and nine seasonal or subseasonal stores |
| `/v1/zarr?store=seas5&field=t2m&runs=1` | Field status by initialization, members, lead hours and available levels |
| `/v1/zarr?store=ifs-46&field=t2m&run=2026080100&hour=24&member=1&lat=35.22&lon=-97.44` | Daily ensemble point with a 2 MiB cap |
| `/v1/zarr?store=arco-era5&run=2025010100&field=temperature&level=850&lat=14.6&lon=120.98` | One ERA5 sample with a 2 MiB cap. For a forecast use `hour` with `arco-era5-fc` |
| `/v1/geosphere` | GeoSphere Austria datasets |
| `/v1/nc?model=wmop&run=2026121800&field=temp&select=ocean_time%3D0&lat=39.3&lon=2.7` | NetCDF point for a specified run with an 8 MiB data cap |
| `/v1/geosphere?dataset=nwp-v2-1h-1km` | Available reference times and variables |
| `/v1/geosphere?dataset=inca-v1-1h-1km&variable=T2M&lat=48.208&lon=16.374&start=2025010100&end=2025010102` | Gridded time series with a 1 MiB data cap |

For several sites at once, send a URL-encoded JSON array as `points` on `/v1/zarr` and omit `lat` and `lon`. The request URL is limited to 4,096 bytes and the 2 MiB data limit applies to all sites together. For example, with the server listening on port 8080,

```sh
curl -G http://127.0.0.1:8080/v1/zarr -d 'store=arco-era5&run=2025010100&field=temperature&level=850' --data-urlencode points@examples/locations.json
```

On `/v1/nc`, use `select=time%3D0,p%3D%40850` for time index zero and the coordinate 850 on the `p` axis. For exact UTC times, pass the same [timestamp selectors](sources.md#netcdf) as the CLI. URL-encode the full value, especially the `+` in a numeric time zone offset.

```text
/v1/nc?model=access-sy&product=analysis-pl&run=2023010101&field=air_temp&select=time%3D%402023-01-01T01%3A00%3A00Z%2Clvl%3D%4085000&lat=-33.87&lon=151.21
```

Use `--port 0` to allocate a free port, `--max-requests N` to stop after N requests, and `--jobs` to bound active requests. The listening address is printed on standard error.

## Python

Use the same field names, level conventions and transfer limits from Python. Check for a published Pacific run before requesting a point. A grid can lag by more than a day.

```python
import oxidize_nwp as nwp

client = nwp.Client()
print(nwp.ARCO_STORES)
info = client.zarr_metadata("arco-era5")
print(info["coverage"], info["arrays"]["temperature"]["units"])
sample = client.zarr("arco-era5", "temperature", 14.6, 120.98,
                     run="2025010100", level=850, max_bytes=1_000_000)
print(sample["points"][0]["value"], sample["transfer"]["bytes"])

sites = [("Manila", 14.6, 120.98), ("Cebu", 10.32, 123.89)]
group = client.zarr_points("arco-era5", "temperature", sites, run="2025010100",
                           level=850, max_bytes=1_000_000)
for row in group["points"]:
    print(row["site"]["id"], row["samples"][0]["value"])

sydney = client.netcdf("access-sy", "2023010101", "air_temp", [("Sydney", -33.87, 151.21)],
                       product="analysis-pl", select=["time=@2023-01-01T01:00:00Z", "lvl=@85000"])
print(sydney["points"][0]["selection"]["values"])

tokyo = client.netcdf("msm-daily", "2025010100", "temp", [("Tokyo", 35.68, 139.69)],
                      product="pressure", select=["time=0", "p=@850"])
print(tokyo["points"][0]["selection"]["values"])

run = client.latest("roms-hi", product="temp", level="1")["query"]["run"]
water = client.netcdf("roms-hi", run, "temp", [("offshore", 20.5, -158.1)],
                      level="1", max_bytes=80_000)
print(run, water["points"][0]["selection"]["values"])
```

The Python client uses the same NWS grid selection, byte limits and UTC timestamps as the CLI. Pass locations as triples of site ID, latitude and longitude.

```python
import oxidize_nwp as nwp

client = nwp.Client()
report = client.ndfd(
    product="auto", as_of="202501010048", valid="2025010106",
    locations=[("Guam", 13.5, 144.8)], max_bytes=4096,
)
print(report["issue"], report["product"], report["transfer"]["bytes"])
print(report["fields"][0]["points"][0]["value"])
```

Omit the locations and `valid` to list the times for a named sector such as `product="guam"`. See [forecast selection](sources.md#national-digital-forecast-database).

Build with `python -m pip install ./python` using CPython 3.10 or later and a Rust toolchain. An existing wheel can be installed directly. The native [PyO3 bindings](../python/src/api.rs) release the interpreter lock while the Rust client performs network reads and GRIB decoding.

```python
import oxidize_nwp as nwp

print(nwp.models(14.6, 120.98)["grids"])
client = nwp.Client(jobs=4)
print(client.point("msm", "2026121800", 1, 35.68, 139.69, product="pressure", sparse=True, subfield=4, max_bytes=1024))
print(client.point("gfs", "2025010100", ":TMP:2 m above ground:", 40.7, -74, hour=3, sparse=True, max_bytes=320000))
print(client.discover("metno", "metno.xml")["entries"])
print(nwp.models(18.47, -66.10)["nwps_products"])
oslo = client.netcdf("nora3-atmos", "2025010100", "air_temperature_2m",
                     [("Oslo", 59.91, 10.75)], select=["time=0"], max_bytes=650000)
print(oslo["points"][0]["selection"]["values"], oslo["transfer"]["bytes"])
packed = client.arl("gdas-arl", "2025010100", time="2025010409",
                    fields=["TEMP"], levels=[3], locations=[("Manila", 14.6, 120.98)],
                    max_bytes=65000)
print(packed["index"]["valid_time"], packed["fields"][0]["points"], packed["transfer"]["bytes"])
print(nwp.MOS_MODELS)
sites = client.stations(near=(14.6, 120.98), limit=3)
print(sites["stations"])
guidance = client.mos("mosmix-l", near=(14.6, 120.98), max_distance_km=35,
                      fields=["TTT", "Td", "FF"])
temperature = guidance["series"][0]["fields"]["TTT"]
print(temperature["unit"], list(zip(guidance["valid"], temperature["values"]))[:3])
print(client.mos("gfs", "KDSM", run="2025010100", hour=6, fields=["tmp", "dpt"]))
print(nwp.BUFKIT_MODELS)
station = client.bufkit("sref", "2014030303", "KORD", hour=27, member=3)
print(station["sounding"]["member"], station["profile"]["levels"][0])
page = client.archive("cfsr", "2009010100", limit=3)
sample = client.archive("cfsr", "2009010100", offset=page["files"][0]["offset"],
                        message=1, locations=[("Kansas City", 39.1, -94.6)], max_bytes=250000)
print(sample["member"]["name"], sample["fields"][0]["points"])
galicia = [("Santiago", 42.88, -8.54), ("Vigo", 42.24, -8.72)]
run = client.latest("wrf-galicia")["query"]["run"]
forecast = client.netcdf("wrf-galicia", run, "temp", galicia, select=["time=0"])
print(forecast["points"][0]["selection"]["values"], forecast["transfer"]["bytes"])
print(client.point("gfs", "2025010100", ":TMP:2 m above ground:", 14.6, 120.98, hour=3))
print(client.point("hirlam", "2021010100", 1, 50.08, 14.43, variable="Temperature"))
print(client.latest("eagle-ens", member="30", attempts=16))
cycle = client.latest("ukmo-wis", region="asia")["query"]["run"]
print(client.point("ukmo-wis", cycle, 1, 14.6, 120.98, hour=3))
print(client.geosphere("nwp-v2-1h-1km"))
sites = [("Vienna", 48.208, 16.374), ("Salzburg", 47.8, 13.04)]
analysis = client.geosphere("inca-v1-1h-1km", locations=sites, variables=["T2M"],
                            start="2025010100", end="2025010102")
print(analysis["points"][0]["parameters"]["T2M"])
levels = nwp.profile("profile.grib2", 14.6, 120.98)["levels"]
print(nwp.analyze(levels, pressures=[800], shear=(850, 500)))
```

The third argument to `Client.point` accepts an inventory regex string or a one-based integer message number. `urls`, `Client.point`, `Client.latest`, `Client.fetch` and `Client.netcdf` support `variable`, `level`, `region` and `member` as keyword strings on compatible models. `Client.point` selects a UK WIS2 tile from the coordinates unless `region` is supplied. WIS2 dates expire quickly. Use `Client.latest` to find the current run.

Call `client.geosphere()` for the live catalog. Use a dataset ID alone for metadata or add `locations` and `variables` for readings. As in the [CLI](sources.md#geosphere-austria), choose a forecast with `run` or `offset`, or specify a historical interval with `start` and `end`.

`Client.netcdf` reads a named field at one or more sites with a shared 16 MiB default transfer cap. Use `max_bytes` to change it. The `variable` argument selects a file for archives such as BARRA2. The `field` argument names a variable inside the file. Use `member` on `urls` or `Client.netcdf` when an ensemble has a separate file per member. `Client.discover` returns one page of entries and an optional continuation token.

The module also exposes `sample` and `Client.latest`. Inputs for `analyze` are dictionaries in descending pressure order with `pressure_hpa` and any available `height_gpm`, `temperature_c`, `relative_humidity_percent`, `specific_humidity_g_kg`, `u_ms`, `v_ms`. The Python interface covers a subset of the Rust API.

### Labeled GRIB arrays

Install the optional dependencies with `python -m pip install "./python[xarray]"` or use `"./python[plot]"` to include Matplotlib. The basic client, local inventories and packed-message subsets need neither extra.

```python
import oxidize_nwp as nwp

client = nwp.Client(jobs=4)
run = nwp.run_for("gfs", "2025010103", 3)
print(client.inventory_frame("gfs", run, hour=3, pattern=":TMP:2 m above ground:"))
temps = client.series("gfs", run, [3, 6], ":TMP:2 m above ground:",
                      bounds=(-97.5, 31.5, -96, 33.5), max_bytes=1_100_000)
print(temps.oxinwp.pick_points([("Dallas", 32.78, -96.8)], method="idw"))
terrain = client.terrain("gfs", run, hour=3, bounds=(-97.5, 31.5, -96, 33.5))
print(terrain.oxinwp.center)

ds = client.xarray("hrrr", run, ":[UV]GRD:10 m above ground:", hour=3,
                   bounds=(-97.3, 32.4, -96.3, 33.1), max_bytes=5_000_000)
print(ds.oxinwp.crs)
wind = ds.oxinwp.with_wind()
print(wind.oxinwp.pick_points([("Dallas", 32.78, -96.8)]))
wind.oxinwp.plot("wind_speed")  # requires the plot extra
```

`Client.xarray` takes an inventory regex or one physical message number. A direct HTTP(S) URL template can replace a model ID. Use `index=` for its index URL. The Rust reader decodes compatible GRIB fields into immutable float32 buffers and supplies geographic or projected axes. Repeated variable names receive a field-number suffix. A common reference time and valid time become coordinates. Known units and projection parameters come from the GRIB metadata. Unknown units are left unset.

The 16 MiB default download cap applies to the selected GRIB payload per request. The 16,777,216-cell default decoding cap applies to the sum of the selected fields **before** cropping. `bounds` uses west, south, east, north in degrees and can cross the date line. Cropping a decoded grid reduces the retained area. It does not change GRIB transfer sizes. Use sparse point reads or Zarr for small transfers.

`Client.series` joins corresponding fields on a forecast dimension, checks grid coordinates, level, units and wind frame, and retains per-file UTC times and transfer information. The default `max_total_cells` limit counts 16,777,216 retained field values. Concatenation and concurrent work need additional memory. For larger jobs, use `Client.batch` and consume each result as it arrives in input order.

```python
rows = nwp.local_inventory("manila.grib2")
print(rows[0])
nwp.subset("manila.grib2", ":TMP:", "temperature.grib2", max_bytes=1_000_000)
grid = nwp.open_grib("manila.grib2", fields=[1])
print(grid.oxinwp.longitudes(180).oxinwp.crop(120, 14, 122, 16))
```

`fields` counts logical fields from one in the local file or the downloaded subset. `pick_points` accepts unique names and latitude/longitude pairs. The default is the nearest grid cell. Choose `k` for more neighbors or `method="idw"` for inverse-distance weights with optional `power` and `max_distance_km`. An exact finite cell wins, missing neighbors are omitted and weights are normalized per field. Use this interpolation for continuous scalars. The regular-grid search works along the axes. A projected dataset builds and reuses a spherical tree in memory. Create a fresh dataset after changing coordinates. `boundary()` returns the grid perimeter in unwrapped longitude and latitude.

`with_wind()` uses the component flag and map convergence to report meteorological direction from true north. Calm direction is missing. Use matched component fields at the same level and time. For an unlabelled frame pass `grid_relative=True` or `False` explicitly. Do not interpolate directions as ordinary scalars.

### Plot on a map

Install `"./python[map]"` for Cartopy. The `cartopy_crs` property describes the source axes. It uses Plate Carrée for longitude and latitude and preserves the encoded Earth radius and offsets for Lambert conformal and polar stereographic grids. When passed a Cartopy axes, `plot` supplies the source transform automatically. To plot the wind field from the example above on geographic axes, use the following code.

```python
import cartopy.crs as ccrs
import matplotlib.pyplot as plt

fig, ax = plt.subplots(subplot_kw={"projection": ccrs.PlateCarree()})
wind.oxinwp.plot("wind_speed", ax=ax, preset="wind_speed")
ax.gridlines(draw_labels=True)
plt.show()
```

For native map axes, use `projection=wind.oxinwp.cartopy_crs` when constructing the axes. Both examples work without downloading basemap data.

### Meteorological plotting presets

`oxidize_nwp.plot_presets()` lists the display units. Pass `preset=` to the xarray accessor on native or Cartopy axes. The selected field must have compatible units. The accessor converts a temporary array and leaves the source values and attributes unchanged. For example, a temperature in kelvin gets a Celsius offset and a temperature anomaly in kelvin keeps its magnitude. Use `levels=` or `cmap=` to override the defaults. A custom normalization or explicit limits take precedence over the preset thresholds.

| Presets | Display |
| --- | --- |
| `temperature`, `dewpoint`, `temperature_anomaly` | °C |
| `pressure`, `visibility` | hPa, km |
| `wind_speed`, `wind_gust` | m/s |
| `precipitation`, `snow_depth` | mm of water, cm of snow |
| `relative_humidity`, `cloud_cover`, `probability` | % |
| `reflectivity`, `cape` | dBZ, J/kg |

For fractions, declare units as `1` or `fraction`. Choose a precipitation **amount** for the accumulation scale. A water equivalent cannot be converted to snow depth without a snow density.

### Check runs and stream results in Python

```python
import oxidize_nwp as nwp

client = nwp.Client(jobs=4)
run = "2025010100"
print(client.wait_for("gfs", run, hour=3, polls=2, interval=30, indexed=True))
for stamp, lead, problem in client.missing("gfs", run, [0, 3, 6], indexed=True):
    print(stamp, lead, problem)
for stamp, lead, result in client.batch("hrrr", run, [1, 2, 3], operation="zarr",
                                        field="2m_above_ground/TMP", lat=32.78, lon=-96.8):
    print(stamp, lead, result["points"][0]["value"])
print(client.nexrad("KTLX", "202501010000")["object"]["url"])
```

Use `operation="zarr_points"` with `locations` for grouped sites and `hours=None` for analyses without forecast leads. For example, `client.batch("arco-era5", runs, None, operation="zarr_points", field="temperature", level=850, locations=sites)` yields a separate report for each run.

`probe` checks a specific cycle. `wait_for` retries availability errors for a bounded number of polls. Invalid selections fail immediately. `missing` yields failures with their exceptions so a network error remains distinguishable from a bad date. `batch` accepts `probe`, `inventory`, `point`, `xarray`, `zarr` or `fetch`. It submits at most `workers` tasks at a time. Set `errors="return"` to continue after errors. For fetches, give a unique path template containing both `{run}` and `{hour}`. Each download has a separate size limit.
