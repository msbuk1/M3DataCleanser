mod adapter;
mod inspection;
#[cfg(debug_assertions)]
mod ionapi_prototype;
mod model;

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::adapter::WorkerState;
use crate::model::Inspection;

fn cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_cache_dir()
        .map_err(|error| format!("could not resolve app cache directory: {error}"))?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("could not create app cache directory: {error}"))?;
    Ok(directory)
}

async fn inspect_path(
    app: AppHandle,
    state: State<'_, WorkerState>,
    source: PathBuf,
) -> Result<Inspection, String> {
    if !source.is_file() {
        return Err(format!("file not found: {}", source.display()));
    }
    let cache = cache_dir(&app)?;
    let table = adapter::read_table(&app, &state, &source, &cache).await?;
    let table_path = PathBuf::from(table.table_path);
    let source_path = source.to_string_lossy().into_owned();

    tauri::async_runtime::spawn_blocking(move || inspection::inspect(&table_path, source_path))
        .await
        .map_err(|error| format!("inspection task failed: {error}"))?
}

#[tauri::command]
async fn inspect_csv(
    app: AppHandle,
    state: State<'_, WorkerState>,
    path: String,
) -> Result<Inspection, String> {
    inspect_path(app, state, PathBuf::from(path)).await
}

#[tauri::command]
async fn inspect_sample(
    app: AppHandle,
    state: State<'_, WorkerState>,
) -> Result<Inspection, String> {
    #[cfg(debug_assertions)]
    let sample = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../samples/items.csv");
    #[cfg(not(debug_assertions))]
    let sample = {
        let resources = app
            .path()
            .resource_dir()
            .map_err(|error| format!("could not resolve resources: {error}"))?;
        let direct = resources.join("samples/items.csv");
        if direct.exists() {
            direct
        } else {
            resources.join("_up_/samples/items.csv")
        }
    };

    inspect_path(app, state, sample).await
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    let builder = tauri::Builder::default()
        .manage(WorkerState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init());

    #[cfg(debug_assertions)]
    let builder = builder
        .manage(ionapi_prototype::IonApiPrototypeState::default())
        .invoke_handler(tauri::generate_handler![
            inspect_csv,
            inspect_sample,
            ionapi_prototype::prototype_load_ionapi,
            ionapi_prototype::prototype_restore_ionapi,
            ionapi_prototype::prototype_start_ionapi_auth,
            ionapi_prototype::prototype_test_ionapi_connection,
            ionapi_prototype::prototype_forget_ionapi,
            ionapi_prototype::prototype_m3_transaction_metadata,
            ionapi_prototype::prototype_table_catalog,
            ionapi_prototype::prototype_table_columns,
            ionapi_prototype::prototype_program_catalog,
            ionapi_prototype::prototype_m3_program_transactions
        ]);

    #[cfg(not(debug_assertions))]
    let builder = builder.invoke_handler(tauri::generate_handler![inspect_csv, inspect_sample]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running M3 Data Cleanser");
}
