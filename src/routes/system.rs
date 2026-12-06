use std::sync::OnceLock;
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Json;
use serde::Serialize;
use sysinfo::{CpuRefreshKind, Disks, MemoryRefreshKind, RefreshKind, System};
use tokio::sync::Mutex;

const DEFAULT_SYSTEMD_UNITS: &[&str] = &[
    "gustavo-hub.service",
    "ssh.service",
    "systemd-journald.service",
    "systemd-timesyncd.service",
    "cron.service",
    "unattended-upgrades.service",
];

static SYSTEM_STATE: OnceLock<Mutex<System>> = OnceLock::new();

#[derive(Serialize)]
pub struct SystemMetrics {
    pub hostname: String,
    pub timestamp: u64,
    pub uptime_seconds: u64,
    pub uptime_human: String,
    pub cpu: CpuMetrics,
    pub memory: MemoryMetrics,
    pub swap: SwapMetrics,
    pub disk: DiskMetrics,
    pub services: Vec<ServiceStatus>,
}

#[derive(Serialize)]
pub struct CpuMetrics {
    pub percent: f32,
    pub cores: usize,
    pub load_avg: [f64; 3],
}

#[derive(Serialize)]
pub struct MemoryMetrics {
    pub total_mb: f64,
    pub used_mb: f64,
    pub available_mb: f64,
    pub percent: f64,
}

#[derive(Serialize)]
pub struct SwapMetrics {
    pub total_mb: f64,
    pub used_mb: f64,
    pub free_mb: f64,
    pub percent: f64,
}

#[derive(Serialize)]
pub struct DiskMetrics {
    pub mount: String,
    pub total_gb: f64,
    pub used_gb: f64,
    pub free_gb: f64,
    pub percent: f64,
}

#[derive(Serialize)]
pub struct ServiceStatus {
    pub name: String,
    pub status: String,
}

pub async fn get_system() -> Json<SystemMetrics> {
    let is_first_init = SYSTEM_STATE.get().is_none();
    let mutex = SYSTEM_STATE.get_or_init(|| {
        let sys = System::new_with_specifics(
            RefreshKind::nothing()
                .with_cpu(CpuRefreshKind::everything())
                .with_memory(MemoryRefreshKind::everything()),
        );
        Mutex::new(sys)
    });

    if is_first_init {
        tokio::time::sleep(sysinfo::MINIMUM_CPU_UPDATE_INTERVAL).await;
    }

    let (hostname, uptime_seconds, cpu, memory, swap) = {
        let mut sys = mutex.lock().await;
        sys.refresh_cpu_usage();
        sys.refresh_memory();

        let hostname = System::host_name().unwrap_or_else(|| "unknown".to_string());
        let uptime_seconds = System::uptime();
        let load = System::load_average();

        let cpu = CpuMetrics {
            percent: round_f32(sys.global_cpu_usage()),
            cores: sys.cpus().len(),
            load_avg: [
                round_f64(load.one),
                round_f64(load.five),
                round_f64(load.fifteen),
            ],
        };

        let total_mem = bytes_to_mb(sys.total_memory());
        let used_mem = bytes_to_mb(sys.used_memory());
        let avail_mem = bytes_to_mb(sys.available_memory());
        let mem_pct = calc_percent(used_mem, total_mem);

        let memory = MemoryMetrics {
            total_mb: round_f64(total_mem),
            used_mb: round_f64(used_mem),
            available_mb: round_f64(avail_mem),
            percent: round_f64(mem_pct),
        };

        let total_swap = bytes_to_mb(sys.total_swap());
        let used_swap = bytes_to_mb(sys.used_swap());
        let free_swap = bytes_to_mb(sys.free_swap());
        let swap_pct = calc_percent(used_swap, total_swap);

        let swap = SwapMetrics {
            total_mb: round_f64(total_swap),
            used_mb: round_f64(used_swap),
            free_mb: round_f64(free_swap),
            percent: round_f64(swap_pct),
        };

        (hostname, uptime_seconds, cpu, memory, swap)
    };

    let disk = read_root_disk();
    let services = check_services().await;
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0);

    Json(SystemMetrics {
        hostname,
        timestamp,
        uptime_seconds,
        uptime_human: format_uptime(uptime_seconds),
        cpu,
        memory,
        swap,
        disk,
        services,
    })
}

fn read_root_disk() -> DiskMetrics {
    let disks = Disks::new_with_refreshed_list();
    let selected = disks
        .iter()
        .find(|d| d.mount_point().to_string_lossy() == "/")
        .or_else(|| disks.iter().next());

    if let Some(d) = selected {
        let total_bytes = d.total_space();
        let free_bytes = d.available_space();
        let used_bytes = total_bytes.saturating_sub(free_bytes);

        let total_gb = bytes_to_gb(total_bytes);
        let free_gb = bytes_to_gb(free_bytes);
        let used_gb = bytes_to_gb(used_bytes);
        let percent = calc_percent(used_gb, total_gb);

        DiskMetrics {
            mount: d.mount_point().to_string_lossy().into_owned(),
            total_gb: round_f64(total_gb),
            used_gb: round_f64(used_gb),
            free_gb: round_f64(free_gb),
            percent: round_f64(percent),
        }
    } else {
        DiskMetrics {
            mount: "/".to_string(),
            total_gb: 0.0,
            used_gb: 0.0,
            free_gb: 0.0,
            percent: 0.0,
        }
    }
}

fn configured_units() -> Vec<String> {
    match std::env::var("GUSTAVO_SYSTEMD_UNITS") {
        Ok(val) if !val.trim().is_empty() => val
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect(),
        _ => DEFAULT_SYSTEMD_UNITS
            .iter()
            .map(|s| (*s).to_string())
            .collect(),
    }
}

async fn check_services() -> Vec<ServiceStatus> {
    let units = configured_units();
    let mut handles = Vec::with_capacity(units.len());

    for unit in units {
        handles.push(tokio::spawn(async move {
            let status = query_systemd_unit(&unit).await;
            ServiceStatus { name: unit, status }
        }));
    }

    let mut results = Vec::with_capacity(handles.len());
    for handle in handles {
        if let Ok(item) = handle.await {
            results.push(item);
        }
    }
    results
}

#[cfg(target_os = "linux")]
async fn query_systemd_unit(unit: &str) -> String {
    match tokio::process::Command::new("systemctl")
        .args(["is-active", unit])
        .output()
        .await
    {
        Ok(output) => {
            let text = String::from_utf8_lossy(&output.stdout).trim().to_string();
            if output.status.success() {
                if text.is_empty() {
                    "active".to_string()
                } else {
                    text
                }
            } else if !text.is_empty() {
                text
            } else {
                "unknown".to_string()
            }
        }
        Err(_) => "unknown".to_string(),
    }
}

#[cfg(not(target_os = "linux"))]
async fn query_systemd_unit(_unit: &str) -> String {
    "unknown".to_string()
}

fn bytes_to_mb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0)
}

fn bytes_to_gb(bytes: u64) -> f64 {
    bytes as f64 / (1024.0 * 1024.0 * 1024.0)
}

fn calc_percent(used: f64, total: f64) -> f64 {
    if total <= 0.0 {
        0.0
    } else {
        (used / total) * 100.0
    }
}

fn round_f64(val: f64) -> f64 {
    (val * 100.0).round() / 100.0
}

fn round_f32(val: f32) -> f32 {
    (val * 100.0).round() / 100.0
}

fn format_uptime(seconds: u64) -> String {
    let days = seconds / 86_400;
    let hours = (seconds % 86_400) / 3_600;
    let minutes = (seconds % 3_600) / 60;
    let secs = seconds % 60;

    if days > 0 {
        format!("{days}d {hours}h {minutes}m")
    } else if hours > 0 {
        format!("{hours}h {minutes}m")
    } else if minutes > 0 {
        format!("{minutes}m {secs}s")
    } else {
        format!("{secs}s")
    }
}
