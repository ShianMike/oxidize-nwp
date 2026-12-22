# Performance and validation

These measurements come from a Windows x86-64 release build with Rust 1.99.1 on 19–21 December 2026. Re-run the examples on the target machine. Network latency, provider load, cache state, file layout and compression all affect the results.

## Selective reads and point search

The [HRRR Zarr examples](workflows.md#hrrr-forecast-and-analysis-stores) used 32.78° N, 96.8° W and the 1 January 2025 00 UTC run. The +3 h 2 m temperature was 281.37854 K at column 921 and row 317. The forecast, surface analysis and 850 hPa analysis each agreed with their GRIB counterparts on cell, valid time and temperature at float32 precision. A 2021 forecast also exercised the older float16 encoding.

| Selection | Bytes read | Reference object | Scope |
| --- | ---: | ---: | --- |
| HRRR +3 h temperature | 91,321 | 1,316,876 | Seven responses including axes and metadata, 80,667 field bytes |
| HRRR first five temperatures | 169,976 | 1,316,876 | Eight responses, 159,322 field bytes from one chunk |
| HREF contributor, first field | 1,956,494 | 40,995,158 | NSSL HiResW ARW at 35.2° N, 97.4° W |
| NSSL WRF, first compressed file | 467,685 | 3,553,525,760 | One 512-byte header and 467,173 payload bytes on 1 January 2026 |

The single HRRR forecast used 92.6% fewer bytes than the 1,226,225-byte GRIB field payload. This compares two access paths for one cell. Response headers, the GRIB inventory and any network retries are excluded. The separate two-header WRF listing used 1,024 bytes. The archive member stays compressed until explicitly unpacked.

The [Python point search](../python/bindings/oxidize_nwp/arrays.py) uses longitude separation to bound candidate columns on a regular geographic grid. It ranks rows by their best possible cell and computes exact spherical distances on the remaining combinations. For eight sites and four neighbors on a resident 721 × 1,440 GFS field, the two methods returned the same 32 indices and distances within 10⁻¹² in unit-sphere chord length.

| Initial lookup | Median across five runs | Peak bytes tracked by tracemalloc |
| --- | ---: | ---: |
| Full Cartesian coordinates and new SciPy cKDTree | 273.25 ms | 99,674,194 |
| Axis search | 0.50 ms | 93,856 |

Both cases used one warmup, CPython 3.14 and in-memory coordinate axes. These timings include index construction and neighbor selection. They exclude network access, GRIB decoding and xarray assembly. Allocation tracking ran separately and omits untracked native memory. Projected grids still reuse a spherical tree across queries. A warm tree can be preferable for repeated large batches. Run `python tools/bench_neighbors.py PATH_TO_GFS_GRIB2` after installing the array dependencies to repeat this comparison.

## Grouped GRIB2 point reads

The 0.10.0 reader can extract values directly from complex packing and restore only the necessary prefix for spatially differenced fields. The [benchmark](../src/grid/remote.rs) fetched a single 2 m temperature field per model at hour 3 of the 1 January 2025 00 UTC cycle. It timed coordinate lookup and sampling from resident GRIB messages. Each model used one warmup pair and 31 timed pairs in alternating order. Each pair had to agree on a finite value. The table gives medians. Network I/O and file parsing were outside the timer.

| Model and site | Full decode | Grouped read | Ratio |
| --- | ---: | ---: | ---: |
| GFS, 40.7° N 74° W | 10.212 ms | 2.403 ms | 4.25× |
| HRRR, 32.78° N 96.8° W | 23.373 ms | 5.961 ms | 3.92× |
| NAM, 35.2° N 97.4° W | 2.721 ms | 0.840 ms | 3.24× |
| GEFS, 14.6° N 120.98° E | 2.580 ms | 1.030 ms | 2.51× |

```sh
cargo test --release --locked -p oxidize-nwp --lib time_complex_cells -- --ignored --nocapture
```

The 0.12.0 rerun measured 4.41× for GFS, 3.81× for HRRR, 3.35× for NAM and 2.57× for GEFS against full field decoding. The separate ALADIN check on the 20 December 2026 00 UTC run measured 9.2 µs for direct cell access and 9,287.2 µs for full decoding. These ratios describe the two sampling methods on this machine. They exclude transfer time.

For the network comparison, each CLI invocation selected `:TMP:2 m above ground:`. Ordinary reads transferred one field in one request. Sparse reads used four data requests. This excludes the inventory and protocol overhead. Each pair returned matching metadata, point coordinates, values and source validators. The first six comparisons used the general decoder as the reference before enabling the grouped optimization for resident messages. Alaska used the optimized ordinary path. Its cell coordinates were also checked against PROJ.

| Model | UTC run and hour | Site | Ordinary bytes | Sparse bytes |
| --- | --- | --- | ---: | ---: |
| GFS | 2025010100 +3 | New York | 863,073 | 312,825 |
| HRRR | 2025010100 +3 | Dallas | 1,226,225 | 524,602 |
| NAM | 2025010100 +3 | Norman | 227,642 | 99,507 |
| GEFS | 2025010100 +3 | Manila | 235,088 | 119,468 |
| AIGFS | 2026121900 +6 | Chicago | 506,504 | 253,272 |
| RRFS | 2026121900 +3 | Atlanta | 1,717,631 | 688,830 |
| HRRR Alaska | 2025010100 +3 | Anchorage | 709,819 | 350,418 |
| HRRR Alaska | 2025010100 +3 | 52.8° N 173° E | 709,819 | 468,720 |

Sparse mode saved bytes in all eight comparisons. Each sparse call took longer on this connection. For example, New York took 2.74 s with sparse reads and 2.54 s for the ordinary request. Those are individual timings including startup and inventory requests. Choose sparse mode for a strict transfer limit and measure both approaches if latency matters.

## Irish ensemble point checks

The [Met Éireann](sources.md#ireland) checks used pyproj with both standard parallels set to 55.5° N and the sphere and origin from each GRIB2 header. The independently projected column and row agreed with the CLI in all five cases. ecCodes 2.46.3 decoded the value at each offset. The values matched at float32 precision. These checks used the 19 December 2026 files.

| Grid and site | UTC run | Lead | Member | Product | Column, row | Value | Bytes |
| --- | ---: | ---: | ---: | --- | --- | ---: | ---: |
| Ireland, Dublin | 00 | 1 | 0 | `t2m` | 165, 192 | 283.81964 K | 122,070 |
| Ireland, Dublin | 00 | 1 | 1 | `t2m` | 165, 192 | 283.7317 K | 122,020 |
| Ireland, Dublin | 00 | 6 | 0 | `tmin2m` | 165, 192 | 280.6876 K | 124,975 |
| Ireland, Dublin | 11 | 60 | 30 | `t2m` | 165, 192 | 279.08023 K | 123,131 |
| Wide, London | 00 | 1 | 0 | `tcc` | 1039, 589 | 0 | 1,887,307 |

Dublin used 53.35° N, 6.26° W. London used 51.5° N, 0.1° W. Each transfer covered one complete field. For a new date, use `oxinwp discover metie` to choose an available run.

## Finnish server-side subsets

The [FMI queries](sources.md#finnish-forecast-grids) requested a single native GRIB2 field at forecast hour 6, first with automatic cropping and then with `--region full`. Each generated field took one data request. The HARMONIE point was 60.17° N, 24.94° E. Both marine points were 59.65° N, 24.5° E.

| Model and run | Full grid bytes | Cropped bytes | Full / cropped value |
| --- | ---: | ---: | --- |
| HARMONIE 2026122000 | 3,170,442 | 24,651 | 276.55 / 276.55 |
| NEMO 2026121912 | 226,823 | 9,875 | 7.0000005 / 7.0 |
| WAM 2026122000 | 422,425 | 16,318 | 0.554 / 0.55399996 |

## Sparse GRIB2 reads

On 20 December 2026, the 0.9.0 CLI compared sparse field reads with the ordinary GRIB reader. Each comparison matched all returned metadata, grid coordinates and values. The three Japan rows are separate requests for fields within the same physical message. The file contains 552 fields.

| Forecast and site | Selected field | Ordinary GRIB bytes | Sparse bytes | Sparse data requests |
| --- | --- | ---: | ---: | ---: |
| MSM pressure, Tokyo | 1 | 50,522,465 | 230 | 3 |
| MSM pressure, Tokyo | 2 | 50,522,465 | 390 | 4 |
| MSM pressure, Tokyo | 4 | 50,522,465 | 710 | 6 |
| WIS2 Italy, Rome | 1 | 819,847 | 230 | 3 |
| UK WIS2, Manila | 1 | 65,523 | 4,286 | 4 |
| PMLGEFS member 30, Manila | 2 m temperature | 3,244,679 | 129,962 | 4 |
| 557ww, Manila | Mean surface pressure | 552,511 | 231 | 3 |

```sh
oxinwp grib msm -r 2026121800 -p pressure --message 1 --lat 35.68 --lon 139.69 --sparse --max-bytes 1024
```

The command took a median of 0.419 seconds across five separate processes (0.396–0.540 seconds). A single earlier read of the full message took 4.54 seconds. The two timings used the same run and site at different times. They include network and process startup, so they do not establish a general speed ratio. Data byte counts exclude HTTP overhead, run discovery and separate index transfers. The [sparse reader](../src/grid/sparse.rs) uses the bitmap to map missing cells to null and count the encoded values preceding each requested point. Reading the full bitmap explains most of the transfer for PMLGEFS.

## NOAA regular grids

The [13 coastal and Great Lakes reads](ofs-reads-2026-12-20.csv) used 3,522,560 data bytes in total. Each read returned a finite temperature from depth index zero. The source objects total 5,063,210,968 bytes. To repeat a row, pass its model, run, lead, latitude and longitude to the following command.

```sh
oxinwp nc leofs -p regulargrid -r 2026121900 -f 0 --field temp --select Depth=0 --lat 42.1 --lon -81.4 --max-bytes 500000
```

| Query | Full coordinate scan | Local coordinate check | Local check and direct value |
| --- | ---: | ---: | ---: |
| Lake Erie temperature, 42.1, −81.4 | 7,438,336 B | 2,916,352 B | 278,528 B |
| San Francisco Bay water level, 37.8, −122.48 | 3,751,936 B | 966,656 B | 245,760 B |
| Chesapeake Bay temperature, 38.5, −76.35 | Exceeded 8 MiB cap | 3,096,576 B | 262,144 B |

The selections matched across all successful paths. The San Francisco Bay water level was missing at the chosen cell. The temperature survey used a different site in that bay. The [coordinate reader](../src/netcdf/coordinates.rs) checks the file's local 3 × 3 coordinates and uses spherical distance. For selections of up to 32 elements in unfiltered HDF5 chunks of at least 64 KiB with a supported v1 index, the [data reader](../src/netcdf/indexed.rs) locates numeric values directly inside the chunk. The usual masking, scaling, range budget and validator checks still apply.

## GRIB point lookup and compressed reads

The Prague test used the 18 December 2026 00 UTC Central Europe ALADIN run, temperature at 850 hPa, and a target of 50.08° N, 14.43° E. The CLI read 1,572,864 bytes from a 52,841,966-byte bzip2 file in two requests. That saved 97.0% of the data bytes. A separate calculation with pyproj 3.7.2 projected the site relative to the encoded first cell using a 6,367,470 m sphere, a 46.244° standard parallel, a 17° central meridian and 2,325 m steps. Both methods selected zero-based column 507 and row 493. Direct extraction of the 12-bit integer at that offset gave 1329. The reference value of 267.630126953125 plus 1329 × 2⁻⁷ equals 278.012939453125 K, matching the returned float32.

On that same 1053 × 837 field, the median in-memory time to locate and read one cell was **6.20 µs** with direct packed access and **6,949.20 µs** with a full field decode. A second run measured **9.30 µs** and **7,631.00 µs** respectively. The 0.8.0 rerun measured **8.90 µs** for the direct path and **9,460.20 µs** for full decoding. The [timing check](../src/grid/remote.rs) alternated the two paths, discarded a warmup pair and compared the results of 31 pairs per run. It includes projection and index lookup. It excludes network, bzip2 decompression, GRIB file indexing and process startup. The [packed reader](../src/grid/packed.rs) checks bit widths 0 through 64 against full decoding in tests. Performance depends on field size, packing and how many points are needed.

Set `OXINWP_ALADIN_RUN` to a currently available RFC 3339 cycle such as `2026-12-18T00:00:00Z` before running the timing check. This is a rolling provider.

```sh
cargo test --release --locked -p oxidize-nwp --lib time_packed_cell -- --ignored --nocapture
```

| Product sampled | Run UTC | Selection | Data bytes | Object bytes | Value |
| --- | --- | --- | ---: | ---: | ---: |
| ALADIN surface | 2026121800 | Prague, message 2 | 2,621,440 | 59,045,649 | 274.13403 K |
| ALADIN pressure | 2026121800 | Prague, 850 hPa, message 1 | 1,572,864 | 52,841,966 | 278.01294 K |
| ALADIN Czechia | 2026121800 | Prague, message 1 | 1,572,864 | 13,595,458 | 273.8247 K |
| HIRLAM surface | 2021010100 | Prague, message 1 | 6,927,979 | 381,038,845 | 269.40518 K |
| HIRLAM pressure | 2021010100 | Prague, message 1 | 6,927,979 | 4,191,427,295 | 209.28185 K |
| SILAM global | 2026121800 | Helsinki, O3 at 01 UTC | 766,670 | 37,073,614 | 12.90625 µg/m³ |
| FourCastNet v1 | 2021010100 | Manila, t2 at +6 h | 4,456,448 | 2,849,392,513 | 298.50085 K |

These are representative reads of the [new provider files](sources.md#central-europe-and-finland). They exclude network headers and catalog discovery. Each run used a separate CLI process.

For these same initializations the resolver produced 251 distinct file URLs across the two ALADIN grids, HIRLAM and SILAM. Comparing them against `discover` returned exact sets for the regional surface (35), regional pressure (119), Czech surface (31), HIRLAM surface (19), HIRLAM pressure (7) and SILAM global (40) files. This check compared object names without transferring their contents.

## ERA5 and Pacific Island point reads

On 21 December 2026, all [353 time-dependent weather arrays](arco-checks-2026-12-21.csv) in the [five ERA5 stores](sources.md#era5-hourly-archives) returned a Blosc header for a January 2025 chunk. Each probe compared the encoded size with the HTTP range length and the decoded size with the declared chunk shape and dtype. The header check used 16 payload bytes per object.

Each array was then sampled using a 1,000,000-byte limit. The first pass at 14.6° N, 120.98° E returned 302 finite values and 51 nulls, including many marine variables. All 51 returned finite values at 15° N, 128° E. The CSV records one successful sample per array with the actual cell, time, field value and byte counts. The 353 selected reads totalled 137,249,272 bytes including metadata and coordinates. Their compressed field chunks totalled 1,790,375,141 bytes. The largest point request used 644,872 bytes. These totals exclude the first 51 null results and the header checks.

To repeat a subset, pass one or more store names. The following checks seven fields against the recorded times, coordinates, chunks and values. It writes no data files.

```sh
python tools/check_zarr.py target/release/oxinwp.exe arco-era5-moisture
```

For the following six reads, an independent NumPy coordinate lookup and Numcodecs Blosc decode reproduced every value exactly. The location was 14.6° N, 120.98° E. Initialization was 1 January 2025 at 00 UTC for the analyses and 06 UTC for the 12-hour forecast. The regular grid selected 14.5° N, 121° E. Exhaustive distance comparison across 542,080 N320 points agreed with the reader's row search at index 204910.

| Store | Field | Encoded field chunk (bytes) | Field bytes read | Total bytes including metadata and axes |
| --- | --- | ---: | ---: | ---: |
| `arco-era5` | `2m_temperature` | 2,343,882 | 298,422 | 437,219 |
| `arco-era5` | `temperature`, 850 hPa | 84,926,263 | 303,325 | 442,217 |
| `arco-era5-ml` | `temperature`, level 137 | 25,660,210 | 299,727 | 391,557 |
| `arco-era5-sfc` | `t2m` | 1,037,746 | 250,421 | 478,447 |
| `arco-era5-fc` | `tp`, hour 12 | 658,740 | 135,313 | 266,873 |
| `arco-era5-moisture` | `q`, level 120 | 1,226,539 | 296,797 | 410,366 |

For [PacIOOS](sources.md#pacific-island-forecasts), all 196 products in 30 run collections returned NetCDF signatures for the 19 or 20 December 2026 runs. A [second pass](pacific-points-2026-12-21.csv) read one finite point per product with the NetCDF Subset Service. All timestamps and requested depths matched. Single-cell OPeNDAP queries to the same runs reproduced all 196 values after conversion to float32. Sites were selected to avoid masks. In the northwestern Hawaiian Islands, three wave component fields were missing at the grid centre. The repeat used 26.95° N, 193.25° E.

The selected NetCDF responses totalled 3,884,348 bytes. The sum of the reported full one-field, one-time response sizes was 209,337,256 bytes. For 3-D fields this includes all depths, while the point reads requested 1 m. The comparison includes both horizontal and vertical subsetting. It excludes failed attempts, site selection and source discovery. These are payload measurements for dated samples. Timing depends on the provider and network.

## WeatherBench point reads

```sh
oxinwp zarr fuxi/2020-1440x721.zarr --field 2m_temperature --lat 14.6 --lon 120.98 -r 2020010100 --select prediction_timedelta=0..3 --json -j 4
```

This query selected four times at 14.5° N, 121° E from one compressed object of 144,511,480 bytes. The uncompressed array chunk is 249,177,600 bytes. Ten HTTP responses supplied 1,148,947 bytes including metadata and axes, a 99.2% reduction compared with downloading the encoded object. A one-time selection at +6 h needed 290,954 bytes. Independent reads with Python NumCodecs and NumPy decoded the four selected Blosc blocks and agreed with all four float32 values. The 100,000-byte limit rejected the request before the selected blocks were fetched.

Four timed pairs alternated the order of the two commands after a warm-up pair. Each invocation started a fresh process. The output matched byte for byte, including transfer counts.

| Maximum concurrent transfers | Seconds | Median |
| --- | --- | ---: |
| 1 | 4.9280, 4.7081, 5.0837, 4.3338 | 4.8181 s |
| 4 | 3.1289, 4.5528, 3.6965, 1.4106 | 3.4127 s |

The median fell by 29% in this small network test. This compares two settings of the same executable. Actual latency varies. A separate three-member GenCast query read 914,383 bytes including coordinates. For a reforecast initialized nominally on 4 January 2016, the first three hindcast members of the year axis resolved to 4 January 1996, 1997 and 1998.

The [store checks](zarr-checks-2026-12-19.csv) list 200 WeatherBench paths across 26 folders, including alternate grids, derivatives and climatologies. Of those paths, 189 returned finite samples across 25 folders. These successful queries accounted for 60,927,600 response bytes across field objects totaling 3,432,365,472 bytes. Four weekly or biweekly ERA5 datasets returned null for index zero and were sampled again at time index 31. Seven paths had no consolidated metadata, one lacked a forecast lead coordinate and three returned HTTP 404 for the selected field object. Missing objects were left unresolved. The checks used 14.6° N, 120.98° E and index zero on other non-spatial dimensions. The checks exercise a representative field per store. Use `python tools/check_zarr.py target/release/oxinwp.exe fuxi gencast` on Windows to repeat a subset. Run without folder names to check the complete list.

## Automation and interoperability

The initial 19 checks passed locally. The [latest provider sweep](#live-coverage-checks) covers 144 cases. A deliberately absent GFS inventory pattern caused the expected nonzero status. A watcher saved a 867,960-byte GFS temperature field from a 498,036,541-byte file. Restarting with the same query verified the receipt and retained the full byte budget.

PyArrow read 14,355 rows from each of the Arrow IPC and Parquet exports for a 117–125° E, 11–18° N GRIB subset. Both tables matched exactly and all eleven columns agreed with CSV to its printed precision. A GFS 2 m temperature query for 1 January 2025 at 03 UTC returned 301.7543 K through both Python and the local HTTP API. The 850–500 hPa shear magnitude from the same run was 9.7119 m/s. See the [commands and limitations](workflows.md).

## Forecast comparisons

```sh
oxinwp compare -m ncep_gfs013,cma_grapes_global,ecmwf_ifs025,ecmwf_ifs --lat 14.6 --lon 120.98 -r 2026121900 --json -j 1
oxinwp compare -m ncep_gfs013,cma_grapes_global,ecmwf_ifs025,ecmwf_ifs --lat 14.6 --lon 120.98 -r 2026121900 --json -j 4
```

Each invocation used a fresh process and client. Timing covered process startup, run manifests, OM range reads, decompression, grid selection, alignment and JSON output. A warm-up pair was discarded. Five timed pairs alternated the order of the two commands. Standard output matched byte for byte across all invocations.

| Maximum concurrent transfers | Timed runs in seconds | Median |
| --- | --- | ---: |
| 1 | 4.3648, 3.7331, 3.6662, 4.5744, 3.8722 | 3.8722 s |
| 4 | 1.4933, 1.2944, 1.2889, 1.2821, 1.2856 | 1.2889 s |

This was a **3.00× speedup** on this four-source workload. A previous run measured 2.85×. The comparison included 145 valid times with two or more finite forecasts. A further 64 times had insufficient coverage. The four objects totalled 1,259,499,464 bytes. Each invocation received 19,809 bytes of OM data over 12 range requests, plus four JSON manifests.

```sh
oxinwp compare -m 'ecmwf_ifs_europe_ensemble#0..50' -r 2026121900 --lat 51.5 --lon -0.1 --above 8 --json
oxinwp compare -m 'ecmwf_aifs_europe_ensemble#0..50' -r 2026121900 --lat 51.5 --lon -0.1 --above 8 --json
oxinwp history copernicus_era5 -v temperature_2m --start 2021010100 --end 2021010103 --lat 14.6 --lon 120.98 --json
```

| In-memory selection | Values | OM requests | OM bytes | Full object bytes |
| --- | ---: | ---: | ---: | ---: |
| European IFS ensemble, 51 members × 145 steps | 7,395 | 3 | 10,836 | 968,598,344 |
| European AIFS ensemble, 51 members × 61 steps | 3,111 | 3 | 7,387 | 45,333,824 |
| ERA5, four hourly steps | 4 | 3 | 7,982 | 4,242,434,928 |

The ensemble reader groups consecutive member tiles into one data range when each tile holds the complete time axis. It reads the trailer and offset pages separately. The byte counts cover successful data ranges only. Requests for manifests and directory listings, HTTP headers and any retries are additional. No forecast files were saved by these commands.

## In-memory GRIB reads

```sh
oxinwp grib gfs -r 2025010100 -f 3 --source aws -s ':(TMP:2 m above ground|[UV]GRD:10 m above ground|HGT:500 mb):' --points examples/locations.json --max-bytes 3561191 --json
oxinwp grib gfs -r 2025010100 -f 3 --source aws -s ':(HGT|TMP|RH|UGRD|VGRD):(500|700|850) mb:' --lat 14.6 --lon 120.98 --profile --max-bytes 12824551 --json
oxinwp grib icon-2i -r 2026121800 --message 2 --lat 44.50 --lon 11.34 --json
oxinwp grib ifs-01 -r 2026121800 -p oper-sfc -s ':2t:' --lat 14.6 --lon 120.98 --json
```

| Selection | GRIB bytes | Object bytes | Data requests |
| --- | ---: | ---: | ---: |
| GFS, four fields at five sites | 3,561,191 | 534,316,976 | 3 |
| GFS, 15 fields at three pressure levels | 12,824,551 | 534,316,976 | 6 |
| ICON-2I, second message including skipped header | 1,158,465 | 84,566,777 | 3 |
| IFS 0.1°, 2 m temperature | 1,364,845 | 79,664,603 | 1 |

Both GFS queries succeeded at the exact byte limit. The parsed JSON fields and profile matched those from the corresponding local subsets, including the grid coordinates and times. The first query transferred 0.67% of the full GRIB payload. Inventory retrieval is additional. None of these reads created a data file.

The first command ran with `-j 1` and `-j 4` in alternating order. Each timed run used a new process with retries disabled. After one warm-up pair, all 20 samples agreed with the local reference across five pairs. The time includes startup, inventory retrieval, data transfer, decoding and JSON output.

| Maximum concurrent transfers | Times in seconds | Median |
| --- | --- | ---: |
| 1 | 3.9376, 4.9313, 3.7986, 4.7535, 4.8752 | 4.7535 s |
| 4 | 3.3818, 3.3976, 3.4857, 3.2915, 3.4020 | 3.3976 s |

The median speedup was **1.40×** for this query. Its three disjoint ranges limit effective concurrency to three.

The AIFS `enfo-ep` inventories for 18 and 19 December at 00 UTC, leads 240 and 360, each had three sections with relative offsets. The rebased section starts matched all twelve GRIB headers and the total lengths matched all four objects. On the 18 December 240-hour file, a probability field in the second section took 99,442 bytes and a spread field in the third took 494,894 bytes. The additional header checks used 48 bytes per uncached inventory.

## Native ICON coordinates

The [52 coordinate checks](native-checks-2026-12-19.csv) compare sparse latitude-band lookups with an independent exhaustive nearest-cell search over the mesh directions. All selected column IDs matched. The cases include Berlin, Manila, Sydney, the date line and points near both poles. Grid index payloads ranged from **400 to 1,072 bytes** per query across the five meshes.

```sh
oxinwp om-read dwd_icon_d2_native -v temperature_2m -r 2026121909 --lat 52.52 --lon 13.405 --steps 0..1 --max-bytes 5491 --json
oxinwp compare -m dwd_icon_d2_native,dwd_icon_d2_ruc_native -r 2026121909 --lat 52.52 --lon 13.405 --json
```

The first command selected column 182981 and read 4.6 and 5.3 °C. The forecast used 4,659 bytes in three requests. The mesh lookup used 832 bytes in eight requests. A 5,490-byte limit failed. The comparison reused the same mesh lookup across both runs, charging 832 grid bytes once. A concurrent reader can report that cost on either column. Manifests and HTTP overhead are separate.

## Transfer benchmark

```sh
cargo run --release --locked --example benchmark
```

The [benchmark](../examples/benchmark.rs) requests seven fields from the same AWS GFS 0.25° file initialized on 1 January 2025 at 00 UTC, lead 3 h. The index resolves to six disjoint ranges containing **6,332,527 bytes** of the 534,316,976-byte GRIB object. The index and HTTP overhead are additional. The selection is 1.19% of the full GRIB payload.

Each timed download starts with a new client and a cold inventory cache. The timer covers index retrieval and parsing, streaming the selected ranges to disk, checking GRIB framing, hashing the output and writing the receipt. Client construction is outside the timer. The benchmark alternates which mode goes first, discards the first pair, then takes the median of five runs per mode. Each completed download is followed by a separately timed offline cache read with a full checksum.

| Mode | Timed runs in seconds | Median |
| --- | --- | --- |
| One transfer | 6.281, 7.416, 5.804, 6.203, 4.832 | 6.203 s |
| Four concurrent transfers | 4.096, 3.450, 3.485, 3.588, 3.767 | 3.588 s |
| Verified cache | 10 local reads | 21.21 ms |

Four concurrent transfers produced a **1.73×** speedup on this workload. Each output had the same BLAKE3 checksum.

```text
cd3485da7fb2bbbe8d0726b4038d7b559cae0ddb98295ecf9bb1c7a51db0d9d7
```

The benchmark requests about 76 MB of GRIB data across all rounds. For a single selection, preview the ranges without requesting their contents.

```sh
oxinwp plan gfs -r 2025010100 -f 3 --source aws -s ':(TMP:2 m above ground|[UV]GRD:10 m above ground|HGT:500 mb|RH:700 mb|VVEL:850 mb|TMP:300 mb):'
```

## Sampling benchmark

```sh
oxinwp fetch gfs -r 2025010100 -f 3 -s ':(TMP:2 m above ground|[UV]GRD:10 m above ground|HGT:500 mb):' -o manila.grib2
cargo run --release --locked --example locations -- manila.grib2
```

The [local benchmark](../examples/locations.rs) compares five independent calls to `grid::sample` with one `grid::sample_many` call using [five locations](../examples/locations.json). It checks every row, column, site ID and value. The four-field file contains 3,561,191 bytes. Alternating order and discarding one warm-up pair, the medians over five runs were **184.80 ms** for separate calls and **37.80 ms** in one pass, a **4.89×** speedup. Shared decoding accounts for most of the work saved.

## In-memory point reads

For each row below, two Windows builds requested the same variable and coordinates (14.6° N, 120.98° E). The first requested individual 128 KiB pages. The second merged consecutive pages needed by a single read into ranges up to 8 MiB. Output values and received payload bytes were identical. Each time is a single observation with network variability. The request counts describe these specific layouts.

| Query | Data object requests | Payload | Time before and after |
| --- | ---: | ---: | ---: |
| Aurora `t2`, 18 Dec 2026 00 UTC, `time=1..3` | 41 → 6 | 5,328,576 B | 12.50 → 6.58 s |
| ERA5 `VAR_2T`, Jan 2025, `time=0` | 35 → 23 | 4,488,350 B | 9.39 → 7.86 s |
| UK Met Office `air_temperature`, 18 Dec 2026 00 UTC | 8 → 8 | 1,034,978 B | 3.04 → 3.02 s |

The Aurora object was 4,711,075,520 bytes. Only 0.113% of that payload was transferred. The [query examples](sources.md#remote-reads) include all three commands. The data stays in memory.

Additional [NASA point queries](sources.md#nasa-forecasts-analyses-and-seasonal-ensembles) used the same location. Byte counts exclude discovery probes. GEOS-FP and GEOS-CF returned the midpoint of the first averaging interval. The seasonal reader tried both published extensions and obtained a finite height from each of the November and December 2026 NMME issues.

| Forecast | Field | Range requests | Payload | Object bytes |
| --- | --- | ---: | ---: | ---: |
| GEOS-FP, 18 Dec 00 UTC | `T2M` | 5 | 1,459,303 | 48,776,295 |
| GEOS-CF, 18 Dec 09 UTC | `O3` | 3 | 1,064,185 | 6,700,281 |
| GEOS-S2S SubC, 12 Dec, two days | `T2M` | 5 | 2,621,440 | 82,188,032 |
| GEOS-S2S NMME, Nov, first time | `z500` | 3 | 1,276,141 | 9,402,605 |
| GEOS-S2S NMME, Dec, first time | `H` | 2 | 1,179,648 | 2,116,578 |

The CPTEC WAVEWATCH III example read a control file and bytes 303018948 through 303018951 of a 5,793,253,752-byte object. An independent big-endian float read agreed with the CLI wave height of 2.2269974 m. Two BRAMS pressure values also agreed with independent little-endian reads. The wave batch preview grouped 41 forecast hours into that one object and flagged the default byte limit. A GFS temperature preview for 0, 3 and 6 h on 1 January 2025 at 00 UTC reported 2,592,236 bytes. Neither preview created its destination.

## Time-based reanalysis

The [NOAA reanalysis examples](sources.md#noaa-reanalysis) use server-side point selection. A direct file read for two times in the 1900 20CR v3 temperature file exhausted a 6,000,000-byte cap during NetCDF index and data access. The time-based query below returned three values, coordinates and timestamps in one 1,972-byte response. It also succeeded with `--max-bytes 1972`.

```sh
oxinwp reanalysis 20cr --field air --lat 14.6 --lon 120.98 --start 1900010100 --end 1900010106
oxinwp reanalysis 20cr --field air --lat 14.6 --lon 120.98 --start 1980123118 --end 1981010106
```

The second query crossed the transition between two archive directories, reading five values from two files using 3,928 bytes. A separate NCEP/NCAR query crossed the boundary from 2024 to 2025. An independent `netCDF4` decode agreed with all **43** values, timestamps, levels and coordinates in five checks. These covered 20CR temperatures, two NCEP/NCAR 850 hPa temperatures, two 17-level profiles, three NARR temperatures and one GODAS sea surface height. This comparison tests response decoding. It does not assess the accuracy of the underlying reanalyses.

## Independent numerical checks

For both European ensembles above, all 10,506 temperatures agreed with `omfiles` 1.2.0 using relative tolerance 0.000001 and absolute tolerance 0.00001. The 10th percentile, median, 90th percentile, mean, range and percentage strictly above 8 °C agreed with independent NumPy calculations at every step. The reported cell indices for five European sites on each of O1280 and N320 matched an exhaustive spherical distance search using SciPy Legendre roots and the [ECMWF latitude table](https://confluence.ecmwf.int/spaces/UDOC/pages/108117223/N320).

Separate OM checks matched 876 values in a local Czech forecast and 1,543 values across 15 remote selections. Archive comparisons matched 31 values from ERA5, WeatherNext 2, KMA GDPS and GloFAS, including a leap-year boundary and a split between numbered files. Six weekly EC46 and seven monthly SEAS5 cloud-cover anomalies agreed with their dated forecast timestamps and values. The [offline OM tests](../tests/om.rs) cover local and remote decoding, embedded times, file changes, invalid ranges, metadata and byte limits.

The NetCDF reader matched all 39 tested values from the Python `netCDF4` reader. The checks covered one UK global temperature, three MOGREPS-G members, one GIOPS ice concentration, a 4 × 7 UKV temperature window and six NWM reservoir inflows. The [NetCDF tests](../tests/netcdf.rs) construct a classic file with packed temperature, missing values, a date axis and a field spanning two remote pages. They also check invalid selectors, transfer limits, rejected ranges and changed objects.

Nearest-cell results were checked against ecCodes 2.50.1 on six fields. All six matched cell coordinates to within 0.0001 degrees after longitude normalization. The largest absolute difference between the JSON value and the reference value was about 0.000063 in the source units. The reader returns single-precision grid values.

| Product | UTC initialization | Lead | Location | Fields |
| --- | --- | --- | --- | --- |
| GFS 0.25° | 2025-01-01 00 | 3 h | 14.60° N, 120.98° E | 500 hPa height, 2 m temperature, 10 m U and V |
| HRRR CONUS | 2025-01-01 00 | 1 h | 40.75° N, 111.85° W | 2 m temperature |
| IFS 0.25° | 2026-12-18 00 | 0 h | 14.60° N, 120.98° E | 2 m temperature |

The automated [grid tests](../tests/grid.rs) use synthetic 2 × 2 GRIB1 and GRIB2 messages with known values. They cover cell lookup, bitmaps, missing coverage, statistics, multi-site sampling, unit conversions, compressed streams and rejecting ambiguous vertical profiles. The [HTTP tests](../tests/http.rs) use a local server to exercise out-of-order responses, wrong byte ranges, changing objects, mirror-specific indexes, limits, retries and cache corruption.

## Regional NetCDF reads

On 19 December 2026 the Windows release CLI read `temp` at the first time index of the 18 December 00 UTC [MeteoGalicia](https://thredds.meteogalicia.gal/thredds/catalog/catalog.html) 4 km WRF file. The object was 100,845,813 bytes. All four results, including dimension indices and coordinates, matched the separate queries. An independent NumPy spherical search over the OPeNDAP latitude and longitude arrays selected the same four cells. Temperatures agreed with the OPeNDAP text response to within 0.0001 K.

```sh
oxinwp nc wrf-galicia -r 2026121800 --field temp --select time=0 --points examples/galicia.json --max-bytes 400000 --json
```

| Request pattern | Ranges | Data bytes | Wall time |
| --- | ---: | ---: | ---: |
| Four CLI calls in sequence | 32 | 1,319,892 | 21.47 s |
| One CLI call with four sites | 8 | 329,973 | 5.80 s |

The batch ran first. Each timing includes process startup and live network latency in one trial. File retention limits how long the dated command can be repeated. Omit `-r` to use a newer file. Sites in different chunks can require additional ranges.

For HDF5-backed files, the reader now keeps the first 128 KiB request and uses 16 KiB pages for later reads. It merges adjacent pages needed for one contiguous read. The Sydney test used `tas` at `time=0` for January 2025 at 33.87° S, 151.21° E. Both page sizes selected the same cell and temperature for each of the first two products.

| BARRA2 product | 128 KiB pages | 16 KiB after header | Requests before and after |
| --- | ---: | ---: | ---: |
| R2 | 8,650,752 B | 1,556,480 B | 64 → 69 |
| C2 | 15,466,496 B | 2,473,984 B | 116 → 128 |
| RE2, all 22 realizations | Exceeded 16 MiB limit | 8,585,216 B | 392 after |

Smaller pages reduced transfer size on these files. More HTTP requests can increase elapsed time. RE2 required 392 requests to read one time from a 2,707,417,188-byte object. Separate checks read a native WRF field, AROME Arctic surface temperature and a WMOP ocean temperature. Check the actual cell centre and variable units in each response.

## Direct HDF5 chunk lookup

For small selections on HDF5 v1 chunk trees, the [remote reader](../src/netcdf/indexed.rs) groups cells by chunk, follows the tree to the matching leaf and reads compressed chunks in file order. Other layouts, unsupported filters and unallocated chunks use the general NetCDF reader. Both paths share the transfer cap and work in memory.

The following comparison repeats the same Sydney query as above. Both builds use 16 KiB pages after the header. The returned selections, including coordinates, timestamps and all 22 ensemble members, matched exactly.

| Product | Previous requests | Current requests | Previous bytes | Current bytes |
| --- | ---: | ---: | ---: | ---: |
| BARRA-R2 | 69 | 3 | 1,556,480 | 475,136 |
| BARRA-C2 | 128 | 4 | 2,473,984 | 442,368 |
| BARRA-RE2 | 392 | 18 | 8,585,216 | 2,457,600 |

```sh
oxinwp nc barra-re2 -r 2025010100 --field tas --select time=0 --lat -33.87 --lon 151.21 --max-bytes 4000000 --json
python tools/check_hdf5.py target/release/oxinwp
```

The [offline comparison](../tools/check_hdf5.py) serves a 1.5 MiB fixture from memory over loopback. It checks 3,560 values across 16 selections against Python netCDF4 and NumPy, including missing values, sparse chunks and edge cells. Use a release binary with NetCDF enabled.

## Small GRIB objects and rolling files

For the 19 December 2026 00 UTC UK WIS2 run at hour three, samples near Manila, London, Boston, Sydney, Nairobi and Lima selected six different tiles. Each temperature message used one 65,523-byte range instead of two requests with the same total size. The six values and grid points were identical. Counts exclude separate latest-run probes.

The Cyprus 12 UTC run used 27,438–27,538 bytes for each of the first three messages in the temperature and wind files. Independent spherical Mercator coordinates from PROJ and a separate unpacking of the 12-bit integers agreed on row 47, column 74 near Nicosia. All six values agreed within 0.00004 in source units. Requests for the same calendar day in 2025 failed the reference-time check for Italy and Cyprus.

## Rapid Update Cycle archive checks

All four forecast grids and both analysis grids returned a 2 m temperature for the requested site at 35.2°N, 97.4°W. The tests used the [archive examples](sources.md#rapid-update-cycle-grids) with a 3-hour lead for forecasts and 2010010100 at lead zero for analyses. Row, column, coordinates and temperature matched an independent check for all six. ecCodes 2.46.3 decoded the GRIB1 messages. For grid 130, the installed ecCodes build lacked JPEG 2000 decoding. The check used ecCodes for the grid geometry, Pillow for the JPEG 2000 integers and the reference value and scale factors from each GRIB2 message.

For grid 211, selecting fields 125, 126 and 128 took two data requests totalling 15,627 bytes. The verified output used 15,564 bytes after removing three 21-byte bulletin headings. Separate reads exercised the final open-ended inventory record and message-number lookup. The [Lambert reader](../src/grid/projected1.rs) checks Dx and Dy directly in these GRIB1 files. [Grid definition 3, note 7](https://codes.ecmwf.int/grib/format/grib1/grids/3/) explains why the increment flag does not apply.

## Regional GRIB2 output

On 20 December 2026, seven crops were reopened independently in ecCodes 2.46.3. The check compared each retained value and coordinate to the original messages, including both sides of the date line and the prime meridian. Maximum absolute errors were below 0.000015 K and 0.0000005° respectively. The 39 cells in the rectangular output outside the requested HRRR region were all marked missing.

| Field | Retained cells | Output bytes |
| --- | ---: | ---: |
| GFS, 119–124°E and 12–17°N | 441 | 1,934 |
| GFS, ±1° at the prime meridian, 2°S to 2°N | 153 | 782 |
| GFS, 179°E to 179°W, 2°S to 2°N | 153 | 782 |
| HRRR, 98–96°W and 32–34°N | 4,686 | 19,514 |
| RRFS retrospective, Hawaiʻi | 462 | 2,018 |
| RRFS retrospective, Puerto Rico | 462 | 2,018 |
| RRFS retrospective, Alaska | 171 | 847 |

The [GFS example](../README.md#save-a-regional-grib2-file) used one 863,073-byte payload from a 534,316,976-byte object, plus discovery and inventory requests. The regional file used 1,934 bytes on disk. The same source requested by a direct URL and index produced identical bytes. With highly compressed inputs, [single-precision packing](workflows.md#regional-grib2-output) can increase file size for a large box.

The [GDAS ensemble example](sources.md#rrfs-retrospective-periods-and-gdas-ensemble-files) read a 2 m temperature from member 80 at the 3-hour lead on 19 December 2026 at 00 UTC. Eight range requests transferred 2,752,512 bytes from the 276,685,730-byte NetCDF file, including metadata. The response placed the grid cell at 14.873126°N, 120.9375°E with a temperature of 305.7381 K. A separate run with a 2,000,000-byte cap stopped at the configured limit.

## Seasonal point reads

The [NCEI examples](sources.md#seasonal-forecasts) read eight 500 hPa geopotential heights near 14.6° N, 120.98° E. The test selected indices 0 through 7 on the time axis of each classic NetCDF file. For sparse series with one varying dimension, at most 512 values and a stride of at least 128 KiB, the reader can fetch the selected cells directly. Each cell still uses the source type, missing value and scale rules. The client checks the object size and validator across ranges and enforces the byte cap before issuing the cell requests.

| File | UTC run | 0.12.0 payload bytes | 0.13.0 payload bytes |
| --- | --- | ---: | ---: |
| CanCM3 | 2019010100 | 1,163,148 | 245,672 |
| CanCM4 | 2024010100 | 1,292,140 | 243,596 |
| CCSM4 | 2024010100 | 1,292,988 | 244,444 |
| CFSv2 | 2025020100 | 1,170,204 | 252,728 |
| GEM-NEMO | 2024010100 | 1,290,644 | 242,100 |
| GEOS-5, older directory | 2018090109 | 1,298,640 | 250,096 |
| GEOS-5 | 2025010109 | 1,298,640 | 250,096 |
| **Total** | | **8,806,404** | **1,728,732** |

All 56 values, numeric coordinates and validators matched. These are response payloads including metadata, excluding HTTP headers. The total fell by 80.4%. The seven files represent six forecast systems. A separate check requested 16 bytes from each of 78 seasonal variable files, using the highest numbered member at each sample run where applicable. All 78 responses had a NetCDF signature. The check did not decode every variable.

For CCSM4 the two Windows release binaries read the same URL four times each on 20 December 2026. Each pair reversed the order from the previous pair. The test used fresh processes, one allowed retry per transfer and a 2,000,000-byte payload limit. The median elapsed time fell from 4.132 s (4.490, 3.978, 4.262, 4.002 s) to 2.944 s (3.181, 2.913, 2.975, 2.865 s). An earlier attempt with retries disabled stopped on a failed request. Provider caching, concurrent traffic and network latency affect these measurements.

```sh
oxinwp --json --retries 1 nc https://www.ncei.noaa.gov/oa/prod-model/north-american-multi-model-ensemble/access/ccsm4/2024/g500_day_ccsm4_20240101_r1i1p1_20240101-20241231.nc --max-bytes 2000000 --field g --lat 14.6 --lon 120.98 --select TIME=0..7 --values
```

The [GEFS batch example](workflows.md#batch-downloads) estimated 604,952 data bytes and saved exactly that amount across eight files. An offline preview verified all eight receipts and reported zero new bytes. The shared valid time selected four of those files, all cache hits. Separate remote reads decoded the first and second messages in each of the five Eta grids, a NAM and a GFS temperature field and one 2.5° GEFS pressure field. At 39.1° N, 94.6° W, all ten Eta samples agreed with ecCodes 2.46.3 within 0.002° for coordinates and either 10⁻⁶ relative or 10⁻⁷ absolute error for values. A second eight-file batch using the 2.5° B grid selected the 00 and 12 UTC runs and leads 90 and 102. Its payload was 120,222 bytes, matching its preview.

## Station and archive reads

On 20 December 2026, the first GDEX sweep reached 63 of the 72 new products. The server returned HTTP 429 for nine. All nine responded on individual retries. The runs and product IDs are in the [grid results](grid-checks-2026-12-19.csv). A successful probe establishes that the object responded, independently of whether a particular decoder can read it.

Fourteen in-memory GRIB reads returned finite values at the nearest cell to 39.1° N, 94.6° W. They covered FNL in both GRIB editions, GDAS Final and surface flux, both GFS files, six CORe products and the first message of two tar members. The CFSR read transferred 245,902 of 1,501,634,048 bytes. CFSv2 used 76,728 of 108,605,440 bytes. Neither wrote a member to disk.

For independent checks, ecCodes gave the same FNL and GDAS sample values. The 3,072-column GDAS Gaussian grid uses an exact longitude step of 360° / 3,072. The encoded increment has microdegree precision. The reader uses the exact global spacing when the stored step and endpoint both match within rounding precision. Its sample at 39.069311° N, 94.5703125° W was 283 m. For the two JPEG 2000 fields, the installed ecCodes library could read the geometry and packing metadata but lacked a JPEG decoder. An independent Pillow decode and GRIB scale calculation gave 102,882.60 Pa and 102,378.88 Pa. The Rust results agreed within 0.003 Pa.

The following IFS samples used 14.6° N, 120.98° E on 1 January 2025. Each small selection needed one server-side DAP2 response. Totals include the file metadata, coordinates and final file version check. A dash means the direct HDF5 selection exceeded the test's memory or transfer limit.

| Product | Selection | File bytes | Direct HDF5 bytes | With DAP2 |
| --- | --- | ---: | ---: | ---: |
| `an.pl` | T, first two levels | 394,741,991 | — | 166,334 |
| `an.sfc` | VAR_2T, first two times | 66,647,562 | 3,126,794 | 194,273 |
| `fc.sfc` | VAR_2T, two runs and two hours | 65,947,840 | — | 166,339 |
| `toga.fc.sfc` | TP, 12 UTC | 12,329,427 | 12,329,427 | 156,356 |

Both paths returned identical coordinates and values for the surface analysis and TOGA precipitation. They used matching file validators. The pressure analysis stores 25 levels of 2,560 × 5,120 float32 samples in one compressed chunk. A full inflate would take 1,310,720,000 bytes. The subset returned 258.5792 K and 256.9409 K under a 500,000-byte cap.

The station check used KORD at 00 UTC on 1 January 2025 for GFS, HRRR, NAM, NAM4KM and RAP. It used 18 December 2026 at 00 UTC for RRFS, 1 January 2012 at 00 UTC for RUC and 3 March 2014 at 03 UTC for SREF. The SREF inventory contained 21 members and their mean, each with 85 hours. Independent plain-text parsing and ZIP extraction in Python agreed on 11,190 native values including missing cells across 21 reads. Several requests needed retries. Ten later forecast hours landed in the estimated window on the second request. A local test exercises gap filling when the estimate misses.

| KORD sample | Previous sequential bytes | With estimated offset | Requests with offset |
| --- | ---: | ---: | ---: |
| GFS hour 180 | 638,032 | 76,586 | 2 |
| HRRR hour 18 | 81,920 | 25,975 | 2 |

Both the native and interpolated profiles matched the sequential reads. Hour zero of the same GFS run needed one 8,192-byte request. These figures measure response bodies for specific samples. Network latency and the amount of data needed for other stations vary.

## NAVGEM field archive

All 15 products returned GRIB headers through the [Navy archive](sources.md#navgem-single-field-archive) on 21 December 2026. A separate check compared the resolver's exact filenames with two anonymous public `index.asc` files. All 94 sampled product and variable pairs occurred in the 20 December 2026 00 UTC listing, including accumulated precipitation at hour 12. The 1 January 2025 00 UTC listing had 91 of those pairs. The complete indexes had 17,645 and 2,428 filenames respectively. Filtering for `air_temp` in the CLI returned 1,711 and 195 entries in the same order of dates.

These six GRIB reads selected the nearest point to 14.6° N, 120.98° E. Each returned 14.5° N, 121° E. Each request had a 950,000-byte cap. The table gives raw values as decoded from the provider files.

| Run UTC | Product | Variable | Lead | Bytes | Value |
| --- | --- | --- | ---: | ---: | ---: |
| 2025010100 | 2m | air_temp | 0 | 649,922 | 298.86 |
| 2025010100 | pressure, 500 hPa | geop_ht | 0 | 682,412 | 5904.444 |
| 2025010100 | 10m | wnd_ucmp | 1 | 325,022 | -2.9 |
| 2025010100 | toa | ir_flux_up | 0 | 356,210 | 236.64 |
| 2026122000 | pressure, 850 hPa | air_temp | 24 | 649,922 | 290.7885 |
| 2026122000 | freezing | frz_ht | 0 | 649,922 | 5657.7 |

## Digital forecast and seasonal reads

On 21 December 2026 the NDFD tests parsed first-message metadata for [352 sector and variable combinations](ndfd-checks-2026-12-21.csv) covering 53 distinct elements. Test files were issued in January 2025. The CSV records the WMO key, grid and bytes read during that metadata survey. The 352 reads used 114,000 payload bytes in total. All returned a valid timestamp.

The next test requested the first physical message of each of the 29 NDFD products at the exact issue times in the [catalog sample](grid-checks-2026-12-19.csv). The sparse and full readers agreed on the cell indices and values for all 174 site requests, including 48 missing results. For seven of these products, a separate check compared 42 samples to ecCodes using physical scan indices. The check included a zero-bit Alaska outlook where every cell is missing. Enabling or disabling missing-value management for otherwise identical zero-bit groups is also covered by an offline test.

| Six sites per request | Sparse bytes | Complete message bytes |
| --- | ---: | ---: |
| CONUS temperature | 393,190 | 1,030,151 |
| Alaska temperature | 59,298 | 230,385 |
| Guam temperature | 1,419 | 1,963 |
| CONUS 30-day temperature outlook | 72,572 | 264,253 |
| All 29 products | 1,829,432 | 5,031,395 |

These measurements include the bulletin headers and exclude HTTP headers. The sparse sample used **63.6% fewer payload bytes**. Savings depend on grid packing, requested sites and how much of the file contains missing data. A small bulletin can fit entirely in the header request. Extra requests can make sparse sampling slower on a high-latency link.

To repeat, create a points file with a base latitude and longitude from the table below. Add 0, 0.021, 0.05, 0.11, 0.15 and 0 degrees to the latitude in that order. Give each point a unique ID. The duplicate coordinate checks output order. Run the same command with and without `--sparse` and compare `transfer.bytes`.

| Sector | Latitude | Longitude |
| --- | ---: | ---: |
| conus | 35.22 | -97.44 |
| alaska | 61.22 | -149.9 |
| hawaii | 21.31 | -157.86 |
| guam | 13.5 | 144.8 |
| puertori | 18.42 | -66.09 |
| oceanic | 31 | -140 |

```sh
oxinwp --json grib ndfd -p conus -r 202501010047 --message 1 --points sites.json --max-bytes 2400000 --sparse
oxinwp --json grib ndfd -p conus -r 202501010047 --message 1 --points sites.json --max-bytes 2400000
```

A separate time lookup at 13.5° N, 144.8° E used 1,004 bytes of the 20,220-byte Guam file. With a cutoff of 00:48 UTC it selected the 00:47 issue, message 2, valid at 06 UTC on 1 January 2025. The result was 303.7 K. Downloading the complete file produced 19,220 bytes of GRIB2 with 24 messages after heading removal. Receipt verification passed.

The [CPC survey](cpc-checks-2026-12-21.csv) checked 16-byte headers for 178 NetCDF and 81 GRIB1 files across 82 products. It used the highest configured individual member number for the historical GRIB1 member products. The first CanESM5 member and target at 14.6° N, 120.98° E used 147,456 bytes from a 62,579,520-byte December 2026 file. The seasonal probability example in [the source guide](sources.md#noaa-cpc-seasonal-guidance) returned 0.33794, 0.33282 and 0.32924 for the above, near and below categories. The archive signature checks alone do not establish coverage for every issue, target or member.

## Packed grid reads

On 20 December 2026, one point at column 1, row 1 returned a finite temperature or pressure for each of 43 ARL products under an 8,192-byte limit per command. These small reads used 161,303 payload bytes in total. The selected cell is near the beginning of the packed stream. A cell near the opposite corner can require almost a whole field.

For 20 additional samples a separate Python decoder unpacked entire fields and used pyproj on a 6,371,200 m sphere for projected grids. All 20 matched the Rust prefix reader to 1e-6 relative or absolute value tolerance and 1e-6 degrees at the selected cell. Repeating the same reads with `--verify-field` checked all 20 stored checksums and returned the same values. Cases included both FNL hemispheres, Hawaii, Alaska, Puerto Rico, a 1984 half-hour MM5 record, GEFS member 30 at hour 360 and the last three-hourly GFS quarter-degree forecast. The local MM5 check used only the first two time records.

| Sample | Prefix read, bytes | Full field and checksum, bytes | File size, bytes |
| --- | ---: | ---: | ---: |
| GDAS, level 3 near Manila | 41,438 | 68,676 | 598,888,640 |
| HRRR pressure, level 1 near Kansas City | 1,001,923 | 1,911,233 | 11,149,177,732 |
| MM5 surface pressure near Washington, DC | 5,129 | 6,556 | 749,925,216 |

To compare request concurrency, run this command with `-j 1` and `-j 4`.

```sh
oxinwp -j 4 --json arl gdas-arl -r 2025010100 --field TEMP,HGTS,UWND,VWND --z 1,2,3,4 --lat 14.6 --lon 120.98 --max-bytes 800000
```

After one warm-up per setting, three paired runs alternated the order. With one concurrent request, the times were 5.7301, 6.2308 and 5.9771 seconds. With four, they were 2.9961, 2.8542 and 2.9664 seconds. The median fell from 5.9771 to 2.9664 seconds. The JSON results matched, including the order of all 16 fields, the 18 range requests and the 609,206-byte payload. This is a wall-clock measurement on one network and includes service latency. Each field shares its prefix across all requested sites. A loopback test holds two requests open, replies in reverse selection order and separately changes the file validator.

## Compressed WRF and Japanese archive reads

For `wrf-nardda` at 00 UTC on 1 January 2025, the compressed file size was 57,805,911 bytes and the expanded size was 86,584,436 bytes. At 39.1° N, 94.6° W the land-use category required 65,540 bytes. Wind component U at the first model level required 196,612 bytes. The file supplied latitude without a matching longitude array. A separate Python parser using zlib, big-endian unpacking and pyproj reproduced the mass-grid cell (118, 95) and staggered cell (119, 95) with values 1 and 2.9664089679718018 respectively.

For the three `msm-2011` files at 00 UTC on 11 March 2011, each first-field sample near Tokyo used 230 payload bytes. The hybrid file was 359,718,466 bytes. Independent bit extraction and pyproj matched the cell and value for each sample. For `jma-precip-2011` at 00:30 UTC, the local ecCodes installation lacked product template 4.50008. A separate run-length decoder counted 8,601,600 cells and agreed with the two tested values, 0 and 0.4.

## Station forecasts and Canadian grids

On 21 December 2026 the release CLI read 14 [station products](sources.md#station-guidance). An independent Python comparison parsed the original JSON and XML, compared issue and forecast times, and checked 83,110 numeric, categorical and missing entries. It covered eight US products at KDSM, the Manila MOSMIX-L forecast, three complete station records from the hourly global feed, all 15 sites in a snow issue and three direct ICON files. Each compared value matched. This checks decoding and alignment only.

| Request | Response bytes | Scope |
| --- | ---: | --- |
| MOSMIX-L, 98429, 20 December 21 UTC | 11,392 | 247 hours, 114 fields |
| MOSMIX-S, 21 December 01 UTC | 40,181,310 | 240 hours, 45 fields, 4 requested stations, 8.61 s |
| MOSMIX snow, 21 December 02 UTC | 10,471 | Two stations in one request, 48 hours |
| ICON, 98429, 20 December 12 UTC | 4,424 | 78 hourly steps |
| ICON, same station and run | 2,555 | 31 three-hourly steps |
| GFS MOS, KDSM, 1 January 2025 00 UTC | 22,822 | 21 lead times |

The hourly file expanded to 705,887,573 bytes. The reader streamed that XML through the station selector and checked the compressed entry without writing an expanded file. Requesting four IDs together transferred 75% fewer payload bytes than reading that same file in four separate requests. When looking up a station by distance, the first Python call fetched 299,502 directory bytes. A second lookup on the same client fetched zero directory bytes. A forecast for the nearest station to 14.6° N, 120.98° E (98425) then required 11,563 bytes.

For [Canada](sources.md#canadian-grids), 37 new products passed object probes. The Python wheel also resolved 1,597 filenames matching directory listings, including 1,452 forecast files for December 2026 and 132 hindcast files for January 1990. Filename matches do not establish payload availability for every member.

| 20 December 2026 00 UTC NetCDF request | Selected row, column | Bytes read | File bytes | HTTP requests |
| --- | --- | ---: | ---: | ---: |
| HREPA precipitation at 45.4° N, 75.69° W, ensemble index 0 | 441, 1774 | 226,480 | 347,747,504 | 7 |
| NSRPS-CaLDAS temperature at the same site | 511, 1844 | 4,954,880 | 14,506,752 | 3 |
| OHPS at 46.8° N, 71.19° W | 1826, 2673 | 551,017 | 8,743,017 | 4 |

The indices matched independent pyproj transforms applied to the native axes. The HREPA center also agreed with the file's two-dimensional latitude and longitude arrays within 0.00001°. The OHPS location returned a missing value. A batch of 18 nearby sites used the same 551,017 bytes and returned five water levels, including −0.296875 m at 46.8° N, 71.202° W. The temperature chunk spanned the full spatial field.

The first CanSIPS monthly member for December 2026 used 100,784 bytes. The January–March probability field used 53,331 bytes and its recovered end time was 1 April 2027 at 00 UTC. The first message at month offset 11 of the January 2010 hindcast took 100,246 bytes. These reads selected the nearest cell to 14.6° N, 120.98° E. A separate Python check used ecCodes for grid coordinates and scale factors and OpenJPEG for the packed samples. These three fields and a month-10 precipitation probability agreed at 14.5° N, 120.5° E to within 0.000001 in native units.

## DWD station and grid checks

The 21 December 2026 02 UTC SWSMOS forecast contained 1,857 active stations and 167 forecast hours. The compressed file was 2,289,306 bytes. A separate CSV reader checked all 4,008 entries across 12 fields and two sites, A006 and V689, against the installed Python package. The road directory contained 1,884 IDs. At 54.89° N, 8.91° E both directory lookup and selection from the actual issue identified A006.

The first message in each of two WarnMOS files used 524,288 compressed bytes at 51° N, 10° E. In the 20 December 00 UTC issue the first field was valid 24 hours later. In the 21 UTC extended issue it was valid 168 hours later. Both used a 900 × 900 polar stereographic grid and returned cell (280, 241).

All 17 SNOW4 selections for 20 December at 12 UTC decoded at 13 sites. For the daily snow depth and six hourly water equivalent grids, 91 values matched an independent fixed-width read, including missing cells, 142.1 cm of snow depth and 449 mm of water equivalent. The projected indices matched DWD's [coordinate file](https://opendata.dwd.de/weather/nwp/snow4/grid/). Maximum coordinate differences at the checked sites were below 0.00006°. The daily ZIP was 39,607 bytes and the hourly ZIP was 221,002 bytes. The corresponding unpacked sizes were 4,275,180 and 25,651,146 bytes.

## JPEG 2000 point reads

The [paired benchmark](../tools/bench_jpeg.py) generates a lossless 2,048 × 1,536 field from an integer function. It checks the expected point value from both CLI versions, runs one warm-up per executable, then alternates the order for nine timed pairs. On Windows x86-64 the median CLI time for one point fell from 193.30 ms (0.17.0) to 19.28 ms (0.18.0). Both reported 68. The measurement includes process startup and local file I/O. It covers one synthetic 561,038-byte file and one cell. It does not measure network speed or full-grid decoding.

```sh
python tools/bench_jpeg.py path/to/previous/oxinwp target/release/oxinwp scratch.grib2
```

The benchmark needs NumPy, Pillow with JPEG 2000 support and a new scratch filename. On the Canadian probability and hindcast fields described above, `--sparse` returned 99.975 and 298.4403 using 53,327 and 100,242 bytes respectively. The compressed stream still has to cross the network. The saving comes from avoiding reconstruction and conversion of most of the pixels.

## Nordic and coastal point reads

The following measurements use Windows x86-64 builds on 21 December 2026. Transfer counts include the successful data and metadata reads reported by the client. They exclude HTTP headers, retries, directory lookups and preliminary probes. The server can change chunk boundaries or replace files. See the [archive commands](sources.md#norwegian-hindcasts-and-regional-seas) and [wave commands](sources.md#nearshore-waves-and-surface-conditions).

| Product and run in UTC | Selection | File bytes | Transferred bytes |
| --- | --- | ---: | ---: |
| NORA3 `fp` 2025010100 f003 | Oslo, 2 m air temperature | 979,999,295 | 416,319 |
| NORA3 hourly 2025010100 | Oslo, first 2 m temperature | 19,822,456,182 | 454,006 |
| MET Nordic v4 2025010100 | Oslo, 2 m air temperature | 110,226,884 | 257,679 |
| MET Nordic v3 2023010100 | Oslo, 2 m air temperature | 137,541,844 | 391,583 |
| MET Nordic LTC 2025010100 | Oslo, 2 m air temperature | 120,122,810 | 360,658 |
| NORA10 2010010100 | Oslo, first 2 m temperature | 90,360,745 | 265,129 |
| NORA10EI 2010010100 | 65° N, 2° E, significant wave height | 1,715,776,528 | 393,216 |
| NorKyst v3 2025010100 | 62° N, 4° E, temperature at depth index 0 | 4,626,652,155 | 383,995 |
| Barents EPS 2026122012 | 75° N, 28° E, member 24, temperature at depth index 0 | 465,814,497 | 229,376 |
| TOPAZ5 2026122000 f025 | 81° N, 20° E, sea ice fraction | 201,877,106 | 737,280 |
| AICE v2 2026122012 | 81° N, 20° E, sea ice fraction | 49,544,755 | 1,867,776 |
| NWPS `sju-cg2` 2026122012 | 18.47° N, 66.10° W, GRIB2 message 1 | 81,655,845 | 58,816 |

The Oslo target was 59.91° N, 10.75° E. Version 0.18.0 exceeded the 1,800,000-byte cap for NORA3 hourly and MET Nordic v4. Version 0.19.0 read both under 650,000 bytes. It uses the one-dimensional native axes and, for the MET Nordic files, one constrained DAP2 array request per distinct selection. The two temperatures were 269.538 K and 271.370 K from the respective files.

For the eleven Norwegian datasets, the provider's DAP2 ASCII responses at the selected row and column supplied the stored latitude, longitude and field value. All twelve comparisons, including another NorKyst cell at 60° N, 4° E, agreed within 0.00006 degrees and 0.0001 field units after unpacking. The loss of precision in ASCII output sets a limit on this comparison. Synthetic projection tests also compare against PROJ reference points in both hemispheres.

The [wave footprint checker](../tools/check_nwps.py) compares bounds and cell area with GRIB2 section 3. It reads 192 bytes per grid after cycle discovery. Omit product IDs to inspect all 144 grids. Products on different coasts can have different issue hours.

```sh
python tools/check_nwps.py target/release/oxinwp sju-cg2 hfo-cg3 aer-cg1
```

## NetCDF batch timing

The [point benchmark](../tools/bench_nc_sites.py) generates a two-row grid with 14,400 longitudes and 1,024 sites in a fresh directory. It includes CLI startup, file access, selection, output serialization and process exit. It checks the known cell at every site and compares the complete site reports. The second build checks axis ordering once and uses a binary search on strictly monotone axes. A seam or duplicate coordinate inside the array retains the linear scan.

After a warm-up per binary, seven paired runs alternated the order. With compilation idle, the Windows x86-64 medians were **123.74 ms for 0.18.0** and **16.55 ms for 0.19.0**, a **7.48×** speedup on this fixture. This measures local lookup on long axes. Network time and HDF5 chunk reads can dominate remote work.

```sh
python tools/bench_nc_sites.py path/to/previous/oxinwp path/to/current/oxinwp new-scratch-directory
```

## Hungarian and Slovenian grids

On 21 December 2026 the CLI read the following provider objects in memory. The target was 47.5° N, 19.04° E in Hungary and 46° N, 14° E in Slovenia. Transfer counts exclude run discovery. The values use the units published by each provider.

| Grid | Run UTC | Field and lead | Transferred bytes | Requests | Value |
| --- | --- | --- | ---: | ---: | ---: |
| AROME Hungary | 2026122100 | T2, 0 h | 206,001 | 1 | 281.344 K |
| WRF Hungary | 2026122100 | T at 850 hPa, 0 h | 548,095 | 1 | 279.968 K |
| MEANDER | 2026122107 | T2, 75 min | 224,486 | 1 | 281.247 K |
| FOCUS | 2026122000 | T2, 78 h | 5,808 | 1 | 4.6 °C |
| CHIMERE Budapest | 2026122100 | NO2, 0 h | 2,934 | 1 | 36.979 µg/m³ |
| ALADIN Slovenia | 2026122100 | Surface pressure, 3 h | 450,833 | 2 | 93,916.56 Pa |
| ALADIN Slovenia | 2026122100 | V wind at 10 m, 72 h | 446,337 | 2 | 0.732 m/s |
| INCA hourly | 2026122107 | Temperature at 2 m, message 1 | 1,565,168 | 1 | 279.145 K |

For ALADIN the two requests read the last 16,384 bytes of a 32,020,647-byte ZIP and the missing part of one hourly member. The 3 h read saved **98.59%** of the archive payload. For 72 h the member overlaps the directory window, and the reader reuses the overlap. Both cases check the whole selected member before decoding any field. A fetch of the 3 h member saved 471,280 bytes of GRIB1. An offline read verified its receipt and rejected reuse for a different lead.

The header survey read 249,242 bytes across 159 Hungarian ZIP files. In 45 files, a pressure or height suffix in the product name was absent from the variable name. The reader accepts the full product name in these cases.

A separate CLI check sampled all 159 fields at the Hungarian target. At initialization, 128 fields had finite values. The other 31 returned an explicit missing value. Each of those 31 had a finite value when sampled at forecast hour 24. The reader kept each value at its requested forecast time.

Seven Hungarian selections were checked with Python netCDF4 using the file's grid origin and spacing. Five Slovenian selections were compared with ecCodes 2.46.3, including two half-hourly precipitation messages. For INCA, pyproj computed the nearest Lambert cell independently on a 6,367,470 m sphere. All 12 selections agreed on row and column. GRIB values agreed to a relative tolerance of 10⁻⁷ or absolute tolerance of 10⁻⁸. The NetCDF values matched exactly.

## Multi-site Zarr reads

On 21 December 2026 the CLI returned identical values, times, grid indices and coordinates for all 60 samples in 42 separate site queries and nine grouped queries. The grouped queries used 75% fewer HTTP requests and 76% fewer payload bytes, including metadata and axes. These are transfer measurements. Elapsed time also depends on latency and server load.

| Store and field | Values | Separate requests | Grouped requests | Separate bytes | Grouped bytes |
| --- | ---: | ---: | ---: | ---: | ---: |
| HRRR surface, times 0–2 | 12 | 28 | 11 | 373,893 | 261,264 |
| HRRR analysis | 4 | 24 | 10 | 157,830 | 97,202 |
| HRRR pressure at 850 hPa | 4 | 24 | 10 | 103,574 | 56,192 |
| ERA5 at 850 hPa | 5 | 35 | 8 | 2,172,148 | 728,467 |
| ERA5 at model level 137 | 5 | 35 | 7 | 1,957,785 | 391,557 |
| ERA5 forecast precipitation | 5 | 55 | 11 | 1,334,365 | 266,873 |
| ERA5 surface | 5 | 55 | 11 | 2,392,235 | 478,447 |
| ERA5 moisture at level 120 | 5 | 60 | 12 | 2,051,830 | 410,366 |
| FuXi, times 0–2 | 15 | 45 | 9 | 4,288,465 | 857,693 |
| **Total** | 60 | 361 | 89 | 14,832,125 | 3,548,061 |

For HRRR use Dallas (32.78, −96.80), Denton (33.21, −97.13), Austin (30.27, −97.74) and Waco (31.55, −97.14). Read `2m_above_ground/TMP` in `hrrr` and `hrrr-anl`, and `850mb/TMP` in `hrrr-prs`. Use the [five Philippine sites](../examples/locations.json) for ERA5 and FuXi. Use 1 January 2025 at 00 UTC except for the 12-hour precipitation forecast initialized at 06 UTC that day and FuXi initialized on 1 January 2020 at 00 UTC.

```sh
oxinwp zarr arco-era5 --field temperature -r 2025010100 --level 850 --points examples/locations.json --max-bytes 1000000 --json
oxinwp zarr arco-era5-ml --field temperature -r 2025010100 --level 137 --points examples/locations.json --json
oxinwp zarr arco-era5-fc --field tp -r 2025010106 -f 12 --points examples/locations.json --json
oxinwp zarr arco-era5-sfc --field t2m -r 2025010100 --points examples/locations.json --json
oxinwp zarr arco-era5-moisture --field q --level 120 -r 2025010100 --points examples/locations.json --json
oxinwp zarr fuxi/2020-1440x721.zarr --field 2m_temperature -r 2020010100 --select prediction_timedelta=0..2 --points examples/locations.json --json
```

To reproduce the comparison, replace `--points FILE` with one `--lat Y --lon X` pair per site. Sum `transfer.requests` and `transfer.bytes` for the separate reports. Savings depend on how many chunks and compressed blocks the sites share.

### Timing five ERA5 sites in Python

Run `python tools/bench_zarr_sites.py` with the 0.22.0 wheel installed. The [benchmark](../tools/bench_zarr_sites.py) uses one client, five Philippine cities and 850 hPa temperature at 00 UTC on 1 January 2025. It times the Python calls including HTTP and decoding. It checks complete sample equality outside the timer. Each method gets a warmup and three timed trials with a rotating order. The concurrent method uses five worker threads.

| Method | Requests | Bytes | First run median | Second run median | All six trials median | Range |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Sequential site calls | 35 | 2,172,148 | 8.05 s | 7.39 s | 7.90 s | 7.18–19.53 s |
| Concurrent site calls | 35 | 2,172,148 | 3.12 s | 2.76 s | 2.80 s | 2.31–3.96 s |
| One grouped call | 8 | 728,467 | 1.97 s | 1.61 s | 1.79 s | 1.54–2.11 s |

A provider sweep ran during the first measurement. The repeat followed the sweep. On this connection, grouped reads saved 36% of the median elapsed time compared with concurrent calls and 77% compared with sequential calls. The benefit depends on the sites, chunk layout, network and cache state.

## Japanese and DWD point checks

The [106 point checks](point-checks-2026-12-21.csv) compare the CLI with separate readers on 21 December 2026.

* For 55 daily and 12 recent [JMA values](sources.md#japanese-forecasts-and-daily-grids) near Tokyo, a separate reader parsed the classic NetCDF headers, computed byte offsets from the reported indices, read the packed numbers and applied the file's scale and offset. All agreed within absolute or relative tolerance 1e-10. The CLI read 16,908,288 bytes over the 67 queries. The 12 recent samples cover two cycles and hours 0, 6 and 33.
* For [three DWD wave grids](sources.md#dwd-wave-grids) at 55° N, 7° E, a second reader parsed the GRIB2 grid, bitmap and simple packing. All 39 values agreed within absolute tolerance 1e-5 or relative tolerance 1e-6. Each request read one complete compressed field, totalling 10,481,836 bytes for the 00 UTC cycle on 21 December. A separate check for the preceding 12 UTC cycle read significant wave height through lead 78 for CWAM and EWAM and lead 174 for GWAM.

## Australian archive reads

On 21 December 2026 two Windows release builds read the same [ACCESS](sources.md#australian-forecast-archives) files. Both read coordinates from the source NetCDF file. The first read field values from HTTP ranges. The second requested the selected floating-point cells from NCI's OPeNDAP service and checked the source file version again. All values, coordinates, masks, field metadata and reported times agreed.

| Workload | Direct bytes | Subset bytes | Requests, direct | Requests, subset |
| --- | ---: | ---: | ---: | ---: |
| One point in each of 72 APS3 products | 45,164,471 | 11,321,157 | 298 | 332 |
| Five Philippine sites at seven consecutive hours | 9,502,720 | 164,856 | 11 | 9 |

The 72 checks used the 1 January 2023 00 UTC run and one time per product. The source files totalled 5,322,594,382 bytes. Subsets saved 74.9% of response bytes but required more requests overall. The first 72 checks measured volume only.

```sh
oxinwp nc access-g -r 2023010100 --field temp_scrn --select time=@2023-01-01T06:00:00Z..@2023-01-01T12:00:00Z --points examples/locations.json --max-bytes 12000000 --json
```

The five-site query returned the same 35 temperatures on every run. The source file was 1,169,570,415 bytes. Each timed run started a fresh CLI process. Trials ran in the order direct, subset, subset, direct, direct, subset. Direct reads took 26.554, 26.067 and 27.173 seconds. Subsets took 3.501, 3.410 and 4.385 seconds. The median fell from 26.554 to 3.501 seconds, a 7.6× speedup with 98.3% fewer response bytes. This measures one network path with previously requested data. Provider caching, congestion, server load and chunk layout can change the result.

The [directory checker](../tools/check_access.py) matched 2,800 filenames across the 72 products, counting names once per product. Separate checks confirmed NetCDF signatures for 102 ACCESS-S2 variable and frequency combinations on 1 January 2005 and 70 on 1 January 2019. The default monthly temperature at the nearest cell to Manila matched Python netCDF4 1.7.4 for both dates, including every selected coordinate. The reader also returned a finite sample for each of the 15 AUSWAVE products from 9 December 2024 at 00 UTC.

## Seasonal Icechunk reads

On 22 December 2026, the Windows CLI read one finite point from each of 113 arrays across [nine SEAS5 and IFS stores](sources.md#seasonal-and-subseasonal-forecasts). Each request used the first ensemble member and lead hour 24. Pressure samples used 850 hPa. The [recorded results](seasonal-checks-2026-12-22.csv) include input coordinates, grid centres, units, values and snapshot IDs. The count includes repeated variables across forecast and historical stores.

| Quantity | Total for 113 independent queries |
| --- | ---: |
| Complete compressed field chunks, from object metadata | 5,125,279,982 bytes |
| Compressed field bytes read | 21,897,861 bytes |
| All response bodies including coordinates, flags and metadata | 50,979,381 bytes |
| Requests | 1,379 |

The observed responses used **99.0% fewer bytes** than reading the full compressed field chunks. The median query transferred 384,365 bytes and the largest transferred 1,688,392 bytes. This measures transfer size for the stated positions. It excludes HTTP headers and the independent reference reads. The client never downloaded the 5.13 GB baseline.

The reader resolves one immutable snapshot, searches sorted manifest entries in place and streams Zstandard blocks up to the last requested cell. Repeated sites share a decoder. Late members or long leads may need much more of the frame. For example, the final SEAS5 lead (5,160 hours) for the same temperature point transferred 8,162,280 bytes. The decoder checks the frame size and validator across ranges. It cannot validate an unread tail. The byte budget includes metadata and coordinates. Individual decoded chunks are limited to 128 MiB, with a 16 MiB maximum decoder window. Fields use a 128 KiB output buffer.

The reference used Python Icechunk and Zarr to resolve the same snapshots and coordinates, then Python Zstandard to read the selected float from each chunk prefix. All 113 values, coordinate indices, selected coordinates, initializations and valid times matched. Two additional snow-density readings without data returned null. A SEAS5 surface temperature initialization on 1 July 2025 reported status 202 and was rejected. Use the following to repeat the comparison. Omit `--reference` to compare only with the table, or omit the store names to run all samples.

```sh
python tools/check_seasonal.py target/release/oxinwp.exe ifs-46-reforecast-ocean seas5-pl --reference
```

## Station series

On 22 December 2026 the [Penn State distribution](https://www.meteo.psu.edu/bufkit/about.html) served a [NAM file for Chicago O'Hare](https://www.meteo.psu.edu/data/weather/bufkit/nam_kord.buf) initialized 3 November 2026 at 06 UTC. The location can update. Its 384,526 bytes contained 85 forecast hours with 60 levels at hour zero. All 85 local series soundings matched their individual JSON soundings. The hour-zero K index was 30.254 °C. The station file reported 30.26 °C.

For leads 0 to 24 at three-hour intervals, five local trials gave median elapsed times of 41.7 ms for one `--hours` call and 254.8 ms for nine `-f` calls. This 6.1× result includes Windows process startup, local file reads and JSON parsing. It measures no remote latency. A network series reads the whole station file once. For one early lead, a remote single-hour query can use fewer bytes.

## Live coverage checks

The [provider monitor](../.github/workflows/providers.yml) exercises 144 cases. On 22 December 2026, 142 passed on the first invocation, including the four new seasonal checks and SOCIB WMOP. The GDEX `fnl` case passed on retry. The Iowa State historical SREF station case returned HTTP 403 from the test connection. The offline BUZ member and checksum checks passed. The live failure remains visible in the monitor.

An earlier 140-case sweep on 21 December 2026 passed 138 on the first invocation. The GDEX archive returned HTTP 429 for `cfsr` and `fnl`. Both passed on subsequent invocations, with `fnl` requiring a longer wait. The workflow now preserves the original report and waits 60 seconds before one additional attempt for a persistent 429 on these two checks or `ifs-gdex`. It skips the extra attempt when the server requested a longer wait. Each invocation retains a 120-second cap.

A local Bash run of 13 cases with the final workflow passed, including all three GDEX checks, the six new Australian cases and both ERA5 point commands. Simulated responses separately covered recovery, a second 429, a longer requested delay, a missing object and throttling outside GDEX.

WMOP had timed out in an earlier sweep. Later on 21 December, surface and 3-D discovery both selected the 00 UTC run from the SOCIB file server. At 39.3° N, 2.7° E, the first time index returned a finite temperature in each product. Each read transferred 262,144 bytes in two requests. The full responses were 238,099,216 and 76,197,444 bytes respectively. The reader recognized the GMT suffix and reported 00 UTC for the surface sample and 12 UTC for the 3-D sample.

A separate loopback HTTPS test used synthetic inventories and payloads to exercise HREF, SREF and MMSF indexed downloads, WMOP fallback, scoped headers, redacted receipts and refusal to forward credentials across a redirect. It does not establish that a public server holds the historical files.

On 19 December the two NOAA PSL archive checks exceeded a 100-second test limit with sequential mirror probes. After allowing a second file probe for a specified run, the same NCEP R1 and NARR commands selected the PSL download host in 1.72 and 1.73 seconds respectively. These are individual wall-clock observations during a service delay. The offline test keeps one loopback request open until its alternate answers.

The following examples contact real providers. For a quick check, pass just the IDs of interest. Replace the sample date with a recent complete UTC day within the provider's retention window.

```sh
cargo run --release --locked --example check_catalog -- 2026-12-18 gfs hrrr ifs
cargo run --release --locked --example check_catalog -- 2026-12-18 --all-products
cargo run --release --locked --example check_catalog -- 2026-12-18 --all-products --indexes
cargo run --release --locked --example check_catalog -- 2026-12-18 --all-products --serial narr ncep-r1 ncep-r2
cargo run --release --locked --example check_om
cargo run --release --locked --example check_series -- --all-layouts
cargo run --release --locked --example check_history
cargo run --release --locked --example check_geosphere
```

| Checks on 19–22 December 2026 | Passed | Scope |
| --- | ---: | --- |
| Built-in products with a public object observed | 2,015 / 2,074 | 59 combined ensemble or seasonal layouts lack confirmed public objects |
| SEAS5 and IFS 46-day arrays | 113 / 113 | Point coordinates and values compared against independent readers |
| ARCO-ERA5 weather arrays | 353 / 353 | One finite value per array at one of two sites |
| PacIOOS products within the built-in catalog | 196 / 196 | Point samples matched single-cell OPeNDAP queries |
| GeoSphere time series | 28 / 28 | One variable with finite samples in both Vienna and Salzburg |
| Remote inventories for confirmed products | 235 / 235 | Downloaded and parsed one inventory per indexed product, 106,480 records |
| Native ICON locations | 52 / 52 | Nearest column compared with independent reference across five meshes |
| OM object probes | 157 / 157 | Metadata plus one file signature per dated collection and layout |
| OM forecast reads | 157 / 157 | Decoded one cell per layout, 7,338 finite values |
| OM archive reads | 107 / 107 | Decoded one finite value per time-series archive |

The [grid check results](grid-checks-2026-12-19.csv) list initialization, lead, successful source, reported bytes, range support and index field count. The table combines 687 products checked on 19 December, 378 additional products checked on 20 December and 950 products checked on 21 December. NDFD issue times include UTC minutes. The filename records the start of the survey. After the NOAA PSL download host timed out, 22 products were checked individually through its THREDDS server. An empty byte count means the source did not report its length. Empty index columns mean the product has no configured inventory. The [collection check results](om-checks-2026-12-19.csv) record the layout, collection, reference time and available variables and steps.

The [GeoSphere checks](geosphere-checks-2026-12-19.csv) read 1,380 finite values in 39,387 data bytes across 11 forecast and 17 historical products. The two older chemistry datasets returned 22 January 2025 runs. The 2.5 km NWP and ensemble datasets returned 4 November 2026 runs. The remaining seven forecast products returned 19 December 2026 runs. The check establishes data access for these samples. Operational freshness needs a separate check.

The [forecast reads](om-reads-2026-12-19.csv) cover 78 variable collections and 79 spatial collections with 91 distinct IDs. Successful reads used 1,606,945 OM bytes. The [archive sweep](om-history-2026-12-19.csv) examined all 131 archive prefixes. Of those, 24 contained only static data. The 107 time-series reads consumed 514,341 OM bytes. There were 111 unique collection IDs across the dated and archive reads. Some represent the same systems as the built-in catalog. These numbers overlap.

The [forecast check](../examples/check_series.rs) uses a representative field and one [sample cell](../examples/support/mod.rs). It reads the whole time series for a variable file or a single middle valid time for a spatial file. It compares the embedded run and times to the provider manifest. The [archive check](../examples/check_history.rs) reads the last expected step according to each archive's cadence. A missing cell is recorded explicitly. Byte counts in the CSV files cover the successful selection, excluding any preliminary member detection. To check only a few collections, append their names after `--` or after `--all-layouts`.

The [catalog probe](../examples/check_catalog.rs) chooses the first applicable lead and a representative cycle, using separate dates for archives and storm IDs. It asks for the first 16 bytes and checks the signature where available. Rolling GRIB keys use 72 bytes to check the embedded date. Raw GrADS binaries have no standard magic bytes. All six new GrADS products were also sampled with their control files. Some servers ignore range requests and may transfer more. The [collection probe](../examples/check_om.rs) resolves current metadata and samples an object in each layout. A successful probe does not establish every date, member, variable, grid, domain, forecast horizon or decoder path. The checks can fail later as objects expire or upstream services change.
