use anyhow::{Context, Result, bail, ensure};
use chrono::{DateTime, NaiveDateTime, Utc};
use clap::{Args, Parser, Subcommand, ValueEnum};
use oxidize_nwp::{Client, Download, Format, Query, Source, model, point::Service};
use std::path::PathBuf;

#[derive(Parser)]
#[command(
    version,
    about = "Find, subset and sample numerical weather prediction data",
    after_help = "Start with 'oxinwp models', 'oxinwp show gfs' or 'oxinwp latest hrrr'. All run times are UTC."
)]
pub struct Cli {
    /// Extend the built-in models from a trusted local version 1 JSON file
    #[arg(long, global = true, value_name = "FILE")]
    pub catalog: Option<PathBuf>,
    /// Print structured JSON
    #[arg(long, global = true)]
    pub json: bool,
    /// Total concurrent HTTP transfers (1..64)
    #[arg(short = 'j', long, global = true, default_value_t = 4)]
    pub jobs: usize,
    /// Retries per transient request error (0..6)
    #[arg(long,global=true,default_value_t=2,value_parser=clap::value_parser!(u8).range(0..=6))]
    pub retries: u8,
    #[command(subcommand)]
    pub command: Command,
}

// Keep the generated clap builders in separate stack frames. Flattening
// preserves the top-level command names and their help order.
#[derive(Subcommand)]
pub enum Command {
    #[command(flatten)]
    Guidance(GuidanceCommand),
    #[command(flatten)]
    Discovery(DiscoveryCommand),
    #[command(flatten)]
    Delivery(DeliveryCommand),
    #[command(flatten)]
    Remote(RemoteCommand),
    #[command(flatten)]
    Local(LocalCommand),
    #[command(flatten)]
    Services(ServicesCommand),
}

#[derive(Subcommand)]
pub enum GuidanceCommand {
    /// Sample one or six DWD SNOW4 grids in memory
    Snow4 {
        #[arg(short, long, default_value = "obdn")]
        product: String,
        #[arg(short,long,value_parser=parse_time,conflicts_with="valid")]
        run: Option<DateTime<Utc>>,
        /// Time of the last field or daily observation
        #[arg(long,value_parser=parse_time)]
        valid: Option<DateTime<Utc>>,
        #[arg(long, requires = "lon", allow_negative_numbers = true)]
        lat: Option<f64>,
        #[arg(long, requires = "lat", allow_negative_numbers = true)]
        lon: Option<f64>,
        /// JSON array of id, latitude and longitude records
        #[arg(long,conflicts_with_all=["lat","lon"])]
        points: Option<PathBuf>,
        #[arg(long, default_value_t = 2_000_000)]
        max_bytes: usize,
    },
    /// Find DWD stations by name, ID, ICAO or distance
    Stations {
        /// Search SWSMOS road stations
        #[arg(long)]
        road: bool,
        search: Option<String>,
        #[arg(long, requires = "lon", allow_negative_numbers = true)]
        lat: Option<f64>,
        #[arg(long, requires = "lat", allow_negative_numbers = true)]
        lon: Option<f64>,
        #[arg(long, default_value_t = 10)]
        limit: usize,
        #[arg(long, default_value_t = 524288)]
        max_bytes: usize,
    },
    /// Read US MOS guidance or a DWD MOSMIX, SWSMOS or ICON forecast
    #[command(alias = "guidance")]
    Mos {
        /// See 'models --mos' for the list
        model: String,
        /// US station or DWD ID. Hourly MOSMIX and SWSMOS support up to 16 IDs separated by commas
        station: Option<String>,
        /// Look up a DWD station using a four-letter airport code
        #[arg(long,conflicts_with_all=["station","lat"])]
        icao: Option<String>,
        /// Look up a DWD station by coordinates
        #[arg(
            long,
            requires = "lon",
            conflicts_with = "station",
            allow_negative_numbers = true
        )]
        lat: Option<f64>,
        #[arg(long, requires = "lat", allow_negative_numbers = true)]
        lon: Option<f64>,
        #[arg(long, requires = "lat")]
        max_distance_km: Option<f64>,
        /// UTC issue, defaults to latest for active guidance
        #[arg(short,long,value_parser=parse_time)]
        run: Option<DateTime<Utc>>,
        /// Lead in hours from the guidance issue
        #[arg(short = 'f', long, conflicts_with = "valid")]
        hour: Option<u16>,
        /// Exact forecast valid time in UTC
        #[arg(long,value_parser=parse_time)]
        valid: Option<DateTime<Utc>>,
        /// Comma-separated native field codes, for example TTT,Td or tmp,dpt
        #[arg(long, value_delimiter = ',')]
        field: Vec<String>,
        /// List the available leads and count non-missing values per field
        #[arg(long,conflicts_with_all=["hour","valid","field"])]
        inventory: bool,
        /// Combined payload ceiling. For mosmix-s allow up to 67108864 bytes
        #[arg(long, default_value_t = 1048576)]
        max_bytes: usize,
    },
    /// Read UTC station profiles from the Iowa State archive or a local BUFKIT file
    Bufkit {
        /// gfs, hrrr, nam, nam4km, rap, rrfs, ruc or sref
        #[arg(required_unless_present = "file")]
        model: Option<String>,
        /// Station ID, for example KORD
        #[arg(required_unless_present = "file")]
        station: Option<String>,
        /// Initialization in UTC
        #[arg(short,long,value_parser=parse_time,required_unless_present="file")]
        run: Option<DateTime<Utc>>,
        /// Read a local .buf or .buz without contacting an archive
        #[arg(long, conflicts_with_all=["model","station","run"])]
        file: Option<std::path::PathBuf>,
        /// Forecast hour, defaults to zero
        #[arg(short = 'f', long, conflicts_with = "inventory")]
        hour: Option<u16>,
        /// SREF member index (zero based), full label or mean
        #[arg(long, conflicts_with = "inventory", allow_hyphen_values = true)]
        member: Option<String>,
        /// Read one station file once. Use all or comma-separated hours, e.g. 0,6,12
        #[arg(long, conflicts_with_all=["hour","inventory","pressure","height","shear","diagnostics"])]
        hours: Option<String>,
        /// List all member labels, forecast hours and fields
        #[arg(long,conflicts_with_all=["pressure","height","shear","diagnostics"])]
        inventory: bool,
        #[command(flatten)]
        analysis: Analysis,
        /// Payload limit in bytes, up to 8 MiB
        #[arg(long, default_value_t = 4194304)]
        max_bytes: u64,
    },
    /// Find the latest NEXRAD Level II scan at or before a UTC time
    Nexrad {
        /// Four-character station code, e.g. KTLX
        station: String,
        #[arg(long, value_parser=parse_time)]
        at: Option<DateTime<Utc>>,
        /// Minutes to look back, including previous hours and days
        #[arg(long, default_value_t = 15)]
        within: u16,
        /// Save the original scan. By default, only resolve its URL
        #[arg(short, long)]
        output: Option<PathBuf>,
        #[arg(long, default_value_t = 67_108_864)]
        max_bytes: u64,
    },
}

#[derive(Subcommand)]
pub enum DiscoveryCommand {
    /// Browse live catalogs, e.g. discover nomads or discover nexrad 2025/01/01/KTLX/
    Discover {
        /// hungaromet, arso, nomads, mtarchive, cpc, godae, gdex, arl, ready, msc, cptec, dmi, dwd, dwd-rea, italy, jma, gmao, psl, ecmwf, mf, ukmo, chmi, metie, hirlam, hirlam-pl, silam, galicia, socib, metno, nci, nssl, ncei, ncei-store, cfs, nam, hrrrzarr, bom, smn, eagle, nosofs, aiwp, ndfd, om, weatherbench, wis2, gfs, gefs, hrrr, rrfs, rrfs-retro, hafs, nexrad, mrms, s3://BUCKET
        provider: String,
        #[arg(default_value = "")]
        prefix: String,
        /// Filter paths by substring
        #[arg(long)]
        contains: Option<String>,
        /// Resume a paginated object listing
        #[arg(long)]
        token: Option<String>,
    },
    /// Explore live Open-Meteo grid collections, inspect runs and download OM files
    Om {
        /// Omit to list available collections
        model: Option<String>,
        /// UTC YYYYMMDDHH or RFC 3339. Defaults to latest published metadata
        #[arg(short, long, requires="model", value_parser=parse_time)]
        run: Option<DateTime<Utc>>,
        /// Browse files organized by valid time instead of variable
        #[arg(long)]
        spatial: bool,
        /// One variable over the whole forecast
        #[arg(short, long, requires="model", conflicts_with_all=["spatial", "hour"])]
        variable: Option<String>,
        /// One forecast hour across all available variables (implies --spatial)
        #[arg(short = 'f', long, requires = "model")]
        hour: Option<u16>,
        /// An exact published UTC valid time, e.g. 2026-12-18T00:15Z
        #[arg(long, requires="model", conflicts_with_all=["hour","variable"])]
        valid: Option<String>,
        /// Save the selected object. Omit to print its URL
        #[arg(short, long, requires = "model")]
        output: Option<PathBuf>,
        /// Maximum bytes to save, 0 for unlimited
        #[arg(long, default_value_t = 1_000_000_000, requires = "output")]
        max_bytes: u64,
        #[arg(long, requires = "output")]
        overwrite: bool,
    },
    /// Browse or sample rolling and annual OM data by UTC valid time
    History {
        /// Omit the collection to list all archive prefixes, including static directories
        collection: Option<String>,
        /// Omit to list published variable names
        #[arg(long,short,requires_all=["collection","start"])]
        variable: Option<String>,
        /// First UTC valid time in YYYYMMDDHH or RFC 3339
        #[arg(long,value_parser=parse_time,requires="variable")]
        start: Option<DateTime<Utc>>,
        /// Inclusive final valid time, defaults to the first
        #[arg(long,value_parser=parse_time,requires="start")]
        end: Option<DateTime<Utc>>,
        #[arg(long,allow_hyphen_values=true,requires_all=["lon","start"])]
        lat: Option<f64>,
        #[arg(long, allow_hyphen_values = true, requires = "lat")]
        lon: Option<f64>,
        #[arg(long,requires_all=["column","start"],conflicts_with="lat")]
        row: Option<usize>,
        #[arg(long, requires = "row", conflicts_with = "lon")]
        column: Option<usize>,
        /// Shared data limit for all selected objects, excluding listings and metadata
        #[arg(long, default_value_t = 1_048_576)]
        max_bytes: u64,
    },
    /// Compare model or cycle forecasts at a point, aligned by UTC valid time
    Compare {
        /// Comma-separated IDs with optional @RUN and #MEMBER or #FIRST..LAST
        #[arg(long, short = 'm', required = true, value_delimiter = ',')]
        models: Vec<String>,
        /// Shared run for unqualified IDs. Defaults to each collection's latest run
        #[arg(short,long,value_parser=parse_time)]
        run: Option<DateTime<Utc>>,
        #[arg(short, long, default_value = "temperature_2m")]
        variable: String,
        #[arg(long, allow_hyphen_values = true)]
        lat: f64,
        #[arg(long, allow_hyphen_values = true)]
        lon: f64,
        /// Minimum finite forecasts at each timestamp, counting each member
        #[arg(long, default_value_t = 2)]
        min_models: usize,
        /// Show the percentage of finite forecasts strictly above this native value
        #[arg(long, allow_hyphen_values = true)]
        above: Option<f32>,
        /// Limit output to the first N aligned times
        #[arg(long)]
        limit: Option<usize>,
        /// Maximum data bytes per ID, shared by a member range, excluding manifests
        #[arg(long, default_value_t = 1_048_576)]
        max_bytes: u64,
    },
    /// Read a time series or a spatial cell from an OM collection, file or HTTP URL
    OmRead {
        /// Live collection name, local OM path or direct URL
        input: String,
        /// Variable, e.g. temperature_2m. Optional for local single-variable files
        #[arg(short, long)]
        variable: Option<String>,
        /// Forecast run in UTC. Defaults to the provider's latest manifest
        #[arg(short,long,value_parser=parse_time)]
        run: Option<DateTime<Utc>>,
        /// Read a spatial file at this forecast hour
        #[arg(short='f',long,conflicts_with_all=["valid","steps"])]
        hour: Option<u16>,
        /// Read a spatial file at a published valid time, YYYY-MM-DDTHH:MMZ
        #[arg(long, conflicts_with = "steps")]
        valid: Option<String>,
        /// Geographic latitude
        #[arg(
            long,
            allow_hyphen_values = true,
            requires = "lon",
            required_unless_present = "row"
        )]
        lat: Option<f64>,
        #[arg(long, allow_hyphen_values = true, requires = "lat")]
        lon: Option<f64>,
        /// Zero-based grid row. Use 0 for flattened grids
        #[arg(long, requires = "column", conflicts_with = "lat")]
        row: Option<usize>,
        #[arg(long, requires = "row", conflicts_with = "lon")]
        column: Option<usize>,
        /// Zero-based member index, required for ensemble arrays
        #[arg(long)]
        member: Option<usize>,
        /// One time index or inclusive range such as 1..4
        #[arg(long, value_parser=parse_steps)]
        steps: Option<(usize, usize)>,
        /// Maximum bytes read from the remote OM file. Hard ceiling 16 MiB
        #[arg(long, default_value_t = 1_048_576)]
        max_bytes: u64,
    },
    /// List grid models, optionally filtering by model or provider
    Models {
        search: Option<String>,
        /// Filter by known footprints, including matching OM collections
        #[arg(long,requires="lon",conflicts_with_all=["point","all"],allow_negative_numbers=true)]
        lat: Option<f64>,
        #[arg(long, requires = "lat", allow_negative_numbers = true)]
        lon: Option<f64>,
        /// List supported BUFKIT station models offline
        #[arg(long, conflicts_with_all=["lat","point","all"])]
        bufkit: bool,
        /// List MOS, MOSMIX and direct ICON station products offline
        #[arg(long,conflicts_with_all=["lat","point","all","bufkit"])]
        mos: bool,
        /// Search grids, stations, OM, WeatherBench, GeoSphere and point API selectors together
        #[arg(long, conflicts_with = "point")]
        all: bool,
        /// List time-series API identifiers instead
        #[arg(long)]
        point: Option<Api>,
    },
    /// Display products, cycle hours, constraints and provider documentation
    Show { model: String },
    /// Resolve all mirror and inventory URLs for a specific run without network access
    #[command(alias = "url")]
    Urls(Target),
    /// Find the latest available cycle. --run is an optional upper bound
    Latest {
        #[command(flatten)]
        target: Target,
        /// Require a readable inventory and range support
        #[arg(long)]
        indexed: bool,
    },
    /// List archive members, sample a GRIB message or extract a file over HTTP ranges
    Archive {
        #[command(flatten)]
        target: Target,
        /// Byte offset of a tar header, initially zero
        #[arg(long, default_value_t = 0)]
        offset: u64,
        /// Number of tar headers to inspect per page, including directories
        #[arg(long, default_value_t = 8)]
        limit: usize,
        /// Write the regular file at --offset to a new path
        #[arg(long, short)]
        output: Option<PathBuf>,
        /// Read a one-based GRIB message inside this member without saving it
        #[arg(long,conflicts_with_all=["output","limit"])]
        message: Option<usize>,
        #[arg(long,allow_negative_numbers=true,requires_all=["lon","message"])]
        lat: Option<f64>,
        #[arg(long,allow_negative_numbers=true,requires_all=["lat","message"])]
        lon: Option<f64>,
        /// Limit header bytes for listings, file bytes for extraction or total bytes for a message
        #[arg(long, default_value_t = 16_777_216)]
        max_bytes: u64,
    },
    /// Browse WeatherBench, inspect Zarr v2 or seasonal Icechunk arrays or read point values
    Zarr {
        /// WeatherBench dataset, hrrr, hrrr-anl, hrrr-prs, seas5, ifs-46, arco-era5[-ml/-sfc/-fc/-moisture] or HTTP(S) store root
        store: Option<String>,
        #[arg(long, requires = "store")]
        field: Option<String>,
        /// List seasonal initialization dates and status codes without reading field data
        #[arg(long, requires = "field", conflicts_with_all = ["lat","lon","points","select","hour","level","member","run"])]
        runs: bool,
        #[arg(long, requires_all = ["field","lon"], allow_negative_numbers = true)]
        lat: Option<f64>,
        #[arg(long, requires_all = ["field","lat"], allow_negative_numbers = true)]
        lon: Option<f64>,
        /// JSON array of {id, latitude, longitude} sites sharing one byte limit
        #[arg(long, requires = "field", conflicts_with_all = ["lat","lon"])]
        points: Option<std::path::PathBuf>,
        /// Initialization or analysis time
        #[arg(long,short,requires="field",value_parser=parse_time)]
        run: Option<DateTime<Utc>>,
        #[arg(long, short = 'f', requires = "field")]
        hour: Option<u32>,
        #[arg(long, requires = "field")]
        level: Option<f64>,
        #[arg(long, requires = "field")]
        member: Option<i32>,
        /// Inclusive indices e.g. time=0,prediction_timedelta=0..3
        #[arg(long, requires = "field", value_delimiter = ',')]
        select: Vec<String>,
        /// Include metadata, axis and field bytes
        #[arg(long, default_value_t = 8_388_608)]
        max_bytes: u64,
    },
    /// Serve a read-only JSON API on 127.0.0.1
    Serve {
        /// Use zero for a free port
        #[arg(long, default_value_t = 8765)]
        port: u16,
        /// Exit after N requests, or zero for continuous service
        #[arg(long, default_value_t = 0)]
        max_requests: u64,
    },
}

#[derive(Subcommand)]
pub enum DeliveryCommand {
    /// Check availability and remote file size on each mirror
    Probe(Target),
    /// Check product availability, freshness and expected inventory fields
    Monitor {
        #[command(flatten)]
        target: Target,
        /// Check every product for this model
        #[arg(long, conflicts_with = "product")]
        all_products: bool,
        /// Required inventory regex. Repeat to require several fields
        #[arg(long)]
        expect: Vec<String>,
        /// Require the latest initialization to be within this many hours
        #[arg(long, conflicts_with_all = ["run", "valid"])]
        max_age: Option<u32>,
    },
    /// Poll for new cycles and save each newly observed run once
    Watch {
        #[command(flatten)]
        target: Target,
        /// Regex against an inventory. Required unless --whole is explicit
        #[arg(short = 's', long = "match", required_unless_present = "whole")]
        pattern: Option<String>,
        #[arg(long, conflicts_with = "pattern")]
        whole: bool,
        #[arg(short = 'o', long, default_value = "data")]
        directory: PathBuf,
        /// Poll interval in seconds
        #[arg(long,default_value_t=900,value_parser=clap::value_parser!(u64).range(60..=86400))]
        interval: u64,
        /// Poll count. Zero runs until interrupted or the byte budget is exhausted
        #[arg(long, default_value_t = 1)]
        polls: u32,
        #[arg(long,default_value_t=16_777_216,value_parser=clap::value_parser!(u64).range(1..))]
        max_bytes: u64,
        /// Limit total newly saved data bytes in this process
        #[arg(long,default_value_t=67_108_864,value_parser=clap::value_parser!(u64).range(1..))]
        max_total: u64,
    },
    /// List remote fields, optionally filtered by regex
    #[command(alias = "ls")]
    Inventory {
        #[command(flatten)]
        target: Target,
        #[arg(short = 's', long = "match", alias = "search")]
        pattern: Option<String>,
    },
    /// Estimate download bytes and show merged HTTP ranges
    Plan {
        #[command(flatten)]
        target: Target,
        #[arg(short = 's', long = "match", alias = "search")]
        pattern: String,
    },
    /// Download a model field selection or a full file
    #[command(alias = "download")]
    Fetch {
        #[command(flatten)]
        target: Target,
        #[command(flatten)]
        options: SaveOptions,
        /// Destination path. Defaults to data/MODEL/RUN/...
        #[arg(short, long)]
        output: Option<PathBuf>,
    },
    /// Fetch multiple runs, members and leads under one download budget
    Batch {
        #[command(flatten)]
        target: Target,
        #[command(flatten)]
        options: SaveOptions,
        /// Comma-separated leads or inclusive START..END with optional step, e.g. 0..24:3
        #[arg(long)]
        hours: String,
        /// Comma-separated initializations or inclusive UTC cycle ranges such as 2025010100..2025010200
        #[arg(long,conflicts_with_all=["run","valid"])]
        runs: Option<String>,
        /// Member codes or numeric ranges, e.g. 0..5,avg,spr
        #[arg(long, conflicts_with = "member")]
        members: Option<String>,
        /// Shared limit for new data files in this batch. Zero disables the shared limit
        #[arg(long, default_value_t = 1_000_000_000)]
        max_total_bytes: u64,
        /// Estimate new payload bytes and check limits without writing data
        #[arg(long)]
        dry_run: bool,
        #[arg(long, default_value = "data")]
        directory: PathBuf,
    },
    /// Fetch an arbitrary HTTP(S) data object with optional remote index
    Get {
        url: String,
        /// Expand {year}, {month}, {day}, {date}, {cycle}, {run}, {hour}, {f02}, {f03}, {valid} in both URLs
        #[arg(short,long,value_parser=parse_time)]
        run: Option<DateTime<Utc>>,
        /// Forecast lead for URL templates
        #[arg(short = 'f', long, requires = "run")]
        hour: Option<u16>,
        #[arg(short, long)]
        output: PathBuf,
        /// wgrib2 or JSON lines index URL
        #[arg(long)]
        index: Option<String>,
        #[arg(long, value_enum, default_value = "grib")]
        format: FileType,
        #[command(flatten)]
        options: SaveOptions,
    },
}

#[derive(Subcommand)]
pub enum RemoteCommand {
    /// Read a GRIB selection in memory from a model or HTTP URL. Omit coordinates for metadata
    Grib {
        #[command(flatten)]
        target: Target,
        /// Regex against inventory fields
        #[arg(
            short = 's',
            long = "match",
            required_unless_present_any = ["message", "gefs_pair"],
            conflicts_with = "message"
        )]
        pattern: Option<String>,
        /// One-based physical message, up to 128. Also reads bzip2 GRIB streams
        #[arg(long)]
        message: Option<usize>,
        /// Read cells (5.0, 5.2), a prefix (5.3) or a JPEG 2000 window (5.40)
        #[arg(long, conflicts_with = "profile")]
        sparse: bool,
        /// One-based field inside a multi-field message (1..128, default 1)
        #[arg(long,requires_all=["message","sparse"])]
        subfield: Option<usize>,
        /// Inventory URL for a direct data URL
        #[arg(long, requires = "pattern")]
        index: Option<String>,
        #[arg(
            long,
            allow_hyphen_values = true,
            requires = "lon",
            conflicts_with = "points"
        )]
        lat: Option<f64>,
        #[arg(
            long,
            allow_hyphen_values = true,
            requires = "lat",
            conflicts_with = "points"
        )]
        lon: Option<f64>,
        /// Read multiple sites from a JSON array of id, latitude and longitude
        #[arg(long)]
        points: Option<PathBuf>,
        /// Assemble one instantaneous pressure column
        #[arg(long,requires_all=["lat","lon"])]
        profile: bool,
        /// Join GEFS half-degree A and B fields for one member under a shared byte limit
        #[arg(long, requires = "profile", conflicts_with_all = ["pattern", "message"])]
        gefs_pair: bool,
        #[command(flatten)]
        analysis: Analysis,
        /// Cap selected GRIB bytes including skipped headers. Maximum 128 MiB
        #[arg(long, default_value_t = 67_108_864)]
        max_bytes: u64,
    },
    /// List NWS digital forecast times or read one bulletin at one or more sites
    Ndfd {
        /// Sector or auto / auto-extended for a shared grid at all sites (default variable temp)
        #[arg(short, long, default_value = "conus")]
        product: String,
        /// NDFD element code. Defaults to temp, oceanic wdir, or outlook tmpabv
        #[arg(short, long, default_value = "")]
        variable: String,
        /// Exact WMO issue minute in UTC
        #[arg(short,long,value_parser=parse_time,conflicts_with="as_of")]
        run: Option<DateTime<Utc>>,
        /// Find the most recent issue through this UTC time (default now)
        #[arg(long,value_parser=parse_time)]
        as_of: Option<DateTime<Utc>>,
        /// One-based message. Omit to list all times or read the first at sites
        #[arg(long, conflicts_with = "valid")]
        message: Option<usize>,
        /// Exact UTC validity or interval end, independent of the issue minute
        #[arg(long,value_parser=parse_time)]
        valid: Option<DateTime<Utc>>,
        #[arg(
            long,
            allow_negative_numbers = true,
            requires = "lon",
            conflicts_with = "points"
        )]
        lat: Option<f64>,
        #[arg(long, allow_negative_numbers = true, requires = "lat")]
        lon: Option<f64>,
        /// JSON array of id, latitude and longitude
        #[arg(long)]
        points: Option<PathBuf>,
        /// Aggregate bulletin ranges, including skipped headers
        #[arg(long, default_value_t = 4_194_304)]
        max_bytes: u64,
    },
    /// List ARL times and levels or read packed forecast cells in memory
    Arl {
        #[command(flatten)]
        target: Target,
        /// Zero-based time slot in an archive or a local file
        #[arg(long, conflicts_with = "time")]
        slot: Option<u64>,
        /// Exact UTC timestamp within an archive, including optional minutes
        #[arg(long,value_parser=parse_time)]
        time: Option<DateTime<Utc>>,
        /// Native ARL field codes, comma-separated. Omit to list available fields
        #[arg(long, value_delimiter = ',')]
        field: Vec<String>,
        /// Zero-based level indices. Default 0 is the surface
        #[arg(long, value_delimiter = ',', requires = "field")]
        z: Vec<usize>,
        #[arg(long,allow_negative_numbers=true,requires_all=["lon","field"],conflicts_with_all=["points","cell"])]
        lat: Option<f64>,
        #[arg(long,allow_negative_numbers=true,requires_all=["lat","field"])]
        lon: Option<f64>,
        /// JSON array of id, latitude and longitude
        #[arg(long, requires = "field", conflicts_with = "cell")]
        points: Option<PathBuf>,
        /// Native zero-based column,row
        #[arg(long,requires="field",value_parser=parse_cell)]
        cell: Option<(usize, usize)>,
        /// Read the full selected fields and require matching stored checksums
        #[arg(long, requires = "field")]
        verify_field: bool,
        /// Aggregate payload including directory and time reads, maximum 128 MiB
        #[arg(long, default_value_t = 16_777_216)]
        max_bytes: u64,
    },
    /// List CPTEC GrADS fields or sample one point with a four-byte data request
    Grads {
        #[command(flatten)]
        target: Target,
        /// Variable in the descriptor. Omit to list available fields
        #[arg(long, requires_all=["lat","lon"])]
        field: Option<String>,
        /// Vertical index, starting at zero
        #[arg(long, requires = "field")]
        z: Option<usize>,
        #[arg(long, allow_hyphen_values = true, requires = "field")]
        lat: Option<f64>,
        #[arg(long, allow_hyphen_values = true, requires = "field")]
        lon: Option<f64>,
    },
    /// Read NOAA PSL point values or profiles by time, spanning archive files
    Reanalysis {
        /// ncep-r1, ncep-r2, narr, 20cr-v3, 20cr-v2c, 20cr-v2 or godas
        model: String,
        #[arg(short, long, default_value = "")]
        product: String,
        /// File stem such as air.2m or uwnd.10m
        #[arg(short, long, default_value = "")]
        variable: String,
        /// Archive group for 20CR, e.g. 2m, 10m or prs
        #[arg(short, long, default_value = "")]
        level: String,
        /// NetCDF field such as air or uwnd
        #[arg(long)]
        field: String,
        /// Vertical coordinate in the file's units. Omit for all levels
        #[arg(long, allow_hyphen_values = true)]
        vertical: Option<f64>,
        #[arg(long, allow_hyphen_values = true)]
        lat: f64,
        #[arg(long, allow_hyphen_values = true)]
        lon: f64,
        /// First UTC timestamp, YYYYMMDDHH or RFC 3339
        #[arg(long,value_parser=parse_time)]
        start: DateTime<Utc>,
        /// Last UTC timestamp, inclusive
        #[arg(long,value_parser=parse_time)]
        end: DateTime<Utc>,
        /// Shared limit for the NetCDF responses across files
        #[arg(long, default_value_t = 1_048_576)]
        max_bytes: usize,
    },
    /// Inspect a NetCDF model, file or HTTP URL. Read named slices using HTTP ranges
    Nc {
        #[command(flatten)]
        target: Target,
        /// NetCDF variable in the object. Omit for metadata only
        #[arg(long)]
        field: Option<String>,
        /// Inclusive indices, numeric coordinates or RFC 3339 times, e.g. time=@2025-01-01T06:00:00Z,p=@850
        #[arg(long, value_delimiter = ',', requires = "field")]
        select: Vec<String>,
        /// Latitude for the nearest cell on geographic axes or a 2D coordinate grid
        #[arg(long,allow_hyphen_values=true,requires_all=["field","lon"])]
        lat: Option<f64>,
        /// Longitude for nearest cell
        #[arg(long,allow_hyphen_values=true,requires_all=["field","lat"])]
        lon: Option<f64>,
        /// JSON array of sites with id, latitude and longitude. Shares the byte limit
        #[arg(long,requires="field",conflicts_with_all=["lat","lon"])]
        points: Option<PathBuf>,
        /// Include values in source dimension order. Automatic for point queries
        #[arg(long, requires = "field")]
        values: bool,
        /// Maximum remote payload across all range requests for this read
        #[arg(long, default_value_t = 67_108_864)]
        max_bytes: u64,
    },
}

#[derive(Subcommand)]
pub enum LocalCommand {
    /// Print metadata for a local GRIB or NetCDF file
    Inspect { path: PathBuf },
    /// Generate a text inventory for a local GRIB file without decoding the data
    Index {
        path: PathBuf,
        /// Write a new .idx file
        #[arg(long, short)]
        output: Option<PathBuf>,
    },
    /// Write a smaller GRIB2 grid from a local file or selected remote messages
    Crop {
        #[command(flatten)]
        target: Box<Target>,
        /// Inclusive west,south,east,north in degrees. West > east crosses the date line
        #[arg(long,allow_hyphen_values=true,value_parser=parse_bounds)]
        bbox: oxidize_nwp::grid::Bounds,
        /// One-based logical fields within the input or remote selection. Defaults to all
        #[arg(long, value_delimiter = ',')]
        fields: Vec<usize>,
        /// Inventory URL when the input is a direct GRIB URL
        #[arg(long, requires = "pattern")]
        index: Option<String>,
        /// Remote inventory pattern
        #[arg(long = "match", short = 's', conflicts_with = "message")]
        pattern: Option<String>,
        /// Remote physical message number when there is no index
        #[arg(long)]
        message: Option<usize>,
        #[arg(short, long)]
        output: PathBuf,
        /// Remote transfer budget in bytes
        #[arg(long, default_value_t = 67_108_864)]
        max_bytes: u64,
        /// Maximum total size of the new GRIB2 file
        #[arg(long, default_value_t = 100_000_000)]
        max_output_bytes: u64,
    },
    /// Copy intact matching GRIB messages to a new local file
    Subset {
        path: PathBuf,
        #[arg(long = "match", short = 's')]
        pattern: String,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value_t = 100_000_000)]
        max_bytes: u64,
    },
    /// Export cells inside a box. CSV, or .parquet and .arrow with the columnar feature
    Export {
        path: PathBuf,
        /// Inclusive west,south,east,north in degrees. West > east crosses the date line
        #[arg(long,allow_hyphen_values=true,value_parser=parse_bounds)]
        bbox: oxidize_nwp::grid::Bounds,
        /// Comma-separated one-based field numbers from inspect. Defaults to all
        #[arg(long, value_delimiter = ',')]
        fields: Vec<usize>,
        #[arg(short, long)]
        output: PathBuf,
    },
    /// Summarize finite values and missing cells per GRIB field
    Stats { path: PathBuf },
    /// Build a vertical profile from GRIB pressure levels for one time and member
    Profile {
        path: PathBuf,
        #[command(flatten)]
        analysis: Analysis,
        #[arg(long, allow_hyphen_values = true)]
        lat: f64,
        #[arg(long, allow_hyphen_values = true)]
        lon: f64,
    },
    /// Read nearest grid point from local GRIB fields in native units
    Sample {
        path: PathBuf,
        #[arg(long, allow_hyphen_values = true, required_unless_present = "points")]
        lat: Option<f64>,
        #[arg(long, allow_hyphen_values = true, required_unless_present = "points")]
        lon: Option<f64>,
        /// JSON array of sites with id, latitude and longitude. Decode each field once
        #[arg(long,conflicts_with_all=["lat","lon"])]
        points: Option<PathBuf>,
    },
    /// Validate a download against its local receipt
    Verify { path: PathBuf },
    /// Decompress bzip2, gzip or a single SNOW4 ASCII ZIP into a new file
    Unpack {
        path: PathBuf,
        #[arg(short, long)]
        output: PathBuf,
        #[arg(long, default_value_t = 2_000_000_000)]
        max_bytes: u64,
    },
}

#[derive(Subcommand)]
pub enum ServicesCommand {
    /// Browse GeoSphere Austria forecasts and archives, or sample one or more sites
    Geosphere(crate::austria::Args),
    /// Compare time series via Open-Meteo (free API for non-commercial use)
    Point {
        #[arg(long, allow_hyphen_values = true)]
        lat: f64,
        #[arg(long, allow_hyphen_values = true)]
        lon: f64,
        #[arg(long, value_enum, default_value = "forecast")]
        api: Api,
        #[arg(long, value_delimiter = ',')]
        models: Vec<String>,
        #[arg(long, value_delimiter = ',')]
        hourly: Vec<String>,
        #[arg(long, default_value_t = 1)]
        days: u16,
        /// First UTC date for historical or reanalysis data (YYYY-MM-DD)
        #[arg(long, conflicts_with = "run")]
        start: Option<chrono::NaiveDate>,
        /// Initialization for --api single-run, UTC YYYYMMDDHH or RFC 3339
        #[arg(short, long, value_parser=parse_time)]
        run: Option<DateTime<Utc>>,
        /// Per-time distribution across members or models for one variable
        #[arg(long)]
        summary: bool,
        /// Also report the percent of finite values strictly above this threshold
        #[arg(long, allow_hyphen_values = true, requires = "summary")]
        above: Option<f64>,
    },
}

#[derive(Clone, Copy, ValueEnum)]
pub enum Api {
    Forecast,
    Ensemble,
    Marine,
    Seasonal,
    AirQuality,
    Reanalysis,
    Historical,
    SingleRun,
}
impl From<Api> for Service {
    fn from(api: Api) -> Self {
        match api {
            Api::Forecast => Self::Forecast,
            Api::Ensemble => Self::Ensemble,
            Api::Marine => Self::Marine,
            Api::Seasonal => Self::Seasonal,
            Api::AirQuality => Self::AirQuality,
            Api::Reanalysis => Self::Reanalysis,
            Api::Historical => Self::Historical,
            Api::SingleRun => Self::SingleRun,
        }
    }
}
#[derive(Clone, Copy, ValueEnum)]
pub enum FileType {
    Om,
    Grib,
    Netcdf,
    Gzip,
    Bzip2,
    Other,
}
impl From<FileType> for Format {
    fn from(f: FileType) -> Self {
        match f {
            FileType::Om => Format::Om,
            FileType::Grib => Self::Grib,
            FileType::Netcdf => Self::Netcdf,
            FileType::Gzip => Self::Gzip,
            FileType::Bzip2 => Self::Bzip2,
            FileType::Other => Self::Other,
        }
    }
}

#[derive(Args, Default)]
pub struct Analysis {
    /// Add dewpoint, theta, theta-e, virtual temperature, mixing ratio, LCL, VPD and K index
    #[arg(long)]
    pub diagnostics: bool,
    /// Select pressure levels in hPa, interpolating in log pressure
    #[arg(long, value_delimiter = ',', conflicts_with = "height")]
    pub pressure: Vec<f64>,
    /// Select heights in geopotential metres above mean sea level
    #[arg(long, value_delimiter = ',', allow_negative_numbers = true)]
    pub height: Vec<f64>,
    /// Bulk wind shear between two pressures in hPa, e.g. 925,500
    #[arg(long, value_delimiter = ',')]
    pub shear: Vec<f64>,
}

impl Analysis {
    pub fn requested(&self) -> bool {
        self.diagnostics
            || !self.pressure.is_empty()
            || !self.height.is_empty()
            || !self.shear.is_empty()
    }
}

fn parse_cell(value: &str) -> Result<(usize, usize)> {
    let Some((col, row)) = value.split_once(',') else {
        anyhow::bail!("expected column,row")
    };
    Ok((col.parse()?, row.parse()?))
}

#[derive(Args)]
pub struct Target {
    pub model: String,
    /// UTC YYYYMMDDHH, YYYYMMDDHHMM or RFC 3339. Defaults to latest available
    #[arg(short,long,value_parser=parse_time)]
    pub run: Option<DateTime<Utc>>,
    /// UTC valid time. Subtract the lead and any product offset to select a cycle
    #[arg(long, conflicts_with="run", value_parser=parse_time)]
    pub valid: Option<DateTime<Utc>>,
    /// Forecast lead in hours
    #[arg(short = 'f', long, alias = "fxx")]
    pub hour: Option<u16>,
    #[arg(short, long, default_value = "")]
    pub product: String,
    #[arg(long, default_value = "")]
    pub(crate) member: String,
    #[arg(long, default_value = "")]
    region: String,
    #[arg(long, default_value = "")]
    storm: String,
    #[arg(short, long, default_value = "")]
    pub(crate) variable: String,
    #[arg(short, long, default_value = "")]
    level: String,
    /// Restrict to a particular mirror
    #[arg(long)]
    pub source: Option<String>,
    /// Maximum number of cycles to search
    #[arg(long, default_value_t = 8)]
    pub attempts: usize,
}
impl Target {
    pub fn dated(&self) -> bool {
        self.run.is_some() || self.valid.is_some()
    }

    pub fn select_region(&mut self, sites: &[oxidize_nwp::Location]) -> Result<()> {
        if !self.region.is_empty() {
            return Ok(());
        }
        let q = self.query()?.product(&self.product).for_locations(sites)?;
        self.region = q.region;
        self.product = q.product;
        Ok(())
    }

    pub fn plain_input(&self) -> Result<()> {
        ensure!(
            !self.dated()
                && self.hour.is_none()
                && self.source.is_none()
                && [
                    &self.member,
                    &self.product,
                    &self.variable,
                    &self.level,
                    &self.region,
                    &self.storm
                ]
                .iter()
                .all(|s| s.is_empty()),
            "model options cannot be combined with a file or direct URL"
        );
        Ok(())
    }
    pub fn query(&self) -> Result<Query> {
        let m = model(&self.model)?;
        let q = Query::new(
            m.id,
            self.run.unwrap_or_else(Utc::now),
            self.hour.unwrap_or_else(|| m.first_lead(&self.product)),
        )
        .product(&self.product)
        .member(&self.member)
        .region(&self.region)
        .storm(&self.storm)
        .variable(&self.variable)
        .level(&self.level);
        match self.valid {
            Some(valid) => q.at_valid(valid),
            None => Ok(q),
        }
    }
    pub async fn resolve(&self, client: &Client, indexed: bool) -> Result<Query> {
        let q = self.query()?;
        if self.dated() {
            q.normalized()
        } else {
            Ok(client
                .latest(&q, q.run, self.attempts, self.source.as_deref(), indexed)
                .await?
                .0)
        }
    }
    pub fn sources(&self, q: &Query) -> Result<Vec<Source>> {
        let mut sources = q.resolve()?;
        if let Some(name) = &self.source {
            sources.retain(|s| &s.name == name);
        }
        ensure!(
            !sources.is_empty(),
            "no such mirror, check 'oxinwp urls' without --source"
        );
        Ok(sources)
    }
}
#[derive(Args)]
pub struct SaveOptions {
    /// Regex against complete inventory lines. Omit for whole file
    #[arg(short = 's', long = "match", alias = "search")]
    pub pattern: Option<String>,
    /// Maximum bytes per output, 0 for unlimited
    #[arg(long, default_value_t = 1_000_000_000)]
    max_bytes: u64,
    /// Replace existing output after successful verification
    #[arg(long, conflicts_with = "offline")]
    overwrite: bool,
    /// Require a matching local receipt. Supply --run for model downloads
    #[arg(long)]
    pub offline: bool,
}
impl SaveOptions {
    pub fn download(&self) -> Download {
        Download {
            pattern: self.pattern.clone(),
            max_bytes: (self.max_bytes > 0).then_some(self.max_bytes),
            overwrite: self.overwrite,
            offline: self.offline,
        }
    }
}
fn parse_bounds(s: &str) -> Result<oxidize_nwp::grid::Bounds> {
    let values = s
        .split(',')
        .map(|v| v.trim().parse::<f64>())
        .collect::<std::result::Result<Vec<_>, _>>()?;
    let [west, south, east, north] = values.as_slice() else {
        bail!("use west,south,east,north");
    };
    oxidize_nwp::grid::Bounds::new(*west, *south, *east, *north)
}

pub fn parse_time(s: &str) -> Result<DateTime<Utc>> {
    if s.len() == 12 && s.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M")?.and_utc());
    }
    if s.len() == 10 && s.bytes().all(|b| b.is_ascii_digit()) {
        return Ok(NaiveDateTime::parse_from_str(&format!("{s}00"), "%Y%m%d%H%M")?.and_utc());
    }
    DateTime::parse_from_rfc3339(s)
        .map(|t| t.to_utc())
        .context("expected YYYYMMDDHH[MM] or RFC 3339 UTC timestamp")
}

pub fn parse_steps(s: &str) -> Result<(usize, usize)> {
    let (a, b) = s.split_once("..").unwrap_or((s, s));
    let range = (a.parse()?, b.parse()?);
    ensure!(range.0 <= range.1, "step range must be increasing");
    Ok(range)
}

pub struct Forecast<'a> {
    pub id: &'a str,
    pub run: Option<DateTime<Utc>>,
    pub members: Option<std::ops::RangeInclusive<usize>>,
}

pub fn forecasts(
    ids: &[String],
    default: Option<DateTime<Utc>>,
    minimum: usize,
) -> Result<Vec<Forecast<'_>>> {
    let mut count = 0;
    let mut result = Vec::new();
    for spec in ids {
        let (name, members) = match spec.split_once('#') {
            Some((name, selection)) => {
                let (start, end) =
                    parse_steps(selection).context("expected #MEMBER or #FIRST..LAST")?;
                ensure!(end - start < 64, "select at most 64 members");
                count += end - start + 1;
                (name, Some(start..=end))
            }
            None => {
                count += 1;
                (spec.as_str(), None)
            }
        };
        ensure!(count <= 64, "select at most 64 forecasts including members");
        let (id, run) = match name.split_once('@') {
            Some((id, time)) => (id, Some(parse_time(time)?)),
            None => (name, default),
        };
        ensure!(!id.is_empty(), "missing collection ID");
        result.push(Forecast { id, run, members });
    }
    ensure!(
        count >= 2 && (1..=count).contains(&minimum),
        "choose 2..64 forecasts and a valid minimum count"
    );
    Ok(result)
}

pub fn parse_hours(s: &str) -> Result<Vec<u16>> {
    let mut hours = std::collections::BTreeSet::new();
    for token in s.split(',') {
        if let Some((start, rest)) = token.split_once("..") {
            let (end, step) = rest.split_once(':').unwrap_or((rest, "1"));
            let (start, end, step) = (
                start.parse::<u16>()?,
                end.parse::<u16>()?,
                step.parse::<u16>()?,
            );
            if start > end || step == 0 {
                bail!("invalid forecast range {token}");
            }
            hours.extend((start..=end).step_by(usize::from(step)));
        } else {
            hours.insert(token.parse::<u16>()?);
        }
    }
    ensure!(!hours.is_empty(), "provide at least one forecast hour");
    Ok(hours.into_iter().collect())
}
