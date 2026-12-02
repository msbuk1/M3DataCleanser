use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::customer::CustomerIdentityPolicy;
use crate::targets::{self, TargetSummary};

pub(crate) const MANIFEST_FILE: &str = "project.json";
const EVIDENCE_DIR: &str = "evidence";
const SCHEMA_VERSION: u32 = 2;
const MIN_SCHEMA_VERSION: u32 = 1;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SourceRef {
    pub path: String,
    pub sha256: String,
    pub row_count: Option<u64>,
    #[serde(default)]
    pub raw_row_count: Option<u64>,
    #[serde(default)]
    pub column_count: Option<u64>,
    #[serde(default)]
    pub size_bytes: Option<u64>,
    #[serde(default)]
    pub modified_at: Option<u64>,
    #[serde(default)]
    pub source_type: Option<String>,
    #[serde(default)]
    pub encoding: Option<String>,
    #[serde(default)]
    pub delimiter: Option<String>,
    #[serde(default)]
    pub sheet: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TenantBinding {
    pub host: String,
    pub tenant: String,
    pub company: String,
    #[serde(default)]
    pub language: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BindingEvent {
    pub at: u64,
    pub action: String,
    pub previous: Option<TenantBinding>,
    pub next: TenantBinding,
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetRun {
    pub id: String,
    pub target_id: String,
    pub label: String,
    pub order: u32,
    pub division: Option<String>,
    pub status: String,
    pub source: Option<SourceRef>,
    pub created_at: u64,
    pub updated_at: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProjectManifest {
    pub schema_version: u32,
    pub project_id: String,
    pub name: String,
    pub created_at: u64,
    pub updated_at: u64,
    pub tenant: Option<TenantBinding>,
    /// Offline company selection when no tenant binding exists yet.
    #[serde(default)]
    pub company: Option<String>,
    #[serde(default)]
    pub customer_identity: Option<CustomerIdentityPolicy>,
    #[serde(default)]
    pub binding_history: Vec<BindingEvent>,
    pub target_runs: Vec<TargetRun>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ProjectSnapshot {
    pub folder: String,
    pub manifest_path: String,
    pub evidence_dir: String,
    pub manifest: ProjectManifest,
}

#[derive(Default)]
pub struct ProjectState(pub Mutex<Option<Project>>);

#[derive(Debug)]
pub struct Project {
    folder: PathBuf,
    manifest: ProjectManifest,
}

impl Project {
    pub fn create(folder: &Path, name: &str) -> Result<Self, String> {
        let name = name.trim();
        if name.is_empty() {
            return Err("Project name is required.".into());
        }

        fs::create_dir_all(folder)
            .map_err(|error| format!("Could not create the project folder: {error}"))?;
        let folder = fs::canonicalize(folder)
            .map_err(|error| format!("Could not resolve the project folder: {error}"))?;
        let manifest_path = folder.join(MANIFEST_FILE);
        if manifest_path.exists() {
            return Err("A project already exists in that folder.".into());
        }

        let now = now_secs();
        let project = Self {
            folder,
            manifest: ProjectManifest {
                schema_version: SCHEMA_VERSION,
                project_id: Uuid::new_v4().to_string(),
                name: name.to_owned(),
                created_at: now,
                updated_at: now,
                tenant: None,
                company: None,
                customer_identity: None,
                binding_history: Vec::new(),
                target_runs: Vec::new(),
            },
        };
        project.ensure_evidence_dir()?;
        project.write_manifest()?;
        Ok(project)
    }

    pub fn open(folder: &Path) -> Result<Self, String> {
        let folder = fs::canonicalize(folder)
            .map_err(|error| format!("Could not resolve the project folder: {error}"))?;
        let manifest_path = folder.join(MANIFEST_FILE);
        if !manifest_path.is_file() {
            return Err("No project.json was found in that folder.".into());
        }

        let bytes = fs::read(&manifest_path)
            .map_err(|error| format!("Could not read the project manifest: {error}"))?;
        let mut manifest: ProjectManifest = serde_json::from_slice(&bytes)
            .map_err(|error| format!("The project manifest is invalid: {error}"))?;
        if !(MIN_SCHEMA_VERSION..=SCHEMA_VERSION).contains(&manifest.schema_version) {
            return Err(format!(
                "Unsupported project schema version {}. Expected {} to {}.",
                manifest.schema_version, MIN_SCHEMA_VERSION, SCHEMA_VERSION
            ));
        }
        if manifest.schema_version < SCHEMA_VERSION {
            manifest.schema_version = SCHEMA_VERSION;
        }
        if let Some(binding) = &mut manifest.tenant {
            if binding.language.as_deref().unwrap_or("").trim().is_empty() {
                binding.language = Some("GB".into());
            }
            manifest.company = Some(binding.company.clone());
        }

        let project = Self { folder, manifest };
        project.ensure_evidence_dir()?;
        Ok(project)
    }

    pub fn save(&mut self) -> Result<(), String> {
        self.manifest.updated_at = now_secs();
        self.write_manifest()
    }

    pub fn add_target(&mut self, target: &TargetSummary) -> Result<(), String> {
        if self
            .manifest
            .target_runs
            .iter()
            .any(|run| run.target_id == target.id)
        {
            return Err(format!("{} is already in this project.", target.label));
        }

        let now = now_secs();
        self.manifest.target_runs.push(TargetRun {
            id: Uuid::new_v4().to_string(),
            target_id: target.id.clone(),
            label: target.label.clone(),
            order: target.order,
            division: None,
            status: "not-started".into(),
            source: None,
            created_at: now,
            updated_at: now,
        });
        self.manifest
            .target_runs
            .sort_by(|a, b| a.order.cmp(&b.order).then_with(|| a.label.cmp(&b.label)));
        self.manifest.updated_at = now;
        self.write_manifest()
    }

    pub fn remove_target(&mut self, run_id: &str) -> Result<TargetRun, String> {
        let index = self
            .manifest
            .target_runs
            .iter()
            .position(|run| run.id == run_id)
            .ok_or_else(|| "That target run is not part of the open project.".to_string())?;
        let run = self.manifest.target_runs.remove(index);
        self.manifest.updated_at = now_secs();
        self.write_manifest()?;
        Ok(run)
    }

    pub fn folder(&self) -> &Path {
        &self.folder
    }

    pub(crate) fn runs(&self) -> &[TargetRun] {
        &self.manifest.target_runs
    }

    pub fn linked_sources(&self) -> Vec<(String, SourceRef)> {
        self.manifest
            .target_runs
            .iter()
            .filter_map(|run| {
                run.source
                    .as_ref()
                    .map(|source| (run.id.clone(), source.clone()))
            })
            .collect()
    }

    pub fn target_run(&self, run_id: &str) -> Result<&TargetRun, String> {
        self.manifest
            .target_runs
            .iter()
            .find(|run| run.id == run_id)
            .ok_or_else(|| "That target run is not part of the open project.".to_string())
    }

    pub fn attach_source(&mut self, run_id: &str, source: SourceRef) -> Result<(), String> {
        let now = now_secs();
        let run = self
            .manifest
            .target_runs
            .iter_mut()
            .find(|run| run.id == run_id)
            .ok_or_else(|| "That target run is not part of the open project.".to_string())?;
        run.source = Some(source);
        run.status = "in-progress".into();
        run.updated_at = now;
        self.manifest.updated_at = now;
        self.write_manifest()
    }

    pub fn customer_identity(&self) -> Option<&CustomerIdentityPolicy> {
        self.manifest.customer_identity.as_ref()
    }

    pub fn set_customer_identity(
        &mut self,
        policy: Option<CustomerIdentityPolicy>,
    ) -> Result<(), String> {
        self.manifest.customer_identity = policy;
        self.manifest.updated_at = now_secs();
        self.write_manifest()
    }

    pub fn company(&self) -> Option<&str> {
        self.manifest.company.as_deref()
    }

    pub fn binding(&self) -> Option<&TenantBinding> {
        self.manifest.tenant.as_ref()
    }

    /// Bind the project to one ION host, tenant, and company.
    ///
    /// A different scope requires an explicit rebind. The caller is responsible
    /// for clearing validation and migration state when the scope changes.
    pub fn bind_tenant(
        &mut self,
        binding: TenantBinding,
        rebind: bool,
        note: &str,
    ) -> Result<bool, String> {
        let binding = TenantBinding {
            host: binding.host.trim().trim_end_matches('/').to_owned(),
            tenant: binding.tenant.trim().to_owned(),
            company: binding.company.trim().to_uppercase(),
            language: binding
                .language
                .map(|value| value.trim().to_uppercase())
                .filter(|value| !value.is_empty()),
        };
        if binding.host.is_empty() || binding.tenant.is_empty() || binding.company.is_empty() {
            return Err("Tenant binding requires a host, tenant, and company.".into());
        }
        if binding.company.chars().count() > 3 {
            return Err("Company codes must be at most 3 characters.".into());
        }
        let language = binding.language.clone().unwrap_or_else(|| "GB".into());
        if language.chars().count() > 3 {
            return Err("Language codes must be at most 3 characters.".into());
        }
        let binding = TenantBinding {
            language: Some(language),
            ..binding
        };

        let previous = self.manifest.tenant.clone();
        if let Some(previous) = &previous {
            let same_scope = previous.host.eq_ignore_ascii_case(&binding.host)
                && previous.tenant.eq_ignore_ascii_case(&binding.tenant)
                && previous.company.eq_ignore_ascii_case(&binding.company);
            if !same_scope && !rebind {
                return Err(format!(
                    "This project is bound to {}/{}/company {}. Confirm a rebind to switch scope.",
                    previous.host, previous.tenant, previous.company
                ));
            }
            let same_language = previous
                .language
                .as_deref()
                .unwrap_or("GB")
                .eq_ignore_ascii_case(binding.language.as_deref().unwrap_or("GB"));
            if same_scope && same_language {
                return Ok(false);
            }
        }

        let now = now_secs();
        let action = if previous.is_none() {
            "bind"
        } else if previous.as_ref().is_some_and(|previous| {
            previous.host.eq_ignore_ascii_case(&binding.host)
                && previous.tenant.eq_ignore_ascii_case(&binding.tenant)
                && previous.company.eq_ignore_ascii_case(&binding.company)
        }) {
            "language"
        } else {
            "rebind"
        };
        self.manifest.binding_history.push(BindingEvent {
            at: now,
            action: action.into(),
            previous,
            next: binding.clone(),
            note: note.trim().to_owned(),
        });
        self.manifest.tenant = Some(binding.clone());
        self.manifest.company = Some(binding.company);
        self.manifest.updated_at = now;
        self.write_manifest()?;
        Ok(true)
    }

    /// Set the offline company and per-run division. Returns `true` when either
    /// value changed, so callers can invalidate dependent validation.
    pub fn set_context(
        &mut self,
        run_id: &str,
        company: Option<String>,
        division: Option<String>,
    ) -> Result<bool, String> {
        let company = company.filter(|value| !value.trim().is_empty());
        let division = division.filter(|value| !value.trim().is_empty());
        if let Some(binding) = &self.manifest.tenant {
            if let Some(company) = &company {
                if !company.eq_ignore_ascii_case(&binding.company) {
                    return Err(format!(
                        "This project is bound to company {}. Rebind the project to change it.",
                        binding.company
                    ));
                }
            }
        }
        let bound_company = self
            .manifest
            .tenant
            .as_ref()
            .map(|binding| binding.company.clone());
        let company = company.or(bound_company);
        let changes_company = self.manifest.company != company;
        let changes_division = self
            .manifest
            .target_runs
            .iter()
            .find(|run| run.id == run_id)
            .is_some_and(|run| run.division != division);
        if !changes_company && !changes_division {
            return Ok(false);
        }

        let now = now_secs();
        self.manifest.company = company;
        let run = self
            .manifest
            .target_runs
            .iter_mut()
            .find(|run| run.id == run_id)
            .ok_or_else(|| "That target run is not part of the open project.".to_string())?;
        run.division = division;
        run.status = "in-progress".into();
        run.updated_at = now;
        self.manifest.updated_at = now;
        self.write_manifest()?;
        Ok(true)
    }

    pub fn clear_source(&mut self, run_id: &str) -> Result<(), String> {
        let now = now_secs();
        let run = self
            .manifest
            .target_runs
            .iter_mut()
            .find(|run| run.id == run_id)
            .ok_or_else(|| "That target run is not part of the open project.".to_string())?;
        run.source = None;
        run.status = "not-started".into();
        run.updated_at = now;
        self.manifest.updated_at = now;
        self.write_manifest()
    }

    pub fn set_run_status(&mut self, run_id: &str, status: &str) -> Result<bool, String> {
        let now = now_secs();
        let run = self
            .manifest
            .target_runs
            .iter_mut()
            .find(|run| run.id == run_id)
            .ok_or_else(|| "That target run is not part of the open project.".to_string())?;
        if run.status == status {
            return Ok(false);
        }
        run.status = status.into();
        run.updated_at = now;
        self.manifest.updated_at = now;
        Ok(true)
    }

    pub fn snapshot(&self) -> ProjectSnapshot {
        ProjectSnapshot {
            folder: display_path(&self.folder),
            manifest_path: display_path(&self.manifest_path()),
            evidence_dir: display_path(&self.evidence_dir()),
            manifest: self.manifest.clone(),
        }
    }

    fn manifest_path(&self) -> PathBuf {
        self.folder.join(MANIFEST_FILE)
    }

    pub(crate) fn evidence_dir(&self) -> PathBuf {
        self.folder.join(EVIDENCE_DIR)
    }

    fn ensure_evidence_dir(&self) -> Result<(), String> {
        fs::create_dir_all(self.evidence_dir())
            .map_err(|error| format!("Could not create the evidence folder: {error}"))
    }

    fn write_manifest(&self) -> Result<(), String> {
        let bytes = serde_json::to_vec_pretty(&self.manifest)
            .map_err(|error| format!("Could not serialize the project manifest: {error}"))?;
        let path = self.manifest_path();
        let temporary = self.folder.join(format!("{MANIFEST_FILE}.tmp"));
        fs::write(&temporary, bytes)
            .map_err(|error| format!("Could not write the project manifest: {error}"))?;
        if path.exists() {
            fs::remove_file(&path)
                .map_err(|error| format!("Could not replace the project manifest: {error}"))?;
        }
        fs::rename(&temporary, &path)
            .map_err(|error| format!("Could not finish the project manifest: {error}"))
    }
}

pub(crate) fn display_path(path: &Path) -> String {
    let text = path.to_string_lossy();
    if let Some(rest) = text.strip_prefix(r"\\?\UNC\") {
        return format!(r"\\{rest}");
    }
    text.strip_prefix(r"\\?\").unwrap_or(&text).to_owned()
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

#[tauri::command]
pub fn project_create(
    app: AppHandle,
    state: State<'_, ProjectState>,
    folder: String,
    name: String,
) -> Result<ProjectSnapshot, String> {
    let project = Project::create(Path::new(&folder), &name)?;
    let snapshot = project.snapshot();
    let _ = crate::settings::remember(&app, &project.folder, &project.manifest.name);
    *state.0.lock().unwrap_or_else(|error| error.into_inner()) = Some(project);
    Ok(snapshot)
}

#[tauri::command]
pub fn project_open(
    app: AppHandle,
    state: State<'_, ProjectState>,
    folder: String,
) -> Result<ProjectSnapshot, String> {
    let project = Project::open(Path::new(&folder))?;
    let snapshot = project.snapshot();
    let _ = crate::settings::remember(&app, &project.folder, &project.manifest.name);
    *state.0.lock().unwrap_or_else(|error| error.into_inner()) = Some(project);
    Ok(snapshot)
}

#[tauri::command]
pub fn project_save(state: State<'_, ProjectState>) -> Result<ProjectSnapshot, String> {
    let mut guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_mut().ok_or("No project is open.")?;
    project.save()?;
    Ok(project.snapshot())
}

#[tauri::command]
pub fn project_close(state: State<'_, ProjectState>) {
    *state.0.lock().unwrap_or_else(|error| error.into_inner()) = None;
}

#[tauri::command]
pub fn project_current(state: State<'_, ProjectState>) -> Option<ProjectSnapshot> {
    state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .as_ref()
        .map(Project::snapshot)
}

#[tauri::command]
pub fn project_set_context(
    state: State<'_, ProjectState>,
    target_run_id: String,
    company: Option<String>,
    division: Option<String>,
) -> Result<ProjectSnapshot, String> {
    let clean = |value: Option<String>| {
        value
            .map(|value| value.trim().to_uppercase())
            .filter(|value| !value.is_empty())
    };
    let company = clean(company);
    let division = clean(division);
    for value in [&company, &division].into_iter().flatten() {
        if value.chars().count() > 3 {
            return Err("Company and division codes must be at most 3 characters.".into());
        }
    }
    let mut guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_mut().ok_or("No project is open.")?;
    let effective_company = company
        .clone()
        .or_else(|| project.binding().map(|binding| binding.company.clone()));
    let company_changed = project.company() != effective_company.as_deref();
    let changed = project.set_context(&target_run_id, company, division)?;
    if changed {
        crate::validation::remove_validation(project, &target_run_id)?;
        if company_changed {
            crate::validation::remove_all(project)?;
        }
        crate::migration::remove_cache(project)?;
    }
    Ok(project.snapshot())
}

#[tauri::command]
pub fn project_bind_tenant(
    state: State<'_, ProjectState>,
    connection: State<'_, crate::connection::ConnectionState>,
    company: String,
    language: Option<String>,
    rebind: bool,
    note: Option<String>,
) -> Result<ProjectSnapshot, String> {
    let binding = connection.tenant_binding(&company, language.as_deref())?;
    let mut guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_mut().ok_or("No project is open.")?;
    let changed = project.bind_tenant(binding, rebind, note.as_deref().unwrap_or(""))?;
    if changed {
        crate::validation::remove_all(project)?;
        crate::migration::remove_cache(project)?;
    }
    Ok(project.snapshot())
}

#[tauri::command]
pub fn project_add_target(
    app: AppHandle,
    state: State<'_, ProjectState>,
    target_id: String,
) -> Result<ProjectSnapshot, String> {
    let catalogue = targets::load_targets(&app)?;
    let target = catalogue
        .iter()
        .find(|target| target.id == target_id)
        .ok_or_else(|| format!("Unknown target: {target_id}"))?;

    let mut guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_mut().ok_or("No project is open.")?;
    project.add_target(target)?;
    let _ = crate::settings::remember(&app, &project.folder, &project.manifest.name);
    Ok(project.snapshot())
}

#[tauri::command]
pub fn project_remove_target(
    state: State<'_, ProjectState>,
    target_run_id: String,
) -> Result<ProjectSnapshot, String> {
    let mut guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_mut().ok_or("No project is open.")?;
    project.target_run(&target_run_id)?;
    crate::plan::remove_plan(project, &target_run_id)?;
    crate::mapping::remove_mapping(project, &target_run_id)?;
    crate::validation::remove_validation(project, &target_run_id)?;
    crate::migration::remove_cache(project)?;
    project.remove_target(&target_run_id)?;
    Ok(project.snapshot())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn target() -> TargetSummary {
        TargetSummary {
            id: "MMS200_Basic".into(),
            label: "MMS200 · Item Basic".into(),
            order: 1,
            entity: "ItemBasic".into(),
            mi_program: "MMS200MI".into(),
            transaction: "AddItmBasic".into(),
            field_count: 106,
            required_count: 8,
        }
    }

    fn temp_folder() -> PathBuf {
        let folder = std::env::temp_dir().join(format!("m3-workbench-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp project folder");
        folder
    }

    #[test]
    fn project_round_trip_preserves_manifest_and_evidence() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Nordic rollout").expect("create project");
        project.add_target(&target()).expect("add target");
        project.save().expect("save project");
        let original = project.snapshot();
        drop(project);

        let reopened = Project::open(&folder).expect("open project");
        let snapshot = reopened.snapshot();
        assert_eq!(snapshot.manifest.name, "Nordic rollout");
        assert_eq!(snapshot.manifest.schema_version, SCHEMA_VERSION);
        assert_eq!(snapshot.manifest.target_runs.len(), 1);
        assert_eq!(snapshot.manifest.target_runs[0].target_id, "MMS200_Basic");
        assert_eq!(snapshot.manifest.target_runs[0].status, "not-started");
        assert!(Path::new(&snapshot.evidence_dir).is_dir());
        assert_eq!(original.manifest.project_id, snapshot.manifest.project_id);
        fs::remove_dir_all(folder).expect("clean temp project");
    }

    #[test]
    fn create_refuses_a_folder_with_an_existing_project() {
        let folder = temp_folder();
        Project::create(&folder, "One").expect("create first");
        let error = Project::create(&folder, "Two").expect_err("second create must fail");
        assert!(error.contains("already exists"));
        fs::remove_dir_all(folder).expect("clean temp project");
    }

    #[test]
    fn duplicate_target_is_rejected() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Duplicate guard").expect("create project");
        project.add_target(&target()).expect("first target");
        let error = project
            .add_target(&target())
            .expect_err("duplicate must fail");
        assert!(error.contains("already in this project"));
        fs::remove_dir_all(folder).expect("clean temp project");
    }

    #[test]
    fn removing_a_target_run_keeps_the_others() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Remove").expect("create project");
        project.add_target(&target()).expect("first target");
        let mut second = target();
        second.id = "CRS610".into();
        second.label = "CRS610 · Customer".into();
        second.order = 4;
        project.add_target(&second).expect("second target");
        let run_id = project.manifest.target_runs[0].id.clone();

        let removed = project.remove_target(&run_id).expect("remove target");
        assert_eq!(removed.id, run_id);
        assert_eq!(project.manifest.target_runs.len(), 1);
        assert_eq!(project.manifest.target_runs[0].target_id, "CRS610");

        let reopened = Project::open(&folder).expect("reopen project");
        assert_eq!(reopened.manifest.target_runs.len(), 1);
        fs::remove_dir_all(folder).expect("clean temp project");
    }

    #[test]
    fn binding_requires_an_explicit_rebind_and_records_history() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Binding").expect("create project");
        let first = TenantBinding {
            host: "https://ion.example".into(),
            tenant: "TENANT_A".into(),
            company: "001".into(),
            language: Some("GB".into()),
        };
        assert!(
            project
                .bind_tenant(first.clone(), false, "initial")
                .expect("bind")
        );
        assert_eq!(project.company(), Some("001"));
        assert_eq!(
            project
                .binding()
                .and_then(|binding| binding.language.as_deref()),
            Some("GB")
        );
        assert_eq!(project.manifest.binding_history.len(), 1);

        let error = project
            .bind_tenant(
                TenantBinding {
                    company: "002".into(),
                    ..first.clone()
                },
                false,
                "attempt",
            )
            .expect_err("scope change needs rebind");
        assert!(error.contains("Confirm a rebind"));

        let second = TenantBinding {
            host: "https://ion.example".into(),
            tenant: "TENANT_A".into(),
            company: "002".into(),
            language: Some("US".into()),
        };
        assert!(
            project
                .bind_tenant(second.clone(), true, "pilot company")
                .expect("rebind")
        );
        assert_eq!(project.company(), Some("002"));
        assert_eq!(project.manifest.binding_history.len(), 2);
        assert_eq!(project.manifest.binding_history[1].action, "rebind");
        assert_eq!(project.manifest.binding_history[1].note, "pilot company");

        let reopened = Project::open(&folder).expect("reopen");
        assert_eq!(
            reopened
                .binding()
                .and_then(|binding| binding.language.as_deref()),
            Some("US")
        );
        assert_eq!(reopened.manifest.binding_history.len(), 2);
        fs::remove_dir_all(folder).expect("clean temp project");
    }

    #[test]
    fn a_bound_project_rejects_a_different_company_without_rebind() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Bound context").expect("create project");
        project.add_target(&target()).expect("add target");
        let run_id = project.manifest.target_runs[0].id.clone();
        project
            .bind_tenant(
                TenantBinding {
                    host: "https://ion.example".into(),
                    tenant: "TENANT_A".into(),
                    company: "001".into(),
                    language: Some("GB".into()),
                },
                false,
                "bind",
            )
            .expect("bind");

        let error = project
            .set_context(&run_id, Some("002".into()), Some("001".into()))
            .expect_err("company change must fail");
        assert!(error.contains("Rebind the project"));

        assert!(
            !project
                .set_context(&run_id, Some("001".into()), None)
                .expect("same context")
        );
        assert!(
            project
                .set_context(&run_id, Some("001".into()), Some("002".into()))
                .expect("division change")
        );
        fs::remove_dir_all(folder).expect("clean temp project");
    }

    #[test]
    fn schema_v1_projects_open_and_receive_the_language_default() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Legacy project").expect("create project");
        project
            .bind_tenant(
                TenantBinding {
                    host: "https://ion.example".into(),
                    tenant: "TENANT_A".into(),
                    company: "001".into(),
                    language: Some("GB".into()),
                },
                false,
                "bind",
            )
            .expect("bind");
        project.save().expect("save");
        let manifest_path = folder.join(MANIFEST_FILE);
        let mut value: serde_json::Value =
            serde_json::from_slice(&fs::read(&manifest_path).expect("read")).expect("json");
        value["schema_version"] = serde_json::json!(1);
        value["tenant"]
            .as_object_mut()
            .expect("tenant")
            .remove("language");
        value
            .as_object_mut()
            .expect("manifest")
            .remove("binding_history");
        fs::write(
            &manifest_path,
            serde_json::to_vec_pretty(&value).expect("serialize"),
        )
        .expect("write v1");
        drop(project);

        let opened = Project::open(&folder).expect("open v1");
        assert_eq!(opened.manifest.schema_version, SCHEMA_VERSION);
        assert_eq!(opened.company(), Some("001"));
        assert_eq!(
            opened
                .binding()
                .and_then(|binding| binding.language.as_deref()),
            Some("GB")
        );
        fs::remove_dir_all(folder).expect("clean temp project");
    }

    #[test]
    fn context_is_project_company_and_per_run_division() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Context").expect("create project");
        project.add_target(&target()).expect("add target");
        let run_id = project.manifest.target_runs[0].id.clone();

        project
            .set_context(&run_id, Some("001".into()), Some("002".into()))
            .expect("context");

        assert_eq!(project.company(), Some("001"));
        assert_eq!(
            project.target_run(&run_id).unwrap().division.as_deref(),
            Some("002")
        );
        fs::remove_dir_all(folder).expect("clean temp project");
    }

    #[test]
    fn source_attachment_and_clear_update_the_run_status() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Source lifecycle").expect("create project");
        project.add_target(&target()).expect("add target");
        let run_id = project.manifest.target_runs[0].id.clone();

        project
            .attach_source(
                &run_id,
                SourceRef {
                    path: "C:\\data\\items.csv".into(),
                    sha256: "abc".into(),
                    row_count: Some(2),
                    raw_row_count: Some(2),
                    column_count: Some(3),
                    size_bytes: Some(20),
                    modified_at: Some(1),
                    source_type: Some("csv".into()),
                    encoding: None,
                    delimiter: None,
                    sheet: None,
                },
            )
            .expect("attach source");
        assert_eq!(project.target_run(&run_id).unwrap().status, "in-progress");
        assert!(project.target_run(&run_id).unwrap().source.is_some());

        project.clear_source(&run_id).expect("clear source");
        assert_eq!(project.target_run(&run_id).unwrap().status, "not-started");
        assert!(project.target_run(&run_id).unwrap().source.is_none());
        fs::remove_dir_all(folder).expect("clean temp project");
    }

    #[test]
    fn snapshot_paths_stay_inside_the_project_folder() {
        let folder = temp_folder();
        let project = Project::create(&folder, "Path safety").expect("create project");
        let snapshot = project.snapshot();
        let canonical = fs::canonicalize(&folder).expect("canonical folder");
        assert!(
            fs::canonicalize(&snapshot.manifest_path)
                .expect("canonical manifest")
                .starts_with(&canonical)
        );
        assert!(
            fs::canonicalize(&snapshot.evidence_dir)
                .expect("canonical evidence")
                .starts_with(&canonical)
        );
        fs::remove_dir_all(folder).expect("clean temp project");
    }
}
