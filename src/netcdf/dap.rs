//! Small selections from files with large compressed chunks. Request only
//! the DAP2 array. Read CF metadata and coordinates from the direct file.
use super::Axis;
use anyhow::{Context, Result, ensure};
use ndarray::{Array1, ArrayD};
use netcdf_reader::{NcVariable, masked::MaskParams, unpack::UnpackParams};

use crate::catalog::{gdex::ROOT, nordic::ROOT as MET};

const NCI: &str = "https://thredds.nci.org.au/thredds/";

type Dataset<'a> = (&'static str, &'a str);

pub(super) fn dataset(url: &str) -> Option<Dataset<'_>> {
    let root = [ROOT, MET, NCI]
        .into_iter()
        .find(|root| url.starts_with(root))?;
    let path = url.strip_prefix(root)?.strip_prefix("fileServer/")?;
    // Only these archives have verified DAP2 Grid layouts and exact
    // file-to-DAP path equivalence. Never infer a second host from a URL.
    let known = match root {
        MET => matches!(
            path.split('/').next()?,
            "metpparchivev4" | "metpparchivev3" | "metppltcarchivev1"
        ),
        NCI => {
            path.starts_with("wr45/ops_aps3/access-")
                || [
                    "ux62/access-s2/hindcast/",
                    "ux62/access-s2/extension/hindcast/",
                ]
                .iter()
                .any(|base| {
                    path.strip_prefix(base).is_some_and(|p| {
                        p.starts_with("raw_model/atmos/") || p.starts_with("calibrated/atmos/")
                    })
                })
        }
        _ => path.starts_with("files/d113001/"),
    };
    (known
        && path.ends_with(".nc")
        && path
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'/' | b'_' | b'.' | b'-'))
        && !path.split('/').any(|s| matches!(s, "" | ".." | ".")))
    .then_some((root, path))
}

pub(super) struct Projection {
    pub url: String,
    header: String,
    count: usize,
}

impl Projection {
    pub fn new((root, path): Dataset<'_>, name: &str, axes: &[Axis]) -> Result<Self> {
        let valid =
            |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_');
        ensure!(valid(name), "unsupported OPeNDAP field name");
        let mut url = format!("{root}dodsC/{path}.dods?{name}.{name}");
        let mut header = format!("Dataset {{ Structure {{ Float32 {name}");
        let mut count = 1u64;
        for axis in axes {
            ensure!(
                valid(&axis.name) && axis.last >= axis.first,
                "invalid OPeNDAP dimension"
            );
            let n = (axis.last - axis.first)
                .checked_add(1)
                .context("OPeNDAP dimension overflow")?;
            count = count.checked_mul(n).context("OPeNDAP size overflow")?;
            ensure!(count <= super::MAX_OUTPUT, "OPeNDAP selection too large");
            // MET's HTTP server rejects literal brackets in a query.
            if root == MET || root == NCI {
                url.push_str(&format!("%5B{}:1:{}%5D", axis.first, axis.last));
            } else {
                url.push_str(&format!("[{}:1:{}]", axis.first, axis.last));
            }
            header.push_str(&format!("[{} = {n}]", axis.name));
        }
        header.push_str(&format!("; }} {name}; }} {path};"));
        Ok(Self {
            url,
            header,
            count: count as usize,
        })
    }

    pub fn max_bytes(&self) -> usize {
        8192 + 8 + 4 * self.count
    }

    fn decode(&self, body: &[u8]) -> Result<ArrayD<f64>> {
        let header_len = body
            .len()
            .checked_sub(8 + 4 * self.count)
            .context("truncated OPeNDAP data")?;
        ensure!(header_len <= 8192, "unexpected OPeNDAP header size");
        let (head, raw) = body.split_at(header_len);
        let head = std::str::from_utf8(head)?
            .trim_end()
            .strip_suffix("Data:")
            .context("expected a DAP2 data response")?;
        ensure!(
            head.split_ascii_whitespace()
                .eq(self.header.split_ascii_whitespace()),
            "OPeNDAP dataset, variable or dimensions do not match the source"
        );
        // DAP2 Float32 arrays carry both the DAP and XDR element counts.
        let n = (self.count as u32).to_be_bytes();
        ensure!(
            raw[..4] == n && raw[4..8] == n,
            "unexpected OPeNDAP array length"
        );
        Ok(Array1::from_iter(
            raw[8..]
                .as_chunks::<4>()
                .0
                .iter()
                .map(|b| f64::from(f32::from_be_bytes(*b))),
        )
        .into_dyn())
    }

    pub fn values(&self, var: &NcVariable, body: &[u8]) -> Result<ArrayD<f64>> {
        let mut values = self.decode(body)?;
        if let Some(mask) = MaskParams::from_variable(var) {
            mask.apply(&mut values);
        }
        if let Some(scale) = UnpackParams::from_variable(var) {
            scale.apply(&mut values);
        }
        Ok(values)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn nci_only_projects_verified_grids() {
        for p in [
            "wr45/ops_aps3/access-g/1/20230101/0000/fc/sfc/temp_scrn.nc",
            "ux62/access-s2/extension/hindcast/raw_model/atmos/tas/monthly/e01/ma_tas_20190101_e01.nc",
            "ux62/access-s2/hindcast/calibrated/atmos/pr/daily/e01/daq5_pr_20050101_e01.nc",
        ] {
            assert_eq!(dataset(&format!("{NCI}fileServer/{p}")), Some((NCI, p)));
        }
        for p in [
            "ux62/access-s2/hindcast/raw_model/ice/s.nc",
            "wr45/ops_aps3/access-sy/../s.nc",
            "rr6/waves/temp.nc",
            "wr45/ops_aps3/access-g/temp.nc?bad",
        ] {
            assert_eq!(dataset(&format!("{NCI}fileServer/{p}")), None);
        }
    }

    #[test]
    fn constrained_float_data_requires_exact_source_shape_and_both_lengths() {
        let path = "files/d113001/ec.oper.an.pl/202501/test.nc";
        let url = format!("{ROOT}fileServer/{path}");
        assert_eq!(dataset(&url), Some((ROOT, path)));
        assert!(dataset(&format!("{url}?x=1")).is_none());
        assert!(dataset(&url.replace("d113001", "d113001/..")).is_none());
        assert!(dataset(&url.replace("fileServer", "dodsC")).is_none());
        let axis = Axis {
            name: "level".into(),
            first: 2,
            last: 3,
            units: None,
            coordinates: None,
            timestamps: None,
        };
        let met_path = "metpparchivev4/2025/01/01/met_analysis_1_0km_nordic_20250101T00Z.nc";
        let met_url = format!("{MET}fileServer/{met_path}");
        let ds = dataset(&met_url).unwrap();
        assert_eq!(ds, (MET, met_path));
        assert!(dataset(&met_url.replace("metpparchivev4", "metpparchivev40")).is_none());
        assert!(dataset(&met_url.replace("thredds.met.no", "example.org")).is_none());
        assert!(dataset(&met_url.replace("2025/01", "../01")).is_none());
        let sample =
            Projection::new(ds, "air_temperature_2m", std::slice::from_ref(&axis)).unwrap();
        assert_eq!(
            sample.url,
            format!("{MET}dodsC/{met_path}.dods?air_temperature_2m.air_temperature_2m%5B2:1:3%5D")
        );
        let q = Projection::new((ROOT, path), "T", &[axis]).unwrap();
        assert_eq!(q.url, format!("{ROOT}dodsC/{path}.dods?T.T[2:1:3]"));
        let mut body=format!("Dataset {{\n    Structure {{\n        Float32 T[level = 2];\n    }} T;\n}} {path};\n\nData:\n").into_bytes();
        let start = body.len();
        body.extend(2u32.to_be_bytes().repeat(2));
        body.extend(272.5f32.to_be_bytes());
        body.extend((-6.25f32).to_be_bytes());
        assert_eq!(q.decode(&body).unwrap().as_slice().unwrap(), [272.5, -6.25]);
        for i in [
            start + 3,
            start + 7,
            body.iter().position(|&b| b == b'T').unwrap(),
            start - 9,
        ] {
            let mut bad = body.clone();
            bad[i] ^= 1;
            assert!(q.decode(&bad).is_err());
        }
        assert!(q.decode(&body[..body.len() - 1]).is_err());
        body.push(0);
        assert!(q.decode(&body).is_err());
    }
}
