//! TOML configuration with defaults and validation.

use std::collections::HashSet;
use std::fmt;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::Path;

use serde::Deserialize;

use crate::actions::runner::parse_mac;
use crate::models::ActionKind;

pub const MOCK_READ_TOKEN: &str = "mock-read-token";
pub const MOCK_ACTION_TOKEN: &str = "mock-action-token";
/// Prefix of the token placeholders shipped in the example configuration.
pub const PLACEHOLDER_PREFIX: &str = "CHANGE-ME";
pub const DEFAULT_DB_PATH: &str = "homepulse.db";
pub const MEMORY_DB_PATH: &str = ":memory:";

#[derive(Debug)]
pub enum ConfigError {
    Io(std::io::Error),
    Parse(toml::de::Error),
    Invalid(String),
}

impl fmt::Display for ConfigError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ConfigError::Io(err) => write!(f, "cannot read config: {err}"),
            ConfigError::Parse(err) => write!(f, "cannot parse config: {err}"),
            ConfigError::Invalid(msg) => write!(f, "invalid config: {msg}"),
        }
    }
}

impl std::error::Error for ConfigError {}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    pub server: ServerConfig,
    pub auth: AuthConfig,
    pub storage: StorageConfig,
    pub collectors: CollectorsConfig,
    pub docker: DockerConfig,
    pub probes: Vec<ProbeConfig>,
    pub alerts: AlertRulesConfig,
    pub actions: Vec<ActionConfig>,
    pub wol: Vec<WolTarget>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ServerConfig {
    pub bind: String,
    pub host_name: String,
    pub interval_secs: u64,
    /// Extra browser origins allowed to call the API. Empty means same-origin only.
    pub cors_allowed_origins: Vec<String>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            bind: "127.0.0.1:7373".to_string(),
            host_name: "homelab".to_string(),
            interval_secs: 15,
            cors_allowed_origins: Vec::new(),
        }
    }
}

#[derive(Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AuthConfig {
    pub read_token: String,
    pub action_token: String,
}

impl fmt::Debug for AuthConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("AuthConfig { <redacted> }")
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct StorageConfig {
    /// SQLite path. Defaults to `homepulse.db`, or in-memory in mock mode.
    pub path: Option<String>,
    pub raw_retention_hours: u64,
    pub rollup_retention_days: u64,
}

impl Default for StorageConfig {
    fn default() -> Self {
        Self {
            path: None,
            raw_retention_hours: 48,
            rollup_retention_days: 30,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct CollectorsConfig {
    pub thermal: ThermalConfig,
    pub smart: SmartConfig,
    pub tailscale: TailscaleConfig,
    pub systemd: SystemdConfig,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThermalConfig {
    pub enabled: bool,
}

impl Default for ThermalConfig {
    fn default() -> Self {
        Self { enabled: true }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SmartConfig {
    pub devices: Vec<String>,
    pub interval_secs: u64,
}

impl Default for SmartConfig {
    fn default() -> Self {
        Self {
            devices: Vec::new(),
            interval_secs: 600,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct TailscaleConfig {
    pub enabled: bool,
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SystemdConfig {
    pub units: Vec<String>,
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct DockerConfig {
    pub enabled: bool,
    pub read_url: String,
    pub action_url: String,
    pub protected_containers: Vec<String>,
}

impl Default for DockerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            read_url: "http://127.0.0.1:2375".to_string(),
            action_url: "http://127.0.0.1:2376".to_string(),
            protected_containers: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ProbeKind {
    Http,
    Tcp,
}

impl ProbeKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ProbeKind::Http => "http",
            ProbeKind::Tcp => "tcp",
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProbeConfig {
    pub name: String,
    pub kind: ProbeKind,
    pub target: String,
    #[serde(default = "default_probe_timeout_ms")]
    pub timeout_ms: u64,
}

fn default_probe_timeout_ms() -> u64 {
    3000
}

/// Partial threshold settings; unset fields fall back to per-metric defaults.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ThresholdOverride {
    pub enabled: Option<bool>,
    pub warning: Option<f64>,
    pub critical: Option<f64>,
    pub for_seconds: Option<u64>,
    pub cooldown_secs: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ThresholdRule {
    pub enabled: bool,
    pub warning: f64,
    pub critical: f64,
    pub for_seconds: u64,
    pub cooldown_secs: u64,
}

impl ThresholdOverride {
    fn resolve(
        &self,
        warning: f64,
        critical: f64,
        for_seconds: u64,
        cooldown: u64,
    ) -> ThresholdRule {
        ThresholdRule {
            enabled: self.enabled.unwrap_or(true),
            warning: self.warning.unwrap_or(warning),
            critical: self.critical.unwrap_or(critical),
            for_seconds: self.for_seconds.unwrap_or(for_seconds),
            cooldown_secs: self.cooldown_secs.unwrap_or(cooldown),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct SmartRule {
    pub enabled: bool,
    pub cooldown_secs: u64,
}

impl Default for SmartRule {
    fn default() -> Self {
        Self {
            enabled: true,
            cooldown_secs: 3600,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct ContainerRule {
    pub enabled: bool,
    pub watch: Vec<String>,
    pub for_seconds: u64,
    pub cooldown_secs: u64,
}

impl Default for ContainerRule {
    fn default() -> Self {
        Self {
            enabled: true,
            watch: Vec::new(),
            for_seconds: 60,
            cooldown_secs: 300,
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct OfflineRule {
    pub enabled: bool,
    pub for_seconds: u64,
    pub cooldown_secs: u64,
}

impl Default for OfflineRule {
    fn default() -> Self {
        Self {
            enabled: true,
            for_seconds: 60,
            cooldown_secs: 300,
        }
    }
}

#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct AlertRulesConfig {
    pub cpu: ThresholdOverride,
    pub ram: ThresholdOverride,
    pub temp: ThresholdOverride,
    pub disk: ThresholdOverride,
    pub smart: SmartRule,
    pub container_stopped: ContainerRule,
    pub probe_offline: OfflineRule,
}

impl AlertRulesConfig {
    pub fn cpu_rule(&self) -> ThresholdRule {
        self.cpu.resolve(85.0, 95.0, 300, 900)
    }

    pub fn ram_rule(&self) -> ThresholdRule {
        self.ram.resolve(85.0, 95.0, 300, 900)
    }

    pub fn temp_rule(&self) -> ThresholdRule {
        self.temp.resolve(75.0, 85.0, 120, 900)
    }

    pub fn disk_rule(&self) -> ThresholdRule {
        self.disk.resolve(85.0, 95.0, 60, 3600)
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ActionConfig {
    pub id: String,
    pub kind: ActionKind,
    pub label: String,
    #[serde(default)]
    pub target: String,
    #[serde(default = "default_action_cooldown")]
    pub cooldown_secs: u64,
}

fn default_action_cooldown() -> u64 {
    60
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WolTarget {
    pub name: String,
    pub mac: String,
    #[serde(default = "default_broadcast")]
    pub broadcast: String,
    #[serde(default = "default_wol_port")]
    pub port: u16,
}

fn default_broadcast() -> String {
    "255.255.255.255".to_string()
}

fn default_wol_port() -> u16 {
    9
}

/// Docker container names: `[a-zA-Z0-9][a-zA-Z0-9_.-]*`.
pub fn valid_container_name(name: &str) -> bool {
    let mut chars = name.chars();
    name.len() <= 128
        && chars.next().is_some_and(|c| c.is_ascii_alphanumeric())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'))
}

fn valid_unit_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('-')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '_' | '.' | '-' | ':' | '\\'))
}

fn valid_action_id(id: &str) -> bool {
    !id.is_empty()
        && id.len() <= 48
        && id
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
}

fn is_http_url(url: &str) -> bool {
    url.starts_with("http://") || url.starts_with("https://")
}

fn ensure(condition: bool, message: impl FnOnce() -> String) -> Result<(), ConfigError> {
    if condition {
        Ok(())
    } else {
        Err(ConfigError::Invalid(message()))
    }
}

impl Config {
    pub fn from_toml(text: &str) -> Result<Self, ConfigError> {
        toml::from_str(text).map_err(ConfigError::Parse)
    }

    /// Read, parse and validate a configuration file.
    pub fn load(path: &Path, mock: bool) -> Result<Self, ConfigError> {
        let text = std::fs::read_to_string(path).map_err(ConfigError::Io)?;
        let mut config = Self::from_toml(&text)?;
        if mock {
            config.fill_mock_tokens();
        }
        config.validate(mock)?;
        Ok(config)
    }

    fn fill_mock_tokens(&mut self) {
        if self.auth.read_token.trim().is_empty() {
            self.auth.read_token = MOCK_READ_TOKEN.to_string();
        }
        if self.auth.action_token.trim().is_empty() {
            self.auth.action_token = MOCK_ACTION_TOKEN.to_string();
        }
    }

    /// The built-in configuration used by `--mock` without `--config`.
    pub fn mock_default() -> Self {
        let action = |id: &str, kind, label: &str, target: &str, cooldown_secs| ActionConfig {
            id: id.to_string(),
            kind,
            label: label.to_string(),
            target: target.to_string(),
            cooldown_secs,
        };
        let probe = |name: &str, kind, target: &str| ProbeConfig {
            name: name.to_string(),
            kind,
            target: target.to_string(),
            timeout_ms: default_probe_timeout_ms(),
        };

        let mut config = Config {
            probes: vec![
                probe("AdGuard", ProbeKind::Http, "http://127.0.0.1:3000"),
                probe("Home Assistant", ProbeKind::Http, "http://127.0.0.1:8123"),
                probe("Postgres", ProbeKind::Tcp, "127.0.0.1:5432"),
            ],
            actions: vec![
                action(
                    "restart_media",
                    ActionKind::RestartContainer,
                    "Restart Jellyfin",
                    "jellyfin",
                    60,
                ),
                action(
                    "wol_desktop",
                    ActionKind::Wol,
                    "Wake desktop",
                    "desktop",
                    30,
                ),
                action(
                    "run_probes_now",
                    ActionKind::RunProbesNow,
                    "Run probes now",
                    "probes",
                    10,
                ),
            ],
            wol: vec![WolTarget {
                name: "desktop".to_string(),
                mac: "02:00:00:00:00:01".to_string(),
                broadcast: default_broadcast(),
                port: default_wol_port(),
            }],
            ..Config::default()
        };
        config.server.host_name = "homelab-mock".to_string();
        config.server.interval_secs = 5;
        config.fill_mock_tokens();
        config.storage.path = Some(MEMORY_DB_PATH.to_string());
        config.collectors.tailscale.enabled = true;
        config.docker.protected_containers = vec!["caddy".to_string()];
        config.alerts.cpu.for_seconds = Some(30);
        config.alerts.container_stopped.watch = vec![
            "immich_machine_learning".to_string(),
            "jellyfin".to_string(),
        ];
        config.alerts.container_stopped.for_seconds = 0;
        config
    }

    /// Resolve the SQLite location for the current mode.
    pub fn db_path(&self, mock: bool) -> &str {
        match self.storage.path.as_deref() {
            Some(path) => path,
            None if mock => MEMORY_DB_PATH,
            None => DEFAULT_DB_PATH,
        }
    }

    pub fn uses_placeholder_tokens(&self) -> bool {
        self.auth.read_token.starts_with(PLACEHOLDER_PREFIX)
            || self.auth.action_token.starts_with(PLACEHOLDER_PREFIX)
    }

    pub fn bind_addr(&self) -> Result<SocketAddr, ConfigError> {
        self.server.bind.parse().map_err(|_| {
            ConfigError::Invalid(format!(
                "server.bind `{}` is not an ip:port address",
                self.server.bind
            ))
        })
    }

    pub fn validate(&self, mock: bool) -> Result<(), ConfigError> {
        self.bind_addr()?;
        let host_name = self.server.host_name.trim();
        ensure(!host_name.is_empty() && host_name.len() <= 64, || {
            "server.host_name must be 1-64 bytes".to_string()
        })?;
        ensure((1..=3600).contains(&self.server.interval_secs), || {
            "server.interval_secs must be between 1 and 3600".to_string()
        })?;
        for origin in &self.server.cors_allowed_origins {
            ensure(is_http_url(origin) && !origin.ends_with('/'), || {
                format!("cors origin `{origin}` must be http(s)://host[:port]")
            })?;
        }

        if !mock {
            for (name, token) in [
                ("auth.read_token", &self.auth.read_token),
                ("auth.action_token", &self.auth.action_token),
            ] {
                ensure(!token.is_empty(), || format!("{name} must not be empty"))?;
                ensure(token.chars().all(|c| c.is_ascii_graphic()), || {
                    format!("{name} must be printable ASCII without spaces")
                })?;
            }
            ensure(self.auth.read_token != self.auth.action_token, || {
                "auth.read_token and auth.action_token must differ".to_string()
            })?;
        }

        ensure(
            (1..=24 * 365).contains(&self.storage.raw_retention_hours),
            || "storage.raw_retention_hours must be between 1 and 8760".to_string(),
        )?;
        ensure(
            (1..=3650).contains(&self.storage.rollup_retention_days),
            || "storage.rollup_retention_days must be between 1 and 3650".to_string(),
        )?;

        self.validate_collectors()?;
        self.validate_alerts()?;
        self.validate_actions()
    }

    fn validate_collectors(&self) -> Result<(), ConfigError> {
        if self.docker.enabled {
            for url in [&self.docker.read_url, &self.docker.action_url] {
                ensure(is_http_url(url), || {
                    format!("docker URL `{url}` must be http(s); use a socket proxy")
                })?;
            }
        }
        for name in &self.docker.protected_containers {
            ensure(valid_container_name(name), || {
                format!("invalid protected container name `{name}`")
            })?;
        }

        let mut names = HashSet::new();
        for probe in &self.probes {
            ensure(!probe.name.trim().is_empty(), || {
                "probe name must not be empty".to_string()
            })?;
            ensure(names.insert(probe.name.as_str()), || {
                format!("duplicate probe name `{}`", probe.name)
            })?;
            ensure((100..=30_000).contains(&probe.timeout_ms), || {
                format!("probe `{}`: timeout_ms must be 100-30000", probe.name)
            })?;
            let target_ok = match probe.kind {
                ProbeKind::Http => is_http_url(&probe.target),
                ProbeKind::Tcp => probe
                    .target
                    .rsplit_once(':')
                    .is_some_and(|(host, port)| !host.is_empty() && port.parse::<u16>().is_ok()),
            };
            ensure(target_ok, || {
                format!("probe `{}`: invalid target", probe.name)
            })?;
        }

        for device in &self.collectors.smart.devices {
            ensure(device.starts_with("/dev/"), || {
                format!("SMART device `{device}` must start with /dev/")
            })?;
        }
        for unit in &self.collectors.systemd.units {
            ensure(valid_unit_name(unit), || {
                format!("invalid systemd unit name `{unit}`")
            })?;
        }
        Ok(())
    }

    fn validate_alerts(&self) -> Result<(), ConfigError> {
        for (name, rule) in [
            ("cpu", self.alerts.cpu_rule()),
            ("ram", self.alerts.ram_rule()),
            ("temp", self.alerts.temp_rule()),
            ("disk", self.alerts.disk_rule()),
        ] {
            ensure(
                rule.warning.is_finite()
                    && rule.critical.is_finite()
                    && rule.warning <= rule.critical,
                || format!("alerts.{name}: warning must not exceed critical"),
            )?;
        }
        for name in &self.alerts.container_stopped.watch {
            ensure(valid_container_name(name), || {
                format!("invalid watched container name `{name}`")
            })?;
        }
        Ok(())
    }

    fn validate_actions(&self) -> Result<(), ConfigError> {
        let mut wol_names = HashSet::new();
        for target in &self.wol {
            ensure(!target.name.trim().is_empty(), || {
                "wol target name must not be empty".to_string()
            })?;
            ensure(wol_names.insert(target.name.as_str()), || {
                format!("duplicate wol target `{}`", target.name)
            })?;
            ensure(parse_mac(&target.mac).is_some(), || {
                format!(
                    "wol target `{}`: MAC must be XX:XX:XX:XX:XX:XX",
                    target.name
                )
            })?;
            ensure(target.broadcast.parse::<Ipv4Addr>().is_ok(), || {
                format!("wol target `{}`: broadcast must be IPv4", target.name)
            })?;
        }

        let mut ids = HashSet::new();
        for action in &self.actions {
            ensure(valid_action_id(&action.id), || {
                format!("action id `{}` must match [A-Za-z0-9_-]{{1,48}}", action.id)
            })?;
            ensure(ids.insert(action.id.as_str()), || {
                format!("duplicate action id `{}`", action.id)
            })?;
            match action.kind {
                ActionKind::RestartContainer => {
                    ensure(valid_container_name(&action.target), || {
                        format!("action `{}`: invalid container name", action.id)
                    })?
                }
                ActionKind::Wol => ensure(wol_names.contains(action.target.as_str()), || {
                    format!("action `{}`: target must name a [[wol]] entry", action.id)
                })?,
                ActionKind::RunProbesNow => {}
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const EXAMPLE: &str = include_str!("../homepulse.example.toml");

    #[test]
    fn example_config_parses_and_validates() {
        let config = Config::from_toml(EXAMPLE).expect("example must parse");
        config.validate(false).expect("example must validate");
        assert!(config.uses_placeholder_tokens());
        assert_eq!(config.docker.read_url, "http://127.0.0.1:2375");
        assert_eq!(config.docker.action_url, "http://127.0.0.1:2376");
        assert!(!config.docker.protected_containers.is_empty());
        assert!(!config.actions.is_empty());
        assert!(!config.wol.is_empty());
        assert!(!config.probes.is_empty());
    }

    #[test]
    fn mock_default_is_valid() {
        let config = Config::mock_default();
        config.validate(true).expect("mock config must validate");
        assert_eq!(config.db_path(true), MEMORY_DB_PATH);
        assert_eq!(config.server.bind, "127.0.0.1:7373");
    }

    #[test]
    fn empty_tokens_rejected_outside_mock_mode() {
        let config = Config::default();
        assert!(config.validate(false).is_err());
        assert!(config.validate(true).is_ok());
    }

    #[test]
    fn identical_tokens_rejected() {
        let mut config = Config::default();
        config.auth.read_token = "same".to_string();
        config.auth.action_token = "same".to_string();
        assert!(config.validate(false).is_err());
    }

    #[test]
    fn bad_values_rejected() {
        let mut config = Config::mock_default();
        config.server.bind = "nonsense".to_string();
        assert!(config.validate(true).is_err());

        let mut config = Config::mock_default();
        config.storage.raw_retention_hours = 0;
        assert!(config.validate(true).is_err());

        let mut config = Config::mock_default();
        config.wol[0].mac = "00-11-22-33-44-55".to_string();
        assert!(config.validate(true).is_err());

        let mut config = Config::mock_default();
        config.actions[0].target = "../etc".to_string();
        assert!(config.validate(true).is_err());
    }

    #[test]
    fn unknown_keys_and_action_kinds_are_rejected() {
        assert!(Config::from_toml("protected_containers = [\"caddy\"]").is_err());
        let shell = "[[actions]]\nid = \"x\"\nkind = \"shell\"\nlabel = \"x\"\n";
        assert!(Config::from_toml(shell).is_err());
    }

    #[test]
    fn partial_threshold_keeps_metric_defaults() {
        let config = Config::from_toml("[alerts.temp]\nfor_seconds = 5\n").unwrap();
        let rule = config.alerts.temp_rule();
        assert_eq!(rule.for_seconds, 5);
        assert_eq!(rule.warning, 75.0);
    }

    #[test]
    fn debug_output_hides_tokens() {
        let config = Config::mock_default();
        assert!(!format!("{config:?}").contains(MOCK_ACTION_TOKEN));
    }
}
