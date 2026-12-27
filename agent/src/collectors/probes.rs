//! HTTP, TCP, Tailscale and systemd health checks.

use std::time::{Duration, Instant};

use futures_util::future::join_all;
use reqwest::{redirect, Client};
use serde_json::Value;
use tokio::net::TcpStream;

use crate::config::{Config, ProbeConfig, ProbeKind};
use crate::models::{ProbeCheck, ProbesInfo};

use super::run_command;

const COMMAND_TIMEOUT: Duration = Duration::from_secs(5);

fn millis(since: Instant) -> u64 {
    u64::try_from(since.elapsed().as_millis()).unwrap_or(u64::MAX)
}

pub struct ProbeRunner {
    http: Client,
    probes: Vec<ProbeConfig>,
    tailscale: bool,
    units: Vec<String>,
}

/// True when `tailscale status --json` reports a connected node.
pub fn parse_tailscale(json: &[u8]) -> bool {
    let Ok(value) = serde_json::from_slice::<Value>(json) else {
        return false;
    };
    let running = value.get("BackendState").and_then(Value::as_str) == Some("Running");
    let online = value
        .pointer("/Self/Online")
        .and_then(Value::as_bool)
        .unwrap_or(true);
    running && online
}

impl ProbeRunner {
    pub fn new(config: &Config) -> Result<Self, reqwest::Error> {
        let http = Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            probes: config.probes.clone(),
            tailscale: config.collectors.tailscale.enabled,
            units: config.collectors.systemd.units.clone(),
        })
    }

    async fn http_check(&self, url: &str, limit: Duration) -> (bool, String) {
        match self.http.get(url).timeout(limit).send().await {
            Ok(response) => {
                let status = response.status();
                let ok = status.is_success() || status.is_redirection();
                (ok, format!("HTTP {}", status.as_u16()))
            }
            // Keep details generic so URLs with credentials are never echoed.
            Err(err) if err.is_timeout() => (false, "timeout".to_string()),
            Err(_) => (false, "request failed".to_string()),
        }
    }

    async fn tcp_check(address: &str, limit: Duration) -> (bool, String) {
        match tokio::time::timeout(limit, TcpStream::connect(address)).await {
            Ok(Ok(_)) => (true, "connected".to_string()),
            Ok(Err(err)) => (false, err.kind().to_string()),
            Err(_) => (false, "timeout".to_string()),
        }
    }

    async fn probe(&self, probe: &ProbeConfig) -> ProbeCheck {
        let limit = Duration::from_millis(probe.timeout_ms);
        let started = Instant::now();
        let (ok, detail) = match probe.kind {
            ProbeKind::Http => self.http_check(&probe.target, limit).await,
            ProbeKind::Tcp => Self::tcp_check(&probe.target, limit).await,
        };
        ProbeCheck {
            name: probe.name.clone(),
            kind: probe.kind.as_str().to_string(),
            ok,
            latency_ms: millis(started),
            detail,
        }
    }

    async fn tailscale_check() -> ProbeCheck {
        let started = Instant::now();
        let args = ["status", "--json"];
        let output = run_command("tailscale", &args, COMMAND_TIMEOUT).await;
        let (ok, detail) = match output {
            Some(output) if parse_tailscale(&output.stdout) => (true, "online"),
            Some(_) => (false, "offline"),
            None => (false, "tailscale CLI unavailable"),
        };
        ProbeCheck {
            name: "Tailscale".to_string(),
            kind: "tailscale".to_string(),
            ok,
            latency_ms: millis(started),
            detail: detail.to_string(),
        }
    }

    /// `None` when systemd cannot be queried, so no false alert is raised.
    async fn unit_check(unit: &str) -> Option<ProbeCheck> {
        if !cfg!(target_os = "linux") {
            return None;
        }
        let started = Instant::now();
        let args = ["is-active", "--", unit];
        let output = run_command("systemctl", &args, COMMAND_TIMEOUT).await?;
        let state = String::from_utf8_lossy(&output.stdout).trim().to_string();
        if state.is_empty() {
            return None;
        }
        Some(ProbeCheck {
            name: unit.to_string(),
            kind: "systemd".to_string(),
            ok: state == "active",
            latency_ms: millis(started),
            detail: state,
        })
    }

    pub async fn run(&self) -> ProbesInfo {
        let network = join_all(self.probes.iter().map(|probe| self.probe(probe)));
        let units = join_all(self.units.iter().map(|unit| Self::unit_check(unit)));
        let tailscale = async {
            if self.tailscale {
                Some(Self::tailscale_check().await)
            } else {
                None
            }
        };
        let (mut checks, units, tailscale) = tokio::join!(network, units, tailscale);
        checks.extend(units.into_iter().flatten());
        let tailscale_online = tailscale.as_ref().is_some_and(|check| check.ok);
        checks.extend(tailscale);
        ProbesInfo {
            tailscale_online,
            checks,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_tailscale_status() {
        assert!(parse_tailscale(
            br#"{"BackendState":"Running","Self":{"Online":true}}"#
        ));
        assert!(!parse_tailscale(br#"{"BackendState":"Stopped"}"#));
        assert!(!parse_tailscale(b""));
    }

    #[tokio::test]
    async fn tcp_probe_reports_success_and_failure() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap().to_string();
        let (ok, _) = ProbeRunner::tcp_check(&address, Duration::from_secs(2)).await;
        assert!(ok);
        drop(listener);
        let (ok, _) = ProbeRunner::tcp_check(&address, Duration::from_secs(5)).await;
        assert!(!ok);
    }
}
