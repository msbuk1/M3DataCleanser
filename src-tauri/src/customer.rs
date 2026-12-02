use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use tauri::State;
use uuid::Uuid;

use crate::project::{Project, ProjectSnapshot, ProjectState};

const SEQUENCE_FILE: &str = "customer-sequence.json";
const CUNO_WIDTH: usize = 10;

fn default_mode() -> String {
    "explicit".into()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CustomerIdentityPolicy {
    #[serde(default = "default_mode")]
    pub mode: String,
    #[serde(default)]
    pub legacy_column: Option<String>,
    #[serde(default)]
    pub sequence_start: Option<u64>,
    #[serde(default)]
    pub sequence_prefix: Option<String>,
}

impl Default for CustomerIdentityPolicy {
    fn default() -> Self {
        Self {
            mode: default_mode(),
            legacy_column: None,
            sequence_start: Some(1),
            sequence_prefix: None,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct CustomerSequenceState {
    #[serde(default = "default_next")]
    next: u64,
    #[serde(default)]
    assignments: BTreeMap<String, String>,
}

fn default_next() -> u64 {
    1
}

impl Default for CustomerSequenceState {
    fn default() -> Self {
        Self {
            next: 1,
            assignments: BTreeMap::new(),
        }
    }
}

fn sequence_path(project: &Project) -> PathBuf {
    project.folder().join(SEQUENCE_FILE)
}

fn read_sequence(project: &Project) -> Result<CustomerSequenceState, String> {
    let path = sequence_path(project);
    if !path.is_file() {
        return Ok(CustomerSequenceState::default());
    }
    let bytes = fs::read(&path)
        .map_err(|error| format!("Could not read the customer sequence: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|error| format!("The customer sequence is invalid: {error}"))
}

fn write_sequence(project: &Project, state: &CustomerSequenceState) -> Result<(), String> {
    let path = sequence_path(project);
    let bytes = serde_json::to_vec_pretty(state)
        .map_err(|error| format!("Could not serialize the customer sequence: {error}"))?;
    let temporary = project
        .folder()
        .join(format!(".{SEQUENCE_FILE}.{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the customer sequence: {error}"))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&temporary, &path)
        .map_err(|error| format!("Could not finish the customer sequence: {error}"))
}

pub fn validate_policy(policy: &CustomerIdentityPolicy) -> Result<CustomerIdentityPolicy, String> {
    let mode = policy.mode.trim().to_lowercase();
    if !matches!(mode.as_str(), "explicit" | "direct" | "sequence") {
        return Err("Customer identity mode must be explicit, direct, or sequence.".into());
    }
    let prefix = policy
        .sequence_prefix
        .as_deref()
        .unwrap_or("")
        .trim()
        .to_uppercase();
    if prefix.chars().count() >= CUNO_WIDTH {
        return Err(format!(
            "The customer sequence prefix must be shorter than {CUNO_WIDTH} characters."
        ));
    }
    let start = policy.sequence_start.unwrap_or(1).max(1);
    Ok(CustomerIdentityPolicy {
        mode,
        legacy_column: policy
            .legacy_column
            .as_deref()
            .map(|value| value.trim().to_uppercase())
            .filter(|value| !value.is_empty()),
        sequence_start: Some(start),
        sequence_prefix: if prefix.is_empty() {
            None
        } else {
            Some(prefix)
        },
    })
}

pub(crate) fn generate_cuno(
    project: &Project,
    policy: &CustomerIdentityPolicy,
    legacy_values: &[String],
) -> Result<Vec<String>, String> {
    match policy.mode.as_str() {
        "direct" => Ok(legacy_values
            .iter()
            .map(|value| value.chars().take(CUNO_WIDTH).collect())
            .collect()),
        "explicit" => Ok(Vec::new()),
        "sequence" => {
            let mut state = read_sequence(project)?;
            let prefix = policy.sequence_prefix.clone().unwrap_or_default();
            let width = CUNO_WIDTH.saturating_sub(prefix.chars().count());
            let mut next = state.next.max(policy.sequence_start.unwrap_or(1));
            let mut generated = Vec::with_capacity(legacy_values.len());
            for value in legacy_values {
                let key = value.trim().to_owned();
                if key.is_empty() {
                    generated.push(String::new());
                    continue;
                }
                let cuno = if let Some(existing) = state.assignments.get(&key) {
                    existing.clone()
                } else {
                    let candidate = format!("{prefix}{next:0width$}", width = width);
                    state.assignments.insert(key, candidate.clone());
                    next += 1;
                    candidate
                };
                generated.push(cuno);
            }
            state.next = next;
            write_sequence(project, &state)?;
            Ok(generated)
        }
        _ => Err("Unknown customer identity mode.".into()),
    }
}

#[tauri::command]
pub fn customer_policy_get(
    state: State<'_, ProjectState>,
) -> Result<Option<CustomerIdentityPolicy>, String> {
    let guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    Ok(project.customer_identity().cloned())
}

#[tauri::command]
pub fn customer_policy_save(
    state: State<'_, ProjectState>,
    policy: CustomerIdentityPolicy,
) -> Result<ProjectSnapshot, String> {
    let policy = validate_policy(&policy)?;
    let mut guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_mut().ok_or("No project is open.")?;
    project.set_customer_identity(Some(policy))?;
    Ok(project.snapshot())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets::TargetSummary;

    fn target() -> TargetSummary {
        TargetSummary {
            id: "CRS610".into(),
            label: "CRS610 · Customer".into(),
            order: 4,
            entity: "Customer".into(),
            mi_program: "CRS610MI".into(),
            transaction: "Add".into(),
            field_count: 42,
            required_count: 3,
        }
    }

    fn project() -> (PathBuf, Project) {
        let folder = std::env::temp_dir().join(format!("m3-customer-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        let mut project = Project::create(&folder, "Customer identity").expect("project");
        project.add_target(&target()).expect("target");
        (folder, project)
    }

    #[test]
    fn sequence_assignments_are_deterministic_and_retained() {
        let (folder, mut project) = project();
        let policy = validate_policy(&CustomerIdentityPolicy {
            mode: "sequence".into(),
            legacy_column: Some("CUSTNO".into()),
            sequence_start: Some(100),
            sequence_prefix: Some("C".into()),
        })
        .expect("policy");
        let first = generate_cuno(&project, &policy, &["A".into(), "B".into()]).expect("first");
        let second = generate_cuno(&project, &policy, &["B".into(), "A".into()]).expect("second");
        assert_eq!(first, vec!["C000000100", "C000000101"]);
        assert_eq!(second, vec!["C000000101", "C000000100"]);
        assert_eq!(
            generate_cuno(&project, &policy, &["A".into(), "C".into()]).expect("third"),
            vec!["C000000100", "C000000102"]
        );
        assert!(sequence_path(&project).is_file());
        project
            .set_customer_identity(Some(policy))
            .expect("save policy");
        fs::remove_dir_all(folder).expect("clean");
    }

    #[test]
    fn direct_mode_uses_the_legacy_number_and_explicit_generates_nothing() {
        let (folder, project) = project();
        let direct = CustomerIdentityPolicy {
            mode: "direct".into(),
            ..CustomerIdentityPolicy::default()
        };
        assert_eq!(
            generate_cuno(&project, &direct, &["LEGACY0001".into()]).expect("direct"),
            vec!["LEGACY0001"]
        );
        let explicit = CustomerIdentityPolicy::default();
        assert!(
            generate_cuno(&project, &explicit, &["LEGACY0001".into()])
                .expect("explicit")
                .is_empty()
        );
        fs::remove_dir_all(folder).expect("clean");
    }

    #[test]
    fn invalid_policies_are_rejected() {
        let error = validate_policy(&CustomerIdentityPolicy {
            mode: "nonsense".into(),
            ..CustomerIdentityPolicy::default()
        })
        .err()
        .expect("bad mode");
        assert!(error.contains("explicit"));

        let prefix_error = validate_policy(&CustomerIdentityPolicy {
            mode: "sequence".into(),
            sequence_prefix: Some("TOOLONGPREFIX".into()),
            ..CustomerIdentityPolicy::default()
        })
        .err()
        .expect("bad prefix");
        assert!(prefix_error.contains("prefix"));
    }
}
