//! Stream spatial subsets to Arrow IPC files or Parquet row groups.
//! The GRIB decoder holds one field and the matching coordinates in memory.
use crate::grid::{self, Bounds};
use anyhow::Result;
use arrow_array::{
    RecordBatch,
    builder::{Float32Builder, Float64Builder, StringBuilder, UInt8Builder, UInt64Builder},
};
use arrow_schema::{DataType::*, Field, Schema};
use parquet::{arrow::ArrowWriter, basic::Compression, file::properties::WriterProperties};
use std::{io::Write, path::Path, sync::Arc};

#[derive(Debug, Clone, Copy)]
pub enum Format {
    Arrow,
    Parquet,
}

const BATCH: usize = 16_384;

fn schema() -> Arc<Schema> {
    Arc::new(Schema::new(vec![
        Field::new("field", UInt64, false),
        Field::new("variable", Utf8, false),
        Field::new("level_type", UInt8, true),
        Field::new("level", Float64, true),
        Field::new("reference_time", Utf8, false),
        Field::new("valid_time", Utf8, true),
        Field::new("row", UInt64, false),
        Field::new("column", UInt64, false),
        Field::new("latitude", Float64, false),
        Field::new("longitude", Float64, false),
        Field::new("value", Float32, true),
    ]))
}

#[derive(Default)]
struct Rows {
    field: UInt64Builder,
    variable: StringBuilder,
    level_type: UInt8Builder,
    level: Float64Builder,
    reference_time: StringBuilder,
    valid_time: StringBuilder,
    row: UInt64Builder,
    column: UInt64Builder,
    latitude: Float64Builder,
    longitude: Float64Builder,
    value: Float32Builder,
    count: usize,
}
impl Rows {
    fn finish(&mut self) -> Result<RecordBatch> {
        self.count = 0;
        Ok(RecordBatch::try_new(
            schema(),
            vec![
                Arc::new(self.field.finish()),
                Arc::new(self.variable.finish()),
                Arc::new(self.level_type.finish()),
                Arc::new(self.level.finish()),
                Arc::new(self.reference_time.finish()),
                Arc::new(self.valid_time.finish()),
                Arc::new(self.row.finish()),
                Arc::new(self.column.finish()),
                Arc::new(self.latitude.finish()),
                Arc::new(self.longitude.finish()),
                Arc::new(self.value.finish()),
            ],
        )?)
    }
}

/// Deliver typed record batches directly to an in-process Arrow consumer.
pub fn batches(
    path: impl AsRef<Path>,
    bounds: Bounds,
    fields: &[usize],
    mut emit: impl FnMut(RecordBatch) -> Result<()>,
) -> Result<u64> {
    let mut r = Rows::default();
    let rows = grid::visit_cells(path, bounds, fields, |m, c, v| {
        r.field.append_value(m.field as u64);
        r.variable.append_value(&m.variable);
        r.level_type.append_option(m.level_type);
        r.level.append_option(m.level);
        r.reference_time.append_value(&m.reference_time);
        r.valid_time.append_option(m.valid_time.as_deref());
        r.row.append_value(c.row as u64);
        r.column.append_value(c.column as u64);
        r.latitude.append_value(c.latitude);
        r.longitude.append_value(c.longitude);
        r.value.append_option(v);
        r.count += 1;
        if r.count == BATCH {
            emit(r.finish()?)?;
        }
        Ok(())
    })?;
    if r.count > 0 {
        emit(r.finish()?)?;
    }
    Ok(rows)
}

pub fn export(
    path: impl AsRef<Path>,
    bounds: Bounds,
    fields: &[usize],
    output: impl Write + Send,
    format: Format,
) -> Result<u64> {
    match format {
        Format::Arrow => {
            let mut w = arrow_ipc::writer::FileWriter::try_new(output, &schema())?;
            let n = batches(path, bounds, fields, |batch| Ok(w.write(&batch)?))?;
            w.finish()?;
            Ok(n)
        }
        Format::Parquet => {
            let props = WriterProperties::builder()
                .set_compression(Compression::SNAPPY)
                .set_max_row_group_size(BATCH * 4)
                .build();
            let mut w = ArrowWriter::try_new(output, schema(), Some(props))?;
            let n = batches(path, bounds, fields, |batch| Ok(w.write(&batch)?))?;
            w.close()?;
            Ok(n)
        }
    }
}
