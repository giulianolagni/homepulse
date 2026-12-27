# syntax=docker/dockerfile:1
#
# Build from the repository root:
#   docker build -f deploy/docker/Dockerfile -t homepulse-agent:local .

FROM rust:1-bookworm AS builder
WORKDIR /src

# Copy only what the release build needs (never agent/target).
# agent/web/ is embedded into the binary at compile time by rust-embed.
COPY agent/Cargo.toml agent/Cargo.lock ./
COPY agent/src/ ./src/
COPY agent/web/ ./web/

RUN cargo build --release --locked

FROM debian:bookworm-slim

# SMART is optional and needs device access. To use it, add `smartmontools` to
# this list and pass the devices and capabilities to the container.
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/*

# Fixed UID/GID so that host file permissions can be set predictably. The data
# directory is prepared before VOLUME so named volumes inherit its ownership.
RUN groupadd --system --gid 10001 homepulse \
    && useradd --system --uid 10001 --gid homepulse --no-create-home \
        --home-dir /var/lib/homepulse --shell /usr/sbin/nologin homepulse \
    && install -d -o homepulse -g homepulse -m 0750 /var/lib/homepulse

COPY --from=builder /src/target/release/homepulse-agent /usr/local/bin/homepulse-agent

USER homepulse:homepulse
WORKDIR /var/lib/homepulse
VOLUME ["/var/lib/homepulse"]

# Inside a container, set `server.bind = "0.0.0.0:7373"` in the config file,
# otherwise the published port cannot reach the agent.
EXPOSE 7373

# No HEALTHCHECK: this image has no curl or wget. Have your orchestrator or
# monitor request GET /api/v1/health (no token needed).

ENTRYPOINT ["/usr/local/bin/homepulse-agent"]
CMD ["--config", "/etc/homepulse/homepulse.toml"]
