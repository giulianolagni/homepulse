//! CPU, load, memory, uptime and network throughput.

use std::collections::HashMap;
use std::time::Instant;

use sysinfo::{Networks, System, MINIMUM_CPU_UPDATE_INTERVAL};

use crate::models::{round1, round2, HostMetrics};

pub struct HostCollector {
    system: System,
    networks: Networks,
    /// Previous (received, transmitted) byte totals per interface.
    previous: HashMap<String, (u64, u64)>,
    previous_at: Option<Instant>,
    cpu_primed: bool,
}

impl Default for HostCollector {
    fn default() -> Self {
        Self::new()
    }
}

/// Skip loopback and container plumbing, which would double count traffic.
fn is_external_interface(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    !(lower == "lo"
        || lower.contains("loopback")
        || lower.starts_with("veth")
        || lower.starts_with("br-")
        || lower.starts_with("docker")
        || lower.starts_with("virbr"))
}

/// Bytes transferred over `secs` seconds, expressed in bits per second.
fn bits_per_second(bytes: u64, secs: f64) -> u64 {
    if secs > 0.0 {
        (bytes as f64 * 8.0 / secs) as u64
    } else {
        0
    }
}

fn percent(used: u64, total: u64) -> f64 {
    if total == 0 {
        0.0
    } else {
        round1(used as f64 / total as f64 * 100.0)
    }
}

impl HostCollector {
    pub fn new() -> Self {
        Self {
            system: System::new(),
            networks: Networks::new_with_refreshed_list(),
            previous: HashMap::new(),
            previous_at: None,
            cpu_primed: false,
        }
    }

    pub async fn sample(&mut self) -> HostMetrics {
        if !self.cpu_primed {
            // CPU usage is a delta, so the first reading needs a baseline.
            self.system.refresh_cpu_usage();
            tokio::time::sleep(MINIMUM_CPU_UPDATE_INTERVAL).await;
            self.cpu_primed = true;
        }
        self.system.refresh_cpu_usage();
        self.system.refresh_memory();
        self.networks.refresh_list();

        let now = Instant::now();
        let secs = self
            .previous_at
            .map_or(0.0, |at| now.duration_since(at).as_secs_f64());
        let mut current = HashMap::new();
        let (mut rx, mut tx) = (0u64, 0u64);
        for (name, data) in &self.networks {
            if !is_external_interface(name) {
                continue;
            }
            let totals = (data.total_received(), data.total_transmitted());
            if let Some(before) = self.previous.get(name) {
                rx = rx.saturating_add(totals.0.saturating_sub(before.0));
                tx = tx.saturating_add(totals.1.saturating_sub(before.1));
            }
            current.insert(name.clone(), totals);
        }
        self.previous = current;
        self.previous_at = Some(now);

        // `sysinfo` reads the kernel load average on Linux; Windows reports zero.
        let load = System::load_average();
        let total = self.system.total_memory();
        let used = self.system.used_memory();
        HostMetrics {
            cpu_pct: round1(f64::from(self.system.global_cpu_usage())),
            load_1m: round2(load.one),
            load_5m: round2(load.five),
            load_15m: round2(load.fifteen),
            ram_pct: percent(used, total),
            ram_used_mb: used / 1_048_576,
            ram_total_mb: total / 1_048_576,
            swap_pct: percent(self.system.used_swap(), self.system.total_swap()),
            uptime_secs: System::uptime(),
            net_rx_bps: bits_per_second(rx, secs),
            net_tx_bps: bits_per_second(tx, secs),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filters_virtual_interfaces() {
        assert!(is_external_interface("eth0"));
        assert!(is_external_interface("tailscale0"));
        assert!(!is_external_interface("lo"));
        assert!(!is_external_interface("veth12ab"));
        assert!(!is_external_interface("docker0"));
        assert!(!is_external_interface("Loopback Pseudo-Interface 1"));
    }

    #[test]
    fn computes_rates_and_percentages() {
        assert_eq!(bits_per_second(1000, 2.0), 4000);
        assert_eq!(bits_per_second(1000, 0.0), 0);
        assert_eq!(percent(1, 3), 33.3);
        assert_eq!(percent(1, 0), 0.0);
    }
}
