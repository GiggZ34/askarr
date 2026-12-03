//! Fake TMDB, Radarr, Sonarr and Jellyfin for the development server and the tests.
//!
//! They answer like the real services did on the test installation (versions and shapes
//! from docs/conception/06-connecteurs.md), with made-up data. Nothing here needs an
//! account. Step 2 adds a small in-memory library to the fake Radarr and Sonarr.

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

/// Addresses of the running fakes.
#[derive(Debug, Clone)]
pub struct FakeServices {
    /// Includes the `/3` prefix, like the real TMDB base URL.
    pub tmdb_base_url: String,
    pub radarr_url: String,
    pub sonarr_url: String,
    pub jellyfin_url: String,
}

/// Starts the four fakes on free local ports. They run until the process ends.
pub async fn start() -> std::io::Result<FakeServices> {
    Ok(FakeServices {
        tmdb_base_url: format!("{}/3", spawn(tmdb()).await?),
        radarr_url: spawn(arr("Radarr", RADARR_VERSION, RADARR_KEY, &["/data/media/movies"])).await?,
        sonarr_url: spawn(arr(
            "Sonarr",
            SONARR_VERSION,
            SONARR_KEY,
            &["/data/media/tv", "/data/media/anime"],
        ))
        .await?,
        jellyfin_url: spawn(jellyfin()).await?,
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

fn tmdb() -> Router {
    Router::new().route(
        "/3/configuration",
        get(|headers: HeaderMap| async move {
            let expected = format!("Bearer {TMDB_TOKEN}");
            if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some(expected.as_str()) {
                return (
                    StatusCode::UNAUTHORIZED,
                    Json(json!({ "success": false, "status_code": 7, "status_message": "Invalid API key" })),
                )
                    .into_response();
            }
            Json(json!({
                "images": {
                    "base_url": "http://image.tmdb.org/t/p/",
                    "secure_base_url": "https://image.tmdb.org/t/p/",
                    "poster_sizes": ["w92", "w154", "w185", "w342", "w500", "w780", "original"]
                },
                "change_keys": []
            }))
            .into_response()
        }),
    )
}

#[derive(Clone)]
struct ArrFake {
    app_name: &'static str,
    version: &'static str,
    key: &'static str,
    folders: Vec<String>,
}

fn arr(app_name: &'static str, version: &'static str, key: &'static str, folders: &[&str]) -> Router {
    let fake = ArrFake {
        app_name,
        version,
        key,
        folders: folders.iter().map(|f| (*f).to_owned()).collect(),
    };
    fn authorized(fake: &ArrFake, headers: &HeaderMap) -> bool {
        headers.get("x-api-key").and_then(|v| v.to_str().ok()) == Some(fake.key)
    }
    Router::new()
        .route(
            "/api/v3/system/status",
            get(|State(fake): State<ArrFake>, headers: HeaderMap| async move {
                if !authorized(&fake, &headers) {
                    return unauthorized();
                }
                Json(json!({
                    "appName": fake.app_name,
                    "instanceName": fake.app_name,
                    "version": fake.version,
                    "isDocker": true,
                    "branch": "main"
                }))
                .into_response()
            }),
        )
        .route(
            "/api/v3/qualityprofile",
            get(|State(fake): State<ArrFake>, headers: HeaderMap| async move {
                if !authorized(&fake, &headers) {
                    return unauthorized();
                }
                Json(json!([
                    { "id": 1, "name": "Any" },
                    { "id": 2, "name": "SD" },
                    { "id": 3, "name": "HD-720p" },
                    { "id": 4, "name": "HD-1080p" },
                    { "id": 5, "name": "Ultra-HD" },
                    { "id": 6, "name": "HD - 720p/1080p" }
                ]))
                .into_response()
            }),
        )
        .route(
            "/api/v3/rootfolder",
            get(|State(fake): State<ArrFake>, headers: HeaderMap| async move {
                if !authorized(&fake, &headers) {
                    return unauthorized();
                }
                let folders: Vec<_> = fake
                    .folders
                    .iter()
                    .enumerate()
                    .map(|(i, path)| {
                        json!({ "id": i + 1, "path": path, "accessible": true, "freeSpace": 530_000_000_000i64 })
                    })
                    .collect();
                Json(folders).into_response()
            }),
        )
        .with_state(fake)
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
