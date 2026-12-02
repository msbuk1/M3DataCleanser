use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde_json::Value;
use tauri::AppHandle;
use tauri_plugin_shell::ShellExt;
use tauri_plugin_shell::process::CommandEvent;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use crate::model::{
    AdapterRequest, AdapterResponse, PlanApplyResult, ReadTableResult, ValidationExportFiles,
};

fn take_line(buffer: &mut Vec<u8>) -> Option<String> {
    let position = buffer.iter().position(|byte| *byte == b'\n')?;
    let line: Vec<u8> = buffer.drain(..=position).collect();
    Some(
        String::from_utf8_lossy(&line)
            .trim_end_matches(|character| character == '\r' || character == '\n')
            .to_owned(),
    )
}

struct WorkerCommand {
    id: String,
    request: AdapterRequest,
    reply: oneshot::Sender<Result<Value, String>>,
}

#[derive(Clone)]
pub struct SidecarClient {
    commands: mpsc::Sender<WorkerCommand>,
    alive: Arc<std::sync::atomic::AtomicBool>,
}

#[derive(Default)]
pub struct WorkerState(pub Mutex<Option<SidecarClient>>);

impl WorkerState {
    fn client(&self, app: &AppHandle) -> Result<SidecarClient, String> {
        let mut guard = self.0.lock().unwrap_or_else(|error| error.into_inner());
        if let Some(client) = &*guard {
            if client.alive.load(std::sync::atomic::Ordering::SeqCst) {
                return Ok(client.clone());
            }
        }
        let client = start(app)?;
        *guard = Some(client.clone());
        Ok(client)
    }
}

fn start(app: &AppHandle) -> Result<SidecarClient, String> {
    let (mut output, mut child) = app
        .shell()
        .sidecar("data-cleanser")
        .map_err(|error| format!("could not configure Python adapter: {error}"))?
        .set_process_group(true)
        .kill_on_drop(true)
        .spawn()
        .map_err(|error| format!("could not start Python adapter: {error}"))?;
    let (commands, receiver) = mpsc::channel::<WorkerCommand>(8);
    let alive = Arc::new(std::sync::atomic::AtomicBool::new(true));
    let worker_alive = alive.clone();

    tauri::async_runtime::spawn(async move {
        let mut pending: HashMap<String, oneshot::Sender<Result<Value, String>>> = HashMap::new();
        let mut stdout = Vec::new();
        let mut receiver = receiver;
        loop {
            tokio::select! {
                Some(command) = receiver.recv() => {
                    let line = match serde_json::to_string(&command.request) {
                        Ok(line) => line,
                        Err(error) => {
                            let _ = command.reply.send(Err(error.to_string()));
                            continue;
                        }
                    };
                    if let Err(error) = child.write(format!("{line}\n").as_bytes()) {
                        let _ = command.reply.send(Err(format!("could not write to Python adapter: {error}")));
                        continue;
                    }
                    pending.insert(command.id, command.reply);
                }
                Some(event) = output.recv() => {
                    match event {
                        CommandEvent::Stdout(bytes) => {
                            stdout.extend_from_slice(&bytes);
                            while let Some(text) = take_line(&mut stdout) {
                                if text.trim().is_empty() {
                                    continue;
                                }
                                let Ok(response) = serde_json::from_str::<AdapterResponse>(&text) else {
                                    continue;
                                };
                                let Some(reply) = pending.remove(&response.id) else {
                                    continue;
                                };
                                let result = if response.ok {
                                    response.result.ok_or_else(|| "Python adapter returned no result".to_string())
                                } else {
                                    Err(response.error.unwrap_or_else(|| "Python adapter failed".to_string()))
                                };
                                let _ = reply.send(result);
                            }
                        }
                        CommandEvent::Stderr(bytes) => eprintln!("[python-adapter] {}", String::from_utf8_lossy(&bytes)),
                        CommandEvent::Error(error) => {
                            for (_, reply) in pending.drain() {
                                let _ = reply.send(Err(error.clone()));
                            }
                        }
                        CommandEvent::Terminated(payload) => {
                            for (_, reply) in pending.drain() {
                                let _ = reply.send(Err(format!("Python adapter terminated: {payload:?}")));
                            }
                            break;
                        }
                        _ => {}
                    }
                }
            }
        }
        worker_alive.store(false, std::sync::atomic::Ordering::SeqCst);
    });

    Ok(SidecarClient { commands, alive })
}

pub async fn read_table(
    app: &AppHandle,
    state: &WorkerState,
    source: &Path,
    output_path: &Path,
) -> Result<ReadTableResult, String> {
    let id = Uuid::new_v4().to_string();
    let request = AdapterRequest {
        id: id.clone(),
        op: "read_table".into(),
        path: source.to_string_lossy().into_owned(),
        output_path: Some(output_path.to_string_lossy().into_owned()),
        payload: None,
    };
    let value = send_client(state.client(app)?, id, request).await?;
    serde_json::from_value::<ReadTableResult>(value)
        .map_err(|error| format!("Python adapter returned an invalid table result: {error}"))
}

pub async fn apply_plan(
    app: &AppHandle,
    state: &WorkerState,
    source_table: &Path,
    output_path: &Path,
    payload: Value,
) -> Result<PlanApplyResult, String> {
    let client = state.client(app)?;
    let id = Uuid::new_v4().to_string();
    let request = AdapterRequest {
        id: id.clone(),
        op: "apply_plan".into(),
        path: source_table.to_string_lossy().into_owned(),
        output_path: Some(output_path.to_string_lossy().into_owned()),
        payload: Some(payload),
    };
    let value = send_client(client, id, request).await?;
    serde_json::from_value::<PlanApplyResult>(value)
        .map_err(|error| format!("Python adapter returned an invalid plan result: {error}"))
}

pub async fn export_validation(
    app: &AppHandle,
    state: &WorkerState,
    payload: Value,
) -> Result<ValidationExportFiles, String> {
    let id = Uuid::new_v4().to_string();
    let request = AdapterRequest {
        id: id.clone(),
        op: "export_validation".into(),
        path: String::new(),
        output_path: None,
        payload: Some(payload),
    };
    let value = send_client(state.client(app)?, id, request).await?;
    serde_json::from_value::<ValidationExportFiles>(value)
        .map_err(|error| format!("Python adapter returned an invalid export result: {error}"))
}

async fn send_client(
    client: SidecarClient,
    id: String,
    request: AdapterRequest,
) -> Result<Value, String> {
    let (reply, wait) = oneshot::channel();
    client
        .commands
        .send(WorkerCommand { id, request, reply })
        .await
        .map_err(|_| "Python adapter is not running".to_string())?;

    tokio::time::timeout(Duration::from_secs(60), wait)
        .await
        .map_err(|_| "Python adapter timed out after 60 seconds".to_string())?
        .map_err(|_| "Python adapter stopped before replying".to_string())?
}

#[cfg(test)]
mod tests {
    use super::take_line;

    #[test]
    fn stdout_lines_survive_chunk_boundaries() {
        let mut buffer = Vec::new();
        assert_eq!(take_line(&mut buffer), None);

        buffer.extend_from_slice(b"{\"id\":\"one\"}\r");
        assert_eq!(take_line(&mut buffer), None);

        buffer.extend_from_slice(b"\n{\"id\":\"two\"}\n{\"id\":\"thr");
        assert_eq!(take_line(&mut buffer).as_deref(), Some("{\"id\":\"one\"}"));
        assert_eq!(take_line(&mut buffer).as_deref(), Some("{\"id\":\"two\"}"));
        assert_eq!(take_line(&mut buffer), None);

        buffer.extend_from_slice(b"ee\"}\n");
        assert_eq!(
            take_line(&mut buffer).as_deref(),
            Some("{\"id\":\"three\"}")
        );
    }
}
