use std::collections::HashSet;
use std::fs::{self, File};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use polars::prelude::*;
use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};

use crate::contract::{self, TargetCrossCheck};
use crate::mapping;
use crate::plan;
use crate::project::{Project, ProjectState, TargetRun};
use crate::validation::{self, ValidationIssue, ValidationSummary};

const MIGRATION_DIR: &str = "migration";
const SET_FILE: &str = "set.json";
const SCHEMA_VERSION: u32 = 1;
const ISSUE_LIMIT: usize = 2_000;
const KEY_SEPARATOR: char = '\u{1f}';

#[derive(Debug, Clone, Serialize)]
pub struct MigrationMember {
    pub target_run_id: String,
    pub target_id: String,
    pub label: String,
    pub order: u32,
    pub entity: String,
    pub mi_program: String,
    pub transaction: String,
    pub metadata_source: String,
    pub metadata_snapshot_id: Option<String>,
    pub division: Option<String>,
    pub source_linked: bool,
    /// `none`, `ok`, `stale`, `missing`, or `error`.
    pub source_state: String,
    /// `empty`, `unvalidated`, `stale`, `blocked`, or `ready`.
    pub status: String,
    pub rows: u64,
    pub errors: u64,
    pub warnings: u64,
    pub blocking: bool,
    pub validated_at: Option<u64>,
    pub validation_stale: bool,
    pub dependencies: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CrossCheckReport {
    pub child_run_id: String,
    pub child_target_id: String,
    pub child_label: String,
    pub parent_run_id: Option<String>,
    pub parent_target_id: String,
    pub parent_label: String,
    pub parent_keys: Vec<String>,
    pub child_keys: Vec<String>,
    /// `passed`, `warned`, `failed`, `pending`, or `missing-parent`.
    pub status: String,
    pub checked_rows: u64,
    pub matched_rows: u64,
    pub orphan_rows: u64,
    pub missing_key_rows: u64,
    pub message: String,
    pub issues_truncated: bool,
    pub issues: Vec<ValidationIssue>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MigrationSetSnapshot {
    pub members: Vec<MigrationMember>,
    pub reports: Vec<CrossCheckReport>,
    pub checks_stale: bool,
    pub checked_at: Option<u64>,
    pub errors: u64,
    pub warnings: u64,
    pub declarations: u64,
    pub ready_targets: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct MemberFingerprint {
    target_run_id: String,
    target_id: String,
    source_sha256: String,
    #[serde(default)]
    source_state: String,
    plan_version: u32,
    mapping_version: u32,
    contract_hash: String,
    validated_at: u64,
    division: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct MigrationCheckFile {
    schema_version: u32,
    checked_at: u64,
    company: Option<String>,
    members: Vec<MemberFingerprint>,
    reports: Vec<CrossCheckReport>,
}

struct LoadedMember {
    member: MigrationMember,
    fingerprint: MemberFingerprint,
    cross_checks: Vec<TargetCrossCheck>,
}

struct CheckJob {
    child_run_id: String,
    child_target_id: String,
    child_label: String,
    parent_run_id: String,
    parent_target_id: String,
    parent_label: String,
    declaration: TargetCrossCheck,
    child_path: PathBuf,
    parent_path: PathBuf,
}

struct CheckOutcome {
    status: String,
    checked_rows: u64,
    matched_rows: u64,
    orphan_rows: u64,
    missing_key_rows: u64,
    issues: Vec<ValidationIssue>,
    issues_truncated: bool,
    message: String,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn migration_file(project: &Project) -> PathBuf {
    project.folder().join(MIGRATION_DIR).join(SET_FILE)
}

pub(crate) fn remove_cache(project: &Project) -> Result<(), String> {
    let path = migration_file(project);
    if path.is_file() {
        fs::remove_file(&path)
            .map_err(|error| format!("Could not remove the migration-set checks: {error}"))?;
    }
    Ok(())
}

fn read_set(path: &Path) -> Result<Option<MigrationCheckFile>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(path)
        .map_err(|error| format!("Could not read the migration-set checks: {error}"))?;
    let file: MigrationCheckFile = serde_json::from_slice(&bytes)
        .map_err(|error| format!("The migration-set checks are invalid: {error}"))?;
    if file.schema_version != SCHEMA_VERSION {
        return Ok(None);
    }
    Ok(Some(file))
}

fn write_set(path: &Path, file: &MigrationCheckFile) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The migration-set checks have no folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the migration folder: {error}"))?;
    let bytes = serde_json::to_vec_pretty(file)
        .map_err(|error| format!("Could not serialize the migration-set checks: {error}"))?;
    let temporary = parent.join(format!("{SET_FILE}.tmp"));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the migration-set checks: {error}"))?;
    if path.exists() {
        fs::remove_file(path)
            .map_err(|error| format!("Could not replace the migration-set checks: {error}"))?;
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish the migration-set checks: {error}"))
}

fn member_status(
    source_state: &str,
    summary: Option<&ValidationSummary>,
    stale: bool,
) -> &'static str {
    if source_state == "none" {
        return "empty";
    }
    if source_state != "ok" {
        return "stale";
    }
    let Some(summary) = summary else {
        return "unvalidated";
    };
    if stale {
        return "stale";
    }
    if summary.blocking {
        return "blocked";
    }
    "ready"
}

fn status_message(status: &str) -> &'static str {
    match status {
        "empty" => "Add a source before cross-checks can run.",
        "unvalidated" => "Validate this target before cross-checks can run.",
        "stale" => "Validation is stale. Validate again before cross-checks can run.",
        "blocked" => "Fix blocking validation issues before cross-checks can run.",
        _ => "",
    }
}

fn parent_status_text(status: &str) -> &str {
    match status {
        "empty" => "not linked to a source",
        "unvalidated" => "not validated",
        "stale" => "stale",
        "blocked" => "blocked by validation errors",
        _ => status,
    }
}

fn source_issue_text(source_state: &str) -> Option<&'static str> {
    match source_state {
        "stale" => Some("source changed since it was linked"),
        "missing" => Some("source file is missing"),
        "error" => Some("source file cannot be read"),
        _ => None,
    }
}

fn child_pending_message(member: &MigrationMember) -> String {
    match source_issue_text(&member.source_state) {
        Some(issue) => format!(
            "{}: {issue}. Relink the source before cross-checks can run.",
            member.label
        ),
        None => format!("{} {}", member.label, status_message(&member.status)),
    }
}

fn parent_pending_message(member: &MigrationMember) -> String {
    match source_issue_text(&member.source_state) {
        Some(issue) => format!("Parent target {}: {issue}.", member.label),
        None => format!(
            "Parent target {} is {}.",
            member.label,
            parent_status_text(&member.status)
        ),
    }
}

fn load_members(app: &AppHandle, project: &Project) -> Result<Vec<LoadedMember>, String> {
    let mut runs: Vec<&TargetRun> = project.runs().iter().collect();
    runs.sort_by(|left, right| {
        left.order
            .cmp(&right.order)
            .then_with(|| left.label.cmp(&right.label))
    });

    let mut members = Vec::new();
    for run in runs {
        let contract = contract::contract_for(app, project, run)?;
        let snapshot = validation::snapshot_for(app, project, run)?;
        let summary = snapshot.summary.as_ref();
        let source_linked = run.source.is_some();
        let source_state = run
            .source
            .as_ref()
            .map(|source| crate::source::check_source_status(&run.id, source).state)
            .unwrap_or_else(|| "none".into());
        let status = member_status(&source_state, summary, snapshot.stale);
        let plan = plan::read_plan(project, &run.id)?;
        let mapping = mapping::read_mapping(project, &run.id)?;
        let mut dependencies = Vec::new();
        for check in &contract.cross_checks {
            if !dependencies.contains(&check.parent) {
                dependencies.push(check.parent.clone());
            }
        }
        let member = MigrationMember {
            target_run_id: run.id.clone(),
            target_id: run.target_id.clone(),
            label: run.label.clone(),
            order: run.order,
            entity: contract.entity.clone(),
            mi_program: contract.mi_program.clone(),
            transaction: contract.transaction.clone(),
            metadata_source: contract.metadata_source.clone(),
            metadata_snapshot_id: contract.metadata_snapshot_id.clone(),
            division: run.division.clone(),
            source_linked,
            source_state: source_state.clone(),
            status: status.into(),
            rows: summary.map(|summary| summary.rows).unwrap_or(0),
            errors: summary.map(|summary| summary.errors).unwrap_or(0),
            warnings: summary.map(|summary| summary.warnings).unwrap_or(0),
            blocking: summary.map(|summary| summary.blocking).unwrap_or(false),
            validated_at: summary.map(|summary| summary.validated_at),
            validation_stale: snapshot.stale,
            dependencies,
        };
        members.push(LoadedMember {
            fingerprint: MemberFingerprint {
                target_run_id: run.id.clone(),
                target_id: run.target_id.clone(),
                source_sha256: run
                    .source
                    .as_ref()
                    .map(|source| source.sha256.clone())
                    .unwrap_or_default(),
                source_state,
                plan_version: plan.version,
                mapping_version: mapping.version,
                contract_hash: contract::contract_hash(&contract),
                validated_at: summary.map(|summary| summary.validated_at).unwrap_or(0),
                division: run.division.clone(),
            },
            cross_checks: contract.cross_checks,
            member,
        });
    }
    Ok(members)
}

fn build_snapshot(
    members: &[LoadedMember],
    reports: Vec<CrossCheckReport>,
    checked_at: Option<u64>,
    checks_stale: bool,
) -> MigrationSetSnapshot {
    let errors = reports
        .iter()
        .flat_map(|report| &report.issues)
        .filter(|issue| issue.severity == "error")
        .count() as u64;
    let warnings = reports
        .iter()
        .flat_map(|report| &report.issues)
        .filter(|issue| issue.severity == "warn")
        .count() as u64;
    let declarations = members
        .iter()
        .map(|member| member.cross_checks.len() as u64)
        .sum();
    let ready_targets = members
        .iter()
        .filter(|member| member.member.status == "ready")
        .count() as u64;
    MigrationSetSnapshot {
        members: members.iter().map(|member| member.member.clone()).collect(),
        reports,
        checks_stale,
        checked_at,
        errors,
        warnings,
        declarations,
        ready_targets,
    }
}

fn check_issue(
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
        stage: "cross-check".into(),
        row,
        field: field.into(),
        before,
        after: None,
        message,
        target: target.into(),
    }
}

fn push_issue(issues: &mut Vec<ValidationIssue>, truncated: &mut bool, issue: ValidationIssue) {
    if issues.len() < ISSUE_LIMIT {
        issues.push(issue);
    } else {
        *truncated = true;
    }
}

fn read_parquet(path: &Path) -> Result<DataFrame, String> {
    let file =
        File::open(path).map_err(|error| format!("Could not open {}: {error}", path.display()))?;
    ParquetReader::new(file)
        .finish()
        .map_err(|error| format!("Could not read {}: {error}", path.display()))
}

fn src_rows(frame: &DataFrame) -> Result<Vec<i64>, String> {
    let series = frame
        .column("src_row")
        .map_err(|_| "The validated table has no src_row column.".to_string())?;
    let cast = series
        .as_materialized_series()
        .cast(&DataType::Int64)
        .map_err(|error| format!("Could not read src_row: {error}"))?;
    let values = cast
        .i64()
        .map_err(|error| format!("Could not read src_row: {error}"))?;
    Ok((0..values.len())
        .map(|index| values.get(index).unwrap_or_default())
        .collect())
}

fn key_text(keys: &[String], values: &[String]) -> String {
    keys.iter()
        .zip(values)
        .map(|(key, value)| format!("{key}={value}"))
        .collect::<Vec<_>>()
        .join(", ")
}

fn key_columns(
    frame: &DataFrame,
    keys: &[String],
    target: &str,
    role: &str,
    issues: &mut Vec<ValidationIssue>,
    truncated: &mut bool,
) -> Result<Option<Vec<Vec<String>>>, String> {
    let mut columns = Vec::new();
    for key in keys {
        if frame.column(key).is_err() {
            push_issue(
                issues,
                truncated,
                check_issue(
                    "missing_key",
                    "warn",
                    None,
                    key,
                    None,
                    format!(
                        "The {role} {target} has no {key} column in the validated output. Map and validate the key before cross-checks can run."
                    ),
                    target,
                ),
            );
            return Ok(None);
        }
        columns.push(validation::string_values(frame, key)?);
    }
    Ok(Some(columns))
}

fn evaluate_check(
    child: &DataFrame,
    parent: &DataFrame,
    declaration: &TargetCrossCheck,
    child_target: &str,
    parent_target: &str,
) -> Result<CheckOutcome, String> {
    let mut issues = Vec::new();
    let mut truncated = false;

    let Some(parent_columns) = key_columns(
        parent,
        &declaration.parent_keys,
        parent_target,
        "parent",
        &mut issues,
        &mut truncated,
    )?
    else {
        return Ok(CheckOutcome {
            status: "warned".into(),
            checked_rows: 0,
            matched_rows: 0,
            orphan_rows: 0,
            missing_key_rows: 0,
            issues,
            issues_truncated: truncated,
            message: "The parent key is not in the validated output.".into(),
        });
    };
    let Some(child_columns) = key_columns(
        child,
        &declaration.child_keys,
        child_target,
        "child",
        &mut issues,
        &mut truncated,
    )?
    else {
        return Ok(CheckOutcome {
            status: "warned".into(),
            checked_rows: 0,
            matched_rows: 0,
            orphan_rows: 0,
            missing_key_rows: 0,
            issues,
            issues_truncated: truncated,
            message: "The child key is not in the validated output.".into(),
        });
    };

    let parent_len = parent.height();
    let mut parent_set = HashSet::new();
    let mut parent_blank = 0u64;
    for index in 0..parent_len {
        let values: Vec<String> = parent_columns
            .iter()
            .map(|column| column[index].trim().to_uppercase())
            .collect();
        if values.iter().any(|value| value.is_empty()) {
            parent_blank += 1;
            continue;
        }
        parent_set.insert(values.join(&KEY_SEPARATOR.to_string()));
    }
    if parent_blank > 0 {
        push_issue(
            &mut issues,
            &mut truncated,
            check_issue(
                "missing_key",
                "warn",
                None,
                &declaration.parent_keys.join("+"),
                None,
                format!(
                    "{parent_blank} parent row(s) have blank key values and were ignored during the cross-check."
                ),
                child_target,
            ),
        );
    }

    let src_row = src_rows(child)?;
    if src_row.len() != child.height() {
        return Err("The child table has a different number of src_row values.".into());
    }

    let mut matched_rows = 0u64;
    let mut orphan_rows = 0u64;
    let mut missing_key_rows = 0u64;
    for index in 0..child.height() {
        let raw: Vec<String> = child_columns
            .iter()
            .map(|column| column[index].clone())
            .collect();
        let values: Vec<String> = raw
            .iter()
            .map(|value| value.trim().to_uppercase())
            .collect();
        let row = src_row[index];
        if values.iter().any(|value| value.is_empty()) {
            missing_key_rows += 1;
            push_issue(
                &mut issues,
                &mut truncated,
                check_issue(
                    "missing_key",
                    "warn",
                    Some(row),
                    &declaration.child_keys.join("+"),
                    Some(key_text(&declaration.child_keys, &raw)),
                    format!(
                        "Row {row} has a blank {} value; the parent match cannot be checked.",
                        declaration.child_keys.join("+")
                    ),
                    child_target,
                ),
            );
            continue;
        }
        if parent_set.contains(&values.join(&KEY_SEPARATOR.to_string())) {
            matched_rows += 1;
        } else {
            orphan_rows += 1;
            push_issue(
                &mut issues,
                &mut truncated,
                check_issue(
                    "orphan",
                    "error",
                    Some(row),
                    &declaration.child_keys.join("+"),
                    Some(key_text(&declaration.child_keys, &raw)),
                    format!(
                        "Row {row} ({}) has no matching parent row in {parent_target}.",
                        key_text(&declaration.child_keys, &raw)
                    ),
                    child_target,
                ),
            );
        }
    }

    let checked_rows = child.height() as u64;
    let status = if orphan_rows > 0 {
        "failed"
    } else if missing_key_rows > 0 || parent_blank > 0 {
        "warned"
    } else {
        "passed"
    };
    let message = format!(
        "{checked_rows} row(s) checked, {matched_rows} matched, {orphan_rows} orphan, {missing_key_rows} blank key."
    );
    Ok(CheckOutcome {
        status: status.into(),
        checked_rows,
        matched_rows,
        orphan_rows,
        missing_key_rows,
        issues,
        issues_truncated: truncated,
        message,
    })
}

fn pending_report(
    child: &MigrationMember,
    declaration: &TargetCrossCheck,
    parent: Option<&MigrationMember>,
    status: &str,
    message: String,
    issues: Vec<ValidationIssue>,
) -> CrossCheckReport {
    CrossCheckReport {
        child_run_id: child.target_run_id.clone(),
        child_target_id: child.target_id.clone(),
        child_label: child.label.clone(),
        parent_run_id: parent.map(|parent| parent.target_run_id.clone()),
        parent_target_id: declaration.parent.clone(),
        parent_label: parent
            .map(|parent| parent.label.clone())
            .unwrap_or_else(|| crate::targets::friendly_label(&declaration.parent)),
        parent_keys: declaration.parent_keys.clone(),
        child_keys: declaration.child_keys.clone(),
        status: status.into(),
        checked_rows: 0,
        matched_rows: 0,
        orphan_rows: 0,
        missing_key_rows: 0,
        message,
        issues_truncated: false,
        issues,
    }
}

fn run_job(job: CheckJob) -> Result<CrossCheckReport, String> {
    let child = read_parquet(&job.child_path)?;
    let parent = read_parquet(&job.parent_path)?;
    let outcome = evaluate_check(
        &child,
        &parent,
        &job.declaration,
        &job.child_target_id,
        &job.parent_target_id,
    )?;
    Ok(CrossCheckReport {
        child_run_id: job.child_run_id,
        child_target_id: job.child_target_id,
        child_label: job.child_label,
        parent_run_id: Some(job.parent_run_id),
        parent_target_id: job.parent_target_id,
        parent_label: job.parent_label,
        parent_keys: job.declaration.parent_keys,
        child_keys: job.declaration.child_keys,
        status: outcome.status,
        checked_rows: outcome.checked_rows,
        matched_rows: outcome.matched_rows,
        orphan_rows: outcome.orphan_rows,
        missing_key_rows: outcome.missing_key_rows,
        message: outcome.message,
        issues_truncated: outcome.issues_truncated,
        issues: outcome.issues,
    })
}

#[tauri::command]
pub fn migration_set_get(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
) -> Result<MigrationSetSnapshot, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    let members = load_members(&app, project)?;
    let stored = read_set(&migration_file(project))?;
    let company = project.company().map(str::to_owned);

    let current: Vec<MemberFingerprint> = members
        .iter()
        .map(|member| member.fingerprint.clone())
        .collect();
    let (reports, checked_at, checks_stale) = match stored {
        Some(file) => (
            file.reports,
            Some(file.checked_at),
            file.members != current || file.company != company,
        ),
        None => (Vec::new(), None, false),
    };
    Ok(build_snapshot(&members, reports, checked_at, checks_stale))
}

fn plan_reports(
    members: &[LoadedMember],
    child_paths: &[(String, PathBuf)],
) -> Result<(Vec<CrossCheckReport>, Vec<CheckJob>), String> {
    let mut reports = Vec::new();
    let mut jobs = Vec::new();
    for child in members {
        for declaration in &child.cross_checks {
            let parent = members
                .iter()
                .find(|member| member.member.target_id == declaration.parent);
            if child.member.status != "ready" {
                let message = child_pending_message(&child.member);
                reports.push(pending_report(
                    &child.member,
                    declaration,
                    parent.map(|parent| &parent.member),
                    "pending",
                    message,
                    Vec::new(),
                ));
                continue;
            }
            let Some(parent) = parent else {
                let target = child.member.target_id.clone();
                reports.push(pending_report(
                    &child.member,
                    declaration,
                    None,
                    "missing-parent",
                    format!(
                        "Add {} to the migration set so this dependency can be checked.",
                        crate::targets::friendly_label(&declaration.parent)
                    ),
                    vec![check_issue(
                        "missing_parent",
                        "warn",
                        None,
                        &declaration.child_keys.join("+"),
                        None,
                        format!(
                            "{} is not in the migration set.",
                            crate::targets::friendly_label(&declaration.parent)
                        ),
                        &target,
                    )],
                ));
                continue;
            };
            if parent.member.status != "ready" {
                let message = parent_pending_message(&parent.member);
                reports.push(pending_report(
                    &child.member,
                    declaration,
                    Some(&parent.member),
                    "pending",
                    message,
                    Vec::new(),
                ));
                continue;
            }
            let child_path = child_paths
                .iter()
                .find(|(run_id, _)| run_id == &child.member.target_run_id)
                .map(|(_, path)| path.clone())
                .ok_or_else(|| "The child validation table is missing.".to_string())?;
            let parent_path = child_paths
                .iter()
                .find(|(run_id, _)| run_id == &parent.member.target_run_id)
                .map(|(_, path)| path.clone())
                .ok_or_else(|| "The parent validation table is missing.".to_string())?;
            jobs.push(CheckJob {
                child_run_id: child.member.target_run_id.clone(),
                child_target_id: child.member.target_id.clone(),
                child_label: child.member.label.clone(),
                parent_run_id: parent.member.target_run_id.clone(),
                parent_target_id: parent.member.target_id.clone(),
                parent_label: parent.member.label.clone(),
                declaration: declaration.clone(),
                child_path,
                parent_path,
            });
        }
    }
    Ok((reports, jobs))
}

#[tauri::command]
pub async fn migration_set_check(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
) -> Result<MigrationSetSnapshot, String> {
    let (members, company, child_paths) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let members = load_members(&app, project)?;
        let paths = members
            .iter()
            .map(|member| {
                (
                    member.member.target_run_id.clone(),
                    validation::clean_table_path(project, &member.member.target_run_id),
                )
            })
            .collect::<Vec<_>>();
        (members, project.company().map(str::to_owned), paths)
    };

    let (mut reports, jobs) = plan_reports(&members, &child_paths)?;
    if !jobs.is_empty() {
        let results = tauri::async_runtime::spawn_blocking(move || {
            jobs.into_iter()
                .map(run_job)
                .collect::<Result<Vec<_>, String>>()
        })
        .await
        .map_err(|error| format!("Cross-check task failed: {error}"))??;
        reports.extend(results);
    }

    let member_order = |run_id: &str| {
        members
            .iter()
            .position(|member| member.member.target_run_id == run_id)
            .unwrap_or(usize::MAX)
    };
    reports.sort_by(|left, right| {
        member_order(&left.child_run_id)
            .cmp(&member_order(&right.child_run_id))
            .then_with(|| left.parent_target_id.cmp(&right.parent_target_id))
    });

    let checked_at = now_secs();
    let fingerprints = members
        .iter()
        .map(|member| member.fingerprint.clone())
        .collect();
    let file = MigrationCheckFile {
        schema_version: SCHEMA_VERSION,
        checked_at,
        company,
        members: fingerprints,
        reports: reports.clone(),
    };
    {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        write_set(&migration_file(project), &file)?;
    }

    Ok(build_snapshot(&members, reports, Some(checked_at), false))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text_frame(column: &str, rows: &[(i64, &str)]) -> DataFrame {
        DataFrame::new(
            rows.len(),
            vec![
                Series::new(
                    "src_row".into(),
                    rows.iter().map(|row| row.0).collect::<Vec<i64>>(),
                )
                .into(),
                Series::new(
                    column.into(),
                    rows.iter()
                        .map(|row| row.1.to_owned())
                        .collect::<Vec<String>>(),
                )
                .into(),
            ],
        )
        .expect("test frame")
    }

    fn composite_frame(rows: &[(i64, &str, &str)]) -> DataFrame {
        DataFrame::new(
            rows.len(),
            vec![
                Series::new(
                    "src_row".into(),
                    rows.iter().map(|row| row.0).collect::<Vec<i64>>(),
                )
                .into(),
                Series::new(
                    "FACI".into(),
                    rows.iter()
                        .map(|row| row.1.to_owned())
                        .collect::<Vec<String>>(),
                )
                .into(),
                Series::new(
                    "ITNO".into(),
                    rows.iter()
                        .map(|row| row.2.to_owned())
                        .collect::<Vec<String>>(),
                )
                .into(),
            ],
        )
        .expect("test frame")
    }

    fn declaration(parent: &str, parent_keys: &[&str], child_keys: &[&str]) -> TargetCrossCheck {
        TargetCrossCheck {
            parent: parent.into(),
            parent_keys: parent_keys.iter().map(|key| key.to_string()).collect(),
            child_keys: child_keys.iter().map(|key| key.to_string()).collect(),
        }
    }

    fn loaded(target_id: &str, status: &str, cross_checks: Vec<TargetCrossCheck>) -> LoadedMember {
        let dependencies = cross_checks
            .iter()
            .map(|check| check.parent.clone())
            .collect();
        LoadedMember {
            member: MigrationMember {
                target_run_id: format!("run-{target_id}"),
                target_id: target_id.into(),
                label: format!("{target_id} label"),
                order: 1,
                entity: target_id.into(),
                mi_program: "TESTMI".into(),
                transaction: "Test".into(),
                metadata_source: "template".into(),
                metadata_snapshot_id: None,
                division: Some("001".into()),
                source_linked: status != "empty",
                source_state: if status == "empty" {
                    "none".into()
                } else {
                    "ok".into()
                },
                status: status.into(),
                rows: 1,
                errors: 0,
                warnings: 0,
                blocking: false,
                validated_at: Some(1),
                validation_stale: status == "stale",
                dependencies,
            },
            fingerprint: MemberFingerprint {
                target_run_id: format!("run-{target_id}"),
                target_id: target_id.into(),
                source_sha256: "abc".into(),
                source_state: if status == "empty" {
                    "none".into()
                } else {
                    "ok".into()
                },
                plan_version: 0,
                mapping_version: 0,
                contract_hash: "hash".into(),
                validated_at: 1,
                division: Some("001".into()),
            },
            cross_checks,
        }
    }

    #[test]
    fn a_missing_parent_target_is_a_warning_report() {
        let child = loaded(
            "MMS200_Fac",
            "ready",
            vec![declaration("MMS200_Basic", &["ITNO"], &["ITNO"])],
        );
        let (reports, jobs) = plan_reports(&[child], &[]).expect("plan");
        assert!(jobs.is_empty());
        assert_eq!(reports.len(), 1);
        assert_eq!(reports[0].status, "missing-parent");
        assert_eq!(reports[0].issues[0].kind, "missing_parent");
        assert_eq!(reports[0].issues[0].severity, "warn");
    }

    #[test]
    fn an_unvalidated_child_is_pending() {
        let child = loaded(
            "MMS200_Fac",
            "unvalidated",
            vec![declaration("MMS200_Basic", &["ITNO"], &["ITNO"])],
        );
        let (reports, jobs) = plan_reports(&[child], &[]).expect("plan");
        assert!(jobs.is_empty());
        assert_eq!(reports[0].status, "pending");
        assert!(reports[0].message.contains("Validate this target"));
    }

    #[test]
    fn a_changed_source_keeps_the_check_pending_with_relink_guidance() {
        let mut child = loaded(
            "MMS200_Fac",
            "stale",
            vec![declaration("MMS200_Basic", &["ITNO"], &["ITNO"])],
        );
        child.member.source_state = "stale".into();
        let (reports, jobs) = plan_reports(&[child], &[]).expect("plan");
        assert!(jobs.is_empty());
        assert_eq!(reports[0].status, "pending");
        assert!(reports[0].message.contains("Relink the source"));
    }

    #[test]
    fn an_unvalidated_parent_keeps_the_check_pending() {
        let child = loaded(
            "MMS200_Fac",
            "ready",
            vec![declaration("MMS200_Basic", &["ITNO"], &["ITNO"])],
        );
        let parent = loaded("MMS200_Basic", "unvalidated", Vec::new());
        let (reports, jobs) = plan_reports(&[parent, child], &[]).expect("plan");
        assert!(jobs.is_empty());
        assert_eq!(reports[0].status, "pending");
        assert!(reports[0].message.contains("not validated"));
    }

    #[test]
    fn two_ready_members_schedule_a_check() {
        let child = loaded(
            "MMS200_Fac",
            "ready",
            vec![declaration("MMS200_Basic", &["ITNO"], &["ITNO"])],
        );
        let parent = loaded("MMS200_Basic", "ready", Vec::new());
        let paths = vec![
            (
                "run-MMS200_Basic".to_string(),
                PathBuf::from("parent.parquet"),
            ),
            ("run-MMS200_Fac".to_string(), PathBuf::from("child.parquet")),
        ];
        let (reports, jobs) = plan_reports(&[parent, child], &paths).expect("plan");
        assert!(reports.is_empty());
        assert_eq!(jobs.len(), 1);
        assert_eq!(jobs[0].child_target_id, "MMS200_Fac");
        assert_eq!(jobs[0].parent_target_id, "MMS200_Basic");
    }

    #[test]
    fn matching_keys_pass() {
        let child = text_frame("ITNO", &[(1, "A001"), (2, "A002")]);
        let parent = text_frame("ITNO", &[(1, "A001"), (2, "A002")]);
        let outcome = evaluate_check(
            &child,
            &parent,
            &declaration("MMS200_Basic", &["ITNO"], &["ITNO"]),
            "MMS200_Fac",
            "MMS200_Basic",
        )
        .expect("check");
        assert_eq!(outcome.status, "passed");
        assert_eq!(outcome.checked_rows, 2);
        assert_eq!(outcome.matched_rows, 2);
        assert_eq!(outcome.orphan_rows, 0);
        assert!(outcome.issues.is_empty());
    }

    #[test]
    fn keys_match_case_insensitively_and_ignore_surrounding_spaces() {
        let child = text_frame("PRNO", &[(1, " a001 ")]);
        let parent = text_frame("ITNO", &[(1, "A001")]);
        let outcome = evaluate_check(
            &child,
            &parent,
            &declaration("MMS200_Basic", &["ITNO"], &["PRNO"]),
            "PDS001_Header",
            "MMS200_Basic",
        )
        .expect("check");
        assert_eq!(outcome.status, "passed");
        assert_eq!(outcome.matched_rows, 1);
        assert_eq!(outcome.orphan_rows, 0);
    }

    #[test]
    fn orphan_reports_the_source_row() {
        let child = text_frame("ITNO", &[(7, "A003")]);
        let parent = text_frame("ITNO", &[(1, "A001")]);
        let outcome = evaluate_check(
            &child,
            &parent,
            &declaration("MMS200_Basic", &["ITNO"], &["ITNO"]),
            "MMS200_Fac",
            "MMS200_Basic",
        )
        .expect("check");
        assert_eq!(outcome.status, "failed");
        assert_eq!(outcome.orphan_rows, 1);
        assert_eq!(outcome.issues.len(), 1);
        assert_eq!(outcome.issues[0].kind, "orphan");
        assert_eq!(outcome.issues[0].severity, "error");
        assert_eq!(outcome.issues[0].row, Some(7));
        assert_eq!(outcome.issues[0].stage, "cross-check");
    }

    #[test]
    fn different_key_names_compare_by_position() {
        let child = text_frame("PRNO", &[(1, "A001")]);
        let parent = text_frame("ITNO", &[(1, "A001")]);
        let outcome = evaluate_check(
            &child,
            &parent,
            &declaration("MMS200_Basic", &["ITNO"], &["PRNO"]),
            "PDS001_Header",
            "MMS200_Basic",
        )
        .expect("check");
        assert_eq!(outcome.status, "passed");
        assert_eq!(outcome.matched_rows, 1);
    }

    #[test]
    fn composite_keys_need_every_part_to_match() {
        let child = composite_frame(&[(1, "F01", "A001"), (2, "F02", "A001")]);
        let parent = composite_frame(&[(1, "F01", "A001")]);
        let outcome = evaluate_check(
            &child,
            &parent,
            &declaration("MMS200_Fac", &["FACI", "ITNO"], &["FACI", "ITNO"]),
            "MMS200_Whs",
            "MMS200_Fac",
        )
        .expect("check");
        assert_eq!(outcome.status, "failed");
        assert_eq!(outcome.orphan_rows, 1);
        assert_eq!(outcome.issues[0].row, Some(2));
    }

    #[test]
    fn a_missing_key_column_is_a_warning() {
        let child = text_frame("PRNO", &[(1, "A001")]);
        let parent = text_frame("ITNO", &[(1, "A001")]);
        let outcome = evaluate_check(
            &child,
            &parent,
            &declaration("MMS200_Basic", &["ITNO"], &["MISSING"]),
            "PDS001_Header",
            "MMS200_Basic",
        )
        .expect("check");
        assert_eq!(outcome.status, "warned");
        assert_eq!(outcome.issues.len(), 1);
        assert_eq!(outcome.issues[0].kind, "missing_key");
        assert_eq!(outcome.issues[0].severity, "warn");
        assert_eq!(outcome.issues[0].field, "MISSING");
    }

    #[test]
    fn a_blank_child_key_is_a_warning_not_an_orphan() {
        let child = text_frame("ITNO", &[(3, "  ")]);
        let parent = text_frame("ITNO", &[(1, "A001")]);
        let outcome = evaluate_check(
            &child,
            &parent,
            &declaration("MMS200_Basic", &["ITNO"], &["ITNO"]),
            "MMS200_Fac",
            "MMS200_Basic",
        )
        .expect("check");
        assert_eq!(outcome.status, "warned");
        assert_eq!(outcome.orphan_rows, 0);
        assert_eq!(outcome.missing_key_rows, 1);
        assert_eq!(outcome.issues[0].row, Some(3));
        assert_eq!(outcome.issues[0].kind, "missing_key");
    }

    #[test]
    fn blank_parent_keys_are_ignored_with_a_warning() {
        let child = text_frame("ITNO", &[(1, "A001")]);
        let parent = text_frame("ITNO", &[(1, ""), (2, "A001")]);
        let outcome = evaluate_check(
            &child,
            &parent,
            &declaration("MMS200_Basic", &["ITNO"], &["ITNO"]),
            "MMS200_Fac",
            "MMS200_Basic",
        )
        .expect("check");
        assert_eq!(outcome.status, "warned");
        assert_eq!(outcome.matched_rows, 1);
        assert_eq!(outcome.issues.len(), 1);
        assert_eq!(outcome.issues[0].kind, "missing_key");
        assert_eq!(outcome.issues[0].row, None);
    }

    #[test]
    fn member_status_prefers_source_then_validation_health() {
        assert_eq!(member_status("none", None, false), "empty");
        assert_eq!(member_status("stale", None, false), "stale");
        assert_eq!(member_status("ok", None, false), "unvalidated");
        let summary = ValidationSummary {
            target_id: "MMS200_Fac".into(),
            target_label: "MMS200 · Item Facility".into(),
            entity: "ItemFacility".into(),
            metadata_source: "template".into(),
            metadata_snapshot_id: None,
            metadata_fetched_at: None,
            metadata_scope: None,
            metadata_error: None,
            rows: 1,
            mapped_fields: 2,
            required_fields: 2,
            required_mapped: 2,
            errors: 1,
            warnings: 0,
            notes: 0,
            total_issues: 1,
            blocking: true,
            recipe_changes: 0,
            recipe_removed: 0,
            recipe_skipped: 0,
            source_sha256: "abc".into(),
            plan_version: 0,
            mapping_version: 0,
            contract_hash: "hash".into(),
            conversions_hash: String::new(),
            company: None,
            division: None,
            customer_policy: None,
            validated_at: 1,
        };
        assert_eq!(member_status("ok", Some(&summary), false), "blocked");
        assert_eq!(member_status("ok", Some(&summary), true), "stale");
    }

    #[test]
    fn jobs_read_validated_parquet_and_keep_source_rows() {
        let folder =
            std::env::temp_dir().join(format!("m3-migration-test-{}", uuid::Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        let child_path = folder.join("child.parquet");
        let parent_path = folder.join("parent.parquet");
        let mut child = text_frame("ITNO", &[(11, "A001"), (12, "A999")]);
        let mut parent = text_frame("ITNO", &[(1, "A001")]);
        ParquetWriter::new(File::create(&child_path).expect("child file"))
            .finish(&mut child)
            .expect("child parquet");
        ParquetWriter::new(File::create(&parent_path).expect("parent file"))
            .finish(&mut parent)
            .expect("parent parquet");

        let report = run_job(CheckJob {
            child_run_id: "child-run".into(),
            child_target_id: "MMS200_Fac".into(),
            child_label: "MMS200 · Item Facility".into(),
            parent_run_id: "parent-run".into(),
            parent_target_id: "MMS200_Basic".into(),
            parent_label: "MMS200 · Item Basic".into(),
            declaration: declaration("MMS200_Basic", &["ITNO"], &["ITNO"]),
            child_path,
            parent_path,
        })
        .expect("report");
        assert_eq!(report.status, "failed");
        assert_eq!(report.checked_rows, 2);
        assert_eq!(report.orphan_rows, 1);
        assert_eq!(report.issues[0].row, Some(12));
        assert_eq!(report.parent_run_id.as_deref(), Some("parent-run"));
        fs::remove_dir_all(folder).expect("clean temp folder");
    }

    #[test]
    fn the_issue_cap_keeps_counts_but_stops_growing_the_file() {
        let mut issues = Vec::new();
        let mut truncated = false;
        for row in 0..(ISSUE_LIMIT + 5) {
            push_issue(
                &mut issues,
                &mut truncated,
                check_issue(
                    "orphan",
                    "error",
                    Some(row as i64),
                    "ITNO",
                    None,
                    "no parent".into(),
                    "MMS200_Fac",
                ),
            );
        }
        assert_eq!(issues.len(), ISSUE_LIMIT);
        assert!(truncated);
    }
}
