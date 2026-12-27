//! Metric collection: the real system collector and a deterministic mock.

pub mod docker;
pub mod host;
pub mod probes;
pub mod storage;
pub mod thermal;

use std::collections::HashSet;
use std::future::Future;
use std::pin::Pin;
use std::process::{Output, Stdio};
use std::time::Duration;

use crate::config::Config;
use crate::models::{
    round1, round2, ContainerInfo, DockerInfo, HistoryPoint, HostMetrics, Partition, ProbeCheck,
    ProbesInfo, StorageInfo, TempSensor, ThermalInfo,
};

use self::docker::{is_protected, protected_set, DockerClient};
use self::host::HostCollector;
use self::probes::ProbeRunner;
use self::storage::StorageCollector;

/// Everything gathered in one collection pass, before any trimming.
#[derive(Debug, Clone, Default)]
pub struct SampleData {
    pub host: HostMetrics,
    pub thermal: ThermalInfo,
    pub storage: StorageInfo,
    pub docker: DockerInfo,
    pub probes: ProbesInfo,
}

impl SampleData {
    pub fn history_point(&self, ts_epoch: i64) -> HistoryPoint {
        HistoryPoint {
            ts_epoch,
            cpu_pct: self.host.cpu_pct,
            ram_pct: self.host.ram_pct,
            temp_max_c: self.thermal.max_temp_c,
            disk_max_pct: self.storage.max_disk_pct,
            net_rx_bps: self.host.net_rx_bps,
            net_tx_bps: self.host.net_tx_bps,
            containers_up: self.docker.running,
            containers_down: self.docker.stopped,
        }
    }
}

pub type CollectFuture<'a> = Pin<Box<dyn Future<Output = SampleData> + Send + 'a>>;

pub trait Collector: Send {
    fn collect(&mut self) -> CollectFuture<'_>;
}

/// Run a fixed program (never a shell) with a timeout. `None` if it could not
/// be started or did not finish in time.
pub(crate) async fn run_command(program: &str, args: &[&str], limit: Duration) -> Option<Output> {
    let mut command = tokio::process::Command::new(program);
    command.args(args).stdin(Stdio::null()).kill_on_drop(true);
    tokio::time::timeout(limit, command.output())
        .await
        .ok()?
        .ok()
}

/// Collects real metrics from the machine the agent runs on.
pub struct SystemCollector {
    host: HostCollector,
    storage: StorageCollector,
    docker: Option<DockerClient>,
    protected: HashSet<String>,
    probes: ProbeRunner,
    thermal_enabled: bool,
}

impl SystemCollector {
    pub fn new(config: &Config) -> Result<Self, reqwest::Error> {
        let docker = if config.docker.enabled {
            Some(DockerClient::new(&config.docker)?)
        } else {
            None
        };
        Ok(Self {
            host: HostCollector::new(),
            storage: StorageCollector::new(&config.collectors.smart),
            docker,
            protected: protected_set(&config.docker.protected_containers),
            probes: ProbeRunner::new(config)?,
            thermal_enabled: config.collectors.thermal.enabled,
        })
    }

    async fn gather(&mut self) -> SampleData {
        let host = self.host.sample().await;
        let thermal = if self.thermal_enabled {
            thermal::collect()
        } else {
            ThermalInfo::default()
        };
        let docker = async {
            match &self.docker {
                Some(client) => client.list(&self.protected).await,
                None => DockerInfo::default(),
            }
        };
        let (storage, docker, probes) =
            tokio::join!(self.storage.sample(), docker, self.probes.run());
        SampleData {
            host,
            thermal,
            storage,
            docker,
            probes,
        }
    }
}

impl Collector for SystemCollector {
    fn collect(&mut self) -> CollectFuture<'_> {
        Box::pin(self.gather())
    }
}

const MOCK_CONTAINERS: [&str; 9] = [
    "jellyfin",
    "immich_server",
    "immich_machine_learning",
    "caddy",
    "adguardhome",
    "homeassistant",
    "postgres",
    "redis",
    "syncthing",
];
const MOCK_STOPPED: &str = "immich_machine_learning";
/// Ticks per mock cycle; a CPU spike occupies part of each cycle.
const MOCK_CYCLE: u64 = 72;

fn wave(tick: u64, frequency: f64, amplitude: f64) -> f64 {
    (tick as f64 * frequency).sin() * amplitude
}

/// Deterministic collector: the n-th sample is always the same.
pub struct MockCollector {
    tick: u64,
    protected: HashSet<String>,
    interval_secs: u64,
}

impl MockCollector {
    pub fn new(config: &Config) -> Self {
        Self {
            tick: 0,
            protected: protected_set(&config.docker.protected_containers),
            interval_secs: config.server.interval_secs,
        }
    }

    pub fn sample_at(&self, tick: u64) -> SampleData {
        let spike = (36..48).contains(&(tick % MOCK_CYCLE));
        let cpu = if spike {
            91.0 + wave(tick, 1.1, 2.0)
        } else {
            23.0 + wave(tick, 0.35, 7.0) + wave(tick, 1.3, 3.0)
        };
        let ram = 52.1 + wave(tick, 0.07, 4.0);
        let temp = 48.5 + wave(tick, 0.2, 3.0) + if spike { 14.0 } else { 0.0 };
        let ram_total_mb = 16_000;

        let containers: Vec<ContainerInfo> = MOCK_CONTAINERS
            .iter()
            .map(|&name| {
                let stopped = name == MOCK_STOPPED;
                ContainerInfo {
                    name: name.to_string(),
                    state: if stopped { "exited" } else { "running" }.to_string(),
                    status: if stopped {
                        "Exited (137) 2 hours ago"
                    } else {
                        "Up 4 days"
                    }
                    .to_string(),
                    protected: is_protected(&self.protected, name),
                }
            })
            .collect();

        let check = |name: &str, kind: &str, latency_ms: u64, detail: &str| ProbeCheck {
            name: name.to_string(),
            kind: kind.to_string(),
            ok: true,
            latency_ms,
            detail: detail.to_string(),
        };
        let partition = |mount: &str, used_gb: f64, total_gb: f64| Partition {
            mount: mount.to_string(),
            used_pct: round1(used_gb / total_gb * 100.0),
            used_gb,
            total_gb,
        };

        SampleData {
            host: HostMetrics {
                cpu_pct: round1(cpu),
                load_1m: round2(cpu / 40.0),
                load_5m: 0.6,
                load_15m: 0.5,
                ram_pct: round1(ram),
                ram_used_mb: (ram / 100.0 * ram_total_mb as f64) as u64,
                ram_total_mb,
                swap_pct: 1.2,
                uptime_secs: 345_600 + tick * self.interval_secs,
                net_rx_bps: (124_500.0 + wave(tick, 0.4, 60_000.0)) as u64,
                net_tx_bps: (45_200.0 + wave(tick, 0.55, 20_000.0)) as u64,
            },
            thermal: ThermalInfo {
                available: true,
                max_temp_c: round1(temp),
                sensors: vec![
                    TempSensor {
                        label: "CPU".to_string(),
                        temp_c: round1(temp),
                    },
                    TempSensor {
                        label: "NVMe".to_string(),
                        temp_c: round1(38.0 + wave(tick, 0.05, 2.0)),
                    },
                ],
            },
            storage: StorageInfo {
                max_disk_pct: 72.4,
                partitions: vec![
                    partition("/", 146.8, 240.0),
                    partition("/mnt/media", 2896.0, 4000.0),
                ],
                smart_healthy: true,
                smart_available: true,
                smart_reallocated_sectors: 0,
            },
            docker: DockerInfo {
                available: true,
                running: 8,
                stopped: 1,
                containers,
            },
            probes: ProbesInfo {
                tailscale_online: true,
                checks: vec![
                    check("AdGuard", "http", 12, "HTTP 200"),
                    check("Home Assistant", "http", 31, "HTTP 200"),
                    check("Postgres", "tcp", 2, "connected"),
                    check("Tailscale", "tailscale", 8, "online"),
                ],
            },
        }
    }

    /// Plausible history for `minutes_ago` minutes before startup.
    pub fn history_point(ts_epoch: i64, minutes_ago: u64) -> HistoryPoint {
        let m = minutes_ago;
        let burst = if m % 95 > 88 { 45.0 } else { 0.0 };
        HistoryPoint {
            ts_epoch,
            cpu_pct: round1(24.0 + wave(m, 0.09, 9.0) + wave(m, 0.71, 4.0) + burst),
            ram_pct: round1(52.0 + wave(m, 0.021, 6.0) + wave(m, 0.3, 1.0)),
            temp_max_c: round1(48.0 + wave(m, 0.09, 3.0) + burst / 4.0),
            disk_max_pct: 72.4,
            net_rx_bps: (130_000.0 + wave(m, 0.13, 70_000.0) + burst * 20_000.0) as u64,
            net_tx_bps: (48_000.0 + wave(m, 0.17, 22_000.0)) as u64,
            containers_up: 8,
            containers_down: 1,
        }
    }
}

impl Collector for MockCollector {
    fn collect(&mut self) -> CollectFuture<'_> {
        let sample = self.sample_at(self.tick);
        self.tick += 1;
        Box::pin(std::future::ready(sample))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn mock_is_deterministic_and_spikes() {
        let config = Config::mock_default();
        let mut a = MockCollector::new(&config);
        let b = MockCollector::new(&config);
        let first = a.collect().await;
        assert_eq!(first.host.cpu_pct, b.sample_at(0).host.cpu_pct);
        assert!(first.host.cpu_pct < 85.0);
        assert!(b.sample_at(40).host.cpu_pct > 85.0);
        assert_eq!(first.docker.stopped, 1);
        assert!(first
            .docker
            .containers
            .iter()
            .any(|c| c.name == "caddy" && c.protected));
    }
}
