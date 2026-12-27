//! Threshold and state alerting with hysteresis, cooldown and snooze.
//!
//! The engine is pure: callers pass the current time, and persist or publish
//! the returned changes. A metric that is unavailable leaves its alert as is.

use std::collections::{BTreeMap, HashSet};

use crate::collectors::SampleData;
use crate::config::{Config, ThresholdRule};
use crate::models::{round1, AlertItem, AlertState, Severity, SnoozeDuration};

const CPU: &str = "cpu_high";
const RAM: &str = "ram_high";
const TEMP: &str = "temp_high";
const DISK: &str = "disk_high";
const SMART: &str = "smart_degraded";
const CONTAINER: &str = "container_stopped";
const PROBE: &str = "probe_offline";
const VPN: &str = "vpn_offline";

/// An alert that was created, updated or resolved.
#[derive(Debug, Clone)]
pub struct AlertChange {
    pub item: AlertItem,
    pub target: String,
}

/// The instantaneous state of one rule, derived from a sample.
struct Condition {
    rule_id: &'static str,
    target: String,
    level: Option<Severity>,
    value: f64,
    title: String,
    message: String,
    for_seconds: u64,
    cooldown_secs: u64,
}

#[derive(Default)]
struct RuleState {
    warn_since: Option<i64>,
    crit_since: Option<i64>,
    active: Option<AlertItem>,
    target: String,
    last_resolved: Option<(i64, Severity)>,
    snoozed_until: Option<i64>,
}

fn key(rule_id: &str, target: &str) -> String {
    format!("{rule_id}:{target}")
}

fn elapsed(since: Option<i64>, now: i64, for_seconds: u64) -> bool {
    let needed = i64::try_from(for_seconds).unwrap_or(i64::MAX);
    since.is_some_and(|start| now.saturating_sub(start) >= needed)
}

pub struct AlertEngine {
    config: Config,
    states: BTreeMap<String, RuleState>,
    last_seq: u64,
}

impl AlertEngine {
    pub fn new(config: &Config) -> Self {
        Self {
            config: config.clone(),
            states: BTreeMap::new(),
            last_seq: 0,
        }
    }

    /// Keys of every rule that the current configuration can evaluate.
    fn configured_keys(&self) -> HashSet<String> {
        let rules = &self.config.alerts;
        let mut keys = HashSet::new();
        for (rule_id, rule) in [
            (CPU, rules.cpu_rule()),
            (RAM, rules.ram_rule()),
            (TEMP, rules.temp_rule()),
            (DISK, rules.disk_rule()),
        ] {
            if rule.enabled {
                keys.insert(key(rule_id, ""));
            }
        }
        if rules.smart.enabled {
            keys.insert(key(SMART, ""));
        }
        if rules.container_stopped.enabled {
            for name in &rules.container_stopped.watch {
                keys.insert(key(CONTAINER, name));
            }
        }
        if rules.probe_offline.enabled {
            for probe in &self.config.probes {
                let target = format!("{}:{}", probe.kind.as_str(), probe.name);
                keys.insert(key(PROBE, &target));
            }
            for unit in &self.config.collectors.systemd.units {
                keys.insert(key(PROBE, &format!("systemd:{unit}")));
            }
            if self.config.collectors.tailscale.enabled {
                keys.insert(key(VPN, ""));
            }
        }
        keys
    }

    /// Reload open alerts after a restart. Alerts whose rule is no longer
    /// configured are returned as resolved.
    pub fn restore(
        &mut self,
        open: Vec<(AlertItem, String)>,
        last_seq: u64,
        now: i64,
    ) -> Vec<AlertChange> {
        self.last_seq = self.last_seq.max(last_seq);
        let configured = self.configured_keys();
        let mut changes = Vec::new();
        for (mut item, target) in open {
            let state_key = key(&item.rule_id, &target);
            let duplicate = self
                .states
                .get(&state_key)
                .is_some_and(|state| state.active.is_some());
            if configured.contains(&state_key) && !duplicate {
                let state = self.states.entry(state_key).or_default();
                state.snoozed_until = item.snoozed_until_epoch;
                state.target = target;
                state.active = Some(item);
            } else {
                item.state = AlertState::Resolved;
                item.resolved_at_epoch = Some(now);
                item.snoozed_until_epoch = None;
                changes.push(AlertChange { item, target });
            }
        }
        changes
    }

    fn threshold(
        rule_id: &'static str,
        rule: ThresholdRule,
        value: f64,
        title: &str,
        message: String,
    ) -> Condition {
        let level = if value >= rule.critical {
            Some(Severity::Critical)
        } else if value >= rule.warning {
            Some(Severity::Warning)
        } else {
            None
        };
        Condition {
            rule_id,
            target: String::new(),
            level,
            value: round1(value),
            title: title.to_string(),
            message,
            for_seconds: rule.for_seconds,
            cooldown_secs: rule.cooldown_secs,
        }
    }

    fn conditions(&self, sample: &SampleData) -> Vec<Condition> {
        let rules = &self.config.alerts;
        let mut out = Vec::new();

        let cpu = rules.cpu_rule();
        if cpu.enabled {
            let value = sample.host.cpu_pct;
            let message = format!("CPU usage is {value:.1}%");
            out.push(Self::threshold(CPU, cpu, value, "High CPU usage", message));
        }
        let ram = rules.ram_rule();
        if ram.enabled && sample.host.ram_total_mb > 0 {
            let value = sample.host.ram_pct;
            let message = format!("Memory usage is {value:.1}%");
            out.push(Self::threshold(
                RAM,
                ram,
                value,
                "High memory usage",
                message,
            ));
        }
        let temp = rules.temp_rule();
        if temp.enabled && sample.thermal.available {
            let value = sample.thermal.max_temp_c;
            let message = format!("Hottest sensor reads {value:.1} °C");
            out.push(Self::threshold(
                TEMP,
                temp,
                value,
                "High temperature",
                message,
            ));
        }
        let disk = rules.disk_rule();
        if disk.enabled && !sample.storage.partitions.is_empty() {
            let value = sample.storage.max_disk_pct;
            let mount = sample
                .storage
                .partitions
                .iter()
                .max_by(|a, b| a.used_pct.total_cmp(&b.used_pct))
                .map_or("disk", |p| p.mount.as_str());
            let message = format!("{mount} is {value:.1}% full");
            out.push(Self::threshold(
                DISK,
                disk,
                value,
                "Disk almost full",
                message,
            ));
        }

        if rules.smart.enabled && sample.storage.smart_available {
            let sectors = sample.storage.smart_reallocated_sectors;
            let bad = !sample.storage.smart_healthy || sectors > 0;
            out.push(Condition {
                rule_id: SMART,
                target: String::new(),
                level: bad.then_some(Severity::Critical),
                value: sectors as f64,
                title: "Disk health degraded".to_string(),
                message: format!("SMART reports a problem ({sectors} reallocated sectors)"),
                for_seconds: 0,
                cooldown_secs: rules.smart.cooldown_secs,
            });
        }

        let containers = &rules.container_stopped;
        if containers.enabled && sample.docker.available {
            for name in &containers.watch {
                let found = sample.docker.containers.iter().find(|c| &c.name == name);
                let running = found.is_some_and(|c| c.state == "running");
                let status = found.map_or("not found", |c| c.status.as_str());
                out.push(Condition {
                    rule_id: CONTAINER,
                    target: name.clone(),
                    level: (!running).then_some(Severity::Warning),
                    value: if running { 0.0 } else { 1.0 },
                    title: "Container stopped".to_string(),
                    message: format!("{name} is not running ({status})"),
                    for_seconds: containers.for_seconds,
                    cooldown_secs: containers.cooldown_secs,
                });
            }
        }

        let offline = &rules.probe_offline;
        if offline.enabled {
            let checks = sample.probes.checks.iter();
            for check in checks.filter(|c| c.kind != "tailscale") {
                out.push(Condition {
                    rule_id: PROBE,
                    target: format!("{}:{}", check.kind, check.name),
                    level: (!check.ok).then_some(Severity::Warning),
                    value: if check.ok { 0.0 } else { 1.0 },
                    title: format!("{} is offline", check.name),
                    message: format!("{} check failed: {}", check.kind, check.detail),
                    for_seconds: offline.for_seconds,
                    cooldown_secs: offline.cooldown_secs,
                });
            }
            if self.config.collectors.tailscale.enabled {
                let online = sample.probes.tailscale_online;
                out.push(Condition {
                    rule_id: VPN,
                    target: String::new(),
                    level: (!online).then_some(Severity::Warning),
                    value: if online { 0.0 } else { 1.0 },
                    title: "VPN offline".to_string(),
                    message: "Tailscale is not connected".to_string(),
                    for_seconds: offline.for_seconds,
                    cooldown_secs: offline.cooldown_secs,
                });
            }
        }
        out
    }

    /// Apply one sample and return every alert that changed state or severity.
    pub fn evaluate(&mut self, sample: &SampleData, now: i64) -> Vec<AlertChange> {
        let mut changes = Vec::new();
        for condition in self.conditions(sample) {
            let state = self
                .states
                .entry(key(condition.rule_id, &condition.target))
                .or_default();
            state.target.clone_from(&condition.target);
            if let Some(item) = Self::step(state, &condition, &mut self.last_seq, now) {
                changes.push(AlertChange {
                    item,
                    target: condition.target,
                });
            }
        }
        changes
    }

    fn step(
        state: &mut RuleState,
        condition: &Condition,
        last_seq: &mut u64,
        now: i64,
    ) -> Option<AlertItem> {
        let mut changed = false;
        if state.snoozed_until.is_some_and(|until| until <= now) {
            state.snoozed_until = None;
            if let Some(alert) = state.active.as_mut() {
                alert.state = AlertState::Firing;
                alert.snoozed_until_epoch = None;
                changed = true;
            }
        }

        let Some(level) = condition.level else {
            state.warn_since = None;
            state.crit_since = None;
            let mut alert = state.active.take()?;
            alert.state = AlertState::Resolved;
            alert.resolved_at_epoch = Some(now);
            alert.snoozed_until_epoch = None;
            alert.value = condition.value;
            state.last_resolved = Some((now, alert.severity));
            return Some(alert);
        };

        state.warn_since.get_or_insert(now);
        if level == Severity::Critical {
            state.crit_since.get_or_insert(now);
        } else {
            state.crit_since = None;
        }
        let critical_held = elapsed(state.crit_since, now, condition.for_seconds);

        if let Some(alert) = state.active.as_mut() {
            let severity = match level {
                Severity::Critical if critical_held => Severity::Critical,
                Severity::Critical => alert.severity,
                other => other,
            };
            alert.value = condition.value;
            alert.message.clone_from(&condition.message);
            if severity != alert.severity {
                // An escalation is new information: it breaks through a snooze.
                if severity > alert.severity {
                    state.snoozed_until = None;
                    alert.state = AlertState::Firing;
                    alert.snoozed_until_epoch = None;
                }
                alert.severity = severity;
                changed = true;
            }
            return changed.then(|| alert.clone());
        }

        let severity = if critical_held {
            Severity::Critical
        } else if elapsed(state.warn_since, now, condition.for_seconds) {
            Severity::Warning
        } else {
            return None;
        };
        let cooldown = i64::try_from(condition.cooldown_secs).unwrap_or(0);
        if let Some((resolved_at, previous)) = state.last_resolved {
            if severity <= previous && now.saturating_sub(resolved_at) < cooldown {
                return None;
            }
        }

        *last_seq += 1;
        let alert = AlertItem {
            id: format!("alert-{last_seq}"),
            rule_id: condition.rule_id.to_string(),
            severity,
            state: if state.snoozed_until.is_some() {
                AlertState::Snoozed
            } else {
                AlertState::Firing
            },
            title: condition.title.clone(),
            message: condition.message.clone(),
            value: condition.value,
            started_at_epoch: now,
            snoozed_until_epoch: state.snoozed_until,
            resolved_at_epoch: None,
        };
        state.active = Some(alert.clone());
        Some(alert)
    }

    /// Snooze an active alert. Returns `None` for unknown or resolved ids.
    pub fn snooze(&mut self, id: &str, duration: SnoozeDuration, now: i64) -> Option<AlertChange> {
        let until = now + duration.secs();
        for state in self.states.values_mut() {
            if let Some(alert) = state.active.as_mut() {
                if alert.id == id {
                    alert.state = AlertState::Snoozed;
                    alert.snoozed_until_epoch = Some(until);
                    state.snoozed_until = Some(until);
                    return Some(AlertChange {
                        item: alert.clone(),
                        target: state.target.clone(),
                    });
                }
            }
        }
        None
    }

    /// Active (firing or snoozed) alerts, most severe and oldest first.
    pub fn active(&self) -> Vec<AlertItem> {
        let mut alerts: Vec<AlertItem> = self
            .states
            .values()
            .filter_map(|state| state.active.clone())
            .collect();
        alerts.sort_by(|a, b| {
            b.severity
                .cmp(&a.severity)
                .then(a.started_at_epoch.cmp(&b.started_at_epoch))
                .then_with(|| a.id.cmp(&b.id))
        });
        alerts
    }

    /// Worst severity among active alerts that are not snoozed.
    pub fn overall_severity(&self) -> Severity {
        self.states
            .values()
            .filter_map(|state| state.active.as_ref())
            .filter(|alert| alert.state == AlertState::Firing)
            .map(|alert| alert.severity)
            .max()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const T0: i64 = 1_000_000;

    /// An engine where only the CPU rule is enabled.
    fn cpu_engine(for_seconds: u64, cooldown_secs: u64) -> AlertEngine {
        let mut config = Config::default();
        config.alerts.cpu.for_seconds = Some(for_seconds);
        config.alerts.cpu.cooldown_secs = Some(cooldown_secs);
        AlertEngine::new(&config)
    }

    fn cpu(value: f64) -> SampleData {
        let mut sample = SampleData::default();
        sample.host.cpu_pct = value;
        sample
    }

    #[test]
    fn hysteresis_waits_for_duration() {
        let mut engine = cpu_engine(60, 0);
        assert!(engine.evaluate(&cpu(90.0), T0).is_empty());
        assert!(engine.evaluate(&cpu(90.0), T0 + 59).is_empty());
        let fired = engine.evaluate(&cpu(90.0), T0 + 60);
        assert_eq!(fired.len(), 1);
        assert_eq!(fired[0].item.severity, Severity::Warning);
        assert_eq!(engine.overall_severity(), Severity::Warning);
    }

    #[test]
    fn a_dip_resets_the_timer() {
        let mut engine = cpu_engine(60, 0);
        engine.evaluate(&cpu(90.0), T0);
        engine.evaluate(&cpu(10.0), T0 + 30);
        assert!(engine.evaluate(&cpu(90.0), T0 + 61).is_empty());
    }

    #[test]
    fn escalates_downgrades_and_resolves() {
        let mut engine = cpu_engine(0, 0);
        engine.evaluate(&cpu(90.0), T0);
        let up = engine.evaluate(&cpu(99.0), T0 + 1);
        assert_eq!(up[0].item.severity, Severity::Critical);
        let down = engine.evaluate(&cpu(90.0), T0 + 2);
        assert_eq!(down[0].item.severity, Severity::Warning);
        let done = engine.evaluate(&cpu(10.0), T0 + 3);
        assert_eq!(done[0].item.state, AlertState::Resolved);
        assert_eq!(done[0].item.resolved_at_epoch, Some(T0 + 3));
        assert!(engine.active().is_empty());
        assert_eq!(engine.overall_severity(), Severity::Ok);
    }

    #[test]
    fn cooldown_suppresses_refiring() {
        let mut engine = cpu_engine(0, 300);
        engine.evaluate(&cpu(90.0), T0);
        engine.evaluate(&cpu(10.0), T0 + 10);
        assert!(engine.evaluate(&cpu(90.0), T0 + 20).is_empty());
        let again = engine.evaluate(&cpu(90.0), T0 + 310);
        assert_eq!(again[0].item.id, "alert-2");
    }

    #[test]
    fn snooze_durations_and_expiry() {
        for (duration, secs) in [
            (SnoozeDuration::FifteenMinutes, 900),
            (SnoozeDuration::OneHour, 3600),
            (SnoozeDuration::EightHours, 28_800),
        ] {
            let mut engine = cpu_engine(0, 0);
            engine.evaluate(&cpu(90.0), T0);
            let snoozed = engine.snooze("alert-1", duration, T0).unwrap();
            assert_eq!(snoozed.item.snoozed_until_epoch, Some(T0 + secs));
            assert_eq!(engine.active()[0].state, AlertState::Snoozed);
            assert_eq!(engine.overall_severity(), Severity::Ok);

            engine.evaluate(&cpu(90.0), T0 + secs - 1);
            assert_eq!(engine.active()[0].state, AlertState::Snoozed);
            let woke = engine.evaluate(&cpu(90.0), T0 + secs);
            assert_eq!(woke[0].item.state, AlertState::Firing);
            assert_eq!(engine.overall_severity(), Severity::Warning);
        }
        let mut engine = cpu_engine(0, 0);
        assert!(engine
            .snooze("missing", SnoozeDuration::OneHour, T0)
            .is_none());
    }

    #[test]
    fn smart_problem_is_immediately_critical() {
        let mut engine = AlertEngine::new(&Config::default());
        let mut sample = SampleData::default();
        sample.storage.smart_available = true;
        sample.storage.smart_healthy = true;
        sample.storage.smart_reallocated_sectors = 4;
        let changes = engine.evaluate(&sample, T0);
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].item.rule_id, SMART);
        assert_eq!(changes[0].item.severity, Severity::Critical);

        // Losing SMART data must not resolve the alert.
        sample.storage.smart_available = false;
        assert!(engine.evaluate(&sample, T0 + 1).is_empty());
        assert_eq!(engine.active().len(), 1);
    }

    #[test]
    fn restore_keeps_configured_alerts_and_resolves_orphans() {
        let mut first = cpu_engine(0, 0);
        let fired = first.evaluate(&cpu(90.0), T0);
        let mut orphan = fired[0].item.clone();
        orphan.id = "alert-9".to_string();
        orphan.rule_id = CONTAINER.to_string();

        let mut engine = cpu_engine(0, 0);
        let changes = engine.restore(
            vec![
                (fired[0].item.clone(), String::new()),
                (orphan, "gone".to_string()),
            ],
            9,
            T0 + 5,
        );
        assert_eq!(changes.len(), 1);
        assert_eq!(changes[0].item.state, AlertState::Resolved);
        assert_eq!(engine.active()[0].id, "alert-1");
        assert!(engine.evaluate(&cpu(90.0), T0 + 6).is_empty());
    }
}
