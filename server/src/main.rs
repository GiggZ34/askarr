//! `askarr` binary: the server and its administration commands
//! (docs/conception/08-exploitation.md, section 3).

use std::{process::ExitCode, sync::Arc};

use askarr::{
    agent::{
        claude::ClaudeBackend, codex::CodexBackend, fake::FakeBackend, identity::AgentUser,
        openrouter::OpenRouterBackend,
    },
    app::{self, AppState},
    auth::Auth,
    config::Config,
    connectors::tmdb,
    devfakes, http, store,
};
use clap::{Parser, Subcommand};
use tracing_subscriber::EnvFilter;

#[derive(Parser)]
#[command(name = "askarr", version, about = "Askarr server")]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Runs the server (the default).
    Serve {
        /// Development server: fake services, fixed pairing code, data in ./.askarr-dev.
        #[arg(long)]
        dev: bool,
        /// With --dev: answers come from the real Claude program instead of the fake
        /// provider. Each message then draws on the plan or the key of its owner.
        #[arg(long, requires = "dev")]
        real_provider: bool,
    },
    /// Creates a pairing code for a new device.
    Pair,
    /// Lists or revokes paired devices.
    Devices {
        #[command(subcommand)]
        action: DevicesCommand,
    },
    /// Prints the OpenAPI description of the API.
    Openapi,
    /// Exits with success if the local server answers `/api/v1/health` (container probe).
    #[command(hide = true)]
    Healthcheck,
}

#[derive(Subcommand)]
enum DevicesCommand {
    /// Lists paired devices.
    List,
    /// Revokes one device, or all of them with --all.
    Revoke {
        #[arg(required_unless_present = "all")]
        id: Option<String>,
        #[arg(long, conflicts_with = "id")]
        all: bool,
    },
}

/// The user the agent programs run as, in the image: `agent`.
const AGENT_USER_VARIABLE: &str = "ASKARR_AGENT_USER";

fn main() -> ExitCode {
    // Both before the first thread: every thread inherits them.
    keep_new_files_private();
    let agent_user = AgentUser::prepare(std::env::var(AGENT_USER_VARIABLE).ok().as_deref());
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("askarr: cannot start: {error}");
            return ExitCode::FAILURE;
        }
    };
    runtime.block_on(run(agent_user))
}

/// What the server creates is for its own user: the database and its backups must not
/// be readable by the user the agent programs run as.
fn keep_new_files_private() {
    #[cfg(unix)]
    rustix::process::umask(rustix::fs::Mode::from_bits_truncate(0o077));
}

async fn run(agent_user: AgentUser) -> ExitCode {
    let cli = Cli::parse();
    let result = match cli.command.unwrap_or(Command::Serve {
        dev: false,
        real_provider: false,
    }) {
        Command::Serve { dev, real_provider } => serve(dev, real_provider, agent_user).await,
        Command::Pair => pair().await,
        Command::Devices { action } => devices(action).await,
        Command::Openapi => {
            print!("{}", http::openapi::openapi_json());
            Ok(())
        }
        Command::Healthcheck => healthcheck().await,
    };
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("askarr: {message}");
            ExitCode::FAILURE
        }
    }
}

fn load_config(dev: bool) -> Result<Config, String> {
    let mut config = if dev {
        // Keep development data out of /data unless asked otherwise.
        Config::from_lookup(|name| {
            std::env::var(name)
                .ok()
                .or_else(|| (name == "ASKARR_DATA_DIR").then(|| "./.askarr-dev".to_owned()))
        })
    } else {
        Config::from_env()
    }
    .map_err(|e| e.to_string())?;
    config.dev = dev;
    Ok(config)
}

fn init_logs(level: &str, json: bool) {
    let filter = EnvFilter::try_new(format!("{level},sqlx=warn,hyper=warn"))
        .unwrap_or_else(|_| EnvFilter::new("info"));
    let builder = tracing_subscriber::fmt()
        .with_env_filter(filter)
        .with_target(true);
    if json {
        builder.json().flatten_event(true).init();
    } else {
        builder.init();
    }
}

async fn serve(dev: bool, real_provider: bool, agent_user: AgentUser) -> Result<(), String> {
    let config = load_config(dev)?;
    // Development logs are read by a person; production logs by a machine.
    init_logs(&config.log_level, !dev);
    let agent_user = agent_user.open_data_dir(&config.data_dir);
    match agent_user.problem() {
        Some(problem) => tracing::warn!(
            problem,
            "the agent programs run as the server's own user: they could read its data"
        ),
        None if agent_user.is_separate() => tracing::info!("the agent programs run as a second user"),
        None => {}
    }

    let fakes = if dev {
        Some(
            devfakes::start_for_development()
                .await
                .map_err(|e| format!("fake services: {e}"))?,
        )
    } else {
        None
    };
    let tmdb_base_url = fakes
        .as_ref()
        .map_or_else(|| tmdb::DEFAULT_BASE_URL.to_owned(), |f| f.tmdb_base_url.clone());
    let listen = config.listen_addr();
    let letterboxd_base_url = fakes.as_ref().map_or_else(
        || askarr::letterboxd::DEFAULT_BASE_URL.to_owned(),
        |f| f.letterboxd_base_url.clone(),
    );
    let state = AppState::build_with(config, tmdb_base_url, letterboxd_base_url)
        .await
        .map_err(|e| e.to_string())?;
    if !dev || real_provider {
        state.agent.set_isolated(agent_user.is_separate());
        state.agent.register(Arc::new(
            ClaudeBackend::new(
                state.settings.clone(),
                state.config.claude_bin.clone(),
                &state.config.data_dir,
            )
            .run_as(agent_user.clone()),
        ));
        state.agent.register(Arc::new(
            CodexBackend::new(
                state.settings.clone(),
                state.config.codex_bin.clone(),
                &state.config.data_dir,
            )
            .run_as(agent_user),
        ));
    }
    // OpenRouter is spoken to directly: no program, so nothing to run as another user.
    // The development server talks to a fake one, unless the real providers are asked for.
    let openrouter_url = match &fakes {
        Some(fakes) if !real_provider => fakes.openrouter_url.clone(),
        _ => state.config.openrouter_base_url.clone(),
    };
    state.agent.register(Arc::new(OpenRouterBackend::new(
        state.settings.clone(),
        askarr::connectors::http_client().map_err(|e| e.to_string())?,
        &openrouter_url,
        state.tools.clone(),
    )));
    if let Some(fakes) = &fakes {
        devfakes::configure(&state.settings, fakes)
            .await
            .map_err(|e| e.to_string())?;
        devfakes::connect_dispatcharr(&state.settings, fakes)
            .await
            .map_err(|e| e.to_string())?;
        if !real_provider {
            // The fake provider answers without a model: it searches for the message and
            // proposes what it finds.
            state.agent.register(Arc::new(FakeBackend::for_development(
                state.tools.clone(),
                state.settings.clone(),
            )));
            state
                .agent
                .register(Arc::new(FakeBackend::for_development_as_openai(
                    state.tools.clone(),
                    state.settings.clone(),
                )));
        }
        tracing::warn!(
            "development mode: fake services, {} model provider, pairing code {}",
            if real_provider { "real" } else { "fake" },
            askarr::auth::DEV_PAIRING_CODE
        );
        // Its port changes at every start, and the app asks for the address to sign in.
        tracing::info!(
            url = %fakes.jellyfin_url,
            user = devfakes::JELLYFIN_USER,
            password = devfakes::JELLYFIN_PASSWORD,
            "fake Jellyfin, to try the sign-in from the app"
        );
        if !real_provider {
            tracing::info!(
                code = devfakes::openrouter::SIGN_IN_CODE,
                "fake OpenRouter: this code ends its sign-in from the app"
            );
        }
    }
    state.announce_pairing_code().await.map_err(|e| e.to_string())?;

    let listener = tokio::net::TcpListener::bind(listen)
        .await
        .map_err(|e| format!("cannot listen on {listen}: {e}"))?;
    tracing::info!(
        address = %listen,
        version = http::SERVER_VERSION,
        database = ?state.db_kind,
        "Askarr is listening"
    );
    app::serve(state, listener).await.map_err(|e| e.to_string())
}

async fn open_auth() -> Result<(Config, Auth), String> {
    let config = load_config(false)?;
    init_logs("warn", false);
    let db = store::connect(&config.database_url)
        .await
        .map_err(|e| format!("database: {e}"))?;
    Ok((config, Auth::new(db, false)))
}

async fn pair() -> Result<(), String> {
    let (config, auth) = open_auth().await?;
    let code = auth.create_code("cli").await.map_err(|e| e.to_string())?;
    println!("Pairing code: {}", code.code);
    println!("Valid until {} (UTC), once.", code.expires_at.format("%H:%M"));
    match config.public_url {
        Some(url) => {
            let link = http::pairing_link(&url, &code.code);
            match qrcode::QrCode::new(link.as_bytes()) {
                Ok(qr) => {
                    let image = qr
                        .render::<qrcode::render::unicode::Dense1x2>()
                        .quiet_zone(true)
                        .build();
                    println!("\nScan with the Askarr app:\n{image}");
                }
                Err(_) => println!("Link: {link}"),
            }
        }
        None => println!(
            "Set ASKARR_PUBLIC_URL to also get a QR code; otherwise enter the server address in the app."
        ),
    }
    Ok(())
}

async fn devices(action: DevicesCommand) -> Result<(), String> {
    let (_, auth) = open_auth().await?;
    match action {
        DevicesCommand::List => {
            let devices = auth.list_devices(None).await.map_err(|e| e.to_string())?;
            if devices.is_empty() {
                println!("No paired device.");
            }
            for d in devices {
                println!(
                    "{}  {:<8} {:<30} last seen {}",
                    d.id,
                    d.platform,
                    d.name,
                    d.last_seen_at.format("%Y-%m-%d %H:%M")
                );
            }
        }
        DevicesCommand::Revoke { all: true, .. } => {
            let count = auth.revoke_all().await.map_err(|e| e.to_string())?;
            println!("{count} device(s) revoked. Run `askarr pair` to pair a phone again.");
        }
        DevicesCommand::Revoke { id: Some(id), .. } => {
            auth.revoke_device(&id, None).await.map_err(|e| e.to_string())?;
            println!("Device {id} revoked.");
        }
        DevicesCommand::Revoke { id: None, all: false } => {
            return Err("give a device id, or --all".into());
        }
    }
    Ok(())
}

async fn healthcheck() -> Result<(), String> {
    let config = Config::from_env().map_err(|e| e.to_string())?;
    let url = format!("http://127.0.0.1:{}/api/v1/health", config.port);
    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(3))
        .build()
        .map_err(|e| e.to_string())?;
    let response = client.get(&url).send().await.map_err(|e| e.to_string())?;
    if response.status().is_success() {
        Ok(())
    } else {
        Err(format!("health check returned {}", response.status()))
    }
}
