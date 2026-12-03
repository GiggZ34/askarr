//! Fake TMDB, Radarr, Sonarr and Jellyfin for the development server and the tests.
//!
//! They answer like the real services did on the test installation (versions and shapes
//! from docs/conception/06-connecteurs.md), with made-up data. Nothing here needs an
//! account. The fake TMDB knows a dozen titles; the fake Radarr and Sonarr keep a small
//! library in memory, so that an addition changes what the next read returns.

mod arr;
mod titles;
mod tmdb;

use std::sync::{
    Arc,
    atomic::{AtomicBool, Ordering},
};

use axum::{
    Json, Router,
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::json;
use tokio::net::TcpListener;

pub use self::{arr::ArrFake, tmdb::TmdbFake};
use crate::settings::{RadarrSettings, SettingsError, SettingsStore, SonarrSettings, secret_names};

pub const TMDB_TOKEN: &str = "dev-tmdb-token";
pub const RADARR_KEY: &str = "dev-radarr-key";
pub const SONARR_KEY: &str = "dev-sonarr-key";
pub const JELLYFIN_USER: &str = "dev";
pub const JELLYFIN_PASSWORD: &str = "dev";
pub const JELLYFIN_TOKEN: &str = "dev-jellyfin-token";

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
    pub tmdb: TmdbFake,
    pub radarr: ArrFake,
    pub sonarr: ArrFake,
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
    Ok(FakeServices {
        tmdb_base_url: format!("{}/3", spawn(tmdb::router(tmdb.clone())).await?),
        radarr_url: spawn(arr::router(radarr.clone())).await?,
        sonarr_url: spawn(arr::router(sonarr.clone())).await?,
        jellyfin_url: spawn(jellyfin()).await?,
        tmdb,
        radarr,
        sonarr,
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
    Ok(())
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

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct Credentials {
    username: String,
    pw: String,
}

fn jellyfin() -> Router {
    let signed_in = Arc::new(AtomicBool::new(false));
    fn has_token(headers: &HeaderMap) -> bool {
        headers
            .get("authorization")
            .and_then(|v| v.to_str().ok())
            .is_some_and(|v| v.contains(&format!(r#"Token="{JELLYFIN_TOKEN}""#)))
    }
    Router::new()
        .route(
            "/System/Info/Public",
            get(|| async {
                Json(json!({
                    "LocalAddress": "http://127.0.0.1:8096",
                    "ServerName": "dev",
                    "Version": JELLYFIN_VERSION,
                    "ProductName": "Jellyfin Server",
                    "Id": "0f6b3a52c5c84d6f9d8f0a5d2b3c4e5f",
                    "StartupWizardCompleted": true
                }))
            }),
        )
        .route(
            "/Users/AuthenticateByName",
            post(
                |State(signed_in): State<Arc<AtomicBool>>, Json(c): Json<Credentials>| async move {
                    if c.username != JELLYFIN_USER || c.pw != JELLYFIN_PASSWORD {
                        return unauthorized();
                    }
                    signed_in.store(true, Ordering::SeqCst);
                    Json(json!({
                        "AccessToken": JELLYFIN_TOKEN,
                        "ServerId": "0f6b3a52c5c84d6f9d8f0a5d2b3c4e5f",
                        "User": {
                            "Id": "5e2f0c7a9b1d4e3f8a6b2c1d0e9f8a7b",
                            "Name": JELLYFIN_USER,
                            "Policy": { "IsAdministrator": false }
                        }
                    }))
                    .into_response()
                },
            ),
        )
        .route(
            "/Users/Me",
            get(
                |State(signed_in): State<Arc<AtomicBool>>, headers: HeaderMap| async move {
                    if !has_token(&headers) || !signed_in.load(Ordering::SeqCst) {
                        return unauthorized();
                    }
                    Json(json!({ "Name": JELLYFIN_USER, "Id": "5e2f0c7a9b1d4e3f8a6b2c1d0e9f8a7b" }))
                        .into_response()
                },
            ),
        )
        .route(
            "/Sessions/Logout",
            post(
                |State(signed_in): State<Arc<AtomicBool>>, headers: HeaderMap| async move {
                    if !has_token(&headers) {
                        return unauthorized();
                    }
                    signed_in.store(false, Ordering::SeqCst);
                    StatusCode::NO_CONTENT.into_response()
                },
            ),
        )
        .with_state(signed_in)
}
