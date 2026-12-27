//! Shared application state and background loops.

use std::error::Error;
use std::future::Future;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, RwLock};
use std::time::{Duration, Instant};

use tokio::sync::{broadcast, watch, Notify};
use tokio::time::MissedTickBehavior;

use crate::actions::{ActionBackend, ActionRunner};
use crate::alerts::{AlertChange, AlertEngine};
use crate::collectors::docker::DockerClient;
use crate::collectors::{Collector, MockCollector, SampleData, SystemCollector};
use crate::config::Config;
use crate::models::{AlertItem, Snapshot, SnoozeDuration, SCHEMA_VERSION};
use crate::snapshot::fit_to_limit;
use crate::storage::Store;

const RETENTION_PERIOD: Duration = Duration::from_secs(600);
const MOCK_HISTORY_MINUTES: u64 = 6 * 60;

pub type BoxError = Box<dyn Error + Send + Sync>;

/// A server-sent event with its JSON already serialized.
#[derive(Debug, Clone)]
pub enum Event {
    Snapshot(Arc<str>),
    Alert(Arc<str>),
}

/// Current Unix time in seconds.
pub fn epoch_now() -> i64 {
    chrono::Utc::now().timestamp()
}

pub struct AppState {
    pub config: Config,
    pub mock: bool,
    pub store: Store,
    pub runner: Arc<ActionRunner>,
    started: Instant,
    engine: Mutex<AlertEngine>,
    latest: RwLock<Snapshot>,
    events: broadcast::Sender<Event>,
    refresh: Arc<Notify>,
    shutdown: watch::Sender<bool>,
    collector: tokio::sync::Mutex<Box<dyn Collector>>,
}

fn seed_mock_history(store: &Store, now: i64) -> Result<(), BoxError> {
    // Never mix invented data into a database that already has samples.
    if store.sample_count()? > 0 {
        return Ok(());
    }
    let current_minute = now / 60 * 60;
    for minutes_ago in (1..=MOCK_HISTORY_MINUTES).rev() {
        let ts_epoch = current_minute - i64::try_from(minutes_ago)? * 60;
        let point = MockCollector::history_point(ts_epoch, minutes_ago);
        store.insert_sample(&point)?;
        store.insert_rollup(&point)?;
    }
    Ok(())
}

fn persist(store: &Store, changes: &[AlertChange]) {
    for change in changes {
        if let Err(err) = store.upsert_alert(&change.item, &change.target) {
            tracing::error!(error = %err, "cannot store alert");
        }
    }
}

/// Open storage, restore alerts and run one collection so the first request
/// already sees complete data.
pub async fn build_state(config: Config, mock: bool) -> Result<Arc<AppState>, BoxError> {
    config.validate(mock)?;
    let store = Store::open(config.db_path(mock))?;
    let now = epoch_now();

    let collector: Box<dyn Collector> = if mock {
        seed_mock_history(&store, now)?;
        Box::new(MockCollector::new(&config))
    } else {
        Box::new(SystemCollector::new(&config)?)
    };
    let backend = if mock {
        ActionBackend::Mock
    } else if config.docker.enabled {
        ActionBackend::Live(Some(DockerClient::new(&config.docker)?))
    } else {
        ActionBackend::Live(None)
    };

    let mut engine = AlertEngine::new(&config);
    let orphans = engine.restore(store.open_alerts()?, store.last_alert_seq()?, now);
    persist(&store, &orphans);

    let refresh = Arc::new(Notify::new());
    let runner = Arc::new(ActionRunner::new(
        &config,
        store.clone(),
        backend,
        Arc::clone(&refresh),
    ));

    let state = Arc::new(AppState {
        mock,
        store,
        runner,
        started: Instant::now(),
        engine: Mutex::new(engine),
        latest: RwLock::new(Snapshot::default()),
        events: broadcast::channel(64).0,
        refresh,
        shutdown: watch::channel(false).0,
        collector: tokio::sync::Mutex::new(collector),
        config,
    });
    state.tick().await;
    Ok(state)
}

impl AppState {
    fn engine(&self) -> MutexGuard<'_, AlertEngine> {
        self.engine.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn uptime_secs(&self) -> u64 {
        self.started.elapsed().as_secs()
    }

    pub fn snapshot(&self) -> Snapshot {
        self.latest
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    pub fn active_alerts(&self) -> Vec<AlertItem> {
        self.engine().active()
    }

    pub fn subscribe(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub fn trigger_shutdown(&self) {
        self.shutdown.send_replace(true);
    }

    /// Resolves once shutdown has been requested.
    pub fn shutdown_requested(&self) -> impl Future<Output = ()> + Send + 'static {
        let mut receiver = self.shutdown.subscribe();
        async move {
            // An error means the state is gone, which is also a shutdown.
            let _ = receiver.wait_for(|stop| *stop).await;
        }
    }

    /// Collect once, then update alerts, history and subscribers.
    pub async fn tick(&self) {
        let mut collector = self.collector.lock().await;
        let sample = collector.collect().await;
        self.apply(sample, epoch_now());
    }

    fn apply(&self, sample: SampleData, now: i64) {
        // Held while publishing so a concurrent snooze cannot be overwritten.
        let mut engine = self.engine();
        let changes = engine.evaluate(&sample, now);
        persist(&self.store, &changes);

        let stored = self
            .store
            .insert_sample(&sample.history_point(now))
            .and_then(|()| self.store.rollup_1m(now));
        if let Err(err) = stored {
            tracing::error!(error = %err, "cannot store sample");
        }

        let mut snapshot = Snapshot {
            schema_version: SCHEMA_VERSION,
            host_name: self.config.server.host_name.clone(),
            mock_mode: self.mock,
            overall_severity: engine.overall_severity(),
            updated_at_epoch: now,
            host: sample.host,
            thermal: sample.thermal,
            storage: sample.storage,
            docker: sample.docker,
            probes: sample.probes,
            active_alerts: engine.active(),
            quick_actions: self.runner.quick_actions(),
        };
        fit_to_limit(&mut snapshot);
        self.publish(snapshot, &changes);
    }

    fn publish(&self, snapshot: Snapshot, changes: &[AlertChange]) {
        let json = serde_json::to_string(&snapshot);
        *self.latest.write().unwrap_or_else(PoisonError::into_inner) = snapshot;
        // Sending fails only when nobody is subscribed.
        if let Ok(json) = json {
            let _ = self.events.send(Event::Snapshot(json.into()));
        }
        for change in changes {
            if let Ok(json) = serde_json::to_string(&change.item) {
                let _ = self.events.send(Event::Alert(json.into()));
            }
        }
    }

    /// Snooze an active alert and return when it ends.
    pub fn snooze(&self, id: &str, duration: SnoozeDuration, now: i64) -> Option<i64> {
        let mut engine = self.engine();
        let change = engine.snooze(id, duration, now)?;
        let until = change.item.snoozed_until_epoch?;
        let changes = [change];
        persist(&self.store, &changes);

        let mut snapshot = self.snapshot();
        snapshot.overall_severity = engine.overall_severity();
        snapshot.active_alerts = engine.active();
        fit_to_limit(&mut snapshot);
        self.publish(snapshot, &changes);
        Some(until)
    }

    fn prune(&self) {
        let storage = &self.config.storage;
        let raw = i64::try_from(storage.raw_retention_hours).unwrap_or(48) * 3600;
        let rollup = i64::try_from(storage.rollup_retention_days).unwrap_or(30) * 86_400;
        if let Err(err) = self.store.prune(epoch_now(), raw, rollup) {
            tracing::error!(error = %err, "retention pruning failed");
        }
    }
}

/// Collect on the configured interval, or immediately when asked.
pub async fn run_collector_loop(state: Arc<AppState>) {
    let period = Duration::from_secs(state.config.server.interval_secs.max(1));
    let mut interval = tokio::time::interval_at(tokio::time::Instant::now() + period, period);
    interval.set_missed_tick_behavior(MissedTickBehavior::Delay);
    let stop = state.shutdown_requested();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => break,
            _ = interval.tick() => {}
            () = state.refresh.notified() => {}
        }
        state.tick().await;
    }
}

/// Apply retention at startup and then periodically.
pub async fn run_retention_loop(state: Arc<AppState>) {
    let mut interval = tokio::time::interval(RETENTION_PERIOD);
    let stop = state.shutdown_requested();
    tokio::pin!(stop);
    loop {
        tokio::select! {
            () = &mut stop => break,
            _ = interval.tick() => state.prune(),
        }
    }
}
