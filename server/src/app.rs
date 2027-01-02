//! Application state and start-up: database, master key, server identity, services.

use std::{net::SocketAddr, ops::Deref, sync::Arc, time::Duration};

use chrono::{DateTime, Utc};
use sea_orm::{ActiveModelTrait, EntityTrait, Set};
use thiserror::Error;
use tokio::{net::TcpListener, sync::Mutex};

use crate::{
    additions::{AddFlow, Additions},
    agent::{Agent, Expiring},
    auth::Auth,
    catalog::Catalog,
    config::{Config, RagConfig},
    connections::{Connections, ServicesStatus},
    connectors,
    connectors::embeddings::Embedder,
    fiches::Fiches,
    http,
    jellyfin_import::JellyfinImport,
    library::Library,
    preferences::PreferencesStore,
    profiles::Profiles,
    proposals::Proposals,
    reviews_index::ReviewsIndex,
    secrets::{CryptoError, MasterKey},
    settings::{JellyfinSettings, SettingsStore},
    sources::Sources,
    store::{self, DatabaseKind, Db, entities::server_identity},
    streaming::Streaming,
    tools::{self, ToolBox},
    watchlist::Watchlist,
};

/// Service checks shown on the status screen are reused for this long.
const STATUS_TTL: Duration = Duration::from_secs(60);
const DAILY: Duration = Duration::from_secs(24 * 60 * 60);
/// How often the server looks whether an import of the watch history is due.
const IMPORT_CHECK: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Error)]
pub enum StartError {
    #[error("database: {0}")]
    Database(#[from] sea_orm::DbErr),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    #[error("data directory: {0}")]
    Io(#[from] std::io::Error),
    #[error("HTTP client: {0}")]
    Http(#[from] reqwest::Error),
    #[error("server key: {0}")]
    ServerKey(#[from] crate::server_key::ServerKeyError),
}

pub struct AppInner {
    pub config: Config,
    pub db: Db,
    pub db_kind: DatabaseKind,
    pub auth: Auth,
    pub settings: SettingsStore,
    pub connections: Connections,
    pub catalog: Catalog,
    pub sources: Sources,
    pub library: Arc<Library>,
    pub additions: Additions,
    pub proposals: Proposals,
    pub fiches: Fiches,
    pub profiles: Profiles,
    /// The Letterboxd accounts each profile follows, and their reviews.
    pub letterboxd: crate::letterboxd::Letterboxd,
    pub preferences: PreferencesStore,
    pub streaming: Streaming,
    /// The titles offered as video on demand, through Dispatcharr.
    pub vod: crate::vod::Vod,
    pub watchlist: Watchlist,
    pub jellyfin_import: Arc<JellyfinImport>,
    /// The search in reviews, when the option is enabled on the server.
    pub reviews: Option<Arc<ReviewsIndex>>,
    pub tools: Arc<ToolBox>,
    pub agent: Arc<Agent>,
    pub server_id: String,
    /// Proves the server is the one a phone was paired with.
    pub server_key: Arc<crate::server_key::ServerKey>,
    pub started_at: DateTime<Utc>,
    status_cache: Mutex<Expiring<ServicesStatus>>,
}

impl AppInner {
    /// What an addition goes through.
    pub fn add_flow(&self) -> AddFlow<'_> {
        AddFlow {
            sources: &self.sources,
            library: &self.library,
            additions: &self.additions,
            catalog: &self.catalog,
            proposals: &self.proposals,
        }
    }
}

#[derive(Clone)]
pub struct AppState(Arc<AppInner>);

impl Deref for AppState {
    type Target = AppInner;

    fn deref(&self) -> &AppInner {
        &self.0
    }
}

impl AppState {
    /// Opens the database (applying migrations), loads the master key and prepares the
    /// services. `tmdb_base_url` is TMDB's address, or a fake one in development.
    pub async fn build(config: Config, tmdb_base_url: String) -> Result<Self, StartError> {
        Self::build_with(
            config,
            tmdb_base_url,
            crate::letterboxd::DEFAULT_BASE_URL.to_owned(),
        )
        .await
    }

    /// As `build`, with Letterboxd at another address: a fake one in development.
    pub async fn build_with(
        config: Config,
        tmdb_base_url: String,
        letterboxd_base_url: String,
    ) -> Result<Self, StartError> {
        std::fs::create_dir_all(&config.data_dir)?;
        let db_kind = DatabaseKind::from_url(&config.database_url)
            .ok_or_else(|| sea_orm::DbErr::Custom("unsupported database URL".into()))?;
        let db = store::connect(&config.database_url).await?;
        let key = MasterKey::load_or_create(config.secret_key.as_deref(), &config.data_dir)?;
        let server_id = load_or_create_server_id(&db).await?;
        let settings = SettingsStore::new(db.clone(), key);
        let server_key = Arc::new(crate::server_key::ServerKey::load_or_create(&settings).await?);
        let http = connectors::http_client()?;
        let connections = Connections::new(
            settings.clone(),
            http.clone(),
            tmdb_base_url.clone(),
            server_id.clone(),
        );
        let catalog = Catalog::new(db.clone(), settings.clone(), http.clone(), tmdb_base_url);
        let fiches = Fiches::new(db.clone(), catalog.clone());
        let import_http = http.clone();
        let library = Arc::new(Library::new(settings.clone(), http, Arc::new(catalog.clone())));
        // The agent side only gets the library as a reader: it has no way to add.
        let proposals = Proposals::new(db.clone(), catalog.clone(), settings.clone(), library.clone());
        let streaming = Streaming::new(db.clone(), catalog.clone(), settings.clone());
        let tools = Arc::new(ToolBox::new(
            db.clone(),
            catalog.clone(),
            library.clone(),
            proposals.clone(),
            fiches.clone(),
            streaming.clone(),
        ));
        let reviews = match &config.rag {
            RagConfig::Disabled => None,
            RagConfig::Enabled {
                provider,
                model,
                api_key,
                base_url,
            } => {
                let embedder = Embedder::new(
                    import_http.clone(),
                    *provider,
                    model.clone(),
                    api_key.clone(),
                    base_url.clone(),
                );
                let index = Arc::new(ReviewsIndex::new(db.clone(), fiches.clone(), embedder));
                tools.set_reviews(index.clone());
                Some(index)
            }
        };
        let agent = Arc::new(Agent::new(
            db.clone(),
            settings.clone(),
            tools.clone(),
            proposals.clone(),
        ));
        agent.recover().await?;
        let sources = Sources::new(settings.clone(), connectors::http_client()?);
        tools.set_sources(sources.clone());
        // The titles of the lists are checked at the indexers one by one, in the background.
        tokio::spawn(sources.clone().run());
        let letterboxd =
            crate::letterboxd::Letterboxd::new(db.clone(), connectors::http_client()?, letterboxd_base_url);
        tools.set_letterboxd(letterboxd.clone());
        let vod = crate::vod::Vod::new(
            connections.clone(),
            settings.clone(),
            import_http.clone(),
            server_id.clone(),
            config.public_url.clone(),
        );
        tools.set_vod(vod.clone());
        let profiles = Profiles::new(db.clone());
        // Jellyfin linked before profiles existed: the owner's profile takes that name.
        match settings.load::<JellyfinSettings>().await {
            Ok(linked) => {
                if let Some(name) = &linked.user_name {
                    profiles.name_owner_if_unnamed(name).await?;
                }
            }
            Err(error) => tracing::warn!(%error, "Jellyfin settings unreadable at start"),
        }
        Ok(Self(Arc::new(AppInner {
            auth: Auth::new(db.clone(), config.dev),
            library,
            additions: Additions::new(db.clone()),
            sources,
            jellyfin_import: Arc::new(JellyfinImport::new(
                settings.clone(),
                import_http,
                server_id.clone(),
                catalog.clone(),
                fiches.clone(),
                profiles.clone(),
            )),
            profiles,
            letterboxd,
            preferences: PreferencesStore::new(db.clone()),
            watchlist: Watchlist::new(db.clone(), catalog.clone(), streaming.clone()),
            streaming,
            vod,
            fiches,
            reviews,
            proposals,
            tools,
            agent,
            config,
            db,
            db_kind,
            settings,
            connections,
            catalog,
            server_id,
            server_key,
            started_at: Utc::now(),
            status_cache: Mutex::new(Expiring::new(STATUS_TTL)),
        })))
    }

    /// Status of the services, checked at most once a minute unless `refresh`.
    pub async fn services_status(&self, refresh: bool) -> ServicesStatus {
        let mut cache = self.status_cache.lock().await;
        if !refresh && let Some(status) = cache.get() {
            return status;
        }
        let status = self.connections.statuses().await;
        cache.set(status.clone());
        status
    }

    /// Forgets the cached status and what was read from the libraries, after a settings
    /// change: the services may be others now.
    pub async fn invalidate_status(&self) {
        self.status_cache.lock().await.forget();
        self.sources.forget();
        self.library.forget().await;
        self.agent.forget_statuses().await;
    }

    /// Shows a pairing code in the logs when no device is paired yet.
    pub async fn announce_pairing_code(&self) -> Result<(), crate::auth::AuthError> {
        if self.auth.has_active_devices().await? {
            return Ok(());
        }
        if self.config.dev {
            tracing::info!(
                code = crate::auth::DEV_PAIRING_CODE,
                "development pairing code (always accepted)"
            );
            return Ok(());
        }
        let code = self.auth.create_code("startup").await?;
        let link = self
            .config
            .public_url
            .as_deref()
            .map(|url| http::pairing_link(url, &code.code));
        tracing::info!(
            code = %code.code,
            expires_at = %code.expires_at.and_utc(),
            link,
            "no device is paired yet: enter this code in the Askarr app (valid 10 minutes, once)"
        );
        Ok(())
    }
}

/// The installation's stable id, created on first start.
pub async fn load_or_create_server_id(db: &Db) -> Result<String, sea_orm::DbErr> {
    if let Some(row) = server_identity::Entity::find_by_id(1).one(db).await? {
        return Ok(row.server_id);
    }
    let row = server_identity::ActiveModel {
        id: Set(1),
        server_id: Set(store::new_id()),
        created_at: Set(store::now()),
    }
    .insert(db)
    .await?;
    Ok(row.server_id)
}

/// Serves the API until SIGTERM or Ctrl-C.
pub async fn serve(state: AppState, listener: TcpListener) -> std::io::Result<()> {
    tokio::spawn(purge_daily(state.catalog.clone(), state.agent.clone()));
    tokio::spawn(import_watch_history(state.jellyfin_import.clone()));
    tokio::spawn(state.letterboxd.clone().run());
    tokio::spawn(state.vod.clone().run());
    if let Some(reviews) = state.reviews.clone() {
        // Computes what is missing at start-up, then follows the reviews as they change.
        tokio::spawn(async move { reviews.run().await });
    }
    serve_tools(&state).await?;
    let app = http::router(state).into_make_service_with_connect_info::<SocketAddr>();
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await
}

/// Serves the tools to the agent programs, on the loopback address only: nothing on the
/// network can reach them (docs/conception/03-agent.md, section 3.1).
async fn serve_tools(state: &AppState) -> std::io::Result<()> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let address = listener.local_addr()?;
    state
        .agent
        .set_tools_url(format!("http://{address}{}", tools::mcp::PATH));
    let app = tools::mcp::router(state.tools.clone()).into_make_service_with_connect_info::<SocketAddr>();
    tokio::spawn(async move {
        if let Err(error) = axum::serve(listener, app).await {
            tracing::error!(%error, "the tools server stopped");
        }
    });
    Ok(())
}

/// At start-up, then once a day: deletes the stale TMDB answers and the conversations
/// past their retention. A failure is logged and tried again at the next pass: it never
/// stops the server.
async fn purge_daily(catalog: Catalog, agent: Arc<Agent>) {
    let mut every_day = tokio::time::interval(DAILY);
    loop {
        every_day.tick().await;
        if let Err(error) = catalog.purge_cache().await {
            tracing::warn!(%error, "could not purge the TMDB cache");
        }
        match agent.purge().await {
            Ok(0) => {}
            Ok(deleted) => tracing::info!(deleted, "old conversations purged"),
            Err(error) => tracing::warn!(%error, "could not purge the conversations"),
        }
    }
}

/// Imports the Jellyfin watch history when it is asked for, and whenever the last import
/// is older than the interval of the settings. A failure is logged and tried again at
/// the next pass: it never stops the server.
async fn import_watch_history(import: Arc<JellyfinImport>) {
    let mut passes = tokio::time::interval(IMPORT_CHECK);
    loop {
        tokio::select! {
            _ = passes.tick() => {}
            () = import.requested() => {}
        }
        import.run_due().await;
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        if tokio::signal::ctrl_c().await.is_err() {
            std::future::pending::<()>().await;
        }
    };
    #[cfg(unix)]
    let terminate = async {
        match tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            Ok(mut signal) => {
                signal.recv().await;
            }
            Err(_) => std::future::pending::<()>().await,
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        () = ctrl_c => {},
        () = terminate => {},
    }
    tracing::info!("shutting down");
}
