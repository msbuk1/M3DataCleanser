use std::collections::{BTreeMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::adapter::WorkerState;
use crate::contract::{self, TargetContract};
use crate::project::{Project, ProjectSnapshot, ProjectState, TargetRun};
use crate::source;
use crate::table_page;

const SCHEMA_VERSION: u32 = 1;
const MAPPING_DIR: &str = "mappings";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Mapping {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub notes: String,
    /// target field -> source column
    #[serde(default)]
    pub mappings: BTreeMap<String, String>,
    /// target field -> fixed value applied to every row
    #[serde(default)]
    pub static_values: BTreeMap<String, String>,
}

fn default_schema() -> u32 {
    SCHEMA_VERSION
}

impl Default for Mapping {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            version: 0,
            updated_at: 0,
            notes: String::new(),
            mappings: BTreeMap::new(),
            static_values: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct MappingSaveResult {
    pub project: ProjectSnapshot,
    pub mapping: Mapping,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn mapping_file(project: &Project, run_id: &str) -> PathBuf {
    project
        .folder()
        .join(MAPPING_DIR)
        .join(format!("{run_id}.json"))
}

pub(crate) fn remove_mapping(project: &Project, run_id: &str) -> Result<(), String> {
    let path = mapping_file(project, run_id);
    if path.is_file() {
        fs::remove_file(&path)
            .map_err(|error| format!("Could not remove the field mapping: {error}"))?;
    }
    Ok(())
}

pub(crate) fn read_mapping(project: &Project, run_id: &str) -> Result<Mapping, String> {
    let path = mapping_file(project, run_id);
    if !path.is_file() {
        return Ok(Mapping::default());
    }
    let bytes = fs::read(&path).map_err(|error| format!("Could not read the mapping: {error}"))?;
    let mapping: Mapping = serde_json::from_slice(&bytes)
        .map_err(|error| format!("The mapping is invalid: {error}"))?;
    Ok(mapping)
}

fn write_mapping(project: &Project, run_id: &str, mapping: &Mapping) -> Result<(), String> {
    let path = mapping_file(project, run_id);
    let parent = path
        .parent()
        .ok_or_else(|| "The mapping path has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the mapping folder: {error}"))?;
    let bytes = serde_json::to_vec_pretty(mapping)
        .map_err(|error| format!("Could not serialize the mapping: {error}"))?;
    let temporary = parent.join(format!(".{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the mapping: {error}"))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&temporary, &path).map_err(|error| format!("Could not finish the mapping: {error}"))
}

fn normalize(value: &str) -> String {
    value
        .chars()
        .filter(|character| character.is_ascii_alphanumeric())
        .collect::<String>()
        .to_uppercase()
}

fn alias_target(entity: &str, source: &str) -> Option<&'static str> {
    let key = normalize(source);
    let aliases: &[(&str, &str)] = match entity {
        "ItemBasic" | "ItemFacility" | "ItemWarehouse" | "ProductStructureHead" => &[
            ("ITEM", "ITNO"),
            ("ITEMNO", "ITNO"),
            ("ITEMNUMBER", "ITNO"),
            ("PRODUCT", "ITNO"),
            ("PRNO", "PRNO"),
            ("DESC", "ITDS"),
            ("DESCRIPTION", "ITDS"),
            ("ITEMDESCRIPTION", "ITDS"),
            ("NAME", "ITDS"),
            ("UOM", "UNMS"),
            ("UNIT", "UNMS"),
            ("FACILITY", "FACI"),
            ("SITE", "FACI"),
            ("WAREHOUSE", "WHLO"),
            ("COUNTRY", "CSCD"),
            ("CURRENCY", "CUCD"),
            ("STATUS", "STAT"),
            ("ITEMTYPE", "ITTY"),
            ("RESPONSIBLE", "RESP"),
        ],
        "Customer" => &[
            ("CUSTOMER", "CUNO"),
            ("CUSTNO", "CUNO"),
            ("CUSTOMERNO", "CUNO"),
            ("LEGACYCUNO", "CUNO"),
            ("NAME", "CUNM"),
            ("CUSTOMERNAME", "CUNM"),
            ("ADDRESS", "CUA1"),
            ("ADDRESS1", "CUA1"),
            ("POSTAL", "PONO"),
            ("POSTCODE", "PONO"),
            ("POSTALCODE", "PONO"),
            ("ZIP", "PONO"),
            ("ZIPCODE", "PONO"),
            ("PHONE", "PHNO"),
            ("TELEPHONE", "PHNO"),
            ("EMAIL", "MAIL"),
            ("MAIL", "MAIL"),
            ("COUNTRY", "CSCD"),
            ("YREF", "YREF"),
        ],
        "Supplier" => &[
            ("SUPPLIER", "SUNO"),
            ("VENDOR", "SUNO"),
            ("SUPPLIERNO", "SUNO"),
            ("NAME", "SUNM"),
            ("SUPPLIERNAME", "SUNM"),
            ("COUNTRY", "CSCD"),
            ("CURRENCY", "CUCD"),
            ("PAYTERM", "TEPY"),
            ("PAYMENTTERMS", "TEPY"),
            ("TERMS", "TEPY"),
            ("PHONE", "PHNO"),
            ("TELEPHONE", "PHNO"),
            ("EMAIL", "MAIL"),
            ("SUPPLIERTYPE", "SUTY"),
        ],
        _ => &[],
    };
    aliases
        .iter()
        .find(|(alias, _)| *alias == key)
        .map(|(_, target)| *target)
}

pub(crate) fn suggest(
    source_columns: &[String],
    contract: &TargetContract,
) -> BTreeMap<String, String> {
    let source_names: Vec<String> = source_columns
        .iter()
        .map(|column| column.trim().to_uppercase())
        .filter(|column| !column.is_empty() && column != "SRC_ROW")
        .collect();
    let fields: HashSet<String> = contract
        .fields
        .iter()
        .map(|field| field.name.clone())
        .collect();
    let field_norms: Vec<(String, String)> = contract
        .fields
        .iter()
        .map(|field| (normalize(&field.name), field.name.clone()))
        .collect();
    let mut out = BTreeMap::new();
    let mut used = HashSet::new();

    for source in &source_names {
        let normalized = normalize(source);
        let candidate = if matches!(source.as_str(), "CONO" | "DIVI") {
            None
        } else if fields.contains(source) {
            Some(source.clone())
        } else if let Some(alias) = alias_target(&contract.entity, source) {
            fields.contains(alias).then(|| alias.to_owned())
        } else {
            field_norms
                .iter()
                .find(|(field_norm, _)| {
                    !field_norm.is_empty()
                        && (field_norm == &normalized
                            || field_norm.contains(&normalized)
                            || normalized.contains(field_norm))
                })
                .map(|(_, field)| field.clone())
        };
        if let Some(field) = candidate {
            if used.insert(field.clone()) {
                out.insert(field, source.clone());
            }
        }
    }
    out
}

async fn source_columns_for_run(
    app: &AppHandle,
    workers: &WorkerState,
    run: &TargetRun,
) -> Result<Vec<String>, String> {
    let source = run
        .source
        .clone()
        .ok_or_else(|| "Add a source to this target first.".to_string())?;
    let path = source::ready_table(app, workers, &source).await?;
    let page = tauri::async_runtime::spawn_blocking(move || table_page::read_page(&path, 0, 1))
        .await
        .map_err(|error| format!("Could not read the source columns: {error}"))??;
    Ok(page
        .columns
        .into_iter()
        .map(|column| column.name)
        .filter(|column| column != "src_row")
        .collect())
}

#[tauri::command]
pub fn mapping_get(
    project_state: State<'_, ProjectState>,
    target_run_id: String,
) -> Result<Mapping, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    project.target_run(&target_run_id)?;
    read_mapping(project, &target_run_id)
}

#[tauri::command]
pub async fn mapping_suggest(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
) -> Result<Mapping, String> {
    let (run, contract) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let run = project.target_run(&target_run_id)?.clone();
        let contract = contract::contract_for(&app, project, &run)?;
        (run, contract)
    };
    let source_columns = source_columns_for_run(&app, &workers, &run).await?;
    Ok(Mapping {
        schema_version: SCHEMA_VERSION,
        version: 0,
        updated_at: now_secs(),
        notes: "Suggested mapping".into(),
        mappings: suggest(&source_columns, &contract),
        static_values: BTreeMap::new(),
    })
}

#[tauri::command]
pub async fn mapping_save(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
    mut mapping: Mapping,
) -> Result<MappingSaveResult, String> {
    let (run, contract) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let run = project.target_run(&target_run_id)?.clone();
        let contract = contract::contract_for(&app, project, &run)?;
        (run, contract)
    };
    let source_columns = source_columns_for_run(&app, &workers, &run).await?;
    let source_set: HashSet<String> = source_columns.into_iter().collect();

    mapping.mappings = mapping
        .mappings
        .into_iter()
        .map(|(field, source)| (field.trim().to_uppercase(), source.trim().to_uppercase()))
        .filter(|(field, source)| {
            !field.is_empty() && !source.is_empty() && !matches!(field.as_str(), "CONO" | "DIVI")
        })
        .collect();
    for (field, source) in &mapping.mappings {
        if !contract.has_field(field) {
            return Err(format!("Unknown target field: {field}"));
        }
        if !source_set.contains(source) {
            return Err(format!("Source column not found: {source}"));
        }
    }
    mapping.static_values = mapping
        .static_values
        .into_iter()
        .map(|(field, value)| (field.trim().to_uppercase(), value.trim().to_owned()))
        .filter(|(field, value)| {
            !field.is_empty() && !value.is_empty() && !matches!(field.as_str(), "CONO" | "DIVI")
        })
        .collect();
    for field in mapping.static_values.keys() {
        if !contract.has_field(field) {
            return Err(format!("Unknown target field: {field}"));
        }
        if mapping.mappings.contains_key(field) {
            return Err(format!(
                "Target field {field} cannot have both a source column and a static value."
            ));
        }
    }
    let existing = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        read_mapping(project, &target_run_id)?
    };
    let saved = Mapping {
        schema_version: SCHEMA_VERSION,
        version: existing.version.saturating_add(1).max(1),
        updated_at: now_secs(),
        notes: mapping.notes.trim().to_owned(),
        mappings: mapping.mappings,
        static_values: mapping.static_values,
    };
    let project = {
        let mut guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_mut().ok_or("No project is open.")?;
        write_mapping(project, &target_run_id, &saved)?;
        project.set_run_status(&target_run_id, "in-progress")?;
        project.save()?;
        project.snapshot()
    };
    Ok(MappingSaveResult {
        project,
        mapping: saved,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets;

    fn contract(target_id: &str) -> TargetContract {
        let directory = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../templates");
        contract::load_contract_from_dir(&directory, target_id).expect("contract")
    }

    fn project() -> (PathBuf, Project) {
        let folder = std::env::temp_dir().join(format!("m3-mapping-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        let mut project = Project::create(&folder, "Mapping test").expect("project");
        project
            .add_target(
                &targets::load_targets_from_dir(
                    &PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../templates"),
                )
                .expect("targets")[0],
            )
            .expect("target");
        (folder, project)
    }

    #[test]
    fn suggests_exact_aliases_and_ignores_unrelated_columns() {
        let suggestions = suggest(
            &[
                "ITNO".into(),
                "ITEM_DESCRIPTION".into(),
                "UOM".into(),
                "EMAIL".into(),
            ],
            &contract("MMS200_Basic"),
        );
        assert_eq!(suggestions.get("ITNO").map(String::as_str), Some("ITNO"));
        assert_eq!(
            suggestions.get("ITDS").map(String::as_str),
            Some("ITEM_DESCRIPTION")
        );
        assert_eq!(suggestions.get("UNMS").map(String::as_str), Some("UOM"));
        assert!(!suggestions.values().any(|value| value == "EMAIL"));
    }

    #[test]
    fn suggests_customer_fields_by_entity() {
        let suggestions = suggest(
            &[
                "CUSTOMER_NAME".into(),
                "ADDRESS".into(),
                "POSTAL_CODE".into(),
            ],
            &contract("CRS610"),
        );
        assert_eq!(
            suggestions.get("CUNM").map(String::as_str),
            Some("CUSTOMER_NAME")
        );
        assert_eq!(suggestions.get("CUA1").map(String::as_str), Some("ADDRESS"));
        assert_eq!(
            suggestions.get("PONO").map(String::as_str),
            Some("POSTAL_CODE")
        );
    }

    #[test]
    fn mapping_round_trip_and_path_are_project_scoped() {
        let (folder, project) = project();
        let run_id = project.snapshot().manifest.target_runs[0].id.clone();
        let mapping = Mapping {
            version: 1,
            mappings: BTreeMap::from([("ITNO".into(), "ITEM".into())]),
            static_values: BTreeMap::from([("CSCD".into(), "GB".into())]),
            ..Mapping::default()
        };
        write_mapping(&project, &run_id, &mapping).expect("write");
        let loaded = read_mapping(&project, &run_id).expect("read");
        assert_eq!(
            loaded.mappings.get("ITNO").map(String::as_str),
            Some("ITEM")
        );
        assert_eq!(
            loaded.static_values.get("CSCD").map(String::as_str),
            Some("GB")
        );
        let canonical = fs::canonicalize(&folder).expect("canonical");
        assert!(mapping_file(&project, &run_id).starts_with(canonical));
        fs::remove_dir_all(folder).expect("clean");
    }
}
