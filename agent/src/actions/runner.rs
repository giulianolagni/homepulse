//! Executes configured actions with nonce idempotency, cooldowns and auditing.

use std::collections::{HashMap, HashSet};
use std::fmt;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use tokio::net::UdpSocket;
use tokio::sync::Notify;

use crate::collectors::docker::{is_protected, protected_set, DockerClient};
use crate::config::{ActionConfig, Config, WolTarget};
use crate::models::{ActionKind, ActionResponse, ActionSource, QuickAction};
use crate::storage::{AuditRecord, Store};

const MAX_NONCE_LEN: usize = 128;

/// Parse `XX:XX:XX:XX:XX:XX`.
pub fn parse_mac(text: &str) -> Option<[u8; 6]> {
    let mut mac = [0u8; 6];
    let mut parts = text.split(':');
    for byte in &mut mac {
        let part = parts.next()?;
        if part.len() != 2 || !part.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        *byte = u8::from_str_radix(part, 16).ok()?;
    }
    parts.next().is_none().then_some(mac)
}

/// Six `0xFF` bytes followed by the MAC repeated sixteen times.
pub fn magic_packet(mac: [u8; 6]) -> Vec<u8> {
    let mut packet = vec![0xFF; 6];
    for _ in 0..16 {
        packet.extend_from_slice(&mac);
    }
    packet
}

async fn send_wol(target: &WolTarget) -> Result<(), String> {
    let mac = parse_mac(&target.mac).ok_or_else(|| "invalid MAC address".to_string())?;
    let socket = UdpSocket::bind("0.0.0.0:0")
        .await
        .map_err(|err| format!("cannot open UDP socket: {err}"))?;
    socket
        .set_broadcast(true)
        .map_err(|err| format!("cannot enable broadcast: {err}"))?;
    socket
        .send_to(&magic_packet(mac), (target.broadcast.as_str(), target.port))
        .await
        .map_err(|err| format!("cannot send magic packet: {err}"))?;
    Ok(())
}

/// Where side effects go. `Mock` never touches Docker or the network.
pub enum ActionBackend {
    Mock,
    Live(Option<DockerClient>),
}

#[derive(Debug, PartialEq, Eq)]
pub enum ActionError {
    UnknownAction,
    MissingNonce,
    InvalidNonce,
    NonceConflict,
    Protected(String),
    Cooldown { retry_after_secs: u64 },
    Storage(String),
}

impl fmt::Display for ActionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownAction => f.write_str("unknown action"),
            Self::MissingNonce => f.write_str("X-Action-Nonce header is required"),
            Self::InvalidNonce => {
                f.write_str("X-Action-Nonce must be at most 128 printable ASCII characters")
            }
            Self::NonceConflict => f.write_str("nonce was already used for another action"),
            Self::Protected(name) => write!(
                f,
                "container {name} is protected and cannot be restarted or stopped"
            ),
            Self::Cooldown { retry_after_secs } => {
                write!(f, "action is cooling down, retry in {retry_after_secs}s")
            }
            Self::Storage(err) => write!(f, "audit storage error: {err}"),
        }
    }
}

impl std::error::Error for ActionError {}

impl From<rusqlite::Error> for ActionError {
    fn from(err: rusqlite::Error) -> Self {
        Self::Storage(err.to_string())
    }
}

/// Nonces currently being handled, with the action each belongs to.
type InFlight = Mutex<HashMap<String, (String, usize)>>;

struct NonceGuard<'a> {
    inflight: &'a InFlight,
    nonce: String,
}

impl Drop for NonceGuard<'_> {
    fn drop(&mut self) {
        let mut map = self.inflight.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, users)) = map.get_mut(&self.nonce) {
            *users -= 1;
            if *users == 0 {
                map.remove(&self.nonce);
            }
        }
    }
}

/// The audit context shared by every outcome of one request.
struct Attempt<'a> {
    action_id: &'a str,
    target: &'a str,
    source: ActionSource,
    nonce: &'a str,
    now: i64,
}

pub struct ActionRunner {
    actions: Vec<ActionConfig>,
    wol: Vec<WolTarget>,
    protected: HashSet<String>,
    store: Store,
    backend: ActionBackend,
    refresh: Arc<Notify>,
    /// One lock per action so a slow restart does not block the others.
    locks: HashMap<String, tokio::sync::Mutex<()>>,
    inflight: InFlight,
}

impl ActionRunner {
    pub fn new(
        config: &Config,
        store: Store,
        backend: ActionBackend,
        refresh: Arc<Notify>,
    ) -> Self {
        Self {
            actions: config.actions.clone(),
            wol: config.wol.clone(),
            protected: protected_set(&config.docker.protected_containers),
            store,
            backend,
            refresh,
            locks: config
                .actions
                .iter()
                .map(|a| (a.id.clone(), tokio::sync::Mutex::new(())))
                .collect(),
            inflight: InFlight::default(),
        }
    }

    pub fn quick_actions(&self) -> Vec<QuickAction> {
        self.actions
            .iter()
            .map(|action| QuickAction {
                id: action.id.clone(),
                kind: action.kind,
                label: action.label.clone(),
                target: action.target.clone(),
                cooldown_secs: action.cooldown_secs,
            })
            .collect()
    }

    fn record(
        &self,
        attempt: &Attempt<'_>,
        status: &str,
        message: &str,
    ) -> Result<i64, ActionError> {
        Ok(self.store.insert_audit(&AuditRecord {
            action_id: attempt.action_id.chars().take(64).collect(),
            target: attempt.target.to_string(),
            source: attempt.source.as_str().to_string(),
            nonce: attempt.nonce.chars().take(MAX_NONCE_LEN).collect(),
            status: status.to_string(),
            message: message.to_string(),
            executed_at_epoch: attempt.now,
            duration_ms: 0,
        })?)
    }

    /// Audit a refusal and hand back the error to return.
    fn reject(&self, attempt: &Attempt<'_>, status: &str, error: ActionError) -> ActionError {
        match self.record(attempt, status, &error.to_string()) {
            Ok(_) => error,
            Err(storage) => storage,
        }
    }

    fn reserve(&self, nonce: &str, action_id: &str) -> Option<NonceGuard<'_>> {
        let mut map = self.inflight.lock().unwrap_or_else(PoisonError::into_inner);
        let entry = map
            .entry(nonce.to_string())
            .or_insert_with(|| (action_id.to_string(), 0));
        if entry.0 != action_id {
            return None;
        }
        entry.1 += 1;
        Some(NonceGuard {
            inflight: &self.inflight,
            nonce: nonce.to_string(),
        })
    }

    async fn perform(&self, action: &ActionConfig) -> Result<String, String> {
        let target = action.target.as_str();
        match (action.kind, &self.backend) {
            (ActionKind::RunProbesNow, _) => {
                self.refresh.notify_one();
                Ok("probe refresh triggered".to_string())
            }
            (ActionKind::RestartContainer, ActionBackend::Mock) => {
                Ok(format!("(mock) restarted container {target}"))
            }
            (ActionKind::RestartContainer, ActionBackend::Live(docker)) => match docker {
                Some(docker) => {
                    docker.restart(target).await?;
                    self.refresh.notify_one();
                    Ok(format!("restarted container {target}"))
                }
                None => Err("docker integration is disabled".to_string()),
            },
            (ActionKind::Wol, backend) => {
                let wol = self
                    .wol
                    .iter()
                    .find(|w| w.name == target)
                    .ok_or_else(|| format!("unknown Wake-on-LAN target {target}"))?;
                if matches!(backend, ActionBackend::Mock) {
                    Ok(format!("(mock) sent magic packet to {target}"))
                } else {
                    send_wol(wol).await?;
                    Ok(format!("sent magic packet to {target}"))
                }
            }
        }
    }

    /// Run an allowlisted action. Every call is audited. Repeating a nonce
    /// returns the first outcome without executing again.
    ///
    /// Run this on its own task so a disconnecting client cannot cancel it
    /// half way.
    pub async fn execute(
        &self,
        action_id: &str,
        nonce: Option<&str>,
        source: ActionSource,
        now: i64,
    ) -> Result<ActionResponse, ActionError> {
        let nonce = nonce.map(str::trim).unwrap_or_default();
        let found = self.actions.iter().find(|a| a.id == action_id);
        let attempt = Attempt {
            action_id,
            target: found.map_or("", |a| a.target.as_str()),
            source,
            nonce,
            now,
        };
        let Some(action) = found else {
            let error = ActionError::UnknownAction;
            return Err(self.reject(&attempt, "rejected_unknown", error));
        };

        if nonce.is_empty() {
            let error = ActionError::MissingNonce;
            return Err(self.reject(&attempt, "rejected_missing_nonce", error));
        }
        if nonce.len() > MAX_NONCE_LEN || !nonce.chars().all(|c| c.is_ascii_graphic()) {
            let error = ActionError::InvalidNonce;
            return Err(self.reject(&attempt, "rejected_invalid_nonce", error));
        }
        let Some(_reservation) = self.reserve(nonce, &action.id) else {
            let error = ActionError::NonceConflict;
            return Err(self.reject(&attempt, "rejected_nonce_conflict", error));
        };
        let _serial = match self.locks.get(&action.id) {
            Some(lock) => lock.lock().await,
            None => return Err(ActionError::UnknownAction),
        };

        if let Some(previous) = self.store.find_by_nonce(nonce)? {
            if previous.action_id != action.id {
                let error = ActionError::NonceConflict;
                return Err(self.reject(&attempt, "rejected_nonce_conflict", error));
            }
            // A row still `started` means the agent stopped mid-action.
            let interrupted = previous.status == "started";
            let (status, message) = if interrupted {
                (
                    "unknown".to_string(),
                    "previous attempt was interrupted; not executed again".to_string(),
                )
            } else {
                (previous.status, previous.message)
            };
            self.record(&attempt, "replayed", &message)?;
            return Ok(ActionResponse {
                ok: status == "succeeded",
                action_id: action.id.clone(),
                nonce: nonce.to_string(),
                status,
                message,
                duration_ms: previous.duration_ms,
            });
        }

        if action.kind == ActionKind::RestartContainer
            && is_protected(&self.protected, &action.target)
        {
            let error = ActionError::Protected(action.target.clone());
            return Err(self.reject(&attempt, "rejected_protected", error));
        }

        if let Some(last) = self.store.last_execution_epoch(&action.id)? {
            let cooldown = i64::try_from(action.cooldown_secs).unwrap_or(i64::MAX);
            let since = now.saturating_sub(last);
            if (0..cooldown).contains(&since) {
                let error = ActionError::Cooldown {
                    retry_after_secs: u64::try_from(cooldown - since).unwrap_or(0),
                };
                return Err(self.reject(&attempt, "rejected_cooldown", error));
            }
        }

        // Recorded before dispatch: if this fails, nothing runs.
        let row = self.record(&attempt, "started", "")?;
        let started = Instant::now();
        let (status, message) = match self.perform(action).await {
            Ok(message) => ("succeeded", message),
            Err(message) => ("failed", message),
        };
        let duration_ms = u64::try_from(started.elapsed().as_millis()).unwrap_or(u64::MAX);
        if let Err(err) = self.store.finish_audit(row, status, &message, duration_ms) {
            tracing::error!(error = %err, "cannot finalise action audit");
        }
        tracing::info!(action = %action.id, status, source = source.as_str(), "action executed");

        Ok(ActionResponse {
            ok: status == "succeeded",
            action_id: action.id.clone(),
            nonce: nonce.to_string(),
            status: status.to_string(),
            message,
            duration_ms,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: i64 = 1_735_321_440;

    fn runner_with(config: &Config, backend: ActionBackend) -> ActionRunner {
        let store = Store::open(":memory:").unwrap();
        ActionRunner::new(config, store, backend, Arc::new(Notify::new()))
    }

    fn runner() -> ActionRunner {
        runner_with(&Config::mock_default(), ActionBackend::Mock)
    }

    async fn run(
        runner: &ActionRunner,
        id: &str,
        nonce: &str,
        now: i64,
    ) -> Result<ActionResponse, ActionError> {
        runner
            .execute(id, Some(nonce), ActionSource::Web, now)
            .await
    }

    #[test]
    fn mac_parsing_and_magic_packet() {
        let mac = parse_mac("AA:bb:0C:00:11:ff").unwrap();
        assert_eq!(mac, [0xAA, 0xBB, 0x0C, 0x00, 0x11, 0xFF]);
        for bad in [
            "",
            "AA:BB:CC:DD:EE",
            "AA:BB:CC:DD:EE:FF:00",
            "AA-BB-CC-DD-EE-FF",
            "GG:BB:CC:DD:EE:FF",
            "+1:BB:CC:DD:EE:FF",
        ] {
            assert!(parse_mac(bad).is_none(), "{bad}");
        }
        let packet = magic_packet(mac);
        assert_eq!(packet.len(), 102);
        assert!(packet[..6].iter().all(|&b| b == 0xFF));
        assert_eq!(&packet[96..], &mac);
    }

    #[tokio::test]
    async fn only_allowlisted_actions_run() {
        let runner = runner();
        let result = run(&runner, "rm_rf", "n1", NOW).await;
        assert_eq!(result, Err(ActionError::UnknownAction));
        assert_eq!(
            runner.store.audit_entries().unwrap()[0].status,
            "rejected_unknown"
        );
    }

    #[tokio::test]
    async fn nonce_is_required() {
        let runner = runner();
        let missing = runner
            .execute("restart_media", None, ActionSource::Api, NOW)
            .await;
        assert_eq!(missing, Err(ActionError::MissingNonce));
        let blank = run(&runner, "restart_media", "   ", NOW).await;
        assert_eq!(blank, Err(ActionError::MissingNonce));
    }

    #[tokio::test]
    async fn repeated_nonce_does_not_execute_again() {
        let runner = runner();
        let first = run(&runner, "restart_media", "n1", NOW).await.unwrap();
        let second = run(&runner, "restart_media", "n1", NOW + 1).await.unwrap();
        assert_eq!(first, second);
        let statuses: Vec<String> = runner
            .store
            .audit_entries()
            .unwrap()
            .into_iter()
            .map(|r| r.status)
            .collect();
        assert_eq!(statuses, ["succeeded", "replayed"]);

        let other = run(&runner, "wol_desktop", "n1", NOW + 2).await;
        assert_eq!(other, Err(ActionError::NonceConflict));
    }

    #[tokio::test]
    async fn cooldown_rejects_and_is_not_cached() {
        let runner = runner();
        run(&runner, "restart_media", "n1", NOW).await.unwrap();
        let early = run(&runner, "restart_media", "n2", NOW + 10).await;
        assert_eq!(
            early,
            Err(ActionError::Cooldown {
                retry_after_secs: 50
            })
        );
        // The rejected nonce may be retried once the cooldown is over.
        let later = run(&runner, "restart_media", "n2", NOW + 60).await;
        assert!(later.unwrap().ok);
    }

    #[tokio::test]
    async fn protected_containers_are_blocked() {
        let mut config = Config::mock_default();
        config.actions[0].target = "Caddy".to_string();
        let runner = runner_with(&config, ActionBackend::Mock);
        let result = run(&runner, "restart_media", "n1", NOW).await;
        assert_eq!(result, Err(ActionError::Protected("Caddy".to_string())));
        assert_eq!(
            runner.store.audit_entries().unwrap()[0].status,
            "rejected_protected"
        );
    }

    #[tokio::test]
    async fn backend_failure_is_reported_and_cached() {
        let runner = runner_with(&Config::mock_default(), ActionBackend::Live(None));
        let first = run(&runner, "restart_media", "n1", NOW).await.unwrap();
        assert!(!first.ok);
        assert_eq!(first.status, "failed");
        let again = run(&runner, "restart_media", "n1", NOW + 1).await.unwrap();
        assert_eq!(first, again);
    }
}
