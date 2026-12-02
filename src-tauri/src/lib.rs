mod adapter;
mod approval;
mod connection;
mod contract;
mod conversion;
mod customer;
mod inspection;
#[cfg(debug_assertions)]
mod ionapi_prototype;
mod lookup;
mod mapping;
mod metadata;
mod migration;
mod model;
mod plan;
mod profile;
mod project;
mod settings;
mod source;
mod table_page;
mod targets;
mod upload;
mod validation;

use std::path::PathBuf;

use tauri::{AppHandle, Manager, State};

use crate::adapter::WorkerState;
use crate::model::Inspection;
use crate::project::ProjectState;

pub(crate) fn cache_dir(app: &AppHandle) -> Result<PathBuf, String> {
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
    let table_path = cache.join(format!("inspect-{}.parquet", uuid::Uuid::new_v4()));
    let table = adapter::read_table(&app, &state, &source, &table_path).await?;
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
        .manage(ProjectState::default())
        .manage(connection::ConnectionState::default())
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_shell::init());

    #[cfg(debug_assertions)]
    let builder = builder
        .manage(ionapi_prototype::IonApiPrototypeState::default())
        .invoke_handler(tauri::generate_handler![
            project::project_create,
            project::project_open,
            project::project_save,
            project::project_close,
            project::project_current,
            project::project_add_target,
            project::project_remove_target,
            targets::target_list,
            settings::recent_projects,
            source::source_link,
            source::source_profile,
            source::source_page,
            source::source_status,
            source::source_unlink,
            source::project_source_check,
            plan::plan_get,
            plan::plan_save,
            plan::plan_apply,
            plan::plan_page,
            plan::plan_trace_page,
            conversion::conversion_list,
            conversion::conversion_coverage,
            conversion::conversion_import_csv,
            conversion::conversion_delete_custom,
            conversion::conversion_save,
            conversion::conversion_m3_preview,
            conversion::conversion_rebuild_all_m3,
            contract::target_contract,
            customer::customer_policy_get,
            customer::customer_policy_save,
            project::project_set_context,
            project::project_bind_tenant,
            connection::ion_load,
            connection::ion_restore,
            connection::ion_connect,
            connection::ion_start_sso,
            connection::ion_status,
            connection::ion_forget,
            lookup::read_contracts,
            lookup::read_lookup,
            metadata::metadata_status,
            metadata::metadata_refresh,
            metadata::metadata_clear,
            metadata::metadata_program_transactions,
            metadata::metadata_transaction_fields,
            mapping::mapping_get,
            mapping::mapping_suggest,
            mapping::mapping_save,
            validation::validation_get,
            validation::validation_apply,
            validation::validation_issues,
            validation::validation_export,
            migration::migration_set_get,
            migration::migration_set_check,
            approval::approval_status,
            approval::generation_generate,
            approval::approval_approve,
            approval::approval_export_evidence,
            upload::upload_status,
            upload::upload_file,
            upload::upload_replace,
            upload::upload_cleanup,
            upload::upload_check,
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
    let builder = builder.invoke_handler(tauri::generate_handler![
        project::project_create,
        project::project_open,
        project::project_save,
        project::project_close,
        project::project_current,
        project::project_add_target,
        project::project_remove_target,
        targets::target_list,
        settings::recent_projects,
        source::source_link,
        source::source_profile,
        source::source_page,
        source::source_status,
        source::source_unlink,
        source::project_source_check,
        plan::plan_get,
        plan::plan_save,
        plan::plan_apply,
        plan::plan_page,
        plan::plan_trace_page,
        conversion::conversion_list,
        conversion::conversion_coverage,
        conversion::conversion_import_csv,
        conversion::conversion_delete_custom,
        conversion::conversion_save,
        conversion::conversion_m3_preview,
        conversion::conversion_rebuild_all_m3,
        contract::target_contract,
        customer::customer_policy_get,
        customer::customer_policy_save,
        project::project_set_context,
        project::project_bind_tenant,
        connection::ion_load,
        connection::ion_restore,
        connection::ion_connect,
        connection::ion_start_sso,
        connection::ion_status,
        connection::ion_forget,
        lookup::read_contracts,
        lookup::read_lookup,
        metadata::metadata_status,
        metadata::metadata_refresh,
        metadata::metadata_clear,
        metadata::metadata_program_transactions,
        metadata::metadata_transaction_fields,
        mapping::mapping_get,
        mapping::mapping_suggest,
        mapping::mapping_save,
        validation::validation_get,
        validation::validation_apply,
        validation::validation_issues,
        validation::validation_export,
        migration::migration_set_get,
        migration::migration_set_check,
        approval::approval_status,
        approval::generation_generate,
        approval::approval_approve,
        approval::approval_export_evidence,
        upload::upload_status,
        upload::upload_file,
        upload::upload_replace,
        upload::upload_cleanup,
        upload::upload_check
    ]);

    builder
        .run(tauri::generate_context!())
        .expect("error while running M3 Migration Workbench");
}
