//! Read-only, target-scoped M3 record lookup for the Reference surface.
//!
//! Only transactions declared in the target catalogue are callable. The
//! command accepts a target and a declared read id, never a program or
//! transaction name, and always issues a GET. Results are session-only: they
//! are not written to the project, evidence, cache, or logs.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, State};

use crate::connection::{self, ConnectionState, LoadedConnection};
use crate::contract::{self, TargetContract};
use crate::project::{ProjectState, TenantBinding};
use crate::targets;

const DEFAULT_PAGE_SIZE: u32 = 50;
const MAX_PAGE_SIZE: u32 = 100;
const MAX_OUTPUT_FIELDS: usize = 12;
const MAX_LIST_FILTERS: usize = 4;
const MAX_READS_PER_TARGET: usize = 8;
const CONTEXT_FIELDS: [&str; 3] = ["CONO", "DIVI", "LANC"];

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

#[derive(Debug, Clone, Serialize, PartialEq, Eq)]
pub struct ReadFieldView {
    pub name: String,
    pub label: String,
    pub length: Option<u64>,
    pub required: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReadDeclarationView {
    pub id: String,
    pub label: String,
    pub kind: String,
    pub program: String,
    pub transaction: String,
    pub keys: Vec<ReadFieldView>,
    pub filters: Vec<ReadFieldView>,
    pub paging: Vec<String>,
    pub outputs: Vec<ReadFieldView>,
    pub page_size: u32,
    pub status: String,
    pub note: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReadContractSet {
    pub target_id: String,
    pub target_label: String,
    pub entity: String,
    pub mi_program: String,
    pub note: String,
    pub reads: Vec<ReadDeclarationView>,
}

#[derive(Debug, Clone, Serialize)]
pub struct ReadPage {
    pub target_id: String,
    pub target_label: String,
    pub read_id: String,
    pub label: String,
    pub kind: String,
    pub program: String,
    pub transaction: String,
    pub host: String,
    pub tenant: String,
    pub company: String,
    pub division: Option<String>,
    pub language: Option<String>,
    pub scope: String,
    pub authenticated_as: Option<String>,
    pub criteria: BTreeMap<String, String>,
    pub queried_at: u64,
    pub page: u32,
    pub page_size: u32,
    pub columns: Vec<ReadFieldView>,
    pub rows: Vec<BTreeMap<String, String>>,
    pub row_count: usize,
    pub has_more: bool,
    pub next_start: Option<BTreeMap<String, String>>,
    pub status: String,
    pub note: String,
}

#[derive(Debug, Clone)]
struct ReadDefinition {
    id: String,
    label: String,
    kind: String,
    program: String,
    transaction: String,
    context: Vec<String>,
    keys: Vec<String>,
    filters: Vec<String>,
    paging: Vec<String>,
    outputs: Vec<String>,
    page_size: u32,
    status: String,
    note: String,
}

#[derive(Debug, Clone, Deserialize)]
struct RawReadDeclaration {
    id: String,
    label: String,
    kind: String,
    program: String,
    transaction: String,
    #[serde(default)]
    context: Vec<String>,
    #[serde(default)]
    keys: Vec<String>,
    #[serde(default)]
    filters: Vec<String>,
    #[serde(default)]
    paging: Vec<String>,
    #[serde(default)]
    outputs: Vec<String>,
    #[serde(default)]
    page_size: Option<u32>,
    #[serde(default)]
    status: Option<String>,
    #[serde(default)]
    note: Option<String>,
}

#[derive(Debug, Clone)]
struct ReadContext {
    host: String,
    tenant: String,
    company: String,
    division: Option<String>,
    language: Option<String>,
    scope: String,
    authenticated_as: Option<String>,
}

#[derive(Debug, Clone)]
struct ValidatedRequest {
    values: BTreeMap<String, String>,
    start_after: BTreeMap<String, String>,
    page_size: u32,
    page: u32,
}

fn valid_identifier(value: &str) -> bool {
    !value.is_empty()
        && value
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
}

fn read_transaction(kind: &str, transaction: &str) -> bool {
    match kind {
        "Get" => transaction == "Get" || transaction.starts_with("Get"),
        "Lst" => {
            transaction == "Lst"
                || transaction.starts_with("Lst")
                || transaction == "List"
                || transaction == "Select"
        }
        _ => false,
    }
}

fn names(values: &[String], what: &str) -> Result<Vec<String>, String> {
    let mut seen = BTreeSet::new();
    let mut output = Vec::new();
    for value in values {
        let name = value.trim().to_uppercase();
        if name.is_empty() {
            return Err(format!("The read {what} contains an empty name."));
        }
        if !seen.insert(name.clone()) {
            return Err(format!("The read {what} repeats {name}."));
        }
        output.push(name);
    }
    Ok(output)
}

fn field_view(contract: &TargetContract, name: &str, required: bool) -> ReadFieldView {
    let field = contract.field(name);
    ReadFieldView {
        name: name.to_owned(),
        label: field
            .map(|field| {
                if field.desc.trim().is_empty() {
                    name.to_owned()
                } else {
                    field.desc.clone()
                }
            })
            .unwrap_or_else(|| name.to_owned()),
        length: field.and_then(|field| field.len),
        required,
    }
}

fn normalize_read(
    contract: &TargetContract,
    raw: RawReadDeclaration,
) -> Result<ReadDefinition, String> {
    let id = raw.id.trim().to_lowercase();
    if id.is_empty()
        || !id.chars().all(|character| {
            character.is_ascii_lowercase() || character.is_ascii_digit() || character == '-'
        })
        || id.starts_with('-')
        || id.ends_with('-')
    {
        return Err(format!("Target {} has an invalid read id.", contract.id));
    }
    let label = raw.label.trim().to_owned();
    if label.is_empty() {
        return Err(format!("Read {id} has no label."));
    }
    let kind = match raw.kind.trim().to_lowercase().as_str() {
        "get" => "Get",
        "lst" => "Lst",
        _ => return Err(format!("Read {id} must be a Get or Lst read.")),
    };
    let program = raw.program.trim().to_uppercase();
    if !valid_identifier(&program) || !program.eq_ignore_ascii_case(&contract.mi_program) {
        return Err(format!(
            "Read {id} must use the target's own MI program ({}).",
            contract.mi_program
        ));
    }
    let transaction = raw.transaction.trim().to_owned();
    if !valid_identifier(&transaction) {
        return Err(format!("Read {id} has an invalid transaction name."));
    }
    if !read_transaction(kind, &transaction) {
        return Err(format!(
            "Read {id} must use a Get or Lst transaction; Add, Change, and Delete transactions are not allowed."
        ));
    }

    let context = names(&raw.context, "context")?;
    let keys = names(&raw.keys, "keys")?;
    let filters = names(&raw.filters, "filters")?;
    let paging = names(&raw.paging, "paging")?;
    let outputs = names(&raw.outputs, "outputs")?;

    for name in keys.iter().chain(&filters).chain(&paging).chain(&outputs) {
        if contract.field(name).is_none() {
            return Err(format!("Read {id} refers to unknown field {name}."));
        }
    }
    if let Some(name) = context
        .iter()
        .find(|name| !CONTEXT_FIELDS.contains(&name.as_str()))
    {
        return Err(format!(
            "Read {id} declares unsupported context field {name}; only CONO, DIVI, and LANC are allowed."
        ));
    }
    if context
        .iter()
        .any(|name| keys.contains(name) || filters.contains(name) || paging.contains(name))
    {
        return Err(format!(
            "Read {id} must not repeat a context field as an input or paging field."
        ));
    }

    if kind == "Get" {
        if keys.is_empty() {
            return Err(format!("Read {id} must declare at least one key field."));
        }
        if !filters.is_empty() || !paging.is_empty() {
            return Err(format!(
                "Read {id} is a Get read, so it cannot declare filters or paging."
            ));
        }
        for key in &keys {
            if !outputs.contains(key) {
                return Err(format!(
                    "Read {id} must include its key {key} in the output."
                ));
            }
        }
    } else {
        if !keys.is_empty() {
            return Err(format!(
                "Read {id} is a Lst read, so it must use filters, not keys."
            ));
        }
        if filters.is_empty() {
            return Err(format!("Read {id} must declare at least one filter."));
        }
        if filters.len() > MAX_LIST_FILTERS {
            return Err(format!(
                "Read {id} declares more than {MAX_LIST_FILTERS} filters."
            ));
        }
        if paging.is_empty() {
            return Err(format!("Read {id} must declare paging fields."));
        }
        for field in &paging {
            if !outputs.contains(field) {
                return Err(format!(
                    "Read {id} must include paging field {field} in the output."
                ));
            }
        }
    }

    if outputs.is_empty() || outputs.len() > MAX_OUTPUT_FIELDS {
        return Err(format!(
            "Read {id} must return between 1 and {MAX_OUTPUT_FIELDS} fields."
        ));
    }
    let page_size = raw.page_size.unwrap_or(DEFAULT_PAGE_SIZE);
    if page_size == 0 || page_size > MAX_PAGE_SIZE {
        return Err(format!(
            "Read {id} page size must be between 1 and {MAX_PAGE_SIZE}."
        ));
    }
    let status = raw
        .status
        .unwrap_or_else(|| "provisional".into())
        .trim()
        .to_lowercase();
    if !matches!(status.as_str(), "standard" | "provisional") {
        return Err(format!("Read {id} status must be standard or provisional."));
    }

    Ok(ReadDefinition {
        id,
        label,
        kind: kind.to_owned(),
        program,
        transaction,
        context,
        keys,
        filters,
        paging,
        outputs,
        page_size,
        status,
        note: raw.note.unwrap_or_default().trim().to_owned(),
    })
}

fn parse_reads(contract: &TargetContract, data: &Value) -> Result<Vec<ReadDefinition>, String> {
    let Some(array) = data.get("reads").and_then(Value::as_array) else {
        return Ok(Vec::new());
    };
    if array.len() > MAX_READS_PER_TARGET {
        return Err(format!(
            "Target {} declares more than {MAX_READS_PER_TARGET} reads.",
            contract.id
        ));
    }
    let mut ids = BTreeSet::new();
    let mut reads = Vec::new();
    for value in array {
        let raw: RawReadDeclaration = serde_json::from_value(value.clone()).map_err(|error| {
            format!(
                "Target {} has an invalid read declaration: {error}",
                contract.id
            )
        })?;
        let read = normalize_read(contract, raw)?;
        if !ids.insert(read.id.clone()) {
            return Err(format!("Target {} repeats read {}.", contract.id, read.id));
        }
        reads.push(read);
    }
    Ok(reads)
}

fn read_catalogue_from_dir(
    directory: &Path,
    target_id: &str,
) -> Result<(TargetContract, Vec<ReadDefinition>), String> {
    if target_id.is_empty()
        || !target_id
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err("The target identifier is invalid.".into());
    }
    let path = directory.join(format!("{target_id}.json"));
    let bytes = fs::read(&path)
        .map_err(|error| format!("Could not read target {}: {error}", path.display()))?;
    let data: Value = serde_json::from_slice(&bytes)
        .map_err(|error| format!("{} is not valid JSON: {error}", path.display()))?;
    let contract = contract::load_contract_from_dir(directory, target_id)?;
    let reads = parse_reads(&contract, &data)?;
    Ok((contract, reads))
}

fn read_catalogue(
    app: &AppHandle,
    target_id: &str,
) -> Result<(TargetContract, Vec<ReadDefinition>), String> {
    read_catalogue_from_dir(&targets::targets_dir(app)?, target_id)
}

fn declaration_view(contract: &TargetContract, read: &ReadDefinition) -> ReadDeclarationView {
    ReadDeclarationView {
        id: read.id.clone(),
        label: read.label.clone(),
        kind: read.kind.clone(),
        program: read.program.clone(),
        transaction: read.transaction.clone(),
        keys: read
            .keys
            .iter()
            .map(|name| field_view(contract, name, true))
            .collect(),
        filters: read
            .filters
            .iter()
            .map(|name| field_view(contract, name, false))
            .collect(),
        paging: read.paging.clone(),
        outputs: read
            .outputs
            .iter()
            .map(|name| field_view(contract, name, false))
            .collect(),
        page_size: read.page_size,
        status: read.status.clone(),
        note: read.note.clone(),
    }
}

#[tauri::command]
pub fn read_contracts(app: AppHandle, target_id: String) -> Result<ReadContractSet, String> {
    let (contract, reads) = read_catalogue(&app, &target_id)?;
    let note = if reads.iter().any(|read| read.status == "provisional") {
        "Some read transactions are provisional. Confirm them in MRS002 for this tenant before relying on live results.".to_owned()
    } else if reads.is_empty() {
        "No read transactions are declared for this target.".to_owned()
    } else {
        "Only the declared read transactions can be queried. Tenant read authorization is checked at run time.".to_owned()
    };
    Ok(ReadContractSet {
        target_id: contract.id.clone(),
        target_label: contract.label.clone(),
        entity: contract.entity.clone(),
        mi_program: contract.mi_program.clone(),
        note,
        reads: reads
            .iter()
            .map(|read| declaration_view(&contract, read))
            .collect(),
    })
}

fn normalized_code(value: Option<&str>, label: &str) -> Result<Option<String>, String> {
    let Some(value) = value else {
        return Ok(None);
    };
    let text = value.trim().to_uppercase();
    if text.is_empty() {
        return Ok(None);
    }
    if text.chars().count() > 3
        || !text
            .chars()
            .all(|character| character.is_ascii_alphanumeric())
    {
        return Err(format!("The {label} code '{text}' is invalid."));
    }
    Ok(Some(text))
}

fn resolve_context(
    binding: Option<&TenantBinding>,
    connection: &LoadedConnection,
    requested_division: Option<&str>,
) -> Result<ReadContext, String> {
    let requested_division = normalized_code(requested_division, "division")?;
    if let Some(binding) = binding {
        if !binding.host.eq_ignore_ascii_case(&connection.host)
            || !binding.tenant.eq_ignore_ascii_case(&connection.tenant)
        {
            return Err(format!(
                "The loaded .ionapi belongs to {} / {}, but the project is bound to {} / {}. Load the matching credential or rebind.",
                connection.host, connection.tenant, binding.host, binding.tenant
            ));
        }
        let company = normalized_code(Some(&binding.company), "company")?
            .ok_or_else(|| "The project binding has no company.".to_string())?;
        let connection_division = if connection
            .company
            .as_deref()
            .is_some_and(|connection_company| connection_company.eq_ignore_ascii_case(&company))
        {
            normalized_code(connection.division.as_deref(), "division")?
        } else {
            None
        };
        return Ok(ReadContext {
            host: binding.host.clone(),
            tenant: binding.tenant.clone(),
            company,
            division: requested_division.or(connection_division),
            language: binding
                .language
                .clone()
                .or_else(|| connection.language.clone()),
            scope: "project binding".into(),
            authenticated_as: connection.user_id.clone(),
        });
    }
    let company = normalized_code(connection.company.as_deref(), "company")?.ok_or_else(|| {
        "The connection has no company context. Sign in with a company or bind the project first."
            .to_string()
    })?;
    Ok(ReadContext {
        host: connection.host.clone(),
        tenant: connection.tenant.clone(),
        company,
        division: requested_division
            .or(normalized_code(connection.division.as_deref(), "division")?),
        language: connection.language.clone(),
        scope: "connection".into(),
        authenticated_as: connection.user_id.clone(),
    })
}

fn check_length(contract: &TargetContract, name: &str, value: &str) -> Result<(), String> {
    if let Some(length) = contract.field(name).and_then(|field| field.len) {
        if value.chars().count() as u64 > length {
            return Err(format!(
                "{} is limited to {length} characters.",
                field_view(contract, name, false).label
            ));
        }
    }
    Ok(())
}

fn validate_request(
    contract: &TargetContract,
    read: &ReadDefinition,
    values: &BTreeMap<String, String>,
    start_after: Option<&BTreeMap<String, String>>,
    page_size: Option<u32>,
    page: Option<u32>,
) -> Result<ValidatedRequest, String> {
    let mut clean = BTreeMap::new();
    for (name, value) in values {
        let name = name.trim().to_uppercase();
        if !read.keys.contains(&name) && !read.filters.contains(&name) {
            return Err(format!("'{name}' is not a declared input for this read."));
        }
        let value = value.trim().to_owned();
        check_length(contract, &name, &value)?;
        if !value.is_empty() {
            clean.insert(name, value);
        }
    }
    for key in &read.keys {
        if !clean.contains_key(key) {
            return Err(format!(
                "Enter {} ({}).",
                field_view(contract, key, true).label,
                key
            ));
        }
    }
    if read.kind == "Lst" && !read.filters.iter().any(|filter| clean.contains_key(filter)) {
        return Err("Enter at least one filter; a full-table list is not allowed.".into());
    }

    let mut start = BTreeMap::new();
    if let Some(start_after) = start_after {
        if read.kind != "Lst" {
            return Err("Paging is only available for a list read.".into());
        }
        for (name, value) in start_after {
            let name = name.trim().to_uppercase();
            if !read.paging.contains(&name) {
                return Err(format!("'{name}' is not a declared paging field."));
            }
            let value = value.trim().to_owned();
            if value.is_empty() {
                return Err(format!("The next-page key is missing {name}."));
            }
            check_length(contract, &name, &value)?;
            start.insert(name, value);
        }
        for field in &read.paging {
            if !start.contains_key(field) {
                return Err(format!("The next-page key is missing {field}."));
            }
        }
    }

    let page_size = if read.kind == "Get" {
        1
    } else {
        page_size.unwrap_or(read.page_size).clamp(1, MAX_PAGE_SIZE)
    };
    Ok(ValidatedRequest {
        values: clean,
        start_after: start,
        page_size,
        page: page.unwrap_or(1).max(1),
    })
}

fn build_url(
    context: &ReadContext,
    read: &ReadDefinition,
    request: &ValidatedRequest,
) -> Result<url::Url, String> {
    let maxrecs = if read.kind == "Get" {
        "1".to_owned()
    } else {
        (request.page_size + 1).to_string()
    };
    let mut path_params: Vec<(&str, String)> =
        vec![("maxrecs", maxrecs), ("returncols", read.outputs.join(","))];
    if read.context.iter().any(|field| field == "CONO") {
        path_params.push(("cono", context.company.clone()));
    }
    if read.context.iter().any(|field| field == "DIVI") {
        let division = context
            .division
            .clone()
            .ok_or_else(|| "Choose a division for this read.".to_string())?;
        path_params.push(("divi", division));
    }
    if read.context.iter().any(|field| field == "LANC") {
        if let Some(language) = &context.language {
            path_params.push(("lanc", language.clone()));
        }
    }

    let mut query = BTreeMap::new();
    for field in read.keys.iter().chain(&read.filters) {
        if let Some(value) = request.values.get(field) {
            query.insert(field.clone(), value.clone());
        }
    }
    for (field, value) in &request.start_after {
        query.insert(field.clone(), value.clone());
    }

    let path_params: Vec<(&str, &str)> = path_params
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let query: Vec<(&str, &str)> = query
        .iter()
        .map(|(name, value)| (name.as_str(), value.as_str()))
        .collect();
    connection::mi_url_at(
        &context.host,
        &context.tenant,
        &read.program,
        &read.transaction,
        &path_params,
        &query,
    )
}

fn scalar(value: Option<&Value>) -> String {
    match value {
        None | Some(Value::Null) => String::new(),
        Some(Value::String(text)) => text.clone(),
        Some(Value::Number(number)) => number.to_string(),
        Some(Value::Bool(boolean)) => boolean.to_string(),
        Some(other) => other.to_string(),
    }
}

fn record_value<'a>(record: &'a Value, name: &str) -> Option<&'a Value> {
    if let Some(value) = record.get(name) {
        return Some(value);
    }
    record
        .get("NameValue")
        .and_then(Value::as_array)
        .and_then(|pairs| {
            pairs.iter().find(|pair| {
                pair.get("Name")
                    .and_then(Value::as_str)
                    .is_some_and(|field| field.eq_ignore_ascii_case(name))
            })
        })
        .and_then(|pair| pair.get("Value"))
}

fn read_error(error: String, read: &ReadDefinition) -> String {
    let error = match error.find(" for url (") {
        Some(position) => format!("{} (request URL hidden)", &error[..position]),
        None => error,
    };
    let lowered = error.to_lowercase();
    if lowered.contains("timed out") || lowered.contains("timeout") {
        return format!(
            "The M3 read timed out. Narrow the filter and try again. ({}/{})",
            read.program, read.transaction
        );
    }
    if lowered.contains("denied access") || lowered.contains("http 403") {
        return format!(
            "{error} The account needs read access to {}/{} in M3.",
            read.program, read.transaction
        );
    }
    if lowered.contains("session has expired") || lowered.contains("rejected the token") {
        return format!("{error} Sign in again in Settings.");
    }
    error
}

fn is_not_found(error: &str) -> bool {
    let lowered = error.to_lowercase();
    lowered.contains("not found")
        || lowered.contains("does not exist")
        || lowered.contains("no record")
}

#[allow(clippy::too_many_arguments)]
fn parse_page(
    contract: &TargetContract,
    read: &ReadDefinition,
    context: &ReadContext,
    request: &ValidatedRequest,
    response: &Value,
) -> Result<ReadPage, String> {
    let records = match connection::mi_result_records(response) {
        Ok(records) => records,
        Err(error) if error == "M3 returned no records." || is_not_found(&error) => &[],
        Err(error) => return Err(error),
    };
    let mut rows: Vec<BTreeMap<String, String>> = records
        .iter()
        .map(|record| {
            read.outputs
                .iter()
                .map(|field| (field.clone(), scalar(record_value(record, field))))
                .collect()
        })
        .collect();
    let raw_count = rows.len();

    if !request.start_after.is_empty() {
        let boundary = |row: &BTreeMap<String, String>| {
            request
                .start_after
                .iter()
                .all(|(field, value)| row.get(field).is_some_and(|row_value| row_value == value))
        };
        while rows.first().is_some_and(boundary) {
            rows.remove(0);
        }
    }

    let mut has_more = false;
    let mut next_start = None;
    if read.kind == "Get" {
        rows.truncate(1);
    } else {
        let limit = request.page_size as usize;
        has_more = raw_count > limit;
        if rows.len() > limit {
            rows.truncate(limit);
        }
        if has_more {
            match rows.last() {
                Some(last) => {
                    let next: BTreeMap<String, String> = read
                        .paging
                        .iter()
                        .map(|field| (field.clone(), last.get(field).cloned().unwrap_or_default()))
                        .collect();
                    if next.values().any(|value| value.is_empty()) {
                        return Err(format!(
                            "M3 did not return the declared paging field; narrow the filter instead of paging."
                        ));
                    }
                    if next == request.start_after {
                        has_more = false;
                    } else {
                        next_start = Some(next);
                    }
                }
                None => has_more = false,
            }
        }
    }

    Ok(ReadPage {
        target_id: contract.id.clone(),
        target_label: contract.label.clone(),
        read_id: read.id.clone(),
        label: read.label.clone(),
        kind: read.kind.clone(),
        program: read.program.clone(),
        transaction: read.transaction.clone(),
        host: context.host.clone(),
        tenant: context.tenant.clone(),
        company: context.company.clone(),
        division: context.division.clone(),
        language: context.language.clone(),
        scope: context.scope.clone(),
        authenticated_as: context.authenticated_as.clone(),
        criteria: request.values.clone(),
        queried_at: now_secs(),
        page: request.page,
        page_size: request.page_size,
        columns: read
            .outputs
            .iter()
            .map(|field| field_view(contract, field, false))
            .collect(),
        row_count: rows.len(),
        rows,
        has_more,
        next_start,
        status: read.status.clone(),
        note: read.note.clone(),
    })
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub async fn read_lookup(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_id: String,
    read_id: String,
    values: BTreeMap<String, String>,
    division: Option<String>,
    start_after: Option<BTreeMap<String, String>>,
    page: Option<u32>,
    page_size: Option<u32>,
) -> Result<ReadPage, String> {
    let (contract, reads) = read_catalogue(&app, &target_id)?;
    let read = reads
        .iter()
        .find(|read| read.id == read_id)
        .ok_or_else(|| {
            format!(
                "The read '{read_id}' is not declared for {}. Only the target's declared reads are available.",
                contract.label
            )
        })?;
    let connection = connection::loaded_connection(connection_state.inner())?;
    let binding = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        guard
            .as_ref()
            .and_then(|project| project.binding().cloned())
    };
    let context = resolve_context(binding.as_ref(), &connection, division.as_deref())?;
    let request = validate_request(
        &contract,
        read,
        &values,
        start_after.as_ref(),
        page_size,
        page,
    )?;
    let url = build_url(&context, read, &request)?;
    let value = connection::ion_get_json(connection_state.inner(), url)
        .await
        .map_err(|error| read_error(error, read))?;
    parse_page(&contract, read, &context, &request, &value)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn catalogue_dir() -> std::path::PathBuf {
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../templates")
    }

    fn crs610() -> (TargetContract, Vec<ReadDefinition>) {
        read_catalogue_from_dir(&catalogue_dir(), "CRS610").expect("customer reads")
    }

    fn definition<'a>(reads: &'a [ReadDefinition], id: &str) -> &'a ReadDefinition {
        reads.iter().find(|read| read.id == id).expect("read")
    }

    fn context() -> ReadContext {
        ReadContext {
            host: "https://mingle-ionapi.inforcloudsuite.com".into(),
            tenant: "TENANT_DEV".into(),
            company: "750".into(),
            division: Some("AAA".into()),
            language: Some("GB".into()),
            scope: "project binding".into(),
            authenticated_as: Some("MATBRO25".into()),
        }
    }

    fn request(values: &[(&str, &str)]) -> ValidatedRequest {
        ValidatedRequest {
            values: values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect(),
            start_after: BTreeMap::new(),
            page_size: 50,
            page: 1,
        }
    }

    #[test]
    fn accepts_the_m3_list_transaction_names() {
        assert!(read_transaction("Lst", "List"));
        assert!(read_transaction("Lst", "LstItmByItm"));
        assert!(read_transaction("Lst", "LstByNumber"));
        assert!(!read_transaction("Lst", "Add"));
        assert!(!read_transaction("Get", "List"));
    }

    #[test]
    fn every_curated_target_declares_a_read() {
        for target_id in [
            "MMS200_Basic",
            "MMS200_Fac",
            "MMS200_Whs",
            "CRS610",
            "CRS620",
            "PDS001_Header",
        ] {
            let (_, reads) = read_catalogue_from_dir(&catalogue_dir(), target_id)
                .unwrap_or_else(|error| panic!("{target_id}: {error}"));
            assert!(!reads.is_empty(), "{target_id} has no declared read");
            for read in reads {
                assert!(
                    read_transaction(&read.kind, &read.transaction),
                    "{target_id}/{} is not a read transaction",
                    read.transaction
                );
            }
        }
    }

    #[test]
    fn parses_one_fixture_per_curated_target() {
        let cases: [(&str, &str, &str, &[(&str, &str)]); 6] = [
            (
                "CRS610",
                "customer-by-number",
                include_str!("../../tests/fixtures/reads/crs610_get.json"),
                &[("CUNO", "1001")],
            ),
            (
                "CRS620",
                "supplier-by-number",
                include_str!("../../tests/fixtures/reads/crs620_get.json"),
                &[("SUNO", "S1001")],
            ),
            (
                "MMS200_Basic",
                "item-by-number",
                include_str!("../../tests/fixtures/reads/mms200_basic_get.json"),
                &[("ITNO", "A001")],
            ),
            (
                "MMS200_Fac",
                "item-facility",
                include_str!("../../tests/fixtures/reads/mms200_fac_get.json"),
                &[("FACI", "AAA"), ("ITNO", "A001")],
            ),
            (
                "MMS200_Whs",
                "item-warehouse",
                include_str!("../../tests/fixtures/reads/mms200_whs_get.json"),
                &[("FACI", "AAA"), ("WHLO", "A01"), ("ITNO", "A001")],
            ),
            (
                "PDS001_Header",
                "product-structure-head",
                include_str!("../../tests/fixtures/reads/pds001_get.json"),
                &[("FACI", "AAA"), ("PRNO", "A001"), ("STRT", "1")],
            ),
        ];
        for (target_id, read_id, fixture, values) in cases {
            let (contract, reads) = read_catalogue_from_dir(&catalogue_dir(), target_id)
                .unwrap_or_else(|error| panic!("{target_id}: {error}"));
            let read = definition(&reads, read_id);
            let values: BTreeMap<String, String> = values
                .iter()
                .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
                .collect();
            let request = validate_request(&contract, read, &values, None, None, None)
                .unwrap_or_else(|error| panic!("{target_id}: {error}"));
            let response: Value = serde_json::from_str(fixture)
                .unwrap_or_else(|error| panic!("{target_id}: {error}"));
            let page = parse_page(&contract, read, &context(), &request, &response)
                .unwrap_or_else(|error| panic!("{target_id}: {error}"));
            assert_eq!(page.row_count, 1, "{target_id}");
            assert_eq!(page.columns.len(), read.outputs.len(), "{target_id}");
            assert!(
                page.rows[0].values().all(|value| !value.is_empty()),
                "{target_id} left a declared output blank"
            );
        }
    }

    #[test]
    fn rejects_a_target_identifier_outside_the_catalogue() {
        let error =
            read_catalogue_from_dir(&catalogue_dir(), "../CRS610").expect_err("path traversal");
        assert!(error.contains("target identifier is invalid"));
    }

    #[test]
    fn loads_the_customer_reads_with_contract_labels() {
        let (contract, reads) = crs610();
        let read = definition(&reads, "customer-by-number");
        assert_eq!(read.kind, "Get");
        assert_eq!(read.program, "CRS610MI");
        assert_eq!(read.transaction, "GetBasicData");
        assert_eq!(read.keys, vec!["CUNO"]);
        assert_eq!(read.context, vec!["CONO", "DIVI"]);

        let view = declaration_view(&contract, read);
        assert_eq!(view.keys[0].name, "CUNO");
        assert_eq!(view.keys[0].label, "Customer number");
        assert_eq!(view.keys[0].length, Some(10));
        assert!(view.keys[0].required);
        assert_eq!(view.outputs[0].name, "CUNO");
        assert_eq!(view.status, "standard");
    }

    #[test]
    fn rejects_a_foreign_program() {
        let (contract, _) = crs610();
        let error = parse_reads(
            &contract,
            &json!({
                "reads": [{
                    "id": "wrong-program",
                    "label": "Wrong program",
                    "kind": "Get",
                    "program": "MMS200MI",
                    "transaction": "GetItmBasic",
                    "keys": ["CUNO"],
                    "outputs": ["CUNO"]
                }]
            }),
        )
        .expect_err("foreign program");
        assert!(error.contains("own MI program"));
    }

    #[test]
    fn rejects_a_write_transaction() {
        let (contract, _) = crs610();
        let error = parse_reads(
            &contract,
            &json!({
                "reads": [{
                    "id": "write",
                    "label": "Write",
                    "kind": "Get",
                    "program": "CRS610MI",
                    "transaction": "Add",
                    "keys": ["CUNO"],
                    "outputs": ["CUNO"]
                }]
            }),
        )
        .expect_err("write transaction");
        assert!(error.contains("Add, Change, and Delete"));
    }

    #[test]
    fn rejects_unknown_fields_and_paging_without_output() {
        let (contract, _) = crs610();
        let unknown = parse_reads(
            &contract,
            &json!({
                "reads": [{
                    "id": "unknown",
                    "label": "Unknown",
                    "kind": "Get",
                    "program": "CRS610MI",
                    "transaction": "GetBasicData",
                    "keys": ["NOPE"],
                    "outputs": ["CUNO"]
                }]
            }),
        )
        .expect_err("unknown field");
        assert!(unknown.contains("unknown field NOPE"));

        let paging = parse_reads(
            &contract,
            &json!({
                "reads": [{
                    "id": "paging",
                    "label": "Paging",
                    "kind": "Lst",
                    "program": "CRS610MI",
                    "transaction": "LstByNumber",
                    "filters": ["CUNO"],
                    "paging": ["CUNM"],
                    "outputs": ["CUNO"]
                }]
            }),
        )
        .expect_err("paging field");
        assert!(paging.contains("paging field CUNM"));
    }

    #[test]
    fn builds_a_get_url_with_only_declared_inputs() {
        let (_, reads) = crs610();
        let read = definition(&reads, "customer-by-number");
        let url = build_url(&context(), read, &request(&[("CUNO", "1001")])).expect("url");
        assert!(
            url.path()
                .contains("/TENANT_DEV/M3/m3api-rest/v2/execute/CRS610MI/GetBasicData")
        );
        assert!(url.path().contains(";cono=750"));
        assert!(url.path().contains(";divi=AAA"));
        assert!(url.path().contains(";maxrecs=1"));
        assert!(
            url.path()
                .contains(";returncols=CUNO,CUNM,CUA1,TOWN,PONO,CSCD,CUTP,STAT")
        );
        let query: BTreeMap<String, String> = url.query_pairs().into_owned().collect();
        assert_eq!(query.get("CUNO").map(String::as_str), Some("1001"));
        assert_eq!(query.get("_rid").map(String::len), Some(36));
        assert!(!query.contains_key("CUNM"));
    }

    #[test]
    fn continues_a_list_from_the_last_key() {
        let (_, reads) = crs610();
        let read = definition(&reads, "customers-by-number");
        let mut request = request(&[("CUNO", "1000")]);
        request.start_after = BTreeMap::from([("CUNO".to_owned(), "1005".to_owned())]);
        let url = build_url(&context(), read, &request).expect("url");
        assert!(url.path().contains(";maxrecs=51"));
        let query: BTreeMap<String, String> = url.query_pairs().into_owned().collect();
        assert_eq!(query.get("CUNO").map(String::as_str), Some("1005"));
    }

    #[test]
    fn get_requires_every_key_and_list_requires_a_filter() {
        let (contract, reads) = crs610();
        let get = definition(&reads, "customer-by-number");
        let error = validate_request(&contract, get, &BTreeMap::new(), None, None, None)
            .expect_err("missing key");
        assert!(error.contains("Enter Customer number"));

        let list = definition(&reads, "customers-by-number");
        let error = validate_request(&contract, list, &BTreeMap::new(), None, None, None)
            .expect_err("missing filter");
        assert!(error.contains("at least one filter"));
    }

    #[test]
    fn rejects_undeclared_inputs_and_overlong_values() {
        let (contract, reads) = crs610();
        let get = definition(&reads, "customer-by-number");
        let error = validate_request(
            &contract,
            get,
            &BTreeMap::from([("CUNM".to_owned(), "Nordic".to_owned())]),
            None,
            None,
            None,
        )
        .expect_err("undeclared input");
        assert!(error.contains("not a declared input"));

        let error = validate_request(
            &contract,
            get,
            &BTreeMap::from([("CUNO".to_owned(), "12345678901".to_owned())]),
            None,
            None,
            None,
        )
        .expect_err("overlong key");
        assert!(error.contains("limited to 10 characters"));
    }

    #[test]
    fn caps_the_page_size_and_rejects_get_paging() {
        let (contract, reads) = crs610();
        let list = definition(&reads, "customers-by-number");
        let request = validate_request(
            &contract,
            list,
            &BTreeMap::from([("CUNO".to_owned(), "1".to_owned())]),
            None,
            Some(500),
            Some(2),
        )
        .expect("request");
        assert_eq!(request.page_size, MAX_PAGE_SIZE);
        assert_eq!(request.page, 2);

        let get = definition(&reads, "customer-by-number");
        let error = validate_request(
            &contract,
            get,
            &BTreeMap::from([("CUNO".to_owned(), "1".to_owned())]),
            Some(&BTreeMap::from([("CUNO".to_owned(), "2".to_owned())])),
            None,
            None,
        )
        .expect_err("get paging");
        assert!(error.contains("only available for a list read"));
    }

    #[test]
    fn parses_a_get_result_and_drops_undeclared_columns() {
        let (contract, reads) = crs610();
        let read = definition(&reads, "customer-by-number");
        let response: Value =
            serde_json::from_str(include_str!("../../tests/fixtures/reads/crs610_get.json"))
                .expect("fixture");
        let page = parse_page(
            &contract,
            read,
            &context(),
            &request(&[("CUNO", "1001")]),
            &response,
        )
        .expect("page");
        assert_eq!(page.row_count, 1);
        assert_eq!(
            page.rows[0].get("CUNM").map(String::as_str),
            Some("Nordic Test Customer")
        );
        assert!(!page.rows[0].contains_key("SECRET"));
        assert!(!page.has_more);
        assert_eq!(page.company, "750");
        assert_eq!(page.division.as_deref(), Some("AAA"));
        assert_eq!(page.authenticated_as.as_deref(), Some("MATBRO25"));
        assert_eq!(page.criteria.get("CUNO").map(String::as_str), Some("1001"));
    }

    #[test]
    fn read_errors_hide_the_request_url() {
        let (_, reads) = crs610();
        let read = definition(&reads, "customer-by-number");
        let error = read_error(
            "Could not reach the ION API: error sending request for url (https://example/TENANT/CRS610MI/GetBasicData?CUNO=1001)"
                .into(),
            read,
        );
        assert!(!error.contains("1001"));
        assert!(error.contains("request URL hidden"));
    }

    #[test]
    fn treats_a_not_found_get_as_an_empty_state() {
        let (contract, reads) = crs610();
        let read = definition(&reads, "customer-by-number");
        let response: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/reads/crs610_not_found.json"
        ))
        .expect("fixture");
        let page = parse_page(
            &contract,
            read,
            &context(),
            &request(&[("CUNO", "9999")]),
            &response,
        )
        .expect("empty page");
        assert_eq!(page.row_count, 0);
        assert!(page.rows.is_empty());
        assert!(!page.has_more);
    }

    #[test]
    fn detects_more_rows_and_returns_the_next_start() {
        let (contract, reads) = crs610();
        let read = definition(&reads, "customers-by-number");
        let response: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/reads/crs610_lst_page1.json"
        ))
        .expect("fixture");
        let mut request = request(&[("CUNO", "1000")]);
        request.page_size = 2;
        let page = parse_page(&contract, read, &context(), &request, &response).expect("page");
        assert_eq!(page.row_count, 2);
        assert!(page.has_more);
        assert_eq!(
            page.next_start
                .as_ref()
                .and_then(|next| next.get("CUNO"))
                .map(String::as_str),
            Some("1001")
        );
    }

    #[test]
    fn drops_the_boundary_row_when_continuing() {
        let (contract, reads) = crs610();
        let read = definition(&reads, "customers-by-number");
        let response: Value = serde_json::from_str(include_str!(
            "../../tests/fixtures/reads/crs610_lst_page2.json"
        ))
        .expect("fixture");
        let mut request = request(&[("CUNO", "1000")]);
        request.page_size = 2;
        request.start_after = BTreeMap::from([("CUNO".to_owned(), "1002".to_owned())]);
        let page = parse_page(&contract, read, &context(), &request, &response).expect("page");
        assert_eq!(page.row_count, 2);
        assert_eq!(page.rows[0].get("CUNO").map(String::as_str), Some("1003"));
        assert_eq!(page.rows[1].get("CUNO").map(String::as_str), Some("1004"));
    }

    #[test]
    fn pds001_get_requires_the_structure_type() {
        let (contract, reads) = read_catalogue_from_dir(&catalogue_dir(), "PDS001_Header")
            .expect("product structure reads");
        let get = definition(&reads, "product-structure-head");
        let error = validate_request(
            &contract,
            get,
            &BTreeMap::from([
                ("FACI".to_owned(), "A01".to_owned()),
                ("PRNO".to_owned(), "A001".to_owned()),
            ]),
            None,
            None,
            None,
        )
        .expect_err("missing structure type");
        assert!(error.contains("STRT") || error.contains("Product structure type"));
    }

    #[test]
    fn context_prefers_the_project_binding() {
        let binding = TenantBinding {
            host: "https://mingle-ionapi.inforcloudsuite.com".into(),
            tenant: "TENANT_DEV".into(),
            company: "750".into(),
            language: Some("GB".into()),
        };
        let connection = LoadedConnection {
            host: binding.host.clone(),
            tenant: binding.tenant.clone(),
            user_id: Some("MATBRO25".into()),
            company: Some("750".into()),
            division: Some("AAA".into()),
            language: Some("GB".into()),
        };
        let context = resolve_context(Some(&binding), &connection, None).expect("context");
        assert_eq!(context.company, "750");
        assert_eq!(context.division.as_deref(), Some("AAA"));
        assert_eq!(context.scope, "project binding");
    }

    #[test]
    fn context_rejects_a_mismatched_connection() {
        let binding = TenantBinding {
            host: "https://mingle-ionapi.inforcloudsuite.com".into(),
            tenant: "TENANT_DEV".into(),
            company: "750".into(),
            language: Some("GB".into()),
        };
        let connection = LoadedConnection {
            host: "https://mingle-ionapi.inforcloudsuite.com".into(),
            tenant: "OTHER_DEV".into(),
            user_id: None,
            company: Some("750".into()),
            division: Some("AAA".into()),
            language: Some("GB".into()),
        };
        let error = resolve_context(Some(&binding), &connection, None).expect_err("mismatch");
        assert!(error.contains("project is bound to"));
    }

    #[test]
    fn context_uses_the_connection_without_a_project() {
        let connection = LoadedConnection {
            host: "https://mingle-ionapi.inforcloudsuite.com".into(),
            tenant: "TENANT_DEV".into(),
            user_id: Some("MATBRO25".into()),
            company: Some("750".into()),
            division: Some("AAA".into()),
            language: Some("GB".into()),
        };
        let context = resolve_context(None, &connection, Some("bbb")).expect("context");
        assert_eq!(context.company, "750");
        assert_eq!(context.division.as_deref(), Some("BBB"));
        assert_eq!(context.scope, "connection");
    }
}
