use std::fs::File;
use std::path::Path;

use polars::prelude::*;

use crate::model::ColumnInfo;

pub struct TablePage {
    pub columns: Vec<ColumnInfo>,
    pub rows: Vec<Vec<serde_json::Value>>,
    pub total_rows: u64,
}

fn json_value(value: AnyValue) -> serde_json::Value {
    match value {
        AnyValue::Null => serde_json::Value::Null,
        AnyValue::Boolean(value) => serde_json::Value::Bool(value),
        AnyValue::Int8(value) => serde_json::Value::from(value),
        AnyValue::Int16(value) => serde_json::Value::from(value),
        AnyValue::Int32(value) => serde_json::Value::from(value),
        AnyValue::Int64(value) => serde_json::Value::from(value),
        AnyValue::UInt8(value) => serde_json::Value::from(value),
        AnyValue::UInt16(value) => serde_json::Value::from(value),
        AnyValue::UInt32(value) => serde_json::Value::from(value),
        AnyValue::UInt64(value) => serde_json::Value::from(value),
        AnyValue::Float32(value) => serde_json::Value::from(value),
        AnyValue::Float64(value) => serde_json::Value::from(value),
        AnyValue::String(value) => serde_json::Value::String(value.to_string()),
        other => serde_json::Value::String(other.to_string()),
    }
}

pub fn read_page(table_path: &Path, offset: u64, limit: u64) -> Result<TablePage, String> {
    let file =
        File::open(table_path).map_err(|error| format!("Could not open the table: {error}"))?;
    let mut reader = ParquetReader::new(file);
    let total_rows = reader
        .num_rows()
        .map_err(|error| format!("Could not count the rows: {error}"))? as u64;
    let frame = reader
        .with_slice(Some((offset as usize, limit as usize)))
        .finish()
        .map_err(|error| format!("Could not read the page: {error}"))?;

    let columns: Vec<ColumnInfo> = frame
        .schema()
        .iter()
        .map(|(name, dtype)| ColumnInfo {
            name: name.to_string(),
            dtype: dtype.to_string(),
        })
        .collect();
    let mut rows = Vec::with_capacity(frame.height());
    for row in 0..frame.height() {
        let mut values = Vec::with_capacity(columns.len());
        for column in frame.columns() {
            values.push(
                column
                    .get(row)
                    .map(json_value)
                    .unwrap_or(serde_json::Value::Null),
            );
        }
        rows.push(values);
    }
    Ok(TablePage {
        columns,
        rows,
        total_rows,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use uuid::Uuid;

    #[test]
    fn read_page_handles_ten_thousand_rows() {
        let folder = std::env::temp_dir().join(format!("m3-page-10k-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        let path = folder.join("table.parquet");
        let rows = (0..10_000)
            .map(|index| format!("IT{index:06}"))
            .collect::<Vec<_>>();
        let mut frame = DataFrame::new(
            10_000,
            vec![
                Series::new("src_row".into(), (0i64..10_000).collect::<Vec<_>>()).into(),
                Series::new("ITNO".into(), rows).into(),
            ],
        )
        .expect("frame");
        let file = File::create(&path).expect("parquet file");
        ParquetWriter::new(file)
            .finish(&mut frame)
            .expect("write parquet");

        let page = read_page(&path, 9_950, 100).expect("page");

        assert_eq!(page.total_rows, 10_000);
        assert_eq!(page.rows.len(), 50);
        assert_eq!(page.rows[0][0], serde_json::Value::from(9_950));
        assert_eq!(
            page.rows[49][1],
            serde_json::Value::String("IT009999".into())
        );
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn read_page_returns_only_the_requested_slice() {
        let folder = std::env::temp_dir().join(format!("m3-page-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        let path = folder.join("table.parquet");
        let mut frame = DataFrame::new(
            7,
            vec![
                Series::new("src_row".into(), (0i64..7).collect::<Vec<_>>()).into(),
                Series::new("CODE".into(), ["A", "B", "C", "D", "E", "F", "G"]).into(),
            ],
        )
        .expect("frame");
        let file = File::create(&path).expect("parquet file");
        ParquetWriter::new(file)
            .finish(&mut frame)
            .expect("write parquet");

        let page = read_page(&path, 2, 3).expect("page");

        assert_eq!(page.total_rows, 7);
        assert_eq!(page.rows.len(), 3);
        assert_eq!(page.rows[0][0], serde_json::Value::from(2));
        assert_eq!(page.rows[2][1], serde_json::Value::String("E".into()));
        assert_eq!(page.columns[0].name, "src_row");
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn an_empty_page_keeps_the_schema() {
        let folder = std::env::temp_dir().join(format!("m3-page-empty-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        let path = folder.join("table.parquet");
        let mut frame = DataFrame::new(
            1,
            vec![
                Series::new("src_row".into(), &[0i64]).into(),
                Series::new("CODE".into(), &["A"]).into(),
            ],
        )
        .expect("frame");
        let file = File::create(&path).expect("parquet file");
        ParquetWriter::new(file)
            .finish(&mut frame)
            .expect("write parquet");

        let page = read_page(&path, 10, 5).expect("page");

        assert_eq!(page.total_rows, 1);
        assert!(page.rows.is_empty());
        assert_eq!(page.columns.len(), 2);
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn a_missing_table_is_an_error() {
        let error = read_page(Path::new("Z:\\missing\\table.parquet"), 0, 10)
            .err()
            .expect("missing table");
        assert!(error.contains("Could not open"));
    }
}
