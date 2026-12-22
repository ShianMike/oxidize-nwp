//! NDFD valid times come from GRIB section 4, independent of the file name.
use super::*;
use crate::Query;
use chrono::{DateTime, SecondsFormat, Utc};

/// Select by WMO issue time and by the forecast time within that issue.
/// With no issue, look up the last publication through the cutoff (default now).
/// With no forecast selector, list all times or sample the first message at sites.
#[derive(Debug, Default)]
pub struct NdfdQuery<'a> {
    /// Sector name, or "auto" / "auto-extended" for a common grid covering all sites.
    pub product: &'a str,
    pub variable: &'a str,
    pub run: Option<DateTime<Utc>>,
    pub as_of: Option<DateTime<Utc>>,
    pub message: Option<usize>,
    pub valid: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize)]
pub struct NdfdReport {
    pub issue: DateTime<Utc>,
    pub product: String,
    pub variable: String,
    pub transfer: Transfer,
    /// Field numbers correspond to the one-based message within this file.
    pub fields: Vec<FieldSamples>,
}

fn choose_product(product: &str, variable: &str, sites: &[Location]) -> Result<String> {
    if !matches!(product, "auto" | "auto-extended") {
        return Ok(product.to_owned());
    }
    ensure!(
        !sites.is_empty(),
        "automatic NDFD sector selection requires locations"
    );
    let m = crate::model("ndfd")?;
    let var = if variable.is_empty() {
        "temp"
    } else {
        variable
    };
    let suffix = &product["auto".len()..];
    for sector in ["guam", "puertori", "hawaii", "alaska", "conus", "oceanic"] {
        let name = format!("{sector}{suffix}");
        if m.variables(&name).contains(&var)
            && sites
                .iter()
                .all(|p| crate::om::ndfd_contains(sector, p.latitude, p.longitude))
        {
            return Ok(name);
        }
    }
    bail!("no single NDFD grid covers all requested sites for {var}")
}

impl Client {
    /// Read a bounded inventory or one forecast. The limit applies to the
    /// object ranges, including preceding bulletin headers. Publication listings
    /// use a separate metadata request and an exact run skips that lookup.
    pub async fn ndfd(
        &self,
        selection: &NdfdQuery<'_>,
        locations: &[Location],
        max_bytes: u64,
    ) -> Result<NdfdReport> {
        ensure!(
            selection.run.is_none() || selection.as_of.is_none(),
            "choose run or as_of"
        );
        ensure!(
            selection.message.is_none() || selection.valid.is_none(),
            "choose message or valid time"
        );
        ensure!(
            selection.message.is_none_or(|n| (1..=128).contains(&n)),
            "message must be 1 to 128"
        );
        ensure!(
            (1..=134_217_728).contains(&max_bytes),
            "NDFD transfer limit must be 1 to 134217728 bytes"
        );
        if !locations.is_empty() {
            validate_locations(locations)?;
        }
        let time = selection.run.or(selection.as_of).unwrap_or_else(Utc::now);
        let mut q = Query::new("ndfd", time, 0)
            .product(choose_product(
                selection.product,
                selection.variable,
                locations,
            )?)
            .variable(selection.variable);
        if selection.run.is_none() {
            use chrono::Timelike;
            q.run = time
                .with_second(0)
                .and_then(|t| t.with_nanosecond(0))
                .context("invalid NDFD cutoff")?;
            q = q.normalized()?;
            q.run = self.ndfd_issues(&q, 1).await?[0];
        }
        let q = q.normalized()?;
        let sources = q.resolve()?;
        let variable = if q.variable.is_empty() {
            crate::model("ndfd")?.variables(&q.product)[0].to_owned()
        } else {
            q.variable
        };
        let mut left = max_bytes;
        let (transfer, fields) = read(self, &sources[0], selection, locations, &mut left).await?;
        Ok(NdfdReport {
            issue: q.run,
            product: q.product,
            variable,
            transfer,
            fields,
        })
    }
}

async fn read(
    client: &Client,
    src: &Source,
    selection: &NdfdQuery<'_>,
    locations: &[Location],
    left: &mut u64,
) -> Result<(Transfer, Vec<FieldSamples>)> {
    let first = selection.message.unwrap_or(1);
    let valid = selection
        .valid
        .map(|t| t.to_rfc3339_opts(SecondsFormat::AutoSi, true));
    let mut reader = Reader::start(client, src, Selection::Message(first), left, 0).await?;
    let mut fields = Vec::new();
    for i in first..=128 {
        if i != first {
            reader.bulletin(reader.trailer + 4, true).await?;
        }
        let section1 = reader.next;
        let metadata = reader.bulletin_metadata(i).await?;
        if valid.is_none() || metadata.valid_time == valid {
            if !locations.is_empty() {
                reader.next = section1;
                let mut field = reader.sample(1, locations).await?;
                field.metadata.field = i;
                fields.push(field);
            } else {
                fields.push(FieldSamples {
                    metadata,
                    points: vec![],
                });
            }
            if !locations.is_empty() || selection.message.is_some() || valid.is_some() {
                reader.transfer.message = Some(i);
                return Ok((reader.transfer, fields));
            }
        }
        if reader.trailer + 4 == reader.transfer.object_bytes {
            ensure!(
                valid.is_none(),
                "no NDFD bulletin valid at {}",
                valid.as_deref().unwrap_or_default()
            );
            reader.transfer.message = None;
            return Ok((reader.transfer, fields));
        }
    }
    bail!("NDFD file exceeds 128 bulletins")
}

impl Reader<'_> {
    async fn bulletin_metadata(&mut self, number: usize) -> Result<Metadata> {
        let r = self.expect(1).await?;
        let ident = Identification::parse(self.metadata_bytes(r).await?)?;
        let (mut id, mut r) = self.section().await?;
        if id == 2 {
            (id, r) = self.section().await?;
        }
        ensure!(id == 3, "missing NDFD grid section");
        let grid = GridDefinition::parse(self.metadata_bytes(r).await?)?;
        let r = self.expect(4).await?;
        let product = ProductDefinition::parse(self.metadata_bytes(r).await?)?;
        Ok(describe(&grid, &product, &ident, self.discipline, number))
    }
}

#[test]
fn common_grid_respects_period_location_and_variable() {
    let site = |lat, lon| Location {
        id: format!("{lat}"),
        latitude: lat,
        longitude: lon,
    };
    for (lat, lon, sector) in [
        (13.5, 144.8, "guam"),
        (18.42, -66.09, "puertori"),
        (21.31, -157.86, "hawaii"),
        (61.22, -149.9, "alaska"),
        (35.22, -97.44, "conus"),
    ] {
        let point = site(lat, lon);
        assert_eq!(
            choose_product("auto", "", std::slice::from_ref(&point)).unwrap(),
            sector
        );
        assert_eq!(
            choose_product("auto-extended", "temp", &[point]).unwrap(),
            format!("{sector}-extended")
        );
    }
    let sites = [site(13.5, 144.8), site(21.31, -157.86)];
    assert_eq!(choose_product("auto", "wdir", &sites).unwrap(), "oceanic");
    assert!(choose_product("auto", "", &sites).is_err());
    assert!(choose_product("auto", "", &[]).is_err());
    assert!(choose_product("auto", "temp", &[site(14.6, 120.98)]).is_err());
}
