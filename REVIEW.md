# Review guide

- Severe here means: a way to run commands or control containers outside the action allowlist, a token leaked (logs, API, watch), the agent or a proxy reachable beyond loopback/tailnet, lost SQLite history, or alerts that silently stop firing.
- Cite file and line for every finding, with the input or state that triggers it. If you cannot show that, leave it out.
- When a bug follows a pattern, search for the same pattern elsewhere and report it once with all locations.
- Look hardest at `agent/src/actions/`, `agent/src/api/`, `agent/src/collectors/docker.rs`, `agent/src/config.rs`, `agent/src/storage/`, `deploy/`, `SecureSettingsStore.kt` and the `wear/` sync code.
- Skip lockfiles, the Gradle wrapper, build outputs, and anything CI already checks (fmt, clippy, Android lint).
- Style and naming are a Nit. Report five of those at most.
