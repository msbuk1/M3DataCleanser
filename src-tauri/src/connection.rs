//! Release-1 ION API connection.
//!
//! The administrator supplies a backend-service `.ionapi` file. The client
//! secret (and optional service-account keys) stays in that file and in memory;
//! only the file path and non-secret tenant/client metadata are persisted.
//! Access tokens are memory-only and are requested again when they expire.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use reqwest::header::{ACCEPT, AUTHORIZATION, CONTENT_TYPE};
use reqwest::redirect::Policy;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Manager, State};
use url::Url;
use uuid::Uuid;

use crate::project::TenantBinding;

const SAVED_FILE: &str = "ionapi-connection.json";
const MAX_FILE_BYTES: u64 = 64 * 1024;
const TOKEN_MARGIN_SECONDS: u64 = 30;
const REQUEST_TIMEOUT_SECONDS: u64 = 30;

#[derive(Clone)]
pub struct IonApiConfig {
    app_name: String,
    tenant: String,
    client_id: String,
    client_secret: String,
    host: String,
    token_url: Url,
    service_account: Option<ServiceAccount>,
    scope: Option<String>,
}

impl std::fmt::Debug for IonApiConfig {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        formatter
            .debug_struct("IonApiConfig")
            .field("app_name", &self.app_name)
            .field("tenant", &self.tenant)
            .field("host", &self.host)
            .field("token_url", &self.token_url.as_str())
            .field(
                "grant_type",
                &if self.service_account.is_some() {
                    "password"
                } else {
                    "client_credentials"
                },
            )
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
struct ServiceAccount {
    access_key: String,
    secret_key: String,
}

#[derive(Clone)]
struct AccessToken {
    value: String,
    expires_at: Option<Instant>,
}

impl AccessToken {
    fn valid(&self) -> bool {
        self.expires_at
            .is_none_or(|expires_at| Instant::now() < expires_at)
    }

    fn remaining_seconds(&self) -> Option<u64> {
        self.expires_at
            .and_then(|expires_at| expires_at.checked_duration_since(Instant::now()))
            .map(|duration| duration.as_secs())
    }
}

#[derive(Clone, Debug)]
pub(crate) struct UserContext {
    pub user_id: Option<String>,
    pub company: Option<String>,
    pub division: Option<String>,
    pub language: Option<String>,
    pub date_format: Option<String>,
}

#[derive(Debug, Clone, Serialize)]
pub struct IonConnectionSummary {
    pub source_file: String,
    pub source_path: String,
    pub app_name: String,
    pub host: String,
    pub tenant: String,
    pub grant_type: String,
    pub service_account: bool,
    pub remembered: bool,
    pub client_id_hint: String,
}

#[derive(Debug, Clone, Serialize)]
pub struct IonConnectionStatus {
    pub loaded: bool,
    pub connected: bool,
    pub summary: Option<IonConnectionSummary>,
    pub user_id: Option<String>,
    pub company: Option<String>,
    pub division: Option<String>,
    pub language: Option<String>,
    pub date_format: Option<String>,
    pub expires_in: Option<u64>,
    pub message: String,
}

#[derive(Default)]
struct ConnectionInner {
    config: Option<IonApiConfig>,
    summary: Option<IonConnectionSummary>,
    token: Option<AccessToken>,
    user: Option<UserContext>,
}

#[derive(Default)]
pub struct ConnectionState {
    inner: Mutex<ConnectionInner>,
}

#[derive(Deserialize)]
struct IonApiFile {
    #[serde(default)]
    cn: String,
    ti: String,
    ci: String,
    cs: String,
    iu: String,
    pu: String,
    ot: String,
    #[serde(default)]
    saak: String,
    #[serde(default)]
    sask: String,
    #[serde(default)]
    sc: Option<Value>,
}

#[derive(Deserialize, Serialize)]
struct SavedIonApi {
    path: String,
}

fn saved_path(app: &AppHandle) -> Result<PathBuf, String> {
    let directory = app
        .path()
        .app_local_data_dir()
        .map_err(|error| format!("Could not resolve the app-local data directory: {error}"))?;
    fs::create_dir_all(&directory)
        .map_err(|error| format!("Could not create the app-local data directory: {error}"))?;
    Ok(directory.join(SAVED_FILE))
}

fn legacy_saved_path(app: &AppHandle) -> Option<PathBuf> {
    app.path().app_config_dir().ok().map(|directory| directory.join(SAVED_FILE))
}

fn read_path_file(path: &Path) -> Result<Option<PathBuf>, String> {
    if !path.is_file() {
        return Ok(None);
    }
    let contents = fs::read_to_string(path)
        .map_err(|error| format!("Could not read the saved .ionapi path: {error}"))?;
    let saved: SavedIonApi = serde_json::from_str(&contents)
        .map_err(|error| format!("The saved .ionapi path is invalid: {error}"))?;
    Ok(Some(PathBuf::from(saved.path)))
}

fn read_saved_path(app: &AppHandle) -> Result<Option<PathBuf>, String> {
    if let Some(path) = read_path_file(&saved_path(app)?)? {
        return Ok(Some(path));
    }
    // Older development builds kept the path in the roaming app-config
    // directory. Read it once so the remembered credential survives the move.
    if let Some(legacy) = legacy_saved_path(app) {
        if let Some(path) = read_path_file(&legacy)? {
            let _ = write_saved_path(app, &path);
            return Ok(Some(path));
        }
    }
    Ok(None)
}

fn write_saved_path(app: &AppHandle, path: &Path) -> Result<(), String> {
    let saved = SavedIonApi {
        path: crate::project::display_path(path),
    };
    let contents = serde_json::to_vec(&saved)
        .map_err(|error| format!("Could not serialize the .ionapi path: {error}"))?;
    let destination = saved_path(app)?;
    fs::write(destination, contents)
        .map_err(|error| format!("Could not remember the .ionapi path: {error}"))
}

fn clear_saved_path(app: &AppHandle) -> Result<(), String> {
    let mut paths = vec![saved_path(app)?];
    if let Some(legacy) = legacy_saved_path(app) {
        paths.push(legacy);
    }
    for path in paths {
        match fs::remove_file(path) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(format!("Could not clear the saved .ionapi path: {error}")),
        }
    }
    Ok(())
}

fn client_id_hint(client_id: &str) -> String {
    let characters: Vec<char> = client_id.chars().collect();
    if characters.len() <= 4 {
        return "…".into();
    }
    let prefix: String = characters.iter().take(4).collect();
    format!("{prefix}…")
}

fn parse_ionapi(contents: &str) -> Result<IonApiConfig, String> {
    let contents = contents.trim_start_matches('\u{feff}');
    let file: IonApiFile = serde_json::from_str(contents).map_err(|_| {
        "The selected file is not a valid .ionapi JSON configuration.".to_owned()
    })?;
    if file.ti.trim().is_empty() || file.ci.trim().is_empty() || file.cs.trim().is_empty() {
        return Err("The .ionapi file is missing its tenant, client ID, or client secret.".into());
    }
    if file.ti.chars().count() > 128
        || !file
            .ti
            .chars()
            .all(|character| character.is_ascii_alphanumeric() || matches!(character, '_' | '-'))
    {
        return Err("The .ionapi tenant identifier is invalid.".into());
    }

    let api_url = Url::parse(file.iu.trim())
        .map_err(|_| "The .ionapi ION API URL is invalid.".to_owned())?;
    let provider = Url::parse(file.pu.trim())
        .map_err(|_| "The .ionapi authorization URL is invalid.".to_owned())?;
    let token_url = provider
        .join(file.ot.trim().trim_start_matches('/'))
        .map_err(|_| "The .ionapi token path is invalid.".to_owned())?;
    if token_url.origin() != provider.origin() {
        return Err("The .ionapi token path must stay on the authorization host.".into());
    }
    for url in [&api_url, &provider, &token_url] {
        if url.scheme() != "https" || url.host_str().is_none() {
            return Err("ION API and token endpoints must use HTTPS.".into());
        }
        if url.username() != "" || url.password().is_some() {
            return Err("The .ionapi endpoints must not contain credentials.".into());
        }
    }

    let access_key = file.saak.trim();
    let secret_key = file.sask.trim();
    if access_key.is_empty() != secret_key.is_empty() {
        return Err(
            "The .ionapi service-account keys are incomplete; provide both or neither.".into(),
        );
    }
    let service_account = if access_key.is_empty() {
        None
    } else {
        Some(ServiceAccount {
            access_key: access_key.to_owned(),
            secret_key: secret_key.to_owned(),
        })
    };

    let app_name = if file.cn.trim().is_empty() {
        "ION API application".to_owned()
    } else {
        file.cn.trim().to_owned()
    };
    let scope = match file.sc.as_ref() {
        Some(Value::String(scope)) => Some(scope.trim().to_owned()).filter(|scope| !scope.is_empty()),
        Some(Value::Array(scopes)) => {
            let scopes: Vec<String> = scopes
                .iter()
                .filter_map(Value::as_str)
                .map(str::trim)
                .filter(|scope| !scope.is_empty())
                .map(str::to_owned)
                .collect();
            (!scopes.is_empty()).then(|| scopes.join(" "))
        }
        _ => None,
    };

    Ok(IonApiConfig {
        app_name,
        tenant: file.ti.trim().to_owned(),
        client_id: file.ci.trim().to_owned(),
        client_secret: file.cs.trim().to_owned(),
        host: api_url.origin().ascii_serialization(),
        token_url,
        service_account,
        scope,
    })
}

fn load_config(path: &Path) -> Result<(IonApiConfig, IonConnectionSummary), String> {
    let metadata = fs::metadata(path)
        .map_err(|_| "The selected .ionapi file could not be read.".to_owned())?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err("The .ionapi file is unexpectedly large.".into());
    }
    let contents = fs::read_to_string(path)
        .map_err(|_| "The selected .ionapi file could not be read as UTF-8.".to_owned())?;
    let config = parse_ionapi(&contents)?;
    let source_file = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or("ionapi")
        .to_owned();
    let summary = IonConnectionSummary {
        source_file,
        source_path: crate::project::display_path(path),
        app_name: config.app_name.clone(),
        host: config.host.clone(),
        tenant: config.tenant.clone(),
        grant_type: if config.service_account.is_some() {
            "password"
        } else {
            "client_credentials"
        }
        .into(),
        service_account: config.service_account.is_some(),
        remembered: true,
        client_id_hint: client_id_hint(&config.client_id),
    };
    Ok((config, summary))
}

fn redact(message: String, config: &IonApiConfig) -> String {
    let mut message = message;
    let mut secrets = vec![config.client_secret.as_str()];
    if let Some(account) = &config.service_account {
        secrets.push(account.access_key.as_str());
        secrets.push(account.secret_key.as_str());
    }
    for secret in secrets {
        if !secret.is_empty() {
            message = message.replace(secret, "[redacted]");
        }
    }
    message
}

fn token_form(config: &IonApiConfig) -> Vec<(&'static str, String)> {
    let mut form = Vec::new();
    if let Some(account) = &config.service_account {
        form.push(("grant_type", "password".to_owned()));
        form.push(("username", account.access_key.clone()));
        form.push(("password", account.secret_key.clone()));
    } else {
        form.push(("grant_type", "client_credentials".to_owned()));
    }
    form.push(("client_id", config.client_id.clone()));
    form.push(("client_secret", config.client_secret.clone()));
    if let Some(scope) = &config.scope {
        form.push(("scope", scope.clone()));
    }
    form
}

fn parse_token_response(value: &Value) -> Result<AccessToken, String> {
    let token = value
        .get("access_token")
        .and_then(Value::as_str)
        .filter(|token| !token.is_empty())
        .ok_or_else(|| "ION API returned no access token.".to_owned())?;
    let expires_at = value.get("expires_in").and_then(Value::as_u64).and_then(|seconds| {
        let seconds = seconds.saturating_sub(TOKEN_MARGIN_SECONDS).max(1);
        Instant::now().checked_add(Duration::from_secs(seconds))
    });
    Ok(AccessToken {
        value: token.to_owned(),
        expires_at,
    })
}

fn token_error(value: &Value) -> Option<String> {
    let error = value.get("error").and_then(Value::as_str)?;
    let description = value
        .get("error_description")
        .and_then(Value::as_str)
        .unwrap_or("No description was returned.");
    Some(format!("{error}: {description}"))
}

async fn request_token(config: &IonApiConfig) -> Result<AccessToken, String> {
    let client = reqwest::Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(REQUEST_TIMEOUT_SECONDS))
        .build()
        .map_err(|error| format!("Could not configure the ION API HTTP client: {error}"))?;
    let response = client
        .post(config.token_url.clone())
        .header(ACCEPT, "application/json")
        .header(CONTENT_TYPE, "application/x-www-form-urlencoded")
        .form(&token_form(config))
        .send()
        .await
        .map_err(|error| {
            redact(
                format!("Could not reach the ION API token endpoint: {error}"),
                config,
            )
        })?;
    let status = response.status();
    let body = response.text().await.unwrap_or_default();
    let value = serde_json::from_str::<Value>(&body).ok();
    if !status.is_success() {
        let detail = value
            .as_ref()
            .and_then(token_error)
            .unwrap_or_else(|| format!("HTTP {status}"));
        return Err(redact(
            format!(
                "ION API token request failed ({detail}). Confirm the Authorized App is a backend service with the {} grant.",
                if config.service_account.is_some() {
                    "service-account password"
                } else {
                    "client-credentials"
                }
            ),
            config,
        ));
    }
    let value = value.ok_or_else(|| "ION API returned a non-JSON token response.".to_owned())?;
    parse_token_response(&value).map_err(|error| redact(error, config))
}

pub(crate) fn mi_url(
    config: &IonApiConfig,
    program: &str,
    transaction: &str,
    path_params: &[(&str, &str)],
    query: &[(&str, &str)],
) -> Result<Url, String> {
    let valid_name = |name: &str| {
        !name.is_empty()
            && name
                .chars()
                .all(|character| character.is_ascii_alphanumeric() || character == '_')
    };
    if !valid_name(program) || !valid_name(transaction) {
        return Err("The MI program or transaction name is invalid.".into());
    }
    let mut path = format!(
        "{}/{}/M3/m3api-rest/v2/execute/{program}/{transaction}",
        config.host.trim_end_matches('/'),
        path_encoding(&config.tenant)
    );
    path.push_str(";metadata=false;excludempty=false");
    for (name, value) in path_params {
        if value.trim().is_empty() {
            continue;
        }
        path.push(';');
        path.push_str(name);
        path.push('=');
        path.push_str(&path_encoding(value));
    }
    let mut url = Url::parse(&path)
        .map_err(|_| "Could not build the ION API M3 MI URL.".to_owned())?;
    {
        let mut pairs = url.query_pairs_mut();
        for (name, value) in query {
            pairs.append_pair(name, value);
        }
        pairs.append_pair("_rid", &Uuid::new_v4().to_string());
    }
    Ok(url)
}

fn path_encoding(value: &str) -> String {
    let mut output = String::new();
    for byte in value.as_bytes() {
        if byte.is_ascii_alphanumeric() || matches!(*byte, b'-' | b'_' | b'.' | b'~' | b',') {
            output.push(*byte as char);
        } else {
            output.push_str(&format!("%{byte:02X}"));
        }
    }
    output
}

async fn get_json_with_token(token: &AccessToken, url: &Url) -> Result<Value, String> {
    let client = reqwest::Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(120))
        .build()
        .map_err(|error| format!("Could not configure the ION API HTTP client: {error}"))?;
    let response = client
        .get(url.clone())
        .header(ACCEPT, "application/json")
        .header(AUTHORIZATION, format!("Bearer {}", token.value))
        .header("x-infor-ionapi-platform", "m3-odin")
        .header("x-infor-ionapi-source", "m3-migration-workbench")
        .send()
        .await
        .map_err(|error| format!("Could not reach the ION API: {error}"))?;
    let status = response.status();
    let body = response
        .bytes()
        .await
        .map_err(|error| format!("Could not read the ION API response: {error}"))?;
    if !status.is_success() {
        let detail = serde_json::from_slice::<Value>(&body)
            .ok()
            .and_then(|value| mi_error(&value));
        return Err(match status {
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
                "ION API rejected the token or this Authorized App lacks M3 MI permission."
                    .to_owned()
            }
            reqwest::StatusCode::NOT_FOUND => {
                "The requested ION API metadata resource was not found.".to_owned()
            }
            status => detail
                .map(|detail| format!("ION API request failed with HTTP {status}: {detail}"))
                .unwrap_or_else(|| format!("ION API request failed with HTTP {status}.")),
        });
    }
    serde_json::from_slice(&body).map_err(|_| "ION API returned a non-JSON response.".to_owned())
}

pub(crate) async fn ion_get_json(state: &ConnectionState, url: Url) -> Result<Value, String> {
    let (config, token) = {
        let inner = state.inner.lock().unwrap_or_else(|error| error.into_inner());
        let config = inner
            .config
            .clone()
            .ok_or_else(|| "Load an .ionapi file in Settings first.".to_string())?;
        (config, inner.token.clone())
    };
    let token = match token.filter(AccessToken::valid) {
        Some(token) => token,
        None => {
            let token = request_token(&config).await?;
            let mut inner = state.inner.lock().unwrap_or_else(|error| error.into_inner());
            inner.token = Some(token.clone());
            token
        }
    };
    match get_json_with_token(&token, &url).await {
        Ok(value) => Ok(value),
        Err(error) if error.contains("rejected the token") => {
            let token = request_token(&config).await?;
            {
                let mut inner = state.inner.lock().unwrap_or_else(|error| error.into_inner());
                inner.token = Some(token.clone());
            }
            get_json_with_token(&token, &url).await
        }
        Err(error) => Err(error),
    }
}

fn field<'a>(record: &'a Value, name: &str) -> Option<&'a str> {
    record.get(name).and_then(Value::as_str)
}

pub(crate) fn mi_error(value: &Value) -> Option<String> {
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

pub(crate) fn mi_result_records(value: &Value) -> Result<&[Value], String> {
    let failed = value
        .get("nrOfFailedTransactions")
        .and_then(Value::as_i64)
        .unwrap_or(0);
    if failed > 0 || value.get("wasTerminated").and_then(Value::as_bool) == Some(true) {
        return Err(mi_error(value).unwrap_or_else(|| "M3 returned a failed transaction.".into()));
    }
    value
        .get("results")
        .and_then(Value::as_array)
        .and_then(|results| results.first())
        .and_then(|result| result.get("records"))
        .and_then(Value::as_array)
        .map(Vec::as_slice)
        .ok_or_else(|| "M3 returned no records.".to_owned())
}

async fn probe_user(
    state: &ConnectionState,
    company: Option<&str>,
    division: Option<&str>,
    language: Option<&str>,
) -> Result<UserContext, String> {
    let config = loaded_config(state)?;
    let mut params = Vec::new();
    if let Some(company) = company {
        params.push(("cono", company));
    }
    if let Some(division) = division {
        params.push(("divi", division));
    }
    if let Some(language) = language {
        params.push(("lanc", language));
    }
    let url = mi_url(
        &config,
        "MNS150MI",
        "GetUserData",
        &[("maxrecs", "1")],
        &[],
    )?;
    let value = ion_get_json(state, url).await?;
    let records = mi_result_records(&value)?;
    let record = records
        .first()
        .ok_or_else(|| "M3 returned no user context for this connection.".to_owned())?;
    Ok(UserContext {
        user_id: field(record, "USID").map(str::to_owned),
        company: field(record, "CONO").map(str::to_owned),
        division: field(record, "DIVI").map(str::to_owned),
        language: field(record, "LANC").map(str::to_owned),
        date_format: field(record, "DTFM").map(str::to_owned),
    })
}

pub(crate) fn loaded_config(state: &ConnectionState) -> Result<IonApiConfig, String> {
    state
        .inner
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .config
        .clone()
        .ok_or_else(|| "Load an .ionapi file in Settings first.".to_string())
}

pub(crate) fn loaded_scope(state: &ConnectionState) -> Result<(String, String), String> {
    let config = loaded_config(state)?;
    Ok((config.host, config.tenant))
}

fn clean_code(value: Option<&str>) -> Option<String> {
    value
        .map(|value| value.trim().to_uppercase())
        .filter(|value| !value.is_empty())
}

fn status_from_inner(inner: &ConnectionInner) -> IonConnectionStatus {
    let connected = inner
        .config
        .is_some()
        .then_some(inner.token.as_ref())
        .flatten()
        .is_some_and(AccessToken::valid);
    IonConnectionStatus {
        loaded: inner.config.is_some(),
        connected,
        summary: inner.summary.clone(),
        user_id: inner.user.as_ref().and_then(|user| user.user_id.clone()),
        company: inner.user.as_ref().and_then(|user| user.company.clone()),
        division: inner.user.as_ref().and_then(|user| user.division.clone()),
        language: inner.user.as_ref().and_then(|user| user.language.clone()),
        date_format: inner.user.as_ref().and_then(|user| user.date_format.clone()),
        expires_in: if connected {
            inner.token.as_ref().and_then(AccessToken::remaining_seconds)
        } else {
            None
        },
        message: if connected {
            "Backend-service token is valid.".into()
        } else if inner.config.is_none() {
            "No .ionapi file is loaded.".into()
        } else if inner.token.is_some() {
            "The .ionapi file is loaded but the token expired. Connect again.".into()
        } else {
            "The .ionapi file is loaded. Connect to request a token.".into()
        },
    }
}

fn tenant_binding_from(
    inner: &ConnectionInner,
    company: &str,
    language: Option<&str>,
) -> Result<TenantBinding, String> {
    let config = inner
        .config
        .as_ref()
        .ok_or_else(|| "Load an .ionapi file in Settings before binding a project.".to_string())?;
    let company = company.trim().to_uppercase();
    if company.is_empty() || company.chars().count() > 3 {
        return Err("Enter a company code of up to 3 characters.".into());
    }
    let language = clean_code(language).unwrap_or_else(|| "GB".into());
    if language.chars().count() > 3 {
        return Err("Enter a language code of up to 3 characters.".into());
    }
    Ok(TenantBinding {
        host: config.host.clone(),
        tenant: config.tenant.clone(),
        company,
        language: Some(language),
    })
}

impl ConnectionState {
    pub(crate) fn tenant_binding(
        &self,
        company: &str,
        language: Option<&str>,
    ) -> Result<TenantBinding, String> {
        let inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        tenant_binding_from(&inner, company, language)
    }

    pub(crate) fn summary(&self) -> Option<IonConnectionSummary> {
        self.inner
            .lock()
            .unwrap_or_else(|error| error.into_inner())
            .summary
            .clone()
    }

    fn replace_config(&self, config: IonApiConfig, summary: IonConnectionSummary) {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.config = Some(config);
        inner.summary = Some(summary);
        inner.token = None;
        inner.user = None;
    }

    fn clear(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.config = None;
        inner.summary = None;
        inner.token = None;
        inner.user = None;
    }
}

#[tauri::command]
pub fn ion_load(
    app: AppHandle,
    state: State<'_, ConnectionState>,
    path: String,
) -> Result<IonConnectionSummary, String> {
    let (config, mut summary) = load_config(Path::new(&path))?;
    write_saved_path(&app, Path::new(&path))?;
    summary.remembered = true;
    state.replace_config(config, summary.clone());
    Ok(summary)
}

#[tauri::command]
pub fn ion_restore(
    app: AppHandle,
    state: State<'_, ConnectionState>,
) -> Result<IonConnectionStatus, String> {
    let Some(path) = read_saved_path(&app)? else {
        return Ok(IonConnectionStatus {
            loaded: false,
            connected: false,
            summary: None,
            user_id: None,
            company: None,
            division: None,
            language: None,
            date_format: None,
            expires_in: None,
            message: "No .ionapi file is remembered. Choose one in Settings.".into(),
        });
    };
    if !path.is_file() {
        state.clear();
        return Ok(IonConnectionStatus {
            loaded: false,
            connected: false,
            summary: None,
            user_id: None,
            company: None,
            division: None,
            language: None,
            date_format: None,
            expires_in: None,
            message: format!(
                "The remembered .ionapi file no longer exists: {}",
                crate::project::display_path(&path)
            ),
        });
    }
    let (config, summary) = load_config(&path)?;
    state.replace_config(config, summary);
    Ok(status_from_inner(
        &state.inner.lock().unwrap_or_else(|error| error.into_inner()),
    ))
}

#[tauri::command]
pub async fn ion_connect(
    state: State<'_, ConnectionState>,
    company: Option<String>,
    division: Option<String>,
    language: Option<String>,
) -> Result<IonConnectionStatus, String> {
    let config = loaded_config(&state)?;
    let company = clean_code(company.as_deref());
    let division = clean_code(division.as_deref());
    let language = clean_code(language.as_deref());
    for value in [&company, &division, &language].into_iter().flatten() {
        if value.chars().count() > 3 {
            return Err("Company, division, and language codes must be at most 3 characters.".into());
        }
    }

    let token = request_token(&config).await?;
    {
        let mut inner = state.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.token = Some(token);
        inner.user = None;
    }
    let user = probe_user(
        &state,
        company.as_deref(),
        division.as_deref(),
        language.as_deref(),
    )
    .await;
    match user {
        Ok(mut user) => {
            for (label, requested, actual) in [
                ("Company", company.as_deref(), user.company.as_deref()),
                ("Division", division.as_deref(), user.division.as_deref()),
                ("Language", language.as_deref(), user.language.as_deref()),
            ] {
                if let Some(requested) = requested {
                    if actual.is_some_and(|actual| !actual.eq_ignore_ascii_case(requested)) {
                        state.clear_token();
                        return Err(format!(
                            "{label} {requested} was not returned by M3. Check the service account's context access."
                        ));
                    }
                }
            }
            if language.is_none() {
                user.language = user.language.take().or_else(|| Some("GB".into()));
            }
            let mut inner = state.inner.lock().unwrap_or_else(|error| error.into_inner());
            inner.user = Some(user);
            Ok(status_from_inner(&inner))
        }
        Err(error) => {
            state.clear_token();
            Err(error)
        }
    }
}

impl ConnectionState {
    fn clear_token(&self) {
        let mut inner = self.inner.lock().unwrap_or_else(|error| error.into_inner());
        inner.token = None;
        inner.user = None;
    }
}

#[tauri::command]
pub fn ion_status(state: State<'_, ConnectionState>) -> IonConnectionStatus {
    let mut inner = state.inner.lock().unwrap_or_else(|error| error.into_inner());
    if inner.token.as_ref().is_some_and(|token| !token.valid()) {
        inner.token = None;
        inner.user = None;
    }
    status_from_inner(&inner)
}

#[tauri::command]
pub fn ion_forget(app: AppHandle, state: State<'_, ConnectionState>) -> Result<(), String> {
    state.clear();
    clear_saved_path(&app)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    const CLIENT_IONAPI: &str = r#"{
        "cn": "Migration Workbench DEV",
        "ti": "TENANT_DEV",
        "ci": "client-id-value",
        "cs": "super-secret-value",
        "iu": "https://ion.example",
        "pu": "https://sso.example/TENANT_DEV/as/",
        "ot": "token.oauth2",
        "sc": []
    }"#;

    const SERVICE_IONAPI: &str = r#"{
        "cn": "Migration Workbench DEV",
        "ti": "TENANT_DEV",
        "ci": "client-id-value",
        "cs": "super-secret-value",
        "iu": "https://ion.example",
        "pu": "https://sso.example/TENANT_DEV/as/",
        "ot": "token.oauth2",
        "saak": "service-access",
        "sask": "service-secret"
    }"#;

    #[test]
    fn parses_client_credentials_registration_without_exposing_secrets() {
        let config = parse_ionapi(CLIENT_IONAPI).expect("config");
        assert_eq!(config.tenant, "TENANT_DEV");
        assert_eq!(config.host, "https://ion.example");
        assert!(config.service_account.is_none());
        assert_eq!(
            config.token_url.as_str(),
            "https://sso.example/TENANT_DEV/as/token.oauth2"
        );

        let form = token_form(&config);
        assert!(form
            .iter()
            .any(|(key, value)| *key == "grant_type" && value == "client_credentials"));
        assert!(form.iter().any(|(key, _)| *key == "client_secret"));

        let scoped = parse_ionapi(&CLIENT_IONAPI.replace("\"sc\": []", "\"sc\": [\"m3\", \"read\"]"))
            .expect("scoped config");
        assert_eq!(scoped.scope.as_deref(), Some("m3 read"));

        let summary = IonConnectionSummary {
            source_file: "client.ionapi".into(),
            source_path: "C:\\keys\\client.ionapi".into(),
            app_name: config.app_name.clone(),
            host: config.host.clone(),
            tenant: config.tenant.clone(),
            grant_type: "client_credentials".into(),
            service_account: false,
            remembered: true,
            client_id_hint: client_id_hint(&config.client_id),
        };
        let serialized = serde_json::to_string(&summary).expect("summary JSON");
        assert!(!serialized.contains("super-secret-value"));
        assert!(!serialized.contains("client-id-value"));
    }

    #[test]
    fn parses_service_account_registration_as_password_grant() {
        let config = parse_ionapi(SERVICE_IONAPI).expect("config");
        assert!(config.service_account.is_some());
        let form = token_form(&config);
        assert!(form
            .iter()
            .any(|(key, value)| *key == "grant_type" && value == "password"));
        assert!(form
            .iter()
            .any(|(key, value)| *key == "username" && value == "service-access"));
        assert!(form
            .iter()
            .any(|(key, value)| *key == "password" && value == "service-secret"));
    }

    #[test]
    fn rejects_insecure_or_incomplete_registrations() {
        let insecure = CLIENT_IONAPI.replace("https://ion.example", "http://ion.example");
        assert!(parse_ionapi(&insecure)
            .expect_err("HTTP must fail")
            .contains("HTTPS"));

        let missing_secret = CLIENT_IONAPI.replace("\"cs\": \"super-secret-value\"", "\"cs\": \"\"");
        assert!(parse_ionapi(&missing_secret)
            .expect_err("missing secret must fail")
            .contains("client secret"));

        let incomplete_account = SERVICE_IONAPI.replace(
            "\"sask\": \"service-secret\"",
            "\"sask\": \"\"",
        );
        assert!(parse_ionapi(&incomplete_account)
            .expect_err("incomplete service account must fail")
            .contains("incomplete"));
    }

    #[test]
    fn parses_token_expiry_with_a_safety_margin() {
        let token = parse_token_response(&json!({
            "access_token": "abc",
            "token_type": "Bearer",
            "expires_in": 3600
        }))
        .expect("token");
        assert_eq!(token.value, "abc");
        assert!(token.valid());
        assert!(token.remaining_seconds().unwrap_or_default() >= 3_500);

        let no_expiry = parse_token_response(&json!({"access_token": "abc"})).expect("token");
        assert!(no_expiry.valid());
        assert!(no_expiry.expires_at.is_none());
    }

    #[test]
    fn redacts_secrets_from_token_errors() {
        let config = parse_ionapi(SERVICE_IONAPI).expect("config");
        let message = redact(
            "failed super-secret-value service-access service-secret".into(),
            &config,
        );
        assert!(!message.contains("super-secret-value"));
        assert!(!message.contains("service-access"));
        assert!(!message.contains("service-secret"));
    }

    #[test]
    fn builds_tenant_scoped_mi_urls_with_context() {
        let config = parse_ionapi(CLIENT_IONAPI).expect("config");
        let url = mi_url(
            &config,
            "MMS200MI",
            "AddItmBasic",
            &[("cono", "001"), ("divi", "002"), ("lanc", "GB")],
            &[("_rid", "test")],
        )
        .expect("URL");
        assert_eq!(url.host_str(), Some("ion.example"));
        assert!(url.path().starts_with("/TENANT_DEV/M3/m3api-rest/v2/execute/MMS200MI/AddItmBasic"));
        assert!(url.path().contains(";cono=001"));
        assert!(url.path().contains(";divi=002"));
        assert!(url.path().contains(";lanc=GB"));
        assert!(url.query().is_some_and(|query| query.contains("_rid=test")));
    }

    #[test]
    fn binding_uses_the_loaded_tenant_and_company() {
        let config = parse_ionapi(CLIENT_IONAPI).expect("config");
        let inner = ConnectionInner {
            config: Some(config),
            ..Default::default()
        };
        let binding = tenant_binding_from(&inner, " 001 ", Some("gb")).expect("binding");
        assert_eq!(binding.host, "https://ion.example");
        assert_eq!(binding.tenant, "TENANT_DEV");
        assert_eq!(binding.company, "001");
        assert_eq!(binding.language.as_deref(), Some("GB"));
    }
}
