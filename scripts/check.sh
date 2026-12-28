#!/usr/bin/env bash
# Fast checks: Rust agent and Compose invariants. Runs every check, then lists
# the failures. Left to CI because they are slow or need extra tooling:
#   - Android tests, lint and APKs (android-check)
#   - Docker image build (docker-build)
#   - the agent on Windows (rust-check (windows-latest))
set -uo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/.." || exit 1

failures=()

run() {
  local name="$1"
  shift
  echo "== $name"
  "$@" || failures+=("$name")
}

in_agent() { (cd agent && "$@"); }

# The agent must never get docker.sock (root on the host), and ports must be
# published on loopback only. The socket proxies do mount the socket.
compose_invariants() {
  awk '
    { sub(/\r$/, "") }
    /^[[:space:]]*#/ { next }
    /^  [A-Za-z0-9_-]+:/ { service = $1; ports = 0 }
    /^    [A-Za-z_]+:/ { ports = ($1 == "ports:"); if (ports) seen++ }
    service == "homepulse-agent:" && /docker\.sock/ {
      print FILENAME ":" FNR ": docker.sock mounted in homepulse-agent"; bad = 1
    }
    ports && !/^    ports:[[:space:]]*(#.*)?$/ && NF && !/^      - "127\.0\.0\.1:/ {
      print FILENAME ":" FNR ": port not published as \"127.0.0.1:...\""; bad = 1
    }
    END {
      if (!seen) { print "no ports section found: update this check"; bad = 1 }
      exit bad
    }
  ' deploy/docker/docker-compose.yml
}

run "compose invariants" compose_invariants
run "cargo fmt" in_agent cargo fmt --check
run "cargo clippy" in_agent cargo clippy --all-targets --locked -- -D warnings
run "cargo test" in_agent cargo test --locked

echo
if [ "${#failures[@]}" -gt 0 ]; then
  echo "FAILED:"
  printf '  - %s\n' "${failures[@]}"
  exit 1
fi
echo "All checks passed"
