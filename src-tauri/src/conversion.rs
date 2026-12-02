use std::collections::{BTreeSet, HashMap, HashSet};
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use polars::prelude::*;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::adapter::{self, WorkerState};
use crate::project::{Project, ProjectState, TargetRun, display_path};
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
    /// CSYTAB code type used to build an M3 snapshot (`STCO`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stco: Option<String>,
    /// Unix seconds of the last successful M3 rebuild.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub synced_at: Option<u64>,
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

pub(crate) fn lookup_target(lookup: &HashMap<String, String>, value: &str) -> Option<String> {
    let (normalized, raw) = lookup_keys(value);
    lookup
        .get(&normalized)
        .or_else(|| lookup.get(&raw))
        .cloned()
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

/// Canonical conversion domain. Tables may be created from a target field
/// name (`UNMS`) or a CSYTAB key (`UNIT`); validation must match both.
pub(crate) fn canonical_domain(value: &str) -> String {
    match value.trim().to_lowercase().as_str() {
        "cscd" | "country" => "country".into(),
        "cucd" | "currency" => "currency".into(),
        "unms" | "unit" | "uom" => "uom".into(),
        "tepy" | "payment" => "payment".into(),
        "stat" | "status" => "status".into(),
        other => other.into(),
    }
}

fn stco_meta(code: &str) -> Option<(&'static str, Option<u64>)> {
    match code.to_uppercase().as_str() {
        "CSCD" => Some(("country", Some(3))),
        "CUCD" => Some(("currency", Some(3))),
        "TEPY" => Some(("payment", Some(3))),
        "UNIT" | "UNMS" => Some(("uom", Some(3))),
        "LNCD" => Some(("language", Some(3))),
        "CUGP" => Some(("customer_group", Some(3))),
        "ITGR" => Some(("item_group", Some(3))),
        "ITCL" => Some(("product_group", Some(3))),
        "MODL" => Some(("delivery_method", None)),
        "TEDL" => Some(("delivery_terms", None)),
        "PYME" => Some(("payment_method", None)),
        "ARCD" => Some(("reason_code", None)),
        _ => None,
    }
}

fn valid_stco(code: &str) -> bool {
    !code.is_empty()
        && code.len() <= 10
        && code
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
}

fn table_stco(table: &ConversionTable) -> Option<String> {
    let candidate = table
        .stco
        .clone()
        .or_else(|| table.id.strip_prefix("custom-m3-").map(str::to_uppercase))
        .or_else(|| {
            table
                .source_label
                .split("STCO=")
                .nth(1)
                .and_then(|rest| {
                    rest.split(|character: char| !character.is_ascii_alphanumeric())
                        .next()
                })
                .map(str::to_uppercase)
        });
    candidate
        .map(|code| code.trim().to_uppercase())
        .filter(|code| valid_stco(code))
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or(0)
}

/// Fingerprint the conversion tables that validation used. A table edit or
/// M3 rebuild changes this hash, so the old validation result becomes stale.
pub(crate) fn tables_hash(tables: &[ConversionTable]) -> String {
    let bytes = serde_json::to_vec(tables).unwrap_or_default();
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

fn load_curated_from_file(path: &Path) -> Result<Vec<ConversionTable>, String> {
    let bytes =
        fs::read(path).map_err(|error| format!("Could not read the code tables: {error}"))?;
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
            stco: None,
            synced_at: None,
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
            stco: None,
            synced_at: None,
            mappings,
        });
    }

    tables.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.id.cmp(&right.id))
    });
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
        let mut table: ConversionTable = serde_json::from_slice(&bytes).map_err(|error| {
            format!(
                "{} is not a valid conversion table: {error}",
                path.display()
            )
        })?;
        table.scope = "project".into();
        if table.source_kind.trim().is_empty() {
            table.source_kind = "custom".into();
        }
        tables.push(table);
    }
    tables.sort_by(|left, right| {
        left.name
            .cmp(&right.name)
            .then_with(|| left.id.cmp(&right.id))
    });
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
            return Err(
                "The conversion CSV needs a source column and a target column.".to_string(),
            );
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
        let id = format!(
            "custom-{}-{}",
            slug(&name),
            &Uuid::new_v4().to_string()[..8]
        );
        let table = ConversionTable {
            id,
            name,
            domain: domain.filter(|value| !value.trim().is_empty()),
            scope: "project".into(),
            source_kind: "custom".into(),
            source_label: display_path(Path::new(&path)),
            target_length: target_length.filter(|value| *value > 0),
            note: "Project-scoped CSV import: first column source, second column target.".into(),
            stco: None,
            synced_at: None,
            mappings,
        };
        let bytes = serde_json::to_vec_pretty(&table)
            .map_err(|error| format!("Could not serialize the conversion table: {error}"))?;
        write_atomic(
            &folder
                .join("conversions")
                .join(format!("{}.json", table.id)),
            &bytes,
        )?;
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
        || !table_id.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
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

fn save_table(project: &Project, table: ConversionTable) -> Result<ConversionTable, String> {
    let name = table.name.trim().to_owned();
    if name.is_empty() {
        return Err("The conversion table needs a name.".into());
    }

    let is_project_table = table.scope == "project"
        && table.id.starts_with("custom-")
        && table.id.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        });

    let source_kind = if table.source_kind == "m3" || table.stco.is_some() {
        "m3"
    } else {
        "custom"
    };
    let stco = if source_kind == "m3" {
        let code = table
            .stco
            .clone()
            .or_else(|| table_stco(&table))
            .ok_or_else(|| "An M3 conversion table needs a CSYTAB code type (STCO).".to_string())?;
        let code = code.trim().to_uppercase();
        if !valid_stco(&code) {
            return Err("The CSYTAB code type (STCO) is invalid.".into());
        }
        Some(code)
    } else {
        None
    };

    let mut seen = HashMap::new();
    let mut mappings: Vec<ConversionMapping> = Vec::new();
    for (index, mapping) in table.mappings.into_iter().enumerate() {
        let from = mapping.from.trim().to_owned();
        let to = mapping.to.trim().to_owned();
        if from.is_empty() && to.is_empty() {
            continue;
        }
        if from.is_empty() {
            return Err(format!("Mapping row {} needs a source value.", index + 1));
        }
        if to.is_empty() {
            return Err(format!("Mapping row {} needs a target value.", index + 1));
        }
        let key = normalize_key(&from);
        if key.is_empty() {
            return Err(format!(
                "Mapping row {} has no usable source value.",
                index + 1
            ));
        }
        let entry = ConversionMapping {
            from,
            to,
            note: mapping.note.trim().to_owned(),
        };
        if let Some(position) = seen.get(&key).copied() {
            mappings[position] = entry;
        } else {
            seen.insert(key, mappings.len());
            mappings.push(entry);
        }
    }
    if mappings.is_empty() {
        return Err("The conversion table needs at least one mapping.".into());
    }

    let id = if is_project_table {
        table.id
    } else {
        format!(
            "custom-{}-{}",
            slug(&name),
            &Uuid::new_v4().to_string()[..8]
        )
    };
    let source_label = if is_project_table {
        let label = table.source_label.trim().to_owned();
        if label.is_empty() {
            stco.as_ref()
                .map(|code| format!("CRS175MI/LstGeneralCode · STCO={code}"))
                .unwrap_or_else(|| "Project conversion table".into())
        } else {
            label
        }
    } else {
        format!("Project copy of {}", table.source_label.trim())
    };
    let saved = ConversionTable {
        id: id.clone(),
        name,
        domain: table
            .domain
            .map(|domain| domain.trim().to_owned())
            .filter(|domain| !domain.is_empty()),
        scope: "project".into(),
        source_kind: source_kind.into(),
        source_label,
        target_length: table.target_length.filter(|value| *value > 0),
        note: table.note.trim().to_owned(),
        stco,
        synced_at: if source_kind == "m3" {
            table.synced_at.or_else(|| Some(now_secs()))
        } else {
            None
        },
        mappings,
    };
    let bytes = serde_json::to_vec_pretty(&saved)
        .map_err(|error| format!("Could not serialize the conversion table: {error}"))?;
    write_atomic(&conversions_dir(project).join(format!("{id}.json")), &bytes)?;
    Ok(saved)
}

#[derive(Debug, Clone, Serialize)]
pub struct M3CodeValue {
    pub key: String,
    pub name: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct M3CodePage {
    pub code_type: String,
    pub values: Vec<M3CodeValue>,
    pub fields: Vec<String>,
    pub has_more: bool,
    pub next_start: Option<String>,
}

async fn read_m3_codes(
    state: &crate::connection::ConnectionState,
    code_type: &str,
    start_after: Option<String>,
    page_size: u32,
) -> Result<M3CodePage, String> {
    let code_type = code_type.trim().to_uppercase();
    if !valid_stco(&code_type) {
        return Err("The CSYTAB code type (STCO) is invalid.".into());
    }
    let page_size = page_size.clamp(1, 500);
    let maxrecs = (page_size + 1).to_string();
    let start = start_after.unwrap_or_default();
    let config = crate::connection::loaded_config(state)?;
    let connection = crate::connection::loaded_connection(state)?;
    let company = connection
        .company
        .ok_or_else(|| "The ION connection has no company context.".to_owned())?;
    let mut query = vec![("STCO", code_type.as_str())];
    if !start.trim().is_empty() {
        query.push(("STKY", start.trim()));
    }
    let url = crate::connection::mi_url(
        &config,
        "CRS175MI",
        "LstGeneralCode",
        &[("CONO", &company), ("maxrecs", &maxrecs)],
        &query,
    )?;
    let value = crate::connection::ion_get_json(state, url).await?;
    let failed = value
        .get("nrOfFailedTransactions")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if failed > 0 || value.get("wasTerminated").and_then(Value::as_bool) == Some(true) {
        let detail = value
            .get("results")
            .and_then(Value::as_array)
            .and_then(|results| results.first())
            .and_then(|result| {
                ["error", "message", "errorMessage"]
                    .iter()
                    .find_map(|key| result.get(*key).and_then(Value::as_str))
            })
            .or_else(|| {
                ["error", "message", "errorMessage"]
                    .iter()
                    .find_map(|key| value.get(*key).and_then(Value::as_str))
            })
            .unwrap_or("no error detail");
        return Err(format!(
            "M3 returned a failed code list for {code_type}: {detail}. Check the CRS175MI read grant and company {company}."
        ));
    }
    let records = value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .and_then(|result| result.get("records"))
        .and_then(Value::as_array)
        .ok_or_else(|| format!("M3 returned no code records for {code_type}."))?;

    let mut values = Vec::new();
    for record in records {
        let Some(key) = ["STKY", "CTSTKY"]
            .iter()
            .find_map(|field| record.get(*field).and_then(Value::as_str))
            .filter(|key| !key.is_empty())
        else {
            continue;
        };
        let name = ["TX40", "CTTX40", "TX15", "CTTX15", "TX30", "CTTX30"]
            .iter()
            .filter_map(|field| record.get(*field).and_then(Value::as_str))
            .find(|value| !value.trim().is_empty())
            .unwrap_or("")
            .to_owned();
        values.push(M3CodeValue {
            key: key.to_owned(),
            name,
        });
    }
    let fields = records
        .first()
        .and_then(Value::as_object)
        .map(|record| record.keys().cloned().collect())
        .unwrap_or_default();
    let has_more = values.len() > page_size as usize;
    if has_more {
        values.truncate(page_size as usize);
    }
    let next_start = if has_more {
        values.last().map(|value| value.key.clone())
    } else {
        None
    };
    Ok(M3CodePage {
        code_type,
        values,
        fields,
        has_more,
        next_start,
    })
}

/// Read a CSYTAB code list through CRS175MI/LstGeneralCode. This is the
/// declared sync read: GET only, `STCO` selects the code type, and `STKY` is
/// the continuation key. No Add/Change transaction is ever used.
#[tauri::command]
pub async fn conversion_m3_preview(
    state: State<'_, crate::connection::ConnectionState>,
    code_type: String,
    start_after: Option<String>,
    page_size: Option<u32>,
) -> Result<M3CodePage, String> {
    read_m3_codes(&state, &code_type, start_after, page_size.unwrap_or(100)).await
}

fn merge_m3_table(
    existing: ConversionTable,
    code_type: &str,
    page: &M3CodePage,
) -> ConversionTable {
    let meta = stco_meta(code_type);
    let domain = meta
        .map(|(domain, _)| domain.to_owned())
        .or(existing.domain);
    let target_length = meta
        .and_then(|(_, length)| length)
        .or(existing.target_length);
    ConversionTable {
        id: existing.id,
        name: existing.name,
        domain,
        scope: "project".into(),
        source_kind: "m3".into(),
        source_label: format!("CRS175MI/LstGeneralCode · STCO={code_type}"),
        target_length,
        note: format!(
            "Rebuilt from CSYTAB {code_type} via CRS175MI/LstGeneralCode · {} values{}",
            page.values.len(),
            if page.has_more { " (first 500)" } else { "" }
        ),
        stco: Some(code_type.to_owned()),
        synced_at: Some(now_secs()),
        mappings: page
            .values
            .iter()
            .map(|value| ConversionMapping {
                from: value.key.clone(),
                to: value.key.clone(),
                note: value.name.clone(),
            })
            .collect(),
    }
}

fn ensure_rebuild_scope(
    state: &crate::connection::ConnectionState,
    project: &Project,
) -> Result<(), String> {
    let connection = crate::connection::loaded_connection(state)?;
    let binding = project.binding().ok_or_else(|| {
        "Bind the project to a tenant and company before rebuilding conversion tables.".to_string()
    })?;
    let host_matches = binding
        .host
        .trim_end_matches('/')
        .eq_ignore_ascii_case(connection.host.trim_end_matches('/'));
    if !host_matches || !binding.tenant.eq_ignore_ascii_case(&connection.tenant) {
        return Err(
            "The connected tenant does not match the project binding. Reconnect or rebind first."
                .into(),
        );
    }
    let company = project
        .company()
        .ok_or_else(|| "The project has no company binding.".to_string())?;
    let connected = connection
        .company
        .as_deref()
        .ok_or_else(|| "The ION connection has no company context.".to_string())?;
    if !company.eq_ignore_ascii_case(connected) {
        return Err(format!(
            "The connected company {connected} does not match the project company {company}."
        ));
    }
    Ok(())
}

fn is_m3_table(table: &ConversionTable) -> bool {
    table.source_kind == "m3" || table.stco.is_some() || table.id.starts_with("custom-m3-")
}

#[derive(Debug, Clone, Serialize)]
pub struct ConversionRebuildSummary {
    pub rebuilt: u32,
    pub skipped: u32,
    pub errors: Vec<String>,
}

/// Rebuild every M3-synced table in the open project. One failed code list is
/// reported without stopping the others.
#[tauri::command]
pub async fn conversion_rebuild_all_m3(
    project_state: State<'_, ProjectState>,
    state: State<'_, crate::connection::ConnectionState>,
) -> Result<ConversionRebuildSummary, String> {
    let tables = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        ensure_rebuild_scope(&state, project)?;
        project_tables(project)?
            .into_iter()
            .filter(is_m3_table)
            .collect::<Vec<_>>()
    };
    let mut summary = ConversionRebuildSummary {
        rebuilt: 0,
        skipped: 0,
        errors: Vec::new(),
    };
    for table in tables {
        let Some(code) = table_stco(&table) else {
            summary.skipped += 1;
            continue;
        };
        match read_m3_codes(&state, &code, None, 500).await {
            Ok(page) if !page.values.is_empty() => {
                let rebuilt = merge_m3_table(table, &code, &page);
                let saved = {
                    let guard = project_state
                        .0
                        .lock()
                        .unwrap_or_else(|error| error.into_inner());
                    let project = guard.as_ref().ok_or("No project is open.")?;
                    save_table(project, rebuilt)
                };
                match saved {
                    Ok(_) => summary.rebuilt += 1,
                    Err(error) => summary.errors.push(format!("{code}: {error}")),
                }
            }
            Ok(_) => summary
                .errors
                .push(format!("{code}: M3 returned no codes.")),
            Err(error) => summary.errors.push(format!("{code}: {error}")),
        }
    }
    Ok(summary)
}

#[tauri::command]
pub fn conversion_save(
    project_state: State<'_, ProjectState>,
    table: ConversionTable,
) -> Result<ConversionTable, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    save_table(project, table)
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
        assert!(
            tables
                .iter()
                .any(|table| table.id == "curated.reference.faci")
        );
        assert!(
            tables
                .iter()
                .any(|table| table.id == "curated.reference.whlo")
        );
        assert!(
            !tables
                .iter()
                .any(|table| table.id == "curated.reference.cscd")
        );
        assert!(
            !tables
                .iter()
                .any(|table| table.id == "curated.reference.cucd")
        );
        assert!(
            !tables
                .iter()
                .any(|table| table.id == "curated.reference.unms")
        );
    }

    fn temp_folder() -> PathBuf {
        std::env::temp_dir().join(format!("m3-conversions-{}", Uuid::new_v4()))
    }

    #[test]
    fn saving_a_curated_table_creates_a_project_copy() {
        let folder = temp_folder();
        let project = Project::create(&folder, "Conversions").expect("project");
        let curated = load_curated_from_file(&code_tables_path())
            .expect("curated")
            .into_iter()
            .find(|table| table.id == "curated.country")
            .expect("country");
        let saved = save_table(&project, curated).expect("save copy");
        assert!(saved.id.starts_with("custom-country-codes-"));
        assert_eq!(saved.scope, "project");
        assert!(saved.source_label.starts_with("Project copy of"));
        let loaded = project_tables(&project).expect("project tables");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].id, saved.id);
        fs::remove_dir_all(folder).expect("clean");
    }

    #[test]
    fn editing_a_project_table_updates_in_place_and_dedupes() {
        let folder = temp_folder();
        let project = Project::create(&folder, "Conversions").expect("project");
        let table = ConversionTable {
            id: "custom-test-1234".into(),
            name: "Test table".into(),
            domain: None,
            scope: "project".into(),
            source_kind: "custom".into(),
            source_label: "manual".into(),
            target_length: Some(3),
            note: String::new(),
            stco: None,
            synced_at: None,
            mappings: vec![
                ConversionMapping {
                    from: "A".into(),
                    to: "1".into(),
                    note: String::new(),
                },
                ConversionMapping {
                    from: "a".into(),
                    to: "2".into(),
                    note: String::new(),
                },
                ConversionMapping {
                    from: "B".into(),
                    to: "3".into(),
                    note: String::new(),
                },
            ],
        };
        let saved = save_table(&project, table).expect("save");
        assert_eq!(saved.id, "custom-test-1234");
        assert_eq!(saved.mappings.len(), 2);
        assert_eq!(saved.mappings[0].to, "2");

        let mut update = saved.clone();
        update.name = "Updated table".into();
        update.mappings = vec![ConversionMapping {
            from: "C".into(),
            to: "4".into(),
            note: "checked".into(),
        }];
        let updated = save_table(&project, update).expect("update");
        assert_eq!(updated.id, "custom-test-1234");
        let loaded = project_tables(&project).expect("project tables");
        assert_eq!(loaded.len(), 1);
        assert_eq!(loaded[0].name, "Updated table");
        assert_eq!(loaded[0].mappings.len(), 1);
        fs::remove_dir_all(folder).expect("clean");
    }

    #[test]
    fn m3_rebuild_keeps_identity_and_replaces_mappings() {
        let table = ConversionTable {
            id: "custom-m3-unit".into(),
            name: "M3 units".into(),
            domain: Some("uom".into()),
            scope: "project".into(),
            source_kind: "custom".into(),
            source_label: "manual".into(),
            target_length: Some(3),
            note: "old note".into(),
            stco: None,
            synced_at: None,
            mappings: vec![ConversionMapping {
                from: "OLD".into(),
                to: "OLD".into(),
                note: String::new(),
            }],
        };
        let page = M3CodePage {
            code_type: "UNIT".into(),
            values: vec![
                M3CodeValue {
                    key: "PCS".into(),
                    name: "Pieces".into(),
                },
                M3CodeValue {
                    key: "KG".into(),
                    name: "Kilograms".into(),
                },
            ],
            fields: Vec::new(),
            has_more: false,
            next_start: None,
        };
        let rebuilt = merge_m3_table(table, "UNIT", &page);
        assert_eq!(rebuilt.id, "custom-m3-unit");
        assert_eq!(rebuilt.name, "M3 units");
        assert_eq!(rebuilt.domain.as_deref(), Some("uom"));
        assert_eq!(rebuilt.source_kind, "m3");
        assert_eq!(rebuilt.stco.as_deref(), Some("UNIT"));
        assert_eq!(rebuilt.mappings.len(), 2);
        assert_eq!(rebuilt.mappings[0].to, "PCS");
        assert!(rebuilt.note.contains("Rebuilt from CSYTAB UNIT"));
        assert!(rebuilt.synced_at.unwrap_or_default() > 0);
    }

    #[test]
    fn legacy_m3_table_id_supplies_the_stco() {
        let table = ConversionTable {
            id: "custom-m3-tepy".into(),
            name: "M3 payment terms".into(),
            domain: Some("payment".into()),
            scope: "project".into(),
            source_kind: "custom".into(),
            source_label: "CRS175MI/LstGeneralCode · STCO=TEPY".into(),
            target_length: Some(3),
            note: String::new(),
            stco: None,
            synced_at: None,
            mappings: vec![ConversionMapping {
                from: "NET30".into(),
                to: "NET30".into(),
                note: String::new(),
            }],
        };
        assert_eq!(table_stco(&table).as_deref(), Some("TEPY"));
    }

    #[test]
    fn saving_an_m3_table_keeps_its_provenance() {
        let folder = temp_folder();
        let project = Project::create(&folder, "Conversions").expect("project");
        let table = ConversionTable {
            id: "custom-m3-unit".into(),
            name: "M3 units".into(),
            domain: Some("uom".into()),
            scope: "project".into(),
            source_kind: "m3".into(),
            source_label: "CRS175MI/LstGeneralCode · STCO=UNIT".into(),
            target_length: Some(3),
            note: String::new(),
            stco: Some("UNIT".into()),
            synced_at: Some(1),
            mappings: vec![ConversionMapping {
                from: "PCS".into(),
                to: "PCS".into(),
                note: "Pieces".into(),
            }],
        };
        let saved = save_table(&project, table).expect("save");
        assert_eq!(saved.source_kind, "m3");
        assert_eq!(saved.stco.as_deref(), Some("UNIT"));
        assert_eq!(saved.synced_at, Some(1));
        let loaded = project_tables(&project).expect("project tables");
        assert_eq!(loaded[0].source_kind, "m3");
        assert_eq!(loaded[0].stco.as_deref(), Some("UNIT"));
        fs::remove_dir_all(folder).expect("clean");
    }

    #[test]
    fn tables_hash_changes_when_a_target_changes() {
        let mut tables = load_curated_from_file(&code_tables_path()).expect("curated tables");
        let first = tables_hash(&tables);
        let country = tables
            .iter_mut()
            .find(|table| table.id == "curated.country")
            .expect("country table");
        country.mappings[0].to = "ZZ".into();
        assert_ne!(first, tables_hash(&tables));
    }
}
