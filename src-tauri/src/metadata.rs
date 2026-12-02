//! Live MI input metadata snapshots.
//!
//! MI transaction input fields (`MRS001MI/LstAdtFieldInf`, `TRTP=I`) are the
//! mapping authority. Snapshots are immutable, content-addressed, and scoped to
//! the ION host, tenant, company, division, language, program, and transaction.
//! MDP table metadata is advisory and is not used to override MI input rules.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tauri::{AppHandle, Manager, State};
use uuid::Uuid;

use crate::connection::{self, ConnectionState};
use crate::contract::{self, TargetContract, TargetField};
use crate::project::{Project, ProjectState, TargetRun, TenantBinding};

const CACHE_LAYOUT: &str = "v1";
const SNAPSHOT_SCHEMA_VERSION: u32 = 1;
const CONTEXT_FIELDS: [&str; 2] = ["CONO", "DIVI"];

#[derive(Debug, Serialize)]
pub struct ProgramTransactionSummary {
    pub transaction_name: String,
    pub description: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct M3FieldSummary {
    pub name: String,
    pub data_type: Option<String>,
    pub length: Option<String>,
    pub description: Option<String>,
    pub mandatory: Option<String>,
}

#[tauri::command]
pub async fn metadata_transaction_fields(
    state: State<'_, ConnectionState>,
    program: String,
    transaction: String,
    transaction_type: Option<String>,
) -> Result<Vec<M3FieldSummary>, String> {
    let program = program.trim().to_uppercase();
    let transaction = transaction.trim().to_owned();
    if program.is_empty() || transaction.is_empty() {
        return Err("Enter both an MI program and transaction.".into());
    }
    let transaction_type = transaction_type
        .unwrap_or_else(|| "O".into())
        .to_uppercase();
    let config = connection::loaded_config(&state)?;
    let url = connection::mi_url(
        &config,
        "MRS001MI",
        "LstAdtFieldInf",
        &[
            ("maxrecs", "500"),
            ("returncols", "FLNM,TYPE,LENG,FLDS,MAND"),
        ],
        &[
            ("MINM", &program),
            ("TRNM", &transaction),
            ("TRTP", &transaction_type),
        ],
    )?;
    let value = connection::ion_get_json(&state, url).await?;
    let failed = value
        .get("nrOfFailedTransactions")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if failed > 0 || value.get("wasTerminated").and_then(Value::as_bool) == Some(true) {
        return Err(format!(
            "M3 returned a failed field metadata list for {program}/{transaction}."
        ));
    }
    let records = value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .and_then(|result| result.get("records"))
        .and_then(Value::as_array)
        .ok_or_else(|| format!("M3 returned no field metadata for {program}/{transaction}."))?;
    let text = |record: &Value, key: &str| {
        record
            .get(key)
            .and_then(Value::as_str)
            .map(str::to_owned)
            .or_else(|| {
                record
                    .get(key)
                    .and_then(Value::as_u64)
                    .map(|number| number.to_string())
            })
    };
    Ok(records
        .iter()
        .filter_map(|record| {
            let name = text(record, "FLNM")?;
            Some(M3FieldSummary {
                name,
                data_type: text(record, "TYPE"),
                length: text(record, "LENG"),
                description: text(record, "FLDS"),
                mandatory: text(record, "MAND"),
            })
        })
        .collect())
}

#[tauri::command]
pub async fn metadata_program_transactions(
    state: State<'_, ConnectionState>,
    program: String,
) -> Result<Vec<ProgramTransactionSummary>, String> {
    let program = program.trim().to_uppercase();
    if program.is_empty()
        || !program
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || character == '_')
    {
        return Err("The MI program name is invalid.".into());
    }
    let config = connection::loaded_config(&state)?;
    let url = connection::mi_url(
        &config,
        "MRS001MI",
        "LstTransactions",
        &[("maxrecs", "1000")],
        &[("MINM", &program)],
    )?;
    let value = connection::ion_get_json(&state, url).await?;
    let failed = value
        .get("nrOfFailedTransactions")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if failed > 0 || value.get("wasTerminated").and_then(Value::as_bool) == Some(true) {
        return Err(format!(
            "M3 returned a failed transaction list for {program}."
        ));
    }
    let records = value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .and_then(|result| result.get("records"))
        .and_then(Value::as_array)
        .ok_or_else(|| format!("M3 returned no transaction records for {program}."))?;
    let mut seen = BTreeSet::new();
    let mut transactions = Vec::new();
    for record in records {
        let Some(name) = ["TRNM", "TRN", "transactionName", "transaction_name"]
            .iter()
            .find_map(|key| record.get(*key).and_then(Value::as_str))
            .filter(|name| !name.is_empty())
        else {
            continue;
        };
        if !seen.insert(name.to_owned()) {
            continue;
        }
        transactions.push(ProgramTransactionSummary {
            transaction_name: name.to_owned(),
            description: ["TRDS", "TX40", "TX15", "description"]
                .iter()
                .find_map(|key| record.get(*key).and_then(Value::as_str))
                .map(str::to_owned),
        });
    }
    Ok(transactions)
}
const RICH_COLUMNS: &str = "FLNM,TYPE,LENG,FLDS,MAND,FLDP,LNTH,FILE,FRPO,TOPO";
const BASIC_COLUMNS: &str = "FLNM,TYPE,LENG,FLDS";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MetadataScope {
    pub host: String,
    pub tenant: String,
    pub company: String,
    pub division: Option<String>,
    pub language: String,
    pub program: String,
    pub transaction: String,
    pub trtp: String,
}

impl MetadataScope {
    fn normalized(mut self) -> Self {
        self.host = self.host.trim().trim_end_matches('/').to_owned();
        self.tenant = self.tenant.trim().to_owned();
        self.company = self.company.trim().to_uppercase();
        self.division = self
            .division
            .map(|value| value.trim().to_uppercase())
            .filter(|value| !value.is_empty());
        self.language = self.language.trim().to_uppercase();
        self.program = self.program.trim().to_uppercase();
        self.transaction = self.transaction.trim().to_owned();
        self.trtp = self.trtp.trim().to_uppercase();
        self
    }

    fn matches(&self, other: &Self) -> bool {
        self.host.eq_ignore_ascii_case(&other.host)
            && self.tenant.eq_ignore_ascii_case(&other.tenant)
            && self.company.eq_ignore_ascii_case(&other.company)
            && self
                .division
                .as_deref()
                .unwrap_or("")
                .eq_ignore_ascii_case(other.division.as_deref().unwrap_or(""))
            && self.language.eq_ignore_ascii_case(&other.language)
            && self.program.eq_ignore_ascii_case(&other.program)
            && self.transaction.eq_ignore_ascii_case(&other.transaction)
            && self.trtp.eq_ignore_ascii_case(&other.trtp)
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataField {
    pub name: String,
    #[serde(default)]
    pub data_type: String,
    #[serde(default)]
    pub type_name: String,
    #[serde(default)]
    pub length: Option<u64>,
    #[serde(default)]
    pub decimals: Option<u64>,
    /// `None` means the tenant response did not expose the mandatory flag.
    #[serde(default)]
    pub mandatory: Option<bool>,
    #[serde(default)]
    pub description: String,
    #[serde(default)]
    pub table: Option<String>,
    #[serde(default)]
    pub length_in_table: Option<u64>,
    #[serde(default)]
    pub from_position: Option<u64>,
    #[serde(default)]
    pub to_position: Option<u64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MetadataSnapshot {
    pub schema_version: u32,
    pub kind: String,
    pub source: MetadataScope,
    pub content_hash: String,
    pub fetched_at: u64,
    pub source_version: Option<String>,
    pub quality: String,
    pub fields: Vec<MetadataField>,
}

#[derive(Debug, Clone, Serialize)]
pub struct MetadataSnapshotRef {
    pub id: String,
    pub content_hash: String,
    pub fetched_at: u64,
    pub field_count: usize,
    pub source_version: Option<String>,
    pub quality: String,
    pub age_seconds: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct MetadataDrift {
    pub field: String,
    pub kind: String,
    pub template_value: Option<String>,
    pub live_value: Option<String>,
    pub severity: String,
}

#[derive(Debug, Serialize)]
pub struct MetadataTargetStatus {
    pub target_run_id: Option<String>,
    pub target_id: String,
    pub label: String,
    pub program: String,
    pub transaction: String,
    pub division: Option<String>,
    pub language: String,
    pub source: String,
    pub snapshot: Option<MetadataSnapshotRef>,
    pub error: Option<String>,
    pub template_field_count: usize,
}

#[derive(Debug, Serialize)]
pub struct MetadataStatus {
    pub binding: Option<TenantBinding>,
    pub connection_host: Option<String>,
    pub connection_tenant: Option<String>,
    pub scope_matches: bool,
    pub targets: Vec<MetadataTargetStatus>,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct MetadataRefreshTargetResult {
    pub target_run_id: String,
    pub target_id: String,
    pub label: String,
    pub division: Option<String>,
    pub status: String,
    pub snapshot: Option<MetadataSnapshotRef>,
    pub message: String,
}

#[derive(Debug, Serialize)]
pub struct MetadataRefreshResult {
    pub refreshed_at: u64,
    pub results: Vec<MetadataRefreshTargetResult>,
    pub refreshed: usize,
    pub unchanged: usize,
    pub errors: usize,
}

#[derive(Debug, Serialize)]
pub struct MetadataClearResult {
    pub removed: bool,
    pub removed_files: usize,
}

#[derive(Deserialize)]
struct SnapshotPointer {
    snapshot_id: String,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}

fn hash_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut text = String::with_capacity(digest.len() * 2);
    for byte in digest {
        text.push_str(&format!("{byte:02x}"));
    }
    text
}

fn segment(value: &str) -> String {
    let mut output = String::new();
    for character in value.trim().chars() {
        if character.is_ascii_alphanumeric() || character == '-' || character == '_' {
            output.push(character.to_ascii_uppercase());
        } else {
            output.push('_');
        }
    }
    if output.is_empty() {
        output.push_str("__NONE");
    }
    if output.len() > 48 {
        let prefix: String = output.chars().take(28).collect();
        return format!("{prefix}-{}", &hash_hex(value.as_bytes())[..12]);
    }
    output
}

fn host_key(host: &str) -> String {
    hash_hex(host.trim().trim_end_matches('/').as_bytes())[..16].to_owned()
}

fn cache_root(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Could not resolve the app-local data directory: {error}"))?
        .join("metadata");
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the metadata cache: {error}"))?;
    Ok(directory)
}

fn company_dir(root: &Path, host: &str, tenant: &str, company: &str) -> PathBuf {
    root.join(CACHE_LAYOUT)
        .join(host_key(host))
        .join(segment(tenant))
        .join(segment(company))
}

fn scope_dir(root: &Path, scope: &MetadataScope) -> PathBuf {
    company_dir(root, &scope.host, &scope.tenant, &scope.company)
        .join(segment(scope.division.as_deref().unwrap_or("__NONE")))
        .join(segment(&scope.language))
        .join(segment(&scope.program))
        .join(segment(&scope.transaction))
        .join(segment(&scope.trtp))
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)
            .map_err(|error| format!("Could not create the metadata folder: {error}"))?;
    }
    let temporary = path.with_file_name(format!(
        ".{}.{}.tmp",
        path.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("metadata"),
        Uuid::new_v4()
    ));
    fs::write(&temporary, bytes)
        .map_err(|error| format!("Could not write the metadata snapshot: {error}"))?;
    if path.exists() {
        fs::remove_file(path)
            .map_err(|error| format!("Could not replace the metadata pointer: {error}"))?;
    }
    fs::rename(&temporary, path)
        .map_err(|error| format!("Could not finish the metadata snapshot: {error}"))
}

fn canonical_hash(scope: &MetadataScope, fields: &[MetadataField]) -> String {
    let mut fields: Vec<&MetadataField> = fields.iter().collect();
    fields.sort_by(|left, right| left.name.cmp(&right.name));
    let payload = json!({
        "kind": "mi_input_fields",
        "source": {
            "host": scope.host.to_lowercase(),
            "tenant": scope.tenant.to_uppercase(),
            "company": scope.company.to_uppercase(),
            "division": scope.division.as_deref().unwrap_or("").to_uppercase(),
            "language": scope.language.to_uppercase(),
            "program": scope.program.to_uppercase(),
            "transaction": scope.transaction,
            "trtp": scope.trtp.to_uppercase(),
        },
        "fields": fields,
    });
    hash_hex(&serde_json::to_vec(&payload).unwrap_or_default())
}

fn snapshot_ref(snapshot: &MetadataSnapshot) -> MetadataSnapshotRef {
    MetadataSnapshotRef {
        id: snapshot.content_hash.clone(),
        content_hash: snapshot.content_hash.clone(),
        fetched_at: snapshot.fetched_at,
        field_count: snapshot.fields.len(),
        source_version: snapshot.source_version.clone(),
        quality: snapshot.quality.clone(),
        age_seconds: now_secs().saturating_sub(snapshot.fetched_at),
    }
}

fn snapshot_path(root: &Path, scope: &MetadataScope, id: &str) -> PathBuf {
    scope_dir(root, scope).join(format!("{id}.json"))
}

fn save_snapshot(
    root: &Path,
    scope: &MetadataScope,
    quality: &str,
    fields: Vec<MetadataField>,
) -> Result<(MetadataSnapshot, bool), String> {
    if fields.is_empty() {
        return Err("M3 returned no MI input fields; the snapshot was not saved.".into());
    }
    let scope = scope.clone().normalized();
    let content_hash = canonical_hash(&scope, &fields);
    let directory = scope_dir(root, &scope);
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the metadata cache: {error}"))?;
    let path = snapshot_path(root, &scope, &content_hash);
    let mut created = false;
    if !path.is_file() {
        let snapshot = MetadataSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            kind: "mi_input_fields".into(),
            source: scope.clone(),
            content_hash: content_hash.clone(),
            fetched_at: now_secs(),
            source_version: None,
            quality: quality.to_owned(),
            fields,
        };
        let bytes = serde_json::to_vec_pretty(&snapshot)
            .map_err(|error| format!("Could not serialize the metadata snapshot: {error}"))?;
        write_atomic(&path, &bytes)?;
        created = true;
    }
    let snapshot = read_snapshot_file(&path, &scope)?;
    let pointer = serde_json::to_vec_pretty(&json!({
        "snapshot_id": snapshot.content_hash,
        "fetched_at": snapshot.fetched_at,
    }))
    .map_err(|error| format!("Could not serialize the metadata pointer: {error}"))?;
    write_atomic(&directory.join("current.json"), &pointer)?;
    Ok((snapshot, created))
}

fn read_snapshot_file(path: &Path, expected: &MetadataScope) -> Result<MetadataSnapshot, String> {
    let bytes = fs::read(path)
        .map_err(|error| format!("Could not read the cached metadata snapshot: {error}"))?;
    let snapshot: MetadataSnapshot = serde_json::from_slice(&bytes)
        .map_err(|error| format!("The cached metadata snapshot is invalid: {error}"))?;
    if snapshot.schema_version != SNAPSHOT_SCHEMA_VERSION {
        return Err(format!(
            "The cached metadata snapshot uses schema version {}; expected {}.",
            snapshot.schema_version, SNAPSHOT_SCHEMA_VERSION
        ));
    }
    if !snapshot.source.matches(expected) {
        return Err("The cached metadata snapshot belongs to a different tenant scope.".into());
    }
    let actual = canonical_hash(&snapshot.source, &snapshot.fields);
    if actual != snapshot.content_hash {
        return Err("The cached metadata snapshot failed its content check.".into());
    }
    Ok(snapshot)
}

fn current_snapshot(
    root: &Path,
    scope: &MetadataScope,
) -> Result<Option<MetadataSnapshot>, String> {
    let directory = scope_dir(root, scope);
    let pointer_path = directory.join("current.json");
    if !pointer_path.is_file() {
        return Ok(None);
    }
    let bytes = fs::read(&pointer_path)
        .map_err(|error| format!("Could not read the metadata pointer: {error}"))?;
    let pointer: SnapshotPointer = serde_json::from_slice(&bytes)
        .map_err(|error| format!("The metadata pointer is invalid: {error}"))?;
    if pointer.snapshot_id.len() != 64
        || !pointer
            .snapshot_id
            .chars()
            .all(|character| character.is_ascii_hexdigit())
    {
        return Err("The metadata pointer contains an invalid snapshot identifier.".into());
    }
    let path = directory.join(format!("{}.json", pointer.snapshot_id));
    if !path.is_file() {
        return Err(
            "The current metadata snapshot is missing from the cache. Refresh or clear the cache."
                .into(),
        );
    }
    let snapshot = read_snapshot_file(&path, scope)?;
    if snapshot.content_hash != pointer.snapshot_id {
        return Err("The metadata pointer does not match the cached snapshot content.".into());
    }
    Ok(Some(snapshot))
}

fn apply_snapshot(
    contract: &mut TargetContract,
    snapshot: &MetadataSnapshot,
) -> Vec<MetadataDrift> {
    let template: BTreeMap<String, TargetField> = contract
        .fields
        .iter()
        .map(|field| (field.name.clone(), field.clone()))
        .collect();
    let live: BTreeMap<String, MetadataField> = snapshot
        .fields
        .iter()
        .map(|field| (field.name.clone(), field.clone()))
        .collect();
    let mut drift = Vec::new();

    for field in &snapshot.fields {
        match template.get(&field.name) {
            Some(template_field) => {
                if let Some(mandatory) = field.mandatory {
                    if mandatory != template_field.required {
                        drift.push(MetadataDrift {
                            field: field.name.clone(),
                            kind: "required_changed".into(),
                            template_value: Some(template_field.required.to_string()),
                            live_value: Some(mandatory.to_string()),
                            severity: "warn".into(),
                        });
                    }
                }
                if let Some(length) = field.length {
                    if Some(length) != template_field.len {
                        drift.push(MetadataDrift {
                            field: field.name.clone(),
                            kind: "length_changed".into(),
                            template_value: template_field.len.map(|value| value.to_string()),
                            live_value: Some(length.to_string()),
                            severity: "warn".into(),
                        });
                    }
                }
                if !field.type_name.is_empty()
                    && !template_field.type_name.trim().is_empty()
                    && !field
                        .type_name
                        .eq_ignore_ascii_case(template_field.type_name.trim())
                {
                    drift.push(MetadataDrift {
                        field: field.name.clone(),
                        kind: "type_changed".into(),
                        template_value: Some(template_field.type_name.clone()),
                        live_value: Some(field.type_name.clone()),
                        severity: "warn".into(),
                    });
                }
                if !field.description.trim().is_empty()
                    && !template_field.desc.trim().is_empty()
                    && !field
                        .description
                        .trim()
                        .eq_ignore_ascii_case(template_field.desc.trim())
                {
                    drift.push(MetadataDrift {
                        field: field.name.clone(),
                        kind: "description_changed".into(),
                        template_value: Some(template_field.desc.clone()),
                        live_value: Some(field.description.clone()),
                        severity: "note".into(),
                    });
                }
            }
            None => drift.push(MetadataDrift {
                field: field.name.clone(),
                kind: "added_by_live".into(),
                template_value: None,
                live_value: Some(field.description.clone()).filter(|value| !value.is_empty()),
                severity: "warn".into(),
            }),
        }
    }
    for field in &contract.fields {
        if !live.contains_key(&field.name) && !CONTEXT_FIELDS.contains(&field.name.as_str()) {
            drift.push(MetadataDrift {
                field: field.name.clone(),
                kind: "missing_in_live".into(),
                template_value: Some(field.desc.clone()).filter(|value| !value.is_empty()),
                live_value: None,
                severity: "warn".into(),
            });
        }
    }

    let mut fields = Vec::with_capacity(snapshot.fields.len() + CONTEXT_FIELDS.len());
    for field in &snapshot.fields {
        let template_field = template.get(&field.name);
        fields.push(TargetField {
            name: field.name.clone(),
            desc: if field.description.trim().is_empty() {
                template_field
                    .map(|field| field.desc.clone())
                    .unwrap_or_default()
            } else {
                field.description.clone()
            },
            len: field
                .length
                .or_else(|| template_field.and_then(|field| field.len)),
            type_name: if field.type_name.trim().is_empty() {
                template_field
                    .map(|field| field.type_name.clone())
                    .unwrap_or_else(|| "string".into())
            } else {
                field.type_name.clone()
            },
            required: field
                .mandatory
                .unwrap_or_else(|| template_field.is_some_and(|field| field.required)),
            rule: template_field.and_then(|field| field.rule.clone()),
            decimals: field
                .decimals
                .or_else(|| template_field.and_then(|field| field.decimals)),
            table: field
                .table
                .clone()
                .or_else(|| template_field.and_then(|field| field.table.clone())),
            length_in_table: field
                .length_in_table
                .or_else(|| template_field.and_then(|field| field.length_in_table)),
        });
    }
    for context in CONTEXT_FIELDS {
        if !fields.iter().any(|field| field.name == context) {
            if let Some(template_field) = template.get(context) {
                fields.push(template_field.clone());
            }
        }
    }
    let names: BTreeSet<String> = fields.iter().map(|field| field.name.clone()).collect();
    contract.fields = fields;
    contract.defaults.retain(|name, _| names.contains(name));
    contract
        .code_columns
        .retain(|column| names.contains(&column.field));
    contract.metadata_source = "mi".into();
    contract.metadata_snapshot_id = Some(snapshot.content_hash.clone());
    contract.metadata_fetched_at = Some(snapshot.fetched_at);
    contract.metadata_host = Some(snapshot.source.host.clone());
    contract.metadata_tenant = Some(snapshot.source.tenant.clone());
    contract.metadata_language = Some(snapshot.source.language.clone());
    contract.metadata_error = None;
    contract.metadata_drift = drift.clone();
    drift
}

pub(crate) fn apply_live_metadata(
    app: &AppHandle,
    project: &Project,
    program: &str,
    transaction: &str,
    division: Option<&str>,
    contract: &mut TargetContract,
) -> Result<Option<MetadataSnapshotRef>, String> {
    contract.metadata_source = "template".into();
    contract.metadata_snapshot_id = None;
    contract.metadata_fetched_at = None;
    contract.metadata_host = None;
    contract.metadata_tenant = None;
    contract.metadata_language = None;
    contract.metadata_error = None;
    contract.metadata_drift.clear();
    let Some(binding) = project.binding() else {
        return Ok(None);
    };
    let scope = MetadataScope {
        host: binding.host.clone(),
        tenant: binding.tenant.clone(),
        company: binding.company.clone(),
        division: division.map(str::to_owned),
        language: binding.language.clone().unwrap_or_else(|| "GB".into()),
        program: program.to_owned(),
        transaction: transaction.to_owned(),
        trtp: "I".into(),
    }
    .normalized();
    let root = cache_root(app)?;
    match current_snapshot(&root, &scope) {
        Ok(Some(snapshot)) => {
            apply_snapshot(contract, &snapshot);
            Ok(Some(snapshot_ref(&snapshot)))
        }
        Ok(None) => Ok(None),
        Err(error) => {
            contract.metadata_error = Some(error.clone());
            Err(error)
        }
    }
}

fn m3_type_name(code: &str) -> String {
    match code.trim().to_uppercase().as_str() {
        "A" => "string".into(),
        "N" => "number".into(),
        "D" => "date".into(),
        _ => String::new(),
    }
}

fn parse_number(value: Option<&Value>) -> Option<u64> {
    value.and_then(|value| {
        value
            .as_u64()
            .or_else(|| value.as_i64().and_then(|number| number.try_into().ok()))
            .or_else(|| {
                value
                    .as_str()
                    .map(str::trim)
                    .filter(|text| !text.is_empty())
                    .and_then(|text| text.parse::<u64>().ok())
            })
    })
}

fn parse_mandatory(value: Option<&Value>) -> Option<bool> {
    let text = value
        .and_then(|value| {
            value
                .as_str()
                .map(str::to_owned)
                .or_else(|| value.as_bool().map(|boolean| boolean.to_string()))
                .or_else(|| value.as_i64().map(|number| number.to_string()))
        })?
        .trim()
        .to_uppercase();
    match text.as_str() {
        "1" | "Y" | "YES" | "TRUE" => Some(true),
        "0" | "N" | "NO" | "FALSE" => Some(false),
        _ => None,
    }
}

fn parse_fields(value: &Value, quality: &str) -> Result<Vec<MetadataField>, String> {
    let records = connection::mi_result_records(value)?;
    let mut seen = BTreeSet::new();
    let mut fields = Vec::new();
    for record in records {
        let Some(name) = record
            .get("FLNM")
            .and_then(Value::as_str)
            .map(str::trim)
            .filter(|name| !name.is_empty())
        else {
            continue;
        };
        let name = name.to_uppercase();
        if !seen.insert(name.clone()) {
            continue;
        }
        let code = record
            .get("TYPE")
            .and_then(Value::as_str)
            .unwrap_or("")
            .trim()
            .to_uppercase();
        fields.push(MetadataField {
            name,
            data_type: code.clone(),
            type_name: m3_type_name(&code),
            length: parse_number(record.get("LENG")),
            decimals: parse_number(record.get("FLDP")),
            mandatory: parse_mandatory(record.get("MAND")),
            description: record
                .get("FLDS")
                .and_then(Value::as_str)
                .unwrap_or("")
                .trim()
                .to_owned(),
            table: record
                .get("FILE")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|table| !table.is_empty())
                .map(str::to_owned),
            length_in_table: parse_number(record.get("LNTH")),
            from_position: parse_number(record.get("FRPO")),
            to_position: parse_number(record.get("TOPO")),
        });
    }
    if fields.is_empty() {
        return Err(format!(
            "M3 returned no MI input fields ({quality} response)."
        ));
    }
    Ok(fields)
}

async fn fetch_fields(
    state: &ConnectionState,
    scope: &MetadataScope,
    columns: &str,
) -> Result<Vec<MetadataField>, String> {
    let config = connection::loaded_config(state)?;
    let mut path_params = vec![
        ("maxrecs", "1000".to_owned()),
        ("returncols", columns.to_owned()),
    ];
    if !scope.company.is_empty() {
        path_params.push(("cono", scope.company.clone()));
    }
    if let Some(division) = &scope.division {
        path_params.push(("divi", division.clone()));
    }
    if !scope.language.is_empty() {
        path_params.push(("lanc", scope.language.clone()));
    }
    let path_params: Vec<(&str, &str)> = path_params
        .iter()
        .map(|(name, value)| (*name, value.as_str()))
        .collect();
    let query = vec![
        ("MINM", scope.program.as_str()),
        ("TRNM", scope.transaction.as_str()),
        ("TRTP", scope.trtp.as_str()),
    ];
    let url = connection::mi_url(&config, "MRS001MI", "LstAdtFieldInf", &path_params, &query)?;
    let value = connection::ion_get_json(state, url).await?;
    let quality = if columns == RICH_COLUMNS {
        "full"
    } else {
        "basic"
    };
    parse_fields(&value, quality)
}

async fn fetch_snapshot(
    app: &AppHandle,
    state: &ConnectionState,
    scope: &MetadataScope,
) -> Result<(MetadataSnapshot, bool), String> {
    let fields = match fetch_fields(state, scope, RICH_COLUMNS).await {
        Ok(fields) => fields,
        Err(error) => {
            let lowered = error.to_lowercase();
            let can_retry = [
                "returncol",
                "unknown field",
                "invalid field",
                "fldp",
                "mand",
                "lnth",
                "frpo",
                "topo",
                "file",
            ]
            .iter()
            .any(|needle| lowered.contains(needle));
            if !can_retry {
                return Err(error);
            }
            fetch_fields(state, scope, BASIC_COLUMNS).await?
        }
    };
    let quality = if fields
        .iter()
        .any(|field| field.mandatory.is_some() || field.decimals.is_some())
    {
        "full"
    } else {
        "basic"
    };
    let root = cache_root(app)?;
    save_snapshot(&root, scope, quality, fields)
}

#[tauri::command]
pub fn metadata_status(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
) -> Result<MetadataStatus, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let Some(project) = guard.as_ref() else {
        return Ok(MetadataStatus {
            binding: None,
            connection_host: connection_state.summary().map(|summary| summary.host),
            connection_tenant: connection_state.summary().map(|summary| summary.tenant),
            scope_matches: false,
            targets: Vec::new(),
            message: "Open a project to see metadata snapshots.".into(),
        });
    };
    let binding = project.binding().cloned();
    let connection = connection_state.summary();
    let scope_matches = match (&binding, &connection) {
        (Some(binding), Some(connection)) => {
            binding.host.eq_ignore_ascii_case(&connection.host)
                && binding.tenant.eq_ignore_ascii_case(&connection.tenant)
        }
        _ => false,
    };
    let root = cache_root(&app)?;
    let mut targets = Vec::new();
    for run in project.runs() {
        let contract = contract::load_contract(&app, &run.target_id)?;
        let language = binding
            .as_ref()
            .and_then(|binding| binding.language.clone())
            .unwrap_or_else(|| "GB".into());
        let status = match &binding {
            Some(binding) => {
                let scope = MetadataScope {
                    host: binding.host.clone(),
                    tenant: binding.tenant.clone(),
                    company: binding.company.clone(),
                    division: run.division.clone(),
                    language,
                    program: contract.mi_program.clone(),
                    transaction: contract.transaction.clone(),
                    trtp: "I".into(),
                }
                .normalized();
                match current_snapshot(&root, &scope) {
                    Ok(Some(snapshot)) => MetadataTargetStatus {
                        target_run_id: Some(run.id.clone()),
                        target_id: run.target_id.clone(),
                        label: run.label.clone(),
                        program: contract.mi_program.clone(),
                        transaction: contract.transaction.clone(),
                        division: run.division.clone(),
                        language: scope.language,
                        source: "mi".into(),
                        snapshot: Some(snapshot_ref(&snapshot)),
                        error: None,
                        template_field_count: contract.fields.len(),
                    },
                    Ok(None) => MetadataTargetStatus {
                        target_run_id: Some(run.id.clone()),
                        target_id: run.target_id.clone(),
                        label: run.label.clone(),
                        program: contract.mi_program.clone(),
                        transaction: contract.transaction.clone(),
                        division: run.division.clone(),
                        language: scope.language,
                        source: "template".into(),
                        snapshot: None,
                        error: None,
                        template_field_count: contract.fields.len(),
                    },
                    Err(error) => MetadataTargetStatus {
                        target_run_id: Some(run.id.clone()),
                        target_id: run.target_id.clone(),
                        label: run.label.clone(),
                        program: contract.mi_program.clone(),
                        transaction: contract.transaction.clone(),
                        division: run.division.clone(),
                        language: scope.language,
                        source: "unavailable".into(),
                        snapshot: None,
                        error: Some(error),
                        template_field_count: contract.fields.len(),
                    },
                }
            }
            None => MetadataTargetStatus {
                target_run_id: Some(run.id.clone()),
                target_id: run.target_id.clone(),
                label: run.label.clone(),
                program: contract.mi_program.clone(),
                transaction: contract.transaction.clone(),
                division: run.division.clone(),
                language,
                source: "template".into(),
                snapshot: None,
                error: None,
                template_field_count: contract.fields.len(),
            },
        };
        targets.push(status);
    }
    let message = match &binding {
        None => "Bind this project to a tenant and company to use live MI metadata.".into(),
        Some(binding) if !scope_matches => format!(
            "The loaded .ionapi ({}) does not match the project binding ({} / {}).",
            connection
                .as_ref()
                .map(|summary| format!("{} / {}", summary.host, summary.tenant))
                .unwrap_or_else(|| "not loaded".into()),
            binding.host,
            binding.tenant
        ),
        Some(_) => "Metadata snapshots are scoped to this project's tenant and company.".into(),
    };
    Ok(MetadataStatus {
        binding,
        connection_host: connection.as_ref().map(|summary| summary.host.clone()),
        connection_tenant: connection.as_ref().map(|summary| summary.tenant.clone()),
        scope_matches,
        targets,
        message,
    })
}

#[tauri::command]
pub async fn metadata_refresh(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
    connection_state: State<'_, ConnectionState>,
    target_run_id: Option<String>,
) -> Result<MetadataRefreshResult, String> {
    let (binding, runs) = {
        let guard = project_state
            .0
            .lock()
            .unwrap_or_else(|error| error.into_inner());
        let project = guard.as_ref().ok_or("No project is open.")?;
        let binding = project
            .binding()
            .cloned()
            .ok_or("Bind the project to a tenant and company before refreshing metadata.")?;
        let mut runs: Vec<TargetRun> = match target_run_id {
            Some(run_id) => vec![project.target_run(&run_id)?.clone()],
            None => project.runs().to_vec(),
        };
        runs.sort_by(|left, right| {
            left.order
                .cmp(&right.order)
                .then_with(|| left.label.cmp(&right.label))
        });
        (binding, runs)
    };
    if runs.is_empty() {
        return Err("Add at least one target before refreshing metadata.".into());
    }
    let (connection_host, connection_tenant) = connection::loaded_scope(connection_state.inner())?;
    if !binding.host.eq_ignore_ascii_case(&connection_host)
        || !binding.tenant.eq_ignore_ascii_case(&connection_tenant)
    {
        return Err(format!(
            "The loaded .ionapi belongs to {connection_host} / {connection_tenant}, but the project is bound to {} / {}. Load the matching credential or rebind.",
            binding.host, binding.tenant
        ));
    }
    let mut results = Vec::new();
    let mut refreshed = 0;
    let mut unchanged = 0;
    let mut errors = 0;
    for run in runs {
        let contract = contract::load_contract(&app, &run.target_id)?;
        let scope = MetadataScope {
            host: binding.host.clone(),
            tenant: binding.tenant.clone(),
            company: binding.company.clone(),
            division: run.division.clone(),
            language: binding.language.clone().unwrap_or_else(|| "GB".into()),
            program: contract.mi_program.clone(),
            transaction: contract.transaction.clone(),
            trtp: "I".into(),
        }
        .normalized();
        match fetch_snapshot(&app, connection_state.inner(), &scope).await {
            Ok((snapshot, created)) => {
                if created {
                    refreshed += 1;
                } else {
                    unchanged += 1;
                }
                results.push(MetadataRefreshTargetResult {
                    target_run_id: run.id.clone(),
                    target_id: run.target_id.clone(),
                    label: run.label.clone(),
                    division: run.division.clone(),
                    status: if created { "refreshed" } else { "unchanged" }.into(),
                    snapshot: Some(snapshot_ref(&snapshot)),
                    message: if created {
                        format!(
                            "Saved {} MI input fields for {}/{}.",
                            snapshot.fields.len(),
                            scope.program,
                            scope.transaction
                        )
                    } else {
                        "MI input metadata is unchanged.".into()
                    },
                });
            }
            Err(error) => {
                errors += 1;
                results.push(MetadataRefreshTargetResult {
                    target_run_id: run.id.clone(),
                    target_id: run.target_id.clone(),
                    label: run.label.clone(),
                    division: run.division.clone(),
                    status: "error".into(),
                    snapshot: None,
                    message: error,
                });
            }
        }
    }
    Ok(MetadataRefreshResult {
        refreshed_at: now_secs(),
        results,
        refreshed,
        unchanged,
        errors,
    })
}

#[tauri::command]
pub fn metadata_clear(
    app: AppHandle,
    project_state: State<'_, ProjectState>,
) -> Result<MetadataClearResult, String> {
    let guard = project_state
        .0
        .lock()
        .unwrap_or_else(|error| error.into_inner());
    let project = guard.as_ref().ok_or("No project is open.")?;
    let binding = project
        .binding()
        .ok_or("Bind the project before clearing its metadata cache.")?;
    let root = cache_root(&app)?;
    let directory = company_dir(&root, &binding.host, &binding.tenant, &binding.company);
    if !directory.is_dir() {
        return Ok(MetadataClearResult {
            removed: false,
            removed_files: 0,
        });
    }
    let removed_files = count_files(&directory);
    fs::remove_dir_all(&directory)
        .map_err(|error| format!("Could not clear the metadata cache: {error}"))?;
    Ok(MetadataClearResult {
        removed: true,
        removed_files,
    })
}

fn count_files(directory: &Path) -> usize {
    let Ok(entries) = fs::read_dir(directory) else {
        return 0;
    };
    entries
        .flatten()
        .map(|entry| {
            let path = entry.path();
            if path.is_dir() { count_files(&path) } else { 1 }
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::contract::{TargetCodeColumn, TargetContract};
    use std::collections::BTreeMap;

    fn root() -> PathBuf {
        let path = std::env::temp_dir().join(format!("m3-metadata-test-{}", Uuid::new_v4()));
        fs::create_dir_all(&path).expect("temp root");
        path
    }

    fn scope(tenant: &str, company: &str, division: Option<&str>) -> MetadataScope {
        MetadataScope {
            host: "https://ion.example".into(),
            tenant: tenant.into(),
            company: company.into(),
            division: division.map(str::to_owned),
            language: "GB".into(),
            program: "MMS200MI".into(),
            transaction: "AddItmBasic".into(),
            trtp: "I".into(),
        }
        .normalized()
    }

    fn field(name: &str, mandatory: bool, length: u64) -> MetadataField {
        MetadataField {
            name: name.into(),
            data_type: "A".into(),
            type_name: "string".into(),
            length: Some(length),
            decimals: None,
            mandatory: Some(mandatory),
            description: format!("{name} description"),
            table: None,
            length_in_table: None,
            from_position: None,
            to_position: None,
        }
    }

    #[test]
    fn parses_live_field_records_with_mandatory_encodings() {
        let value = json!({
            "results": [{"records": [
                {"FLNM":"ITNO","TYPE":"A","LENG":15,"FLDS":"Item number","MAND":"1","FLDP":0,"FILE":"MITMAS","LNTH":15,"FRPO":1,"TOPO":15},
                {"FLNM":"ITDS","TYPE":"A","LENG":36,"FLDS":"Description","MAND":"N","FLDP":"0"},
                {"FLNM":"QTYS","TYPE":"N","LENG":"12","FLDS":"Quantity","MAND":"true","FLDP":"3"}
            ]}],
            "nrOfFailedTransactions": 0
        });
        let fields = parse_fields(&value, "full").expect("fields");
        assert_eq!(fields.len(), 3);
        assert_eq!(fields[0].name, "ITNO");
        assert_eq!(fields[0].mandatory, Some(true));
        assert_eq!(fields[0].length, Some(15));
        assert_eq!(fields[0].table.as_deref(), Some("MITMAS"));
        assert_eq!(fields[1].mandatory, Some(false));
        assert_eq!(fields[2].length, Some(12));
        assert_eq!(fields[2].decimals, Some(3));
        assert_eq!(fields[2].type_name, "number");
    }

    #[test]
    fn snapshots_are_content_addressed_and_scope_isolated() {
        let root = root();
        let first = scope("TENANT_A", "001", Some("001"));
        let second = scope("TENANT_A", "001", Some("002"));
        let (snapshot, created) = save_snapshot(
            &root,
            &first,
            "full",
            vec![field("ITNO", true, 15), field("ITDS", false, 36)],
        )
        .expect("save");
        assert!(created);
        assert_eq!(snapshot.fields.len(), 2);
        assert!(scope_dir(&root, &first).is_dir());
        assert!(!scope_dir(&root, &second).is_dir());

        let loaded = current_snapshot(&root, &first)
            .expect("read")
            .expect("snapshot");
        assert_eq!(loaded.content_hash, snapshot.content_hash);
        assert!(current_snapshot(&root, &second).expect("missing").is_none());

        let (_, created_again) = save_snapshot(
            &root,
            &first,
            "full",
            vec![field("ITNO", true, 15), field("ITDS", false, 36)],
        )
        .expect("save again");
        assert!(!created_again);
        fs::remove_dir_all(root).expect("clean root");
    }

    #[test]
    fn changing_one_live_field_changes_the_snapshot_id() {
        let root = root();
        let scope = scope("TENANT_A", "001", Some("001"));
        let (first, _) =
            save_snapshot(&root, &scope, "full", vec![field("ITNO", true, 15)]).expect("first");
        let (second, _) =
            save_snapshot(&root, &scope, "full", vec![field("ITNO", true, 20)]).expect("second");
        assert_ne!(first.content_hash, second.content_hash);
        let loaded = current_snapshot(&root, &scope)
            .expect("read")
            .expect("current");
        assert_eq!(loaded.content_hash, second.content_hash);
        fs::remove_dir_all(root).expect("clean root");
    }

    #[test]
    fn detects_tenant_scope_mismatch_in_a_snapshot_file() {
        let root = root();
        let first = scope("TENANT_A", "001", Some("001"));
        let second = scope("TENANT_B", "001", Some("001"));
        let (snapshot, _) =
            save_snapshot(&root, &first, "full", vec![field("ITNO", true, 15)]).expect("save");
        let path = snapshot_path(&root, &first, &snapshot.content_hash);
        let error = read_snapshot_file(&path, &second).expect_err("scope mismatch");
        assert!(error.contains("different tenant scope"));
        fs::remove_dir_all(root).expect("clean root");
    }

    #[test]
    fn live_fields_override_template_required_length_and_type() {
        let mut contract = template_contract();
        let snapshot = MetadataSnapshot {
            schema_version: SNAPSHOT_SCHEMA_VERSION,
            kind: "mi_input_fields".into(),
            source: scope("TENANT_A", "001", Some("001")),
            content_hash: "hash".into(),
            fetched_at: 1,
            source_version: None,
            quality: "full".into(),
            fields: vec![
                MetadataField {
                    name: "ITNO".into(),
                    data_type: "A".into(),
                    type_name: "string".into(),
                    length: Some(20),
                    decimals: None,
                    mandatory: Some(true),
                    description: "Live item number".into(),
                    table: None,
                    length_in_table: None,
                    from_position: None,
                    to_position: None,
                },
                MetadataField {
                    name: "NEWF".into(),
                    data_type: "N".into(),
                    type_name: "number".into(),
                    length: Some(5),
                    decimals: Some(2),
                    mandatory: Some(false),
                    description: "Live-only field".into(),
                    table: None,
                    length_in_table: None,
                    from_position: None,
                    to_position: None,
                },
            ],
        };
        let drift = apply_snapshot(&mut contract, &snapshot);
        assert_eq!(contract.metadata_source, "mi");
        assert_eq!(contract.metadata_snapshot_id.as_deref(), Some("hash"));
        let itno = contract.field("ITNO").expect("ITNO");
        assert_eq!(itno.len, Some(20));
        assert!(itno.required);
        assert_eq!(itno.desc, "Live item number");
        let newf = contract.field("NEWF").expect("NEWF");
        assert_eq!(newf.len, Some(5));
        assert_eq!(newf.decimals, Some(2));
        assert!(contract.field("CONO").is_some());
        assert!(contract.field("DIVI").is_some());
        assert!(contract.field("OLD").is_none());
        assert!(
            drift
                .iter()
                .any(|drift| drift.kind == "length_changed" && drift.field == "ITNO")
        );
        assert!(
            drift
                .iter()
                .any(|drift| drift.kind == "missing_in_live" && drift.field == "OLD")
        );
        assert!(
            drift
                .iter()
                .any(|drift| drift.kind == "added_by_live" && drift.field == "NEWF")
        );
        assert!(!contract.defaults.contains_key("OLD"));
    }

    fn template_contract() -> TargetContract {
        TargetContract {
            id: "MMS200_Basic".into(),
            label: "MMS200 · Item Basic".into(),
            entity: "ItemBasic".into(),
            mi_program: "MMS200MI".into(),
            transaction: "AddItmBasic".into(),
            order: 1,
            keys: vec!["ITNO".into()],
            fields: vec![
                TargetField {
                    name: "CONO".into(),
                    desc: "Company".into(),
                    len: Some(3),
                    type_name: "string".into(),
                    required: false,
                    rule: None,
                    decimals: None,
                    table: None,
                    length_in_table: None,
                },
                TargetField {
                    name: "DIVI".into(),
                    desc: "Division".into(),
                    len: Some(3),
                    type_name: "string".into(),
                    required: false,
                    rule: None,
                    decimals: None,
                    table: None,
                    length_in_table: None,
                },
                TargetField {
                    name: "ITNO".into(),
                    desc: "Item number".into(),
                    len: Some(15),
                    type_name: "string".into(),
                    required: false,
                    rule: None,
                    decimals: None,
                    table: None,
                    length_in_table: None,
                },
                TargetField {
                    name: "OLD".into(),
                    desc: "Removed field".into(),
                    len: Some(10),
                    type_name: "string".into(),
                    required: false,
                    rule: None,
                    decimals: None,
                    table: None,
                    length_in_table: None,
                },
            ],
            defaults: BTreeMap::from([("OLD".into(), "x".into())]),
            code_columns: vec![TargetCodeColumn {
                field: "OLD".into(),
                allowed: vec!["x".into()],
            }],
            cross_checks: Vec::new(),
            autonumber: false,
            legacy_map: BTreeMap::new(),
            source_doc: String::new(),
            metadata_source: "template".into(),
            metadata_snapshot_id: None,
            metadata_fetched_at: None,
            metadata_host: None,
            metadata_tenant: None,
            metadata_language: None,
            metadata_error: None,
            metadata_drift: Vec::new(),
        }
    }
}
