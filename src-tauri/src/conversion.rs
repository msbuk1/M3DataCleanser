use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};

use polars::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::adapter::{self, WorkerState};
use crate::project::{display_path, Project, ProjectState, TargetRun};
use crate::source;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionMapping {
    pub from: String,
    pub to: String,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConversionTable {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub domain: Option<String>,
    pub scope: String,
    pub source_kind: String,
    pub source_label: String,
    #[serde(default)]
    pub target_length: Option<u64>,
    #[serde(default)]
    pub note: String,
    pub mappings: Vec<ConversionMapping>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ConversionCoverage {
    pub table_id: String,
    pub table_name: String,
    pub column: String,
    pub total_distinct: u64,
    pub mapped: u64,
    pub unmapped: u64,
    pub mapped_pct: f64,
    pub target_length: Option<u64>,
    pub unmapped_values: Vec<String>,
    pub over_length_values: Vec<String>,
}

pub(crate) fn domain_for_field(field: &str) -> Option<&'static str> {
    match field.to_uppercase().as_str() {
        "CSCD" | "COUNTRY" => Some("country"),
        "CUCD" | "CURRENCY" => Some("currency"),
        "UNMS" | "UOM" => Some("uom"),
        "STAT" | "STATUS" => Some("status"),
        "TEPY" | "PAY_TERM" => Some("payment"),
        "FACI" => Some("faci"),
        "WHLO" => Some("whlo"),
        "ACCOUNT_TYPE" => Some("account"),
        _ => None,
    }
}

pub(crate) fn normalize_key(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase()
}

fn lookup_keys(value: &str) -> (String, String) {
    (normalize_key(value), value.trim().to_uppercase())
}

pub(crate) fn build_lookup(table: &ConversionTable) -> HashMap<String, String> {
    let mut lookup = HashMap::new();
    for mapping in &table.mappings {
        let target = mapping.to.clone();
        let (normalized, raw) = lookup_keys(&mapping.from);
        for key in [normalized, raw] {
            if !key.is_empty() {
                lookup.insert(key, target.clone());
            }
        }
    }
    lookup
}

pub(crate) fn lookup_target(
    lookup: &HashMap<String, String>,
    value: &str,
) -> Option<String> {
    let (normalized, raw) = lookup_keys(value);
    lookup.get(&normalized).or_else(|| lookup.get(&raw)).cloned()
}

fn domain_label(domain: &str) -> String {
    match domain {
        "country" => "Country codes".into(),
        "currency" => "Currency codes".into(),
        "uom" => "Units of measure".into(),
        "status" => "Status codes".into(),
        "payment" => "Payment terms".into(),
        "account" => "Account types".into(),
        "faci" => "Facilities".into(),
        "whlo" => "Warehouses".into(),
        other => {
            let mut chars = other.chars();
            match chars.next() {
                Some(first) => first.to_uppercase().collect::<String>() + chars.as_str(),
                None => "Conversion table".into(),
            }
        }
    }
}

fn domain_length(domain: &str) -> Option<u64> {
    match domain {
        "country" | "currency" | "uom" | "payment" | "faci" | "whlo" => Some(3),
        "status" => Some(2),
        "account" => Some(10),
        _ => None,
    }
}

fn load_curated_from_file(path: &Path) -> Result<Vec<ConversionTable>, String> {
    let bytes = fs::read(path)
        .map_err(|error| format!("Could not read the code tables: {error}"))?;
    let value: Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("The code tables are invalid JSON: {error}"))?;
    let aliases = value
        .get("aliases")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default();

    let mut tables = Vec::new();
    for (domain, entries) in aliases.clone() {
        let Some(entries) = entries.as_object() else {
            continue;
        };
        let mut mappings = Vec::new();
        for (canonical, variants) in entries {
            mappings.push(ConversionMapping {
                from: canonical.clone(),
                to: canonical.clone(),
                note: String::new(),
            });
            if let Some(variants) = variants.as_array() {
                for variant in variants.iter().filter_map(Value::as_str) {
                    mappings.push(ConversionMapping {
                        from: variant.to_owned(),
                        to: canonical.clone(),
                        note: String::new(),
                    });
                }
            }
        }
        tables.push(ConversionTable {
            id: format!("curated.{domain}"),
            name: domain_label(&domain),
            domain: Some(domain.clone()),
            scope: "shared".into(),
            source_kind: "curated".into(),
            source_label: format!("templates/code_tables.json · {domain} aliases"),
            target_length: domain_length(&domain),
            note: "Curated aliases; live tenant values arrive with the metadata snapshot.".into(),
            mappings,
        });
    }

    for (key, entries) in value.as_object().into_iter().flatten() {
        if key == "aliases" || !key.chars().all(|character| character.is_ascii_uppercase()) {
            continue;
        }
        let Some(entries) = entries.as_array() else {
            continue;
        };
        if !entries.iter().all(Value::is_string) {
            continue;
        }
        let domain = key.to_lowercase();
        let alias_domain = match key.as_str() {
            "CSCD" => "country",
            "CUCD" => "currency",
            "UNMS" => "uom",
            _ => domain.as_str(),
        };
        if aliases
            .keys()
            .any(|existing| existing.eq_ignore_ascii_case(alias_domain))
        {
            continue;
        }
        let mappings = entries
            .iter()
            .filter_map(Value::as_str)
            .map(|value| ConversionMapping {
                from: value.to_owned(),
                to: value.to_owned(),
                note: String::new(),
            })
            .collect();
        tables.push(ConversionTable {
            id: format!("curated.reference.{domain}"),
            name: domain_label(&domain),
            domain: Some(domain.clone()),
            scope: "shared".into(),
            source_kind: "curated".into(),
            source_label: format!("templates/code_tables.json · {key} values"),
            target_length: domain_length(&domain),
            note: "Curated reference values; live tenant values arrive with the metadata snapshot."
                .into(),
            mappings,
        });
    }

    tables.sort_by(|left, right| left.name.cmp(&right.name).then_with(|| left.id.cmp(&right.id)));
    Ok(tables)
}

pub(crate) fn curated_tables(app: &AppHandle) -> Result<Vec<ConversionTable>, String> {
    let path = crate::targets::targets_dir(app)?.join("code_tables.json");
    load_curated_from_file(&path)
}

fn conversions_dir(project: &Project) -> PathBuf {
    project.folder().join("conversions")
}

pub(crate) fn project_tables(project: &Project) -> Result<Vec<ConversionTable>, String> {
    let directory = conversions_dir(project);
    if !directory.is_dir() {
        return Ok(Vec::new());
    }
    let mut tables = Vec::new();
    for entry in fs::read_dir(&directory)
        .map_err(|error| format!("Could not read the project conversion tables: {error}"))?
    {
        let path = entry
            .map_err(|error| format!("Could not read a conversion entry: {error}"))?
            .path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        let bytes = fs::read(&path)
            .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
        let mut table: ConversionTable = serde_json::from_slice(&bytes)
            .map_err(|error| format!("{} is not a valid conversion table: {error}", path.display()))?;
        table.scope = "project".into();
        table.source_kind = "custom".into();
        tables.push(table);
    }
    tables.sort_by(|left, right| left.name.cmp(&right.name).then_with(|| left.id.cmp(&right.id)));
    Ok(tables)
}

pub(crate) fn workspace_tables(
    app: &AppHandle,
    project: &Project,
) -> Result<Vec<ConversionTable>, String> {
    let mut tables = curated_tables(app)?;
    tables.extend(project_tables(project)?);
    Ok(tables)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The conversion table path has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the conversion folder: {error}"))?;
    let temporary = parent.join(format!(".{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the conversion table: {error}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish the conversion table: {error}"))
}

pub(crate) fn coverage_for_values(
    table: &ConversionTable,
    column: &str,
    values: &[String],
) -> ConversionCoverage {
    let lookup = build_lookup(table);
    let mut distinct = HashSet::new();
    let mut mapped = 0u64;
    let mut unmapped_values = Vec::new();
    let mut targets = BTreeSet::new();

    for value in values {
        if value.trim().is_empty() || !distinct.insert(value.as_str()) {
            continue;
        }
        match lookup_target(&lookup, value) {
            Some(target) => {
                mapped += 1;
                targets.insert(target);
            }
            None => unmapped_values.push(value.clone()),
        }
    }

    unmapped_values.sort();
    unmapped_values.dedup();
    let over_length_values: Vec<String> = match table.target_length {
        Some(limit) => targets
            .into_iter()
            .filter(|target| target.chars().count() as u64 > limit)
            .collect(),
        None => Vec::new(),
    };
    let total = distinct.len() as u64;
    let unmapped = unmapped_values.len() as u64;
    let mapped_pct = if total == 0 {
        100.0
    } else {
        (1000.0 * mapped as f64 / total as f64).round() / 10.0
    };

    ConversionCoverage {
        table_id: table.id.clone(),
        table_name: table.name.clone(),
        column: column.to_owned(),
        total_distinct: total,
        mapped,
        unmapped,
        mapped_pct,
        target_length: table.target_length,
        unmapped_values: unmapped_values.into_iter().take(100).collect(),
        over_length_values,
    }
}

fn run_from_state(state: &ProjectState, run_id: &str) -> Result<TargetRun, String> {
    let guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    project.target_run(run_id).cloned()
}

fn source_column_values(table_path: &Path, column: &str) -> Result<Vec<String>, String> {
    let file = File::open(table_path)
        .map_err(|error| format!("Could not open the source table: {error}"))?;
    let frame = ParquetReader::new(file)
        .finish()
        .map_err(|error| format!("Could not read the source table: {error}"))?;
    let series = frame
        .column(column)
        .map_err(|_| format!("Column not found in the source: {column}"))?;
    let strings = series
        .as_materialized_series()
        .cast(&DataType::String)
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    let values = strings
        .str()
        .map_err(|error| format!("Could not read column {column}: {error}"))?;
    let mut out = Vec::with_capacity(values.len());
    for index in 0..values.len() {
        out.push(values.get(index).unwrap_or("").to_owned());
    }
    Ok(out)
}

#[tauri::command]
pub fn conversion_list(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
) -> Result<Vec<ConversionTable>, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    match guard.as_ref() {
        Some(project) => workspace_tables(&app, project),
        None => curated_tables(&app),
    }
}

#[tauri::command]
pub async fn conversion_coverage(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
    table_id: String,
    column: String,
) -> Result<ConversionCoverage, String> {
    let run = run_from_state(&project_state, &target_run_id)?;
    let source = run
        .source
        .clone()
        .ok_or_else(|| "Add a source to this target first.".to_string())?;
    let table = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        workspace_tables(&app, project)?
            .into_iter()
            .find(|table| table.id == table_id)
            .ok_or_else(|| format!("Unknown conversion table: {table_id}"))?
    };
    let table_path = source::ready_table(&app, &workers, &source).await?;
    let column_for_task = column.clone();
    let values = tauri::async_runtime::spawn_blocking(move || {
        source_column_values(&table_path, &column_for_task)
    })
    .await
    .map_err(|error| format!("Coverage task failed: {error}"))??;

    Ok(coverage_for_values(&table, &column, &values))
}

fn slug(value: &str) -> String {
    let mut out = String::new();
    for character in value.chars() {
        if character.is_ascii_alphanumeric() {
            out.push(character.to_ascii_lowercase());
        } else if !out.ends_with('-') {
            out.push('-');
        }
    }
    out.trim_matches('-').to_owned()
}

#[tauri::command]
pub async fn conversion_import_csv(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    path: String,
    name: String,
    target_length: Option<u64>,
    domain: Option<String>,
) -> Result<ConversionTable, String> {
    let folder = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        guard
            .as_ref()
            .ok_or("No project is open.")?
            .folder()
            .to_path_buf()
    };

    let cache = crate::cache_dir(&app)?.join("conversions");
    fs::create_dir_all(&cache)
        .map_err(|error| format!("Could not create the conversion cache: {error}"))?;
    let temporary = cache.join(format!("import-{}.parquet", Uuid::new_v4()));
    if let Err(error) = adapter::read_table(&app, &workers, Path::new(&path), &temporary).await {
        let _ = fs::remove_file(&temporary);
        return Err(error);
    }

    let temporary_for_task = temporary.clone();
    let table = tauri::async_runtime::spawn_blocking(move || {
        let file = File::open(&temporary_for_task)
            .map_err(|error| format!("Could not open the imported table: {error}"))?;
        let frame = ParquetReader::new(file)
            .finish()
            .map_err(|error| format!("Could not read the imported table: {error}"))?;
        let columns = frame
            .columns()
            .iter()
            .map(|column| column.name().to_string())
            .filter(|column| column != "src_row")
            .collect::<Vec<_>>();
        if columns.len() < 2 {
            return Err("The conversion CSV needs a source column and a target column.".to_string());
        }
        let source_values = frame
            .column(&columns[0])
            .and_then(|column| column.as_materialized_series().cast(&DataType::String))
            .map_err(|error| format!("Could not read {}: {error}", columns[0]))?;
        let target_values = frame
            .column(&columns[1])
            .and_then(|column| column.as_materialized_series().cast(&DataType::String))
            .map_err(|error| format!("Could not read {}: {error}", columns[1]))?;
        let source_values = source_values
            .str()
            .map_err(|error| format!("Could not read {}: {error}", columns[0]))?;
        let target_values = target_values
            .str()
            .map_err(|error| format!("Could not read {}: {error}", columns[1]))?;

        let mut mappings: Vec<ConversionMapping> = Vec::new();
        let mut seen = HashMap::new();
        for index in 0..source_values.len() {
            let from = source_values.get(index).unwrap_or("").trim();
            let to = target_values.get(index).unwrap_or("").trim();
            if from.is_empty() || to.is_empty() {
                continue;
            }
            let key = normalize_key(from);
            if let Some(position) = seen.get(&key).copied() {
                mappings[position] = ConversionMapping {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    note: String::new(),
                };
            } else {
                seen.insert(key, mappings.len());
                mappings.push(ConversionMapping {
                    from: from.to_owned(),
                    to: to.to_owned(),
                    note: String::new(),
                });
            }
        }
        if mappings.is_empty() {
            return Err("The conversion CSV has no usable rows.".to_string());
        }

        let name = if name.trim().is_empty() {
            Path::new(&path)
                .file_stem()
                .and_then(|stem| stem.to_str())
                .unwrap_or("Custom conversion")
                .to_owned()
        } else {
            name.trim().to_owned()
        };
        let id = format!("custom-{}-{}", slug(&name), &Uuid::new_v4().to_string()[..8]);
        let table = ConversionTable {
            id,
            name,
            domain: domain.filter(|value| !value.trim().is_empty()),
            scope: "project".into(),
            source_kind: "custom".into(),
            source_label: display_path(Path::new(&path)),
            target_length: target_length.filter(|value| *value > 0),
            note: "Project-scoped CSV import: first column source, second column target.".into(),
            mappings,
        };
        let bytes = serde_json::to_vec_pretty(&table)
            .map_err(|error| format!("Could not serialize the conversion table: {error}"))?;
        write_atomic(&folder.join("conversions").join(format!("{}.json", table.id)), &bytes)?;
        Ok(table)
    })
    .await
    .map_err(|error| format!("Conversion import failed: {error}"))??;

    let _ = fs::remove_file(&temporary);
    Ok(table)
}

#[tauri::command]
pub fn conversion_delete_custom(
    project_state: State<'_, ProjectState>,
    table_id: String,
) -> Result<(), String> {
    if !table_id.starts_with("custom-")
        || !table_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '-' || character == '_')
    {
        return Err("Only project custom tables can be removed.".into());
    }
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    let path = conversions_dir(project).join(format!("{table_id}.json"));
    if path.is_file() {
        fs::remove_file(&path)
            .map_err(|error| format!("Could not remove the conversion table: {error}"))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn code_tables_path() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../templates/code_tables.json")
    }

    #[test]
    fn curated_tables_include_country_aliases_and_payment_lengths() {
        let tables = load_curated_from_file(&code_tables_path()).expect("curated tables");
        let country = tables
            .iter()
            .find(|table| table.id == "curated.country")
            .expect("country table");
        let lookup = build_lookup(country);
        assert_eq!(lookup_target(&lookup, "U.S.").as_deref(), Some("US"));
        assert_eq!(lookup_target(&lookup, "USA").as_deref(), Some("US"));
        assert_eq!(lookup_target(&lookup, "Sweden").as_deref(), Some("SE"));

        let payment = tables
            .iter()
            .find(|table| table.id == "curated.payment")
            .expect("payment table");
        assert_eq!(payment.target_length, Some(3));
        let coverage = coverage_for_values(
            payment,
            "PAY_TERM",
            &["NET 30".into(), "N30".into(), "30 DAYS".into()],
        );
        assert_eq!(coverage.total_distinct, 3);
        assert_eq!(coverage.mapped, 3);
        assert!(coverage.over_length_values.contains(&"NET30".to_string()));
    }

    #[test]
    fn coverage_reports_unmapped_and_mapped_values() {
        let tables = load_curated_from_file(&code_tables_path()).expect("curated tables");
        let country = tables
            .iter()
            .find(|table| table.id == "curated.country")
            .expect("country table");
        let coverage = coverage_for_values(
            country,
            "COUNTRY",
            &["USA".into(), "Sweden".into(), "Atlantis".into(), "".into()],
        );

        assert_eq!(coverage.total_distinct, 3);
        assert_eq!(coverage.mapped, 2);
        assert_eq!(coverage.unmapped, 1);
        assert_eq!(coverage.mapped_pct, 66.7);
        assert_eq!(coverage.unmapped_values, vec!["Atlantis"]);
        assert!(coverage.over_length_values.is_empty());
    }

    #[test]
    fn curated_reference_tables_include_facilities_and_warehouses() {
        let tables = load_curated_from_file(&code_tables_path()).expect("curated tables");
        assert!(tables.iter().any(|table| table.id == "curated.reference.faci"));
        assert!(tables.iter().any(|table| table.id == "curated.reference.whlo"));
        assert!(!tables.iter().any(|table| table.id == "curated.reference.cscd"));
        assert!(!tables.iter().any(|table| table.id == "curated.reference.cucd"));
        assert!(!tables.iter().any(|table| table.id == "curated.reference.unms"));
    }
}
