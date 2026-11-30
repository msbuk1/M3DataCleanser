//! Upload, verification, handoff, and explicit cleanup for approved EVS100 files.
//!
//! The app uploads only the exact approved CSV through the M3 BE Files API,
//! verifies it with a list call, and records a receipt. Replacement requires an
//! explicit confirmation. Cleanup is always a separate, explicit action; the
//! app never deletes a remote file when a project is closed or forgotten.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::Value;
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::approval::{self, ApprovalStatus, GenerationRecord};
use crate::connection::{self, ConnectionState, IonApiConfig};
use crate::project::{Project, ProjectSnapshot, ProjectState, TenantBinding};

const SCHEMA_VERSION: u32 = 1;
const FILE_IMPORT: &str = "FileImport";
const UPLOAD_RECEIPT: &str = "upload.json";
const CLEANUP_RECEIPT: &str = "cleanup.json";
const MAX_REMOTE_NAME_CHARS: usize = 50;
const TRIGGER_MODE: &str = "manual-evs100";

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn is_safe_file_name(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\'])
        && name.chars().count() <= MAX_REMOTE_NAME_CHARS
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The upload evidence path has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the upload evidence folder: {error}"))?;
    let temporary = parent.join(format!(".{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the upload receipt: {error}"))?;
    if path.exists() {
        fs::remove_file(path)
            .map_err(|error| format!("Could not replace the upload receipt: {error}"))?;
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish the upload receipt: {error}"))
}

fn write_json_atomic<T: Serialize>(path: &Path, value: &T) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(value)
        .map_err(|error| format!("Could not serialize the upload receipt: {error}"))?;
    write_atomic(path, &bytes)
}

fn read_json_optional<T: DeserializeOwned>(path: &Path) -> Result<Option<T>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let bytes =
        fs::read(path).map_err(|error| format!("Could not read the upload receipt: {error}"))?;
    let value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("The upload receipt is invalid: {error}"))?;
    Ok(Some(value))
}

/// Give each target run its own EVS100 load-file name while keeping the MI
/// program and transaction suffix that EVS100 expects.
pub(crate) fn remote_file_name(run_id: &str, generated: &str) -> Result<String, String> {
    if !is_safe_file_name(generated) {
        return Err("The generated EVS100 file name is invalid.".into());
    }
    let token: String = run_id
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .take(6)
        .collect();
    if token.chars().count() != 6 {
        return Err("The target run identifier is too short to form a unique upload name.".into());
    }
    let dot = generated
        .find('.')
        .ok_or_else(|| "The generated EVS100 file name has no transaction suffix.".to_string())?;
    let (stem, suffix) = generated.split_at(dot);
    let dash = stem
        .rfind('-')
        .ok_or_else(|| "The generated EVS100 file name has no MI program suffix.".to_string())?;
    let (free, program) = stem.split_at(dash);
    let fixed = format!("-{token}{program}{suffix}");
    let max_free = MAX_REMOTE_NAME_CHARS.saturating_sub(fixed.chars().count());
    if max_free <= 5 {
        return Err("The MI program and transaction leave no room for an upload file name.".into());
    }
    let mut name = if free.chars().count() > max_free {
        let mut trimmed: String = free.chars().take(max_free).collect();
        while trimmed.ends_with('-') {
            trimmed.pop();
        }
        format!("{trimmed}{fixed}")
    } else {
        format!("{free}{fixed}")
    };
    if name.chars().count() > MAX_REMOTE_NAME_CHARS {
        return Err("The run-based upload file name is too long.".into());
    }
    while name.ends_with('-') {
        name.pop();
    }
    if !is_safe_file_name(&name) {
        return Err("The run-based upload file name is invalid.".into());
    }
    Ok(name)
}

/// Parse the generated CSV just enough to prove it is UTF-8, has the approved
/// header, and still contains the approved number of records. The parser
/// understands quoted fields, including embedded newlines, so it can count
/// records without splitting on every line.
fn parse_csv_records(text: &str) -> Result<(Vec<String>, u64), String> {
    let mut header: Option<Vec<String>> = None;
    let mut records = 0u64;
    let mut fields: Vec<String> = Vec::new();
    let mut field = String::new();
    let mut in_quotes = false;
    let mut quote_closed = false;
    let mut chars = text.chars().peekable();

    while let Some(character) = chars.next() {
        match character {
            '"' => {
                if in_quotes {
                    if chars.peek() == Some(&'"') {
                        chars.next();
                        field.push('"');
                    } else {
                        in_quotes = false;
                        quote_closed = true;
                    }
                } else if field.is_empty() && !quote_closed {
                    in_quotes = true;
                } else {
                    return Err("The generated CSV has a misplaced quote.".into());
                }
            }
            ',' if !in_quotes => {
                fields.push(std::mem::take(&mut field));
                quote_closed = false;
            }
            '\n' if !in_quotes => {
                fields.push(std::mem::take(&mut field));
                quote_closed = false;
                if header.is_none() {
                    header = Some(std::mem::take(&mut fields));
                } else {
                    records = records
                        .checked_add(1)
                        .ok_or_else(|| "The generated CSV has too many records.".to_string())?;
                    fields.clear();
                }
            }
            '\r' if !in_quotes => {
                return Err("The generated CSV contains a bare carriage return.".into());
            }
            '\r' if in_quotes => field.push('\r'),
            character => {
                if quote_closed {
                    return Err("The generated CSV has text after a closing quote.".into());
                }
                field.push(character);
            }
        }
    }
    if in_quotes {
        return Err("The generated CSV has an unterminated quoted field.".into());
    }
    if !field.is_empty() || !fields.is_empty() {
        fields.push(field);
        if header.is_none() {
            header = Some(fields);
        } else {
            records += 1;
        }
    }
    let header = header.ok_or_else(|| "The generated CSV is empty.".to_string())?;
    if header.iter().any(|name| name == "src_row") {
        return Err("The generated CSV must not contain src_row.".into());
    }
    if header.iter().any(|name| name.trim().is_empty()) {
        return Err("The generated CSV has an empty field name.".into());
    }
    Ok((header, records))
}

fn validate_content(bytes: &[u8], generation: &GenerationRecord) -> Result<(), String> {
    if bytes.len() as u64 != generation.size_bytes {
        return Err(format!(
            "The generated EVS100 file is {} bytes; the approved size is {}.",
            bytes.len(),
            generation.size_bytes
        ));
    }
    if generation.size_bytes > approval::MAX_BYTES {
        return Err(format!(
            "The EVS100 file is {} bytes; the release limit is {}.",
            generation.size_bytes,
            approval::MAX_BYTES
        ));
    }
    if generation.rows > approval::MAX_ROWS {
        return Err(format!(
            "The EVS100 file has {} rows; the release limit is {}.",
            generation.rows,
            approval::MAX_ROWS
        ));
    }
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return Err("The generated EVS100 file starts with a UTF-8 byte-order mark.".into());
    }
    let text = std::str::from_utf8(bytes)
        .map_err(|_| "The generated EVS100 file is not valid UTF-8.".to_string())?;
    if text.contains('\0') {
        return Err("The generated EVS100 file contains a NUL byte.".into());
    }
    let (header, rows) = parse_csv_records(text)?;
    if header != generation.columns {
        return Err("The generated EVS100 header no longer matches the approval.".into());
    }
    if rows != generation.rows {
        return Err(format!(
            "The generated EVS100 file has {rows} rows; the approval covers {}.",
            generation.rows
        ));
    }
    Ok(())
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct RemoteFile {
    pub filename: String,
    #[serde(rename = "lastModified")]
    pub last_modified: i64,
    pub length: u64,
}

fn parse_remote_files(body: &[u8]) -> Result<Vec<RemoteFile>, String> {
    let value: Value = serde_json::from_slice(body)
        .map_err(|_| "The M3 BE file list returned a non-JSON response.".to_string())?;
    let items = match value {
        Value::Array(items) => items,
        Value::Object(mut object) => object
            .remove("files")
            .and_then(|files| files.as_array().cloned())
            .ok_or_else(|| "The M3 BE file list response is not an array.".to_string())?,
        _ => return Err("The M3 BE file list response is not an array.".into()),
    };
    items
        .into_iter()
        .map(|item| {
            serde_json::from_value::<RemoteFile>(item)
                .map_err(|_| "The M3 BE file list contains an invalid entry.".to_string())
        })
        .collect()
}

fn find_remote<'a>(files: &'a [RemoteFile], name: &str) -> Option<&'a RemoteFile> {
    files.iter().find(|file| file.filename == name)
}

fn find_remote_case_insensitive<'a>(files: &'a [RemoteFile], name: &str) -> Option<&'a RemoteFile> {
    files
        .iter()
        .find(|file| file.filename.eq_ignore_ascii_case(name))
}

fn response_detail(body: &[u8]) -> Option<String> {
    if body.is_empty() {
        return None;
    }
    if let Ok(value) = serde_json::from_slice::<Value>(body) {
        for key in ["message", "error_description", "title", "detail"] {
            if let Some(text) = value.get(key).and_then(Value::as_str) {
                if !text.trim().is_empty() {
                    return Some(text.trim().chars().take(300).collect());
                }
            }
        }
        if let Some(text) = value
            .get("error")
            .and_then(Value::as_object)
            .and_then(|error| error.get("message"))
            .and_then(Value::as_str)
        {
            if !text.trim().is_empty() {
                return Some(text.trim().chars().take(300).collect());
            }
        }
        if let Some(text) = value.get("error").and_then(Value::as_str) {
            if !text.trim().is_empty() {
                return Some(text.trim().chars().take(300).collect());
            }
        }
    }
    let text = String::from_utf8_lossy(body);
    let trimmed = text.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.chars().take(300).collect())
    }
}

fn file_api_error(status: u16, body: &[u8]) -> String {
    let detail = response_detail(body)
        .map(|detail| format!(" · {detail}"))
        .unwrap_or_default();
    match status {
        401 => "ION API rejected the token. Sign in again in Settings.".into(),
        403 => format!("ION API denied access to M3 BE file transfer. The account needs M3BE-FileAdmin on MvxFileTransfer; M3BE-FileViewer is read-only.{detail}"),
        404 => "The FileImport folder or file was not found in MvxFileTransfer.".into(),
        409 => "A file with the same name already exists in FileImport. Nothing was overwritten.".into(),
        429 => "The M3 BE file API rate limit was reached. Wait, then check the remote file list before retrying.".into(),
        500..=599 => format!("The M3 BE file API failed with HTTP {status}{detail}."),
        _ => format!("The M3 BE file API returned HTTP {status}{detail}."),
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum UploadOutcome {
    Verified,
    Conflict,
    UploadedUnverified,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct UploadReceipt {
    pub schema_version: u32,
    pub action: String,
    pub target_run_id: String,
    pub target_id: String,
    pub label: String,
    pub host: String,
    pub tenant: String,
    pub company: String,
    pub division: Option<String>,
    pub local_file_name: String,
    pub remote_file_name: String,
    pub sha256: String,
    pub size_bytes: u64,
    pub rows: u64,
    pub approved_by: String,
    pub approved_at: u64,
    pub operator: String,
    pub authenticated_as: String,
    pub execution_identity: String,
    pub trigger_mode: String,
    pub requested_at: u64,
    pub completed_at: u64,
    pub http_status: Option<u16>,
    pub list_metadata: Option<RemoteFile>,
    pub outcome: UploadOutcome,
    pub error: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "kebab-case")]
pub enum CleanupOutcome {
    Deleted,
    AlreadyAbsent,
    Unverified,
    Failed,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CleanupReceipt {
    pub schema_version: u32,
    pub action: String,
    pub target_run_id: String,
    pub target_id: String,
    pub label: String,
    pub host: String,
    pub tenant: String,
    pub company: String,
    pub division: Option<String>,
    pub remote_file_name: String,
    pub file_sha256: String,
    pub size_bytes: u64,
    pub rows: u64,
    pub approved_by: Option<String>,
    pub approved_at: Option<u64>,
    pub operator: String,
    pub authenticated_as: String,
    pub execution_identity: String,
    pub trigger_mode: String,
    pub requested_at: u64,
    pub completed_at: u64,
    pub http_status: Option<u16>,
    pub list_metadata: Option<RemoteFile>,
    pub still_listed: bool,
    pub outcome: CleanupOutcome,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct UploadStatus {
    pub target_run_id: String,
    pub target_id: String,
    pub label: String,
    pub approval_status: String,
    pub approved: bool,
    pub can_upload: bool,
    pub can_replace: bool,
    pub can_cleanup: bool,
    pub blockers: Vec<String>,
    pub remote_state: String,
    pub remote_file_name: Option<String>,
    pub cleanup_file_name: Option<String>,
    pub local_file_name: Option<String>,
    pub local_file_path: Option<String>,
    pub sha256: Option<String>,
    pub size_bytes: Option<u64>,
    pub rows: Option<u64>,
    pub host: Option<String>,
    pub tenant: Option<String>,
    pub company: Option<String>,
    pub division: Option<String>,
    pub approved_by: Option<String>,
    pub approved_at: Option<u64>,
    pub authenticated_as: Option<String>,
    pub execution_identity: Option<String>,
    pub trigger_mode: String,
    pub upload: Option<UploadReceipt>,
    pub cleanup: Option<CleanupReceipt>,
}

#[derive(Debug, Serialize)]
pub struct UploadResult {
    pub project: ProjectSnapshot,
    pub approval: ApprovalStatus,
    pub upload: UploadStatus,
    pub receipt: UploadReceipt,
}

#[derive(Debug, Serialize)]
pub struct CleanupResult {
    pub project: ProjectSnapshot,
    pub approval: ApprovalStatus,
    pub upload: UploadStatus,
    pub receipt: CleanupReceipt,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RemoteCheckResult {
    pub target_run_id: String,
    pub remote_file_name: String,
    pub checked_at: u64,
    pub exists: bool,
    pub file: Option<RemoteFile>,
    pub list_count: usize,
    pub http_status: Option<u16>,
    pub error: Option<String>,
}

struct FileListResponse {
    http_status: u16,
    files: Vec<RemoteFile>,
    error: Option<String>,
}

async fn list_file_import(
    state: &ConnectionState,
    config: &IonApiConfig,
) -> Result<FileListResponse, String> {
    let url = connection::file_api_url(config, "files", &[FILE_IMPORT])?;
    let response = connection::ion_http(state, reqwest::Method::GET, url, None, None).await?;
    if response.status != 200 {
        return Ok(FileListResponse {
            http_status: response.status,
            files: Vec::new(),
            error: Some(file_api_error(response.status, &response.body)),
        });
    }
    match parse_remote_files(&response.body) {
        Ok(files) => Ok(FileListResponse {
            http_status: 200,
            files,
            error: None,
        }),
        Err(error) => Ok(FileListResponse {
            http_status: 200,
            files: Vec::new(),
            error: Some(error),
        }),
    }
}

async fn send_file(
    state: &ConnectionState,
    config: &IonApiConfig,
    method: reqwest::Method,
    remote_name: &str,
    bytes: Vec<u8>,
) -> Result<connection::IonHttpResponse, String> {
    let url = connection::file_api_url(config, "file", &[FILE_IMPORT, remote_name])?;
    connection::ion_http(state, method, url, Some(bytes), Some("text/csv")).await
}

fn ensure_scope(host: &str, tenant: &str, binding: &TenantBinding) -> Result<(), String> {
    if !host
        .trim_end_matches('/')
        .eq_ignore_ascii_case(binding.host.trim_end_matches('/'))
        || !tenant.eq_ignore_ascii_case(&binding.tenant)
    {
        return Err(format!(
            "The loaded .ionapi belongs to {} / {}, but the project is bound to {} / {}. Load the matching credential or rebind the project.",
            host, tenant, binding.host, binding.tenant
        ));
    }
    Ok(())
}

fn clean_text(value: Option<String>) -> Option<String> {
    value
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
}

fn remote_state(
    generation: Option<&GenerationRecord>,
    upload: Option<&UploadReceipt>,
    cleanup: Option<&CleanupReceipt>,
) -> &'static str {
    if let Some(cleanup) = cleanup {
        let newer = upload.is_none_or(|upload| cleanup.completed_at >= upload.completed_at);
        if newer {
            return match cleanup.outcome {
                CleanupOutcome::Deleted | CleanupOutcome::AlreadyAbsent => "cleaned",
                CleanupOutcome::Unverified | CleanupOutcome::Failed => "cleanup-unverified",
            };
        }
    }
    match upload {
        None => "none",
        Some(upload) => match upload.outcome {
            UploadOutcome::Verified => {
                if generation.is_some_and(|generation| generation.sha256 != upload.sha256) {
                    "conflict"
                } else {
                    "verified"
                }
            }
            UploadOutcome::Conflict => "conflict",
            UploadOutcome::UploadedUnverified => "unverified",
            UploadOutcome::Failed => {
                if upload.http_status.is_some() {
                    "failed"
                } else {
                    "unverified"
                }
            }
        },
    }
}

fn build_status(
    app: &AppHandle,
    project: &Project,
    target_run_id: &str,
    connection: &ConnectionState,
) -> Result<UploadStatus, String> {
    let authenticated_as = connection.authenticated_user();
    let approval = approval::status_for(app, project, target_run_id, authenticated_as.clone())?;
    let run = project.target_run(target_run_id)?.clone();
    let binding = project.binding().cloned();
    let evidence = project.evidence_dir().join(target_run_id);
    let upload: Option<UploadReceipt> = read_json_optional(&evidence.join(UPLOAD_RECEIPT))?;
    let cleanup: Option<CleanupReceipt> = read_json_optional(&evidence.join(CLEANUP_RECEIPT))?;
    let generation = approval.generation.clone();
    let remote_name = generation
        .as_ref()
        .and_then(|generation| remote_file_name(&run.id, &generation.file_name).ok());
    let cleanup_name = upload
        .as_ref()
        .map(|receipt| receipt.remote_file_name.clone())
        .or_else(|| remote_name.clone());
    let name_changed = upload.as_ref().is_some_and(|receipt| {
        remote_name
            .as_ref()
            .is_some_and(|name| receipt.remote_file_name != *name)
    });
    let summary = connection.summary();
    let scope_ok = match (&binding, &summary) {
        (Some(binding), Some(summary)) => {
            binding
                .host
                .trim_end_matches('/')
                .eq_ignore_ascii_case(summary.host.trim_end_matches('/'))
                && binding.tenant.eq_ignore_ascii_case(&summary.tenant)
        }
        _ => false,
    };
    let remote_state = remote_state(generation.as_ref(), upload.as_ref(), cleanup.as_ref());
    let approved = approval.status == "approved";

    let mut blockers = Vec::new();
    if !approved {
        blockers.push("Approve the current generated file before uploading.".into());
        for blocker in &approval.approval_blockers {
            blockers.push(blocker.clone());
        }
    }
    if authenticated_as.is_none() {
        blockers.push("Sign in with ION API in Settings before uploading.".into());
    }
    match (&binding, &summary) {
        (None, _) => {
            blockers.push("Bind the project to a tenant and company before uploading.".into())
        }
        (Some(_), None) => {
            blockers.push("Load the tenant .ionapi file in Settings before uploading.".into())
        }
        (Some(binding), Some(summary)) if !scope_ok => blockers.push(format!(
            "The loaded .ionapi belongs to {} / {}, but the project is bound to {} / {}. Load the matching credential.",
            summary.host, summary.tenant, binding.host, binding.tenant
        )),
        _ => {}
    }
    if remote_name.is_none() {
        blockers.push("The run does not have a readable EVS100 file name.".into());
    }
    let name_changed_active = name_changed && remote_state != "cleaned";
    if name_changed_active {
        blockers.push(
            "The previous upload used a different remote file name. Clean it up before uploading again."
                .into(),
        );
    }
    match remote_state {
        "verified" => blockers.push(
            "This exact file is already verified in FileImport. Check the remote file, then clean it up before uploading again."
                .into(),
        ),
        "conflict" => blockers.push(
            "A file with the same name is already remote. Replace it explicitly or clean it up before uploading."
                .into(),
        ),
        "unverified" | "cleanup-unverified" => blockers.push(
            "The last transfer was not verified. Check the remote file before retrying.".into(),
        ),
        _ => {}
    }
    let mut seen = BTreeSet::new();
    blockers.retain(|blocker| seen.insert(blocker.clone()));

    let identity_ok = authenticated_as.is_some() && binding.is_some() && scope_ok;
    let can_upload = approved
        && identity_ok
        && remote_name.is_some()
        && !name_changed_active
        && matches!(remote_state, "none" | "cleaned" | "failed");
    let can_replace = approved
        && identity_ok
        && remote_name.is_some()
        && !name_changed_active
        && matches!(
            remote_state,
            "conflict" | "unverified" | "cleanup-unverified"
        );
    let can_cleanup = identity_ok
        && cleanup_name.is_some()
        && (generation.is_some() || upload.is_some())
        && remote_state != "cleaned";

    Ok(UploadStatus {
        target_run_id: run.id,
        target_id: run.target_id,
        label: run.label,
        approval_status: approval.status,
        approved,
        can_upload,
        can_replace,
        can_cleanup,
        blockers,
        remote_state: remote_state.into(),
        remote_file_name: remote_name,
        cleanup_file_name: cleanup_name,
        local_file_name: generation
            .as_ref()
            .map(|generation| generation.file_name.clone()),
        local_file_path: approval.file_path,
        sha256: generation
            .as_ref()
            .map(|generation| generation.sha256.clone()),
        size_bytes: generation.as_ref().map(|generation| generation.size_bytes),
        rows: generation.as_ref().map(|generation| generation.rows),
        host: binding.as_ref().map(|binding| binding.host.clone()),
        tenant: binding.as_ref().map(|binding| binding.tenant.clone()),
        company: binding.as_ref().map(|binding| binding.company.clone()),
        division: run.division,
        approved_by: approval
            .approval
            .as_ref()
            .map(|approval| approval.approver.clone()),
        approved_at: approval
            .approval
            .as_ref()
            .map(|approval| approval.approved_at),
        execution_identity: authenticated_as.clone(),
        authenticated_as,
        trigger_mode: TRIGGER_MODE.into(),
        upload,
        cleanup,
    })
}

#[tauri::command]
pub fn upload_status(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_run_id: String,
) -> Result<UploadStatus, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    build_status(&app, project, &target_run_id, &connection_state)
}

#[tauri::command]
pub async fn upload_check(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_run_id: String,
) -> Result<RemoteCheckResult, String> {
    let (run, generation, binding, upload, evidence) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let status = approval::status_for(
            &app,
            project,
            &target_run_id,
            connection_state.authenticated_user(),
        )?;
        let run = project.target_run(&target_run_id)?.clone();
        let generation = status.generation.ok_or_else(|| {
            "Generate the EVS100 CSV before checking the remote file.".to_string()
        })?;
        let binding = project.binding().cloned().ok_or_else(|| {
            "Bind the project to a tenant and company before checking the remote file.".to_string()
        })?;
        let evidence = project.evidence_dir().join(&target_run_id);
        let upload: Option<UploadReceipt> = read_json_optional(&evidence.join(UPLOAD_RECEIPT))?;
        (run, generation, binding, upload, evidence)
    };
    let (host, tenant) = connection::loaded_scope(&connection_state)?;
    ensure_scope(&host, &tenant, &binding)?;
    let remote_name = upload
        .as_ref()
        .map(|receipt| receipt.remote_file_name.clone())
        .unwrap_or(remote_file_name(&run.id, &generation.file_name)?);
    let config = connection::loaded_config(&connection_state)?;
    let (exists, file, list_count, http_status, error) = match list_file_import(
        &connection_state,
        &config,
    )
    .await
    {
        Ok(list) if list.error.is_none() => {
            if let Some(near) = find_remote_case_insensitive(&list.files, &remote_name) {
                if near.filename != remote_name {
                    (
                        false,
                        None,
                        list.files.len(),
                        Some(list.http_status),
                        Some(format!(
                            "FileImport lists {} instead of {}. Resolve the case difference before uploading.",
                            near.filename, remote_name
                        )),
                    )
                } else {
                    (
                        true,
                        Some(near.clone()),
                        list.files.len(),
                        Some(list.http_status),
                        None,
                    )
                }
            } else {
                (false, None, list.files.len(), Some(list.http_status), None)
            }
        }
        Ok(list) => (
            false,
            None,
            list.files.len(),
            Some(list.http_status),
            list.error,
        ),
        Err(error) => (false, None, 0, None, Some(error)),
    };
    let result = RemoteCheckResult {
        target_run_id: run.id,
        remote_file_name: remote_name,
        checked_at: now_secs(),
        exists,
        file,
        list_count,
        http_status,
        error,
    };
    write_json_atomic(&evidence.join("remote-check.json"), &result)?;
    Ok(result)
}

fn receipt_base(
    approved: &approval::ApprovedFile,
    remote_name: &str,
    authenticated_as: &str,
    operator: String,
    requested_at: u64,
) -> UploadReceipt {
    UploadReceipt {
        schema_version: SCHEMA_VERSION,
        action: "upload".into(),
        target_run_id: approved.run.id.clone(),
        target_id: approved.generation.target_id.clone(),
        label: approved.run.label.clone(),
        host: approved.binding.host.clone(),
        tenant: approved.binding.tenant.clone(),
        company: approved.binding.company.clone(),
        division: approved.run.division.clone(),
        local_file_name: approved.generation.file_name.clone(),
        remote_file_name: remote_name.to_owned(),
        sha256: approved.generation.sha256.clone(),
        size_bytes: approved.generation.size_bytes,
        rows: approved.generation.rows,
        approved_by: approved.approval.approver.clone(),
        approved_at: approved.approval.approved_at,
        operator,
        authenticated_as: authenticated_as.to_owned(),
        execution_identity: authenticated_as.to_owned(),
        trigger_mode: TRIGGER_MODE.into(),
        requested_at,
        completed_at: 0,
        http_status: None,
        list_metadata: None,
        outcome: UploadOutcome::Failed,
        error: None,
    }
}

#[tauri::command]
pub async fn upload_file(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_run_id: String,
    operator: Option<String>,
) -> Result<UploadResult, String> {
    let (approved, evidence, bytes) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let approved = approval::approved_file(&app, project, &target_run_id)?;
        let evidence = project.evidence_dir().join(&target_run_id);
        let bytes = fs::read(&approved.file_path)
            .map_err(|error| format!("Could not read the approved EVS100 file: {error}"))?;
        (approved, evidence, bytes)
    };
    let (host, tenant) = connection::loaded_scope(&connection_state)?;
    ensure_scope(&host, &tenant, &approved.binding)?;
    let authenticated_as = connection_state
        .authenticated_user()
        .ok_or_else(|| "Sign in with ION API in Settings before uploading.".to_string())?;
    let operator = clean_text(operator).unwrap_or_else(|| authenticated_as.clone());
    validate_content(&bytes, &approved.generation)?;
    let remote_name = remote_file_name(&approved.run.id, &approved.generation.file_name)?;
    let requested_at = now_secs();
    let mut receipt = receipt_base(
        &approved,
        &remote_name,
        &authenticated_as,
        operator,
        requested_at,
    );
    let config = connection::loaded_config(&connection_state)?;

    match send_file(
        &connection_state,
        &config,
        reqwest::Method::POST,
        &remote_name,
        bytes,
    )
    .await
    {
        Ok(response) => {
            receipt.http_status = Some(response.status);
            match response.status {
                201 => match list_file_import(&connection_state, &config).await {
                    Ok(list) if list.error.is_none() => {
                        match find_remote(&list.files, &remote_name) {
                            Some(file) if file.length == approved.generation.size_bytes => {
                                receipt.list_metadata = Some(file.clone());
                                receipt.outcome = UploadOutcome::Verified;
                            }
                            Some(file) => {
                                receipt.list_metadata = Some(file.clone());
                                receipt.outcome = UploadOutcome::UploadedUnverified;
                                receipt.error = Some(format!(
                                    "The remote file is {} bytes; the approved size is {}.",
                                    file.length, approved.generation.size_bytes
                                ));
                            }
                            None => {
                                receipt.outcome = UploadOutcome::UploadedUnverified;
                                receipt.error = Some(
                                "The upload returned HTTP 201, but the file is not listed in FileImport yet. Check the remote file before retrying."
                                    .into(),
                            );
                            }
                        }
                    }
                    Ok(list) => {
                        receipt.outcome = UploadOutcome::UploadedUnverified;
                        receipt.error = Some(format!(
                            "The upload returned HTTP 201, but verification failed: {}",
                            list.error.unwrap_or_else(|| "unknown list error".into())
                        ));
                    }
                    Err(error) => {
                        receipt.outcome = UploadOutcome::UploadedUnverified;
                        receipt.error = Some(format!(
                            "The upload returned HTTP 201, but verification failed: {error}"
                        ));
                    }
                },
                409 => {
                    receipt.outcome = UploadOutcome::Conflict;
                    receipt.error = Some(file_api_error(409, &response.body));
                    if let Ok(list) = list_file_import(&connection_state, &config).await {
                        if list.error.is_none() {
                            receipt.list_metadata = find_remote(&list.files, &remote_name).cloned();
                        }
                    }
                }
                status if status == 408 || (500..=599).contains(&status) => {
                    receipt.outcome = UploadOutcome::UploadedUnverified;
                    receipt.error = Some(format!(
                        "{} Check the remote file before retrying.",
                        file_api_error(status, &response.body)
                    ));
                }
                status => {
                    receipt.outcome = UploadOutcome::Failed;
                    receipt.error = Some(file_api_error(status, &response.body));
                }
            }
        }
        Err(error) => {
            receipt.outcome = UploadOutcome::UploadedUnverified;
            receipt.error = Some(format!(
                "The upload did not receive an HTTP response. Check the remote file before retrying: {error}"
            ));
        }
    }
    receipt.completed_at = now_secs();
    write_json_atomic(&evidence.join(UPLOAD_RECEIPT), &receipt).map_err(|error| {
        format!(
            "The upload finished as {:?}, but the receipt could not be written: {error}",
            receipt.outcome
        )
    })?;

    let (project_snapshot, approval_status, upload_status) = {
        let mut guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_mut().ok_or("No project is open.")?;
        if receipt.outcome == UploadOutcome::Verified {
            project.set_run_status(&target_run_id, "uploaded")?;
            project.save()?;
        }
        let snapshot = project.snapshot();
        let approval_status = approval::status_for(
            &app,
            project,
            &target_run_id,
            Some(authenticated_as.clone()),
        )?;
        let upload_status = build_status(&app, project, &target_run_id, &connection_state)?;
        (snapshot, approval_status, upload_status)
    };
    Ok(UploadResult {
        project: project_snapshot,
        approval: approval_status,
        upload: upload_status,
        receipt,
    })
}

#[tauri::command]
pub async fn upload_replace(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_run_id: String,
    confirm_file_name: String,
    confirm_replace: bool,
    operator: Option<String>,
) -> Result<UploadResult, String> {
    if !confirm_replace {
        return Err(
            "Replacing a remote file needs explicit confirmation. Nothing was overwritten.".into(),
        );
    }
    let (approved, evidence, bytes) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let approved = approval::approved_file(&app, project, &target_run_id)?;
        let evidence = project.evidence_dir().join(&target_run_id);
        let bytes = fs::read(&approved.file_path)
            .map_err(|error| format!("Could not read the approved EVS100 file: {error}"))?;
        (approved, evidence, bytes)
    };
    let (host, tenant) = connection::loaded_scope(&connection_state)?;
    ensure_scope(&host, &tenant, &approved.binding)?;
    let authenticated_as = connection_state.authenticated_user().ok_or_else(|| {
        "Sign in with ION API in Settings before replacing a remote file.".to_string()
    })?;
    let remote_name = remote_file_name(&approved.run.id, &approved.generation.file_name)?;
    if confirm_file_name.trim() != remote_name {
        return Err(format!(
            "Type the exact remote file name to replace it: {remote_name}"
        ));
    }
    validate_content(&bytes, &approved.generation)?;
    let config = connection::loaded_config(&connection_state)?;
    let before = list_file_import(&connection_state, &config).await?;
    if let Some(error) = before.error {
        return Err(error);
    }
    if find_remote(&before.files, &remote_name).is_none() {
        return Err("The remote file is no longer listed. Upload it instead of replacing.".into());
    }

    let operator = clean_text(operator).unwrap_or_else(|| authenticated_as.clone());
    let requested_at = now_secs();
    let mut receipt = receipt_base(
        &approved,
        &remote_name,
        &authenticated_as,
        operator,
        requested_at,
    );
    receipt.action = "replace".into();

    match send_file(
        &connection_state,
        &config,
        reqwest::Method::PUT,
        &remote_name,
        bytes,
    )
    .await
    {
        Ok(response) => {
            receipt.http_status = Some(response.status);
            match response.status {
                201 => match list_file_import(&connection_state, &config).await {
                    Ok(list) if list.error.is_none() => {
                        match find_remote(&list.files, &remote_name) {
                            Some(file) if file.length == approved.generation.size_bytes => {
                                receipt.list_metadata = Some(file.clone());
                                receipt.outcome = UploadOutcome::Verified;
                            }
                            Some(file) => {
                                receipt.list_metadata = Some(file.clone());
                                receipt.outcome = UploadOutcome::UploadedUnverified;
                                receipt.error = Some(format!(
                                    "The replaced file is {} bytes; the approved size is {}.",
                                    file.length, approved.generation.size_bytes
                                ));
                            }
                            None => {
                                receipt.outcome = UploadOutcome::UploadedUnverified;
                                receipt.error = Some(
                                "The replace returned HTTP 201, but the file is not listed in FileImport yet. Check the remote file before retrying."
                                    .into(),
                            );
                            }
                        }
                    }
                    Ok(list) => {
                        receipt.outcome = UploadOutcome::UploadedUnverified;
                        receipt.error = Some(format!(
                            "The replace returned HTTP 201, but verification failed: {}",
                            list.error.unwrap_or_else(|| "unknown list error".into())
                        ));
                    }
                    Err(error) => {
                        receipt.outcome = UploadOutcome::UploadedUnverified;
                        receipt.error = Some(format!(
                            "The replace returned HTTP 201, but verification failed: {error}"
                        ));
                    }
                },
                status if status == 408 || (500..=599).contains(&status) => {
                    receipt.outcome = UploadOutcome::UploadedUnverified;
                    receipt.error = Some(format!(
                        "{} Check the remote file before retrying.",
                        file_api_error(status, &response.body)
                    ));
                }
                status => {
                    receipt.outcome = UploadOutcome::Failed;
                    receipt.error = Some(file_api_error(status, &response.body));
                }
            }
        }
        Err(error) => {
            receipt.outcome = UploadOutcome::UploadedUnverified;
            receipt.error = Some(format!(
                "The replace did not receive an HTTP response. Check the remote file before retrying: {error}"
            ));
        }
    }
    receipt.completed_at = now_secs();
    write_json_atomic(&evidence.join(UPLOAD_RECEIPT), &receipt).map_err(|error| {
        format!(
            "The replace finished as {:?}, but the receipt could not be written: {error}",
            receipt.outcome
        )
    })?;

    let (project_snapshot, approval_status, upload_status) = {
        let mut guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_mut().ok_or("No project is open.")?;
        if receipt.outcome == UploadOutcome::Verified {
            project.set_run_status(&target_run_id, "uploaded")?;
            project.save()?;
        }
        let snapshot = project.snapshot();
        let approval_status = approval::status_for(
            &app,
            project,
            &target_run_id,
            Some(authenticated_as.clone()),
        )?;
        let upload_status = build_status(&app, project, &target_run_id, &connection_state)?;
        (snapshot, approval_status, upload_status)
    };
    Ok(UploadResult {
        project: project_snapshot,
        approval: approval_status,
        upload: upload_status,
        receipt,
    })
}

#[tauri::command]
pub async fn upload_cleanup(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_run_id: String,
    confirm_file_name: String,
    operator: Option<String>,
) -> Result<CleanupResult, String> {
    let (run, generation, approval_record, binding, evidence, upload_receipt) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let run = project.target_run(&target_run_id)?.clone();
        let status = approval::status_for(
            &app,
            project,
            &target_run_id,
            connection_state.authenticated_user(),
        )
        .ok();
        let generation = status.as_ref().and_then(|status| status.generation.clone());
        let approval_record = status.as_ref().and_then(|status| status.approval.clone());
        let binding = project.binding().cloned().ok_or_else(|| {
            "Bind the project to a tenant and company before cleaning up.".to_string()
        })?;
        let evidence = project.evidence_dir().join(&target_run_id);
        let upload: Option<UploadReceipt> = read_json_optional(&evidence.join(UPLOAD_RECEIPT))?;
        (run, generation, approval_record, binding, evidence, upload)
    };
    let (host, tenant) = connection::loaded_scope(&connection_state)?;
    ensure_scope(&host, &tenant, &binding)?;
    let authenticated_as = connection_state
        .authenticated_user()
        .ok_or_else(|| "Sign in with ION API in Settings before cleaning up.".to_string())?;
    let remote_name = upload_receipt
        .as_ref()
        .map(|receipt| receipt.remote_file_name.clone())
        .or_else(|| {
            generation
                .as_ref()
                .and_then(|generation| remote_file_name(&run.id, &generation.file_name).ok())
        })
        .ok_or_else(|| {
            "There is no recorded remote file name for this run. Upload the EVS100 file first."
                .to_string()
        })?;
    if confirm_file_name.trim() != remote_name {
        return Err(format!(
            "Type the exact remote file name to delete it: {remote_name}"
        ));
    }
    let file_sha256 = upload_receipt
        .as_ref()
        .map(|receipt| receipt.sha256.clone())
        .or_else(|| {
            generation
                .as_ref()
                .map(|generation| generation.sha256.clone())
        })
        .unwrap_or_default();
    let size_bytes = upload_receipt
        .as_ref()
        .map(|receipt| receipt.size_bytes)
        .or_else(|| generation.as_ref().map(|generation| generation.size_bytes))
        .unwrap_or_default();
    let rows = upload_receipt
        .as_ref()
        .map(|receipt| receipt.rows)
        .or_else(|| generation.as_ref().map(|generation| generation.rows))
        .unwrap_or_default();
    let operator = clean_text(operator).unwrap_or_else(|| authenticated_as.clone());
    let requested_at = now_secs();
    let mut receipt = CleanupReceipt {
        schema_version: SCHEMA_VERSION,
        action: "cleanup".into(),
        target_run_id: run.id.clone(),
        target_id: run.target_id.clone(),
        label: run.label.clone(),
        host: binding.host.clone(),
        tenant: binding.tenant.clone(),
        company: binding.company.clone(),
        division: run.division.clone(),
        remote_file_name: remote_name.clone(),
        file_sha256,
        size_bytes,
        rows,
        approved_by: upload_receipt
            .as_ref()
            .map(|receipt| receipt.approved_by.clone())
            .or_else(|| {
                approval_record
                    .as_ref()
                    .map(|approval| approval.approver.clone())
            }),
        approved_at: upload_receipt
            .as_ref()
            .map(|receipt| receipt.approved_at)
            .or_else(|| {
                approval_record
                    .as_ref()
                    .map(|approval| approval.approved_at)
            }),
        operator,
        authenticated_as: authenticated_as.clone(),
        execution_identity: authenticated_as.clone(),
        trigger_mode: TRIGGER_MODE.into(),
        requested_at,
        completed_at: 0,
        http_status: None,
        list_metadata: None,
        still_listed: false,
        outcome: CleanupOutcome::Failed,
        error: None,
    };
    let config = connection::loaded_config(&connection_state)?;

    match list_file_import(&connection_state, &config).await {
        Ok(list) if list.error.is_none() => {
            let before = find_remote(&list.files, &remote_name).cloned();
            receipt.list_metadata = before.clone();
            if before.is_none() {
                receipt.http_status = Some(list.http_status);
                receipt.outcome = CleanupOutcome::AlreadyAbsent;
            } else {
                match connection::file_api_url(&config, "file", &[FILE_IMPORT, &remote_name]) {
                    Ok(url) => match connection::ion_http(
                        &connection_state,
                        reqwest::Method::DELETE,
                        url,
                        None,
                        None,
                    )
                    .await
                    {
                        Ok(response) => {
                            receipt.http_status = Some(response.status);
                            match response.status {
                                200 | 204 | 404 => {
                                    match list_file_import(&connection_state, &config).await {
                                        Ok(after) if after.error.is_none() => {
                                            let still =
                                                find_remote(&after.files, &remote_name).cloned();
                                            receipt.still_listed = still.is_some();
                                            if let Some(still) = still {
                                                receipt.list_metadata = Some(still);
                                                receipt.outcome = CleanupOutcome::Failed;
                                                receipt.error = Some(
                                                    "The file is still listed in FileImport after the delete."
                                                        .into(),
                                                );
                                            } else {
                                                receipt.outcome = CleanupOutcome::Deleted;
                                            }
                                        }
                                        Ok(after) => {
                                            receipt.outcome = CleanupOutcome::Unverified;
                                            receipt.error = Some(format!(
                                                "The delete returned HTTP {}, but verification failed: {}",
                                                response.status,
                                                after
                                                    .error
                                                    .unwrap_or_else(|| "unknown list error".into())
                                            ));
                                        }
                                        Err(error) => {
                                            receipt.outcome = CleanupOutcome::Unverified;
                                            receipt.error = Some(format!(
                                                "The delete returned HTTP {}, but verification failed: {error}",
                                                response.status
                                            ));
                                        }
                                    }
                                }
                                status => {
                                    receipt.outcome = CleanupOutcome::Failed;
                                    receipt.error = Some(file_api_error(status, &response.body));
                                }
                            }
                        }
                        Err(error) => {
                            receipt.outcome = CleanupOutcome::Unverified;
                            receipt.error = Some(format!(
                                "The delete did not receive an HTTP response. Check the remote file before retrying: {error}"
                            ));
                        }
                    },
                    Err(error) => {
                        receipt.outcome = CleanupOutcome::Failed;
                        receipt.error = Some(error);
                    }
                }
            }
        }
        Ok(list) => {
            receipt.http_status = Some(list.http_status);
            receipt.outcome = CleanupOutcome::Failed;
            receipt.error = list.error;
        }
        Err(error) => {
            receipt.outcome = CleanupOutcome::Failed;
            receipt.error = Some(format!(
                "The remote file list could not be read, so nothing was deleted: {error}"
            ));
        }
    }
    receipt.completed_at = now_secs();
    write_json_atomic(&evidence.join(CLEANUP_RECEIPT), &receipt)?;

    let (project_snapshot, approval_status, upload_status) = {
        let mut guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_mut().ok_or("No project is open.")?;
        if matches!(
            &receipt.outcome,
            CleanupOutcome::Deleted | CleanupOutcome::AlreadyAbsent
        ) {
            let current = approval::status_for(
                &app,
                project,
                &target_run_id,
                Some(authenticated_as.clone()),
            )?;
            if current.status == "approved" {
                project.set_run_status(&target_run_id, "approved")?;
                project.save()?;
            }
        }
        let snapshot = project.snapshot();
        let approval_status = approval::status_for(
            &app,
            project,
            &target_run_id,
            Some(authenticated_as.clone()),
        )?;
        let upload_status = build_status(&app, project, &target_run_id, &connection_state)?;
        (snapshot, approval_status, upload_status)
    };
    Ok(CleanupResult {
        project: project_snapshot,
        approval: approval_status,
        upload: upload_status,
        receipt,
    })
}

#[cfg(test)]
mod tests;
