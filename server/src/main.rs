use axum::{
    extract::{
        ws::{Message, WebSocket, WebSocketUpgrade},
        Path, State,
    },
    response::{Html, IntoResponse},
    routing::{get, post},
    Json, Router,
};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use shared::{AgentMessage, QuickFixAction, ServerMessage, SystemMetrics};
use std::{collections::HashMap, sync::Arc};
use tokio::sync::{mpsc, RwLock};
use uuid::Uuid;

// Ganti token ini agar sama dengan yang ada di config.toml pada Agent
const SHARED_TOKEN: &str = "KANTOR-RAHASIA-2026";

struct ConnectedAgent {
    tx: mpsc::UnboundedSender<ServerMessage>,
    metrics: Option<SystemMetrics>,
}

#[derive(Default)]
struct AppState {
    agents: RwLock<HashMap<String, ConnectedAgent>>,
    last_log: RwLock<String>,
}

#[derive(Serialize)]
struct AgentView {
    hostname: String,
    metrics: SystemMetrics,
}

#[derive(Serialize)]
struct ApiResponse {
    agents: Vec<AgentView>,
    last_log: String,
}

#[tokio::main]
async fn main() {
    let state = Arc::new(AppState::default());

    let app = Router::new()
        .route("/", get(|| async { Html(include_str!("dashboard.html")) }))
        .route("/ws", get(ws_handler))
        .route("/api/agents", get(list_agents))
        .route("/api/agents/:hostname/cmd", post(send_command))
        .with_state(state);

    let addr = "0.0.0.0:3000";
    println!("=== IT Support RMM Server berjalan di http://{} ===", addr);
    println!("Buka http://localhost:3000 di browser Anda.");

    let listener = tokio::net::TcpListener::bind(addr).await.unwrap();
    axum::serve(listener, app).await.unwrap();
}

async fn list_agents(State(state): State<Arc<AppState>>) -> Json<ApiResponse> {
    let agents_map = state.agents.read().await;
    let mut agents = Vec::new();
    for (hostname, agent) in agents_map.iter() {
        if let Some(m) = &agent.metrics {
            agents.push(AgentView {
                hostname: hostname.clone(),
                metrics: m.clone(),
            });
        }
    }
    let last_log = state.last_log.read().await.clone();
    Json(ApiResponse { agents, last_log })
}

async fn send_command(
    Path(hostname): Path<String>,
    State(state): State<Arc<AppState>>,
    Json(payload): Json<QuickFixAction>,
) -> impl IntoResponse {
    let agents = state.agents.read().await;
    if let Some(agent) = agents.get(&hostname) {
        let cmd = ServerMessage::Execute {
            command_id: Uuid::new_v4().to_string(),
            payload,
        };
        let _ = agent.tx.send(cmd);
        return (axum::http::StatusCode::OK, "Perintah dikirim");
    }
    (axum::http::StatusCode::NOT_FOUND, "Agent tidak ditemukan")
}

async fn ws_handler(ws: WebSocketUpgrade, State(state): State<Arc<AppState>>) -> impl IntoResponse {
    ws.on_upgrade(move |socket| handle_socket(socket, state))
}

async fn handle_socket(socket: WebSocket, state: Arc<AppState>) {
    let (mut sender, mut receiver) = socket.split();
    let (tx, mut rx) = mpsc::unbounded_channel::<ServerMessage>();

    // Task kirim perintah ke Agent
    let send_task = tokio::spawn(async move {
        while let Some(msg) = rx.recv().await {
            if let Ok(text) = serde_json::to_string(&msg) {
                if sender.send(Message::Text(text)).await.is_err() {
                    break;
                }
            }
        }
    });

    let mut current_hostname: Option<String> = None;

    while let Some(Ok(Message::Text(text))) = receiver.next().await {
        if let Ok(agent_msg) = serde_json::from_str::<AgentMessage>(&text) {
            match agent_msg {
                AgentMessage::Auth { hostname, token } => {
                    if token != SHARED_TOKEN {
                        println!("[DITOLAK] Token salah dari {}", hostname);
                        break;
                    }
                    println!("[TERHUBUNG] {}", hostname);
                    current_hostname = Some(hostname.clone());
                    state.agents.write().await.insert(
                        hostname,
                        ConnectedAgent {
                            tx: tx.clone(),
                            metrics: None,
                        },
                    );
                }
                AgentMessage::Metrics(m) => {
                    if let Some(h) = &current_hostname {
                        if let Some(agent) = state.agents.write().await.get_mut(h) {
                            agent.metrics = Some(m);
                        }
                    }
                }
                AgentMessage::CommandResult {
                    action,
                    success,
                    output,
                    processes,
                    ..
                } => {
                    let host = current_hostname.clone().unwrap_or_default();
                    let status = if success { "BERHASIL" } else { "GAGAL" };
                    let mut log_text = format!("[{}] {} -> {}:\n{}\n", host, action, status, output);
                    if let Some(procs) = processes {
                        for p in procs {
                            log_text.push_str(&format!(
                                "  PID {:>6} | {:>6} MB | CPU {:>5.1}% | {}\n",
                                p.pid, p.memory_mb, p.cpu_usage, p.name
                            ));
                        }
                    }
                    println!("{}", log_text);
                    *state.last_log.write().await = log_text;
                }
            }
        }
    }

    if let Some(h) = current_hostname {
        println!("[TERPUTUS] {}", h);
        state.agents.write().await.remove(&h);
    }
    send_task.abort();
}