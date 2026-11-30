use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Manager};

const RECENT_FILE: &str = "recent-projects.json";
const MAX_RECENT: usize = 10;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RecentProject {
    pub folder: String,
    pub name: String,
    pub opened_at: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct RecentFile {
    #[serde(default)]
    recent_projects: Vec<RecentProject>,
}

fn recent_path(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Could not resolve the app-local data directory: {error}"))?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the app-local data directory: {error}"))?;
    Ok(directory.join(RECENT_FILE))
}

fn read_recent(app: &AppHandle) -> Result<RecentFile, String> {
    let path = recent_path(app)?;
    if !path.is_file() {
        return Ok(RecentFile::default());
    }
    let contents = fs::read_to_string(path)
        .map_err(|error| format!("Could not read recent projects: {error}"))?;
    let mut recent: RecentFile = serde_json::from_str(&contents)
        .map_err(|error| format!("Recent projects are invalid: {error}"))?;
    for entry in &mut recent.recent_projects {
        entry.folder = crate::project::display_path(Path::new(&entry.folder));
    }
    Ok(recent)
}

fn write_recent(app: &AppHandle, recent: &RecentFile) -> Result<(), String> {
    let bytes = serde_json::to_vec_pretty(recent)
        .map_err(|error| format!("Could not serialize recent projects: {error}"))?;
    fs::write(recent_path(app)?, bytes)
        .map_err(|error| format!("Could not write recent projects: {error}"))
}

pub fn remember(app: &AppHandle, folder: &Path, name: &str) -> Result<(), String> {
    let mut recent = read_recent(app).unwrap_or_default();
    let folder = crate::project::display_path(folder);
    recent
        .recent_projects
        .retain(|entry| !entry.folder.eq_ignore_ascii_case(&folder));
    recent.recent_projects.insert(
        0,
        RecentProject {
            folder,
            name: name.to_owned(),
            opened_at: now_secs(),
        },
    );
    recent.recent_projects.truncate(MAX_RECENT);
    write_recent(app, &recent)
}

pub fn recent(app: &AppHandle) -> Result<Vec<RecentProject>, String> {
    let mut recent = read_recent(app)?;
    recent.recent_projects.retain(|entry| {
        Path::new(&entry.folder).join(crate::project::MANIFEST_FILE).is_file()
    });
    recent.recent_projects.truncate(MAX_RECENT);
    Ok(recent.recent_projects)
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

#[tauri::command]
pub fn ui_set_zoom(window: tauri::WebviewWindow, scale: f64) -> Result<(), String> {
    if !(0.75..=2.0).contains(&scale) {
        return Err("Display size must be between 75% and 200%.".into());
    }
    window
        .set_zoom(scale)
        .map_err(|error| format!("Could not change the display size: {error}"))
}

#[tauri::command]
pub fn recent_projects(app: AppHandle) -> Result<Vec<RecentProject>, String> {
    recent(&app)
}
