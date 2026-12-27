use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SystemMetrics {
    pub hostname: String,
    pub os_name: String,
    pub cpu_usage: f32,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub disk_c_free_gb: f64,
    pub disk_c_total_gb: f64,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ProcessInfo {
    pub pid: u32,
    pub name: String,
    pub memory_mb: u64,
    pub cpu_usage: f32,
}

/// Pesan dari Agent ke Server
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum AgentMessage {
    Auth {
        hostname: String,
        token: String,
    },
    Metrics(SystemMetrics),
    CommandResult {
        command_id: String,
        action: String,
        success: bool,
        output: String,
        processes: Option<Vec<ProcessInfo>>,
    },
}

/// Perintah terbatas (Allowlist) dari Server ke Agent
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "action")]
pub enum QuickFixAction {
    FlushDns,
    RestartSpooler,
    ClearPrintQueue,
    ClearTemp,
    TopProcesses,
    KillProcess { pid: u32 },
    PingTest { target: String },
}

/// Pesan dari Server ke Agent
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type")]
pub enum ServerMessage {
    Execute {
        command_id: String,
        payload: QuickFixAction,
    },
}