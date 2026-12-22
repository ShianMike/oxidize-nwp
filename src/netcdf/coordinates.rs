//! CF auxiliary latitude and longitude on a structured grid.
use super::*;

const MAX_POINTS: u64 = 4_194_304;

fn same_shape(a: &NcVariable, b: &NcVariable) -> bool {
    a.dimensions.len() == b.dimensions.len()
        && a.dimensions
            .iter()
            .zip(&b.dimensions)
            .all(|(x, y)| x.name == y.name && x.size == y.size)
}

// A WRF subset can omit XLAT/XLONG while retaining the original Lambert
// C-grid geometry. Validate full dimensions before trusting the file centre.
// Face points sit half a cell outside the corresponding mass-grid edges.
fn wrf(nc: &NcFile, v: &NcVariable, q: &Selection, sites: &[(f64, f64)]) -> Result<Vec<Locations>> {
    let val = |name: &str| {
        nc.global_attribute(name)?
            .value
            .as_f64()
            .filter(|x| x.is_finite())
            .with_context(|| format!("invalid WRF {name}"))
    };
    ensure!(
        val("MAP_PROJ")? == 1. && val("POLE_LAT")? == 90. && val("POLE_LON")? == 0.,
        "unsupported WRF projection, select dimension indices"
    );
    let dx = val("DX")?;
    let dy = val("DY")?;
    let lat = val("CEN_LAT")?;
    let lon = val("CEN_LON")?;
    let meridian = val("STAND_LON")?;
    ensure!(
        dx > 0. && dy > 0. && lat.abs() < 90. && lon.abs() <= 360. && meridian.abs() <= 360.,
        "invalid WRF grid geometry"
    );
    let projection = crate::lambert::Lambert::spherical(
        6_370_000.,
        val("TRUELAT1")?.to_radians(),
        val("TRUELAT2")?.to_radians(),
        meridian,
    )?;
    let axis = |name: &str, key: &str| {
        let stagger = format!("{name}_stag");
        let dim = v
            .dimensions
            .iter()
            .find(|d| d.name == name || d.name == stagger)
            .context("expected WRF spatial dimensions")?;
        ensure!(
            dim.size >= 2
                && dim.size <= 1_000_000
                && val(key)? == dim.size as f64 + if dim.name == name { 1. } else { 0. },
            "WRF dimensions do not match the projected grid"
        );
        ensure!(
            !q.indices.contains_key(&dim.name),
            "spatial indices are already selected by latitude/longitude"
        );
        Ok::<_, anyhow::Error>(dim)
    };
    let cols = axis("west_east", "WEST-EAST_GRID_DIMENSION")?;
    let rows = axis("south_north", "SOUTH-NORTH_GRID_DIMENSION")?;
    let (xc, yc) = projection.xy(lat, lon);
    let x0 = xc - 0.5 * (cols.size - 1) as f64 * dx;
    let y0 = yc - 0.5 * (rows.size - 1) as f64 * dy;
    sites
        .iter()
        .map(|&(lat, lon)| {
            let (x, y) = projection.xy(lat, lon);
            let col = ((x - x0) / dx).round();
            let row = ((y - y0) / dy).round();
            ensure!(
                (0.0..cols.size as f64).contains(&col) && (0.0..rows.size as f64).contains(&row),
                "point outside WRF grid"
            );
            let (latitude, longitude) = projection.ll(x0 + dx * col, y0 + dy * row);
            let axes = BTreeMap::from([
                (cols.name.clone(), (col as u64, None)),
                (rows.name.clone(), (row as u64, None)),
            ]);
            Ok(Locations {
                axes,
                point: Some(GridPoint {
                    latitude,
                    longitude,
                }),
            })
        })
        .collect()
}

// HungaroMet publishes plain arrays with the NW or SW corner and signed
// resolution in global attributes. Positive Dy counts south from La1.
fn hungaromet(nc: &NcFile, v: &NcVariable, sites: &[(f64, f64)]) -> Result<Vec<Locations>> {
    let [.., rows, cols] = v.dimensions.as_slice() else {
        anyhow::bail!("expected two spatial dimensions")
    };
    ensure!(
        matches!(
            (rows.name.as_str(), cols.name.as_str()),
            ("maxLatPoints", "maxLonPoints") | ("south_north", "west_east")
        ),
        "unsupported implicit geographic axes"
    );
    let val = |name: &str| {
        nc.global_attribute(name)?
            .value
            .as_f64()
            .filter(|x| x.is_finite())
            .with_context(|| format!("invalid grid attribute {name}"))
    };
    let (x0, y0, dx, dy) = (val("Lo1")?, val("La1")?, val("Dx")?, -val("Dy")?);
    ensure!(
        (2..=1_000_000).contains(&rows.size)
            && (2..=1_000_000).contains(&cols.size)
            && val("Nx")? == cols.size as f64
            && val("Ny")? == rows.size as f64
            && dx > 0.
            && dy != 0.
            && x0.abs() <= 180.
            && y0.abs() <= 90.
            && (x0 + (cols.size - 1) as f64 * dx).abs() <= 180.
            && (y0 + (rows.size - 1) as f64 * dy).abs() <= 90.,
        "invalid HungaroMet grid geometry"
    );
    sites
        .iter()
        .map(|&(lat, lon)| {
            let row = ((lat - y0) / dy).round();
            let col = ((wrap(lon) - x0) / dx).round();
            ensure!(
                (0.0..rows.size as f64).contains(&row) && (0.0..cols.size as f64).contains(&col),
                "point outside HungaroMet grid"
            );
            let (latitude, longitude) = (y0 + row * dy, x0 + col * dx);
            Ok(Locations {
                axes: BTreeMap::from([
                    (rows.name.clone(), (row as u64, Some(latitude))),
                    (cols.name.clone(), (col as u64, Some(longitude))),
                ]),
                point: Some(GridPoint {
                    latitude,
                    longitude,
                }),
            })
        })
        .collect()
}

pub(super) fn locate(
    nc: &NcFile,
    v: &NcVariable,
    q: &Selection,
    sites: &[(f64, f64)],
) -> Result<Vec<Locations>> {
    let variables = nc.variables()?;
    let declared = attr(v, "coordinates").unwrap_or_default();
    let mut candidates = [Vec::new(), Vec::new()];
    for field in variables {
        if !(2..=3).contains(&field.dimensions.len())
            || !field.dimensions.iter().all(|d| {
                v.dimensions
                    .iter()
                    .any(|dim| dim.name == d.name && dim.size == d.size)
            })
        {
            continue;
        }
        if let Some(role) = geographic_role(field) {
            candidates[role as usize].push(field);
        }
    }
    // Prefer a pair explicitly named by the data variable. Otherwise accept
    // only one unambiguous pair on the same dimensions (including staggering).
    let explicit = |coord: &NcVariable| declared.split_whitespace().any(|n| n == coord.name);
    if candidates.iter().flatten().any(|c| explicit(c)) {
        for group in &mut candidates {
            group.retain(|c| explicit(c));
        }
    }
    let [ys, xs] = &candidates;
    if ys.is_empty()
        && xs.is_empty()
        && nc.global_attribute("Lo1").is_ok()
        && nc.global_attribute("MAP_PROJ").is_err()
    {
        return hungaromet(nc, v, sites);
    }
    // Some native subsets retain the CLAT field but no
    // longitude. It cannot supply a geographic coordinate pair on its own.
    if (ys.is_empty() || xs.is_empty())
        && v.dimensions
            .iter()
            .any(|d| matches!(d.name.as_str(), "west_east" | "west_east_stag"))
        && nc.global_attribute("MAP_PROJ").is_ok()
    {
        return wrf(nc, v, q, sites);
    }
    ensure!(
        ys.len() == 1 && xs.len() == 1 && same_shape(ys[0], xs[0]),
        "point sampling needs geographic axes or a matching latitude/longitude grid, select dimension indices for this field"
    );
    let (y, x) = (ys[0], xs[0]);
    let dims = &y.dimensions;
    let [rows, cols] = &dims[dims.len() - 2..] else {
        unreachable!()
    };
    ensure!(
        rows.name != cols.name && rows.size >= 2 && cols.size >= 2,
        "expected a 2D coordinate grid"
    );
    ensure!(
        rows.size.saturating_mul(cols.size) <= MAX_POINTS,
        "coordinate grid exceeds {MAX_POINTS} cells, select by dimension index"
    );
    ensure!(
        !q.indices.contains_key(&rows.name) && !q.indices.contains_key(&cols.name),
        "spatial indices are already selected by latitude/longitude"
    );
    let mut selections = Vec::new();
    // NOAA regulargrid files store geographic axes twice as full 2D
    // arrays. Check the actual neighbourhood before trusting a layout.
    if dims.len() == 2
        && sites.len() <= 8
        && rows.name == "ny"
        && cols.name == "nx"
        && y.name == "Latitude"
        && x.name == "Longitude"
        && attr(y, "long_name").as_deref() == Some("Latitude in common grid")
        && attr(x, "long_name").as_deref() == Some("Longitude in common grid")
        && let Some(grid) = crate::catalog::ofs::GRIDS
            .iter()
            .find(|g| g.ny == rows.size && g.nx == cols.size)
        && let Some(points) = regular_grid(nc, grid, sites)?
    {
        return Ok(points);
    }
    if dims.len() == 3 {
        let time = &dims[0];
        ensure!(
            time.name.to_ascii_lowercase().contains("time") && time.size > 0,
            "expected 2D coordinates or one time axis"
        );
        let &(start, end) = q.indices.get(&time.name).unwrap_or(&(0, time.size - 1));
        ensure!(
            start == end && start < time.size,
            "time-dependent grid, select a single {} index",
            time.name
        );
        selections.push(span(start, end));
    }
    selections.extend([span(0, rows.size - 1), span(0, cols.size - 1)]);
    let slice = NcSliceInfo { selections };
    let yy = nc.read_variable_slice_unpacked_masked(&y.name, &slice)?;
    let xx = nc.read_variable_slice_unpacked_masked(&x.name, &slice)?;
    ensure!(
        yy.len() as u64 == rows.size * cols.size,
        "invalid coordinate count"
    );
    let width = cols.size as usize;
    let yy = yy.as_slice().context("non-contiguous latitude")?;
    let xx = xx.as_slice().context("non-contiguous longitude")?;
    sites
        .iter()
        .map(|&(lat, lon)| {
            let i = closest(yy, xx, width, lat, lon)
                .with_context(|| format!("location {lat}, {lon}"))?;
            let mut axes = BTreeMap::new();
            axes.insert(rows.name.clone(), ((i / width) as u64, None));
            axes.insert(cols.name.clone(), ((i % width) as u64, None));
            Ok(Locations {
                axes,
                point: Some(GridPoint {
                    latitude: yy[i],
                    longitude: wrap(xx[i]),
                }),
            })
        })
        .collect()
}

fn regular_grid(
    nc: &NcFile,
    grid: &crate::catalog::ofs::Regular,
    sites: &[(f64, f64)],
) -> Result<Option<Vec<Locations>>> {
    let mut result = Vec::with_capacity(sites.len());
    for &(lat, lon) in sites {
        let start = |v: f64, origin: f64, len: u64| {
            (((v - origin) / grid.step).round() as u64)
                .saturating_sub(1)
                .min(len - 3)
        };
        let row = start(lat, grid.south, grid.ny);
        let col = start(wrap(lon), grid.west, grid.nx);
        let slice = NcSliceInfo {
            selections: vec![span(row, row + 2), span(col, col + 2)],
        };
        let yy = nc.read_variable_slice_unpacked_masked("Latitude", &slice)?;
        let xx = nc.read_variable_slice_unpacked_masked("Longitude", &slice)?;
        let yy = yy.as_slice().context("non-contiguous latitude")?;
        let xx = xx.as_slice().context("non-contiguous longitude")?;
        if !matches_regular(grid, row, col, yy, xx) {
            return Ok(None);
        }
        // Use the same spherical distance, edge check and tie order as
        // the scan, including a half-cell margin at the domain boundary.
        let i = closest(yy, xx, 3, lat, lon)
            .with_context(|| format!("{} location {lat}, {lon}", grid.id))?;
        let mut axes = BTreeMap::new();
        axes.insert("ny".into(), (row + (i / 3) as u64, None));
        axes.insert("nx".into(), (col + (i % 3) as u64, None));
        result.push(Locations {
            axes,
            point: Some(GridPoint {
                latitude: yy[i],
                longitude: wrap(xx[i]),
            }),
        });
    }
    Ok(Some(result))
}

fn matches_regular(
    g: &crate::catalog::ofs::Regular,
    row: u64,
    col: u64,
    yy: &[f64],
    xx: &[f64],
) -> bool {
    yy.len() == 9
        && xx.len() == 9
        && (0..9).all(|i| {
            let lat = g.south + g.step * (row + (i / 3) as u64) as f64;
            let lon = g.west + g.step * (col + (i % 3) as u64) as f64;
            (yy[i] - lat).abs() < 1e-9 && (xx[i] - lon).abs() < 1e-9
        })
}

#[test]
fn common_grid_requires_all_neighbours_to_match() {
    for g in crate::catalog::ofs::GRIDS {
        let (row, col) = (g.ny - 3, g.nx - 3);
        let mut yy =
            std::array::from_fn::<_, 9, _>(|i| g.south + g.step * (row + (i / 3) as u64) as f64);
        let xx =
            std::array::from_fn::<_, 9, _>(|i| g.west + g.step * (col + (i % 3) as u64) as f64);
        assert!(matches_regular(g, row, col, &yy, &xx));
        assert_eq!(closest(&yy, &xx, 3, yy[8], xx[8] + 360.).unwrap(), 8);
        yy[6] += 0.001;
        assert!(!matches_regular(g, row, col, &yy, &xx));
        yy[6] = f64::NAN;
        assert!(!matches_regular(g, row, col, &yy, &xx));
    }
}

// Minimise the haversine of the angular distance. Longitude wraps naturally,
// and there is no inverse trigonometry in the inner loop.
fn closest(ys: &[f64], xs: &[f64], width: usize, lat: f64, lon: f64) -> Result<usize> {
    ensure!(
        width >= 2
            && ys.len() == xs.len()
            && ys.len().is_multiple_of(width)
            && ys.len() / width >= 2,
        "invalid coordinate shape"
    );
    let valid = |i: usize| (-90.0..=90.).contains(&ys[i]) && (-360.0..=360.).contains(&xs[i]);
    let cos = lat.to_radians().cos();
    let mut best = f64::INFINITY;
    let mut index = 0;
    for i in 0..ys.len() {
        if !valid(i) {
            continue;
        }
        let dy = ((ys[i] - lat) * 0.5).to_radians().sin();
        if dy * dy >= best {
            continue;
        }
        let dx = ((xs[i] - lon) * 0.5).to_radians().sin();
        let distance = dy * dy + cos * ys[i].to_radians().cos() * dx * dx;
        if distance < best {
            best = distance;
            index = i;
        }
    }
    ensure!(best.is_finite(), "no valid cells on coordinate grid");
    if best <= 1e-24 {
        return Ok(index);
    }
    // Estimate local row and column vectors from adjacent centres, including
    // one-sided differences at edges. Reject out-of-domain and masked gaps.
    let i = index;
    let scale = ys[i].to_radians().cos();
    let offset = |y: f64, x: f64| [wrap(x - xs[i]) * scale, y - ys[i]];
    let step = |stride: usize, k: usize, n: usize| -> Result<[f64; 2]> {
        let before = if k > 0 && valid(i - stride) {
            i - stride
        } else {
            i
        };
        let after = if k + 1 < n && valid(i + stride) {
            i + stride
        } else {
            i
        };
        ensure!(after != before, "missing adjacent grid coordinates");
        let div = ((after - before) / stride) as f64;
        let a = offset(ys[before], xs[before]);
        let b = offset(ys[after], xs[after]);
        Ok([(b[0] - a[0]) / div, (b[1] - a[1]) / div])
    };
    let height = ys.len() / width;
    let (row, col) = (i / width, i % width);
    let [ax, ay] = step(1, col, width)?;
    let [bx, by] = step(width, row, height)?;
    let [dx, dy] = offset(lat, lon);
    let det = ax * by - ay * bx;
    ensure!(
        det.abs() > 1e-16,
        "degenerate coordinate grid, select dimension indices"
    );
    let dc = (dx * by - dy * bx) / det;
    let dr = (ax * dy - ay * dx) / det;
    let inside = |k: usize, n: usize, d: f64| {
        d.abs() <= 1. && (k != 0 || d >= -0.501) && (k + 1 != n || d <= 0.501)
    };
    ensure!(
        inside(row, height, dr) && inside(col, width, dc),
        "point outside model domain"
    );
    Ok(index)
}

#[test]
fn spherical_selection_and_edges() {
    let y = [10., 10.1, 10.2, 9., 9.1, 9.2];
    let x = [178., 179., -180., 178.2, 179.2, -179.8];
    assert_eq!(closest(&y, &x, 3, 9.25, 180.15).unwrap(), 5);
    assert_eq!(closest(&y, &x, 3, 10., -181.2).unwrap(), 1);
    assert!(closest(&y, &x, 3, 10., -179.).is_err());
    assert!(closest(&y, &x, 3, 10.9, 179.).is_err());
    assert!(closest(&y, &x[..4], 3, 9., 178.).is_err());
    assert!(closest(&[f64::NAN; 6], &x, 3, 9., 178.).is_err());
}
