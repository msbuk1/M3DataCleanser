use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::adapter::{self, WorkerState};
use crate::conversion::{self, ConversionTable};
use crate::model::{ColumnInfo, PlanApplyResult, TraceStageMeta};
use crate::project::{Project, ProjectSnapshot, ProjectState, TargetRun};
use crate::source;
use crate::table_page;

const SCHEMA_VERSION: u32 = 1;
const PLAN_DIR: &str = "plans";
const CACHE_VERSION: u32 = 8;
const MAX_STEPS: usize = 200;

fn default_enabled() -> bool {
    true
}

fn default_params() -> Value {
    Value::Object(Map::new())
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PlanStep {
    #[serde(default)]
    pub id: String,
    pub op: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub column: Option<String>,
    #[serde(default = "default_params")]
    pub params: Value,
    #[serde(default = "default_enabled")]
    pub enabled: bool,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleansingPlan {
    #[serde(default = "default_schema")]
    pub schema_version: u32,
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub updated_at: u64,
    #[serde(default)]
    pub notes: String,
    #[serde(default)]
    pub steps: Vec<PlanStep>,
}

fn default_schema() -> u32 {
    SCHEMA_VERSION
}

impl Default for CleansingPlan {
    fn default() -> Self {
        Self {
            schema_version: SCHEMA_VERSION,
            version: 0,
            updated_at: 0,
            notes: String::new(),
            steps: Vec::new(),
        }
    }
}

#[derive(Debug, Serialize)]
pub struct PlanSaveResult {
    pub project: ProjectSnapshot,
    pub plan: CleansingPlan,
}

#[derive(Debug, Serialize)]
pub struct PlanPage {
    pub target_run_id: String,
    pub offset: u64,
    pub limit: u64,
    pub total_rows: u64,
    pub columns: Vec<ColumnInfo>,
    pub rows: Vec<Vec<Value>>,
}

#[derive(Debug, Serialize)]
pub struct PlanTracePage {
    pub target_run_id: String,
    pub column: String,
    pub offset: u64,
    pub limit: u64,
    pub total_rows: u64,
    pub columns: Vec<ColumnInfo>,
    pub rows: Vec<Vec<Value>>,
    pub stages: Vec<TraceStageMeta>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TraceMeta {
    #[serde(default)]
    version: u32,
    column: String,
    stages: Vec<TraceStageMeta>,
}

const TRACE_VERSION: u32 = 2;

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

fn plan_file(project: &Project, run_id: &str) -> PathBuf {
    project
        .folder()
        .join(PLAN_DIR)
        .join(format!("{run_id}.json"))
}

pub(crate) fn remove_plan(project: &Project, run_id: &str) -> Result<(), String> {
    let path = plan_file(project, run_id);
    if path.is_file() {
        fs::remove_file(&path)
            .map_err(|error| format!("Could not remove the cleansing plan: {error}"))?;
    }
    Ok(())
}

fn run_id_is_safe(run_id: &str) -> bool {
    !run_id.is_empty()
        && run_id.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '-' || character == '_'
        })
}

pub(crate) fn read_plan(project: &Project, run_id: &str) -> Result<CleansingPlan, String> {
    let path = plan_file(project, run_id);
    if !path.is_file() {
        return Ok(CleansingPlan::default());
    }
    let bytes =
        fs::read(&path).map_err(|error| format!("Could not read the cleansing plan: {error}"))?;
    let plan: CleansingPlan = serde_json::from_slice(&bytes)
        .map_err(|error| format!("The cleansing plan is invalid: {error}"))?;
    validate(plan)
}

fn write_plan(project: &Project, run_id: &str, plan: &CleansingPlan) -> Result<(), String> {
    let path = plan_file(project, run_id);
    let parent = path
        .parent()
        .ok_or_else(|| "The plan path has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the plan folder: {error}"))?;
    let bytes = serde_json::to_vec_pretty(plan)
        .map_err(|error| format!("Could not serialize the cleansing plan: {error}"))?;
    let temporary = parent.join(format!(".{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the cleansing plan: {error}"))?;
    if path.exists() {
        let _ = fs::remove_file(&path);
    }
    fs::rename(&temporary, &path)
        .map_err(|error| format!("Could not finish the cleansing plan: {error}"))
}

fn param<'a>(params: &'a Value, key: &str) -> Option<&'a Value> {
    params.as_object().and_then(|object| object.get(key))
}

fn param_string(params: &Value, key: &str) -> Result<Option<String>, String> {
    match param(params, key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::String(value)) => Ok(Some(value.clone())),
        Some(_) => Err(format!("Parameter {key} must be text.")),
    }
}

fn param_bool(params: &Value, key: &str) -> Result<Option<bool>, String> {
    match param(params, key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Bool(value)) => Ok(Some(*value)),
        Some(_) => Err(format!("Parameter {key} must be true or false.")),
    }
}

fn param_u64(params: &Value, key: &str) -> Result<Option<u64>, String> {
    match param(params, key) {
        None | Some(Value::Null) => Ok(None),
        Some(Value::Number(value)) => value
            .as_u64()
            .map(Some)
            .ok_or_else(|| format!("Parameter {key} must be a positive whole number.")),
        Some(_) => Err(format!("Parameter {key} must be a positive whole number.")),
    }
}

fn validate_step(mut step: PlanStep, index: usize) -> Result<PlanStep, String> {
    step.id = step.id.trim().to_owned();
    if step.id.is_empty() {
        step.id = format!("step-{}", Uuid::new_v4());
    }
    step.op = step.op.trim().to_lowercase();
    step.label = step.label.trim().to_owned();
    if step.label.is_empty() {
        step.label = step.op.clone();
    }
    step.note = step.note.trim().to_owned();
    step.column = step
        .column
        .map(|column| column.trim().to_uppercase())
        .filter(|column| !column.is_empty());
    if !step.params.is_object() {
        return Err(format!("Step {} parameters must be an object.", index + 1));
    }

    match step.op.as_str() {
        "trim" => {
            if let Some(mode) = param_string(&step.params, "mode")? {
                if !matches!(mode.as_str(), "both" | "leading" | "trailing" | "none") {
                    return Err(format!("Step {} has an unknown trim mode.", index + 1));
                }
            }
            let _ = param_bool(&step.params, "collapse_inner")?;
        }
        "change_case" => {
            if let Some(case) = param_string(&step.params, "case")? {
                if !matches!(case.as_str(), "upper" | "lower" | "title") {
                    return Err(format!("Step {} has an unknown letter case.", index + 1));
                }
            }
        }
        "find_replace" => {
            let find = param_string(&step.params, "find")?.unwrap_or_default();
            if find.is_empty() {
                return Err(format!("Step {} needs text to find.", index + 1));
            }
            let _ = param_bool(&step.params, "regex")?;
            let _ = param_bool(&step.params, "whole_cell")?;
            let _ = param_bool(&step.params, "case_sensitive")?;
        }
        "normalize_number" => {
            if let Some(output) = param_string(&step.params, "output_type")? {
                if !matches!(output.as_str(), "decimal" | "int") {
                    return Err(format!("Step {} has an unknown number output.", index + 1));
                }
            }
        }
        "normalize_date" => {
            let _ = param_bool(&step.params, "dayfirst")?;
        }
        "map_codes" => {
            if param_string(&step.params, "domain")?.is_none()
                && param_string(&step.params, "table_id")?.is_none()
            {
                return Err(format!("Step {} needs a code domain or table.", index + 1));
            }
        }
        "fill_defaults" | "fill" => {
            let value =
                param_string(&step.params, "fill_value")?.or(param_string(&step.params, "value")?);
            if value.is_none() {
                return Err(format!("Step {} needs a fill value.", index + 1));
            }
        }
        "truncate" => {
            let length = param_u64(&step.params, "length")?
                .ok_or_else(|| format!("Step {} needs a length.", index + 1))?;
            if length == 0 || length > 10_000 {
                return Err(format!(
                    "Step {} length must be between 1 and 10000.",
                    index + 1
                ));
            }
        }
        "pattern" => {
            if let Some(format) = param_string(&step.params, "format")? {
                if !matches!(format.as_str(), "digits" | "e164") {
                    return Err(format!("Step {} has an unknown pattern format.", index + 1));
                }
            }
        }
        "lookup" => {
            if param_string(&step.params, "table_id")?.is_none() {
                return Err(format!("Step {} needs a conversion table.", index + 1));
            }
            if let Some(policy) = param_string(&step.params, "unmapped")? {
                if !matches!(policy.as_str(), "keep" | "blank") {
                    return Err(format!(
                        "Step {} has an unknown unmapped policy.",
                        index + 1
                    ));
                }
            }
        }
        "drop_duplicates" => {
            if step.column.is_none() {
                let subset = param(&step.params, "subset");
                if subset
                    .and_then(Value::as_array)
                    .map(|values| values.is_empty())
                    .unwrap_or(true)
                {
                    return Err(format!(
                        "Step {} needs a column or subset to deduplicate.",
                        index + 1
                    ));
                }
            }
            if let Some(keep) = param_string(&step.params, "keep")? {
                if !matches!(keep.as_str(), "first" | "last") {
                    return Err(format!(
                        "Step {} has an unknown dedupe keep mode.",
                        index + 1
                    ));
                }
            }
        }
        other => {
            return Err(format!("Step {} has an unknown action: {other}", index + 1));
        }
    }

    let table_op = step.op == "drop_duplicates";
    if !table_op && step.column.is_none() {
        return Err(format!("Step {} needs a column.", index + 1));
    }
    Ok(step)
}

pub(crate) fn validate(plan: CleansingPlan) -> Result<CleansingPlan, String> {
    if plan.steps.len() > MAX_STEPS {
        return Err(format!("A plan can contain at most {MAX_STEPS} steps."));
    }
    let mut seen = std::collections::HashSet::new();
    let mut steps = Vec::with_capacity(plan.steps.len());
    for (index, step) in plan.steps.into_iter().enumerate() {
        let step = validate_step(step, index)?;
        if !seen.insert(step.id.clone()) {
            return Err(format!(
                "Step {} has a duplicate id: {}",
                index + 1,
                step.id
            ));
        }
        steps.push(step);
    }
    Ok(CleansingPlan {
        schema_version: SCHEMA_VERSION,
        version: plan.version,
        updated_at: plan.updated_at,
        notes: plan.notes,
        steps,
    })
}

fn run_from_state(state: &ProjectState, run_id: &str) -> Result<TargetRun, String> {
    let guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    project.target_run(run_id).cloned()
}

fn plan_and_tables(
    app: &AppHandle,
    state: &ProjectState,
    run_id: &str,
) -> Result<(CleansingPlan, Vec<ConversionTable>), String> {
    let guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    let plan = read_plan(project, run_id)?;
    let tables = conversion::workspace_tables(app, project)?;
    Ok((plan, tables))
}

fn cache_dir(app: &AppHandle, fingerprint: &str) -> Result<PathBuf, String> {
    Ok(crate::cache_dir(app)?
        .join("plans")
        .join(format!("v{CACHE_VERSION}"))
        .join(fingerprint))
}

fn fingerprint(
    source: &str,
    plan: &CleansingPlan,
    tables: &[ConversionTable],
) -> Result<String, String> {
    let payload = serde_json::json!({
        "source": source,
        "plan": plan,
        "tables": tables,
    });
    let bytes = serde_json::to_vec(&payload)
        .map_err(|error| format!("Could not fingerprint the plan: {error}"))?;
    Ok(sha256_hex(&bytes))
}

fn trace_key(column: &str) -> String {
    sha256_hex(column.as_bytes())[..16].to_owned()
}

fn trace_meta_path(cache: &Path, column: &str) -> PathBuf {
    cache.join(format!("trace-{}.json", trace_key(column)))
}

fn trace_path(cache: &Path, column: &str) -> PathBuf {
    cache.join(format!("trace-{}.parquet", trace_key(column)))
}

fn write_json(path: &Path, value: &impl Serialize) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("Could not serialize the plan cache: {error}"))?;
    let parent = path
        .parent()
        .ok_or_else(|| "The plan cache path has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the plan cache: {error}"))?;
    let temporary = parent.join(format!(".{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the plan cache: {error}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish the plan cache: {error}"))
}

#[tauri::command]
pub fn plan_get(
    project_state: State<'_, ProjectState>,
    target_run_id: String,
) -> Result<CleansingPlan, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    run_id_is_safe(&target_run_id)
        .then_some(())
        .ok_or_else(|| "That target run id is invalid.".to_string())?;
    project.target_run(&target_run_id)?;
    read_plan(project, &target_run_id)
}

#[tauri::command]
pub fn plan_save(
    project_state: State<'_, ProjectState>,
    target_run_id: String,
    plan: CleansingPlan,
) -> Result<PlanSaveResult, String> {
    let mut guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_mut().ok_or("No project is open.")?;
    if !run_id_is_safe(&target_run_id) {
        return Err("That target run id is invalid.".into());
    }
    project.target_run(&target_run_id)?;
    let existing = read_plan(project, &target_run_id)?;
    let normalized = validate(plan)?;
    let saved = CleansingPlan {
        schema_version: SCHEMA_VERSION,
        version: existing.version.saturating_add(1).max(1),
        updated_at: now_secs(),
        notes: normalized.notes,
        steps: normalized.steps,
    };
    write_plan(project, &target_run_id, &saved)?;
    project.set_run_status(&target_run_id, "in-progress")?;
    project.save()?;
    Ok(PlanSaveResult {
        project: project.snapshot(),
        plan: saved,
    })
}

pub(crate) async fn ensure_cleaned(
    app: &AppHandle,
    project_state: &ProjectState,
    workers: &WorkerState,
    target_run_id: &str,
) -> Result<(CleansingPlan, PlanApplyResult), String> {
    let run = run_from_state(project_state, target_run_id)?;
    let source = run
        .source
        .clone()
        .ok_or_else(|| "Add a source to this target first.".to_string())?;
    let (plan, tables) = plan_and_tables(app, project_state, target_run_id)?;
    let source_table = source::ready_table(app, workers, &source).await?;
    let fingerprint = fingerprint(&source.sha256, &plan, &tables)?;
    let directory = cache_dir(app, &fingerprint)?;
    let summary_path = directory.join("summary.json");
    let cleaned_path = directory.join("cleaned.parquet");
    let issues_path = directory.join("issues.parquet");

    if summary_path.is_file() && cleaned_path.is_file() {
        if let Ok(bytes) = fs::read(&summary_path) {
            if let Ok(mut cached) = serde_json::from_slice::<PlanApplyResult>(&bytes) {
                cached.table_path = cleaned_path.to_string_lossy().into_owned();
                cached.trace_path = None;
                cached.trace_stages.clear();
                return Ok((plan, cached));
            }
        }
    }

    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the plan cache: {error}"))?;
    let payload = serde_json::json!({
        "plan": &plan,
        "tables": &tables,
        "issues_path": issues_path.to_string_lossy(),
    });
    let result = adapter::apply_plan(app, workers, &source_table, &cleaned_path, payload).await?;
    let mut result = result;
    result.table_path = cleaned_path.to_string_lossy().into_owned();
    result.trace_path = None;
    result.trace_stages.clear();
    write_json(&summary_path, &result)?;
    Ok((plan, result))
}

#[tauri::command]
pub async fn plan_apply(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
    trace_column: Option<String>,
) -> Result<PlanApplyResult, String> {
    let run = run_from_state(&project_state, &target_run_id)?;
    let source = run
        .source
        .clone()
        .ok_or_else(|| "Add a source to this target first.".to_string())?;
    let (plan, tables) = plan_and_tables(&app, &project_state, &target_run_id)?;
    let source_table = source::ready_table(&app, &workers, &source).await?;
    let trace_column = trace_column
        .map(|column| column.trim().to_uppercase())
        .filter(|column| !column.is_empty());
    let fingerprint = fingerprint(&source.sha256, &plan, &tables)?;
    let directory = cache_dir(&app, &fingerprint)?;
    let summary_path = directory.join("summary.json");
    let cleaned_path = directory.join("cleaned.parquet");
    let issues_path = directory.join("issues.parquet");

    if summary_path.is_file() && cleaned_path.is_file() {
        if let Ok(bytes) = fs::read(&summary_path) {
            if let Ok(mut cached) = serde_json::from_slice::<PlanApplyResult>(&bytes) {
                cached.table_path = cleaned_path.to_string_lossy().into_owned();
                cached.trace_path = None;
                cached.trace_stages.clear();
                if let Some(column) = &trace_column {
                    let meta_path = trace_meta_path(&directory, column);
                    let table_path = trace_path(&directory, column);
                    if meta_path.is_file() && table_path.is_file() {
                        if let Ok(meta_bytes) = fs::read(&meta_path) {
                            if let Ok(meta) = serde_json::from_slice::<TraceMeta>(&meta_bytes) {
                                if meta.version == TRACE_VERSION {
                                    cached.trace_path =
                                        Some(table_path.to_string_lossy().into_owned());
                                    cached.trace_stages = meta.stages;
                                    return Ok(cached);
                                }
                            }
                        }
                    }
                } else {
                    return Ok(cached);
                }
            }
        }
    }

    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the plan cache: {error}"))?;
    let trace_table_path = trace_column
        .as_ref()
        .map(|column| trace_path(&directory, column));
    let mut payload = serde_json::json!({
        "plan": plan,
        "tables": tables,
        "issues_path": issues_path.to_string_lossy(),
    });
    if let Some(column) = &trace_column {
        payload["trace_column"] = Value::String(column.clone());
        payload["trace_path"] = Value::String(
            trace_table_path
                .as_ref()
                .expect("trace path")
                .to_string_lossy()
                .into_owned(),
        );
    }

    let result = adapter::apply_plan(&app, &workers, &source_table, &cleaned_path, payload).await?;
    let mut result = result;
    result.table_path = cleaned_path.to_string_lossy().into_owned();
    let mut cached = result.clone();
    cached.trace_path = None;
    cached.trace_stages.clear();
    write_json(&summary_path, &cached)?;

    if let (Some(column), Some(_)) = (&trace_column, &trace_table_path) {
        let meta = TraceMeta {
            version: TRACE_VERSION,
            column: column.clone(),
            stages: result.trace_stages.clone(),
        };
        let meta_path = trace_meta_path(&directory, column);
        write_json(&meta_path, &meta)?;
        result.trace_path = Some(
            trace_table_path
                .as_ref()
                .expect("trace path")
                .to_string_lossy()
                .into_owned(),
        );
    } else {
        result.trace_path = None;
        result.trace_stages.clear();
    }
    Ok(result)
}

fn plan_cache_paths(
    app: &AppHandle,
    state: &ProjectState,
    run_id: &str,
) -> Result<(CleansingPlan, PathBuf), String> {
    let run = run_from_state(state, run_id)?;
    let source = run
        .source
        .clone()
        .ok_or_else(|| "Add a source to this target first.".to_string())?;
    let (plan, tables) = plan_and_tables(app, state, run_id)?;
    let fingerprint = fingerprint(&source.sha256, &plan, &tables)?;
    Ok((plan, cache_dir(app, &fingerprint)?))
}

#[tauri::command]
pub async fn plan_page(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
    offset: u64,
    limit: u64,
) -> Result<PlanPage, String> {
    if limit == 0 {
        return Err("The page size must be at least one row.".into());
    }
    let limit = limit.min(500);
    let run = run_from_state(&project_state, &target_run_id)?;
    let source = run
        .source
        .clone()
        .ok_or_else(|| "Add a source to this target first.".to_string())?;
    // A source check here keeps stale sources from showing a cached plan table.
    let _source_table = source::ready_table(&app, &workers, &source).await?;
    let (_plan, directory) = plan_cache_paths(&app, &project_state, &target_run_id)?;
    let table_path = directory.join("cleaned.parquet");
    if !table_path.is_file() {
        return Err("Apply the cleansing plan before previewing the cleaned table.".into());
    }
    let page = tauri::async_runtime::spawn_blocking(move || {
        table_page::read_page(&table_path, offset, limit)
    })
    .await
    .map_err(|error| format!("Plan page task failed: {error}"))??;
    Ok(PlanPage {
        target_run_id,
        offset,
        limit,
        total_rows: page.total_rows,
        columns: page.columns,
        rows: page.rows,
    })
}

#[tauri::command]
pub async fn plan_trace_page(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
    column: String,
    offset: u64,
    limit: u64,
) -> Result<PlanTracePage, String> {
    if limit == 0 {
        return Err("The page size must be at least one row.".into());
    }
    let limit = limit.min(500);
    let column = column.trim().to_uppercase();
    let run = run_from_state(&project_state, &target_run_id)?;
    let source = run
        .source
        .clone()
        .ok_or_else(|| "Add a source to this target first.".to_string())?;
    let _source_table = source::ready_table(&app, &workers, &source).await?;
    let (_plan, directory) = plan_cache_paths(&app, &project_state, &target_run_id)?;
    let meta_path = trace_meta_path(&directory, &column);
    let table_path = trace_path(&directory, &column);
    if !meta_path.is_file() || !table_path.is_file() {
        return Err("Apply the plan with this column selected before viewing its trace.".into());
    }
    let meta_bytes = fs::read(&meta_path)
        .map_err(|error| format!("Could not read the trace metadata: {error}"))?;
    let meta: TraceMeta = serde_json::from_slice(&meta_bytes)
        .map_err(|error| format!("The trace metadata is invalid: {error}"))?;
    if meta.version != TRACE_VERSION {
        return Err("Apply the plan with this column selected before viewing its trace.".into());
    }
    let page = tauri::async_runtime::spawn_blocking(move || {
        table_page::read_page(&table_path, offset, limit)
    })
    .await
    .map_err(|error| format!("Trace page task failed: {error}"))??;
    Ok(PlanTracePage {
        target_run_id,
        column,
        offset,
        limit,
        total_rows: page.total_rows,
        columns: page.columns,
        rows: page.rows,
        stages: meta.stages,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::targets::TargetSummary;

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
        let folder = std::env::temp_dir().join(format!("m3-plan-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        folder
    }

    fn step(id: &str, op: &str, column: &str) -> PlanStep {
        PlanStep {
            id: id.into(),
            op: op.into(),
            label: format!("{op} {column}"),
            column: Some(column.into()),
            params: serde_json::json!({}),
            enabled: true,
            note: String::new(),
        }
    }

    #[test]
    fn plan_round_trip_keeps_order_and_version() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Plan test").expect("project");
        project.add_target(&target()).expect("target");
        let run_id = project.snapshot().manifest.target_runs[0].id.clone();

        let plan = validate(CleansingPlan {
            version: 0,
            steps: vec![
                step("s1", "trim", "DESC"),
                PlanStep {
                    params: serde_json::json!({"subset": ["ITNO"], "keep": "first"}),
                    ..step("s2", "drop_duplicates", "ITNO")
                },
                PlanStep {
                    params: serde_json::json!({"length": 40}),
                    ..step("s3", "truncate", "DESC")
                },
            ],
            ..CleansingPlan::default()
        })
        .expect("validate");
        write_plan(
            &project,
            &run_id,
            &CleansingPlan {
                version: 1,
                updated_at: now_secs(),
                steps: plan.steps,
                ..CleansingPlan::default()
            },
        )
        .expect("write");

        let loaded = read_plan(&project, &run_id).expect("read");
        assert_eq!(loaded.version, 1);
        assert_eq!(
            loaded
                .steps
                .iter()
                .map(|step| step.id.as_str())
                .collect::<Vec<_>>(),
            vec!["s1", "s2", "s3"]
        );
        assert_eq!(loaded.steps[1].column.as_deref(), Some("ITNO"));
        let canonical = fs::canonicalize(&folder).expect("canonical folder");
        assert!(plan_file(&project, &run_id).starts_with(canonical));
        fs::remove_dir_all(folder).expect("clean");
    }

    #[test]
    fn save_normalizes_ids_and_rejects_missing_columns() {
        let folder = temp_folder();
        let mut project = Project::create(&folder, "Plan validation").expect("project");
        project.add_target(&target()).expect("target");
        let _run_id = project.snapshot().manifest.target_runs[0].id.clone();
        let plan = CleansingPlan {
            steps: vec![PlanStep {
                id: String::new(),
                op: "trim".into(),
                label: String::new(),
                column: Some(" desc ".into()),
                params: serde_json::json!({"mode": "both"}),
                enabled: true,
                note: String::new(),
            }],
            ..CleansingPlan::default()
        };
        let saved = validate(plan).expect("valid plan");
        assert_eq!(saved.steps[0].column.as_deref(), Some("DESC"));
        assert!(!saved.steps[0].id.is_empty());
        assert_eq!(saved.steps[0].label, "trim");

        let error = validate(CleansingPlan {
            steps: vec![PlanStep {
                column: None,
                ..step("s1", "trim", "DESC")
            }],
            ..CleansingPlan::default()
        })
        .err()
        .expect("missing column");
        assert!(error.contains("needs a column"));
        fs::remove_dir_all(folder).expect("clean");
    }

    #[test]
    fn trim_accepts_no_edge_mode_and_rejects_unknown_mode() {
        let accepted = validate(CleansingPlan {
            steps: vec![PlanStep {
                params: serde_json::json!({"mode": "none", "collapse_inner": true}),
                ..step("s1", "trim", "DESC")
            }],
            ..CleansingPlan::default()
        });
        assert!(accepted.is_ok());

        let error = validate(CleansingPlan {
            steps: vec![PlanStep {
                params: serde_json::json!({"mode": "middle"}),
                ..step("s1", "trim", "DESC")
            }],
            ..CleansingPlan::default()
        })
        .err()
        .expect("unknown mode");
        assert!(error.contains("trim mode"));
    }

    #[test]
    fn duplicate_step_ids_are_rejected() {
        let error = validate(CleansingPlan {
            steps: vec![step("same", "trim", "DESC"), step("same", "trim", "ITNO")],
            ..CleansingPlan::default()
        })
        .err()
        .expect("duplicate ids");
        assert!(error.contains("duplicate id"));
    }

    #[test]
    fn lookup_steps_need_a_table_and_truncate_needs_a_length() {
        let lookup_error = validate(CleansingPlan {
            steps: vec![PlanStep {
                params: serde_json::json!({}),
                ..step("s1", "lookup", "COUNTRY")
            }],
            ..CleansingPlan::default()
        })
        .err()
        .expect("lookup table");
        assert!(lookup_error.contains("conversion table"));

        let truncate_error = validate(CleansingPlan {
            steps: vec![PlanStep {
                params: serde_json::json!({}),
                ..step("s1", "truncate", "DESC")
            }],
            ..CleansingPlan::default()
        })
        .err()
        .expect("truncate length");
        assert!(truncate_error.contains("length"));
    }

    #[test]
    fn fingerprint_changes_when_the_plan_changes() {
        let plan = CleansingPlan {
            steps: vec![step("s1", "trim", "DESC")],
            ..CleansingPlan::default()
        };
        let tables = Vec::new();
        let first = fingerprint("abc", &plan, &tables).expect("fingerprint");
        let mut changed = plan.clone();
        changed.steps[0].enabled = false;
        let second = fingerprint("abc", &changed, &tables).expect("fingerprint");
        assert_ne!(first, second);
    }

    #[test]
    fn run_and_plan_id_validation_rejects_path_traversal() {
        assert!(run_id_is_safe("24330a25-13c6-48ba-9aaa-0fe568cad5e3"));
        assert!(!run_id_is_safe("../project"));
        assert!(!run_id_is_safe("a/b"));
    }
}
