//! Disk usage and optional SMART health.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use serde_json::Value;
use sysinfo::Disks;

use crate::config::SmartConfig;
use crate::models::{round1, Partition, StorageInfo};

use super::run_command;

const PSEUDO_FILESYSTEMS: [&str; 10] = [
    "tmpfs",
    "devtmpfs",
    "squashfs",
    "ramfs",
    "proc",
    "sysfs",
    "devfs",
    "iso9660",
    "efivarfs",
    "fuse.snapfuse",
];
const IGNORED_MOUNT_PREFIXES: [&str; 6] =
    ["/proc", "/sys", "/dev", "/run", "/snap", "/var/lib/docker"];
const IGNORED_MOUNTS: [&str; 3] = ["/etc/resolv.conf", "/etc/hostname", "/etc/hosts"];
const GIB: f64 = 1_073_741_824.0;

/// A mount as reported by the OS.
#[derive(Debug, Clone)]
pub struct RawDisk {
    pub device: String,
    pub filesystem: String,
    pub mount: String,
    pub total: u64,
    pub available: u64,
}

fn is_real(disk: &RawDisk) -> bool {
    let mount = disk.mount.as_str();
    let ignored_prefix = IGNORED_MOUNT_PREFIXES.iter().any(|prefix| {
        mount
            .strip_prefix(prefix)
            .is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    });
    // An overlay root is how a containerised agent sees the host disk.
    let pseudo = PSEUDO_FILESYSTEMS.contains(&disk.filesystem.as_str())
        || (disk.filesystem == "overlay" && mount != "/");
    disk.total > 0 && !ignored_prefix && !pseudo && !IGNORED_MOUNTS.contains(&mount)
}

/// Filter to real filesystems, one entry per device (shortest mount wins),
/// with `/` first and then the fullest.
pub fn select_partitions(disks: Vec<RawDisk>) -> Vec<Partition> {
    let mut by_device: HashMap<(String, u64), RawDisk> = HashMap::new();
    for disk in disks.into_iter().filter(is_real) {
        let device = if disk.device.is_empty() {
            disk.mount.clone()
        } else {
            disk.device.clone()
        };
        let key = (device, disk.total);
        let better = by_device
            .get(&key)
            .is_none_or(|kept| disk.mount.len() < kept.mount.len());
        if better {
            by_device.insert(key, disk);
        }
    }

    let mut partitions: Vec<Partition> = by_device
        .into_values()
        .map(|disk| {
            let used = disk.total.saturating_sub(disk.available);
            Partition {
                used_pct: round1(used as f64 / disk.total as f64 * 100.0),
                used_gb: round1(used as f64 / GIB),
                total_gb: round1(disk.total as f64 / GIB),
                mount: disk.mount,
            }
        })
        .collect();
    partitions.sort_by(|a, b| {
        (b.mount == "/")
            .cmp(&(a.mount == "/"))
            .then(b.used_pct.total_cmp(&a.used_pct))
            .then_with(|| a.mount.cmp(&b.mount))
    });
    partitions
}

fn list_disks() -> Vec<RawDisk> {
    Disks::new_with_refreshed_list()
        .list()
        .iter()
        .map(|disk| RawDisk {
            device: disk.name().to_string_lossy().into_owned(),
            filesystem: disk.file_system().to_string_lossy().into_owned(),
            mount: disk.mount_point().to_string_lossy().into_owned(),
            total: disk.total_space(),
            available: disk.available_space(),
        })
        .collect()
}

/// Parse `smartctl -j -H -A` output into (passed, reallocated sectors).
pub fn parse_smartctl(json: &[u8]) -> Option<(bool, u64)> {
    let value: Value = serde_json::from_slice(json).ok()?;
    let passed = value.get("smart_status")?.get("passed")?.as_bool()?;
    let reallocated = value
        .pointer("/ata_smart_attributes/table")
        .and_then(Value::as_array)
        .and_then(|table| {
            table
                .iter()
                .find(|row| row.get("id").and_then(Value::as_u64) == Some(5))
        })
        .and_then(|row| row.pointer("/raw/value"))
        .and_then(Value::as_u64)
        .unwrap_or(0);
    Some((passed, reallocated))
}

#[derive(Debug, Clone, Copy)]
struct SmartSummary {
    available: bool,
    healthy: bool,
    reallocated: u64,
}

impl SmartSummary {
    fn from_readings(readings: &[(bool, u64)]) -> Self {
        Self {
            available: !readings.is_empty(),
            healthy: readings.iter().all(|(passed, _)| *passed),
            reallocated: readings.iter().map(|(_, count)| count).sum(),
        }
    }
}

pub struct StorageCollector {
    devices: Vec<String>,
    interval: Duration,
    cache: Option<(Instant, SmartSummary)>,
}

impl StorageCollector {
    pub fn new(config: &SmartConfig) -> Self {
        Self {
            devices: config.devices.clone(),
            interval: Duration::from_secs(config.interval_secs),
            cache: None,
        }
    }

    async fn smart(&mut self) -> SmartSummary {
        if let Some((at, summary)) = self.cache {
            if at.elapsed() < self.interval {
                return summary;
            }
        }
        let mut readings = Vec::new();
        for device in &self.devices {
            let args = ["-j", "-H", "-A", device.as_str()];
            // smartctl's exit status is a bit mask, so parse stdout regardless.
            let reading = run_command("smartctl", &args, Duration::from_secs(10))
                .await
                .and_then(|output| parse_smartctl(&output.stdout));
            match reading {
                Some(reading) => readings.push(reading),
                None => tracing::debug!(%device, "SMART data unavailable"),
            }
        }
        let summary = SmartSummary::from_readings(&readings);
        self.cache = Some((Instant::now(), summary));
        summary
    }

    pub async fn sample(&mut self) -> StorageInfo {
        // Enumerating mounts can block (for example on a stale network share).
        let disks = tokio::task::spawn_blocking(list_disks)
            .await
            .unwrap_or_default();
        let partitions = select_partitions(disks);
        let smart = self.smart().await;
        StorageInfo {
            max_disk_pct: partitions.iter().map(|p| p.used_pct).fold(0.0, f64::max),
            partitions,
            smart_healthy: smart.healthy,
            smart_available: smart.available,
            smart_reallocated_sectors: smart.reallocated,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn disk(device: &str, filesystem: &str, mount: &str, available: u64) -> RawDisk {
        RawDisk {
            device: device.to_string(),
            filesystem: filesystem.to_string(),
            mount: mount.to_string(),
            total: 1000,
            available,
        }
    }

    #[test]
    fn selects_real_partitions_once() {
        let partitions = select_partitions(vec![
            disk("/dev/sda1", "ext4", "/", 400),
            disk("/dev/sda1", "ext4", "/mnt/bind", 400),
            disk("tmpfs", "tmpfs", "/tmp", 1),
            disk("overlay", "overlay", "/var/lib/docker/overlay2/x", 1),
            disk("/dev/sdb1", "ext4", "/devdata", 100),
        ]);
        let mounts: Vec<&str> = partitions.iter().map(|p| p.mount.as_str()).collect();
        assert_eq!(mounts, ["/", "/devdata"]);
        assert_eq!(partitions[0].used_pct, 60.0);
    }

    #[test]
    fn parses_smartctl_json() {
        let json = br#"{"smart_status":{"passed":true},"ata_smart_attributes":
            {"table":[{"id":5,"raw":{"value":8}}]}}"#;
        assert_eq!(parse_smartctl(json), Some((true, 8)));
        assert_eq!(parse_smartctl(br#"{"smartctl":{}}"#), None);
        assert_eq!(parse_smartctl(b"not json"), None);
    }

    #[test]
    fn no_readings_means_unavailable() {
        let summary = SmartSummary::from_readings(&[]);
        assert!(!summary.available);
        assert!(summary.healthy);
    }
}
