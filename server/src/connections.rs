//! Connection tests, live options and Jellyfin sign-in: the bridge between the settings
//! and the connectors (docs/conception/05-api.md, section 3).

use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use utoipa::ToSchema;

use crate::{
    config::parse_http_url,
    connectors::{
        ConnectorError, Service,
        arr::{ArrClient, ArrKind, QualityProfile},
        dispatcharr::DispatcharrClient,
        jellyfin::{self, JellyfinClient},
        prowlarr::ProwlarrClient,
        qbittorrent::QbittorrentClient,
        tmdb::{MediaType, TmdbClient},
    },
    settings::{
        BYTES_PER_GB, DispatcharrSettings, Endpoint, JellyfinSettings, ProwlarrSettings, QbittorrentSettings,
        RadarrSettings, SettingsError, SettingsStore, SonarrSettings, secret_names,
    },
};

#[derive(Debug, Error)]
pub enum ConnectionError {
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    Connector(#[from] ConnectorError),
    #[error("{0} is not configured")]
    Missing(&'static str),
}

/// A person signed in to Jellyfin with their own account.
#[derive(Debug, Clone)]
pub struct MemberSignIn {
    pub access_token: String,
    pub user_id: String,
    pub user_name: String,
    /// The account is the one the owner linked: it does not make a member.
    pub is_owner: bool,
}

/// Values to test instead of the stored ones. Missing fields fall back to the settings.
#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ConnectionTestRequest {
    pub url: Option<String>,
    /// TMDB, Radarr, Sonarr, Prowlarr or Dispatcharr key; the password of qBittorrent.
    /// Ignored for Jellyfin.
    pub api_key: Option<String>,
    /// qBittorrent only: the user name.
    pub username: Option<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConnectionTest {
    pub ok: bool,
    /// Version reported by the service, when it has one.
    pub version: Option<String>,
    /// English text for logs; the app translates `error`.
    pub message: String,
    /// Stable code when `ok` is false, e.g. `radarr_unauthorized` or `setting_missing`.
    pub error: Option<String>,
}

impl ConnectionTest {
    fn ok(version: Option<String>, message: impl Into<String>) -> Self {
        Self {
            ok: true,
            version,
            message: message.into(),
            error: None,
        }
    }

    fn failed(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            ok: false,
            version: None,
            message: message.into(),
            error: Some(code.into()),
        }
    }

    fn from_error(err: &ConnectorError) -> Self {
        Self::failed(err.code(), err.to_string())
    }
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct RootFolderOption {
    pub path: String,
    pub free_space_gb: Option<u64>,
    pub accessible: bool,
}

/// What the app shows when picking a quality profile and a root folder.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ArrOptions {
    pub quality_profiles: Vec<QualityProfile>,
    pub root_folders: Vec<RootFolderOption>,
}

#[derive(Debug, Clone, Default, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ServiceStatus {
    /// Address and credentials are set.
    pub configured: bool,
    /// `null` when not configured, so not checked.
    pub reachable: Option<bool>,
    pub version: Option<String>,
    /// Free space of the configured root folder (Radarr, Sonarr).
    pub free_space_gb: Option<u64>,
    /// Stable error code when the check failed.
    pub error: Option<String>,
    pub checked_at: Option<DateTime<Utc>>,
    /// Last Jellyfin import.
    pub last_sync_at: Option<DateTime<Utc>>,
    /// Films Dispatcharr offers as video on demand.
    pub vod_movies: Option<u64>,
    /// Series Dispatcharr offers as video on demand.
    pub vod_series: Option<u64>,
}

#[derive(Debug, Clone, Default, Serialize, ToSchema)]
pub struct ServicesStatus {
    pub tmdb: ServiceStatus,
    pub radarr: ServiceStatus,
    pub sonarr: ServiceStatus,
    pub jellyfin: ServiceStatus,
    /// Optional: not configured on a server that does not check the indexers.
    pub prowlarr: ServiceStatus,
    /// Optional: not configured on a server that does not show what it shares.
    pub qbittorrent: ServiceStatus,
    /// Optional: not configured on a server without video on demand.
    pub dispatcharr: ServiceStatus,
}

/// Address, key and root folder of Radarr or Sonarr, as stored.
struct ArrTarget {
    url: Option<String>,
    api_key: Option<String>,
    root_folder: Option<String>,
}

#[derive(Clone)]
pub struct Connections {
    settings: SettingsStore,
    http: reqwest::Client,
    tmdb_base_url: String,
    /// Sent to Jellyfin as the device id of this installation.
    server_id: String,
}

impl Connections {
    pub fn new(
        settings: SettingsStore,
        http: reqwest::Client,
        tmdb_base_url: String,
        server_id: String,
    ) -> Self {
        Self {
            settings,
            http,
            tmdb_base_url,
            server_id,
        }
    }

    /// Tests a service with the values sent, or the stored ones. A failure of the
    /// service is a result (`ok: false`), not an error.
    pub async fn test(
        &self,
        service: Service,
        request: ConnectionTestRequest,
    ) -> Result<ConnectionTest, ConnectionError> {
        let url = match request.url.as_deref().map(str::trim).filter(|u| !u.is_empty()) {
            Some(raw) => Some(validated_url(raw)?),
            None => None,
        };
        let api_key = request
            .api_key
            .map(|k| k.trim().to_owned())
            .filter(|k| !k.is_empty());
        let username = request
            .username
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty());
        match service {
            Service::Tmdb => self.test_tmdb(api_key).await,
            Service::Radarr => self.test_arr(ArrKind::Radarr, url, api_key).await,
            Service::Sonarr => self.test_arr(ArrKind::Sonarr, url, api_key).await,
            Service::Jellyfin => self.test_jellyfin(url).await,
            Service::Prowlarr => self.test_prowlarr(url, api_key).await,
            Service::Qbittorrent => self.test_qbittorrent(url, username, api_key).await,
            Service::Dispatcharr => self.test_dispatcharr(url, api_key).await,
        }
    }

    async fn test_tmdb(&self, api_key: Option<String>) -> Result<ConnectionTest, ConnectionError> {
        let key = match api_key {
            Some(k) => k,
            None => match self.settings.secret(secret_names::TMDB_API_KEY).await? {
                Some(k) => k,
                None => return Ok(missing("TMDB key")),
            },
        };
        let client = TmdbClient::new(self.http.clone(), &self.tmdb_base_url, &key);
        Ok(match client.check().await {
            Ok(()) => ConnectionTest::ok(None, "TMDB accepted the key."),
            Err(e) => ConnectionTest::from_error(&e),
        })
    }

    async fn test_arr(
        &self,
        kind: ArrKind,
        url: Option<String>,
        api_key: Option<String>,
    ) -> Result<ConnectionTest, ConnectionError> {
        let stored = self.arr_target(kind).await?;
        let name = kind.service().display_name();
        let (url, key) = target(url, api_key, stored.url, stored.api_key);
        let Some(url) = url else {
            return Ok(missing(&format!("{name} address")));
        };
        let Some(key) = key else {
            return Ok(missing(&format!("{name} API key")));
        };
        let client = ArrClient::new(self.http.clone(), kind, &url, &key);
        Ok(match client.status().await {
            Ok(status) => ConnectionTest::ok(Some(status.version), format!("{name} answered.")),
            Err(e) => ConnectionTest::from_error(&e),
        })
    }

    async fn test_prowlarr(
        &self,
        url: Option<String>,
        api_key: Option<String>,
    ) -> Result<ConnectionTest, ConnectionError> {
        let stored_url = self.settings.load::<ProwlarrSettings>().await?.url;
        let stored_key = self.settings.secret(secret_names::PROWLARR_API_KEY).await?;
        let (url, key) = target(url, api_key, stored_url, stored_key);
        let Some(url) = url else {
            return Ok(missing("Prowlarr address"));
        };
        let Some(key) = key else {
            return Ok(missing("Prowlarr API key"));
        };
        let client = ProwlarrClient::new(self.http.clone(), &url, &key);
        Ok(match client.status().await {
            Ok(status) => ConnectionTest::ok(Some(status.version), "Prowlarr answered."),
            Err(e) => ConnectionTest::from_error(&e),
        })
    }

    async fn test_dispatcharr(
        &self,
        url: Option<String>,
        api_key: Option<String>,
    ) -> Result<ConnectionTest, ConnectionError> {
        let stored_url = self.settings.load::<DispatcharrSettings>().await?.url;
        let stored_key = self.settings.secret(secret_names::DISPATCHARR_API_KEY).await?;
        let (url, key) = target(url, api_key, stored_url, stored_key);
        let Some(url) = url else {
            return Ok(missing("Dispatcharr address"));
        };
        let Some(key) = key else {
            return Ok(missing("Dispatcharr API key"));
        };
        let client = DispatcharrClient::new(self.http.clone(), &url, &key);
        // The version answers without a key: a list is read too, which checks it.
        let answer = match client.version().await {
            Ok(version) => client.count(MediaType::Movie).await.map(|_| version),
            Err(e) => Err(e),
        };
        Ok(match answer {
            Ok(version) => ConnectionTest::ok(Some(version.version), "Dispatcharr answered."),
            Err(e) => ConnectionTest::from_error(&e),
        })
    }

    /// A client for the stored Dispatcharr, when its address and its key are set.
    pub async fn dispatcharr(&self) -> Result<Option<DispatcharrClient>, ConnectionError> {
        Ok(self
            .settings
            .endpoint::<DispatcharrSettings>()
            .await?
            .map(|Endpoint { url, secret: key, .. }| DispatcharrClient::new(self.http.clone(), &url, &key)))
    }

    async fn test_qbittorrent(
        &self,
        url: Option<String>,
        username: Option<String>,
        password: Option<String>,
    ) -> Result<ConnectionTest, ConnectionError> {
        let stored = self.settings.load::<QbittorrentSettings>().await?;
        let stored_password = self.settings.secret(secret_names::QBITTORRENT_PASSWORD).await?;
        let (url, password) = target(url, password, stored.url, stored_password);
        let Some(url) = url else {
            return Ok(missing("qBittorrent address"));
        };
        let (Some(username), Some(password)) = (username.or(stored.username), password) else {
            return Ok(missing("qBittorrent user name or password"));
        };
        let client = QbittorrentClient::new(self.http.clone(), &url, &username, &password);
        Ok(match client.version().await {
            Ok(version) => ConnectionTest::ok(Some(version), "qBittorrent answered."),
            Err(e) => ConnectionTest::from_error(&e),
        })
    }

    /// A client for the stored qBittorrent, when its address, name and password are set.
    pub async fn qbittorrent(&self) -> Result<Option<QbittorrentClient>, ConnectionError> {
        Ok(match self.settings.endpoint::<QbittorrentSettings>().await? {
            Some(Endpoint {
                settings:
                    QbittorrentSettings {
                        username: Some(username),
                        ..
                    },
                url,
                secret: password,
            }) => Some(QbittorrentClient::new(
                self.http.clone(),
                &url,
                &username,
                &password,
            )),
            _ => None,
        })
    }

    async fn test_jellyfin(&self, url: Option<String>) -> Result<ConnectionTest, ConnectionError> {
        let stored = self.settings.load::<JellyfinSettings>().await?;
        let testing_stored = url.is_none();
        let Some(url) = url.or(stored.url) else {
            return Ok(missing("Jellyfin address"));
        };
        let token = if testing_stored {
            self.settings.secret(secret_names::JELLYFIN_ACCESS_TOKEN).await?
        } else {
            None
        };
        let client = JellyfinClient::new(self.http.clone(), &url, &self.server_id, token.clone());
        let info = match client.public_info().await {
            Ok(info) => info,
            Err(e) => return Ok(ConnectionTest::from_error(&e)),
        };
        if token.is_some()
            && let Err(e) = client.check_token().await
        {
            return Ok(ConnectionTest::from_error(&e));
        }
        Ok(ConnectionTest::ok(Some(info.version), "Jellyfin answered."))
    }

    /// Quality profiles and root folders, read live from Radarr or Sonarr.
    pub async fn arr_options(&self, kind: ArrKind) -> Result<ArrOptions, ConnectionError> {
        let client = self.arr_client(kind).await?;
        let (profiles, folders) = tokio::try_join!(client.quality_profiles(), client.root_folders())?;
        Ok(ArrOptions {
            quality_profiles: profiles,
            root_folders: folders
                .into_iter()
                .map(|f| RootFolderOption {
                    path: f.path,
                    free_space_gb: f.free_space.map(to_gb),
                    accessible: f.accessible,
                })
                .collect(),
        })
    }

    /// Writes the largest size of a film into Radarr; `None` removes it.
    pub async fn set_movie_size_limit(&self, limit_gb: Option<f64>) -> Result<(), ConnectionError> {
        let client = self.arr_client(ArrKind::Radarr).await?;
        Ok(client.set_movie_size_limit(limit_gb).await?)
    }

    /// Writes the largest size of an hour of episode into Sonarr; `None` removes it.
    /// `previous_gb` is the limit Askarr had set before.
    pub async fn set_size_per_hour_limit(
        &self,
        limit_gb: Option<f64>,
        previous_gb: Option<f64>,
    ) -> Result<(), ConnectionError> {
        let client = self.arr_client(ArrKind::Sonarr).await?;
        Ok(client.set_size_per_hour_limit(limit_gb, previous_gb).await?)
    }

    /// Signs a person in to the Jellyfin of the installation, to know who they are. The
    /// password goes to Jellyfin and nowhere else.
    pub async fn jellyfin_sign_in(
        &self,
        username: &str,
        password: &str,
    ) -> Result<MemberSignIn, ConnectionError> {
        let settings = self.settings.load::<JellyfinSettings>().await?;
        let url = settings
            .url
            .ok_or(ConnectionError::Missing("Jellyfin connection"))?;
        let device_id = jellyfin::member_device_id(&self.server_id, username);
        let client = JellyfinClient::new(self.http.clone(), &url, &device_id, None);
        let signed_in = client.authenticate(username, password).await?;
        Ok(MemberSignIn {
            is_owner: settings.user_id.as_deref() == Some(signed_in.user_id.as_str()),
            access_token: signed_in.access_token,
            user_id: signed_in.user_id,
            user_name: signed_in.user_name,
        })
    }

    /// Closes a Jellyfin session opened by [`Self::jellyfin_sign_in`]. Best effort.
    pub async fn jellyfin_close(&self, username: &str, token: &str) {
        let Ok(settings) = self.settings.load::<JellyfinSettings>().await else {
            return;
        };
        if let Some(url) = settings.url {
            let device_id = jellyfin::member_device_id(&self.server_id, username);
            let client = JellyfinClient::new(self.http.clone(), &url, &device_id, Some(token.to_owned()));
            if let Err(e) = client.logout().await {
                tracing::info!(error = %e, "could not close a Jellyfin session");
            }
        }
    }

    /// Signs in to Jellyfin, keeps the token and forgets the password.
    pub async fn jellyfin_connect(
        &self,
        url: &str,
        username: &str,
        password: &str,
    ) -> Result<JellyfinSettings, ConnectionError> {
        let url = validated_url(url)?;
        let client = JellyfinClient::new(self.http.clone(), &url, &self.server_id, None);
        client.public_info().await?;
        let signed_in = client.authenticate(username, password).await?;

        // Close the previous session, if any, before replacing its token.
        self.jellyfin_logout_quietly().await?;

        let mut settings = self.settings.load::<JellyfinSettings>().await?;
        settings.url = Some(url);
        settings.user_id = Some(signed_in.user_id);
        settings.user_name = Some(signed_in.user_name);
        // The history of the account just linked is imported at once.
        settings.last_sync_at = None;
        self.settings.save(&settings).await?;
        self.settings
            .set_secret(secret_names::JELLYFIN_ACCESS_TOKEN, &signed_in.access_token)
            .await?;
        if signed_in.is_administrator {
            tracing::warn!(
                "the Jellyfin account used by Askarr is an administrator; a regular account is enough"
            );
        }
        Ok(settings)
    }

    /// Closes the Jellyfin session and forgets the token. The address is kept.
    pub async fn jellyfin_disconnect(&self) -> Result<JellyfinSettings, ConnectionError> {
        self.jellyfin_logout_quietly().await?;
        self.settings
            .delete_secret(secret_names::JELLYFIN_ACCESS_TOKEN)
            .await?;
        let mut settings = self.settings.load::<JellyfinSettings>().await?;
        settings.user_id = None;
        settings.user_name = None;
        self.settings.save(&settings).await?;
        Ok(settings)
    }

    /// Best effort: Jellyfin may be down or the token already invalid.
    async fn jellyfin_logout_quietly(&self) -> Result<(), ConnectionError> {
        let settings = self.settings.load::<JellyfinSettings>().await?;
        let token = self.settings.secret(secret_names::JELLYFIN_ACCESS_TOKEN).await?;
        if let (Some(url), Some(token)) = (settings.url, token) {
            let client = JellyfinClient::new(self.http.clone(), &url, &self.server_id, Some(token));
            if let Err(e) = client.logout().await {
                tracing::info!(error = %e, "could not close the previous Jellyfin session");
            }
        }
        Ok(())
    }

    /// Checks every service concurrently. Never fails: problems become `error` codes.
    pub async fn statuses(&self) -> ServicesStatus {
        let (tmdb, radarr, sonarr, jellyfin, prowlarr, qbittorrent, dispatcharr) = tokio::join!(
            self.tmdb_status(),
            self.arr_status(ArrKind::Radarr),
            self.arr_status(ArrKind::Sonarr),
            self.jellyfin_status(),
            self.prowlarr_status(),
            self.qbittorrent_status(),
            self.dispatcharr_status(),
        );
        ServicesStatus {
            tmdb: settle(tmdb),
            radarr: settle(radarr),
            sonarr: settle(sonarr),
            jellyfin: settle(jellyfin),
            prowlarr: settle(prowlarr),
            qbittorrent: settle(qbittorrent),
            dispatcharr: settle(dispatcharr),
        }
    }

    async fn dispatcharr_status(&self) -> Result<ServiceStatus, ConnectionError> {
        let Some(client) = self.dispatcharr().await? else {
            return Ok(ServiceStatus::default());
        };
        let version = match client.version().await {
            Ok(version) => version.version,
            Err(e) => return Ok(checked(Err(e), None)),
        };
        // The count of films checks the key; the series are a nice-to-have.
        let movies = match client.count(MediaType::Movie).await {
            Ok(count) => count,
            Err(e) => return Ok(checked(Err(e), None)),
        };
        Ok(ServiceStatus {
            vod_movies: Some(movies),
            vod_series: client.count(MediaType::Tv).await.ok(),
            ..checked(Ok(Some(version)), None)
        })
    }

    async fn qbittorrent_status(&self) -> Result<ServiceStatus, ConnectionError> {
        let Some(client) = self.qbittorrent().await? else {
            return Ok(ServiceStatus::default());
        };
        Ok(checked(client.version().await.map(Some), None))
    }

    async fn prowlarr_status(&self) -> Result<ServiceStatus, ConnectionError> {
        let Some(Endpoint { url, secret: key, .. }) = self.settings.endpoint::<ProwlarrSettings>().await?
        else {
            return Ok(ServiceStatus::default());
        };
        let client = ProwlarrClient::new(self.http.clone(), &url, &key);
        Ok(checked(
            client.status().await.map(|status| Some(status.version)),
            None,
        ))
    }

    async fn tmdb_status(&self) -> Result<ServiceStatus, ConnectionError> {
        let Some(key) = self.settings.secret(secret_names::TMDB_API_KEY).await? else {
            return Ok(ServiceStatus::default());
        };
        let client = TmdbClient::new(self.http.clone(), &self.tmdb_base_url, &key);
        Ok(checked(client.check().await.map(|()| None), None))
    }

    async fn arr_status(&self, kind: ArrKind) -> Result<ServiceStatus, ConnectionError> {
        let target = self.arr_target(kind).await?;
        let (Some(url), Some(key)) = (&target.url, &target.api_key) else {
            return Ok(ServiceStatus::default());
        };
        let client = ArrClient::new(self.http.clone(), kind, url, key);
        let status = match client.status().await {
            Ok(s) => s,
            Err(e) => return Ok(checked(Err(e), None)),
        };
        // Free space is a nice-to-have: a failure here does not make the service down.
        let free_space_gb = match (&target.root_folder, client.root_folders().await) {
            (Some(path), Ok(folders)) => folders
                .into_iter()
                .find(|f| &f.path == path)
                .and_then(|f| f.free_space)
                .map(to_gb),
            _ => None,
        };
        Ok(checked(Ok(Some(status.version)), free_space_gb))
    }

    async fn jellyfin_status(&self) -> Result<ServiceStatus, ConnectionError> {
        let settings = self.settings.load::<JellyfinSettings>().await?;
        let token = self.settings.secret(secret_names::JELLYFIN_ACCESS_TOKEN).await?;
        let (Some(url), Some(token)) = (settings.url, token) else {
            return Ok(ServiceStatus {
                last_sync_at: settings.last_sync_at,
                ..Default::default()
            });
        };
        let client = JellyfinClient::new(self.http.clone(), &url, &self.server_id, Some(token));
        let result = match client.public_info().await {
            Ok(info) => client.check_token().await.map(|()| Some(info.version)),
            Err(e) => Err(e),
        };
        Ok(ServiceStatus {
            last_sync_at: settings.last_sync_at,
            ..checked(result, None)
        })
    }

    async fn arr_target(&self, kind: ArrKind) -> Result<ArrTarget, ConnectionError> {
        let (url, root_folder, secret) = match kind {
            ArrKind::Radarr => {
                let s = self.settings.load::<RadarrSettings>().await?;
                (s.url, s.root_folder_path, secret_names::RADARR_API_KEY)
            }
            ArrKind::Sonarr => {
                let s = self.settings.load::<SonarrSettings>().await?;
                (s.url, s.root_folder_path, secret_names::SONARR_API_KEY)
            }
        };
        Ok(ArrTarget {
            url,
            api_key: self.settings.secret(secret).await?,
            root_folder,
        })
    }

    async fn arr_client(&self, kind: ArrKind) -> Result<ArrClient, ConnectionError> {
        let target = self.arr_target(kind).await?;
        let what = match kind {
            ArrKind::Radarr => "Radarr",
            ArrKind::Sonarr => "Sonarr",
        };
        let (Some(url), Some(key)) = (target.url, target.api_key) else {
            return Err(ConnectionError::Missing(what));
        };
        Ok(ArrClient::new(self.http.clone(), kind, &url, &key))
    }
}

fn validated_url(raw: &str) -> Result<String, ConnectionError> {
    parse_http_url(raw).map_err(|reason| {
        ConnectionError::Settings(SettingsError::Validation {
            field: "url".into(),
            reason,
        })
    })?;
    Ok(raw.trim().trim_end_matches('/').to_owned())
}

/// The address to test and the secret to send it. The stored secret only ever goes to
/// the stored address: testing another address needs its secret in the same request.
fn target(
    url: Option<String>,
    secret: Option<String>,
    stored_url: Option<String>,
    stored_secret: Option<String>,
) -> (Option<String>, Option<String>) {
    match url {
        Some(url) => (Some(url), secret),
        None => (stored_url, secret.or(stored_secret)),
    }
}

fn missing(what: &str) -> ConnectionTest {
    ConnectionTest::failed("setting_missing", format!("{what} is not configured."))
}

fn to_gb(bytes: i64) -> u64 {
    u64::try_from(bytes).map_or(0, |bytes| bytes / BYTES_PER_GB)
}

/// A configured service after its check.
fn checked(result: Result<Option<String>, ConnectorError>, free_space_gb: Option<u64>) -> ServiceStatus {
    let now = Some(Utc::now());
    match result {
        Ok(version) => ServiceStatus {
            configured: true,
            reachable: Some(true),
            version,
            free_space_gb,
            error: None,
            checked_at: now,
            last_sync_at: None,
            vod_movies: None,
            vod_series: None,
        },
        Err(e) => ServiceStatus {
            configured: true,
            reachable: Some(false),
            error: Some(e.code()),
            checked_at: now,
            ..Default::default()
        },
    }
}

/// Settings that cannot be read are reported, not propagated: the status page must load.
fn settle(result: Result<ServiceStatus, ConnectionError>) -> ServiceStatus {
    result.unwrap_or_else(|e| {
        tracing::error!(error = %e, "could not check a service");
        ServiceStatus {
            error: Some("internal_error".into()),
            ..Default::default()
        }
    })
}
