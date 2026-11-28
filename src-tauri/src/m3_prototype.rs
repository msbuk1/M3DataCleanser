//! EXPERIMENTAL PROTOTYPE: cloud M3 browser-session sign-in.
//!
//! Question: can an embedded M3 web sign-in produce cookies that a read-only MI
//! request can reuse? This is not a supported production authentication design.

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use reqwest::header::{ACCEPT, COOKIE, ORIGIN, REFERER};
use reqwest::redirect::Policy;
use serde::Serialize;
use serde_json::Value;
use tauri::{
    AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder,
    WindowEvent,
};
use url::Url;
use uuid::Uuid;

const SIGN_IN_CLOSED_EVENT: &str = "m3-sign-in-closed";

#[derive(Clone)]
struct SignInSession {
    label: String,
    tenant_url: Url,
}

#[derive(Clone, Default)]
pub struct M3PrototypeState {
    session: Arc<Mutex<Option<SignInSession>>>,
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

fn parse_tenant_url(raw: &str) -> Result<Url, String> {
    let raw = raw.trim();
    if raw.is_empty() {
        return Err("Enter the cloud M3 tenant URL.".into());
    }
    let mut url =
        Url::parse(raw).map_err(|_| "Enter a complete URL, including https://.".to_owned())?;
    if url.host_str().is_none() {
        return Err("The tenant URL must include a host.".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("Do not put credentials in the tenant URL.".into());
    }
    let is_local = matches!(url.host_str(), Some("localhost" | "127.0.0.1" | "::1"));
    if url.scheme() != "https" && !(url.scheme() == "http" && is_local) {
        return Err(
            "Use an https:// tenant URL. HTTP is allowed only for localhost testing.".into(),
        );
    }
    url.set_fragment(None);
    Ok(url)
}

fn api_url(tenant_url: &Url, path: &str) -> Result<Url, String> {
    let mut url = tenant_url.clone();
    url.set_path(path);
    url.set_query(None);
    url.set_fragment(None);
    Ok(url)
}

fn environment_origin(url: &Url) -> String {
    url.origin().ascii_serialization()
}

fn cookie_header(
    window: &WebviewWindow,
    tenant_url: &Url,
    mi_url: &Url,
) -> Result<Option<reqwest::header::HeaderValue>, String> {
    // Read both the M3 UI path and MI path. The SDK's development proxy does the
    // same path bridging for JSESSIONID cookies whose path is /mne.
    let mne_url = api_url(tenant_url, "/mne")?;
    let mut cookies = window
        .cookies_for_url(mne_url)
        .map_err(|error| format!("Could not read M3 sign-in cookies: {error}"))?;
    cookies.extend(
        window
            .cookies_for_url(mi_url.clone())
            .map_err(|error| format!("Could not read M3 API cookies: {error}"))?,
    );

    let mut seen = BTreeSet::new();
    let mut pairs = Vec::new();
    for cookie in cookies {
        let key = (
            cookie.name().to_owned(),
            cookie.value().to_owned(),
            cookie.domain().map(str::to_owned),
            cookie.path().map(str::to_owned),
        );
        if seen.insert(key) {
            pairs.push(format!("{}={}", cookie.name(), cookie.value()));
        }
    }
    if pairs.is_empty() {
        return Ok(None);
    }
    reqwest::header::HeaderValue::from_str(&pairs.join("; "))
        .map(Some)
        .map_err(|_| "The M3 session contained an invalid cookie value.".into())
}

fn http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .redirect(Policy::none())
        .timeout(Duration::from_secs(20))
        .build()
        .map_err(|error| format!("Could not configure the M3 HTTP client: {error}"))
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

#[tauri::command]
pub async fn prototype_open_m3_sign_in(
    app: AppHandle,
    state: State<'_, M3PrototypeState>,
    tenant_url: String,
) -> Result<(), String> {
    let tenant_url = parse_tenant_url(&tenant_url)?;
    let previous = state
        .session
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take();
    if let Some(previous) = previous {
        if let Some(window) = app.get_webview_window(&previous.label) {
            window
                .close()
                .map_err(|error| format!("Could not close the previous sign-in window: {error}"))?;
        }
    }

    let label = format!("m3-sign-in-{}", Uuid::new_v4());
    let event_state = state.inner().clone();
    let event_label = label.clone();
    let event_app = app.clone();
    let window = WebviewWindowBuilder::new(&app, &label, WebviewUrl::External(tenant_url.clone()))
        .title("M3 cloud sign-in — experimental prototype")
        .inner_size(1080.0, 760.0)
        .min_inner_size(720.0, 560.0)
        .incognito(true)
        .build()
        .map_err(|error| format!("Could not open the M3 sign-in window: {error}"))?;

    *state
        .session
        .lock()
        .unwrap_or_else(|error| error.into_inner()) = Some(SignInSession {
        label: label.clone(),
        tenant_url,
    });
    window.on_window_event(move |event| {
        if matches!(event, WindowEvent::Destroyed) {
            let mut session = event_state
                .session
                .lock()
                .unwrap_or_else(|error| error.into_inner());
            if session
                .as_ref()
                .is_some_and(|current| current.label == event_label)
            {
                *session = None;
                drop(session);
                let _ = event_app.emit(SIGN_IN_CLOSED_EVENT, ());
            }
        }
    });
    window
        .set_focus()
        .map_err(|error| format!("Could not focus the M3 sign-in window: {error}"))?;
    Ok(())
}

async fn probe_mi_session(
    tenant_url: Url,
    csrf_url: Url,
    mi_url: Url,
    cookies: Option<reqwest::header::HeaderValue>,
) -> Result<M3ConnectionResult, String> {
    let client = http_client()?;
    let origin = reqwest::header::HeaderValue::from_str(&environment_origin(&tenant_url))
        .map_err(|_| "Invalid M3 environment origin.".to_owned())?;
    let referer = reqwest::header::HeaderValue::from_str(tenant_url.as_str())
        .map_err(|_| "Invalid M3 tenant URL.".to_owned())?;

    let mut csrf_request = client
        .get(csrf_url)
        .header(ACCEPT, "application/json")
        .header(ORIGIN, origin.clone())
        .header(REFERER, referer.clone());
    if let Some(cookies) = cookies.clone() {
        csrf_request = csrf_request.header(COOKIE, cookies);
    }
    let csrf_response = csrf_request
        .send()
        .await
        .map_err(|error| format!("Could not reach the M3 CSRF endpoint: {error}"))?;
    let csrf_status = csrf_response.status();
    let csrf_token = match csrf_status {
        reqwest::StatusCode::NOT_FOUND => None,
        status if status.is_success() => {
            let token = csrf_response
                .text()
                .await
                .map_err(|error| format!("Could not read the M3 CSRF response: {error}"))?;
            let token = token.trim();
            if token.is_empty() {
                None
            } else {
                Some(reqwest::header::HeaderValue::from_str(token).map_err(|_| {
                    "M3 returned a CSRF token that cannot be sent as an HTTP header. The session may have expired or the CSRF endpoint returned a sign-in page.".to_owned()
                })?)
            }
        }
        reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
            return Err(
                "M3 did not accept the browser sign-in session. Sign in again and retry.".into(),
            );
        }
        status if status.is_redirection() => {
            return Err("M3 redirected the CSRF request. The browser session may have expired or the tenant URL may be incorrect.".into());
        }
        status => return Err(format!("M3 CSRF request failed with HTTP {status}.")),
    };

    let mut mi_request = client
        .get(mi_url)
        .header(ACCEPT, "application/json")
        .header(ORIGIN, origin)
        .header(REFERER, referer);
    if let Some(cookies) = cookies {
        mi_request = mi_request.header(COOKIE, cookies);
    }
    if let Some(token) = csrf_token {
        mi_request = mi_request.header("fnd-csrf-token", token);
    }
    let response = mi_request
        .send()
        .await
        .map_err(|error| format!("Could not reach the M3 MI endpoint: {error}"))?;
    let status = response.status();
    let body = response
        .text()
        .await
        .map_err(|error| format!("Could not read the M3 MI response: {error}"))?;

    if !status.is_success() {
        if let Ok(value) = serde_json::from_str::<Value>(&body) {
            if let Some(error) = mi_error(&value) {
                return Err(format!("M3 returned HTTP {status}: {error}"));
            }
        }
        return Err(match status {
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => {
                "M3 did not accept the browser sign-in session. Sign in again and retry.".into()
            }
            status if status.is_redirection() => {
                "M3 redirected the MI request. The browser session may have expired or the tenant URL may be incorrect.".into()
            }
            status => format!("M3 MI request failed with HTTP {status}."),
        });
    }

    let value: Value = serde_json::from_str(&body)
        .map_err(|_| "M3 returned a non-JSON response. The browser session may not be accepted by the MI endpoint.".to_owned())?;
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
            "M3 accepted the request but returned no user record from MNS150MI/GetUserData."
                .to_owned()
        })?;

    Ok(M3ConnectionResult {
        connected: true,
        environment: environment_origin(&tenant_url),
        user_id: field(record, "USID").map(str::to_owned),
        company: field(record, "CONO").map(str::to_owned),
        division: field(record, "DIVI").map(str::to_owned),
        language: field(record, "LANC").map(str::to_owned),
        date_format: field(record, "DTFM").map(str::to_owned),
        message: "M3 browser session accepted by MNS150MI/GetUserData.".into(),
    })
}

#[tauri::command]
pub async fn prototype_test_m3_connection(
    app: AppHandle,
    state: State<'_, M3PrototypeState>,
) -> Result<M3ConnectionResult, String> {
    let session = state
        .session
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .clone()
        .ok_or_else(|| "Open the M3 sign-in window first.".to_owned())?;
    let window = app
        .get_webview_window(&session.label)
        .ok_or_else(|| "The M3 sign-in window is closed. Open it and sign in again.".to_owned())?;

    let csrf_url = api_url(&session.tenant_url, "/m3api-rest/csrf")?;
    let mut mi_url = api_url(
        &session.tenant_url,
        "/m3api-rest/v2/execute/MNS150MI/GetUserData;metadata=false;maxrecs=1;excludempty=false",
    )?;
    mi_url
        .query_pairs_mut()
        .append_pair("_rid", &Uuid::new_v4().to_string());

    let cookie_window = window.clone();
    let cookie_tenant = session.tenant_url.clone();
    let cookie_mi_url = mi_url.clone();
    let cookies = tauri::async_runtime::spawn_blocking(move || {
        cookie_header(&cookie_window, &cookie_tenant, &cookie_mi_url)
    })
    .await
    .map_err(|error| format!("M3 cookie inspection failed: {error}"))??;

    probe_mi_session(session.tenant_url, csrf_url, mi_url, cookies).await
}

#[tauri::command]
pub async fn prototype_close_m3_sign_in(
    app: AppHandle,
    state: State<'_, M3PrototypeState>,
) -> Result<(), String> {
    let session = state
        .session
        .lock()
        .unwrap_or_else(|error| error.into_inner())
        .take();
    if let Some(session) = session {
        if let Some(window) = app.get_webview_window(&session.label) {
            window
                .close()
                .map_err(|error| format!("Could not close the M3 sign-in window: {error}"))?;
        }
    }
    let _ = app.emit(SIGN_IN_CLOSED_EVENT, ());
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{Read, Write};
    use std::net::TcpListener;
    use std::thread::JoinHandle;
    use std::time::Duration;

    fn csrf_server(body: &'static str) -> (Url, JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind mock M3 server");
        let address = listener.local_addr().expect("mock server address");
        let handle = std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().expect("accept CSRF request");
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .expect("set read timeout");
            let mut request = [0_u8; 8192];
            let _ = stream.read(&mut request);
            let response = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                body.len(),
                body
            );
            stream
                .write_all(response.as_bytes())
                .expect("write CSRF response");
        });
        (
            Url::parse(&format!("http://{address}")).expect("mock tenant URL"),
            handle,
        )
    }

    #[test]
    fn invalid_csrf_token_reports_a_header_problem() {
        let (tenant_url, server) = csrf_server("bad\nvalue");
        let csrf_url = api_url(&tenant_url, "/m3api-rest/csrf").expect("CSRF URL");
        let mi_url = api_url(
            &tenant_url,
            "/m3api-rest/v2/execute/MNS150MI/GetUserData;metadata=false;maxrecs=1;excludempty=false",
        )
        .expect("MI URL");

        let error =
            tauri::async_runtime::block_on(probe_mi_session(tenant_url, csrf_url, mi_url, None))
                .expect_err("invalid CSRF token must fail before the MI request");
        server.join().expect("mock server thread");

        assert!(error.contains("CSRF"), "unexpected error: {error}");
        assert!(
            !error.contains("builder error"),
            "unexpected error: {error}"
        );
    }
}
