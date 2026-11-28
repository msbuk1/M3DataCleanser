use std::collections::HashMap;
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tauri::AppHandle;
use tauri_plugin_shell::ShellExt;
use tauri_plugin_shell::process::CommandEvent;
use tokio::sync::{mpsc, oneshot};
use uuid::Uuid;

use crate::model::{AdapterRequest, AdapterResponse, ReadTableResult};

struct WorkerCommand {
    id: String,
    request: AdapterRequest,
    reply: oneshot::Sender<Result<ReadTableResult, String>>,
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
        let mut pending: HashMap<String, oneshot::Sender<Result<ReadTableResult, String>>> =
            HashMap::new();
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
                            let text = String::from_utf8_lossy(&bytes);
                            let Ok(response) = serde_json::from_str::<AdapterResponse>(&text) else {
                                continue;
                            };
                            let Some(reply) = pending.remove(&response.id) else {
                                continue;
                            };
                            let result = if response.ok {
                                response.result.ok_or_else(|| "Python adapter returned no table".to_string())
                            } else {
                                Err(response.error.unwrap_or_else(|| "Python adapter failed".to_string()))
                            };
                            let _ = reply.send(result);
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
    cache_dir: &Path,
) -> Result<ReadTableResult, String> {
    let client = state.client(app)?;
    let id = Uuid::new_v4().to_string();
    let output_path = cache_dir.join(format!("{id}.parquet"));
    let request = AdapterRequest {
        id: id.clone(),
        op: "read_table".into(),
        path: source.to_string_lossy().into_owned(),
        output_path: output_path.to_string_lossy().into_owned(),
    };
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
