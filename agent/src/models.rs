//! Canonical DTOs for HomePulse API v1.

use serde::{Deserialize, Serialize};

pub const SCHEMA_VERSION: u32 = 1;

/// Round to one decimal place, mapping non-finite values to zero.
pub fn round1(value: f64) -> f64 {
    if value.is_finite() {
        (value * 10.0).round() / 10.0
    } else {
        0.0
    }
}

/// Round to two decimal places (load averages).
pub fn round2(value: f64) -> f64 {
    if value.is_finite() {
        (value * 100.0).round() / 100.0
    } else {
        0.0
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Severity {
    #[default]
    Ok,
    Warning,
    Critical,
}

impl Severity {
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Ok => "ok",
            Severity::Warning => "warning",
            Severity::Critical => "critical",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "critical" => Severity::Critical,
            "warning" => Severity::Warning,
            _ => Severity::Ok,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum AlertState {
    Firing,
    Snoozed,
    Resolved,
}

impl AlertState {
    pub fn as_str(self) -> &'static str {
        match self {
            AlertState::Firing => "firing",
            AlertState::Snoozed => "snoozed",
            AlertState::Resolved => "resolved",
        }
    }

    pub fn from_db(value: &str) -> Self {
        match value {
            "snoozed" => AlertState::Snoozed,
            "resolved" => AlertState::Resolved,
            _ => AlertState::Firing,
        }
    }
}

/// The complete allowlist of action kinds. Nothing else can ever be executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActionKind {
    RestartContainer,
    Wol,
    RunProbesNow,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Health {
    pub status: String,
    pub version: String,
    pub mock_mode: bool,
    pub uptime_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct HostMetrics {
    pub cpu_pct: f64,
    pub load_1m: f64,
    pub load_5m: f64,
    pub load_15m: f64,
    pub ram_pct: f64,
    pub ram_used_mb: u64,
    pub ram_total_mb: u64,
    pub swap_pct: f64,
    pub uptime_secs: u64,
    pub net_rx_bps: u64,
    pub net_tx_bps: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct TempSensor {
    pub label: String,
    pub temp_c: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ThermalInfo {
    pub available: bool,
    pub max_temp_c: f64,
    pub sensors: Vec<TempSensor>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Partition {
    pub mount: String,
    pub used_pct: f64,
    pub used_gb: f64,
    pub total_gb: f64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct StorageInfo {
    pub max_disk_pct: f64,
    pub partitions: Vec<Partition>,
    pub smart_healthy: bool,
    pub smart_available: bool,
    pub smart_reallocated_sectors: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ContainerInfo {
    pub name: String,
    pub state: String,
    pub status: String,
    pub protected: bool,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct DockerInfo {
    pub available: bool,
    pub running: u32,
    pub stopped: u32,
    pub containers: Vec<ContainerInfo>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProbeCheck {
    pub name: String,
    pub kind: String,
    pub ok: bool,
    pub latency_ms: u64,
    pub detail: String,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct ProbesInfo {
    pub tailscale_online: bool,
    pub checks: Vec<ProbeCheck>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AlertItem {
    pub id: String,
    pub rule_id: String,
    pub severity: Severity,
    pub state: AlertState,
    pub title: String,
    pub message: String,
    pub value: f64,
    pub started_at_epoch: i64,
    pub snoozed_until_epoch: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub resolved_at_epoch: Option<i64>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuickAction {
    pub id: String,
    pub kind: ActionKind,
    pub label: String,
    pub target: String,
    pub cooldown_secs: u64,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Snapshot {
    pub schema_version: u32,
    pub host_name: String,
    pub mock_mode: bool,
    pub overall_severity: Severity,
    pub updated_at_epoch: i64,
    pub host: HostMetrics,
    pub thermal: ThermalInfo,
    pub storage: StorageInfo,
    pub docker: DockerInfo,
    pub probes: ProbesInfo,
    pub active_alerts: Vec<AlertItem>,
    pub quick_actions: Vec<QuickAction>,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct HistoryPoint {
    pub ts_epoch: i64,
    pub cpu_pct: f64,
    pub ram_pct: f64,
    pub temp_max_c: f64,
    pub disk_max_pct: f64,
    pub net_rx_bps: u64,
    pub net_tx_bps: u64,
    pub containers_up: u32,
    pub containers_down: u32,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HistoryResponse {
    pub window: String,
    pub points: Vec<HistoryPoint>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AlertsResponse {
    pub active: Vec<AlertItem>,
    pub recent: Vec<AlertItem>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SnoozeDuration {
    #[serde(rename = "15m")]
    FifteenMinutes,
    #[serde(rename = "1h")]
    OneHour,
    #[serde(rename = "8h")]
    EightHours,
}

impl SnoozeDuration {
    pub fn secs(self) -> i64 {
        match self {
            SnoozeDuration::FifteenMinutes => 15 * 60,
            SnoozeDuration::OneHour => 60 * 60,
            SnoozeDuration::EightHours => 8 * 60 * 60,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
pub struct SnoozeRequest {
    pub duration: SnoozeDuration,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SnoozeResponse {
    pub ok: bool,
    pub alert_id: String,
    pub snoozed_until_epoch: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ActionsResponse {
    pub actions: Vec<QuickAction>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ActionSource {
    Web,
    Mobile,
    Wear,
    #[default]
    Api,
}

impl ActionSource {
    pub fn as_str(self) -> &'static str {
        match self {
            ActionSource::Web => "web",
            ActionSource::Mobile => "mobile",
            ActionSource::Wear => "wear",
            ActionSource::Api => "api",
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct ActionRequest {
    #[serde(default)]
    pub source: ActionSource,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ActionResponse {
    pub ok: bool,
    pub action_id: String,
    pub nonce: String,
    pub status: String,
    pub message: String,
    pub duration_ms: u64,
}
