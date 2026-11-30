//! EVS100 generation, approval, and evidence.
//!
//! Generation writes the validated target fields to a deterministic EVS100
//! CSV. Approval binds that exact file and its inputs into an evidence record.
//! The app never writes M3 business data; EVS100 performs the import.

use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use polars::prelude::*;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use serde_json::{json, Value};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::connection::ConnectionState;
use crate::contract::{self, TargetContract};
use crate::mapping::{self, Mapping};
use crate::plan::{self, CleansingPlan};
use crate::project::{
    Project, ProjectSnapshot, ProjectState, TargetRun, TenantBinding,
};
use crate::source;
use crate::validation::{self, ValidationSummary};

const SCHEMA_VERSION: u32 = 1;
pub(crate) const MAX_ROWS: u64 = 10_000;
pub(crate) const MAX_BYTES: u64 = 10 * 1024 * 1024;
const MAX_FILE_NAME_CHARS: usize = 50;
const GENERATION_FILE: &str = "generation.json";
const APPROVAL_FILE: &str = "approval.json";

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

fn file_sha256(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path)
        .map_err(|error| format!("Could not read the generated EVS100 file: {error}"))?;
    Ok(sha256_hex(&bytes))
}

fn is_safe_file_name(name: &str) -> bool {
    !name.is_empty() && name != "." && name != ".." && !name.contains(['/', '\\'])
}

fn csv_field(value: &str) -> String {
    if value.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", value.replace('"', "\"\""))
    } else {
        value.to_owned()
    }
}

fn generated_file_name(contract: &TargetContract) -> Result<String, String> {
    let slug: String = contract
        .id
        .chars()
        .map(|character| {
            if character.is_ascii_alphanumeric() || character == '-' {
                character
            } else {
                '-'
            }
        })
        .collect();
    let fixed = format!("-{}.{}.csv", contract.mi_program, contract.transaction);
    let max_prefix = MAX_FILE_NAME_CHARS.saturating_sub(fixed.chars().count());
    if max_prefix < 5 {
        return Err("The MI program and transaction leave no room for an EVS100 prefix.".into());
    }
    let mut prefix = format!("M3MW-{slug}");
    if prefix.chars().count() > max_prefix {
        prefix = prefix.chars().take(max_prefix).collect();
        prefix = prefix.trim_end_matches('-').to_owned();
    }
    if prefix.len() <= 5 {
        return Err("The target identifier cannot form an EVS100 prefix.".into());
    }
    Ok(format!("{prefix}{fixed}"))
}

fn cell_text(frame: &DataFrame, column: &str, row: usize) -> String {
    match frame
        .column(column)
        .ok()
        .and_then(|series| series.get(row).ok())
    {
        Some(AnyValue::String(value)) => value.to_string(),
        Some(AnyValue::Null) | None => String::new(),
        Some(other) => other.to_string(),
    }
}

struct CsvBuild {
    bytes: Vec<u8>,
    columns: Vec<String>,
    rows: u64,
}

fn build_csv(clean_path: &Path, contract: &TargetContract) -> Result<CsvBuild, String> {
    let file = File::open(clean_path)
        .map_err(|error| format!("Could not open the validated table: {error}"))?;
    let frame = ParquetReader::new(file)
        .finish()
        .map_err(|error| format!("Could not read the validated table: {error}"))?;
    let names: Vec<String> = frame
        .get_column_names()
        .iter()
        .map(|name| name.to_string())
        .collect();
    if names.first().map(String::as_str) != Some("src_row") {
        return Err("The validated table does not start with src_row.".into());
    }
    let columns: Vec<String> = names
        .into_iter()
        .filter(|name| name != "src_row")
        .collect();
    if columns.is_empty() {
        return Err("The validated table has no target fields to export.".into());
    }
    for column in &columns {
        if contract.field(column).is_none() {
            return Err(format!(
                "The validated table contains a field outside the target contract: {column}"
            ));
        }
    }

    let mut text = String::new();
    text.push_str(
        &columns
            .iter()
            .map(|column| csv_field(column))
            .collect::<Vec<_>>()
            .join(","),
    );
    text.push('\n');
    for row in 0..frame.height() {
        let mut values = Vec::with_capacity(columns.len());
        for column in &columns {
            let value = cell_text(&frame, column, row);
            if let Some(field) = contract.field(column) {
                if field.type_name == "date"
                    && !value.trim().is_empty()
                    && !validation::is_yyyymmdd(value.trim())
                {
                    return Err(format!(
                        "Row {row} field {column} must be yyyymmdd before EVS100 export."
                    ));
                }
            }
            values.push(csv_field(&value));
        }
        text.push_str(&values.join(","));
        text.push('\n');
    }
    let rows = frame.height() as u64;
    Ok(CsvBuild {
        bytes: text.into_bytes(),
        columns,
        rows,
    })
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The evidence path has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the evidence folder: {error}"))?;
    let temporary = parent.join(format!(".{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the evidence file: {error}"))?;
    if path.exists() {
        fs::remove_file(path)
            .map_err(|error| format!("Could not replace the evidence file: {error}"))?;
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish the evidence file: {error}"))
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("Could not serialize the evidence record: {error}"))?;
    write_atomic(path, &bytes)
}

fn read_json_optional<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(path)
        .map_err(|error| format!("Could not read the evidence record: {error}"))?;
    let value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("The evidence record is invalid: {error}"))?;
    Ok(Some(value))
}

fn evidence_dir(project: &Project, run_id: &str) -> PathBuf {
    project.evidence_dir().join(run_id)
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GenerationRecord {
    pub schema_version: u32,
    pub target_run_id: String,
    pub target_id: String,
    pub label: String,
    pub file_name: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub rows: u64,
    pub columns: Vec<String>,
    pub generated_at: u64,
    pub source_sha256: String,
    pub plan_version: u32,
    pub mapping_version: u32,
    pub contract_hash: String,
    pub metadata_source: String,
    pub metadata_snapshot_id: Option<String>,
    pub metadata_fetched_at: Option<u64>,
    pub company: Option<String>,
    pub division: Option<String>,
    pub validation_report_sha256: String,
    pub approval_eligible: bool,
    pub blockers: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ApprovalRecord {
    pub schema_version: u32,
    pub target_run_id: String,
    pub target_id: String,
    pub label: String,
    pub approver: String,
    pub authenticated_as: Option<String>,
    pub approved_at: u64,
    pub note: String,
    pub host: String,
    pub tenant: String,
    pub company: String,
    pub division: Option<String>,
    pub source_sha256: String,
    pub plan_version: u32,
    pub mapping_version: u32,
    pub contract_hash: String,
    pub metadata_source: String,
    pub metadata_snapshot_id: String,
    pub metadata_fetched_at: Option<u64>,
    pub validation_report_sha256: String,
    pub validation_validated_at: u64,
    pub validation_errors: u64,
    pub validation_warnings: u64,
    pub file_name: String,
    pub file_sha256: String,
    pub file_size_bytes: u64,
    pub file_rows: u64,
    pub execution_identity: Option<String>,
    pub trigger_mode: String,
}

#[derive(Debug, Serialize)]
pub struct ApprovalStatus {
    pub target_run_id: String,
    pub target_id: String,
    pub label: String,
    pub status: String,
    pub can_generate: bool,
    pub can_approve: bool,
    pub generation_blockers: Vec<String>,
    pub approval_blockers: Vec<String>,
    pub authenticated_as: Option<String>,
    pub validation: Option<ValidationSummary>,
    pub generation: Option<GenerationRecord>,
    pub approval: Option<ApprovalRecord>,
    pub evidence_dir: String,
    pub file_path: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct GenerationResult {
    pub project: ProjectSnapshot,
    pub status: ApprovalStatus,
}

#[derive(Debug, Serialize)]
pub struct ApprovalResult {
    pub project: ProjectSnapshot,
    pub status: ApprovalStatus,
}

#[derive(Debug, Serialize)]
pub struct EvidenceExportResult {
    pub files: Vec<String>,
}

struct GateInput {
    run: TargetRun,
    contract: TargetContract,
    plan: CleansingPlan,
    mapping: Mapping,
    summary: Option<ValidationSummary>,
    validation_stale: bool,
    validation_report_sha256: Option<String>,
    source_state: Option<String>,
    generation: Option<GenerationRecord>,
    approval: Option<ApprovalRecord>,
    company: Option<String>,
    binding: Option<TenantBinding>,
    file_sha256: Option<String>,
    file_size: Option<u64>,
}

#[derive(Debug, Clone)]
struct Gate {
    can_generate: bool,
    can_approve: bool,
    approval_ready: bool,
    status: String,
    generation_blockers: Vec<String>,
    approval_blockers: Vec<String>,
    base_approval_blockers: Vec<String>,
    approval_current: bool,
}

fn generation_matches(input: &GateInput, record: &GenerationRecord) -> bool {
    let Some(summary) = input.summary.as_ref() else {
        return false;
    };
    record.target_id == input.contract.id
        && record.source_sha256 == summary.source_sha256
        && record.plan_version == input.plan.version
        && record.mapping_version == input.mapping.version
        && record.contract_hash == contract::contract_hash(&input.contract)
        && record.metadata_source == summary.metadata_source
        && record.metadata_snapshot_id == summary.metadata_snapshot_id
        && record.metadata_fetched_at == summary.metadata_fetched_at
        && record.company == input.company
        && record.division == input.run.division
        && input.validation_report_sha256.as_deref()
            == Some(record.validation_report_sha256.as_str())
        && input.file_sha256.as_deref() == Some(record.sha256.as_str())
        && input.file_size == Some(record.size_bytes)
}

fn approval_matches(input: &GateInput, record: &ApprovalRecord) -> bool {
    let Some(summary) = input.summary.as_ref() else {
        return false;
    };
    let Some(generation) = input.generation.as_ref() else {
        return false;
    };
    record.target_id == input.contract.id
        && record.source_sha256 == summary.source_sha256
        && record.plan_version == input.plan.version
        && record.mapping_version == input.mapping.version
        && record.contract_hash == contract::contract_hash(&input.contract)
        && record.metadata_source == summary.metadata_source
        && Some(record.metadata_snapshot_id.as_str()) == summary.metadata_snapshot_id.as_deref()
        && record.metadata_fetched_at == summary.metadata_fetched_at
        && record.company == input.company.clone().unwrap_or_default()
        && record.division == input.run.division
        && record.validation_report_sha256
            == input
                .validation_report_sha256
                .clone()
                .unwrap_or_default()
        && record.validation_validated_at == summary.validated_at
        && record.validation_errors == summary.errors
        && record.validation_warnings == summary.warnings
        && record.file_name == generation.file_name
        && record.file_sha256 == generation.sha256
        && record.file_size_bytes == generation.size_bytes
        && record.file_rows == generation.rows
}

fn evaluate_gate(input: &GateInput) -> Gate {
    let summary = input.summary.as_ref();
    let mut generation_blockers = Vec::new();
    if summary.is_none() {
        generation_blockers.push("Validate the target before generating.".into());
    }
    if input.validation_stale {
        generation_blockers.push("The validation result is stale. Validate again.".into());
    }
    if summary.is_some_and(|summary| summary.blocking || summary.errors > 0) {
        generation_blockers.push("Resolve blocking validation errors before generating.".into());
    }
    if input.run.source.is_none() {
        generation_blockers.push("Link a source file before generating.".into());
    } else if input.source_state.as_deref() != Some("ok") {
        generation_blockers.push(
            "The source file changed or is missing. Relink and validate again.".into(),
        );
    }

    let mut base_approval_blockers = Vec::new();
    if let Some(summary) = summary {
        if summary.metadata_source != "mi" {
            base_approval_blockers
                .push("Live MI metadata snapshot required for approval.".into());
        }
        if summary.metadata_snapshot_id.is_none() {
            base_approval_blockers
                .push("Validation did not use a live MI metadata snapshot.".into());
        }
        if summary.metadata_error.is_some() {
            base_approval_blockers.push(
                "The metadata snapshot has an error. Refresh metadata and validate again.".into(),
            );
        }
        if let Some(company) = &input.company {
            if summary.company.as_deref() != Some(company.as_str()) {
                base_approval_blockers.push(format!(
                    "The validation company {} does not match the project company {company}.",
                    summary.company.as_deref().unwrap_or("(none)")
                ));
            }
        }
        if summary.division != input.run.division {
            base_approval_blockers.push(format!(
                "The validation division {} does not match the run division {}.",
                summary.division.as_deref().unwrap_or("(none)"),
                input.run.division.as_deref().unwrap_or("(none)")
            ));
        }
    }
    if input.binding.is_none() {
        base_approval_blockers
            .push("Bind the project to a tenant and company before approval.".into());
    }
    if let (Some(binding), Some(company)) = (&input.binding, &input.company) {
        if !binding.company.eq_ignore_ascii_case(company) {
            base_approval_blockers.push(format!(
                "The project binding company {} does not match the project company {company}.",
                binding.company
            ));
        }
    }

    let generation_current = input
        .generation
        .as_ref()
        .is_some_and(|record| generation_matches(input, record));
    let approval_current = input.approval.as_ref().is_some_and(|record| {
        input.validation_stale == false
            && generation_blockers.is_empty()
            && base_approval_blockers.is_empty()
            && approval_matches(input, record)
    });

    let mut approval_blockers = generation_blockers.clone();
    approval_blockers.extend(base_approval_blockers.clone());
    if input.generation.is_none() {
        approval_blockers.push("Generate the EVS100 CSV first.".into());
    } else if !generation_current {
        approval_blockers.push("The generated file is stale. Generate again.".into());
    }
    if input.approval.is_some() && !approval_current {
        approval_blockers.push("The approval is stale. Generate and approve again.".into());
    }

    let can_generate = generation_blockers.is_empty();
    let approval_ready = base_approval_blockers.is_empty();
    let can_approve = can_generate && approval_ready && generation_current;
    let status = if summary.is_none() {
        "not-validated"
    } else if input.validation_stale {
        "stale"
    } else if !generation_blockers.is_empty() {
        "blocked"
    } else if input.approval.is_some() && !approval_current {
        "stale"
    } else if approval_current {
        "approved"
    } else if generation_current {
        if can_approve {
            "generated"
        } else {
            "review-only"
        }
    } else if input.generation.is_some() {
        "stale"
    } else {
        "ready"
    };

    Gate {
        can_generate,
        can_approve,
        approval_ready,
        status: status.into(),
        generation_blockers,
        approval_blockers,
        base_approval_blockers,
        approval_current,
    }
}

fn load_gate_input(
    app: &AppHandle,
    project: &Project,
    run_id: &str,
) -> Result<GateInput, String> {
    let run = project.target_run(run_id)?.clone();
    let contract = contract::contract_for(app, project, &run)?;
    let plan = plan::read_plan(project, run_id)?;
    let mapping = mapping::read_mapping(project, run_id)?;
    let snapshot = validation::snapshot_for(app, project, &run)?;
    let summary = snapshot.summary;
    let validation_stale = snapshot.stale;
    let validation_report_sha256 = if summary.is_some() {
        Some(validation::report_sha256(project, run_id)?)
    } else {
        None
    };
    let source_state = run
        .source
        .as_ref()
        .map(|source| source::check_source_status(&run.id, source).state);
    let evidence = evidence_dir(project, run_id);
    let generation: Option<GenerationRecord> =
        read_json_optional(&evidence.join(GENERATION_FILE))?;
    let approval: Option<ApprovalRecord> = read_json_optional(&evidence.join(APPROVAL_FILE))?;
    let (file_sha256, file_size) = if let Some(generation) = &generation {
        if is_safe_file_name(&generation.file_name) {
            let path = evidence.join(&generation.file_name);
            (
                file_sha256(&path).ok(),
                fs::metadata(&path).ok().map(|metadata| metadata.len()),
            )
        } else {
            (None, None)
        }
    } else {
        (None, None)
    };

    Ok(GateInput {
        run,
        contract,
        plan,
        mapping,
        summary,
        validation_stale,
        validation_report_sha256,
        source_state,
        generation,
        approval,
        company: project.company().map(str::to_owned),
        binding: project.binding().cloned(),
        file_sha256,
        file_size,
    })
}

pub(crate) fn status_for(
    app: &AppHandle,
    project: &Project,
    run_id: &str,
    authenticated_as: Option<String>,
) -> Result<ApprovalStatus, String> {
    let input = load_gate_input(app, project, run_id)?;
    let gate = evaluate_gate(&input);
    let evidence = evidence_dir(project, run_id);
    let file_path = input
        .generation
        .as_ref()
        .map(|generation| evidence.join(&generation.file_name).to_string_lossy().into_owned());
    Ok(ApprovalStatus {
        target_run_id: input.run.id.clone(),
        target_id: input.run.target_id.clone(),
        label: input.run.label.clone(),
        status: gate.status,
        can_generate: gate.can_generate,
        can_approve: gate.can_approve,
        generation_blockers: gate.generation_blockers,
        approval_blockers: gate.approval_blockers,
        authenticated_as,
        validation: input.summary,
        generation: input.generation,
        approval: input.approval,
        evidence_dir: evidence.to_string_lossy().into_owned(),
        file_path,
    })
}

#[derive(Debug, Clone)]
pub(crate) struct ApprovedFile {
    pub run: TargetRun,
    pub generation: GenerationRecord,
    pub approval: ApprovalRecord,
    pub binding: TenantBinding,
    pub file_path: PathBuf,
}

/// Return the exact approved file or explain why it can no longer be uploaded.
/// The file hash and size are checked again so a change between status and
/// upload cannot slip through.
pub(crate) fn approved_file(
    app: &AppHandle,
    project: &Project,
    run_id: &str,
) -> Result<ApprovedFile, String> {
    let input = load_gate_input(app, project, run_id)?;
    let gate = evaluate_gate(&input);
    let generation = input
        .generation
        .clone()
        .ok_or_else(|| "Generate the EVS100 CSV before uploading.".to_string())?;
    let approval = input
        .approval
        .clone()
        .ok_or_else(|| "Approve the generated EVS100 file before uploading.".to_string())?;
    if !gate.approval_current {
        let blockers = if gate.approval_blockers.is_empty() {
            vec!["Approve the current generated file before uploading.".to_string()]
        } else {
            gate.approval_blockers
        };
        return Err(blockers.join(" "));
    }
    let binding = input
        .binding
        .clone()
        .ok_or_else(|| "Bind the project to a tenant and company before uploading.".to_string())?;
    let file_path = evidence_dir(project, run_id).join(&generation.file_name);
    let actual_hash = file_sha256(&file_path)?;
    if actual_hash != generation.sha256 {
        return Err(
            "The generated EVS100 file changed after approval. Generate and approve again.".into(),
        );
    }
    let actual_size = fs::metadata(&file_path)
        .map_err(|error| format!("Could not read the generated EVS100 file: {error}"))?
        .len();
    if actual_size != generation.size_bytes {
        return Err(
            "The generated EVS100 file size changed after approval. Generate and approve again."
                .into(),
        );
    }
    Ok(ApprovedFile {
        run: input.run,
        generation,
        approval,
        binding,
        file_path,
    })
}

#[tauri::command]
pub fn approval_status(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_run_id: String,
) -> Result<ApprovalStatus, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    status_for(
        &app,
        project,
        &target_run_id,
        connection_state.authenticated_user(),
    )
}

#[tauri::command]
pub async fn generation_generate(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_run_id: String,
) -> Result<GenerationResult, String> {
    let (clean_path, evidence, input, authenticated_as) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let input = load_gate_input(&app, project, &target_run_id)?;
        (
            validation::clean_table_path(project, &target_run_id),
            evidence_dir(project, &target_run_id),
            input,
            connection_state.authenticated_user(),
        )
    };
    let gate = evaluate_gate(&input);
    if !gate.can_generate {
        return Err(gate.generation_blockers.join(" "));
    }
    let summary = input
        .summary
        .clone()
        .ok_or_else(|| "Validate the target before generating.".to_string())?;
    let report_sha = input
        .validation_report_sha256
        .clone()
        .ok_or_else(|| "The validation report is missing. Validate again.".to_string())?;
    let contract = input.contract.clone();
    let csv = tauri::async_runtime::spawn_blocking(move || build_csv(&clean_path, &contract))
        .await
        .map_err(|error| format!("EVS100 generation task failed: {error}"))??;
    if csv.rows > MAX_ROWS {
        return Err(format!(
            "The EVS100 file has {} rows; the release limit is {MAX_ROWS}.",
            csv.rows
        ));
    }
    if csv.bytes.len() as u64 > MAX_BYTES {
        return Err(format!(
            "The EVS100 file is {} bytes; the release limit is {MAX_BYTES}.",
            csv.bytes.len()
        ));
    }

    let file_name = generated_file_name(&input.contract)?;
    let path = evidence.join(&file_name);
    write_atomic(&path, &csv.bytes)?;
    let hash = sha256_hex(&csv.bytes);
    let record = GenerationRecord {
        schema_version: SCHEMA_VERSION,
        target_run_id: input.run.id.clone(),
        target_id: input.contract.id.clone(),
        label: input.run.label.clone(),
        file_name,
        sha256: hash,
        size_bytes: csv.bytes.len() as u64,
        rows: csv.rows,
        columns: csv.columns,
        generated_at: now_secs(),
        source_sha256: summary.source_sha256.clone(),
        plan_version: input.plan.version,
        mapping_version: input.mapping.version,
        contract_hash: contract::contract_hash(&input.contract),
        metadata_source: summary.metadata_source.clone(),
        metadata_snapshot_id: summary.metadata_snapshot_id.clone(),
        metadata_fetched_at: summary.metadata_fetched_at,
        company: summary.company.clone(),
        division: input.run.division.clone(),
        validation_report_sha256: report_sha,
        approval_eligible: gate.approval_ready,
        blockers: gate.base_approval_blockers.clone(),
    };
    write_json_atomic(&evidence.join(GENERATION_FILE), &record)?;
    let approval_path = evidence.join(APPROVAL_FILE);
    let approval_existed = approval_path.exists();
    if approval_existed {
        let _ = fs::remove_file(&approval_path);
    }

    let (project_snapshot, status) = {
        let mut guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_mut().ok_or("No project is open.")?;
        if approval_existed {
            let next_status = if summary.blocking { "blocked" } else { "validated" };
            project.set_run_status(&target_run_id, next_status)?;
            project.save()?;
        }
        (
            project.snapshot(),
            status_for(&app, project, &target_run_id, authenticated_as)?,
        )
    };
    Ok(GenerationResult {
        project: project_snapshot,
        status,
    })
}

#[tauri::command]
pub fn approval_approve(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_run_id: String,
    approver: Option<String>,
    note: Option<String>,
) -> Result<ApprovalResult, String> {
    let mut guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_mut().ok_or("No project is open.")?;
    let input = load_gate_input(&app, project, &target_run_id)?;
    let gate = evaluate_gate(&input);
    if !gate.can_approve {
        return Err(gate.approval_blockers.join(" "));
    }
    let summary = input
        .summary
        .clone()
        .ok_or_else(|| "Validate the target before approving.".to_string())?;
    let generation = input
        .generation
        .clone()
        .ok_or_else(|| "Generate the EVS100 CSV before approving.".to_string())?;
    let binding = input
        .binding
        .clone()
        .ok_or_else(|| "Bind the project before approving.".to_string())?;
    let snapshot_id = summary
        .metadata_snapshot_id
        .clone()
        .ok_or_else(|| "Live MI metadata is required before approval.".to_string())?;
    let authenticated_as = connection_state.authenticated_user();
    let approver = approver
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .or_else(|| authenticated_as.clone())
        .ok_or_else(|| {
            "Sign in with ION API or enter an approver name before approving.".to_string()
        })?;
    let record = ApprovalRecord {
        schema_version: SCHEMA_VERSION,
        target_run_id: input.run.id.clone(),
        target_id: input.contract.id.clone(),
        label: input.run.label.clone(),
        approver,
        authenticated_as: authenticated_as.clone(),
        approved_at: now_secs(),
        note: note.unwrap_or_default().trim().to_owned(),
        host: binding.host.clone(),
        tenant: binding.tenant.clone(),
        company: binding.company.clone(),
        division: input.run.division.clone(),
        source_sha256: summary.source_sha256.clone(),
        plan_version: input.plan.version,
        mapping_version: input.mapping.version,
        contract_hash: contract::contract_hash(&input.contract),
        metadata_source: summary.metadata_source.clone(),
        metadata_snapshot_id: snapshot_id,
        metadata_fetched_at: summary.metadata_fetched_at,
        validation_report_sha256: input
            .validation_report_sha256
            .clone()
            .unwrap_or_default(),
        validation_validated_at: summary.validated_at,
        validation_errors: summary.errors,
        validation_warnings: summary.warnings,
        file_name: generation.file_name.clone(),
        file_sha256: generation.sha256.clone(),
        file_size_bytes: generation.size_bytes,
        file_rows: generation.rows,
        execution_identity: authenticated_as.clone(),
        trigger_mode: "manual-evs100".into(),
    };
    write_json_atomic(&evidence_dir(project, &target_run_id).join(APPROVAL_FILE), &record)?;
    project.set_run_status(&target_run_id, "approved")?;
    project.save()?;
    let snapshot = project.snapshot();
    let status = status_for(&app, project, &target_run_id, authenticated_as)?;
    drop(guard);
    Ok(ApprovalResult {
        project: snapshot,
        status,
    })
}

struct EvidenceBundle<'a> {
    output: &'a Path,
    project_name: &'a str,
    project_folder: &'a Path,
    binding: Option<&'a TenantBinding>,
    run: &'a TargetRun,
    contract: &'a TargetContract,
    plan: &'a CleansingPlan,
    mapping: &'a Mapping,
    summary: &'a ValidationSummary,
    generation: &'a GenerationRecord,
    approval: &'a ApprovalRecord,
    evidence_dir: &'a Path,
    upload: Option<&'a Value>,
    cleanup: Option<&'a Value>,
    source_csv: &'a Path,
    validation_dir: Option<&'a Path>,
}

fn write_evidence_bundle(bundle: EvidenceBundle<'_>) -> Result<Vec<String>, String> {
    if !is_safe_file_name(&bundle.generation.file_name) {
        return Err("The generated EVS100 file name is invalid.".into());
    }
    fs::create_dir_all(bundle.output)
        .map_err(|error| format!("Could not create the evidence export folder: {error}"))?;
    let csv_destination = bundle.output.join(&bundle.generation.file_name);
    fs::copy(bundle.source_csv, &csv_destination)
        .map_err(|error| format!("Could not copy the generated EVS100 file: {error}"))?;
    let copied_hash = file_sha256(&csv_destination)?;
    if copied_hash != bundle.generation.sha256 {
        return Err("The exported EVS100 file does not match the approved hash.".into());
    }

    let evidence = json!({
        "schema_version": SCHEMA_VERSION,
        "exported_at": now_secs(),
        "project": {
            "name": bundle.project_name,
            "folder": bundle.project_folder.to_string_lossy(),
        },
        "binding": bundle.binding,
        "target": bundle.run,
        "contract": bundle.contract,
        "plan": bundle.plan,
        "mapping": bundle.mapping,
        "validation": bundle.summary,
        "generation": bundle.generation,
        "approval": bundle.approval,
        "upload": bundle.upload,
        "cleanup": bundle.cleanup,
    });
    let evidence_path = bundle.output.join("evidence.json");
    write_json_atomic(&evidence_path, &evidence)?;

    let mut files = vec![
        csv_destination.to_string_lossy().into_owned(),
        evidence_path.to_string_lossy().into_owned(),
    ];
    for (name, present) in [
        ("upload.json", bundle.upload.is_some()),
        ("cleanup.json", bundle.cleanup.is_some()),
    ] {
        if !present {
            continue;
        }
        let source = bundle.evidence_dir.join(name);
        if source.is_file() {
            let destination = bundle.output.join(name);
            fs::copy(&source, &destination)
                .map_err(|error| format!("Could not copy the upload evidence: {error}"))?;
            files.push(destination.to_string_lossy().into_owned());
        }
    }
    if let Some(validation_dir) = bundle.validation_dir {
        for name in ["summary.json", "issues.parquet"] {
            let source = validation_dir.join(name);
            if source.is_file() {
                let destination = bundle.output.join(name);
                fs::copy(&source, &destination).map_err(|error| {
                    format!("Could not copy the validation evidence: {error}")
                })?;
                files.push(destination.to_string_lossy().into_owned());
            }
        }
    }
    Ok(files)
}

#[tauri::command]
pub fn approval_export_evidence(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    target_run_id: String,
    folder: String,
) -> Result<EvidenceExportResult, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    let input = load_gate_input(&app, project, &target_run_id)?;
    let gate = evaluate_gate(&input);
    if !gate.approval_current {
        return Err("Approve the target before exporting approval evidence.".into());
    }
    let generation = input
        .generation
        .as_ref()
        .ok_or_else(|| "Generate the EVS100 CSV first.".to_string())?;
    let approval = input
        .approval
        .as_ref()
        .ok_or_else(|| "Approve the target first.".to_string())?;
    let summary = input
        .summary
        .as_ref()
        .ok_or_else(|| "The validation summary is missing.".to_string())?;

    let output = PathBuf::from(&folder);
    let project_name = project.snapshot().manifest.name;
    let validation_dir = project.folder().join("validation").join(&target_run_id);
    let evidence = evidence_dir(project, &target_run_id);
    let upload: Option<Value> = read_json_optional(&evidence.join("upload.json"))?;
    let cleanup: Option<Value> = read_json_optional(&evidence.join("cleanup.json"))?;
    let source_csv = evidence.join(&generation.file_name);
    let files = write_evidence_bundle(EvidenceBundle {
        output: &output,
        project_name: &project_name,
        project_folder: project.folder(),
        binding: input.binding.as_ref(),
        run: &input.run,
        contract: &input.contract,
        plan: &input.plan,
        mapping: &input.mapping,
        summary,
        generation,
        approval,
        evidence_dir: &evidence,
        upload: upload.as_ref(),
        cleanup: cleanup.as_ref(),
        source_csv: &source_csv,
        validation_dir: Some(&validation_dir),
    })?;
    Ok(EvidenceExportResult { files })
}

#[cfg(test)]
mod tests;
