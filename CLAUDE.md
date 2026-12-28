# HomePulse

Homelab monitor: Rust agent with embedded web UI (`agent/`), Android and Wear OS apps (`android/`).

## Commands

- Checks before finishing: `bash scripts/check.sh` (Rust agent and Compose invariants; on Windows, run it from Git Bash).
- Single agent checks, from `agent/`: `cargo fmt --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked`.
- Run without a server, config or real side effects: `cd agent && cargo run -- --mock`, then http://127.0.0.1:7373. The mock tokens are in the README.
- Android, from `android/` (JDK 17, SDK 35): `./gradlew testDebugUnitTest lintDebug` (Windows: `.\gradlew.bat testDebugUnitTest lintDebug`). `check.sh` does not cover it. If you could not run it, say so in the PR, so a green `check.sh` is not taken as proof that Android works.

## Invariants

- The agent reaches Docker only through the socket proxies, never `docker.sock`: the socket is equivalent to root on the server. The write proxy can also create containers, so treat changes to `DockerClient::restart` as security changes.
- Collectors run fixed programs through `run_command`, never a shell, so config values and container names cannot inject commands.
- API tokens stay on the phone. The watch gets a summary and sends requests the phone executes, so a lost watch exposes no credentials.
- Phone and watch keep the same `applicationId` and signing key; otherwise the Data Layer silently stops connecting them.
- Mock data never goes into a database that already has samples, because it would corrupt real history.
- The agent stays on loopback behind `tailscale serve`. `tailscale funnel` would expose it to the internet.

## Git

Commit on feature branches and open a PR. Merging to `main`, releases and deploys are done by hand, because the repo is public and the server is real.
