use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};

use crate::metadata::{MetadataDrift, MetadataSnapshotRef};
use crate::project::{Project, ProjectState, TargetRun};
use crate::targets;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetField {
    pub name: String,
    #[serde(default)]
    pub desc: String,
    #[serde(default)]
    pub len: Option<u64>,
    #[serde(default, rename = "type")]
    pub type_name: String,
    #[serde(default)]
    pub required: bool,
    #[serde(default)]
    pub rule: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decimals: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub table: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length_in_table: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetCodeColumn {
    pub field: String,
    pub allowed: Vec<String>,
}

/// A declared parent/child relationship executed by the migration set.
///
/// The child row must reference a parent row whose `parent_keys` values equal
/// the child's `child_keys` values in the same positions. The key names can
/// differ (PDS001 `PRNO` is checked against MMS200 Basic `ITNO`).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TargetCrossCheck {
    pub parent: String,
    pub parent_keys: Vec<String>,
    pub child_keys: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetContract {
    pub id: String,
    pub label: String,
    pub entity: String,
    pub mi_program: String,
    pub transaction: String,
    pub order: u32,
    pub keys: Vec<String>,
    pub fields: Vec<TargetField>,
    pub defaults: BTreeMap<String, String>,
    pub code_columns: Vec<TargetCodeColumn>,
    #[serde(default)]
    pub cross_checks: Vec<TargetCrossCheck>,
    #[serde(default)]
    pub autonumber: bool,
    #[serde(default)]
    pub legacy_map: BTreeMap<String, String>,
    #[serde(default)]
    pub source_doc: String,
    #[serde(default)]
    pub metadata_source: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_snapshot_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_fetched_at: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_host: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_tenant: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_language: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub metadata_error: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub metadata_drift: Vec<MetadataDrift>,
}

#[derive(Debug, Clone, Serialize)]
pub struct TargetContractView {
    pub contract: TargetContract,
    pub snapshot: Option<MetadataSnapshotRef>,
    pub drift: Vec<MetadataDrift>,
    pub metadata_error: Option<String>,
}

impl TargetContract {
    pub fn field(&self, name: &str) -> Option<&TargetField> {
        self.fields.iter().find(|field| field.name == name)
    }

    pub fn has_field(&self, name: &str) -> bool {
        self.field(name).is_some()
    }
}

fn scalar_text(value: &Value) -> String {
    match value {
        Value::String(value) => value.clone(),
        Value::Number(value) => value.to_string(),
        Value::Bool(value) => value.to_string(),
        _ => String::new(),
    }
}

fn parse_contract(id: &str, data: &Value, tables: &Value) -> Result<TargetContract, String> {
    let fields = data
        .get("fields")
        .and_then(Value::as_array)
        .ok_or_else(|| format!("Target {id} has no fields array."))?;
    let fields = fields
        .iter()
        .map(|field| {
            let name = field
                .get("name")
                .and_then(Value::as_str)
                .ok_or_else(|| format!("Target {id} has a field without a name."))?
                .to_uppercase();
            Ok(TargetField {
                name,
                desc: field
                    .get("desc")
                    .and_then(Value::as_str)
                    .unwrap_or("")
                    .to_owned(),
                len: field.get("len").and_then(Value::as_u64),
                type_name: field
                    .get("type")
                    .and_then(Value::as_str)
                    .unwrap_or("string")
                    .to_owned(),
                required: field
                    .get("required")
                    .and_then(Value::as_bool)
                    .unwrap_or(false),
                rule: field.get("rule").and_then(Value::as_str).map(str::to_owned),
                decimals: field.get("decimals").and_then(Value::as_u64),
                table: field
                    .get("table")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
                length_in_table: field.get("length_in_table").and_then(Value::as_u64),
            })
        })
        .collect::<Result<Vec<_>, String>>()?;

    let defaults = data
        .get("defaults_key")
        .and_then(Value::as_str)
        .and_then(|key| tables.get(key))
        .and_then(Value::as_object)
        .map(|values| {
            values
                .iter()
                .map(|(key, value)| (key.to_uppercase(), scalar_text(value)))
                .collect()
        })
        .unwrap_or_default();

    let mut code_columns = Vec::new();
    if let Some(declared) = data.get("code_tables").and_then(Value::as_array) {
        for table in declared.iter().filter_map(Value::as_str) {
            if let Some(allowed) = tables.get(table).and_then(Value::as_array) {
                code_columns.push(TargetCodeColumn {
                    field: table.to_uppercase(),
                    allowed: allowed
                        .iter()
                        .map(scalar_text)
                        .filter(|value| !value.is_empty())
                        .collect(),
                });
            }
        }
    }

    let keys = data
        .get("keys")
        .and_then(Value::as_array)
        .map(|keys| {
            keys.iter()
                .filter_map(Value::as_str)
                .map(str::to_uppercase)
                .collect()
        })
        .unwrap_or_default();
    let legacy_map = data
        .get("legacy_map")
        .and_then(Value::as_object)
        .map(|values| {
            values
                .iter()
                .map(|(key, value)| (key.clone(), scalar_text(value)))
                .collect()
        })
        .unwrap_or_default();

    let mut cross_checks = Vec::new();
    if let Some(declared) = data.get("cross_checks").and_then(Value::as_array) {
        for check in declared {
            let parent = check
                .get("parent")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|parent| !parent.is_empty())
                .ok_or_else(|| format!("Target {id} has a cross-check without a parent."))?;
            let parent = parent
                .strip_suffix(".json")
                .or_else(|| parent.strip_suffix(".JSON"))
                .unwrap_or(parent)
                .to_owned();
            let keys = |name: &str| -> Vec<String> {
                check
                    .get(name)
                    .and_then(Value::as_array)
                    .map(|keys| {
                        keys.iter()
                            .filter_map(Value::as_str)
                            .map(str::trim)
                            .filter(|key| !key.is_empty())
                            .map(str::to_uppercase)
                            .collect()
                    })
                    .unwrap_or_default()
            };
            let parent_keys = keys("parent_keys");
            let child_keys = keys("child_keys");
            if parent_keys.is_empty() || parent_keys.len() != child_keys.len() {
                return Err(format!(
                    "Target {id} cross-check to {parent} must declare the same non-zero number of parent and child keys."
                ));
            }
            cross_checks.push(TargetCrossCheck {
                parent,
                parent_keys,
                child_keys,
            });
        }
    }

    Ok(TargetContract {
        id: id.to_owned(),
        label: targets::friendly_label(id),
        entity: data
            .get("entity")
            .and_then(Value::as_str)
            .unwrap_or(id)
            .to_owned(),
        mi_program: data
            .get("mi_program")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        transaction: data
            .get("transaction")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        order: data.get("order").and_then(Value::as_u64).unwrap_or(999) as u32,
        keys,
        fields,
        defaults,
        code_columns,
        cross_checks,
        autonumber: data
            .get("autonumber")
            .and_then(Value::as_bool)
            .unwrap_or(false),
        legacy_map,
        source_doc: data
            .get("source_doc")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned(),
        metadata_source: "template".into(),
        metadata_snapshot_id: None,
        metadata_fetched_at: None,
        metadata_host: None,
        metadata_tenant: None,
        metadata_language: None,
        metadata_error: None,
        metadata_drift: Vec::new(),
    })
}

pub(crate) fn load_contract_from_dir(
    directory: &Path,
    target_id: &str,
) -> Result<TargetContract, String> {
    let path = directory.join(format!("{target_id}.json"));
    let bytes = fs::read(&path)
        .map_err(|error| format!("Could not read target {}: {error}", path.display()))?;
    let data: Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
    let tables_path = directory.join("code_tables.json");
    let tables: Value = serde_json::from_slice(
        &fs::read(&tables_path)
            .map_err(|error| format!("Could not read the code tables: {error}"))?,
    )
    .map_err(|error| format!("The code tables are invalid: {error}"))?;
    parse_contract(target_id, &data, &tables)
}

pub(crate) fn load_contract(app: &AppHandle, target_id: &str) -> Result<TargetContract, String> {
    load_contract_from_dir(&targets::targets_dir(app)?, target_id)
}

pub(crate) fn contract_hash(contract: &TargetContract) -> String {
    let bytes = serde_json::to_vec(contract).unwrap_or_default();
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

/// Resolve the contract for a target run, using the project's cached MI input
/// snapshot when one exists. A corrupt or mismatched cache falls back to the
/// curated template and records the error for the UI.
pub(crate) fn contract_for(
    app: &AppHandle,
    project: &Project,
    run: &TargetRun,
) -> Result<TargetContract, String> {
    let mut contract = load_contract(app, &run.target_id)?;
    let program = contract.mi_program.clone();
    let transaction = contract.transaction.clone();
    if let Err(error) = crate::metadata::apply_live_metadata(
        app,
        project,
        &program,
        &transaction,
        run.division.as_deref(),
        &mut contract,
    ) {
        contract.metadata_source = "template".into();
        contract.metadata_snapshot_id = None;
        contract.metadata_error = Some(error);
    }
    Ok(contract)
}

fn contract_for_target(
    app: &AppHandle,
    project: &Project,
    target_id: &str,
    run: Option<&TargetRun>,
) -> Result<TargetContractView, String> {
    let mut contract = load_contract(app, target_id)?;
    let program = contract.mi_program.clone();
    let transaction = contract.transaction.clone();
    let division = run.and_then(|run| run.division.as_deref());
    let (snapshot, metadata_error) = match crate::metadata::apply_live_metadata(
        app,
        project,
        &program,
        &transaction,
        division,
        &mut contract,
    ) {
        Ok(snapshot) => (snapshot, None),
        Err(error) => {
            contract.metadata_source = "template".into();
            contract.metadata_snapshot_id = None;
            contract.metadata_error = Some(error.clone());
            (None, Some(error))
        }
    };
    Ok(TargetContractView {
        drift: contract.metadata_drift.clone(),
        contract,
        snapshot,
        metadata_error,
    })
}

#[tauri::command]
pub fn target_contract(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    target_id: String,
    target_run_id: Option<String>,
) -> Result<TargetContractView, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let Some(project) = guard.as_ref() else {
        return Ok(TargetContractView {
            contract: load_contract(&app, &target_id)?,
            snapshot: None,
            drift: Vec::new(),
            metadata_error: None,
        });
    };
    let run = match target_run_id {
        Some(run_id) => Some(project.target_run(&run_id)?),
        None => project.runs().iter().find(|run| run.target_id == target_id),
    };
    contract_for_target(&app, project, &target_id, run)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn catalogue_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../templates")
    }

    #[test]
    fn loads_the_customer_contract_and_defaults() {
        let contract = load_contract_from_dir(&catalogue_dir(), "CRS610").expect("contract");
        assert_eq!(contract.entity, "Customer");
        assert_eq!(contract.mi_program, "CRS610MI");
        assert!(contract.autonumber);
        assert!(contract.has_field("CUNM"));
        assert!(contract.has_field("YREF"));
        assert_eq!(contract.field("CUNM").and_then(|field| field.len), Some(36));
        assert!(
            contract
                .code_columns
                .iter()
                .find(|table| table.field == "CSCD")
                .map(|table| table.allowed.contains(&"US".to_string()))
                .unwrap_or(false)
        );
        assert!(contract.defaults.is_empty());
    }

    #[test]
    fn country_codes_cover_the_iso_3166_alpha2_list() {
        for target in ["CRS610", "CRS610_Address", "CRS620_Address"] {
            let contract = load_contract_from_dir(&catalogue_dir(), target).expect("contract");
            let table = contract
                .code_columns
                .iter()
                .find(|table| table.field == "CSCD")
                .expect("CSCD code table");
            assert_eq!(table.allowed.len(), 249, "{target}");
            for code in ["FR", "CA", "AU", "US", "GB"] {
                assert!(
                    table.allowed.iter().any(|allowed| allowed.as_str() == code),
                    "{target} is missing {code}"
                );
            }
            assert!(!table.allowed.iter().any(|allowed| allowed == "USA"));
        }
    }

    #[test]
    fn item_defaults_do_not_leak_to_other_targets() {
        let basic = load_contract_from_dir(&catalogue_dir(), "MMS200_Basic").expect("basic");
        let warehouse = load_contract_from_dir(&catalogue_dir(), "MMS200_Whs").expect("warehouse");
        let customer = load_contract_from_dir(&catalogue_dir(), "CRS610").expect("customer");
        assert_eq!(basic.defaults.get("STAT").map(String::as_str), Some("20"));
        assert_eq!(basic.defaults.get("RESP").map(String::as_str), Some("MIG"));
        assert_eq!(
            warehouse.defaults.get("ORTY").map(String::as_str),
            Some("P01")
        );
        assert!(customer.defaults.is_empty());
    }

    #[test]
    fn loads_declared_cross_checks_with_normalized_parent_ids() {
        let facility = load_contract_from_dir(&catalogue_dir(), "MMS200_Fac").expect("facility");
        assert_eq!(facility.cross_checks.len(), 1);
        assert_eq!(facility.cross_checks[0].parent, "MMS200_Basic");
        assert_eq!(facility.cross_checks[0].parent_keys, vec!["ITNO"]);
        assert_eq!(facility.cross_checks[0].child_keys, vec!["ITNO"]);

        let structure =
            load_contract_from_dir(&catalogue_dir(), "PDS001_Header").expect("structure");
        assert_eq!(structure.cross_checks[0].parent, "MMS200_Basic");
        assert_eq!(structure.cross_checks[0].parent_keys, vec!["ITNO"]);
        assert_eq!(structure.cross_checks[0].child_keys, vec!["PRNO"]);

        let warehouse = load_contract_from_dir(&catalogue_dir(), "MMS200_Whs").expect("warehouse");
        assert_eq!(
            warehouse.cross_checks[0].parent_keys,
            vec!["FACI".to_string(), "ITNO".to_string()]
        );
    }

    #[test]
    fn contract_hash_changes_with_the_contract() {
        let mut contract =
            load_contract_from_dir(&catalogue_dir(), "MMS200_Basic").expect("contract");
        let first = contract_hash(&contract);
        contract.fields[0].required = !contract.fields[0].required;
        assert_ne!(first, contract_hash(&contract));
    }
}
