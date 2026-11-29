use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use polars::prelude::*;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, State};
use uuid::Uuid;

use crate::adapter::{self, WorkerState};
use crate::model::{ColumnInfo, ReadTableResult};
use crate::profile::{self, TableProfile};
use crate::project::{display_path, ProjectSnapshot, ProjectState, SourceRef, TargetRun};

const CANONICAL_VERSION: u32 = 1;
const PROFILE_FILE: &str = "profile";
const META_FILE: &str = "source.json";
const TABLE_FILE: &str = "source.parquet";
const MAX_PAGE_SIZE: u64 = 500;

#[derive(Debug, Clone, Serialize)]
pub struct SourceStatus {
    pub target_run_id: String,
    pub state: String,
    pub message: String,
    pub path: String,
    pub expected_sha256: String,
    pub actual_sha256: Option<String>,
    pub size_bytes: Option<u64>,
    pub modified_at: Option<u64>,
}

#[derive(Debug, Clone, Serialize)]
pub struct SourceProfile {
    pub target_run_id: String,
    pub target_id: String,
    pub label: String,
    pub status: String,
    pub source: SourceRef,
    pub table: TableProfile,
}

#[derive(Debug, Clone, Serialize)]
pub struct SourcePage {
    pub target_run_id: String,
    pub offset: u64,
    pub limit: u64,
    pub total_rows: u64,
    pub columns: Vec<ColumnInfo>,
    pub rows: Vec<Vec<serde_json::Value>>,
}

#[derive(Debug, Serialize)]
pub struct SourceLinkResult {
    pub project: ProjectSnapshot,
    pub profile: SourceProfile,
}

#[derive(Debug, Serialize)]
pub struct SourceCheckResult {
    pub project: ProjectSnapshot,
    pub statuses: Vec<SourceStatus>,
}

#[derive(Debug, Serialize, Deserialize)]
struct CachedSource {
    table_path: String,
    row_count: u64,
    raw_row_count: u64,
    column_count: u64,
    #[serde(default)]
    source_type: Option<String>,
    #[serde(default)]
    encoding: Option<String>,
    #[serde(default)]
    delimiter: Option<String>,
    #[serde(default)]
    sheet: Option<String>,
}

impl From<ReadTableResult> for CachedSource {
    fn from(result: ReadTableResult) -> Self {
        Self {
            table_path: result.table_path,
            row_count: result.row_count,
            raw_row_count: result.raw_row_count,
            column_count: result.column_count,
            source_type: result.source_type,
            encoding: result.encoding,
            delimiter: result.delimiter,
            sheet: result.sheet,
        }
    }
}

fn modified_secs(metadata: &fs::Metadata) -> Option<u64> {
    metadata
        .modified()
        .ok()
        .and_then(|time| time.duration_since(UNIX_EPOCH).ok())
        .map(|duration| duration.as_secs())
}

fn hash_file(path: &Path) -> Result<String, String> {
    let mut file = File::open(path)
        .map_err(|error| format!("Could not read the source file: {error}"))?;
    let mut hasher = Sha256::new();
    let mut buffer = vec![0u8; 1024 * 1024];
    loop {
        let read = file
            .read(&mut buffer)
            .map_err(|error| format!("Could not read the source file: {error}"))?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    let digest = hasher.finalize();
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    Ok(text)
}

/// Windows file APIs need the extended-length prefix for long paths. The
/// manifest stores the readable path; operations use this form.
fn file_path(path: &Path) -> PathBuf {
    #[cfg(windows)]
    {
        let text = path.to_string_lossy();
        if text.starts_with(r"\\?\") {
            return path.to_path_buf();
        }
        if let Some(rest) = text.strip_prefix(r"\\") {
            return PathBuf::from(format!(r"\\?\UNC\{rest}"));
        }
        if path.is_absolute() {
            return PathBuf::from(format!(r"\\?\{text}"));
        }
    }
    path.to_path_buf()
}

fn fingerprint(path: &Path) -> Result<(PathBuf, String, u64, Option<u64>), String> {
    let display = path.to_path_buf();
    let path = file_path(path);
    if !path.is_file() {
        return Err(format!("Source file not found: {}", display.display()));
    }
    let canonical = fs::canonicalize(&path)
        .map_err(|error| format!("Could not resolve the source file: {error}"))?;
    let metadata = fs::metadata(&canonical)
        .map_err(|error| format!("Could not read the source file: {error}"))?;
    let sha256 = hash_file(&canonical)?;
    Ok((canonical, sha256, metadata.len(), modified_secs(&metadata)))
}

fn check_source_status(target_run_id: &str, source: &SourceRef) -> SourceStatus {
    let path = file_path(Path::new(&source.path));
    let missing = SourceStatus {
        target_run_id: target_run_id.to_owned(),
        state: "missing".into(),
        message: "The source file is missing. Relink it before previewing.".into(),
        path: source.path.clone(),
        expected_sha256: source.sha256.clone(),
        actual_sha256: None,
        size_bytes: None,
        modified_at: None,
    };
    if !path.is_file() {
        return missing;
    }

    let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(error) => {
            return SourceStatus {
                state: "error".into(),
                message: format!("The source file could not be read: {error}"),
                ..missing
            };
        }
    };
    let actual = match hash_file(&path) {
        Ok(actual) => actual,
        Err(error) => {
            return SourceStatus {
                state: "error".into(),
                message: error,
                size_bytes: Some(metadata.len()),
                modified_at: modified_secs(&metadata),
                ..missing
            };
        }
    };
    if actual == source.sha256 {
        SourceStatus {
            target_run_id: target_run_id.to_owned(),
            state: "ok".into(),
            message: "The source hash matches the project.".into(),
            path: source.path.clone(),
            expected_sha256: source.sha256.clone(),
            actual_sha256: Some(actual),
            size_bytes: Some(metadata.len()),
            modified_at: modified_secs(&metadata),
        }
    } else {
        SourceStatus {
            target_run_id: target_run_id.to_owned(),
            state: "stale".into(),
            message: "The source file changed since it was linked. Relink it before previewing."
                .into(),
            path: source.path.clone(),
            expected_sha256: source.sha256.clone(),
            actual_sha256: Some(actual),
            size_bytes: Some(metadata.len()),
            modified_at: modified_secs(&metadata),
        }
    }
}

fn source_dir(app: &AppHandle, sha256: &str) -> Result<PathBuf, String> {
    Ok(crate::cache_dir(app)?
        .join("sources")
        .join(format!("v{CANONICAL_VERSION}"))
        .join(sha256))
}

fn profile_path(directory: &Path) -> PathBuf {
    directory.join(format!("{PROFILE_FILE}-v{}.json", profile::PROFILE_VERSION))
}

async fn ensure_table(
    app: &AppHandle,
    workers: &WorkerState,
    source: &SourceRef,
) -> Result<CachedSource, String> {
    let directory = source_dir(app, &source.sha256)?;
    let table_path = directory.join(TABLE_FILE);
    let meta_path = directory.join(META_FILE);

    if table_path.is_file() {
        if let Ok(bytes) = fs::read(&meta_path) {
            if let Ok(mut cached) = serde_json::from_slice::<CachedSource>(&bytes) {
                cached.table_path = table_path.to_string_lossy().into_owned();
                return Ok(cached);
            }
        }
    }

    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the source cache: {error}"))?;
    let temporary = directory.join(format!("{TABLE_FILE}.{}.partial", Uuid::new_v4()));
    let source_path = file_path(Path::new(&source.path));
    let result = adapter::read_table(app, workers, &source_path, &temporary).await;
    let mut result = match result {
        Ok(result) => result,
        Err(error) => {
            let _ = fs::remove_file(&temporary);
            return Err(error);
        }
    };

    if table_path.exists() {
        let _ = fs::remove_file(&table_path);
    }
    fs::rename(&temporary, &table_path)
        .map_err(|error| format!("Could not finish the source table: {error}"))?;
    result.table_path = table_path.to_string_lossy().into_owned();
    let cached = CachedSource::from(result);
    if let Ok(bytes) = serde_json::to_vec_pretty(&cached) {
        let _ = write_atomic(&meta_path, &bytes);
    }
    Ok(cached)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let parent = path
        .parent()
        .ok_or_else(|| "The cache path has no parent folder.".to_string())?;
    fs::create_dir_all(parent)
        .map_err(|error| format!("Could not create the cache folder: {error}"))?;
    let temporary = parent.join(format!(".{}.tmp", Uuid::new_v4()));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the cache file: {error}"))?;
    if path.exists() {
        let _ = fs::remove_file(path);
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish the cache file: {error}"))
}

async fn load_or_build_profile(
    app: &AppHandle,
    source: &SourceRef,
    table_path: &Path,
) -> Result<TableProfile, String> {
    let directory = source_dir(app, &source.sha256)?;
    let cache_path = profile_path(&directory);
    if let Ok(bytes) = fs::read(&cache_path) {
        if let Ok(profile) = serde_json::from_slice::<TableProfile>(&bytes) {
            if profile.profile_version == profile::PROFILE_VERSION
                && source.row_count.map(|rows| rows == profile.rows).unwrap_or(true)
            {
                return Ok(profile);
            }
        }
    }

    let table = table_path.to_path_buf();
    let raw_rows = source.raw_row_count;
    let profile = tauri::async_runtime::spawn_blocking(move || {
        let file = File::open(&table)
            .map_err(|error| format!("Could not open the source table: {error}"))?;
        let frame = ParquetReader::new(file)
            .finish()
            .map_err(|error| format!("Could not read the source table: {error}"))?;
        let raw = raw_rows.unwrap_or_else(|| profile::raw_rows_from_frame(&frame));
        profile::profile_frame(&frame, raw)
    })
    .await
    .map_err(|error| format!("Profile task failed: {error}"))??;

    if let Ok(bytes) = serde_json::to_vec_pretty(&profile) {
        let _ = write_atomic(&cache_path, &bytes);
    }
    Ok(profile)
}

fn json_value(value: AnyValue) -> serde_json::Value {
    match value {
        AnyValue::Null => serde_json::Value::Null,
        AnyValue::Boolean(value) => serde_json::Value::Bool(value),
        AnyValue::Int8(value) => serde_json::Value::from(value),
        AnyValue::Int16(value) => serde_json::Value::from(value),
        AnyValue::Int32(value) => serde_json::Value::from(value),
        AnyValue::Int64(value) => serde_json::Value::from(value),
        AnyValue::UInt8(value) => serde_json::Value::from(value),
        AnyValue::UInt16(value) => serde_json::Value::from(value),
        AnyValue::UInt32(value) => serde_json::Value::from(value),
        AnyValue::UInt64(value) => serde_json::Value::from(value),
        AnyValue::Float32(value) => serde_json::Value::from(value),
        AnyValue::Float64(value) => serde_json::Value::from(value),
        AnyValue::String(value) => serde_json::Value::String(value.to_string()),
        other => serde_json::Value::String(other.to_string()),
    }
}

struct PageData {
    columns: Vec<ColumnInfo>,
    rows: Vec<Vec<serde_json::Value>>,
    total_rows: u64,
}

fn read_page(table_path: &Path, offset: u64, limit: u64) -> Result<PageData, String> {
    let file = File::open(table_path)
        .map_err(|error| format!("Could not open the source table: {error}"))?;
    let mut reader = ParquetReader::new(file);
    let total_rows = reader
        .num_rows()
        .map_err(|error| format!("Could not count the source rows: {error}"))? as u64;
    let frame = reader
        .with_slice(Some((offset as usize, limit as usize)))
        .finish()
        .map_err(|error| format!("Could not read the source page: {error}"))?;

    let columns: Vec<ColumnInfo> = frame
        .schema()
        .iter()
        .map(|(name, dtype)| ColumnInfo {
            name: name.to_string(),
            dtype: dtype.to_string(),
        })
        .collect();
    let mut rows = Vec::with_capacity(frame.height());
    for row in 0..frame.height() {
        let mut values = Vec::with_capacity(columns.len());
        for column in frame.columns() {
            values.push(column.get(row).map(json_value).unwrap_or(serde_json::Value::Null));
        }
        rows.push(values);
    }
    Ok(PageData {
        columns,
        rows,
        total_rows,
    })
}

fn run_from_state(state: &ProjectState, run_id: &str) -> Result<TargetRun, String> {
    let guard = state.0.lock().unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    project.target_run(run_id).cloned()
}

fn linked_source(run: &TargetRun) -> Result<SourceRef, String> {
    run.source
        .clone()
        .ok_or_else(|| "Add a source to this target first.".to_string())
}

#[tauri::command]
pub async fn source_link(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
    path: String,
) -> Result<SourceLinkResult, String> {
    let run = run_from_state(&project_state, &target_run_id)?;
    let (canonical, sha256, size_bytes, modified_at) = fingerprint(Path::new(&path))?;
    let source = SourceRef {
        path: display_path(&canonical),
        sha256,
        row_count: None,
        raw_row_count: None,
        column_count: None,
        size_bytes: Some(size_bytes),
        modified_at,
        source_type: None,
        encoding: None,
        delimiter: None,
        sheet: None,
    };

    let cached = ensure_table(&app, &workers, &source).await?;
    let source = SourceRef {
        raw_row_count: Some(cached.raw_row_count),
        column_count: Some(cached.column_count),
        source_type: cached.source_type.clone(),
        encoding: cached.encoding.clone(),
        delimiter: cached.delimiter.clone(),
        sheet: cached.sheet.clone(),
        ..source
    };
    let profile = load_or_build_profile(&app, &source, Path::new(&cached.table_path)).await?;
    let source = SourceRef {
        row_count: Some(profile.rows),
        ..source
    };
    let profile = SourceProfile {
        target_run_id: run.id.clone(),
        target_id: run.target_id.clone(),
        label: run.label.clone(),
        status: "ok".into(),
        source: source.clone(),
        table: profile,
    };

    let project = {
        let mut guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_mut().ok_or("No project is open.")?;
        project.attach_source(&target_run_id, source)?;
        project.snapshot()
    };

    Ok(SourceLinkResult { project, profile })
}

#[tauri::command]
pub async fn source_profile(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
) -> Result<SourceProfile, String> {
    let run = run_from_state(&project_state, &target_run_id)?;
    let source = linked_source(&run)?;
    let status = check_source_status(&target_run_id, &source);
    if status.state != "ok" {
        return Err(status.message);
    }
    let cached = ensure_table(&app, &workers, &source).await?;
    let table = load_or_build_profile(&app, &source, Path::new(&cached.table_path)).await?;
    Ok(SourceProfile {
        target_run_id: run.id.clone(),
        target_id: run.target_id.clone(),
        label: run.label.clone(),
        status: "ok".into(),
        source,
        table,
    })
}

#[tauri::command]
pub async fn source_page(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    workers: State<'_, WorkerState>,
    target_run_id: String,
    offset: u64,
    limit: u64,
) -> Result<SourcePage, String> {
    if limit == 0 {
        return Err("The page size must be at least one row.".into());
    }
    let limit = limit.min(MAX_PAGE_SIZE);
    let run = run_from_state(&project_state, &target_run_id)?;
    let source = linked_source(&run)?;
    let status = check_source_status(&target_run_id, &source);
    if status.state != "ok" {
        return Err(status.message);
    }
    let cached = ensure_table(&app, &workers, &source).await?;
    let table_path = PathBuf::from(cached.table_path);
    let page = tauri::async_runtime::spawn_blocking(move || read_page(&table_path, offset, limit))
        .await
        .map_err(|error| format!("Preview task failed: {error}"))??;
    Ok(SourcePage {
        target_run_id,
        offset,
        limit,
        total_rows: page.total_rows,
        columns: page.columns,
        rows: page.rows,
    })
}

#[tauri::command]
pub fn source_status(
    project_state: State<'_, ProjectState>,
    target_run_id: String,
) -> Result<SourceStatus, String> {
    let run = run_from_state(&project_state, &target_run_id)?;
    let source = linked_source(&run)?;
    Ok(check_source_status(&target_run_id, &source))
}

#[tauri::command]
pub fn source_unlink(
    project_state: State<'_, ProjectState>,
    target_run_id: String,
) -> Result<ProjectSnapshot, String> {
    let mut guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_mut().ok_or("No project is open.")?;
    project.clear_source(&target_run_id)?;
    Ok(project.snapshot())
}

#[tauri::command]
pub async fn project_source_check(
    project_state: State<'_, ProjectState>,
) -> Result<SourceCheckResult, String> {
    let sources = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        project.linked_sources()
    };

    let statuses = tauri::async_runtime::spawn_blocking(move || {
        sources
            .into_iter()
            .map(|(run_id, source)| check_source_status(&run_id, &source))
            .collect::<Vec<_>>()
    })
    .await
    .map_err(|error| format!("Source check task failed: {error}"))?;

    let project = {
        let mut guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_mut().ok_or("No project is open.")?;
        let mut changed = false;
        for status in &statuses {
            let current = project
                .target_run(&status.target_run_id)?
                .status
                .clone();
            if status.state == "ok" {
                if current == "stale" {
                    changed |= project.set_run_status(&status.target_run_id, "in-progress")?;
                }
            } else if current != "stale" {
                changed |= project.set_run_status(&status.target_run_id, "stale")?;
            }
        }
        if changed {
            project.save()?;
        }
        project.snapshot()
    };

    Ok(SourceCheckResult { project, statuses })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    fn temp_file(name: &str, bytes: &[u8]) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("m3-source-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        let path = folder.join(name);
        let mut file = File::create(&path).expect("temp file");
        file.write_all(bytes).expect("write temp file");
        path
    }

    #[cfg(windows)]
    #[test]
    fn windows_file_paths_use_the_extended_length_prefix() {
        assert_eq!(
            file_path(Path::new(r"C:\data\items.csv")),
            PathBuf::from(r"\\?\C:\data\items.csv")
        );
        assert_eq!(
            file_path(Path::new(r"\\server\share\items.csv")),
            PathBuf::from(r"\\?\UNC\server\share\items.csv")
        );
        assert_eq!(
            file_path(Path::new(r"\\?\C:\data\items.csv")),
            PathBuf::from(r"\\?\C:\data\items.csv")
        );
    }

    #[test]
    fn sha256_matches_a_known_digest() {
        let path = temp_file("abc.txt", b"abc");

        assert_eq!(
            hash_file(&path).expect("hash"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn source_status_reports_ok_then_stale_then_missing() {
        let path = temp_file("source.csv", b"A\n1\n");
        let (canonical, sha256, size_bytes, modified_at) =
            fingerprint(&path).expect("fingerprint");
        let source = SourceRef {
            path: display_path(&canonical),
            sha256,
            row_count: Some(1),
            raw_row_count: Some(1),
            column_count: Some(1),
            size_bytes: Some(size_bytes),
            modified_at,
            source_type: Some("csv".into()),
            encoding: Some("utf-8-sig".into()),
            delimiter: Some(",".into()),
            sheet: None,
        };

        assert_eq!(check_source_status("run", &source).state, "ok");

        fs::write(&path, b"A\n1\n2\n").expect("change source");
        assert_eq!(check_source_status("run", &source).state, "stale");

        fs::remove_file(&path).expect("remove source");
        assert_eq!(check_source_status("run", &source).state, "missing");
        let _ = fs::remove_dir_all(path.parent().unwrap());
    }

    #[test]
    fn read_page_handles_ten_thousand_rows() {
        let folder = std::env::temp_dir().join(format!("m3-page-10k-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        let path = folder.join("table.parquet");
        let rows = (0..10_000).map(|index| format!("IT{index:06}")).collect::<Vec<_>>();
        let mut frame = DataFrame::new(
            10_000,
            vec![
                Series::new("src_row".into(), (0i64..10_000).collect::<Vec<_>>()).into(),
                Series::new("ITNO".into(), rows).into(),
            ],
        )
        .expect("frame");
        let file = File::create(&path).expect("parquet file");
        ParquetWriter::new(file)
            .finish(&mut frame)
            .expect("write parquet");

        let page = read_page(&path, 9_950, 100).expect("page");

        assert_eq!(page.total_rows, 10_000);
        assert_eq!(page.rows.len(), 50);
        assert_eq!(page.rows[0][0], serde_json::Value::from(9_950));
        assert_eq!(page.rows[49][1], serde_json::Value::String("IT009999".into()));
        let _ = fs::remove_dir_all(folder);
    }

    #[test]
    fn read_page_returns_only_the_requested_slice() {
        let folder = std::env::temp_dir().join(format!("m3-page-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&folder).expect("temp folder");
        let path = folder.join("table.parquet");
        let mut frame = DataFrame::new(
            7,
            vec![
                Series::new("src_row".into(), (0i64..7).collect::<Vec<_>>()).into(),
                Series::new(
                    "CODE".into(),
                    ["A", "B", "C", "D", "E", "F", "G"],
                )
                .into(),
            ],
        )
        .expect("frame");
        let file = File::create(&path).expect("parquet file");
        ParquetWriter::new(file)
            .finish(&mut frame)
            .expect("write parquet");

        let page = read_page(&path, 2, 3).expect("page");

        assert_eq!(page.total_rows, 7);
        assert_eq!(page.rows.len(), 3);
        assert_eq!(page.rows[0][0], serde_json::Value::from(2));
        assert_eq!(page.rows[2][1], serde_json::Value::String("E".into()));
        assert_eq!(page.columns[0].name, "src_row");
        let _ = fs::remove_dir_all(folder);
    }
}
