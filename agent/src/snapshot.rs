//! Keeps the public snapshot compact: its JSON is always below 4096 bytes.

use crate::models::Snapshot;

/// The serialized snapshot must be strictly smaller than this.
pub const MAX_SNAPSHOT_BYTES: usize = 4096;

/// Drop control characters (which expand when escaped) and cap the length.
fn clip(text: &mut String, max_chars: usize) {
    if text.chars().count() > max_chars || text.chars().any(char::is_control) {
        *text = text
            .chars()
            .filter(|c| !c.is_control())
            .take(max_chars)
            .collect();
    }
}

fn size(snapshot: &Snapshot) -> usize {
    serde_json::to_vec(snapshot).map_or(usize::MAX, |bytes| bytes.len())
}

/// Remove the least important entry, if any remain.
fn shed(snapshot: &mut Snapshot) -> bool {
    let containers = snapshot.docker.containers.len();
    let checks = snapshot.probes.checks.len();
    if containers > 6 {
        snapshot.docker.containers.pop();
    } else if checks > 4 {
        snapshot.probes.checks.pop();
    } else {
        return snapshot.thermal.sensors.pop().is_some()
            || snapshot.docker.containers.pop().is_some()
            || snapshot.probes.checks.pop().is_some()
            || snapshot.storage.partitions.pop().is_some()
            || snapshot.active_alerts.pop().is_some()
            || snapshot.quick_actions.pop().is_some();
    }
    true
}

/// Trim lists and strings. Container running/stopped counts stay accurate.
pub fn fit_to_limit(snapshot: &mut Snapshot) {
    clip(&mut snapshot.host_name, 64);

    // Problems first, so trimming removes healthy entries.
    snapshot
        .docker
        .containers
        .sort_by_key(|c| (c.state == "running", !c.protected));
    snapshot.probes.checks.sort_by_key(|c| c.ok);

    snapshot.docker.containers.truncate(20);
    snapshot.probes.checks.truncate(10);
    snapshot.thermal.sensors.truncate(4);
    snapshot.storage.partitions.truncate(5);
    snapshot.active_alerts.truncate(6);
    snapshot.quick_actions.truncate(8);

    for container in &mut snapshot.docker.containers {
        clip(&mut container.name, 40);
        clip(&mut container.state, 12);
        clip(&mut container.status, 32);
    }
    for check in &mut snapshot.probes.checks {
        clip(&mut check.name, 32);
        clip(&mut check.detail, 40);
    }
    for sensor in &mut snapshot.thermal.sensors {
        clip(&mut sensor.label, 24);
    }
    for partition in &mut snapshot.storage.partitions {
        clip(&mut partition.mount, 40);
    }
    for alert in &mut snapshot.active_alerts {
        clip(&mut alert.title, 48);
        clip(&mut alert.message, 96);
    }
    for action in &mut snapshot.quick_actions {
        clip(&mut action.label, 40);
        clip(&mut action.target, 64);
    }

    while size(snapshot) >= MAX_SNAPSHOT_BYTES {
        if !shed(snapshot) {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{ContainerInfo, Partition, ProbeCheck, TempSensor};

    #[test]
    fn oversized_snapshots_are_trimmed() {
        let long = "é\"\u{1}".repeat(200);
        let mut snapshot = Snapshot {
            host_name: long.clone(),
            ..Snapshot::default()
        };
        snapshot.docker.running = 99;
        snapshot.docker.stopped = 1;
        for i in 0..100 {
            snapshot.docker.containers.push(ContainerInfo {
                name: format!("{i}{long}"),
                state: "running".to_string(),
                status: long.clone(),
                protected: false,
            });
            snapshot.probes.checks.push(ProbeCheck {
                name: long.clone(),
                detail: long.clone(),
                ok: true,
                ..ProbeCheck::default()
            });
            snapshot.thermal.sensors.push(TempSensor {
                label: long.clone(),
                temp_c: 1.0,
            });
            snapshot.storage.partitions.push(Partition {
                mount: long.clone(),
                ..Partition::default()
            });
        }
        snapshot.docker.containers[99].state = "exited".to_string();

        fit_to_limit(&mut snapshot);

        assert!(size(&snapshot) < MAX_SNAPSHOT_BYTES);
        assert_eq!((snapshot.docker.running, snapshot.docker.stopped), (99, 1));
        assert_eq!(snapshot.docker.containers[0].state, "exited");
    }
}
