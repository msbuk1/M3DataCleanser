use std::fs;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde_json::Value;
use tauri::AppHandle;
#[cfg(not(debug_assertions))]
use tauri::Manager;

#[derive(Debug, Clone, Serialize)]
pub struct TargetSummary {
    pub id: String,
    pub label: String,
    pub order: u32,
    pub entity: String,
    pub mi_program: String,
    pub transaction: String,
    pub field_count: usize,
    pub required_count: usize,
}

pub fn load_targets(app: &AppHandle) -> Result<Vec<TargetSummary>, String> {
    let directory = targets_dir(app)?;
    load_targets_from_dir(&directory)
}

pub(crate) fn targets_dir(app: &AppHandle) -> Result<PathBuf, String> {
    #[cfg(debug_assertions)]
    {
        let _ = app;
        Ok(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../templates"))
    }

    #[cfg(not(debug_assertions))]
    {
        let resources = app
            .path()
            .resource_dir()
            .map_err(|error| format!("Could not resolve the bundled target catalogue: {error}"))?;
        let direct = resources.join("templates");
        if direct.is_dir() {
            Ok(direct)
        } else {
            Ok(resources.join("_up_").join("templates"))
        }
    }
}

pub(crate) fn load_targets_from_dir(directory: &Path) -> Result<Vec<TargetSummary>, String> {
    let entries = fs::read_dir(directory)
        .map_err(|error| format!("Could not read the target catalogue: {error}"))?;
    let mut targets = Vec::new();

    for entry in entries {
        let path = entry
            .map_err(|error| format!("Could not read a target entry: {error}"))?
            .path();
        if path.extension().and_then(|extension| extension.to_str()) != Some("json") {
            continue;
        }
        if path.file_name().and_then(|name| name.to_str()) == Some("code_tables.json") {
            continue;
        }

        let id = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .ok_or_else(|| format!("Target file has no usable name: {}", path.display()))?
            .to_owned();
        let contents = fs::read_to_string(&path)
            .map_err(|error| format!("Could not read {}: {error}", path.display()))?;
        let value: Value = serde_json::from_str(&contents)
            .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;

        let entity = value
            .get("entity")
            .and_then(Value::as_str)
            .unwrap_or(&id)
            .to_owned();
        let mi_program = value
            .get("mi_program")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let transaction = value
            .get("transaction")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_owned();
        let order = value.get("order").and_then(Value::as_u64).unwrap_or(999) as u32;
        let label = value
            .get("label")
            .and_then(Value::as_str)
            .map(str::to_owned)
            .unwrap_or_else(|| friendly_label(&id));
        let fields = value.get("fields").and_then(Value::as_array);
        let field_count = fields
            .map(|fields| fields.len())
            .or_else(|| {
                value
                    .get("field_count")
                    .and_then(Value::as_u64)
                    .map(|count| count as usize)
            })
            .unwrap_or(0);
        let required_count = fields
            .map(|fields| {
                fields
                    .iter()
                    .filter(|field| {
                        field
                            .get("required")
                            .and_then(Value::as_bool)
                            .unwrap_or(false)
                    })
                    .count()
            })
            .unwrap_or(0);

        targets.push(TargetSummary {
            id: id.clone(),
            label,
            order,
            entity,
            mi_program,
            transaction,
            field_count,
            required_count,
        });
    }

    targets.sort_by(|left, right| {
        left.order
            .cmp(&right.order)
            .then_with(|| left.id.cmp(&right.id))
    });
    Ok(targets)
}

pub(crate) fn friendly_label(id: &str) -> String {
    match id {
        "MMS200_Basic" => "MMS200 · Item Basic".to_owned(),
        "MMS200_Fac" => "MMS200 · Item Facility".to_owned(),
        "MMS200_Whs" => "MMS200 · Item Warehouse".to_owned(),
        "CRS610" => "CRS610 · Customer".to_owned(),
        "CRS620" => "CRS620 · Supplier".to_owned(),
        "PDS001_Header" => "PDS001 · Product Structure".to_owned(),
        _ => id.to_owned(),
    }
}

#[tauri::command]
pub fn target_list(app: AppHandle) -> Result<Vec<TargetSummary>, String> {
    load_targets(&app)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn catalogue_dir() -> PathBuf {
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../templates")
    }

    #[test]
    fn loads_the_eight_targets_in_declared_order() {
        let targets = load_targets_from_dir(&catalogue_dir()).expect("load targets");
        assert_eq!(targets.len(), 8);
        let ids: Vec<&str> = targets.iter().map(|target| target.id.as_str()).collect();
        assert_eq!(
            ids,
            vec![
                "MMS200_Basic",
                "MMS200_Fac",
                "MMS200_Whs",
                "CRS610",
                "CRS620",
                "PDS001_Header",
                "CRS610_Address",
                "CRS620_Address"
            ]
        );
        assert_eq!(targets[0].label, "MMS200 · Item Basic");
        assert_eq!(targets[6].label, "CRS610 · Customer Address");
        assert_eq!(targets[6].mi_program, "CRS610MI");
        assert_eq!(targets[6].transaction, "AddAddress");
        assert_eq!(targets[7].label, "CRS620 · Supplier Address");
        assert_eq!(targets[7].transaction, "AddAddress");
        assert_eq!(targets[0].order, 1);
        assert_eq!(targets[0].mi_program, "MMS200MI");
        assert_eq!(targets[0].transaction, "AddItmBasic");
        assert!(targets.iter().all(|target| target.field_count > 0));
        assert!(targets.iter().all(|target| target.required_count > 0));
    }

    #[test]
    fn label_falls_back_to_the_target_id() {
        assert_eq!(friendly_label("CUSTOM_Target"), "CUSTOM_Target");
    }
}
