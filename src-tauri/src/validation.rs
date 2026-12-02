use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use polars::prelude::*;
use regex::Regex;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::adapter::{self, WorkerState};
use crate::contract::{self, TargetContract};
use crate::conversion::{self, ConversionTable};
use crate::customer::{self, CustomerIdentityPolicy};
use crate::mapping::{self, Mapping};
use crate::plan;
use crate::project::{Project, ProjectSnapshot, ProjectState, TargetRun};

const VALIDATION_DIR: &str = "validation";
const ISSUE_LIMIT: usize = 500;
const PLACEHOLDERS: [&str; 12] = [
    "", "UNKNOWN", "N/A", "NA", "-", "?", "NONE", "NULL", "NAN", "NAN.", "TBD", "TODO",
];

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationIssue {
    pub kind: String,
    pub severity: String,
    pub stage: String,
    pub row: Option<i64>,
    pub field: String,
    pub before: Option<String>,
    pub after: Option<String>,
    pub message: String,
    pub target: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationSummary {
    pub target_id: String,
    pub target_label: String,
    pub entity: String,
    pub metadata_source: String,
    #[serde(default)]
    pub metadata_snapshot_id: Option<String>,
    #[serde(default)]
    pub metadata_fetched_at: Option<u64>,
    #[serde(default)]
    pub metadata_scope: Option<String>,
    #[serde(default)]
    pub metadata_error: Option<String>,
    pub rows: u64,
    pub mapped_fields: u64,
    pub required_fields: u64,
    pub required_mapped: u64,
    pub errors: u64,
    pub warnings: u64,
    pub notes: u64,
    pub total_issues: u64,
    pub blocking: bool,
    pub recipe_changes: u64,
    pub recipe_removed: u64,
    pub recipe_skipped: u64,
    pub source_sha256: String,
    pub plan_version: u32,
    pub mapping_version: u32,
    pub contract_hash: String,
    #[serde(default)]
    pub conversions_hash: String,
    pub company: Option<String>,
    pub division: Option<String>,
    pub customer_policy: Option<String>,
    pub validated_at: u64,
}

#[derive(Debug, Serialize)]
pub struct ValidationSnapshot {
    pub summary: Option<ValidationSummary>,
    pub stale: bool,
}

#[derive(Debug, Serialize)]
pub struct ValidationResult {
    pub project: ProjectSnapshot,
    pub summary: ValidationSummary,
    pub issues: Vec<ValidationIssue>,
}

#[derive(Debug, Serialize)]
pub struct ValidationPage {
    pub total_rows: u64,
    pub offset: u64,
    pub limit: u64,
    pub issues: Vec<ValidationIssue>,
}

#[derive(Debug, Serialize)]
pub struct ValidationExportResult {
    pub files: Vec<String>,
    pub blocking: bool,
}

struct CustomerPreparation {
    policy: Option<CustomerIdentityPolicy>,
    legacy_values: Vec<String>,
    cuno_values: Vec<String>,
    legacy_column_present: bool,
}

struct Prepared {
    frame: DataFrame,
    issues: Vec<ValidationIssue>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn issue(
    kind: &str,
    severity: &str,
    row: Option<i64>,
    field: &str,
    before: Option<String>,
    message: String,
    target: &str,
) -> ValidationIssue {
    ValidationIssue {
        kind: kind.into(),
        severity: severity.into(),
        stage: "check".into(),
        row,
        field: field.into(),
        before,
        after: None,
        message,
        target: target.into(),
    }
}

fn validation_dir(project: &Project, run_id: &str) -> PathBuf {
    project.folder().join(VALIDATION_DIR).join(run_id)
}

fn issues_path(project: &Project, run_id: &str) -> PathBuf {
    validation_dir(project, run_id).join("issues.parquet")
}

fn summary_path(project: &Project, run_id: &str) -> PathBuf {
    validation_dir(project, run_id).join("summary.json")
}

pub(crate) fn clean_table_path(project: &Project, run_id: &str) -> PathBuf {
    validation_dir(project, run_id).join("clean.parquet")
}

pub(crate) fn report_sha256(project: &Project, run_id: &str) -> Result<String, String> {
    let path = summary_path(project, run_id);
    let bytes = fs::read(&path)
        .map_err(|error| format!("Could not read the validation summary: {error}"))?;
    let digest = Sha256::digest(&bytes);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    Ok(text)
}

pub(crate) fn remove_validation(project: &Project, run_id: &str) -> Result<(), String> {
    let directory = validation_dir(project, run_id);
    if directory.is_dir() {
        fs::remove_dir_all(&directory)
            .map_err(|error| format!("Could not remove the validation folder: {error}"))?;
    }
    Ok(())
}

pub(crate) fn remove_all(project: &Project) -> Result<(), String> {
    let directory = project.folder().join(VALIDATION_DIR);
    match fs::remove_dir_all(&directory) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Could not clear validation output: {error}")),
    }
}

pub(crate) fn string_values(frame: &DataFrame, column: &str) -> Result<Vec<String>, String> {
    let series = frame
        .column(column)
        .map_err(|_| format!("Column not found: {column}"))?;
    let strings = series
        .as_materialized_series()
        .cast(&DataType::String)
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    let values = strings
        .str()
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    Ok((0..values.len())
        .map(|index| values.get(index).unwrap_or("").to_owned())
        .collect())
}

fn int_values(frame: &DataFrame, column: &str) -> Result<Vec<i64>, String> {
    let series = frame
        .column(column)
        .map_err(|_| format!("Column not found: {column}"))?;
    let values = series
        .as_materialized_series()
        .cast(&DataType::Int64)
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    let values = values
        .i64()
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    Ok((0..values.len())
        .map(|index| values.get(index).unwrap_or_default())
        .collect())
}

fn fill_defaults(values: &mut [String], default: &str) {
    for value in values {
        if value.is_empty() {
            *value = default.to_owned();
        }
    }
}

fn customer_values(
    field: &str,
    mapping: &Mapping,
    cleaned: &DataFrame,
    rows: usize,
    customer: Option<&CustomerPreparation>,
    issues: &mut Vec<ValidationIssue>,
    target: &str,
) -> Option<Vec<String>> {
    let policy = customer.and_then(|prep| prep.policy.as_ref());
    match field {
        "YREF" => {
            if let Some(source) = mapping.mappings.get(field) {
                return string_values(cleaned, source).ok();
            }
            if let Some(prep) = customer {
                if !prep.legacy_values.is_empty() {
                    return Some(prep.legacy_values.clone());
                }
                if prep.policy.is_some() && !prep.legacy_column_present {
                    issues.push(issue(
                        "missing_context",
                        "error",
                        None,
                        "YREF",
                        None,
                        "Select the legacy customer column for YREF and ALCU.".into(),
                        target,
                    ));
                }
            }
            None
        }
        "ALCU" => {
            if let Some(source) = mapping.mappings.get(field) {
                return string_values(cleaned, source).ok();
            }
            let yref = customer_values("YREF", mapping, cleaned, rows, customer, issues, target);
            yref.map(|values| {
                values
                    .into_iter()
                    .map(|value| value.chars().take(10).collect())
                    .collect()
            })
        }
        "CUNO" => {
            let mode = policy
                .map(|policy| policy.mode.as_str())
                .unwrap_or("explicit");
            match mode {
                "direct" => Some(
                    customer
                        .map(|prep| {
                            prep.legacy_values
                                .iter()
                                .map(|value| value.chars().take(10).collect())
                                .collect()
                        })
                        .unwrap_or_else(|| vec![String::new(); rows]),
                ),
                "sequence" => Some(
                    customer
                        .map(|prep| prep.cuno_values.clone())
                        .unwrap_or_else(|| vec![String::new(); rows]),
                ),
                _ => mapping
                    .mappings
                    .get(field)
                    .and_then(|source| string_values(cleaned, source).ok()),
            }
        }
        _ => None,
    }
}

fn prepare_frame(
    cleaned: &DataFrame,
    contract: &TargetContract,
    mapping: &Mapping,
    company: Option<&str>,
    division: Option<&str>,
    customer: Option<&CustomerPreparation>,
) -> Result<Prepared, String> {
    let rows = cleaned.height();
    let src_row = int_values(cleaned, "src_row")?;
    let mut issues = Vec::new();
    let mut values_by_field: BTreeMap<String, Vec<String>> = BTreeMap::new();

    for (field, source) in &mapping.mappings {
        if !contract.has_field(field) {
            issues.push(issue(
                "missing_column",
                "error",
                None,
                field,
                None,
                "Mapped field is not in the target contract.".into(),
                &contract.id,
            ));
        } else if cleaned.column(source).is_err() {
            issues.push(issue(
                "missing_column",
                "error",
                None,
                field,
                None,
                format!("Source column not found: {source}"),
                &contract.id,
            ));
        }
    }

    for field in &contract.fields {
        let name = &field.name;
        let mut values = if name == "CONO" {
            match company {
                Some(company) if !company.trim().is_empty() => Some(vec![company.to_owned(); rows]),
                _ => {
                    issues.push(issue(
                        "missing_context",
                        "error",
                        None,
                        "CONO",
                        None,
                        "Set the company for offline validation.".into(),
                        &contract.id,
                    ));
                    None
                }
            }
        } else if name == "DIVI" {
            if matches!(contract.entity.as_str(), "Customer" | "CustomerAddress") {
                // M3 customers and their addresses sit at company level; DIVI stays blank.
                Some(vec![String::new(); rows])
            } else {
                match division {
                    Some(division) if !division.trim().is_empty() => {
                        Some(vec![division.to_owned(); rows])
                    }
                    _ if field.required => {
                        issues.push(issue(
                            "missing_context",
                            "error",
                            None,
                            "DIVI",
                            None,
                            "Set the division for offline validation.".into(),
                            &contract.id,
                        ));
                        None
                    }
                    _ => Some(vec![String::new(); rows]),
                }
            }
        } else if let Some(value) = mapping.static_values.get(name) {
            Some(vec![value.clone(); rows])
        } else if matches!(name.as_str(), "YREF" | "ALCU" | "CUNO") {
            customer_values(
                name,
                mapping,
                cleaned,
                rows,
                customer,
                &mut issues,
                &contract.id,
            )
        } else if let Some(source) = mapping.mappings.get(name) {
            string_values(cleaned, source).ok()
        } else if let Some(default) = contract.defaults.get(name) {
            Some(vec![default.clone(); rows])
        } else {
            None
        };

        if let Some(values) = values.as_mut() {
            if values.len() != rows {
                return Err(format!(
                    "Field {name} has {} values for {rows} rows.",
                    values.len()
                ));
            }
            if let Some(default) = contract.defaults.get(name) {
                fill_defaults(values, default);
            }
            values_by_field.insert(name.clone(), values.clone());
        }
    }

    if contract.entity == "Customer" {
        let mode = customer
            .and_then(|prep| prep.policy.as_ref())
            .map(|policy| policy.mode.as_str())
            .unwrap_or("explicit");
        if mode == "explicit" && !values_by_field.contains_key("CUNO") {
            issues.push(issue(
                "missing_context",
                "error",
                None,
                "CUNO",
                None,
                "Map CUNO, or set Customer identity to Direct legacy number to use the legacy column.".into(),
                &contract.id,
            ));
        }
        if matches!(mode, "direct" | "sequence")
            && customer
                .map(|prep| !prep.legacy_column_present || prep.legacy_values.is_empty())
                .unwrap_or(true)
        {
            issues.push(issue(
                "missing_context",
                "error",
                None,
                "CUNO",
                None,
                "Select the legacy customer column for the customer identity policy.".into(),
                &contract.id,
            ));
        }
    }

    let mut prepared_columns: Vec<Column> = Vec::new();
    prepared_columns.push(Series::new("src_row".into(), src_row).into());
    for field in &contract.fields {
        if let Some(values) = values_by_field.remove(&field.name) {
            prepared_columns.push(Series::new(field.name.as_str().into(), values).into());
        }
    }
    let frame = DataFrame::new(rows, prepared_columns)
        .map_err(|error| format!("Could not build the validated table: {error}"))?;
    Ok(Prepared { frame, issues })
}

fn alias_lookup(tables: &[ConversionTable], field: &str) -> Option<HashMap<String, String>> {
    let domain = conversion::domain_for_field(field)?;
    let mut lookup = HashMap::new();
    let mut found = false;
    for table in tables.iter().filter(|table| {
        table
            .domain
            .as_deref()
            .map(conversion::canonical_domain)
            .as_deref()
            == Some(domain)
    }) {
        found = true;
        lookup.extend(conversion::build_lookup(table));
    }
    found.then_some(lookup)
}

fn allowed_codes(
    table: &contract::TargetCodeColumn,
    tables: &[ConversionTable],
) -> HashSet<String> {
    let mut allowed: HashSet<String> = table.allowed.iter().cloned().collect();
    let Some(domain) = conversion::domain_for_field(&table.field) else {
        return allowed;
    };
    for conversion_table in tables.iter().filter(|table| {
        table
            .domain
            .as_deref()
            .map(conversion::canonical_domain)
            .as_deref()
            == Some(domain)
    }) {
        for mapping in &conversion_table.mappings {
            let target = mapping.to.trim();
            if !target.is_empty() {
                allowed.insert(target.to_owned());
            }
        }
    }
    allowed
}

fn numeric_problem(value: &str, decimals: Option<u64>) -> Option<String> {
    let text = value.trim();
    if text.is_empty() {
        return None;
    }
    let unsigned = text.strip_prefix('-').unwrap_or(text);
    let mut parts = unsigned.split('.');
    let whole = parts.next().unwrap_or("");
    let fraction = parts.next();
    if parts.next().is_some()
        || whole.is_empty()
        || !whole.chars().all(|character| character.is_ascii_digit())
        || fraction.is_some_and(|fraction| {
            fraction.is_empty() || !fraction.chars().all(|character| character.is_ascii_digit())
        })
    {
        return Some("not a valid numeric value".into());
    }
    if let (Some(fraction), Some(limit)) = (fraction, decimals) {
        if fraction.len() as u64 > limit {
            return Some(format!("exceeds {limit} decimal place(s)"));
        }
    }
    None
}

pub(crate) fn is_yyyymmdd(value: &str) -> bool {
    let bytes = value.as_bytes();
    if bytes.len() != 8 || !bytes.iter().all(u8::is_ascii_digit) {
        return false;
    }
    let month = value[4..6].parse::<u32>().unwrap_or(0);
    let day = value[6..8].parse::<u32>().unwrap_or(0);
    (1..=12).contains(&month) && (1..=31).contains(&day)
}

fn validate_frame(
    frame: &DataFrame,
    contract: &TargetContract,
    tables: &[ConversionTable],
) -> Result<Vec<ValidationIssue>, String> {
    let rows = int_values(frame, "src_row")?;
    let row_count = rows.len();
    let mut issues = Vec::new();
    let email_regex = Regex::new(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")
        .map_err(|error| format!("Could not compile the email check: {error}"))?;

    for field in &contract.fields {
        if frame.column(&field.name).is_err() {
            if field.required {
                issues.push(issue(
                    "missing_column",
                    "error",
                    None,
                    &field.name,
                    None,
                    "missing required column".into(),
                    &contract.id,
                ));
            }
            continue;
        }
        let values = string_values(frame, &field.name)?;
        for (index, value) in values.iter().enumerate() {
            if field.required && value.is_empty() && field.name != "CUNO" {
                issues.push(issue(
                    "mandatory_blank",
                    "error",
                    Some(rows[index]),
                    &field.name,
                    None,
                    "mandatory blank".into(),
                    &contract.id,
                ));
            }
            if let Some(limit) = field.len {
                if value.chars().count() as u64 > limit {
                    issues.push(issue(
                        "too_long",
                        "error",
                        Some(rows[index]),
                        &field.name,
                        Some(value.clone()),
                        format!("exceeds len {limit}"),
                        &contract.id,
                    ));
                }
            }
            if field.type_name == "date" && !value.trim().is_empty() && !is_yyyymmdd(value.trim()) {
                issues.push(issue(
                    "bad_format",
                    "error",
                    Some(rows[index]),
                    &field.name,
                    Some(value.clone()),
                    "date must be yyyymmdd".into(),
                    &contract.id,
                ));
            }
            if contract.metadata_source == "mi" && field.type_name == "number" {
                if let Some(problem) = numeric_problem(value, field.decimals) {
                    issues.push(issue(
                        "bad_format",
                        "error",
                        Some(rows[index]),
                        &field.name,
                        Some(value.clone()),
                        problem,
                        &contract.id,
                    ));
                }
            }
        }
        if field.name == "CUNO" && contract.entity == "Customer" {
            for (index, value) in values.iter().enumerate() {
                if value.is_empty() {
                    issues.push(issue(
                        "mandatory_blank",
                        "error",
                        Some(rows[index]),
                        &field.name,
                        None,
                        "customer number is required".into(),
                        &contract.id,
                    ));
                }
            }
        }
        if field.name == "MAIL" || field.name == "EMAIL" {
            for (index, value) in values.iter().enumerate() {
                let trimmed = value.trim();
                if trimmed.is_empty() || PLACEHOLDERS.contains(&trimmed.to_uppercase().as_str()) {
                    continue;
                }
                if !email_regex.is_match(trimmed) {
                    issues.push(issue(
                        "bad_format",
                        "error",
                        Some(rows[index]),
                        &field.name,
                        Some(trimmed.to_owned()),
                        "not a valid email".into(),
                        &contract.id,
                    ));
                }
            }
        }
    }

    let mut key_fields: Vec<String> = contract
        .keys
        .iter()
        .filter(|field| !matches!(field.as_str(), "CONO" | "DIVI"))
        .filter(|field| frame.column(field).is_ok())
        .cloned()
        .collect();
    if key_fields.is_empty() {
        key_fields = contract
            .fields
            .iter()
            .filter(|field| {
                field
                    .rule
                    .as_deref()
                    .map(|rule| rule.contains("unique"))
                    .unwrap_or(false)
            })
            .map(|field| field.name.clone())
            .collect();
    }

    for field in &key_fields {
        let values = string_values(frame, field)?;
        for (index, value) in values.iter().enumerate() {
            if value.chars().any(char::is_whitespace) {
                issues.push(issue(
                    "bad_format",
                    "error",
                    Some(rows[index]),
                    field,
                    Some(value.clone()),
                    "spaces not allowed in M3 key".into(),
                    &contract.id,
                ));
            }
        }
    }

    if key_fields.len() == 1 {
        let field = &key_fields[0];
        let values = string_values(frame, field)?;
        let mut counts: HashMap<&str, usize> = HashMap::new();
        for value in &values {
            if !value.is_empty() {
                *counts.entry(value.as_str()).or_default() += 1;
            }
        }
        for (index, value) in values.iter().enumerate() {
            if !value.is_empty() && counts.get(value.as_str()).copied().unwrap_or_default() > 1 {
                issues.push(issue(
                    "duplicate_key",
                    "error",
                    Some(rows[index]),
                    field,
                    Some(value.clone()),
                    "duplicate key".into(),
                    &contract.id,
                ));
            }
        }
    } else if !key_fields.is_empty() {
        let mut columns = Vec::new();
        for field in &key_fields {
            columns.push(string_values(frame, field)?);
        }
        let mut counts: HashMap<String, usize> = HashMap::new();
        let mut keys = Vec::with_capacity(row_count);
        for index in 0..row_count {
            let key = key_fields
                .iter()
                .enumerate()
                .map(|(column, _)| columns[column][index].clone())
                .collect::<Vec<_>>()
                .join("\u{1f}");
            if key_fields
                .iter()
                .enumerate()
                .any(|(column, _)| columns[column][index].is_empty())
            {
                keys.push(String::new());
            } else {
                *counts.entry(key.clone()).or_default() += 1;
                keys.push(key);
            }
        }
        let label = key_fields.join("+");
        for (index, key) in keys.iter().enumerate() {
            if !key.is_empty() && counts.get(key).copied().unwrap_or_default() > 1 {
                issues.push(issue(
                    "duplicate_key",
                    "error",
                    Some(rows[index]),
                    &label,
                    Some(key.replace('\u{1f}', "|")),
                    "duplicate key".into(),
                    &contract.id,
                ));
            }
        }
    }

    for table in &contract.code_columns {
        if frame.column(&table.field).is_err() {
            continue;
        }
        let values = string_values(frame, &table.field)?;
        let allowed = allowed_codes(table, tables);
        let lookup = alias_lookup(tables, &table.field);
        for (index, value) in values.iter().enumerate() {
            if value.is_empty() || allowed.contains(value.as_str()) {
                continue;
            }
            let mut message = format!("not in {}", table.field);
            if let Some(lookup) = &lookup {
                if let Some(meaning) = conversion::lookup_target(lookup, value) {
                    let meaning = meaning.trim();
                    if !meaning.is_empty() && meaning != value.trim() {
                        if allowed.contains(meaning) {
                            message = format!(
                                "not in {} ({} means {})",
                                table.field,
                                value.trim(),
                                meaning
                            );
                        } else {
                            message = format!(
                                "not in {} ({} means {}; {} not in code_tables)",
                                table.field,
                                value.trim(),
                                meaning,
                                meaning
                            );
                        }
                    }
                }
            }
            issues.push(issue(
                "bad_code",
                "error",
                Some(rows[index]),
                &table.field,
                Some(value.clone()),
                message,
                &contract.id,
            ));
        }
    }

    Ok(issues)
}

fn write_frame(frame: &DataFrame, path: &Path) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The validation path has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the validation folder: {error}"))?;
    let temporary = parent.join(format!(".{}.tmp.parquet", Uuid::new_v4()));
    let mut file = File::create(&temporary)
        .map_err(|error| format!("Could not write the validation table: {error}"))?;
    let mut frame = frame.clone();
    ParquetWriter::new(&mut file)
        .finish(&mut frame)
        .map_err(|error| format!("Could not write the validation table: {error}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish the validation table: {error}"))
}

fn issues_frame(issues: &[ValidationIssue]) -> Result<DataFrame, String> {
    let columns = vec![
        Series::new(
            "kind".into(),
            issues
                .iter()
                .map(|issue| issue.kind.clone())
                .collect::<Vec<_>>(),
        )
        .into(),
        Series::new(
            "severity".into(),
            issues
                .iter()
                .map(|issue| issue.severity.clone())
                .collect::<Vec<_>>(),
        )
        .into(),
        Series::new(
            "stage".into(),
            issues
                .iter()
                .map(|issue| issue.stage.clone())
                .collect::<Vec<_>>(),
        )
        .into(),
        Series::new(
            "row".into(),
            issues.iter().map(|issue| issue.row).collect::<Vec<_>>(),
        )
        .into(),
        Series::new(
            "field".into(),
            issues
                .iter()
                .map(|issue| issue.field.clone())
                .collect::<Vec<_>>(),
        )
        .into(),
        Series::new(
            "before".into(),
            issues
                .iter()
                .map(|issue| issue.before.clone())
                .collect::<Vec<_>>(),
        )
        .into(),
        Series::new(
            "after".into(),
            issues
                .iter()
                .map(|issue| issue.after.clone())
                .collect::<Vec<_>>(),
        )
        .into(),
        Series::new(
            "message".into(),
            issues
                .iter()
                .map(|issue| issue.message.clone())
                .collect::<Vec<_>>(),
        )
        .into(),
        Series::new(
            "target".into(),
            issues
                .iter()
                .map(|issue| issue.target.clone())
                .collect::<Vec<_>>(),
        )
        .into(),
    ];
    DataFrame::new(issues.len(), columns)
        .map_err(|error| format!("Could not build the issues table: {error}"))
}

fn read_issues(path: &Path) -> Result<Vec<ValidationIssue>, String> {
    let file = File::open(path)
        .map_err(|error| format!("Could not open the validation issues: {error}"))?;
    let frame = ParquetReader::new(file)
        .finish()
        .map_err(|error| format!("Could not read the validation issues: {error}"))?;
    let kinds = string_values(&frame, "kind")?;
    let severities = string_values(&frame, "severity")?;
    let stages = string_values(&frame, "stage")?;
    let rows = int_values_optional(&frame, "row")?;
    let fields = string_values(&frame, "field")?;
    let befores = optional_string_values(&frame, "before")?;
    let afters = optional_string_values(&frame, "after")?;
    let messages = string_values(&frame, "message")?;
    let targets = string_values(&frame, "target")?;
    Ok((0..kinds.len())
        .map(|index| ValidationIssue {
            kind: kinds[index].clone(),
            severity: severities[index].clone(),
            stage: stages[index].clone(),
            row: rows[index],
            field: fields[index].clone(),
            before: befores[index].clone(),
            after: afters[index].clone(),
            message: messages[index].clone(),
            target: targets[index].clone(),
        })
        .collect())
}

fn optional_string_values(frame: &DataFrame, column: &str) -> Result<Vec<Option<String>>, String> {
    let series = frame
        .column(column)
        .map_err(|_| format!("Column not found: {column}"))?;
    let strings = series
        .as_materialized_series()
        .cast(&DataType::String)
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    let values = strings
        .str()
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    Ok((0..values.len())
        .map(|index| values.get(index).map(str::to_owned))
        .collect())
}

fn int_values_optional(frame: &DataFrame, column: &str) -> Result<Vec<Option<i64>>, String> {
    let series = frame
        .column(column)
        .map_err(|_| format!("Column not found: {column}"))?;
    let values = series
        .as_materialized_series()
        .cast(&DataType::Int64)
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    let values = values
        .i64()
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    Ok((0..values.len()).map(|index| values.get(index)).collect())
}

fn write_summary(path: &Path, summary: &ValidationSummary) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(summary)
        .map_err(|error| format!("Could not serialize the validation summary: {error}"))?;
    let parent = path
        .parent()
        .ok_or_else(|| "The validation summary has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the validation folder: {error}"))?;
    let temporary = parent.join(format!(".summary-{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the validation summary: {error}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish the validation summary: {error}"))
}

fn read_summary(path: &Path) -> Result<Option<ValidationSummary>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(path)
        .map_err(|error| format!("Could not read the validation summary: {error}"))?;
    serde_json::from_slice(&bytes)
        .map(Some)
        .map_err(|error| format!("The validation summary is invalid: {error}"))
}

fn policy_text(policy: Option<&CustomerIdentityPolicy>) -> Option<String> {
    policy.and_then(|policy| serde_json::to_string(policy).ok())
}

fn metadata_scope(contract: &TargetContract) -> Option<String> {
    if contract.metadata_source != "mi" {
        return None;
    }
    Some(format!(
        "{} · {} · language {} · {}/{} · TRTP=I",
        contract.metadata_host.as_deref().unwrap_or("ION API"),
        contract.metadata_tenant.as_deref().unwrap_or("tenant"),
        contract.metadata_language.as_deref().unwrap_or("GB"),
        contract.mi_program,
        contract.transaction
    ))
}

fn stale(
    summary: &ValidationSummary,
    run: &TargetRun,
    company: Option<&str>,
    plan: &plan::CleansingPlan,
    mapping: &Mapping,
    contract: &TargetContract,
    conversions_hash: &str,
    policy: Option<&CustomerIdentityPolicy>,
) -> bool {
    let source_hash = run
        .source
        .as_ref()
        .map(|source| source.sha256.as_str())
        .unwrap_or("");
    summary.source_sha256 != source_hash
        || summary.plan_version != plan.version
        || summary.mapping_version != mapping.version
        || summary.contract_hash != contract::contract_hash(contract)
        || summary.conversions_hash != conversions_hash
        || summary.metadata_snapshot_id != contract.metadata_snapshot_id
        || summary.metadata_fetched_at != contract.metadata_fetched_at
        || summary.company.as_deref() != company
        || summary.division != run.division
        || summary.customer_policy != policy_text(policy)
}

pub(crate) fn snapshot_for(
    app: &AppHandle,
    project: &Project,
    run: &TargetRun,
) -> Result<ValidationSnapshot, String> {
    let path = summary_path(project, &run.id);
    let Some(summary) = read_summary(&path)? else {
        return Ok(ValidationSnapshot {
            summary: None,
            stale: false,
        });
    };
    let contract = contract::contract_for(app, project, run)?;
    let plan = plan::read_plan(project, &run.id)?;
    let mapping = mapping::read_mapping(project, &run.id)?;
    let tables = conversion::workspace_tables(app, project)?;
    let conversions_hash = conversion::tables_hash(&tables);
    let policy = if contract.entity == "Customer" {
        Some(project.customer_identity().cloned().unwrap_or_default())
    } else {
        None
    };
    let stale = stale(
        &summary,
        run,
        project.company(),
        &plan,
        &mapping,
        &contract,
        &conversions_hash,
        policy.as_ref(),
    );
    Ok(ValidationSnapshot {
        summary: Some(summary),
        stale,
    })
}

#[tauri::command]
pub fn validation_get(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    target_run_id: String,
) -> Result<ValidationSnapshot, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    let run = project.target_run(&target_run_id)?;
    snapshot_for(&app, project, run)
}

#[tauri::command]
pub async fn validation_apply(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
) -> Result<ValidationResult, String> {
    let run = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        project.target_run(&target_run_id)?.clone()
    };
    let (contract, mapping, tables, policy, company, division) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        (
            contract::contract_for(&app, project, &run)?,
            mapping::read_mapping(project, &target_run_id)?,
            conversion::workspace_tables(&app, project)?,
            project.customer_identity().cloned(),
            project.company().map(str::to_owned),
            run.division.clone(),
        )
    };

    let (plan, applied) =
        plan::ensure_cleaned(&app, project_state.inner(), workers.inner(), &target_run_id).await?;
    let cleaned_path = PathBuf::from(&applied.table_path);
    let cleaned = tauri::async_runtime::spawn_blocking(move || {
        let file = File::open(&cleaned_path)
            .map_err(|error| format!("Could not open the cleaned table: {error}"))?;
        ParquetReader::new(file)
            .finish()
            .map_err(|error| format!("Could not read the cleaned table: {error}"))
    })
    .await
    .map_err(|error| format!("Validation task failed: {error}"))??;

    let customer = if contract.entity == "Customer" {
        let policy = policy.unwrap_or_default();
        let legacy_column = policy.legacy_column.clone().unwrap_or_default();
        let legacy_column_present = cleaned.column(&legacy_column).is_ok();
        let legacy_values = if legacy_column_present {
            string_values(&cleaned, &legacy_column)?
        } else {
            Vec::new()
        };
        let cuno_values = if policy.mode == "sequence" && legacy_column_present {
            let guard = project_state
                .0
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            let project = guard.as_ref().ok_or("No project is open.")?;
            customer::generate_cuno(project, &policy, &legacy_values)?
        } else {
            Vec::new()
        };
        Some(CustomerPreparation {
            policy: Some(policy),
            legacy_values,
            cuno_values,
            legacy_column_present,
        })
    } else {
        None
    };

    let prepared = prepare_frame(
        &cleaned,
        &contract,
        &mapping,
        company.as_deref(),
        division.as_deref(),
        customer.as_ref(),
    )?;
    let mut issues = prepared.issues;
    issues.extend(validate_frame(&prepared.frame, &contract, &tables)?);

    let summary = ValidationSummary {
        target_id: contract.id.clone(),
        target_label: contract.label.clone(),
        entity: contract.entity.clone(),
        metadata_source: contract.metadata_source.clone(),
        metadata_snapshot_id: contract.metadata_snapshot_id.clone(),
        metadata_fetched_at: contract.metadata_fetched_at,
        metadata_scope: metadata_scope(&contract),
        metadata_error: contract.metadata_error.clone(),
        rows: prepared.frame.height() as u64,
        mapped_fields: prepared.frame.width().saturating_sub(1) as u64,
        required_fields: contract
            .fields
            .iter()
            .filter(|field| field.required)
            .count() as u64,
        required_mapped: contract
            .fields
            .iter()
            .filter(|field| field.required && prepared.frame.column(&field.name).is_ok())
            .count() as u64,
        errors: issues
            .iter()
            .filter(|issue| issue.severity == "error")
            .count() as u64,
        warnings: issues
            .iter()
            .filter(|issue| issue.severity == "warn")
            .count() as u64,
        notes: issues
            .iter()
            .filter(|issue| issue.severity == "note")
            .count() as u64,
        total_issues: issues.len() as u64,
        blocking: issues.iter().any(|issue| issue.severity == "error"),
        recipe_changes: applied.steps.iter().map(|step| step.changed).sum(),
        recipe_removed: applied.removed,
        recipe_skipped: applied.skipped,
        source_sha256: run
            .source
            .as_ref()
            .map(|source| source.sha256.clone())
            .unwrap_or_default(),
        plan_version: plan.version,
        mapping_version: mapping.version,
        contract_hash: contract::contract_hash(&contract),
        conversions_hash: conversion::tables_hash(&tables),
        company: company.clone(),
        division: division.clone(),
        customer_policy: policy_text(customer.as_ref().and_then(|prep| prep.policy.as_ref())),
        validated_at: now_secs(),
    };

    let directory = validation_dir_from_state(&project_state, &target_run_id)?;
    let clean_destination = directory.join("clean.parquet");
    let issues_destination = directory.join("issues.parquet");
    let summary_destination = directory.join("summary.json");
    let frame_for_write = prepared.frame.clone();
    let issues_for_write = issues.clone();
    let summary_for_write = summary.clone();
    tauri::async_runtime::spawn_blocking(move || {
        write_frame(&frame_for_write, &clean_destination)?;
        let frame = issues_frame(&issues_for_write)?;
        write_frame(&frame, &issues_destination)?;
        write_summary(&summary_destination, &summary_for_write)
    })
    .await
    .map_err(|error| format!("Validation write task failed: {error}"))??;

    let snapshot = {
        let mut guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_mut().ok_or("No project is open.")?;
        let status = if summary.blocking {
            "blocked"
        } else {
            "validated"
        };
        project.set_run_status(&target_run_id, status)?;
        project.save()?;
        project.snapshot()
    };

    Ok(ValidationResult {
        project: snapshot,
        summary,
        issues: issues.into_iter().take(ISSUE_LIMIT).collect(),
    })
}

fn validation_dir_from_state(
    project_state: &ProjectState,
    run_id: &str,
) -> Result<PathBuf, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    let directory = validation_dir(project, run_id);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the validation folder: {error}"))?;
    Ok(directory)
}

fn safe_stem(path: &str) -> String {
    Path::new(path)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .map(|stem| {
            stem.chars()
                .map(|character| {
                    if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
                        character
                    } else {
                        '_'
                    }
                })
                .collect::<String>()
        })
        .filter(|stem| !stem.is_empty())
        .unwrap_or_else(|| "source".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn contract(target_id: &str) -> TargetContract {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../templates");
        contract::load_contract_from_dir(&directory, target_id).expect("contract")
    }

    fn frame(data: &[(&str, Vec<&str>)]) -> DataFrame {
        let rows = data.first().map(|(_, values)| values.len()).unwrap_or(0);
        let mut columns: Vec<Column> =
            vec![Series::new("src_row".into(), (0..rows as i64).collect::<Vec<_>>()).into()];
        for (name, values) in data {
            columns.push(Series::new((*name).into(), values.clone()).into());
        }
        DataFrame::new(rows, columns).expect("frame")
    }

    fn mapping(pairs: &[(&str, &str)]) -> Mapping {
        Mapping {
            mappings: pairs
                .iter()
                .map(|(field, source)| ((*field).into(), (*source).into()))
                .collect(),
            ..Mapping::default()
        }
    }

    #[test]
    fn prepares_defaults_and_context_and_checks_real_contract_issues() {
        let contract = contract("MMS200_Basic");
        let cleaned = frame(&[
            ("ITNO", vec!["A001", "A001", "B001", "C 01"]),
            ("ITDS", vec!["Widget", "Widget", "Bolt", "Nut"]),
            ("UNMS", vec!["PCS", "PCS", "BAD", "PCS"]),
            ("ITTY", vec!["01", "01", "01", "01"]),
        ]);
        let prepared = prepare_frame(
            &cleaned,
            &contract,
            &mapping(&[
                ("ITNO", "ITNO"),
                ("ITDS", "ITDS"),
                ("UNMS", "UNMS"),
                ("ITTY", "ITTY"),
            ]),
            Some("001"),
            None,
            None,
        )
        .expect("prepare");

        let stat = string_values(&prepared.frame, "STAT").expect("STAT");
        let resp = string_values(&prepared.frame, "RESP").expect("RESP");
        let cono = string_values(&prepared.frame, "CONO").expect("CONO");
        assert_eq!(stat, vec!["20", "20", "20", "20"]);
        assert_eq!(resp, vec!["MIG", "MIG", "MIG", "MIG"]);
        assert_eq!(cono, vec!["001", "001", "001", "001"]);

        let issues = validate_frame(&prepared.frame, &contract, &[]).expect("validate");
        assert_eq!(
            issues
                .iter()
                .filter(|issue| issue.kind == "duplicate_key")
                .count(),
            2
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.kind == "bad_code" && issue.field == "UNMS")
        );
        assert!(
            issues
                .iter()
                .any(|issue| issue.kind == "bad_format" && issue.row == Some(3))
        );
        assert!(!issues.iter().any(|issue| issue.kind == "missing_column"));
    }

    #[test]
    fn live_numeric_metadata_enforces_syntax_and_decimals() {
        let mut contract = contract("MMS200_Basic");
        contract.metadata_source = "mi".into();
        let field = contract
            .fields
            .iter_mut()
            .find(|field| field.name == "ITNO")
            .expect("ITNO");
        field.type_name = "number".into();
        field.decimals = Some(2);
        let cleaned = frame(&[("ITNO", vec!["1.25", "1.256", "abc", ""])]);
        let issues = validate_frame(&cleaned, &contract, &[]).expect("validate");
        let numeric: Vec<&ValidationIssue> = issues
            .iter()
            .filter(|issue| issue.kind == "bad_format" && issue.field == "ITNO")
            .collect();
        assert_eq!(numeric.len(), 2);
        assert!(
            numeric
                .iter()
                .any(|issue| issue.message.contains("decimal"))
        );
        assert!(
            numeric
                .iter()
                .any(|issue| issue.message.contains("numeric"))
        );
    }

    #[test]
    fn missing_company_context_is_a_blocking_column_issue() {
        let contract = contract("MMS200_Basic");
        let cleaned = frame(&[
            ("ITNO", vec!["A"]),
            ("ITDS", vec!["Widget"]),
            ("UNMS", vec!["PCS"]),
            ("ITTY", vec!["01"]),
        ]);
        let prepared = prepare_frame(
            &cleaned,
            &contract,
            &mapping(&[
                ("ITNO", "ITNO"),
                ("ITDS", "ITDS"),
                ("UNMS", "UNMS"),
                ("ITTY", "ITTY"),
            ]),
            None,
            None,
            None,
        )
        .expect("prepare");
        assert!(
            prepared
                .issues
                .iter()
                .any(|issue| issue.kind == "missing_context" && issue.field == "CONO")
        );
    }

    #[test]
    fn missing_mapped_source_column_is_reported() {
        let contract = contract("MMS200_Basic");
        let cleaned = frame(&[("ITDS", vec!["Widget"])]);
        let prepared = prepare_frame(
            &cleaned,
            &contract,
            &mapping(&[("ITNO", "MISSING")]),
            Some("001"),
            None,
            None,
        )
        .expect("prepare");
        assert!(
            prepared
                .issues
                .iter()
                .any(|issue| issue.kind == "missing_column" && issue.field == "ITNO")
        );
    }

    #[test]
    fn customer_direct_identity_fills_cuno_yref_and_alcu() {
        let contract = contract("CRS610");
        let cleaned = frame(&[
            ("CUSTNO", vec!["LEG1", "LEG2"]),
            ("CUTM", vec!["T", "T"]),
            ("CUNM", vec!["Name 1", "Name 2"]),
            ("CUA1", vec!["Street 1", "Street 2"]),
        ]);
        let policy = CustomerIdentityPolicy {
            mode: "direct".into(),
            legacy_column: Some("CUSTNO".into()),
            ..CustomerIdentityPolicy::default()
        };
        let customer = CustomerPreparation {
            policy: Some(policy),
            legacy_values: vec!["LEG1".into(), "LEG2".into()],
            cuno_values: Vec::new(),
            legacy_column_present: true,
        };
        let prepared = prepare_frame(
            &cleaned,
            &contract,
            &mapping(&[("CUTM", "CUTM"), ("CUNM", "CUNM"), ("CUA1", "CUA1")]),
            Some("001"),
            Some("001"),
            Some(&customer),
        )
        .expect("prepare");
        assert_eq!(
            string_values(&prepared.frame, "CUNO").expect("CUNO"),
            vec!["LEG1", "LEG2"]
        );
        assert_eq!(
            string_values(&prepared.frame, "YREF").expect("YREF"),
            vec!["LEG1", "LEG2"]
        );
        assert_eq!(
            string_values(&prepared.frame, "ALCU").expect("ALCU"),
            vec!["LEG1", "LEG2"]
        );
        let issues = validate_frame(&prepared.frame, &contract, &[]).expect("validate");
        assert!(
            !issues
                .iter()
                .any(|issue| issue.kind == "missing_context" && issue.field == "CUNO")
        );
    }

    #[test]
    fn explicit_customer_identity_requires_a_cuno_mapping() {
        let contract = contract("CRS610");
        let cleaned = frame(&[
            ("CUTM", vec!["T"]),
            ("CUNM", vec!["Name"]),
            ("CUA1", vec!["Street"]),
        ]);
        let policy = CustomerIdentityPolicy::default();
        let customer = CustomerPreparation {
            policy: Some(policy),
            legacy_values: Vec::new(),
            cuno_values: Vec::new(),
            legacy_column_present: false,
        };
        let prepared = prepare_frame(
            &cleaned,
            &contract,
            &mapping(&[("CUTM", "CUTM"), ("CUNM", "CUNM"), ("CUA1", "CUA1")]),
            Some("001"),
            Some("001"),
            Some(&customer),
        )
        .expect("prepare");
        assert!(
            prepared
                .issues
                .iter()
                .any(|issue| issue.kind == "missing_context" && issue.field == "CUNO")
        );
    }

    #[test]
    fn static_values_fill_every_row() {
        let contract = contract("CRS610");
        let cleaned = frame(&[
            ("CUNO", vec!["C1", "C2"]),
            ("CUTM", vec!["T", "T"]),
            ("CUNM", vec!["Name 1", "Name 2"]),
            ("CUA1", vec!["Street 1", "Street 2"]),
        ]);
        let mut map = mapping(&[
            ("CUNO", "CUNO"),
            ("CUTM", "CUTM"),
            ("CUNM", "CUNM"),
            ("CUA1", "CUA1"),
        ]);
        map.static_values.insert("CSCD".into(), "GB".into());
        map.static_values.insert("TOWN".into(), "London".into());
        let prepared = prepare_frame(&cleaned, &contract, &map, Some("750"), Some("001"), None)
            .expect("prepare");
        assert_eq!(
            string_values(&prepared.frame, "CSCD").expect("CSCD"),
            vec!["GB", "GB"]
        );
        assert_eq!(
            string_values(&prepared.frame, "TOWN").expect("TOWN"),
            vec!["London", "London"]
        );
    }

    #[test]
    fn customer_division_is_blank_and_optional() {
        let contract = contract("CRS610");
        let cleaned = frame(&[
            ("CUSTNO", vec!["LEG1", "LEG2"]),
            ("CUTM", vec!["T", "T"]),
            ("CUNM", vec!["Name 1", "Name 2"]),
            ("CUA1", vec!["Street 1", "Street 2"]),
        ]);
        let prepared = prepare_frame(
            &cleaned,
            &contract,
            &mapping(&[
                ("CUNO", "CUSTNO"),
                ("CUTM", "CUTM"),
                ("CUNM", "CUNM"),
                ("CUA1", "CUA1"),
            ]),
            Some("750"),
            Some("001"),
            None,
        )
        .expect("prepare");
        assert_eq!(
            string_values(&prepared.frame, "DIVI").expect("DIVI"),
            vec!["", ""]
        );
        assert!(!prepared.issues.iter().any(|issue| issue.field == "DIVI"));
    }

    #[test]
    fn bad_code_names_the_meaning_when_the_tenant_allows_it() {
        let contract = contract("CRS610");
        let cleaned = frame(&[
            ("CUSTNO", vec!["LEG1"]),
            ("CUTM", vec!["T"]),
            ("CUNM", vec!["Name"]),
            ("CUA1", vec!["Street"]),
            ("CSCD", vec!["USA"]),
        ]);
        let policy = CustomerIdentityPolicy {
            mode: "direct".into(),
            legacy_column: Some("CUSTNO".into()),
            ..CustomerIdentityPolicy::default()
        };
        let customer = CustomerPreparation {
            policy: Some(policy),
            legacy_values: vec!["L1".into()],
            cuno_values: Vec::new(),
            legacy_column_present: true,
        };
        let prepared = prepare_frame(
            &cleaned,
            &contract,
            &mapping(&[
                ("CUTM", "CUTM"),
                ("CUNM", "CUNM"),
                ("CUA1", "CUA1"),
                ("CSCD", "CSCD"),
            ]),
            Some("001"),
            Some("001"),
            Some(&customer),
        )
        .expect("prepare");
        let table = ConversionTable {
            id: "curated.country".into(),
            name: "Country codes".into(),
            domain: Some("country".into()),
            scope: "shared".into(),
            source_kind: "curated".into(),
            source_label: String::new(),
            target_length: Some(3),
            note: String::new(),
            stco: None,
            synced_at: None,
            mappings: vec![
                crate::conversion::ConversionMapping {
                    from: "USA".into(),
                    to: "US".into(),
                    note: String::new(),
                },
                crate::conversion::ConversionMapping {
                    from: "US".into(),
                    to: "US".into(),
                    note: String::new(),
                },
            ],
        };
        let issues = validate_frame(&prepared.frame, &contract, &[table]).expect("validate");
        let bad = issues
            .iter()
            .find(|issue| issue.kind == "bad_code" && issue.field == "CSCD")
            .expect("bad code");
        assert_eq!(bad.message, "not in CSCD (USA means US)");
    }

    #[test]
    fn project_conversion_targets_extend_allowed_codes() {
        let contract = contract("CRS610");
        let cleaned = frame(&[("CSCD", vec!["X1", "ALIAS"])]);
        let table = ConversionTable {
            id: "custom-m3-cscd".into(),
            name: "M3 countries".into(),
            domain: Some("country".into()),
            scope: "project".into(),
            source_kind: "m3".into(),
            source_label: "CRS175MI/LstGeneralCode · STCO=CSCD".into(),
            target_length: Some(3),
            note: String::new(),
            stco: Some("CSCD".into()),
            synced_at: None,
            mappings: vec![crate::conversion::ConversionMapping {
                from: "ALIAS".into(),
                to: "X1".into(),
                note: String::new(),
            }],
        };
        let with_table = validate_frame(&cleaned, &contract, &[table]).expect("validate");
        let bad: Vec<&ValidationIssue> = with_table
            .iter()
            .filter(|issue| issue.kind == "bad_code" && issue.field == "CSCD")
            .collect();
        assert_eq!(bad.len(), 1);
        assert_eq!(bad[0].before.as_deref(), Some("ALIAS"));

        let without = validate_frame(&cleaned, &contract, &[]).expect("validate");
        assert_eq!(
            without
                .iter()
                .filter(|issue| issue.kind == "bad_code" && issue.field == "CSCD")
                .count(),
            2
        );
    }

    #[test]
    fn customer_mail_is_validated_and_placeholders_are_ignored() {
        let contract = contract("CRS610");
        let cleaned = frame(&[
            ("CUSTNO", vec!["LEG1", "LEG2", "LEG3"]),
            ("CUTM", vec!["T", "T", "T"]),
            ("CUNM", vec!["A", "B", "C"]),
            ("CUA1", vec!["S1", "S2", "S3"]),
            ("MAIL", vec!["nope", "a@b.co", "N/A"]),
        ]);
        let policy = CustomerIdentityPolicy {
            mode: "direct".into(),
            legacy_column: Some("CUSTNO".into()),
            ..CustomerIdentityPolicy::default()
        };
        let customer = CustomerPreparation {
            policy: Some(policy),
            legacy_values: vec!["L1".into(), "L2".into(), "L3".into()],
            cuno_values: Vec::new(),
            legacy_column_present: true,
        };
        let prepared = prepare_frame(
            &cleaned,
            &contract,
            &mapping(&[
                ("CUTM", "CUTM"),
                ("CUNM", "CUNM"),
                ("CUA1", "CUA1"),
                ("MAIL", "MAIL"),
            ]),
            Some("001"),
            Some("001"),
            Some(&customer),
        )
        .expect("prepare");
        let issues = validate_frame(&prepared.frame, &contract, &[]).expect("validate");
        let mail: Vec<&ValidationIssue> = issues
            .iter()
            .filter(|issue| issue.field == "MAIL" && issue.kind == "bad_format")
            .collect();
        assert_eq!(mail.len(), 1);
        assert_eq!(mail[0].row, Some(0));
    }
}

#[tauri::command]
pub async fn validation_export(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
    folder: String,
) -> Result<ValidationExportResult, String> {
    let (run, summary, mapping, plan, clean, issues, target_contract) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let run = project.target_run(&target_run_id)?.clone();
        let directory = validation_dir(project, &target_run_id);
        let summary = read_summary(&directory.join("summary.json"))?
            .ok_or_else(|| "Validate the target before exporting.".to_string())?;
        let target_contract = contract::contract_for(&app, project, &run)?;
        let mapping = mapping::read_mapping(project, &target_run_id)?;
        let plan = plan::read_plan(project, &target_run_id)?;
        let tables = conversion::workspace_tables(&app, project)?;
        let conversions_hash = conversion::tables_hash(&tables);
        let policy = if target_contract.entity == "Customer" {
            Some(project.customer_identity().cloned().unwrap_or_default())
        } else {
            None
        };
        if stale(
            &summary,
            &run,
            project.company(),
            &plan,
            &mapping,
            &target_contract,
            &conversions_hash,
            policy.as_ref(),
        ) {
            return Err("The validation result is stale. Validate again before exporting.".into());
        }
        (
            run,
            summary,
            mapping,
            plan,
            directory.join("clean.parquet"),
            directory.join("issues.parquet"),
            target_contract,
        )
    };
    if !clean.is_file() || !issues.is_file() {
        return Err("The validation result files are missing. Validate again.".into());
    }

    let (_plan, applied) =
        plan::ensure_cleaned(&app, project_state.inner(), workers.inner(), &target_run_id).await?;
    let recipe_issues = PathBuf::from(&applied.table_path)
        .parent()
        .map(|parent| parent.join("issues.parquet"))
        .filter(|path| path.is_file());

    let output = PathBuf::from(&folder);
    fs::create_dir_all(&output)
        .map_err(|error| format!("Could not create the export folder: {error}"))?;
    let stem = safe_stem(
        run.source
            .as_ref()
            .map(|source| source.path.as_str())
            .unwrap_or("source"),
    );
    let ready = output.join(format!("M3_READY_{stem}.csv"));
    let errors = output.join(format!("ERRORS_{stem}.xlsx"));
    let mapping_file = output.join(format!("MAPPING_{stem}.json"));
    let plan_file = output.join(format!("PLAN_{stem}.json"));
    fs::write(
        &mapping_file,
        serde_json::to_vec_pretty(&mapping)
            .map_err(|error| format!("Could not serialize the mapping: {error}"))?,
    )
    .map_err(|error| format!("Could not write the mapping snapshot: {error}"))?;
    fs::write(
        &plan_file,
        serde_json::to_vec_pretty(&plan)
            .map_err(|error| format!("Could not serialize the plan: {error}"))?,
    )
    .map_err(|error| format!("Could not write the plan snapshot: {error}"))?;

    let metadata = serde_json::json!({
        "target_id": target_contract.id,
        "source_sha256": &summary.source_sha256,
        "plan_version": summary.plan_version,
        "mapping_version": summary.mapping_version,
        "company": &summary.company,
        "division": &summary.division,
        "metadata_source": &summary.metadata_source,
        "metadata_snapshot_id": &summary.metadata_snapshot_id,
        "metadata_fetched_at": summary.metadata_fetched_at,
        "metadata_scope": &summary.metadata_scope,
        "metadata_error": &summary.metadata_error,
    });
    let payload = serde_json::json!({
        "clean_path": clean.to_string_lossy(),
        "issues_path": issues.to_string_lossy(),
        "recipe_issues_path": recipe_issues.as_ref().map(|path| path.to_string_lossy().into_owned()),
        "ready_path": ready.to_string_lossy(),
        "errors_path": errors.to_string_lossy(),
        "metadata": metadata,
    });
    let exported = adapter::export_validation(&app, &workers, payload).await?;
    let mut files = vec![exported.ready_path, exported.errors_path];
    files.push(mapping_file.to_string_lossy().into_owned());
    files.push(plan_file.to_string_lossy().into_owned());
    Ok(ValidationExportResult {
        files,
        blocking: summary.blocking,
    })
}

#[tauri::command]
pub fn validation_issues(
    project_state: State<'_, ProjectState>,
    target_run_id: String,
    offset: u64,
    limit: u64,
) -> Result<ValidationPage, String> {
    if limit == 0 {
        return Err("The issue page size must be at least one.".into());
    }
    let limit = limit.min(500);
    let path = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        project.target_run(&target_run_id)?;
        issues_path(project, &target_run_id)
    };
    if !path.is_file() {
        return Err("Validate the target before viewing issues.".into());
    }
    let issues = read_issues(&path)?;
    let total_rows = issues.len() as u64;
    let start = (offset as usize).min(issues.len());
    let end = (start + limit as usize).min(issues.len());
    Ok(ValidationPage {
        total_rows,
        offset,
        limit,
        issues: issues[start..end].to_vec(),
    })
}
