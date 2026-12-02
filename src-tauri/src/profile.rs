use std::collections::HashMap;

use polars::prelude::*;
use serde::{Deserialize, Serialize};

pub const PROFILE_VERSION: u32 = 1;

/// The same "nothing useful" vocabulary the legacy profiler uses.
const PLACEHOLDERS: [&str; 12] = [
    "", "UNKNOWN", "N/A", "NA", "-", "?", "NONE", "NULL", "NAN", "NAN.", "TBD", "TODO",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PatternSummary {
    pub pattern: String,
    pub count: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ColumnProfile {
    pub name: String,
    pub dtype: String,
    pub missing: u64,
    pub missing_pct: f64,
    pub distinct: u64,
    pub duplicate_rows: u64,
    pub repeated_values: u64,
    pub whitespace: u64,
    pub case_collisions: u64,
    pub min_length: u64,
    pub max_length: u64,
    pub patterns: Vec<PatternSummary>,
    pub samples: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Finding {
    pub kind: String,
    pub severity: String,
    pub column: Option<String>,
    pub count: u64,
    pub message: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TableProfile {
    pub profile_version: u32,
    pub rows: u64,
    pub raw_rows: u64,
    pub empty_rows: u64,
    pub column_count: u64,
    pub empty_columns: u64,
    pub total_missing: u64,
    pub columns_with_whitespace: u64,
    pub columns_with_case_collisions: u64,
    pub columns_with_duplicates: u64,
    pub max_length: u64,
    pub findings: Vec<Finding>,
    pub columns: Vec<ColumnProfile>,
}

fn value_pattern(value: &str) -> String {
    let mut pattern = String::new();
    let mut previous = None;
    for character in value.chars() {
        let class = if character.is_ascii_digit() {
            '9'
        } else if character.is_ascii_uppercase()
            || (!character.is_ascii() && character.is_alphabetic())
        {
            'A'
        } else if character.is_ascii_lowercase() {
            'a'
        } else if character.is_whitespace() {
            '_'
        } else {
            character
        };
        if previous != Some(class) {
            pattern.push(class);
            previous = Some(class);
        }
        if pattern.chars().count() >= 32 {
            pattern.push('…');
            break;
        }
    }
    pattern
}

fn top_patterns(counts: HashMap<String, u64>) -> Vec<PatternSummary> {
    let mut patterns: Vec<PatternSummary> = counts
        .into_iter()
        .map(|(pattern, count)| PatternSummary { pattern, count })
        .collect();
    patterns.sort_by(|left, right| {
        right
            .count
            .cmp(&left.count)
            .then_with(|| left.pattern.cmp(&right.pattern))
    });
    patterns.truncate(3);
    patterns
}

fn profile_column(name: String, series: &Series) -> Result<(ColumnProfile, Vec<Finding>), String> {
    let dtype = series.dtype().to_string();
    let string_series = if series.dtype() == &DataType::String {
        series.clone()
    } else {
        series
            .cast(&DataType::String)
            .map_err(|error| format!("could not read column {name} as text: {error}"))?
    };
    let values = string_series
        .str()
        .map_err(|error| format!("could not read column {name} as text: {error}"))?;

    let rows = values.len() as u64;
    let mut raw_counts: HashMap<&str, u64> = HashMap::new();
    let mut value_counts: HashMap<&str, u64> = HashMap::new();
    let mut lower_counts: HashMap<String, u64> = HashMap::new();
    let mut pattern_counts: HashMap<String, u64> = HashMap::new();
    let mut missing: u64 = 0;
    let mut whitespace: u64 = 0;
    let mut min_length = u64::MAX;
    let mut max_length = 0u64;
    let mut samples: Vec<String> = Vec::new();

    for index in 0..values.len() {
        let value = values.get(index).unwrap_or("");

        *raw_counts.entry(value).or_default() += 1;

        let trimmed = value.trim();
        if !value.is_empty() && trimmed != value {
            whitespace += 1;
        }

        let normalized = trimmed.to_uppercase();
        if trimmed.is_empty() || PLACEHOLDERS.contains(&normalized.as_str()) {
            missing += 1;
            continue;
        }

        *value_counts.entry(value).or_default() += 1;
        *lower_counts.entry(value.to_lowercase()).or_default() += 1;

        let length = value.chars().count() as u64;
        min_length = min_length.min(length);
        max_length = max_length.max(length);
        *pattern_counts.entry(value_pattern(value)).or_default() += 1;

        if samples.len() < 3 && !samples.iter().any(|sample| sample.as_str() == value) {
            samples.push(truncate(value, 80));
        }
    }

    let distinct = raw_counts.len() as u64;
    let duplicate_rows = rows.saturating_sub(distinct);
    let repeated_values = value_counts.values().filter(|count| **count > 1).count() as u64;
    let case_collisions = (value_counts.len() as u64).saturating_sub(lower_counts.len() as u64);
    let missing_pct = if rows == 0 {
        0.0
    } else {
        (1000.0 * missing as f64 / rows as f64).round() / 10.0
    };

    let profile = ColumnProfile {
        name: name.clone(),
        dtype,
        missing,
        missing_pct,
        distinct,
        duplicate_rows,
        repeated_values,
        whitespace,
        case_collisions,
        min_length: if min_length == u64::MAX {
            0
        } else {
            min_length
        },
        max_length,
        patterns: top_patterns(pattern_counts),
        samples,
    };

    let mut findings = Vec::new();
    if rows > 0 && missing == rows {
        findings.push(Finding {
            kind: "empty_column".into(),
            severity: "warn".into(),
            column: Some(name.clone()),
            count: rows,
            message: "Every value is blank or a placeholder.".into(),
        });
    } else if missing_pct >= 50.0 && missing > 0 {
        findings.push(Finding {
            kind: "mostly_missing".into(),
            severity: "warn".into(),
            column: Some(name.clone()),
            count: missing,
            message: format!("{missing_pct:.1}% of values are blank or placeholders."),
        });
    }
    if whitespace > 0 {
        findings.push(Finding {
            kind: "whitespace".into(),
            severity: "warn".into(),
            column: Some(name.clone()),
            count: whitespace,
            message: format!("{whitespace} value(s) have leading or trailing whitespace."),
        });
    }
    if case_collisions > 0 {
        findings.push(Finding {
            kind: "case_collision".into(),
            severity: "warn".into(),
            column: Some(name.clone()),
            count: case_collisions,
            message: format!(
                "{case_collisions} value(s) differ only by letter case from another value."
            ),
        });
    }
    if repeated_values > 0 {
        findings.push(Finding {
            kind: "duplicate_values".into(),
            severity: "note".into(),
            column: Some(name.clone()),
            count: repeated_values,
            message: format!(
                "{repeated_values} non-blank value(s) occur more than once and are duplicate candidates."
            ),
        });
    }

    Ok((profile, findings))
}

fn truncate(value: &str, limit: usize) -> String {
    if value.chars().count() <= limit {
        return value.to_owned();
    }
    let mut text: String = value.chars().take(limit).collect();
    text.push('…');
    text
}

fn severity_rank(severity: &str) -> u8 {
    match severity {
        "error" => 0,
        "warn" => 1,
        _ => 2,
    }
}

pub fn profile_frame(frame: &DataFrame, raw_rows: u64) -> Result<TableProfile, String> {
    let rows = frame.height() as u64;
    let mut findings: Vec<Finding> = Vec::new();
    let mut columns = Vec::new();

    for column in frame.columns() {
        if column.name().as_str() == "src_row" {
            continue;
        }
        let (profile, column_findings) =
            profile_column(column.name().to_string(), column.as_materialized_series())?;
        columns.push(profile);
        findings.extend(column_findings);
    }

    let empty_columns = if rows == 0 {
        0
    } else {
        columns
            .iter()
            .filter(|column| column.missing == rows)
            .count() as u64
    };
    let total_missing: u64 = columns.iter().map(|column| column.missing).sum();
    let columns_with_whitespace = columns
        .iter()
        .filter(|column| column.whitespace > 0)
        .count() as u64;
    let columns_with_case_collisions = columns
        .iter()
        .filter(|column| column.case_collisions > 0)
        .count() as u64;
    let columns_with_duplicates = columns
        .iter()
        .filter(|column| column.repeated_values > 0)
        .count() as u64;
    let max_length = columns
        .iter()
        .map(|column| column.max_length)
        .max()
        .unwrap_or_default();
    let empty_rows = raw_rows.saturating_sub(rows);

    if empty_rows > 0 {
        findings.push(Finding {
            kind: "empty_rows".into(),
            severity: "note".into(),
            column: None,
            count: empty_rows,
            message: format!(
                "{empty_rows} empty data row(s) were skipped; src_row keeps the original positions."
            ),
        });
    }
    if empty_columns > 0 {
        findings.push(Finding {
            kind: "empty_columns".into(),
            severity: "warn".into(),
            column: None,
            count: empty_columns,
            message: format!("{empty_columns} column(s) contain no usable values."),
        });
    }

    findings.sort_by(|left, right| {
        severity_rank(&left.severity)
            .cmp(&severity_rank(&right.severity))
            .then_with(|| right.count.cmp(&left.count))
    });
    findings.truncate(200);

    Ok(TableProfile {
        profile_version: PROFILE_VERSION,
        rows,
        raw_rows: raw_rows.max(rows),
        empty_rows,
        column_count: columns.len() as u64,
        empty_columns,
        total_missing,
        columns_with_whitespace,
        columns_with_case_collisions,
        columns_with_duplicates,
        max_length,
        findings,
        columns,
    })
}

/// Recover the raw row count when a cached profile is not available.
pub fn raw_rows_from_frame(frame: &DataFrame) -> u64 {
    let rows = frame.height() as u64;
    let mut highest = -1i64;
    if let Ok(column) = frame.column("src_row") {
        for index in 0..column.len() {
            if let Ok(AnyValue::Int64(value)) = column.get(index) {
                highest = highest.max(value);
            }
        }
    }
    raw_rows_from_highest(highest, rows)
}

fn raw_rows_from_highest(highest: i64, rows: u64) -> u64 {
    if highest < 0 {
        rows
    } else {
        (highest as u64 + 1).max(rows)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(values: &[&str]) -> DataFrame {
        DataFrame::new(
            3,
            vec![
                Series::new("src_row".into(), &[0i64, 1, 2]).into(),
                Series::new("CODE".into(), values).into(),
            ],
        )
        .expect("test frame")
    }

    #[test]
    fn profile_uses_the_legacy_missing_vocabulary_and_counts_duplicates() {
        let table = profile_frame(&frame(&["", "N/A", "x"]), 3).expect("profile");
        let column = &table.columns[0];

        assert_eq!(column.missing, 2);
        assert_eq!(column.missing_pct, 66.7);
        assert_eq!(column.distinct, 3);
        assert_eq!(column.duplicate_rows, 0);
        assert_eq!(table.empty_columns, 0);
        assert_eq!(table.total_missing, 2);
        assert!(
            table
                .findings
                .iter()
                .any(|finding| finding.kind == "mostly_missing")
        );
    }

    #[test]
    fn profile_reports_whitespace_case_collisions_and_patterns() {
        let table = profile_frame(&frame(&["  Acme  ", "ACME", "acme"]), 3).expect("profile");
        let column = &table.columns[0];

        assert_eq!(column.whitespace, 1);
        assert_eq!(column.case_collisions, 1);
        assert_eq!(column.repeated_values, 0);
        assert_eq!(column.min_length, 4);
        assert_eq!(column.max_length, 8);
        assert_eq!(table.columns_with_whitespace, 1);
        assert_eq!(table.columns_with_case_collisions, 1);
        assert!(
            column
                .patterns
                .iter()
                .any(|pattern| pattern.pattern == "_Aa_")
        );
        assert!(
            table
                .findings
                .iter()
                .any(|finding| finding.kind == "whitespace")
        );
        assert!(
            table
                .findings
                .iter()
                .any(|finding| finding.kind == "case_collision")
        );
    }

    #[test]
    fn profile_reports_repeated_non_blank_values() {
        let table = profile_frame(&frame(&["A", "A", "B"]), 3).expect("profile");
        let column = &table.columns[0];

        assert_eq!(column.repeated_values, 1);
        assert_eq!(column.duplicate_rows, 1);
        assert_eq!(table.columns_with_duplicates, 1);
        assert!(
            table
                .findings
                .iter()
                .any(|finding| finding.kind == "duplicate_values")
        );
    }

    #[test]
    fn profile_reports_empty_rows_removed_from_the_raw_source() {
        let table = profile_frame(&frame(&["A", "A", ""]), 5).expect("profile");

        assert_eq!(table.rows, 3);
        assert_eq!(table.raw_rows, 5);
        assert_eq!(table.empty_rows, 2);
        assert!(
            table
                .findings
                .iter()
                .any(|finding| finding.kind == "empty_rows")
        );
    }

    #[test]
    fn profile_reports_fully_empty_columns() {
        let frame = DataFrame::new(
            2,
            vec![
                Series::new("src_row".into(), &[0i64, 1]).into(),
                Series::new("A".into(), &["x", "y"]).into(),
                Series::new("B".into(), &["", ""]).into(),
            ],
        )
        .expect("test frame");
        let table = profile_frame(&frame, 2).expect("profile");

        assert_eq!(table.column_count, 2);
        assert_eq!(table.empty_columns, 1);
        assert!(
            table
                .findings
                .iter()
                .any(|finding| finding.kind == "empty_columns")
        );
    }

    #[test]
    fn raw_rows_are_recovered_from_the_highest_source_row() {
        let frame = DataFrame::new(
            2,
            vec![
                Series::new("src_row".into(), &[0i64, 4]).into(),
                Series::new("A".into(), &["x", "y"]).into(),
            ],
        )
        .expect("test frame");

        assert_eq!(raw_rows_from_frame(&frame), 5);
    }
}
