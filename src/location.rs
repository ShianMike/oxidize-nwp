use anyhow::{Context, Result, ensure};
use serde::{Deserialize, Serialize};

pub(crate) fn coordinates(lat: f64, lon: f64) -> Result<()> {
    ensure!(
        (-90.0..=90.0).contains(&lat) && (-180.0..=360.0).contains(&lon),
        "invalid coordinates"
    );
    Ok(())
}

/// An input site in degrees. IDs must be nonempty and unique within the request.
#[derive(Debug, Clone, Deserialize, Serialize)]
pub struct Location {
    pub id: String,
    pub latitude: f64,
    pub longitude: f64,
}

/// Check coordinates and unique site IDs before initiating a transfer.
pub fn validate_locations(locations: &[Location]) -> Result<()> {
    ensure!(!locations.is_empty(), "no sampling locations");
    let mut ids = std::collections::HashSet::new();
    for loc in locations {
        ensure!(
            !loc.id.trim().is_empty() && ids.insert(&loc.id),
            "empty or duplicate location ID {:?}",
            loc.id
        );
        coordinates(loc.latitude, loc.longitude)
            .with_context(|| format!("location {:?}", loc.id))?;
    }
    Ok(())
}
