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

## Git & Commits

- Write commit messages, PR titles and descriptions, and documentation in English, using Conventional Commits (`feat:`, `fix:`, `chore:`, `ci:`, `docs:`, `refactor:`, `test:`).
- This applies going forward: never rewrite existing history to translate old commits.
- Never add `Co-Authored-By` trailers or AI tool footers.

## Autonomous Delivery

- Complete tasks end-to-end on a feature branch: run local checks, commit, push, open a PR (`gh pr create`), wait for CI (`gh pr checks --watch`), merge once green (`gh pr merge --merge --delete-branch`), then sync local `main` (`git switch main && git pull origin main`).
- Do not hand the user a list of `!` shell commands for routine git, PR, merge or release steps that `.claude/settings.json` allows. Stop and ask only when CI still fails after fix attempts, a destructive operation is genuinely needed, or an explicit safety rule blocks the action.
- Deploys to the server are still done by hand, because the server is real.
