//! HomePulse agent entry point.

use std::future::IntoFuture;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::Parser;
use rand::rngs::OsRng;
use rand::RngCore;
use tracing_subscriber::EnvFilter;

use homepulse_agent::api::router;
use homepulse_agent::app::{
    build_state, run_collector_loop, run_retention_loop, AppState, BoxError,
};
use homepulse_agent::config::Config;

const DEFAULT_CONFIG: &str = "homepulse.toml";
const SHUTDOWN_GRACE: Duration = Duration::from_secs(5);

#[derive(Parser)]
#[command(name = "homepulse-agent", version, about = "HomePulse homelab agent")]
struct Cli {
    /// Path to the TOML configuration file.
    #[arg(long)]
    config: Option<PathBuf>,
    /// Serve deterministic fake data and simulate actions.
    #[arg(long)]
    mock: bool,
    /// Print new random API tokens in TOML form and exit.
    #[arg(long)]
    gen_token: bool,
}

fn random_token() -> String {
    let mut bytes = [0u8; 32];
    OsRng.fill_bytes(&mut bytes);
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn load_config(cli: &Cli) -> Result<Config, BoxError> {
    if let Some(path) = &cli.config {
        return Ok(Config::load(path, cli.mock)?);
    }
    if cli.mock {
        return Ok(Config::mock_default());
    }
    let fallback = PathBuf::from(DEFAULT_CONFIG);
    if fallback.is_file() {
        return Ok(Config::load(&fallback, false)?);
    }
    Err("no configuration: pass --config <path> or --mock".into())
}

async fn os_signal() {
    let interrupt = async {
        if let Err(err) = tokio::signal::ctrl_c().await {
            tracing::error!(error = %err, "cannot listen for Ctrl+C");
            std::future::pending::<()>().await;
        }
    };
    // `docker stop` and systemd send SIGTERM.
    #[cfg(unix)]
    let terminate = async {
        use tokio::signal::unix::{signal, SignalKind};
        match signal(SignalKind::terminate()) {
            Ok(mut stream) => {
                stream.recv().await;
            }
            Err(err) => {
                tracing::error!(error = %err, "cannot listen for SIGTERM");
                std::future::pending::<()>().await;
            }
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        () = interrupt => {}
        () = terminate => {}
    }
}

async fn serve(state: Arc<AppState>) -> Result<(), BoxError> {
    let address = state.config.bind_addr()?;
    let listener = tokio::net::TcpListener::bind(address).await?;
    tracing::info!(%address, mock = state.mock, "HomePulse agent listening");

    let collector = tokio::spawn(run_collector_loop(Arc::clone(&state)));
    let retention = tokio::spawn(run_retention_loop(Arc::clone(&state)));
    let signals = Arc::clone(&state);
    tokio::spawn(async move {
        os_signal().await;
        tracing::info!("shutting down");
        signals.trigger_shutdown();
    });

    let server = axum::serve(listener, router(Arc::clone(&state)))
        .with_graceful_shutdown(state.shutdown_requested())
        .into_future();
    let deadline = state.shutdown_requested();
    tokio::select! {
        result = server => result?,
        () = async {
            deadline.await;
            tokio::time::sleep(SHUTDOWN_GRACE).await;
        } => tracing::warn!("open connections did not close in time"),
    }

    collector.abort();
    retention.abort();
    Ok(())
}

async fn run(cli: Cli) -> Result<(), BoxError> {
    let config = load_config(&cli)?;
    if !cli.mock && config.uses_placeholder_tokens() {
        if !config.bind_addr()?.ip().is_loopback() {
            return Err("replace the example tokens (see --gen-token) before \
                        listening on a non-loopback address"
                .into());
        }
        tracing::warn!("using the example tokens; generate real ones with --gen-token");
    }
    let state = build_state(config, cli.mock).await?;
    serve(state).await
}

#[tokio::main]
async fn main() -> ExitCode {
    let cli = Cli::parse();
    if cli.gen_token {
        println!("[auth]");
        println!("read_token = \"{}\"", random_token());
        println!("action_token = \"{}\"", random_token());
        return ExitCode::SUCCESS;
    }

    let filter = EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info"));
    tracing_subscriber::fmt().with_env_filter(filter).init();

    match run(cli).await {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("error: {err}");
            ExitCode::FAILURE
        }
    }
}
