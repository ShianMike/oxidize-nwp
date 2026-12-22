//! Discover, subset, retrieve and sample numerical weather prediction data.
//!
//! Resolve a forecast to its providers locally. Supply a UTC initialization
//! time and an integer lead in hours.
//!
//! ```
//! use oxidize_nwp::Query;
//!
//! let q = Query::new("gfs", "2025-01-01T00:00:00Z".parse()?, 3);
//! let sources = q.resolve()?;
//! assert!(sources[0].url.ends_with("pgrb2.0p25.f003"));
//! assert_eq!(q.valid_time()?.to_rfc3339(), "2025-01-01T03:00:00+00:00");
//! # Ok::<(), anyhow::Error>(())
//! ```
//!
//! Reuse the same [Client] across a batch to share connections and bound
//! concurrent transfers. A GRIB subset requires a remote index and range support.
//!
//! ```no_run
//! use oxidize_nwp::{Client, Download, Query};
//!
//! # async fn example() -> anyhow::Result<()> {
//! let sources = Query::new("gfs", "2025-01-01T00:00:00Z".parse()?, 3).resolve()?;
//! let client = Client::new(4)?;
//! let options = Download {
//!     pattern: Some(":TMP:2 m above ground:".into()),
//!     max_bytes: Some(10_000_000),
//!     ..Default::default()
//! };
//! let saved = client.fetch(&sources, "temperature.grib2", &options).await?;
//! println!("{} bytes", saved.receipt.bytes);
//! # Ok(())
//! # }
//! ```
//!
//! Read GRIB data into memory once for multiple sites and metadata inspection.
//!
//! ```no_run
//! # #[cfg(feature = "grid")]
//! # async fn read_fields() -> anyhow::Result<()> {
//! use oxidize_nwp::{Client, Query, grid::{Selection, Location}};
//! let q = Query::new("gfs", "2025-01-01T00:00:00Z".parse()?, 3);
//! let selection = Selection::Fields(":TMP:2 m above ground:");
//! let subset = Client::new(4)?.grib(&q.resolve()?, selection, 1_000_000).await?;
//! let sites = [Location { id: "Manila".into(), latitude: 14.6, longitude: 120.98 }];
//! let rows = subset.sample_many(&sites)?;
//! println!("{} fields, {} data bytes", rows.len(), subset.transfer.bytes);
//! # Ok(())
//! # }
//! ```
//!
//! Read a NetCDF time series in memory with a six-million-byte transfer cap.
//! Select dimensions by name and index, with inclusive endpoints.
//!
//! ```no_run
//! # #[cfg(feature = "netcdf")]
//! # async fn series() -> anyhow::Result<()> {
//! use oxidize_nwp::{Client, Query, netcdf::Selection};
//! let q = Query::new("aurora", "2026-12-18T00:00:00Z".parse()?, 0);
//! let fields = Selection::new("t2").at(14.6, 120.98).select("time", 1, 3)?;
//! let report = Client::new(4)?.netcdf(&q.resolve()?[0], Some(&fields), 6_000_000).await?;
//! println!("{:?}", report.selection);
//! # Ok(())
//! # }
//! ```
#![forbid(unsafe_code)]

pub mod archive;
pub mod arl;
mod artifact;
mod auth;
pub mod bufkit;
pub mod catalog;
mod client;
#[cfg(feature = "columnar")]
pub mod columnar;
pub mod discover;
pub mod geosphere;
mod location;
pub use location::{Location, validate_locations};
#[cfg(any(feature = "grid", feature = "netcdf", feature = "zarr"))]
mod geo;
#[cfg(feature = "grid")]
pub mod grads;
#[cfg(feature = "grid")]
pub mod grid;
pub mod inventory;
#[cfg(any(feature = "grid", feature = "zarr", feature = "netcdf"))]
mod lambert;
pub mod monitor;
pub mod mos;
mod ndfd;
#[cfg(feature = "netcdf")]
pub mod netcdf;
pub mod om;
pub mod point;
pub mod search;
mod single_zip;
#[cfg(feature = "grid")]
pub mod snow4;
mod weather_zip;
#[cfg(feature = "zarr")]
pub mod zarr;
pub use artifact::{Receipt, receipt_path, unpack, validate, verify};
pub use catalog::{Format, Model, Query, Source, ZipMember, model, models};
pub use client::{Availability, Client, Download, Saved};
pub use inventory::{ByteRange, Field, Inventory, Plan};
