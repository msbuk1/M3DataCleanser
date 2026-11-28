//! EXPERIMENTAL PROTOTYPE: ION API OAuth using an administrator-provided
//! `.ionapi` Authorized App registration. No credentials are persisted.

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
}
