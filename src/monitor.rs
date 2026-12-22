//! Small compatibility checks for operational pipelines.
use crate::{Availability, Client, Inventory};
use anyhow::{Context, Result, ensure};
use serde::Serialize;
use std::collections::BTreeSet;

#[derive(Debug, Serialize)]
pub struct Compatibility {
    pub source: String,
    pub ranges: bool,
    pub remote_bytes: Option<u64>,
    pub fields: Option<usize>,
    /// Digest of unique variable and level pairs, independent of order and offsets.
    pub schema: Option<String>,
}

fn schema(inventory: &Inventory, bytes: Option<u64>, required: &[String]) -> Result<String> {
    let mut pairs = BTreeSet::new();
    for field in &inventory.fields {
        if let Some(size) = bytes {
            ensure!(
                field.offset < size && field.length.is_none_or(|n| n <= size - field.offset),
                "inventory points past end of data"
            );
        }
        pairs.insert((&field.variable, &field.level));
    }
    ensure!(!pairs.is_empty(), "empty inventory");
    for pattern in required {
        inventory
            .plan(pattern)
            .with_context(|| format!("missing or invalid required field {pattern:?}"))?;
    }
    Ok(blake3::hash(&serde_json::to_vec(&pairs)?)
        .to_hex()
        .to_string())
}

impl Client {
    /// Check the exact mirror probed. An index on a different mirror cannot mask a failure.
    pub async fn compatibility(
        &self,
        a: &Availability,
        required: &[String],
    ) -> Result<Compatibility> {
        let mut result = Compatibility {
            source: a.source.name.clone(),
            ranges: a.ranges,
            remote_bytes: a.bytes,
            fields: None,
            schema: None,
        };
        if a.source.index.is_some() || !required.is_empty() {
            ensure!(a.ranges, "range requests unavailable");
            let (_, inv) = self.inventory(std::slice::from_ref(&a.source)).await?;
            result.fields = Some(inv.fields.len());
            result.schema = Some(schema(&inv, a.bytes, required)?);
        }
        Ok(result)
    }
}

#[test]
fn inventory_drift() {
    let a = Inventory::parse(
        "1:0:d=2026010100:TMP:2 m above ground:anl:\n2:200:d=2026010100:RH:2 m above ground:anl:\n",
    )
    .unwrap();
    let b = Inventory::parse(
        "1:0:d=2026010200:RH:2 m above ground:anl:\n2:140:d=2026010200:TMP:2 m above ground:anl:\n",
    )
    .unwrap();
    assert_eq!(
        schema(&a, Some(300), &["TMP".into()]).unwrap(),
        schema(&b, None, &[]).unwrap()
    );
    assert!(schema(&a, Some(200), &[]).is_err());
    assert!(schema(&a, None, &["TMP".into(), "UGRD".into()]).is_err());
    let c = Inventory::parse("1:0:d=2026010200:TMP:850 mb:anl:\n").unwrap();
    assert_ne!(
        schema(&a, None, &[]).unwrap(),
        schema(&c, None, &[]).unwrap()
    );
}
