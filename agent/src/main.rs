use futures_util::{SinkExt, StreamExt};
use serde::Deserialize;
use shared::{AgentMessage, ProcessInfo, QuickFixAction, ServerMessage, SystemMetrics};
use std::{fs, process::Command, time::Duration};
use sysinfo::{Disks, System};
use tokio::time::sleep;
use tokio_tungstenite::{connect_async, tungstenite::Message};

#[derive(Deserialize)]
struct Config {
    server_url: String,
    token: String,
    interval_secs: u64,
}

fn load_config() -> Config {
    let content = fs::read_to_string("config.toml")
        .expect("File config.toml tidak ditemukan di folder yang sama!");
    toml::from_str(&content).expect("Format config.toml tidak valid!")
}

fn collect_metrics(sys: &mut System, disks: &mut Disks) -> SystemMetrics {
    sys.refresh_all();
    disks.refresh_list();
    disks.refresh();

    let (mut free_gb, mut total_gb) = (0.0, 0.0);
    for disk in disks.list() {
        let mount = disk.mount_point().to_string_lossy().to_uppercase();
        if mount.starts_with("C:") || mount == "/" {
            free_gb = disk.available_space() as f64 / 1_073_741_824.0;
            total_gb = disk.total_space() as f64 / 1_073_741_824.0;
            break;
        }
    }

    SystemMetrics {
        hostname: System::host_name().unwrap_or_else(|| "UNKNOWN-PC".into()),
        os_name: System::name().unwrap_or_else(|| "Unknown".into()),
        cpu_usage: sys.global_cpu_info().cpu_usage(),
        ram_used_mb: sys.used_memory() / 1_048_576,
        ram_total_mb: sys.total_memory() / 1_048_576,
        disk_c_free_gb: free_gb,
        disk_c_total_gb: total_gb,
        uptime_secs: System::uptime(),
    }
}

fn execute_action(action: QuickFixAction, sys: &mut System) -> (String, bool, String, Option<Vec<ProcessInfo>>) {
    match action {
        QuickFixAction::FlushDns => {
            let out = run_cmd("ipconfig", &["/flushdns"]);
            ("FlushDns".into(), out.0, out.1, None)
        }
        QuickFixAction::RestartSpooler => {
            let out = run_cmd("powershell", &["-Command", "Restart-Service -Name Spooler -Force"]);
            ("RestartSpooler".into(), out.0, out.1, None)
        }
        QuickFixAction::ClearPrintQueue => {
            let script = "Stop-Service -Name Spooler -Force; Remove-Item -Path 'C:\\Windows\\System32\\spool\\PRINTERS\\*' -Force -ErrorAction SilentlyContinue; Start-Service -Name Spooler";
            let out = run_cmd("powershell", &["-Command", script]);
            ("ClearPrintQueue".into(), out.0, out.1, None)
        }
        QuickFixAction::ClearTemp => {
            let script = "Remove-Item -Path \"$env:TEMP\\*\" -Recurse -Force -ErrorAction SilentlyContinue; 'Temp dibersihkan.'";
            let out = run_cmd("powershell", &["-Command", script]);
            ("ClearTemp".into(), out.0, out.1, None)
        }
        QuickFixAction::TopProcesses => {
            sys.refresh_processes();
            let mut list: Vec<ProcessInfo> = sys
                .processes()
                .values()
                .map(|p| ProcessInfo {
                    pid: p.pid().as_u32(),
                    name: p.name().to_string(),
                    memory_mb: p.memory() / 1_048_576,
                    cpu_usage: p.cpu_usage(),
                })
                .collect();
            list.sort_by(|a, b| b.memory_mb.cmp(&a.memory_mb));
            list.truncate(10);
            ("TopProcesses".into(), true, "10 Proses dengan RAM tertinggi:".into(), Some(list))
        }
        QuickFixAction::KillProcess { pid } => {
            let out = run_cmd("taskkill", &["/PID", &pid.to_string(), "/F"]);
            ("KillProcess".into(), out.0, out.1, None)
        }
        QuickFixAction::PingTest { target } => {
            // Validasi karakter sederhana agar aman dari command injection
            let safe = target.chars().all(|c| c.is_alphanumeric() || c == '.' || c == '-');
            if !safe {
                return ("PingTest".into(), false, "Target IP/domain tidak valid.".into(), None);
            }
            let out = run_cmd("ping", &["-n", "3", &target]);
            ("PingTest".into(), out.0, out.1, None)
        }
    }
}

fn run_cmd(program: &str, args: &[&str]) -> (bool, String) {
    match Command::new(program).args(args).output() {
        Ok(output) => {
            let stdout = String::from_utf8_lossy(&output.stdout).to_string();
            let stderr = String::from_utf8_lossy(&output.stderr).to_string();
            let combined = if stderr.is_empty() { stdout } else { format!("{}\n{}", stdout, stderr) };
            (output.status.success(), combined.trim().to_string())
        }
        Err(e) => (false, format!("Gagal menjalankan perintah: {}", e)),
    }
}

#[tokio::main]
async fn main() {
    let config = load_config();
    let mut sys = System::new_all();
    let mut disks = Disks::new_with_refreshed_list();
    let mut backoff_secs = 2;

    loop {
        println!("Menghubungkan ke {} ...", config.server_url);
        match connect_async(&config.server_url).await {
            Ok((ws_stream, _)) => {
                println!("Berhasil terhubung ke Server!");
                backoff_secs = 2; // Reset backoff saat sukses

                let (mut write, mut read) = ws_stream.split();
                let hostname = System::host_name().unwrap_or_else(|| "UNKNOWN-PC".into());

                // Kirim Auth
                let auth = AgentMessage::Auth {
                    hostname,
                    token: config.token.clone(),
                };
                if let Ok(json) = serde_json::to_string(&auth) {
                    let _ = write.send(Message::Text(json)).await;
                }

                let mut interval = tokio::time::interval(Duration::from_secs(config.interval_secs));

                loop {
                    tokio::select! {
                        _ = interval.tick() => {
                            let metrics = collect_metrics(&mut sys, &mut disks);
                            if let Ok(json) = serde_json::to_string(&AgentMessage::Metrics(metrics)) {
                                if write.send(Message::Text(json)).await.is_err() {
                                    break;
                                }
                            }
                        }
                        msg = read.next() => {
                            match msg {
                                Some(Ok(Message::Text(text))) => {
                                    if let Ok(ServerMessage::Execute { command_id, payload }) = serde_json::from_str(&text) {
                                        let (action, success, output, processes) = execute_action(payload, &mut sys);
                                        let reply = AgentMessage::CommandResult {
                                            command_id,
                                            action,
                                            success,
                                            output,
                                            processes,
                                        };
                                        if let Ok(json) = serde_json::to_string(&reply) {
                                            let _ = write.send(Message::Text(json)).await;
                                        }
                                    }
                                }
                                Some(Err(_)) | None => break,
                                _ => {}
                            }
                        }
                    }
                }
            }
            Err(e) => {
                println!("Gagal terhubung ({}). Coba lagi dalam {} detik...", e, backoff_secs);
            }
        }

        // Auto-reconnect dengan exponential backoff (maks 30 detik)
        sleep(Duration::from_secs(backoff_secs)).await;
        backoff_secs = (backoff_secs * 2).min(30);
    }
}