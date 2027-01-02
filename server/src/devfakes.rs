//! Fake TMDB, Radarr, Sonarr, Jellyfin, Prowlarr, qBittorrent, Dispatcharr and OpenRouter for the development
//! server and the tests.
//!
//! They answer like the real services did on the test installation (versions and shapes
//! from docs/conception/06-connecteurs.md), with made-up data. Nothing here needs an
//! account. The fake TMDB knows a dozen titles; the fake Radarr and Sonarr keep a small
//! library in memory, so that an addition changes what the next read returns.

mod arr;
pub mod dispatcharr;
mod jellyfin;
pub mod letterboxd;
pub mod openrouter;
pub mod prowlarr;
pub mod qbittorrent;
mod titles;
mod tmdb;

use axum::{
    Router,
    http::StatusCode,
    response::{IntoResponse, Response},
};
use chrono::{Duration, Utc};
use tokio::net::TcpListener;

pub use self::{
    arr::ArrFake,
    jellyfin::{Ids, JellyfinFake},
    openrouter::OpenRouterFake,
    prowlarr::ProwlarrFake,
    tmdb::TmdbFake,
};
use crate::settings::{
    DispatcharrSettings, ProwlarrSettings, QbittorrentSettings, RadarrSettings, SettingsError, SettingsStore,
    SonarrSettings, secret_names,
};

pub const TMDB_TOKEN: &str = "dev-tmdb-token";
pub const RADARR_KEY: &str = "dev-radarr-key";
pub const SONARR_KEY: &str = "dev-sonarr-key";
pub const JELLYFIN_USER: &str = "dev";
pub const JELLYFIN_PASSWORD: &str = "dev";
pub const JELLYFIN_TOKEN: &str = "dev-jellyfin-token";
/// Another account of the development Jellyfin, with the same password: someone who
/// signs in to Askarr with it and gets a profile of their own.
pub const JELLYFIN_MEMBER: &str = "camille";

pub const RADARR_VERSION: &str = "7.0.3.10918";
pub const SONARR_VERSION: &str = "4.0.20.3014";
pub const JELLYFIN_VERSION: &str = "12.4.0";

/// TMDB id of the film the fake Radarr holds from the start, with its file.
pub const SEEDED_MOVIE: i32 = 329_865;
/// TMDB id of the series the fake Sonarr holds from the start, complete.
pub const SEEDED_SERIES: i32 = 1396;

/// More titles the development server holds from the start, so that its library fills a
/// screen: Spirited Away, Inception and Parasite; Game of Thrones and Stranger Things.
/// The tests keep one film and one series.
const DEVELOPMENT_MOVIES: [i32; 3] = [129, 27_205, 496_243];
const DEVELOPMENT_SERIES: [i32; 2] = [1399, 66_732];

/// Addresses of the running fakes, and handles to steer them from the tests.
#[derive(Debug, Clone)]
pub struct FakeServices {
    /// Includes the `/3` prefix, like the real TMDB base URL.
    pub tmdb_base_url: String,
    pub radarr_url: String,
    pub sonarr_url: String,
    pub jellyfin_url: String,
    pub prowlarr_url: String,
    pub qbittorrent_url: String,
    /// Not in the settings until [`connect_dispatcharr`] is called.
    pub dispatcharr_url: String,
    /// Stands for `https://openrouter.ai/api/v1`.
    pub openrouter_url: String,
    /// Stands for `https://letterboxd.com`.
    pub letterboxd_base_url: String,
    pub tmdb: TmdbFake,
    pub radarr: ArrFake,
    pub sonarr: ArrFake,
    pub jellyfin: JellyfinFake,
    pub prowlarr: ProwlarrFake,
    pub openrouter: OpenRouterFake,
}

/// Starts the four fakes on free local ports. They run until the process ends. A title
/// added stays wanted until a test says otherwise.
pub async fn start() -> std::io::Result<FakeServices> {
    start_fakes(false).await
}

/// Like [`start`], for the development server: a title added starts downloading after a
/// few seconds and is available a few minutes later, so that the app shows every state.
pub async fn start_for_development() -> std::io::Result<FakeServices> {
    start_fakes(true).await
}

async fn start_fakes(simulate_downloads: bool) -> std::io::Result<FakeServices> {
    let tmdb = TmdbFake::default();
    let radarr = ArrFake::new(
        "Radarr",
        RADARR_VERSION,
        RADARR_KEY,
        &["/data/media/movies"],
        simulate_downloads,
    );
    radarr.seed(SEEDED_MOVIE);
    if simulate_downloads {
        for tmdb_id in DEVELOPMENT_MOVIES {
            radarr.seed(tmdb_id);
        }
    }
    let sonarr = ArrFake::new(
        "Sonarr",
        SONARR_VERSION,
        SONARR_KEY,
        &["/data/media/tv", "/data/media/anime"],
        simulate_downloads,
    );
    sonarr.seed(SEEDED_SERIES);
    if simulate_downloads {
        for tmdb_id in DEVELOPMENT_SERIES {
            sonarr.seed(tmdb_id);
        }
    }
    let jellyfin = JellyfinFake::default();
    let openrouter = OpenRouterFake::default();
    let prowlarr = ProwlarrFake::default();
    if simulate_downloads {
        // What the development Jellyfin says was watched: two films, a series to the
        // end and one in progress.
        let days_ago = |days: i64| (Utc::now() - Duration::days(days)).to_rfc3339();
        jellyfin.movie(129, true, &days_ago(20), Ids::All);
        jellyfin.movie(496_243, true, &days_ago(3), Ids::All);
        jellyfin.series(1399, 73, 73, &days_ago(40), Ids::All);
        jellyfin.series(66_732, 8, 34, &days_ago(1), Ids::All);
        jellyfin.add_member(JELLYFIN_MEMBER, JELLYFIN_PASSWORD);
        jellyfin.member_movie(JELLYFIN_MEMBER, 603, &days_ago(5));
    }
    Ok(FakeServices {
        tmdb_base_url: format!("{}/3", spawn(tmdb::router(tmdb.clone())).await?),
        radarr_url: spawn(arr::router(radarr.clone())).await?,
        sonarr_url: spawn(arr::router(sonarr.clone())).await?,
        jellyfin_url: spawn(jellyfin::router(jellyfin.clone())).await?,
        prowlarr_url: spawn(prowlarr::router(prowlarr.clone())).await?,
        qbittorrent_url: spawn(qbittorrent::router(vec![radarr.clone(), sonarr.clone()])).await?,
        dispatcharr_url: spawn(dispatcharr::router()).await?,
        openrouter_url: spawn(openrouter::router(openrouter.clone())).await?,
        letterboxd_base_url: spawn(letterboxd::router()).await?,
        tmdb,
        radarr,
        sonarr,
        jellyfin,
        prowlarr,
        openrouter,
    })
}

/// Points the settings at the fakes. Jellyfin is left disconnected, so that the
/// sign-in can be tried from the app (user `dev`, password `dev`).
pub async fn configure(settings: &SettingsStore, fakes: &FakeServices) -> Result<(), SettingsError> {
    settings
        .set_secret(secret_names::TMDB_API_KEY, TMDB_TOKEN)
        .await?;
    let radarr = RadarrSettings {
        url: Some(fakes.radarr_url.clone()),
        quality_profile_id: Some(4),
        root_folder_path: Some("/data/media/movies".into()),
        ..settings.load::<RadarrSettings>().await?
    };
    settings.save(&radarr).await?;
    settings
        .set_secret(secret_names::RADARR_API_KEY, RADARR_KEY)
        .await?;
    let sonarr = SonarrSettings {
        url: Some(fakes.sonarr_url.clone()),
        quality_profile_id: Some(4),
        root_folder_path: Some("/data/media/tv".into()),
        anime_root_folder_path: Some("/data/media/anime".into()),
        ..settings.load::<SonarrSettings>().await?
    };
    settings.save(&sonarr).await?;
    settings
        .set_secret(secret_names::SONARR_API_KEY, SONARR_KEY)
        .await?;
    let prowlarr = ProwlarrSettings {
        url: Some(fakes.prowlarr_url.clone()),
    };
    settings.save(&prowlarr).await?;
    settings
        .set_secret(secret_names::PROWLARR_API_KEY, prowlarr::KEY)
        .await?;
    let qbittorrent = QbittorrentSettings {
        url: Some(fakes.qbittorrent_url.clone()),
        username: Some(qbittorrent::USER.into()),
    };
    settings.save(&qbittorrent).await?;
    settings
        .set_secret(secret_names::QBITTORRENT_PASSWORD, qbittorrent::PASSWORD)
        .await?;
    Ok(())
}

/// Points the settings at the fake Dispatcharr: a film and a series are then offered
/// as video on demand. Left out of [`configure`], so that a server has none by default.
pub async fn connect_dispatcharr(
    settings: &SettingsStore,
    fakes: &FakeServices,
) -> Result<(), SettingsError> {
    let dispatcharr = DispatcharrSettings {
        url: Some(fakes.dispatcharr_url.clone()),
    };
    settings.save(&dispatcharr).await?;
    settings
        .set_secret(secret_names::DISPATCHARR_API_KEY, dispatcharr::KEY)
        .await
}

async fn spawn(router: Router) -> std::io::Result<String> {
    let listener = TcpListener::bind(("127.0.0.1", 0)).await?;
    let address = listener.local_addr()?;
    tokio::spawn(async move {
        if let Err(e) = axum::serve(listener, router).await {
            tracing::error!(error = %e, "fake service stopped");
        }
    });
    Ok(format!("http://{address}"))
}

fn unauthorized() -> Response {
    StatusCode::UNAUTHORIZED.into_response()
}
