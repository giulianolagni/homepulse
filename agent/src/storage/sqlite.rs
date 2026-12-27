//! Thread-safe SQLite (WAL) storage for samples, alerts and the action audit.
//!
//! Every method takes the lock, runs synchronously and releases it, so the
//! connection is never held across an `.await`.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use rusqlite::{params, Connection, OptionalExtension, Row};

use crate::models::{round1, AlertItem, AlertState, HistoryPoint, Severity};

pub type StoreResult<T> = Result<T, rusqlite::Error>;

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS samples (
    ts_epoch INTEGER PRIMARY KEY,
    cpu_pct REAL NOT NULL,
    ram_pct REAL NOT NULL,
    temp_max_c REAL NOT NULL,
    disk_max_pct REAL NOT NULL,
    net_rx_bps INTEGER NOT NULL,
    net_tx_bps INTEGER NOT NULL,
    containers_up INTEGER NOT NULL,
    containers_down INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS samples_1m (
    ts_epoch INTEGER PRIMARY KEY,
    cpu_pct REAL NOT NULL,
    ram_pct REAL NOT NULL,
    temp_max_c REAL NOT NULL,
    disk_max_pct REAL NOT NULL,
    net_rx_bps INTEGER NOT NULL,
    net_tx_bps INTEGER NOT NULL,
    containers_up INTEGER NOT NULL,
    containers_down INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS alert_events (
    id TEXT PRIMARY KEY,
    rule_id TEXT NOT NULL,
    target TEXT NOT NULL DEFAULT '',
    severity TEXT NOT NULL,
    state TEXT NOT NULL,
    title TEXT NOT NULL,
    message TEXT NOT NULL,
    value REAL NOT NULL,
    started_at_epoch INTEGER NOT NULL,
    resolved_at_epoch INTEGER,
    snoozed_until_epoch INTEGER
);
CREATE TABLE IF NOT EXISTS action_audit (
    id INTEGER PRIMARY KEY AUTOINCREMENT,
    action_id TEXT NOT NULL,
    target TEXT NOT NULL,
    source TEXT NOT NULL,
    nonce TEXT NOT NULL,
    status TEXT NOT NULL,
    message TEXT NOT NULL,
    executed_at_epoch INTEGER NOT NULL,
    duration_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_audit_nonce ON action_audit (nonce);
CREATE INDEX IF NOT EXISTS idx_audit_action ON action_audit (action_id, executed_at_epoch);
CREATE INDEX IF NOT EXISTS idx_alerts_resolved ON alert_events (resolved_at_epoch);
PRAGMA user_version = 1;
";

/// Audit statuses meaning the action was actually dispatched.
const EXECUTED: &str = "('started', 'succeeded', 'failed')";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryWindow {
    Hour,
    Day,
    Week,
}

impl HistoryWindow {
    pub fn parse(value: &str) -> Option<Self> {
        match value {
            "1h" => Some(Self::Hour),
            "24h" => Some(Self::Day),
            "7d" => Some(Self::Week),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hour => "1h",
            Self::Day => "24h",
            Self::Week => "7d",
        }
    }

    /// (source table, bucket width in seconds, maximum number of points)
    fn plan(self) -> (&'static str, i64, i64) {
        match self {
            Self::Hour => ("samples", 15, 240),
            Self::Day => ("samples_1m", 300, 288),
            Self::Week => ("samples_1m", 3600, 168),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AuditRecord {
    pub action_id: String,
    pub target: String,
    pub source: String,
    pub nonce: String,
    pub status: String,
    pub message: String,
    pub executed_at_epoch: i64,
    pub duration_ms: u64,
}

#[derive(Clone)]
pub struct Store {
    conn: Arc<Mutex<Connection>>,
}

fn to_i64(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

fn to_u64(value: i64) -> u64 {
    u64::try_from(value).unwrap_or(0)
}

fn to_u32(value: i64) -> u32 {
    u32::try_from(value).unwrap_or(0)
}

fn point_from_row(row: &Row<'_>) -> rusqlite::Result<HistoryPoint> {
    Ok(HistoryPoint {
        ts_epoch: row.get(0)?,
        cpu_pct: round1(row.get(1)?),
        ram_pct: round1(row.get(2)?),
        temp_max_c: round1(row.get(3)?),
        disk_max_pct: round1(row.get(4)?),
        net_rx_bps: to_u64(row.get(5)?),
        net_tx_bps: to_u64(row.get(6)?),
        containers_up: to_u32(row.get(7)?),
        containers_down: to_u32(row.get(8)?),
    })
}

/// Columns: id, rule_id, severity, state, title, message, value, started,
/// resolved, snoozed, target.
const ALERT_COLUMNS: &str = "id, rule_id, severity, state, title, message, value, \
     started_at_epoch, resolved_at_epoch, snoozed_until_epoch, target";

fn alert_from_row(row: &Row<'_>) -> rusqlite::Result<(AlertItem, String)> {
    let severity: String = row.get(2)?;
    let state: String = row.get(3)?;
    let item = AlertItem {
        id: row.get(0)?,
        rule_id: row.get(1)?,
        severity: Severity::from_db(&severity),
        state: AlertState::from_db(&state),
        title: row.get(4)?,
        message: row.get(5)?,
        value: row.get(6)?,
        started_at_epoch: row.get(7)?,
        resolved_at_epoch: row.get(8)?,
        snoozed_until_epoch: row.get(9)?,
    };
    Ok((item, row.get(10)?))
}

fn audit_from_row(row: &Row<'_>) -> rusqlite::Result<AuditRecord> {
    Ok(AuditRecord {
        action_id: row.get(0)?,
        target: row.get(1)?,
        source: row.get(2)?,
        nonce: row.get(3)?,
        status: row.get(4)?,
        message: row.get(5)?,
        executed_at_epoch: row.get(6)?,
        duration_ms: to_u64(row.get(7)?),
    })
}

const AUDIT_COLUMNS: &str =
    "action_id, target, source, nonce, status, message, executed_at_epoch, duration_ms";

impl Store {
    /// Open (or create) the database and apply the schema. `:memory:` is allowed.
    pub fn open(path: &str) -> StoreResult<Self> {
        let conn = Connection::open(path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        // In-memory databases report `memory` here, which is expected.
        conn.query_row("PRAGMA journal_mode = WAL", [], |row| {
            row.get::<_, String>(0)
        })?;
        conn.execute_batch("PRAGMA synchronous = NORMAL;")?;
        conn.execute_batch(SCHEMA)?;
        Ok(Self {
            conn: Arc::new(Mutex::new(conn)),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Connection> {
        self.conn.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn journal_mode(&self) -> StoreResult<String> {
        self.lock()
            .query_row("PRAGMA journal_mode", [], |row| row.get(0))
    }

    fn insert_into(&self, table: &str, point: &HistoryPoint) -> StoreResult<()> {
        let sql = format!(
            "INSERT OR REPLACE INTO {table} (ts_epoch, cpu_pct, ram_pct, temp_max_c, \
             disk_max_pct, net_rx_bps, net_tx_bps, containers_up, containers_down) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)"
        );
        self.lock().execute(
            &sql,
            params![
                point.ts_epoch,
                point.cpu_pct,
                point.ram_pct,
                point.temp_max_c,
                point.disk_max_pct,
                to_i64(point.net_rx_bps),
                to_i64(point.net_tx_bps),
                point.containers_up,
                point.containers_down,
            ],
        )?;
        Ok(())
    }

    pub fn insert_sample(&self, point: &HistoryPoint) -> StoreResult<()> {
        self.insert_into("samples", point)
    }

    /// Write a one-minute row directly (used to seed mock history).
    pub fn insert_rollup(&self, point: &HistoryPoint) -> StoreResult<()> {
        self.insert_into("samples_1m", point)
    }

    pub fn sample_count(&self) -> StoreResult<i64> {
        self.lock()
            .query_row("SELECT COUNT(*) FROM samples", [], |row| row.get(0))
    }

    /// Aggregate raw samples into one-minute rows. Idempotent.
    pub fn rollup_1m(&self, now: i64) -> StoreResult<usize> {
        let conn = self.lock();
        let latest: i64 = conn.query_row(
            "SELECT COALESCE(MAX(ts_epoch), 0) FROM samples_1m",
            [],
            |row| row.get(0),
        )?;
        // Recompute whole minutes only, starting a little before the newest row.
        let since = (latest.min(now) - 120).max(0) / 60 * 60;
        conn.execute(
            "INSERT OR REPLACE INTO samples_1m (ts_epoch, cpu_pct, ram_pct, temp_max_c, \
             disk_max_pct, net_rx_bps, net_tx_bps, containers_up, containers_down) \
             SELECT (ts_epoch / 60) * 60, AVG(cpu_pct), AVG(ram_pct), MAX(temp_max_c), \
             MAX(disk_max_pct), CAST(AVG(net_rx_bps) AS INTEGER), \
             CAST(AVG(net_tx_bps) AS INTEGER), CAST(ROUND(AVG(containers_up)) AS INTEGER), \
             MAX(containers_down) FROM samples WHERE ts_epoch >= ?1 GROUP BY ts_epoch / 60",
            params![since],
        )
    }

    pub fn history(&self, window: HistoryWindow, now: i64) -> StoreResult<Vec<HistoryPoint>> {
        let (table, bucket, max_points) = window.plan();
        let since = (now / bucket - (max_points - 1)) * bucket;
        let sql = format!(
            "SELECT (ts_epoch / ?1) * ?1 AS bucket, AVG(cpu_pct), AVG(ram_pct), \
             MAX(temp_max_c), MAX(disk_max_pct), CAST(AVG(net_rx_bps) AS INTEGER), \
             CAST(AVG(net_tx_bps) AS INTEGER), CAST(ROUND(AVG(containers_up)) AS INTEGER), \
             MAX(containers_down) FROM {table} WHERE ts_epoch >= ?2 AND ts_epoch <= ?3 \
             GROUP BY bucket ORDER BY bucket"
        );
        let conn = self.lock();
        let mut statement = conn.prepare(&sql)?;
        let rows = statement.query_map(params![bucket, since, now], point_from_row)?;
        rows.collect()
    }

    /// Delete data older than the retention periods.
    pub fn prune(&self, now: i64, raw_secs: i64, rollup_secs: i64) -> StoreResult<()> {
        let conn = self.lock();
        conn.execute(
            "DELETE FROM samples WHERE ts_epoch < ?1",
            params![now - raw_secs],
        )?;
        conn.execute(
            "DELETE FROM samples_1m WHERE ts_epoch < ?1",
            params![now - rollup_secs],
        )?;
        conn.execute(
            "DELETE FROM alert_events WHERE resolved_at_epoch IS NOT NULL \
             AND resolved_at_epoch < ?1",
            params![now - rollup_secs],
        )?;
        conn.execute(
            "DELETE FROM action_audit WHERE executed_at_epoch < ?1",
            params![now - rollup_secs],
        )?;
        Ok(())
    }

    pub fn upsert_alert(&self, item: &AlertItem, target: &str) -> StoreResult<()> {
        let sql = format!(
            "INSERT OR REPLACE INTO alert_events ({ALERT_COLUMNS}) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"
        );
        self.lock().execute(
            &sql,
            params![
                item.id,
                item.rule_id,
                item.severity.as_str(),
                item.state.as_str(),
                item.title,
                item.message,
                item.value,
                item.started_at_epoch,
                item.resolved_at_epoch,
                item.snoozed_until_epoch,
                target,
            ],
        )?;
        Ok(())
    }

    /// Alerts not yet resolved, with their targets.
    pub fn open_alerts(&self) -> StoreResult<Vec<(AlertItem, String)>> {
        let sql = format!(
            "SELECT {ALERT_COLUMNS} FROM alert_events WHERE resolved_at_epoch IS NULL \
             ORDER BY started_at_epoch"
        );
        let conn = self.lock();
        let mut statement = conn.prepare(&sql)?;
        let rows = statement.query_map([], alert_from_row)?;
        rows.collect()
    }

    /// Most recently resolved alerts.
    pub fn recent_alerts(&self, limit: u32) -> StoreResult<Vec<AlertItem>> {
        let sql = format!(
            "SELECT {ALERT_COLUMNS} FROM alert_events WHERE resolved_at_epoch IS NOT NULL \
             ORDER BY resolved_at_epoch DESC, started_at_epoch DESC LIMIT ?1"
        );
        let conn = self.lock();
        let mut statement = conn.prepare(&sql)?;
        let rows = statement.query_map(params![limit], alert_from_row)?;
        rows.map(|row| row.map(|(item, _)| item)).collect()
    }

    /// Highest numeric suffix of any stored `alert-N` id.
    pub fn last_alert_seq(&self) -> StoreResult<u64> {
        let seq: i64 = self.lock().query_row(
            "SELECT COALESCE(MAX(CAST(SUBSTR(id, 7) AS INTEGER)), 0) FROM alert_events",
            [],
            |row| row.get(0),
        )?;
        Ok(to_u64(seq))
    }

    pub fn insert_audit(&self, record: &AuditRecord) -> StoreResult<i64> {
        let sql = format!(
            "INSERT INTO action_audit ({AUDIT_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)"
        );
        let conn = self.lock();
        conn.execute(
            &sql,
            params![
                record.action_id,
                record.target,
                record.source,
                record.nonce,
                record.status,
                record.message,
                record.executed_at_epoch,
                to_i64(record.duration_ms),
            ],
        )?;
        Ok(conn.last_insert_rowid())
    }

    pub fn finish_audit(
        &self,
        row_id: i64,
        status: &str,
        message: &str,
        duration_ms: u64,
    ) -> StoreResult<()> {
        self.lock().execute(
            "UPDATE action_audit SET status = ?2, message = ?3, duration_ms = ?4 WHERE id = ?1",
            params![row_id, status, message, to_i64(duration_ms)],
        )?;
        Ok(())
    }

    /// The dispatched execution recorded for a nonce, if any.
    pub fn find_by_nonce(&self, nonce: &str) -> StoreResult<Option<AuditRecord>> {
        let sql = format!(
            "SELECT {AUDIT_COLUMNS} FROM action_audit WHERE nonce = ?1 AND status IN {EXECUTED} \
             ORDER BY id LIMIT 1"
        );
        self.lock()
            .query_row(&sql, params![nonce], audit_from_row)
            .optional()
    }

    pub fn last_execution_epoch(&self, action_id: &str) -> StoreResult<Option<i64>> {
        let sql = format!(
            "SELECT MAX(executed_at_epoch) FROM action_audit \
             WHERE action_id = ?1 AND status IN {EXECUTED}"
        );
        self.lock()
            .query_row(&sql, params![action_id], |row| row.get(0))
    }

    pub fn audit_entries(&self) -> StoreResult<Vec<AuditRecord>> {
        let sql = format!("SELECT {AUDIT_COLUMNS} FROM action_audit ORDER BY id");
        let conn = self.lock();
        let mut statement = conn.prepare(&sql)?;
        let rows = statement.query_map([], audit_from_row)?;
        rows.collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_735_321_440;

    fn point(ts_epoch: i64, cpu_pct: f64) -> HistoryPoint {
        HistoryPoint {
            ts_epoch,
            cpu_pct,
            ram_pct: 50.0,
            temp_max_c: 45.0,
            disk_max_pct: 60.0,
            net_rx_bps: 1000,
            net_tx_bps: 500,
            containers_up: 8,
            containers_down: 1,
        }
    }

    fn alert(id: &str, resolved_at_epoch: Option<i64>) -> AlertItem {
        AlertItem {
            id: id.to_string(),
            rule_id: "cpu_high".to_string(),
            severity: Severity::Warning,
            state: if resolved_at_epoch.is_some() {
                AlertState::Resolved
            } else {
                AlertState::Firing
            },
            title: "High CPU".to_string(),
            message: "CPU at 90%".to_string(),
            value: 90.0,
            started_at_epoch: NOW - 100,
            snoozed_until_epoch: None,
            resolved_at_epoch,
        }
    }

    fn audit(nonce: &str, status: &str) -> AuditRecord {
        AuditRecord {
            action_id: "a".to_string(),
            target: "t".to_string(),
            source: "api".to_string(),
            nonce: nonce.to_string(),
            status: status.to_string(),
            message: "m".to_string(),
            executed_at_epoch: NOW,
            duration_ms: 3,
        }
    }

    #[test]
    fn file_database_uses_wal() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("test.db");
        let store = Store::open(path.to_str().unwrap()).unwrap();
        assert_eq!(store.journal_mode().unwrap().to_lowercase(), "wal");
        store.insert_sample(&point(NOW, 10.0)).unwrap();
        drop(store);
        let reopened = Store::open(path.to_str().unwrap()).unwrap();
        assert_eq!(reopened.sample_count().unwrap(), 1);
    }

    #[test]
    fn rollup_averages_each_minute_and_is_idempotent() {
        let store = Store::open(":memory:").unwrap();
        // Aligned so both minutes land in the same 5-minute history bucket.
        let base = NOW / 300 * 300;
        store.insert_sample(&point(base, 10.0)).unwrap();
        store.insert_sample(&point(base + 15, 30.0)).unwrap();
        store.insert_sample(&point(base + 60, 50.0)).unwrap();
        store.rollup_1m(base + 60).unwrap();
        store.rollup_1m(base + 60).unwrap();

        let points = store.history(HistoryWindow::Day, base + 90).unwrap();
        // 5-minute buckets for the 24h window.
        assert_eq!(points.len(), 1);
        assert_eq!(points[0].cpu_pct, 35.0);
    }

    #[test]
    fn history_windows_are_bounded() {
        let store = Store::open(":memory:").unwrap();
        for minute in 0..(8 * 24 * 60) {
            let p = point(NOW - minute * 60, 20.0);
            store.insert_rollup(&p).unwrap();
            if minute <= 120 {
                store.insert_sample(&p).unwrap();
            }
        }
        let hour = store.history(HistoryWindow::Hour, NOW).unwrap();
        let day = store.history(HistoryWindow::Day, NOW).unwrap();
        let week = store.history(HistoryWindow::Week, NOW).unwrap();
        assert!((59..=61).contains(&hour.len()), "{}", hour.len());
        assert!((287..=288).contains(&day.len()), "{}", day.len());
        assert_eq!(week.len(), 168);
        assert!(week.windows(2).all(|w| w[0].ts_epoch < w[1].ts_epoch));
    }

    #[test]
    fn prune_applies_retention() {
        let store = Store::open(":memory:").unwrap();
        store.insert_sample(&point(NOW - 7200, 1.0)).unwrap();
        store.insert_sample(&point(NOW - 10, 2.0)).unwrap();
        store.insert_rollup(&point(NOW - 200_000, 1.0)).unwrap();
        store
            .upsert_alert(&alert("alert-1", Some(NOW - 200_000)), "")
            .unwrap();
        store.upsert_alert(&alert("alert-2", None), "").unwrap();

        store.prune(NOW, 3600, 86_400).unwrap();

        assert_eq!(store.sample_count().unwrap(), 1);
        assert!(store.recent_alerts(10).unwrap().is_empty());
        assert_eq!(store.open_alerts().unwrap().len(), 1);
        assert!(store.history(HistoryWindow::Week, NOW).unwrap().is_empty());
    }

    #[test]
    fn alert_events_round_trip() {
        let store = Store::open(":memory:").unwrap();
        store.upsert_alert(&alert("alert-7", None), "cpu").unwrap();
        assert_eq!(store.last_alert_seq().unwrap(), 7);
        assert_eq!(store.open_alerts().unwrap()[0].1, "cpu");

        store
            .upsert_alert(&alert("alert-7", Some(NOW)), "cpu")
            .unwrap();
        assert!(store.open_alerts().unwrap().is_empty());
        assert_eq!(store.recent_alerts(10).unwrap()[0].id, "alert-7");
    }

    #[test]
    fn audit_and_nonce_lookup() {
        let store = Store::open(":memory:").unwrap();
        store
            .insert_audit(&audit("n1", "rejected_cooldown"))
            .unwrap();
        assert!(store.find_by_nonce("n1").unwrap().is_none());
        assert_eq!(store.last_execution_epoch("a").unwrap(), None);

        let row = store.insert_audit(&audit("n1", "started")).unwrap();
        store.finish_audit(row, "succeeded", "done", 9).unwrap();
        let found = store.find_by_nonce("n1").unwrap().unwrap();
        assert_eq!(found.status, "succeeded");
        assert_eq!(found.duration_ms, 9);
        assert_eq!(store.last_execution_epoch("a").unwrap(), Some(NOW));
        assert_eq!(store.audit_entries().unwrap().len(), 2);
    }
}
