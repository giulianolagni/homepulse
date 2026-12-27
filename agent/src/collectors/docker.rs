//! Docker Engine API client for use behind `docker-socket-proxy`.
//!
//! Reads and restarts go to separate proxy URLs. The agent never talks to the
//! Docker socket directly.

use std::collections::HashSet;
use std::time::Duration;

use reqwest::{redirect, Client, StatusCode};
use serde::Deserialize;

use crate::config::{valid_container_name, DockerConfig};
use crate::models::{ContainerInfo, DockerInfo};

const READ_TIMEOUT: Duration = Duration::from_secs(5);
/// Restarting waits for the container to stop first.
const RESTART_TIMEOUT: Duration = Duration::from_secs(60);

/// Lower-cased set of protected names.
pub fn protected_set(names: &[String]) -> HashSet<String> {
    names.iter().map(|n| n.to_ascii_lowercase()).collect()
}

pub fn is_protected(protected: &HashSet<String>, name: &str) -> bool {
    protected.contains(&name.trim_start_matches('/').to_ascii_lowercase())
}

#[derive(Debug, Default, Deserialize)]
#[serde(default, rename_all = "PascalCase")]
struct RawContainer {
    names: Vec<String>,
    state: String,
    status: String,
}

/// Convert the `/containers/json` response.
pub fn parse_containers(
    body: &[u8],
    protected: &HashSet<String>,
) -> Result<DockerInfo, serde_json::Error> {
    let raw: Vec<RawContainer> = serde_json::from_slice(body)?;
    let mut containers: Vec<ContainerInfo> = raw
        .into_iter()
        .filter_map(|container| {
            // Linked aliases look like `/other/alias`; prefer the plain name.
            let names = container.names.iter().map(|n| n.trim_start_matches('/'));
            let name = names
                .clone()
                .find(|n| !n.contains('/'))
                .or_else(|| names.clone().next())?
                .to_string();
            Some(ContainerInfo {
                protected: is_protected(protected, &name),
                name,
                state: container.state,
                status: container.status,
            })
        })
        .collect();
    containers.sort_by(|a, b| a.name.cmp(&b.name));
    let running = containers.iter().filter(|c| c.state == "running").count();
    Ok(DockerInfo {
        available: true,
        running: u32::try_from(running).unwrap_or(u32::MAX),
        stopped: u32::try_from(containers.len() - running).unwrap_or(u32::MAX),
        containers,
    })
}

#[derive(Debug, Clone)]
pub struct DockerClient {
    http: Client,
    read_url: String,
    action_url: String,
}

impl DockerClient {
    pub fn new(config: &DockerConfig) -> Result<Self, reqwest::Error> {
        let http = Client::builder()
            .no_proxy()
            .redirect(redirect::Policy::none())
            .build()?;
        Ok(Self {
            http,
            read_url: config.read_url.trim_end_matches('/').to_string(),
            action_url: config.action_url.trim_end_matches('/').to_string(),
        })
    }

    async fn fetch(&self) -> Result<Vec<u8>, reqwest::Error> {
        let url = format!("{}/containers/json?all=1", self.read_url);
        let response = self.http.get(url).timeout(READ_TIMEOUT).send().await?;
        Ok(response.error_for_status()?.bytes().await?.to_vec())
    }

    /// List all containers; `available: false` if the proxy is unreachable.
    pub async fn list(&self, protected: &HashSet<String>) -> DockerInfo {
        let body = match self.fetch().await {
            Ok(body) => body,
            Err(err) => {
                tracing::debug!(error = %err, "docker read proxy unavailable");
                return DockerInfo::default();
            }
        };
        parse_containers(&body, protected).unwrap_or_else(|err| {
            tracing::warn!(error = %err, "unexpected docker response");
            DockerInfo::default()
        })
    }

    pub async fn restart(&self, name: &str) -> Result<(), String> {
        // The name becomes part of the URL path, so re-check it here.
        if !valid_container_name(name) {
            return Err("invalid container name".to_string());
        }
        let url = format!("{}/containers/{name}/restart", self.action_url);
        let response = self
            .http
            .post(url)
            .timeout(RESTART_TIMEOUT)
            .send()
            .await
            .map_err(|err| {
                if err.is_timeout() {
                    "timed out waiting for the docker action proxy".to_string()
                } else {
                    "docker action proxy unreachable".to_string()
                }
            })?;
        match response.status() {
            status if status.is_success() => Ok(()),
            StatusCode::NOT_FOUND => Err(format!("container {name} not found")),
            status => Err(format!("docker proxy returned HTTP {}", status.as_u16())),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_marks_protected_containers() {
        let body = br#"[
            {"Names":["/web/db","/db"],"State":"exited","Status":"Exited (0)"},
            {"Names":["/Caddy"],"State":"running","Status":"Up 1 hour"}
        ]"#;
        let protected = protected_set(&["caddy".to_string()]);
        let info = parse_containers(body, &protected).unwrap();
        assert!(info.available);
        assert_eq!((info.running, info.stopped), (1, 1));
        assert_eq!(info.containers[0].name, "Caddy");
        assert!(info.containers[0].protected);
        assert_eq!(info.containers[1].name, "db");
        assert!(!info.containers[1].protected);
    }

    #[tokio::test]
    async fn unreachable_proxy_degrades() {
        let config = DockerConfig {
            read_url: "http://127.0.0.1:1".to_string(),
            action_url: "http://127.0.0.1:1".to_string(),
            ..DockerConfig::default()
        };
        let client = DockerClient::new(&config).unwrap();
        assert!(!client.list(&HashSet::new()).await.available);
        assert!(client.restart("jellyfin").await.is_err());
        assert!(client.restart("../x").await.is_err());
    }
}
