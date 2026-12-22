use super::{Axes, Metadata, cell_value, metadata, open, wrap};
use anyhow::{Result, ensure};
use std::{collections::BTreeSet, path::Path};

/// Geographic bounds in degrees. Both edges are inclusive. A western
/// longitude greater than the eastern longitude crosses the date line.
#[derive(Debug, Clone, Copy)]
pub struct Bounds {
    west: f64,
    south: f64,
    east: f64,
    north: f64,
}

impl Bounds {
    pub fn new(west: f64, south: f64, east: f64, north: f64) -> Result<Self> {
        ensure!(
            (-180.0..=180.0).contains(&west)
                && (-180.0..=180.0).contains(&east)
                && (-90.0..=90.0).contains(&south)
                && (south..=90.0).contains(&north),
            "expected west,south,east,north in ±180° longitude and ±90° latitude"
        );
        Ok(Self {
            west,
            south,
            east,
            north,
        })
    }

    /// Representative sites for selecting a shared tile from a model catalog.
    /// Include the centre of the requested longitude arc, even across 180 degrees.
    pub fn sites(self) -> [super::Location; 5] {
        let east = if self.west > self.east {
            self.east + 360.
        } else {
            self.east
        };
        [
            ("sw", self.south, self.west),
            ("nw", self.north, self.west),
            ("se", self.south, self.east),
            ("ne", self.north, self.east),
            (
                "centre",
                (self.north + self.south) * 0.5,
                wrap((self.west + east) * 0.5),
            ),
        ]
        .map(|(id, latitude, longitude)| super::Location {
            id: id.into(),
            latitude,
            longitude,
        })
    }

    fn longitude(self, lon: f64) -> bool {
        if self.west > self.east {
            lon >= self.west || lon <= self.east
        } else {
            (self.west..=self.east).contains(&lon) || (lon == -180. && self.east == 180.)
        }
    }

    pub(super) fn contains(self, lon: f64, lat: f64) -> bool {
        (self.south..=self.north).contains(&lat) && self.longitude(wrap(lon))
    }

    pub(super) fn axes(self, axes: &Axes) -> (Vec<usize>, Vec<usize>) {
        (
            axes.xs
                .iter()
                .enumerate()
                .filter_map(|(i, &x)| self.longitude(wrap(x)).then_some(i))
                .collect(),
            axes.ys
                .iter()
                .enumerate()
                .filter_map(|(j, &y)| (self.south..=self.north).contains(&y).then_some(j))
                .collect(),
        )
    }

    pub(super) fn distance_east(self, x: f64) -> f64 {
        (x - self.west).rem_euclid(360.)
    }

    fn cells(self, axes: &Axes) -> Vec<Cell> {
        let mut cells = Vec::new();
        if let Some((projection, x0, y0)) = &axes.projection {
            for (row, y) in axes.ys.iter().enumerate() {
                for (column, x) in axes.xs.iter().enumerate() {
                    let (latitude, longitude) = projection.ll(x + x0, y + y0);
                    if (self.south..=self.north).contains(&latitude) && self.longitude(longitude) {
                        cells.push(Cell {
                            row,
                            column,
                            latitude,
                            longitude,
                        });
                    }
                }
            }
        } else {
            let (columns, rows) = self.axes(axes);
            for row in rows {
                cells.extend(columns.iter().map(|&column| Cell {
                    row,
                    column,
                    latitude: axes.ys[row],
                    longitude: wrap(axes.xs[column]),
                }));
            }
        }
        cells
    }
}

#[derive(Debug, Clone, Copy)]
pub struct Cell {
    pub row: usize,
    pub column: usize,
    pub latitude: f64,
    pub longitude: f64,
}

/// Visit cell centres inside a box, in message and scan order. Field numbers
/// are one-based. An empty selection means all fields. Decode one field at a
/// time, reusing the list of cells while the grid stays the same.
pub fn visit_cells(
    path: impl AsRef<Path>,
    bounds: Bounds,
    fields: &[usize],
    mut emit: impl FnMut(&Metadata, Cell, Option<f32>) -> Result<()>,
) -> Result<u64> {
    let file = open(path.as_ref())?;
    let selected = fields.iter().copied().collect::<BTreeSet<_>>();
    ensure!(
        selected.iter().all(|&i| i > 0 && i <= file.message_count()),
        "field number outside 1..={}",
        file.message_count()
    );
    let mut grid = None;
    let mut cells = Vec::new();
    let mut count = 0;
    for msg in file.messages() {
        if !selected.is_empty() && !selected.contains(&(msg.index() + 1)) {
            continue;
        }
        if super::projected1::matches(&msg) || grid.as_ref() != Some(msg.grid_definition()) {
            cells = bounds.cells(&Axes::new(&msg)?);
            grid = Some(msg.grid_definition().clone());
        }
        if cells.is_empty() {
            continue;
        }
        let m = metadata(&msg);
        let data = super::projected1::values(&msg)?;
        for &cell in &cells {
            emit(&m, cell, cell_value(&data, m.width, cell.column, cell.row)?)?;
            count += 1;
        }
    }
    ensure!(count > 0, "no grid cell centres inside these bounds");
    Ok(count)
}

#[test]
fn dateline_boundaries() {
    let b = Bounds::new(170., -2., -175., 2.).unwrap();
    assert!(b.longitude(170.) && b.longitude(-180.) && b.longitude(-175.));
    assert!(!b.longitude(0.) && !b.longitude(-170.));
    assert!(Bounds::new(175., 0., 180., 10.).unwrap().longitude(-180.));
    assert!(Bounds::new(0., 1., 3., -1.).is_err());
    assert!(Bounds::new(0., -90., f64::NAN, 90.).is_err());
}
