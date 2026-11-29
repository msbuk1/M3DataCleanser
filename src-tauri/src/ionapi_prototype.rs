//! DEVELOPMENT-ONLY PROTOTYPE: interactive ION API SSO using an
//! administrator-provided `.ionapi` Authorized App registration. Release 1
//! uses a backend-service credential; this interactive profile is not the
//! production auth path. Access tokens are memory-only; SSO cookies live in
//! the development profile.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT, AUTHORIZATION};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use url::Url;
use uuid::Uuid;

const AUTH_COMPLETE_EVENT: &str = "ionapi-auth-complete";
const AUTH_FAILED_EVENT: &str = "ionapi-auth-failed";

#[derive(Clone)]
struct IonApiConfig {
    tenant: String,
    client_id: String,
    ion_base: Url,
    authorization_endpoint: Url,
    redirect_uri: Url,
    redirect_uri_raw: String,
}

#[derive(Clone)]
struct AuthSession {
    token: String,
    expires_at: Option<Instant>,
}

#[derive(Clone, Default)]
pub struct IonApiPrototypeState {
    config: Arc<Mutex<Option<IonApiConfig>>>,
    auth: Arc<Mutex<Option<AuthSession>>>,
    auth_window: Arc<Mutex<Option<String>>>,
}

#[derive(Debug, Serialize)]
pub struct IonApiSummary {
    pub source_file: String,
    pub tenant: String,
    pub ion_api_base: String,
    pub redirect_uri: String,
    pub remembered: bool,
}

#[derive(Deserialize, Serialize)]
struct SavedIonApi {
    path: String,
}

#[derive(Debug, Serialize)]
pub struct M3ConnectionResult {
    pub connected: bool,
    pub environment: String,
    pub user_id: Option<String>,
    pub company: Option<String>,
    pub division: Option<String>,
    pub language: Option<String>,
    pub date_format: Option<String>,
    pub message: String,
}

#[derive(Clone, Debug, Serialize)]
pub struct M3FieldMetadata {
    pub name: String,
    pub data_type: Option<String>,
    pub length: Option<String>,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct M3TableSummary {
    pub table_name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct M3ProgramSummary {
    pub program_name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct M3TransactionSummary {
    pub transaction_name: String,
    pub description: Option<String>,
}

#[derive(Clone, Debug, Deserialize, Serialize)]
pub struct M3TableColumn {
    pub name: String,
    pub data_type: Option<String>,
    pub length: Option<String>,
    pub decimals: Option<String>,
    pub key_count: Option<String>,
    pub description: Option<String>,
}

#[derive(Deserialize)]
struct IonApiFile {
    ti: String,
    ci: String,
    iu: String,
    pu: String,
    oa: String,
    ru: String,
}

fn parse_ionapi(contents: &str) -> Result<IonApiConfig, String> {
    let contents = contents.trim_start_matches('\u{feff}');
    let file: IonApiFile = serde_json::from_str(contents)
        .map_err(|_| "The selected file is not a valid .ionapi JSON configuration.".to_owned())?;
    if file.ti.trim().is_empty() || file.ci.trim().is_empty() {
        return Err("The .ionapi file is missing its tenant or client ID.".into());
    }

    let ion_base = Url::parse(&format!(
        "{}/{}/",
        file.iu.trim_end_matches('/'),
        file.ti.trim()
    ))
    .map_err(|_| "The .ionapi ION API URL is invalid.".to_owned())?;
    let provider = Url::parse(&file.pu)
        .map_err(|_| "The .ionapi authorization-provider URL is invalid.".to_owned())?;
    let authorization_endpoint = provider
        .join(file.oa.trim().trim_start_matches('/'))
        .map_err(|_| "The .ionapi authorization path is invalid.".to_owned())?;
    let redirect_uri =
        Url::parse(&file.ru).map_err(|_| "The .ionapi redirect URI is invalid.".to_owned())?;

    for url in [&ion_base, &authorization_endpoint] {
        if url.scheme() != "https" {
            return Err("ION API and authorization endpoints must use HTTPS.".into());
        }
    }
    if !matches!(redirect_uri.scheme(), "http" | "https") || redirect_uri.host_str().is_none() {
        return Err("The .ionapi redirect URI must be an HTTP(S) URL.".into());
    }

    Ok(IonApiConfig {
        tenant: file.ti.trim().to_owned(),
        client_id: file.ci.trim().to_owned(),
        ion_base,
        authorization_endpoint,
        redirect_uri_raw: file.ru.trim().to_owned(),
        redirect_uri,
    })
}

fn saved_config_path(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_config_dir()
        .map_err(|error| format!("Could not resolve the app config directory: {error}"))?;
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the app config directory: {error}"))?;
    Ok(directory.join("ionapi-connection.json"))
}

fn save_ionapi_path(app: &AppHandle, path: &Path) -> Result<(), String> {
    let destination = saved_config_path(app)?;
    let saved = SavedIonApi {
        path: path.to_string_lossy().into_owned(),
    };
    let contents = serde_json::to_vec(&saved)
        .map_err(|error| format!("Could not serialize the ION API path: {error}"))?;
    std::fs::write(destination, contents)
        .map_err(|error| format!("Could not remember the ION API file path: {error}"))
}

fn read_saved_ionapi_path(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    let path = saved_config_path(app)?;
    if !path.is_file() {
        return Ok(None);
    }
    let contents = std::fs::read_to_string(path)
        .map_err(|error| format!("Could not read the saved ION API path: {error}"))?;
    let saved: SavedIonApi = serde_json::from_str(&contents)
        .map_err(|error| format!("The saved ION API path is invalid: {error}"))?;
    Ok(Some(PathBuf::from(saved.path)))
}

fn clear_saved_ionapi_path(app: &AppHandle) -> Result<(), String> {
    let path = saved_config_path(app)?;
    if path.exists() {
        std::fs::remove_file(path)
            .map_err(|error| format!("Could not clear the saved ION API path: {error}"))?;
    }
    Ok(())
}

fn auth_profile_dir(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Could not resolve the auth profile directory: {error}"))?
        .join("ionapi-auth-profile");
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the auth profile directory: {error}"))?;
    Ok(directory)
}

fn clear_auth_profile(app: &AppHandle) -> Result<(), String> {
    let directory = auth_profile_dir(app)?;
    match std::fs::remove_dir_all(directory) {
        Ok(()) => Ok(()),
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(format!("Could not clear the ION API SSO profile: {error}")),
    }
}

fn load_ionapi_file(path: &Path) -> Result<(IonApiConfig, String), String> {
    let metadata = std::fs::metadata(path)
        .map_err(|_| "The selected .ionapi file could not be read.".to_owned())?;
    if metadata.len() > 64 * 1024 {
        return Err("The .ionapi file is unexpectedly large.".into());
    }
    let contents = std::fs::read_to_string(path)
        .map_err(|_| "The selected .ionapi file could not be read as UTF-8.".to_owned())?;
    let config = parse_ionapi(&contents)?;
    let source_file = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("ionapi")
        .to_owned();
    Ok((config, source_file))
}

fn connection_summary(
    config: &IonApiConfig,
    source_file: String,
    remembered: bool,
) -> IonApiSummary {
    IonApiSummary {
        source_file,
        tenant: config.tenant.clone(),
        ion_api_base: config.ion_base.to_string(),
        redirect_uri: config.redirect_uri_raw.clone(),
        remembered,
    }
}

fn authorization_url(config: &IonApiConfig) -> Result<Url, String> {
    let mut url = config.authorization_endpoint.clone();
    url.query_pairs_mut()
        .append_pair("client_id", &config.client_id)
        .append_pair("redirect_uri", &config.redirect_uri_raw)
        .append_pair("response_type", "token");
    Ok(url)
}

fn is_redirect_url(url: &Url, redirect_uri: &Url) -> bool {
    url.origin() == redirect_uri.origin() && url.path() == redirect_uri.path()
}

fn auth_session_from_redirect(url: &Url) -> Result<AuthSession, String> {
    let fragment = url.fragment().ok_or_else(|| {
        "The SSO redirect did not contain an access token. Check the registered redirect URI."
            .to_owned()
    })?;
    let params: std::collections::HashMap<_, _> = url::form_urlencoded::parse(fragment.as_bytes())
        .into_owned()
        .collect();
    if let Some(error) = params.get("error") {
        let description = params
            .get("error_description")
            .map(String::as_str)
            .unwrap_or("No error description was supplied.");
        return Err(format!("ION API sign-in failed: {error} · {description}"));
    }
    let token = params.get("access_token").ok_or_else(|| {
        "The SSO redirect did not contain an access_token. Check the authorized app configuration."
            .to_owned()
    })?;
    if token.is_empty() {
        return Err("ION API sign-in returned an empty access token.".into());
    }
    let expires_at = params
        .get("expires_in")
        .and_then(|value| value.parse::<u64>().ok())
        .and_then(|seconds| Instant::now().checked_add(Duration::from_secs(seconds)));
    Ok(AuthSession {
        token: token.clone(),
        expires_at,
    })
}

fn ion_mi_url(config: &IonApiConfig) -> Result<Url, String> {
    let mut url = config.ion_base.join(
        "M3/m3api-rest/v2/execute/MNS150MI/GetUserData;metadata=false;maxrecs=1;excludempty=false",
    ).map_err(|_| "Could not build the ION API M3 MI URL.".to_owned())?;
    url.query_pairs_mut()
        .append_pair("_rid", &Uuid::new_v4().to_string());
    Ok(url)
}

fn field<'a>(record: &'a Value, name: &str) -> Option<&'a str> {
    record.get(name).and_then(Value::as_str)
}

fn mi_error(value: &Value) -> Option<String> {
    let result = value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first());
    let source = result.unwrap_or(value);
    let code = field(source, "errorCode").or_else(|| source.get("@code").and_then(Value::as_str));
    let message = field(source, "errorMessage")
        .or_else(|| source.get("Message").and_then(Value::as_str))
        .unwrap_or("M3 rejected the request.");
    let error_field =
        field(source, "errorField").or_else(|| source.get("@field").and_then(Value::as_str));
    let error_type =
        field(source, "errorType").or_else(|| source.get("@type").and_then(Value::as_str));

    let mut parts = Vec::new();
    if let Some(code) = code {
        parts.push(code.to_owned());
    }
    parts.push(message.to_owned());
    if let Some(error_field) = error_field {
        parts.push(format!("field {error_field}"));
    }
    if let Some(error_type) = error_type {
        parts.push(error_type.to_owned());
    }
    Some(parts.join(" · "))
}

async fn probe_ionapi(
    config: &IonApiConfig,
    auth: &AuthSession,
) -> Result<M3ConnectionResult, String> {
    if auth
        .expires_at
        .is_some_and(|expires_at| Instant::now() >= expires_at)
    {
        return Err("The ION API access token expired. Connect again.".into());
    }
    let authorization =
        reqwest::header::HeaderValue::from_str(&format!("Bearer {}", auth.token))
            .map_err(|_| "The ION API access token cannot be sent as an HTTP header.".to_owned())?;
    let client = reqwest::Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| format!("Could not configure the ION API HTTP client: {error}"))?;
    let response = client
        .get(ion_mi_url(config)?)
        .header(ACCEPT, "application/json")
        .header(AUTHORIZATION, authorization)
        .header("x-infor-ionapi-platform", "m3-odin")
        .header("x-infor-ionapi-source", "m3-odin-data-cleanser")
        .send()
        .await
        .map_err(|error| format!("Could not reach the ION API M3 endpoint: {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("Could not read the ION API M3 response: {error}"))?;

    if !status.is_success() {
        if let Ok(value) = serde_json::from_str::<Value>(&body) {
            if let Some(error) = mi_error(&value) {
                return Err(format!("ION API returned HTTP {status}: {error}"));
            }
        }
        return Err(match status {
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
                "ION API rejected the token or this Authorized App does not have M3 MI permission."
                    .into()
            }
            status if status.is_redirection() => {
                "ION API redirected the M3 request. Confirm the production ION API route.".into()
            }
            status => format!("ION API M3 request failed with HTTP {status}."),
        });
    }

    let value: Value = serde_json::from_str(&body)
        .map_err(|_| "ION API returned a non-JSON M3 response.".to_owned())?;
    let failed = value
        .get("nrOfFailedTransactions")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    let terminated = value
        .get("wasTerminated")
        .and_then(Value::as_bool)
        .unwrap_or(false);
    if failed > 0 || terminated {
        return Err(mi_error(&value).unwrap_or_else(|| "M3 reported a failed transaction.".into()));
    }
    let record = value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .and_then(|result| result.get("records"))
        .and_then(Value::as_array)
        .and_then(|records| records.first())
        .ok_or_else(|| {
            "M3 accepted the ION API request but returned no user record from MNS150MI/GetUserData."
                .to_owned()
        })?;

    Ok(M3ConnectionResult {
        connected: true,
        environment: config.ion_base.origin().ascii_serialization(),
        user_id: field(record, "USID").map(str::to_owned),
        company: field(record, "CONO").map(str::to_owned),
        division: field(record, "DIVI").map(str::to_owned),
        language: field(record, "LANC").map(str::to_owned),
        date_format: field(record, "DTFM").map(str::to_owned),
        message: "ION API bearer token accepted by MNS150MI/GetUserData.".into(),
    })
}

fn current_config(state: &IonApiPrototypeState) -> Result<IonApiConfig, String> {
    state
        .config
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
        .ok_or_else(|| "Choose an .ionapi file first.".to_owned())
}

fn current_context(state: &IonApiPrototypeState) -> Result<(IonApiConfig, AuthSession), String> {
    let config = current_config(state)?;
    let auth = state
        .auth
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
        .ok_or_else(|| "Connect with ION API and finish SSO first.".to_owned())?;
    if auth
        .expires_at
        .is_some_and(|expires_at| Instant::now() >= expires_at)
    {
        return Err("The ION API access token expired. Connect again.".into());
    }
    Ok((config, auth))
}

fn authorization_header(auth: &AuthSession) -> Result<reqwest::header::HeaderValue, String> {
    reqwest::header::HeaderValue::from_str(&format!("Bearer {}", auth.token))
        .map_err(|_| "The ION API access token cannot be sent as an HTTP header.".to_owned())
}

async fn ionapi_get_bytes(auth: &AuthSession, url: Url) -> Result<Vec<u8>, String> {
    let client = reqwest::Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(180))
        .build()
        .map_err(|error| format!("Could not configure the ION API HTTP client: {error}"))?;
    let response = client
        .get(url)
        .header(ACCEPT, "application/json")
        .header(AUTHORIZATION, authorization_header(auth)?)
        .header("x-infor-ionapi-platform", "m3-odin")
        .header("x-infor-ionapi-source", "m3-odin-data-cleanser")
        .send()
        .await
        .map_err(|error| format!("Could not reach the ION API: {error}"))?;
    let status = response.status();
    let body = response
        .bytes()
        .await
        .map_err(|error| format!("Could not read the ION API response: {error}"))?;
    if !status.is_success() {
        return Err(match status {
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
                "ION API rejected the token or the Authorized App lacks access to this API."
                    .to_owned()
            }
            reqwest::StatusCode::NOT_FOUND => {
                "The requested ION API metadata resource was not found.".to_owned()
            }
            status => format!("ION API request failed with HTTP {status}."),
        });
    }
    Ok(body.to_vec())
}

async fn ionapi_get_value(auth: &AuthSession, url: Url) -> Result<Value, String> {
    let body = ionapi_get_bytes(auth, url).await?;
    serde_json::from_slice(&body).map_err(|_| "ION API returned a non-JSON response.".to_owned())
}

#[tauri::command]
pub async fn prototype_m3_transaction_metadata(
    state: State<'_, IonApiPrototypeState>,
    program: String,
    transaction: String,
    transaction_type: Option<String>,
) -> Result<Vec<M3FieldMetadata>, String> {
    if program.trim().is_empty() || transaction.trim().is_empty() {
        return Err("Enter both an MI program and transaction.".into());
    }
    let (config, auth) = current_context(&state)?;
    let mut url = config
        .ion_base
        .join("M3/m3api-rest/v2/execute/MRS001MI/LstAdtFieldInf;metadata=false;maxrecs=500;excludempty=false;returncols=FLNM,TYPE,LENG,FLDS")
        .map_err(|_| "Could not build the M3 transaction metadata URL.".to_owned())?;
    url.query_pairs_mut()
        .append_pair("MINM", program.trim())
        .append_pair("TRNM", transaction.trim())
        .append_pair("TRTP", transaction_type.as_deref().unwrap_or("O"))
        .append_pair("_rid", &Uuid::new_v4().to_string());
    let value = ionapi_get_value(&auth, url).await?;
    let failed = value
        .get("nrOfFailedTransactions")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if failed > 0 || value.get("wasTerminated").and_then(Value::as_bool) == Some(true) {
        return Err(
            mi_error(&value).unwrap_or_else(|| "M3 returned a failed metadata transaction.".into())
        );
    }
    let records = value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .and_then(|result| result.get("records"))
        .and_then(Value::as_array)
        .ok_or_else(|| "M3 returned no field metadata for this transaction.".to_owned())?;

    Ok(records
        .iter()
        .filter_map(|record| {
            let name = field(record, "FLNM")?;
            Some(M3FieldMetadata {
                name: name.to_owned(),
                data_type: field(record, "TYPE").map(str::to_owned),
                length: record.get("LENG").and_then(value_as_string),
                description: field(record, "FLDS").map(str::to_owned),
            })
        })
        .collect())
}

fn value_as_string(value: &Value) -> Option<String> {
    value
        .as_str()
        .map(str::to_owned)
        .or_else(|| value.as_i64().map(|number| number.to_string()))
        .or_else(|| value.as_u64().map(|number| number.to_string()))
        .or_else(|| value.as_f64().map(|number| number.to_string()))
}

fn object_text(value: &Value, keys: &[&str]) -> Option<String> {
    keys.iter().find_map(|key| {
        value
            .get(*key)
            .and_then(value_as_string)
            .filter(|text| !text.is_empty())
    })
}

fn object_text_recursive(value: &Value, keys: &[&str]) -> Option<String> {
    if let Some(text) = object_text(value, keys) {
        return Some(text);
    }
    match value {
        Value::Object(map) => map
            .values()
            .find_map(|child| object_text_recursive(child, keys)),
        Value::Array(items) => items
            .iter()
            .find_map(|child| object_text_recursive(child, keys)),
        _ => None,
    }
}

fn collect_objects<'a>(value: &'a Value, objects: &mut Vec<&'a Value>) {
    match value {
        Value::Object(map) => {
            objects.push(value);
            for child in map.values() {
                collect_objects(child, objects);
            }
        }
        Value::Array(items) => {
            for child in items {
                collect_objects(child, objects);
            }
        }
        _ => {}
    }
}

fn parse_json_cache(bytes: &[u8], label: &str) -> Result<Value, String> {
    if bytes.iter().find(|byte| !byte.is_ascii_whitespace()) == Some(&b'<') {
        return Err(format!(
            "MDP returned XML instead of JSON for {label}. The table metadata cache needs XML support or JSON content negotiation."
        ));
    }
    serde_json::from_slice(bytes)
        .map_err(|_| format!("MDP returned an unreadable {label} response."))
}

fn metadata_category(object: &Value) -> String {
    object_text_recursive(
        object,
        &[
            "category",
            "tableCategory",
            "table_category",
            "programCategory",
            "program_category",
            "categoryCode",
            "category_code",
        ],
    )
    .unwrap_or_default()
}

fn metadata_component(object: &Value) -> String {
    object_text_recursive(
        object,
        &[
            "component",
            "tableComponent",
            "table_component",
            "programComponent",
            "program_component",
            "componentCode",
            "component_code",
        ],
    )
    .unwrap_or_default()
}

fn matches_category_component(object: &Value, category: &str, component: &str) -> bool {
    metadata_category(object)
        .trim()
        .eq_ignore_ascii_case(category)
        && metadata_component(object)
            .trim()
            .eq_ignore_ascii_case(component)
}

fn is_master_file_mvx(object: &Value) -> bool {
    matches_category_component(object, "MF", "MVX")
}

fn is_api_mvx(object: &Value) -> bool {
    matches_category_component(object, "API", "MVX")
}

fn parse_table_summaries(bytes: &[u8]) -> Result<Vec<M3TableSummary>, String> {
    let value = parse_json_cache(bytes, "table list")?;
    let mut objects = Vec::new();
    collect_objects(&value, &mut objects);
    let mut tables = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for object in objects {
        if !is_master_file_mvx(object) {
            continue;
        }
        let Some(table_name) = object_text(object, &["tableName", "table_name", "table"]) else {
            continue;
        };
        if seen.insert(table_name.clone()) {
            tables.push(M3TableSummary {
                table_name,
                description: object_text(
                    object,
                    &["description", "tableDescription", "table_description"],
                ),
            });
        }
    }
    Ok(tables)
}

fn parse_program_summaries(bytes: &[u8]) -> Result<Vec<M3ProgramSummary>, String> {
    let value = parse_json_cache(bytes, "program list")?;
    let mut objects = Vec::new();
    collect_objects(&value, &mut objects);
    let mut programs = std::collections::BTreeMap::new();
    for object in objects {
        if !is_api_mvx(object) {
            continue;
        }
        let Some(program_name) =
            object_text(object, &["programName", "program_name", "program", "name"])
        else {
            continue;
        };
        programs
            .entry(program_name.clone())
            .or_insert(M3ProgramSummary {
                program_name,
                description: object_text(
                    object,
                    &["description", "programDescription", "program_description"],
                ),
            });
    }
    Ok(programs.into_values().collect())
}

fn table_response_diagnostic(bytes: &[u8]) -> String {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else {
        return "The MDP response was not JSON.".to_owned();
    };
    let mut objects = Vec::new();
    collect_objects(&value, &mut objects);
    let mut table_objects = Vec::new();
    let mut categories = std::collections::BTreeSet::new();
    let mut components = std::collections::BTreeSet::new();
    for object in &objects {
        if object_text(object, &["tableName", "table_name", "table"]).is_none() {
            continue;
        }
        table_objects.push(*object);
        let category = metadata_category(object);
        let component = metadata_component(object);
        if !category.is_empty() {
            categories.insert(category);
        }
        if !component.is_empty() {
            components.insert(component);
        }
    }
    let keys = table_objects
        .first()
        .and_then(|object| object.as_object())
        .map(|object| object.keys().cloned().collect::<Vec<_>>().join(", "))
        .unwrap_or_else(|| "none".to_owned());
    format!(
        "Found {} table rows. Keys: {}. Categories: {:?}. Components: {:?}.",
        table_objects.len(),
        keys,
        categories.into_iter().take(10).collect::<Vec<_>>(),
        components.into_iter().take(10).collect::<Vec<_>>()
    )
}

fn parse_table_column_rows(value: &Value) -> Result<Vec<M3TableColumn>, String> {
    let mut objects = Vec::new();
    collect_objects(value, &mut objects);
    let mut columns = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for object in &objects {
        let Some(name) = object_text(
            object,
            &[
                "columnName",
                "column_name",
                "fieldName",
                "field_name",
                "column",
            ],
        ) else {
            continue;
        };
        if seen.insert(name.clone()) {
            columns.push(M3TableColumn {
                name,
                data_type: object_text(object, &["dataType", "data_type", "type"]),
                length: object_text(object, &["length"]),
                decimals: object_text(object, &["decimal", "decimals"]),
                key_count: object_text(object, &["keyCount", "key_count"]),
                description: object_text(object, &["description", "columnDescription"]),
            });
        }
    }
    if columns.is_empty() {
        let keys = objects
            .iter()
            .find(|object| object.as_object().is_some_and(|value| !value.is_empty()))
            .and_then(|object| object.as_object())
            .map(|object| object.keys().cloned().collect::<Vec<_>>().join(", "))
            .unwrap_or_else(|| "none".to_owned());
        return Err(format!("MDP returned no table-column rows. Keys: {keys}"));
    }
    Ok(columns)
}

fn table_cache_dir(app: &AppHandle, tenant: &str) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Could not resolve the local data directory: {error}"))?
        .join("m3-table-metadata")
        .join(tenant);
    std::fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the table metadata cache: {error}"))?;
    Ok(directory)
}

fn mdp_endpoint(config: &IonApiConfig, endpoint: &str) -> Result<Url, String> {
    config
        .ion_base
        .join(&format!("M3/mdprest/{endpoint}"))
        .map_err(|_| format!("Could not build the MDP {endpoint} URL."))
}

fn table_cache_paths(directory: &Path) -> (PathBuf, PathBuf) {
    (
        directory.join("master-tables-v2.json"),
        directory.join("version.json"),
    )
}

async fn download_table_cache(
    app: &AppHandle,
    config: &IonApiConfig,
    auth: &AuthSession,
) -> Result<PathBuf, String> {
    let directory = table_cache_dir(app, &config.tenant)?;
    let version =
        ionapi_get_bytes(auth, mdp_endpoint(config, "analytics/getMetadataVersion")?).await?;
    let tables_bytes = ionapi_get_bytes(auth, mdp_endpoint(config, "les/getTables")?).await?;
    let summaries = parse_table_summaries(&tables_bytes)?;
    if summaries.is_empty() {
        let raw_path = directory.join("tables-raw-debug.json");
        let _ = std::fs::write(&raw_path, &tables_bytes);
        return Err(format!(
            "MDP returned no tables matching Category=MF and Component=MVX. {} Raw response: {}",
            table_response_diagnostic(&tables_bytes),
            raw_path.display()
        ));
    }

    let (tables_path, version_path) = table_cache_paths(&directory);
    let tables_json = serde_json::to_vec_pretty(&summaries)
        .map_err(|error| format!("Could not serialize the table cache: {error}"))?;
    std::fs::write(&tables_path, tables_json)
        .map_err(|error| format!("Could not write the cached M3 table list: {error}"))?;
    std::fs::write(&version_path, version)
        .map_err(|error| format!("Could not write the M3 metadata version: {error}"))?;
    Ok(directory)
}

async fn ensure_table_cache_available(
    app: &AppHandle,
    state: &IonApiPrototypeState,
    refresh: bool,
) -> Result<PathBuf, String> {
    let config = current_config(state)?;
    let directory = table_cache_dir(app, &config.tenant)?;
    let (tables_path, _) = table_cache_paths(&directory);
    if !refresh && tables_path.is_file() {
        return Ok(directory);
    }
    let (_, auth) = current_context(state)?;
    download_table_cache(app, &config, &auth).await
}

#[tauri::command]
pub async fn prototype_table_catalog(
    app: AppHandle,
    state: State<'_, IonApiPrototypeState>,
    refresh: Option<bool>,
) -> Result<Vec<M3TableSummary>, String> {
    let directory = ensure_table_cache_available(&app, &state, refresh.unwrap_or(false)).await?;
    let (tables_path, _) = table_cache_paths(&directory);
    let bytes = std::fs::read(tables_path)
        .map_err(|error| format!("Could not read the cached M3 table list: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|_| "The cached M3 table list is unreadable. Refresh the catalog.".to_owned())
}

fn table_column_cache_name(table_name: &str) -> Result<String, String> {
    if table_name.is_empty()
        || !table_name.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })
    {
        return Err("The M3 table name is invalid.".into());
    }
    Ok(format!("columns-v1-{table_name}.json"))
}

#[tauri::command]
pub async fn prototype_table_columns(
    app: AppHandle,
    state: State<'_, IonApiPrototypeState>,
    table_name: String,
    refresh: Option<bool>,
) -> Result<Vec<M3TableColumn>, String> {
    let table_name = table_name.trim().to_uppercase();
    if table_name.is_empty() {
        return Err("Choose an M3 table first.".into());
    }
    let config = current_config(&state)?;
    let directory = table_cache_dir(&app, &config.tenant)?;
    let cache_path = directory.join(table_column_cache_name(&table_name)?);
    if !refresh.unwrap_or(false) && cache_path.is_file() {
        let bytes = std::fs::read(cache_path)
            .map_err(|error| format!("Could not read the cached table columns: {error}"))?;
        return serde_json::from_slice(&bytes)
            .map_err(|_| "The cached table columns are unreadable. Refresh them.".to_owned());
    }

    let (_, auth) = current_context(&state)?;
    let mut url = config
        .ion_base
        .join(&format!(
            "M3/mdprest/les/getColumnsUsedByTable/{table_name}/MVX"
        ))
        .map_err(|_| "Could not build the MDP table-column URL.".to_owned())?;
    url.query_pairs_mut().append_pair("langId", "GB");
    let value = ionapi_get_value(&auth, url).await?;
    let columns = parse_table_column_rows(&value)?;
    let bytes = serde_json::to_vec_pretty(&columns)
        .map_err(|error| format!("Could not serialize the table-column cache: {error}"))?;
    std::fs::write(cache_path, bytes)
        .map_err(|error| format!("Could not write the table-column cache: {error}"))?;
    Ok(columns)
}

fn program_cache_paths(directory: &Path) -> (PathBuf, PathBuf) {
    (
        directory.join("api-programs-v1.json"),
        directory.join("program-version.json"),
    )
}

async fn download_program_cache(
    app: &AppHandle,
    config: &IonApiConfig,
    auth: &AuthSession,
) -> Result<PathBuf, String> {
    let directory = table_cache_dir(app, &config.tenant)?;
    let version =
        ionapi_get_bytes(auth, mdp_endpoint(config, "analytics/getMetadataVersion")?).await?;
    let programs_bytes = ionapi_get_bytes(auth, mdp_endpoint(config, "les/getPrograms")?).await?;
    let programs = parse_program_summaries(&programs_bytes)?;
    if programs.is_empty() {
        return Err("MDP returned no programs matching Category=API and Component=MVX.".into());
    }
    let (programs_path, version_path) = program_cache_paths(&directory);
    let programs_json = serde_json::to_vec_pretty(&programs)
        .map_err(|error| format!("Could not serialize the program cache: {error}"))?;
    std::fs::write(&programs_path, programs_json)
        .map_err(|error| format!("Could not write the cached M3 programs: {error}"))?;
    std::fs::write(&version_path, version)
        .map_err(|error| format!("Could not write the program metadata version: {error}"))?;
    Ok(directory)
}

async fn ensure_program_cache_available(
    app: &AppHandle,
    state: &IonApiPrototypeState,
    refresh: bool,
) -> Result<PathBuf, String> {
    let config = current_config(state)?;
    let directory = table_cache_dir(app, &config.tenant)?;
    let (programs_path, _) = program_cache_paths(&directory);
    if !refresh && programs_path.is_file() {
        return Ok(directory);
    }
    let (_, auth) = current_context(state)?;
    download_program_cache(app, &config, &auth).await
}

#[tauri::command]
pub async fn prototype_program_catalog(
    app: AppHandle,
    state: State<'_, IonApiPrototypeState>,
    refresh: Option<bool>,
) -> Result<Vec<M3ProgramSummary>, String> {
    let directory = ensure_program_cache_available(&app, &state, refresh.unwrap_or(false)).await?;
    let (programs_path, _) = program_cache_paths(&directory);
    let bytes = std::fs::read(programs_path)
        .map_err(|error| format!("Could not read the cached M3 programs: {error}"))?;
    serde_json::from_slice(&bytes)
        .map_err(|_| "The cached M3 program list is unreadable. Refresh the catalog.".to_owned())
}

fn transaction_cache_name(program: &str) -> Result<String, String> {
    if program.is_empty()
        || !program.chars().all(|character| {
            character.is_ascii_alphanumeric() || character == '_' || character == '-'
        })
    {
        return Err("The MI program name is invalid.".into());
    }
    Ok(format!("transactions-v1-{program}.json"))
}

fn parse_transaction_summaries(value: &Value) -> Result<Vec<M3TransactionSummary>, String> {
    let failed = value
        .get("nrOfFailedTransactions")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if failed > 0 || value.get("wasTerminated").and_then(Value::as_bool) == Some(true) {
        return Err(
            mi_error(value).unwrap_or_else(|| "M3 returned a failed transaction-list call.".into())
        );
    }
    let records = value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .and_then(|result| result.get("records"))
        .and_then(Value::as_array)
        .ok_or_else(|| "M3 returned no transaction records.".to_owned())?;
    let mut transactions = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for record in records {
        let Some(transaction_name) = object_text(
            record,
            &[
                "TRNM",
                "TRN",
                "transactionName",
                "transaction_name",
                "transaction",
            ],
        ) else {
            let keys = record
                .as_object()
                .map(|object| object.keys().cloned().collect::<Vec<_>>().join(", "))
                .unwrap_or_else(|| "none".to_owned());
            return Err(format!(
                "MRS001MI/LstTransactions returned records without a transaction-name field. Keys: {keys}"
            ));
        };
        if seen.insert(transaction_name.clone()) {
            transactions.push(M3TransactionSummary {
                transaction_name,
                description: object_text(
                    record,
                    &[
                        "TRDS",
                        "TX40",
                        "TX15",
                        "description",
                        "transactionDescription",
                    ],
                ),
            });
        }
    }
    Ok(transactions)
}

async fn fetch_program_transactions(
    config: &IonApiConfig,
    auth: &AuthSession,
    program: &str,
) -> Result<Vec<M3TransactionSummary>, String> {
    let mut url = config
        .ion_base
        .join("M3/m3api-rest/v2/execute/MRS001MI/LstTransactions;metadata=false;maxrecs=1000;excludempty=false")
        .map_err(|_| "Could not build the MRS001MI/LstTransactions URL.".to_owned())?;
    url.query_pairs_mut()
        .append_pair("MINM", program)
        .append_pair("_rid", &Uuid::new_v4().to_string());
    let value = ionapi_get_value(auth, url).await?;
    parse_transaction_summaries(&value)
}

#[tauri::command]
pub async fn prototype_m3_program_transactions(
    app: AppHandle,
    state: State<'_, IonApiPrototypeState>,
    program: String,
    refresh: Option<bool>,
) -> Result<Vec<M3TransactionSummary>, String> {
    let program = program.trim().to_uppercase();
    if program.is_empty() {
        return Err("Choose an MI program first.".into());
    }
    let config = current_config(&state)?;
    let directory = table_cache_dir(&app, &config.tenant)?;
    let cache_path = directory.join(transaction_cache_name(&program)?);
    if !refresh.unwrap_or(false) && cache_path.is_file() {
        let bytes = std::fs::read(cache_path)
            .map_err(|error| format!("Could not read the cached transactions: {error}"))?;
        return serde_json::from_slice(&bytes)
            .map_err(|_| "The cached transaction list is unreadable. Refresh it.".to_owned());
    }

    let (_, auth) = current_context(&state)?;
    let transactions = fetch_program_transactions(&config, &auth, &program).await?;
    let bytes = serde_json::to_vec_pretty(&transactions)
        .map_err(|error| format!("Could not serialize the transaction cache: {error}"))?;
    std::fs::write(cache_path, bytes)
        .map_err(|error| format!("Could not write the transaction cache: {error}"))?;
    Ok(transactions)
}

#[tauri::command]
pub async fn prototype_load_ionapi(
    app: AppHandle,
    state: State<'_, IonApiPrototypeState>,
    path: String,
) -> Result<IonApiSummary, String> {
    let path = Path::new(&path);
    let (config, source_file) = load_ionapi_file(path)?;
    let remembered = save_ionapi_path(&app, path).is_ok();
    let summary = connection_summary(&config, source_file, remembered);
    *state
        .config
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(config);
    *state.auth.lock().unwrap_or_else(|error| error.into_inner()) = None;
    Ok(summary)
}

#[tauri::command]
pub async fn prototype_restore_ionapi(
    app: AppHandle,
    state: State<'_, IonApiPrototypeState>,
) -> Result<Option<IonApiSummary>, String> {
    let Some(path) = read_saved_ionapi_path(&app)? else {
        return Ok(None);
    };
    if !path.is_file() {
        let _ = clear_saved_ionapi_path(&app);
        return Err(format!(
            "The remembered .ionapi file no longer exists: {}",
            path.display()
        ));
    }
    let (config, source_file) = load_ionapi_file(&path)?;
    let summary = connection_summary(&config, source_file, true);
    *state
        .config
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(config);
    *state.auth.lock().unwrap_or_else(|error| error.into_inner()) = None;
    Ok(Some(summary))
}

#[tauri::command]
pub async fn prototype_start_ionapi_auth(
    app: AppHandle,
    state: State<'_, IonApiPrototypeState>,
) -> Result<(), String> {
    let config = state
        .config
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
        .ok_or_else(|| "Choose an .ionapi file first.".to_owned())?;
    let auth_url = authorization_url(&config)?;
    *state.auth.lock().unwrap_or_else(|error| error.into_inner()) = None;

    let previous = state
        .auth_window
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take();
    if let Some(previous) = previous {
        if let Some(window) = app.get_webview_window(&previous) {
            window.close().map_err(|error| {
                format!("Could not close the previous ION API sign-in window: {error}")
            })?;
        }
    }

    let label = format!("ionapi-auth-{}", Uuid::new_v4());
    let navigation_state = state.inner().clone();
    let navigation_app = app.clone();
    let navigation_label = label.clone();
    let redirect_uri = config.redirect_uri.clone();
    let profile = auth_profile_dir(&app)?;
    let window = WebviewWindowBuilder::new(&app, &label, WebviewUrl::External(auth_url))
        .title("ION API sign-in — experimental prototype")
        .inner_size(980.0, 720.0)
        .min_inner_size(680.0, 520.0)
        .data_directory(profile)
        .on_navigation(move |url| {
            if !is_redirect_url(url, &redirect_uri) {
                return true;
            }
            let close_app = navigation_app.clone();
            let close_label = navigation_label.clone();
            let _ = navigation_app.run_on_main_thread(move || {
                if let Some(window) = close_app.get_webview_window(&close_label) {
                    let _ = window.close();
                }
            });
            match auth_session_from_redirect(url) {
                Ok(session) => {
                    *navigation_state
                        .auth
                        .lock()
                        .unwrap_or_else(|error| error.into_inner()) = Some(session);
                    let _ = navigation_app.emit(AUTH_COMPLETE_EVENT, ());
                }
                Err(error) => {
                    let _ = navigation_app.emit(AUTH_FAILED_EVENT, error);
                }
            }
            false
        })
        .build()
        .map_err(|error| format!("Could not open the ION API sign-in window: {error}"))?;

    *state
        .auth_window
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(label.clone());
    let window_state = state.inner().clone();
    let event_label = label;
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let mut current = window_state
                .auth_window
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if current.as_ref().is_some_and(|label| label == &event_label) {
                *current = None;
            }
        }
    });
    window
        .set_focus()
        .map_err(|error| format!("Could not focus the ION API sign-in window: {error}"))?;
    Ok(())
}

#[tauri::command]
pub async fn prototype_test_ionapi_connection(
    state: State<'_, IonApiPrototypeState>,
) -> Result<M3ConnectionResult, String> {
    let config = state
        .config
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
        .ok_or_else(|| "Choose an .ionapi file first.".to_owned())?;
    let auth = state
        .auth
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
        .ok_or_else(|| "Connect with ION API and finish SSO first.".to_owned())?;
    probe_ionapi(&config, &auth).await
}

#[tauri::command]
pub async fn prototype_forget_ionapi(
    app: AppHandle,
    state: State<'_, IonApiPrototypeState>,
) -> Result<(), String> {
    *state
        .config
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = None;
    *state.auth.lock().unwrap_or_else(|error| error.into_inner()) = None;
    let label = state
        .auth_window
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take();
    if let Some(label) = label {
        if let Some(window) = app.get_webview_window(&label) {
            let _ = window.clear_all_browsing_data();
            window
                .close()
                .map_err(|error| format!("Could not close the ION API sign-in window: {error}"))?;
        }
    }
    clear_saved_ionapi_path(&app)?;
    let _ = clear_auth_profile(&app);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const TEST_IONAPI: &str = r#"{
        "ti": "TENANT_DEV",
        "ci": "client-id",
        "cs": "client-secret",
        "iu": "https://ion.example",
        "pu": "https://sso.example/tenant/as/",
        "oa": "authorization.oauth2",
        "ru": "http://localhost:8080"
    }"#;

    fn config() -> IonApiConfig {
        parse_ionapi(TEST_IONAPI).expect("valid ionapi")
    }

    #[test]
    fn parses_registration_and_builds_tenant_base() {
        let config = config();
        assert_eq!(config.tenant, "TENANT_DEV");
        assert_eq!(config.ion_base.as_str(), "https://ion.example/TENANT_DEV/");
    }

    #[test]
    fn builds_implicit_authorization_url() {
        let url = authorization_url(&config()).expect("authorization URL");
        let params: std::collections::HashMap<_, _> = url.query_pairs().into_owned().collect();
        assert_eq!(
            params.get("client_id").map(String::as_str),
            Some("client-id")
        );
        assert_eq!(
            params.get("redirect_uri").map(String::as_str),
            Some("http://localhost:8080")
        );
        assert_eq!(
            params.get("response_type").map(String::as_str),
            Some("token")
        );
    }

    #[test]
    fn reads_token_from_registered_redirect() {
        let url = Url::parse(
            "http://localhost:8080#access_token=test-token&token_type=Bearer&expires_in=3600",
        )
        .expect("redirect URL");
        let session = auth_session_from_redirect(&url).expect("auth session");
        assert_eq!(session.token, "test-token");
        assert!(session.expires_at.is_some());
    }

    #[test]
    fn reports_oauth_error_without_exposing_token() {
        let url =
            Url::parse("http://localhost:8080#error=access_denied&error_description=User+denied")
                .expect("redirect URL");
        let error = match auth_session_from_redirect(&url) {
            Ok(_) => panic!("OAuth error redirect unexpectedly succeeded"),
            Err(error) => error,
        };
        assert!(error.contains("access_denied"));
        assert!(error.contains("User denied"));
    }

    #[test]
    fn builds_m3_mi_path_under_ion_tenant() {
        let url = ion_mi_url(&config()).expect("MI URL");
        assert_eq!(
            url.path(),
            "/TENANT_DEV/M3/m3api-rest/v2/execute/MNS150MI/GetUserData;metadata=false;maxrecs=1;excludempty=false"
        );
        assert!(url.query().is_some_and(|query| query.contains("_rid=")));
    }

    #[test]
    fn parses_program_transactions_in_response_order() {
        let value: Value = serde_json::from_str(
            r#"{"results":[{"records":[
                {"TRNM":"LstByNumber","TRDS":"List customers by number"},
                {"TRNM":"Add","TRDS":"Add customer"},
                {"TRNM":"LstByNumber","TRDS":"Duplicate"}
            ]}],"nrOfFailedTransactions":0,"wasTerminated":false}"#,
        )
        .expect("transaction response");
        let transactions = parse_transaction_summaries(&value).expect("transactions");
        assert_eq!(transactions.len(), 2);
        assert_eq!(transactions[0].transaction_name, "LstByNumber");
        assert_eq!(
            transactions[0].description.as_deref(),
            Some("List customers by number")
        );
        assert_eq!(transactions[1].transaction_name, "Add");
    }

    #[test]
    fn caches_only_api_mvx_programs() {
        let programs = br#"{"resultElements":{"list":[
            {"programName":"CRS610MI","category":"API","component":"MVX","description":"Customer API"},
            {"programName":"MMS200MI","category":"API","component":"MVX","description":"Item API"},
            {"programName":"CRS610","category":"API","component":"MVS","description":"Wrong component"},
            {"programName":"RPS100","category":"BATCH","component":"MVX","description":"Wrong category"}
        ]}}"#;
        let parsed = parse_program_summaries(programs).expect("program metadata");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].program_name, "CRS610MI");
        assert_eq!(parsed[0].description.as_deref(), Some("Customer API"));
        assert_eq!(parsed[1].program_name, "MMS200MI");
    }

    #[test]
    fn caches_only_master_file_mvx_tables_and_columns() {
        let tables = br#"{"resultElements":{"list":[
            {"tableName":"OCUSMA","category":"MF","component":"MVX","description":"Customer master"},
            {"tableName":"MITMAS","category":"MF","component":"MVX","description":"Item master"},
            {"tableName":"CSYTAB","category":"MF","component":"MVS","description":"Not MVX"}
        ]}}"#;
        let parsed = parse_table_summaries(tables).expect("table metadata");
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].table_name, "OCUSMA");
        assert_eq!(parsed[0].description.as_deref(), Some("Customer master"));
        assert_eq!(parsed[1].table_name, "MITMAS");

        let columns: Value = serde_json::from_str(
            r#"{"resultElements":{"list":[
                {"columnName":"CUNO","dataType":"String","length":10,"decimal":0,"keyCount":"1","description":"Customer number"},
                {"columnName":"CUNM","dataType":"String","length":36,"decimal":0,"keyCount":"N","description":"Customer name"},
                {"columnName":"CUA1","dataType":"String","length":36,"decimal":0,"keyCount":"N","description":"Address line 1"}
            ]}}"#,
        )
        .expect("column metadata");
        let ocusma = parse_table_column_rows(&columns).expect("columns");
        assert_eq!(ocusma.len(), 3);
        assert_eq!(ocusma[0].name, "CUNO");
        assert_eq!(ocusma[0].length.as_deref(), Some("10"));
        assert_eq!(ocusma[0].key_count.as_deref(), Some("1"));
        assert_eq!(ocusma[1].name, "CUNM");
        assert_eq!(ocusma[1].length.as_deref(), Some("36"));
        assert_eq!(ocusma[2].name, "CUA1");
    }
}
