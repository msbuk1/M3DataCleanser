use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use tauri::AppHandle;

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
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetCodeColumn {
    pub field: String,
    pub allowed: Vec<String>,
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
    pub autonumber: bool,
    #[serde(default)]
    pub legacy_map: BTreeMap<String, String>,
    #[serde(default)]
    pub source_doc: String,
    #[serde(default)]
    pub metadata_source: String,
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
                rule: field
                    .get("rule")
                    .and_then(Value::as_str)
                    .map(str::to_owned),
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

#[tauri::command]
pub fn target_contract(app: AppHandle, target_id: String) -> Result<TargetContract, String> {
    load_contract(&app, &target_id)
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
        assert_eq!(
            contract
                .field("CUNM")
                .and_then(|field| field.len),
            Some(36)
        );
        assert!(contract
            .code_columns
            .iter()
            .find(|table| table.field == "CSCD")
            .map(|table| table.allowed.contains(&"US".to_string()))
            .unwrap_or(false));
        assert!(contract.defaults.is_empty());
    }

    #[test]
    fn item_defaults_do_not_leak_to_other_targets() {
        let basic = load_contract_from_dir(&catalogue_dir(), "MMS200_Basic").expect("basic");
        let warehouse = load_contract_from_dir(&catalogue_dir(), "MMS200_Whs").expect("warehouse");
        let customer = load_contract_from_dir(&catalogue_dir(), "CRS610").expect("customer");
        assert_eq!(basic.defaults.get("STAT").map(String::as_str), Some("20"));
        assert_eq!(basic.defaults.get("RESP").map(String::as_str), Some("MIG"));
        assert_eq!(warehouse.defaults.get("ORTY").map(String::as_str), Some("P01"));
        assert!(customer.defaults.is_empty());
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
