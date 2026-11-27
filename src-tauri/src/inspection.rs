use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::time::Instant;

use polars::prelude::*;
use serde_json::{Map, Value};

use crate::model::{ColumnInfo, Inspection, Issue};

fn value_at(frame: &DataFrame, column: &str, row: usize) -> String {
    frame
        .column(column)
        .ok()
        .and_then(|series| series.get(row).ok())
        .map(|value| match value {
            AnyValue::Null => String::new(),
            AnyValue::String(value) => value.to_string(),
            other => other.to_string(),
        })
        .unwrap_or_default()
}

fn json_value(value: AnyValue) -> Value {
    match value {
        AnyValue::Null => Value::Null,
        AnyValue::Boolean(value) => Value::Bool(value),
        AnyValue::Int8(value) => Value::from(value),
        AnyValue::Int16(value) => Value::from(value),
        AnyValue::Int32(value) => Value::from(value),
        AnyValue::Int64(value) => Value::from(value),
        AnyValue::UInt8(value) => Value::from(value),
        AnyValue::UInt16(value) => Value::from(value),
        AnyValue::UInt32(value) => Value::from(value),
        AnyValue::UInt64(value) => Value::from(value),
        AnyValue::Float32(value) => Value::from(value),
        AnyValue::Float64(value) => Value::from(value),
        AnyValue::String(value) => Value::String(value.to_string()),
        other => Value::String(other.to_string()),
    }
}

fn issue(severity: &str, kind: &str, row: Option<usize>, field: &str, message: String) -> Issue {
    Issue {
        severity: severity.into(),
        kind: kind.into(),
        row: row.map(|value| value as i64),
        field: field.into(),
        message,
    }
}

fn validate(frame: &DataFrame) -> Vec<Issue> {
    let mut issues = Vec::new();
    let names: HashSet<String> = frame
        .get_column_names()
        .into_iter()
        .map(|name| name.to_string())
        .collect();

    for required in ["ITNO", "DESC"] {
        if !names.contains(required) {
            issues.push(issue(
                "error",
                "missing_column",
                None,
                required,
                format!("missing required column {required}"),
            ));
        }
    }

    if !names.contains("ITNO") {
        return issues;
    }

    let mut counts: HashMap<String, usize> = HashMap::new();
    for row in 0..frame.height() {
        let item = value_at(frame, "ITNO", row);
        if !item.is_empty() {
            *counts.entry(item).or_default() += 1;
        }
    }

    for row in 0..frame.height() {
        let item = value_at(frame, "ITNO", row);
        if item.is_empty() {
            issues.push(issue(
                "error",
                "mandatory_blank",
                Some(row),
                "ITNO",
                "mandatory blank".into(),
            ));
            continue;
        }
        if item.chars().count() > 10 {
            issues.push(issue(
                "error",
                "too_long",
                Some(row),
                "ITNO",
                format!("exceeds len 10: {item}"),
            ));
        }
        if counts.get(&item).copied().unwrap_or_default() > 1 {
            issues.push(issue(
                "error",
                "duplicate_key",
                Some(row),
                "ITNO",
                format!("duplicate key: {item}"),
            ));
        }
        if names.contains("DESC") {
            let description = value_at(frame, "DESC", row);
            if description.chars().count() > 40 {
                issues.push(issue(
                    "error",
                    "too_long",
                    Some(row),
                    "DESC",
                    format!("exceeds len 40: {description}"),
                ));
            }
        }
        if names.contains("FACI") {
            let facility = value_at(frame, "FACI", row);
            if !facility.is_empty() && !matches!(facility.as_str(), "100" | "110") {
                issues.push(issue(
                    "error",
                    "bad_code",
                    Some(row),
                    "FACI",
                    format!("not in FACI: {facility}"),
                ));
            }
        }
    }
    issues
}

fn preview(frame: &DataFrame, limit: usize) -> Vec<Value> {
    let mut rows = Vec::new();
    for row in 0..frame.height().min(limit) {
        let mut record = Map::new();
        for column in frame.columns() {
            let value = column.get(row).map(json_value).unwrap_or(Value::Null);
            record.insert(column.name().to_string(), value);
        }
        rows.push(Value::Object(record));
    }
    rows
}

pub fn inspect(table_path: &Path, source_path: String) -> Result<Inspection, String> {
    let started = Instant::now();
    let file = std::fs::File::open(table_path)
        .map_err(|error| format!("could not open Parquet: {error}"))?;
    let frame = ParquetReader::new(file)
        .finish()
        .map_err(|error| format!("could not load Parquet: {error}"))?;

    let columns = frame
        .schema()
        .iter()
        .map(|(name, dtype)| ColumnInfo {
            name: name.to_string(),
            dtype: dtype.to_string(),
        })
        .collect();
    let row_count = frame.height();
    let issues = validate(&frame);
    let preview = preview(&frame, 100);

    Ok(Inspection {
        source_path,
        table_path: table_path.to_string_lossy().into_owned(),
        row_count,
        columns,
        issues,
        preview,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validation_finds_the_intentional_sample_problems() {
        let long_description = "x".repeat(41);
        let frame = DataFrame::new(
            5,
            vec![
                Series::new("src_row".into(), &[0i64, 1, 2, 3, 4]).into(),
                Series::new("ITNO".into(), &["A001", "A002", "A002", "", "TOOLONGKEY"]).into(),
                Series::new(
                    "DESC".into(),
                    &[
                        "short",
                        "short",
                        "duplicate",
                        "blank key",
                        long_description.as_str(),
                    ],
                )
                .into(),
                Series::new("FACI".into(), &["100", "100", "100", "100", "999"]).into(),
            ],
        )
        .unwrap();

        let issues = validate(&frame);
        let kinds: Vec<&str> = issues.iter().map(|issue| issue.kind.as_str()).collect();

        assert!(kinds.contains(&"duplicate_key"));
        assert!(kinds.contains(&"mandatory_blank"));
        assert!(kinds.contains(&"too_long"));
        assert!(kinds.contains(&"bad_code"));
    }
}
