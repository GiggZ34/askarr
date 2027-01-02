//! Everyday settings, edited from the app, and encrypted secrets.
//!
//! Each section is a typed struct stored as JSON under its key (docs/conception/
//! 04-donnees.md, "Réglages"). Secrets live in their own table, encrypted with the
//! master key; the API only ever says whether a secret is set.

use chrono::{DateTime, Utc};
use sea_orm::{EntityTrait, Set, sea_query::OnConflict};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use serde_json::{Map, Value};
use thiserror::Error;
use utoipa::ToSchema;

use crate::{
    config::parse_http_url,
    secrets::{CryptoError, MasterKey},
    store::{
        self, Db,
        entities::{secret, setting},
    },
};

/// Field that carries a section's secret in `PATCH /settings/{section}`.
pub const SECRET_FIELD: &str = "apiKey";
const MAX_SECRET_LEN: usize = 2048;
const MAX_PATH_LEN: usize = 1024;
/// One GB as Askarr counts it, sizes and free space alike: 1024³ bytes, as Radarr,
/// Sonarr and qBittorrent show them.
pub const BYTES_PER_GB: u64 = 1024 * 1024 * 1024;

pub mod secret_names {
    pub const TMDB_API_KEY: &str = "tmdb.api_key";
    pub const RADARR_API_KEY: &str = "radarr.api_key";
    pub const SONARR_API_KEY: &str = "sonarr.api_key";
    pub const JELLYFIN_ACCESS_TOKEN: &str = "jellyfin.access_token";
    pub const PROWLARR_API_KEY: &str = "prowlarr.api_key";
    pub const QBITTORRENT_PASSWORD: &str = "qbittorrent.password";
    pub const DISPATCHARR_API_KEY: &str = "dispatcharr.api_key";
    pub const CLAUDE_API_KEY: &str = "provider.claude.api_key";
    pub const OPENAI_API_KEY: &str = "provider.openai.api_key";
    pub const OPENROUTER_API_KEY: &str = "provider.openrouter.api_key";
}

#[derive(Debug, Error)]
pub enum SettingsError {
    #[error("{field}: {reason}")]
    Validation { field: String, reason: String },
    #[error("stored setting {0:?} is unreadable")]
    Corrupt(String),
    #[error(transparent)]
    Db(#[from] sea_orm::DbErr),
    #[error(transparent)]
    Crypto(#[from] CryptoError),
}

impl SettingsError {
    fn invalid(field: &str, reason: impl Into<String>) -> Self {
        Self::Validation {
            field: field.to_owned(),
            reason: reason.into(),
        }
    }
}

/// A settings section stored under [`Section::KEY`].
pub trait Section: Serialize + DeserializeOwned + Default + Clone + Send + Sync {
    const KEY: &'static str;
    /// Secret edited through the section's `apiKey` field, if any.
    const SECRET: Option<&'static str> = None;
    /// Fields `PATCH` may change. `None` means all of them.
    const PATCHABLE: Option<&'static [&'static str]> = None;

    /// Checks and normalizes the values (e.g. trims a trailing slash from a URL).
    fn check(self) -> Result<Self, SettingsError>;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Language {
    #[default]
    Fr,
    En,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct GeneralSettings {
    /// Language of the agent's answers.
    pub language: Language,
    /// Messages per day for each profile.
    #[schema(minimum = 1, maximum = 10000)]
    pub daily_message_limit: u32,
    /// Conversations idle this long are deleted. 0 keeps them forever.
    #[schema(maximum = 3650)]
    pub conversation_retention_days: u32,
    /// Unconfirmed proposals expire after this many days.
    #[schema(minimum = 1, maximum = 90)]
    pub proposal_ttl_days: u32,
}

impl Default for GeneralSettings {
    fn default() -> Self {
        Self {
            language: Language::Fr,
            daily_message_limit: 50,
            // Conversations are kept unless the owner asks for a purge.
            conversation_retention_days: 0,
            proposal_ttl_days: 7,
        }
    }
}

impl Section for GeneralSettings {
    const KEY: &'static str = "general";

    fn check(self) -> Result<Self, SettingsError> {
        in_range("dailyMessageLimit", self.daily_message_limit, 1, 10_000)?;
        in_range(
            "conversationRetentionDays",
            self.conversation_retention_days,
            0,
            3650,
        )?;
        in_range("proposalTtlDays", self.proposal_ttl_days, 1, 90)?;
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct TmdbSettings {
    /// TMDB language, e.g. `fr-FR`.
    #[schema(example = "fr-FR")]
    pub language: String,
    /// Two-letter country code, e.g. `FR`.
    #[schema(example = "FR")]
    pub region: String,
}

impl Default for TmdbSettings {
    fn default() -> Self {
        Self {
            language: "fr-FR".into(),
            region: "FR".into(),
        }
    }
}

impl Section for TmdbSettings {
    const KEY: &'static str = "tmdb";
    const SECRET: Option<&'static str> = Some(secret_names::TMDB_API_KEY);

    fn check(self) -> Result<Self, SettingsError> {
        let lang = self.language.as_bytes();
        let lang_ok = lang.len() == 5
            && lang[..2].iter().all(u8::is_ascii_lowercase)
            && lang[2] == b'-'
            && lang[3..].iter().all(u8::is_ascii_uppercase);
        if !lang_ok {
            return Err(SettingsError::invalid("language", "expected a tag such as fr-FR"));
        }
        if self.region.len() != 2 || !self.region.bytes().all(|b| b.is_ascii_uppercase()) {
            return Err(SettingsError::invalid(
                "region",
                "expected a country code such as FR",
            ));
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct RadarrSettings {
    #[schema(example = "http://media:7878")]
    pub url: Option<String>,
    pub quality_profile_id: Option<i32>,
    pub root_folder_path: Option<String>,
    /// Additions are refused below this much free space.
    pub min_free_space_gb: u32,
    /// Largest file Radarr may download for one film. Askarr writes it into Radarr, so
    /// it holds for every film there. `null` sets no limit.
    #[schema(minimum = 0.1, maximum = 1000)]
    pub max_movie_size_gb: Option<f64>,
}

impl Default for RadarrSettings {
    fn default() -> Self {
        Self {
            url: None,
            quality_profile_id: None,
            root_folder_path: None,
            min_free_space_gb: 50,
            max_movie_size_gb: None,
        }
    }
}

/// A service Askarr reaches at an address, with the secret of its section.
pub trait Reached: Section {
    fn url(&self) -> Option<&str>;
}

/// A service whose address and secret are both set.
pub struct Endpoint<S> {
    pub settings: S,
    pub url: String,
    pub secret: String,
}

impl Reached for RadarrSettings {
    fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }
}

impl Reached for SonarrSettings {
    fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }
}

impl Reached for ProwlarrSettings {
    fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }
}

impl Reached for QbittorrentSettings {
    fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }
}

impl Reached for DispatcharrSettings {
    fn url(&self) -> Option<&str> {
        self.url.as_deref()
    }
}

impl Section for RadarrSettings {
    const KEY: &'static str = "radarr";
    const SECRET: Option<&'static str> = Some(secret_names::RADARR_API_KEY);

    fn check(mut self) -> Result<Self, SettingsError> {
        self.url = check_url("url", self.url)?;
        self.root_folder_path = check_path("rootFolderPath", self.root_folder_path)?;
        check_profile("qualityProfileId", self.quality_profile_id)?;
        in_range("minFreeSpaceGb", self.min_free_space_gb, 0, 1_000_000)?;
        check_size("maxMovieSizeGb", self.max_movie_size_gb, 0.1)?;
        // The limit lives in Radarr: without an address there is none.
        if self.url.is_none() {
            self.max_movie_size_gb = None;
        }
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct SonarrSettings {
    #[schema(example = "http://media:8989")]
    pub url: Option<String>,
    pub quality_profile_id: Option<i32>,
    pub root_folder_path: Option<String>,
    /// Used for anime when set; otherwise `qualityProfileId`.
    pub anime_quality_profile_id: Option<i32>,
    /// Used for anime when set; otherwise `rootFolderPath`.
    pub anime_root_folder_path: Option<String>,
    pub min_free_space_gb: u32,
    /// Largest size Sonarr may download for one hour of episode. Askarr writes it into
    /// Sonarr, so it holds for every series there. `null` sets no limit.
    #[schema(minimum = 0.5, maximum = 1000)]
    pub max_size_per_hour_gb: Option<f64>,
}

impl Default for SonarrSettings {
    fn default() -> Self {
        Self {
            url: None,
            quality_profile_id: None,
            root_folder_path: None,
            anime_quality_profile_id: None,
            anime_root_folder_path: None,
            min_free_space_gb: 50,
            max_size_per_hour_gb: None,
        }
    }
}

impl Section for SonarrSettings {
    const KEY: &'static str = "sonarr";
    const SECRET: Option<&'static str> = Some(secret_names::SONARR_API_KEY);

    fn check(mut self) -> Result<Self, SettingsError> {
        self.url = check_url("url", self.url)?;
        self.root_folder_path = check_path("rootFolderPath", self.root_folder_path)?;
        self.anime_root_folder_path = check_path("animeRootFolderPath", self.anime_root_folder_path)?;
        check_profile("qualityProfileId", self.quality_profile_id)?;
        check_profile("animeQualityProfileId", self.anime_quality_profile_id)?;
        in_range("minFreeSpaceGb", self.min_free_space_gb, 0, 1_000_000)?;
        // Below, Sonarr's own minimum sizes leave no room for any quality.
        check_size("maxSizePerHourGb", self.max_size_per_hour_gb, 0.5)?;
        // The limit lives in Sonarr: without an address there is none.
        if self.url.is_none() {
            self.max_size_per_hour_gb = None;
        }
        Ok(self)
    }
}

/// Prowlarr, optional: it tells whether the indexers have a title before it is added.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ProwlarrSettings {
    #[schema(example = "http://media:9696")]
    pub url: Option<String>,
}

impl Section for ProwlarrSettings {
    const KEY: &'static str = "prowlarr";
    const SECRET: Option<&'static str> = Some(secret_names::PROWLARR_API_KEY);

    fn check(mut self) -> Result<Self, SettingsError> {
        self.url = check_url("url", self.url)?;
        Ok(self)
    }
}

/// Dispatcharr, optional: it tells which films and series are offered as video on demand.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct DispatcharrSettings {
    #[schema(example = "http://media:9191")]
    pub url: Option<String>,
}

impl Section for DispatcharrSettings {
    const KEY: &'static str = "dispatcharr";
    const SECRET: Option<&'static str> = Some(secret_names::DISPATCHARR_API_KEY);

    fn check(mut self) -> Result<Self, SettingsError> {
        self.url = check_url("url", self.url)?;
        Ok(self)
    }
}

/// qBittorrent, optional: it shows what is shared, and where sharing counts. It has no
/// key: the section's secret, sent as `apiKey` like the others, is its password.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct QbittorrentSettings {
    #[schema(example = "http://media:8080")]
    pub url: Option<String>,
    pub username: Option<String>,
}

impl Section for QbittorrentSettings {
    const KEY: &'static str = "qbittorrent";
    const SECRET: Option<&'static str> = Some(secret_names::QBITTORRENT_PASSWORD);

    fn check(mut self) -> Result<Self, SettingsError> {
        self.url = check_url("url", self.url)?;
        self.username = self
            .username
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty());
        if let Some(name) = &self.username
            && (name.len() > 128 || name.chars().any(char::is_control))
        {
            return Err(SettingsError::invalid("username", "invalid user name"));
        }
        Ok(self)
    }
}

/// Jellyfin is connected through `POST /connections/jellyfin/connect`; only the sync
/// interval is edited through `PATCH`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct JellyfinSettings {
    pub url: Option<String>,
    pub user_id: Option<String>,
    pub user_name: Option<String>,
    #[schema(minimum = 1, maximum = 168)]
    pub sync_interval_hours: u32,
    pub last_sync_at: Option<DateTime<Utc>>,
}

impl Default for JellyfinSettings {
    fn default() -> Self {
        Self {
            url: None,
            user_id: None,
            user_name: None,
            sync_interval_hours: 6,
            last_sync_at: None,
        }
    }
}

impl Section for JellyfinSettings {
    const KEY: &'static str = "jellyfin";
    const PATCHABLE: Option<&'static [&'static str]> = Some(&["syncIntervalHours"]);

    fn check(mut self) -> Result<Self, SettingsError> {
        self.url = check_url("url", self.url)?;
        in_range("syncIntervalHours", self.sync_interval_hours, 1, 168)?;
        Ok(self)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum ProviderId {
    Claude,
    Openai,
    Openrouter,
}

impl ProviderId {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderId::Claude => "claude",
            ProviderId::Openai => "openai",
            ProviderId::Openrouter => "openrouter",
        }
    }
}

/// How a provider is paid for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ProviderMode {
    /// The owner signed in with the provider's program, on the server.
    #[default]
    Subscription,
    /// A key stored in the settings and given to the program at each turn.
    ApiKey,
}

impl ProviderMode {
    pub fn as_str(self) -> &'static str {
        match self {
            ProviderMode::Subscription => "subscription",
            ProviderMode::ApiKey => "api_key",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct ClaudeSettings {
    pub mode: ProviderMode,
    /// Model of the conversations that do not name one.
    #[schema(example = "claude-opus-5-5")]
    pub default_model: String,
}

impl Default for ClaudeSettings {
    fn default() -> Self {
        Self {
            mode: ProviderMode::Subscription,
            default_model: "claude-opus-5-5".into(),
        }
    }
}

impl Section for ClaudeSettings {
    const KEY: &'static str = "provider.claude";
    const SECRET: Option<&'static str> = Some(secret_names::CLAUDE_API_KEY);

    fn check(mut self) -> Result<Self, SettingsError> {
        self.default_model = self.default_model.trim().to_owned();
        let model = &self.default_model;
        if model.is_empty() || model.len() > 64 || model.contains(char::is_whitespace) {
            return Err(SettingsError::invalid(
                "defaultModel",
                "expected a model name such as claude-opus-5-5",
            ));
        }
        Ok(self)
    }
}

/// How OpenAI is reached, through the Codex program.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct OpenAiSettings {
    pub mode: ProviderMode,
    /// Model of the conversations that do not name one. Empty: the one the program
    /// picks itself, which follows its versions.
    #[schema(example = "gpt-6.2-sol")]
    pub default_model: Option<String>,
}

impl Section for OpenAiSettings {
    const KEY: &'static str = "provider.openai";
    const SECRET: Option<&'static str> = Some(secret_names::OPENAI_API_KEY);

    fn check(mut self) -> Result<Self, SettingsError> {
        self.default_model = self
            .default_model
            .map(|model| model.trim().to_owned())
            .filter(|model| !model.is_empty());
        if let Some(model) = &self.default_model
            && (model.len() > 64 || model.contains(char::is_whitespace))
        {
            return Err(SettingsError::invalid(
                "defaultModel",
                "expected a model name such as gpt-6.2-sol",
            ));
        }
        Ok(self)
    }
}

/// The longest model name a conversation can keep.
pub const MAX_MODEL_CHARS: usize = 64;
/// How many of OpenRouter's models can be kept at once.
const MAX_KEPT_MODELS: usize = 20;

/// OpenRouter, reached directly with a key. It has hundreds of models: the owner keeps
/// a few, which the app then offers.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct OpenRouterSettings {
    /// The models kept, in the order the app shows them.
    #[schema(example = json!(["google/gemini-2.5-flash"]))]
    pub models: Vec<String>,
    /// Model of the conversations that do not name one: one of `models`. Set to the
    /// first of them when it is missing or no longer kept.
    pub default_model: Option<String>,
}

impl Section for OpenRouterSettings {
    const KEY: &'static str = "provider.openrouter";
    const SECRET: Option<&'static str> = Some(secret_names::OPENROUTER_API_KEY);

    fn check(mut self) -> Result<Self, SettingsError> {
        let mut kept: Vec<String> = Vec::new();
        for model in &self.models {
            let model = model.trim();
            if model.is_empty() || model.len() > MAX_MODEL_CHARS || model.contains(char::is_whitespace) {
                return Err(SettingsError::invalid(
                    "models",
                    "expected model names such as google/gemini-2.5-flash",
                ));
            }
            if !kept.iter().any(|known| known == model) {
                kept.push(model.to_owned());
            }
        }
        if kept.len() > MAX_KEPT_MODELS {
            return Err(SettingsError::invalid(
                "models",
                format!("expected at most {MAX_KEPT_MODELS} models"),
            ));
        }
        let default = self.default_model.as_deref().map(str::trim);
        self.default_model = match default {
            Some(model) if kept.iter().any(|known| known == model) => Some(model.to_owned()),
            _ => kept.first().cloned(),
        };
        self.models = kept;
        Ok(self)
    }
}

#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", default, deny_unknown_fields)]
pub struct AgentSettings {
    pub default_provider: Option<ProviderId>,
}

impl Section for AgentSettings {
    const KEY: &'static str = "agent";

    fn check(self) -> Result<Self, SettingsError> {
        Ok(self)
    }
}

fn in_range(field: &str, value: u32, min: u32, max: u32) -> Result<(), SettingsError> {
    if value < min || value > max {
        return Err(SettingsError::invalid(field, format!("expected {min} to {max}")));
    }
    Ok(())
}

/// The largest size limit accepted, in GB.
const MAX_SIZE_LIMIT_GB: f64 = 1000.0;

fn check_size(field: &str, size_gb: Option<f64>, min: f64) -> Result<(), SettingsError> {
    match size_gb {
        Some(size) if !(min..=MAX_SIZE_LIMIT_GB).contains(&size) => Err(SettingsError::invalid(
            field,
            format!("expected {min} to {MAX_SIZE_LIMIT_GB}"),
        )),
        _ => Ok(()),
    }
}

fn check_url(field: &str, url: Option<String>) -> Result<Option<String>, SettingsError> {
    let Some(raw) = url else { return Ok(None) };
    if raw.trim().is_empty() {
        return Ok(None);
    }
    parse_http_url(&raw).map_err(|reason| SettingsError::invalid(field, reason))?;
    Ok(Some(raw.trim().trim_end_matches('/').to_owned()))
}

fn check_path(field: &str, path: Option<String>) -> Result<Option<String>, SettingsError> {
    let Some(raw) = path else { return Ok(None) };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(None);
    }
    if trimmed.len() > MAX_PATH_LEN || trimmed.chars().any(char::is_control) {
        return Err(SettingsError::invalid(field, "invalid folder path"));
    }
    Ok(Some(trimmed.to_owned()))
}

fn check_profile(field: &str, id: Option<i32>) -> Result<(), SettingsError> {
    match id {
        Some(id) if id <= 0 => Err(SettingsError::invalid(field, "expected a positive id")),
        _ => Ok(()),
    }
}

/// JSON merge patch (RFC 7386): `null` removes a field, objects merge recursively.
fn merge(target: &mut Value, patch: &Value) {
    let Value::Object(patch) = patch else {
        *target = patch.clone();
        return;
    };
    if !target.is_object() {
        *target = Value::Object(Map::new());
    }
    if let Value::Object(target) = target {
        for (key, value) in patch {
            if value.is_null() {
                target.remove(key);
            } else {
                merge(target.entry(key.clone()).or_insert(Value::Null), value);
            }
        }
    }
}

/// What the `apiKey` field of a patch asks for.
enum SecretChange {
    Keep,
    Set(String),
    Clear,
}

#[derive(Clone)]
pub struct SettingsStore {
    db: Db,
    key: MasterKey,
}

impl SettingsStore {
    pub fn new(db: Db, key: MasterKey) -> Self {
        Self { db, key }
    }

    pub async fn load<S: Section>(&self) -> Result<S, SettingsError> {
        let Some(row) = setting::Entity::find_by_id(S::KEY).one(&self.db).await? else {
            return Ok(S::default());
        };
        let stored: Value =
            serde_json::from_str(&row.value).map_err(|_| SettingsError::Corrupt(S::KEY.into()))?;
        // Stored values over defaults, so fields added later get their default.
        let mut value =
            serde_json::to_value(S::default()).map_err(|_| SettingsError::Corrupt(S::KEY.into()))?;
        merge(&mut value, &stored);
        serde_json::from_value(value).map_err(|_| SettingsError::Corrupt(S::KEY.into()))
    }

    pub async fn save<S: Section>(&self, section: &S) -> Result<(), SettingsError> {
        let value = serde_json::to_string(section).map_err(|_| SettingsError::Corrupt(S::KEY.into()))?;
        setting::Entity::insert(setting::ActiveModel {
            key: Set(S::KEY.to_owned()),
            value: Set(value),
            updated_at: Set(store::now()),
        })
        .on_conflict(
            OnConflict::column(setting::Column::Key)
                .update_columns([setting::Column::Value, setting::Column::UpdatedAt])
                .to_owned(),
        )
        .exec(&self.db)
        .await?;
        Ok(())
    }

    /// Applies a JSON merge patch to a section. The section's secret, if any, is set by
    /// a string in `apiKey` and cleared by `null`.
    pub async fn patch<S: Section>(&self, patch: Value) -> Result<S, SettingsError> {
        let Value::Object(mut fields) = patch else {
            return Err(SettingsError::invalid("body", "expected a JSON object"));
        };
        let secret_change = match (S::SECRET, fields.remove(SECRET_FIELD)) {
            (_, None) => SecretChange::Keep,
            (None, Some(_)) => {
                return Err(SettingsError::invalid(SECRET_FIELD, "this section has no secret"));
            }
            (Some(_), Some(Value::Null)) => SecretChange::Clear,
            (Some(_), Some(Value::String(s))) => SecretChange::Set(check_secret(&s)?),
            (Some(_), Some(_)) => {
                return Err(SettingsError::invalid(SECRET_FIELD, "expected a string or null"));
            }
        };
        if let Some(allowed) = S::PATCHABLE
            && let Some(field) = fields.keys().find(|k| !allowed.contains(&k.as_str()))
        {
            return Err(SettingsError::invalid(field, "cannot be changed here"));
        }

        let before = self.load::<S>().await?;
        let mut value = serde_json::to_value(&before).map_err(|_| SettingsError::Corrupt(S::KEY.into()))?;
        merge(&mut value, &Value::Object(fields));
        let section: S =
            serde_json::from_value(value).map_err(|e| SettingsError::invalid("body", serde_message(&e)))?;
        let section = section.check()?;

        // A key belongs to an address: a new address without a new key drops the old
        // key, so it is never sent to a host it was not given for.
        let secret_change = match secret_change {
            SecretChange::Keep if url_of(&before) != url_of(&section) => SecretChange::Clear,
            other => other,
        };
        // Secret first: if it fails, the section is left unchanged.
        if let Some(name) = S::SECRET {
            match secret_change {
                SecretChange::Keep => {}
                SecretChange::Set(value) => self.set_secret(name, &value).await?,
                SecretChange::Clear => self.delete_secret(name).await?,
            }
        }
        self.save(&section).await?;
        Ok(section)
    }

    pub async fn secret(&self, name: &str) -> Result<Option<String>, SettingsError> {
        let Some(row) = secret::Entity::find_by_id(name).one(&self.db).await? else {
            return Ok(None);
        };
        let plain = self.key.decrypt(name, &row.nonce, &row.ciphertext)?;
        String::from_utf8(plain)
            .map(Some)
            .map_err(|_| SettingsError::Corrupt(name.into()))
    }

    /// The settings, address and secret of a service, when the address and the secret
    /// are both set.
    pub async fn endpoint<S: Reached>(&self) -> Result<Option<Endpoint<S>>, SettingsError> {
        let settings = self.load::<S>().await?;
        let Some(url) = settings.url().map(str::to_owned) else {
            return Ok(None);
        };
        let Some(name) = S::SECRET else {
            return Ok(None);
        };
        Ok(self.secret(name).await?.map(|secret| Endpoint {
            settings,
            url,
            secret,
        }))
    }

    /// Whether a service has its address and its secret, without reading the secret.
    pub async fn is_reachable<S: Reached>(&self) -> Result<bool, SettingsError> {
        let set = self.load::<S>().await?.url().is_some();
        Ok(match (set, S::SECRET) {
            (true, Some(name)) => self.secret_is_set(name).await?,
            _ => false,
        })
    }

    pub async fn secret_is_set(&self, name: &str) -> Result<bool, SettingsError> {
        Ok(secret::Entity::find_by_id(name).one(&self.db).await?.is_some())
    }

    pub async fn set_secret(&self, name: &str, value: &str) -> Result<(), SettingsError> {
        let encrypted = self.key.encrypt(name, value.as_bytes())?;
        secret::Entity::insert(secret::ActiveModel {
            key: Set(name.to_owned()),
            nonce: Set(encrypted.nonce),
            ciphertext: Set(encrypted.ciphertext),
            updated_at: Set(store::now()),
        })
        .on_conflict(
            OnConflict::column(secret::Column::Key)
                .update_columns([
                    secret::Column::Nonce,
                    secret::Column::Ciphertext,
                    secret::Column::UpdatedAt,
                ])
                .to_owned(),
        )
        .exec(&self.db)
        .await?;
        Ok(())
    }

    pub async fn delete_secret(&self, name: &str) -> Result<(), SettingsError> {
        secret::Entity::delete_by_id(name).exec(&self.db).await?;
        Ok(())
    }
}

/// The `url` field of a section, if it has one.
fn url_of<S: Serialize>(section: &S) -> Option<String> {
    serde_json::to_value(section)
        .ok()?
        .get("url")?
        .as_str()
        .map(str::to_owned)
}

fn check_secret(raw: &str) -> Result<String, SettingsError> {
    let value = raw.trim();
    if value.is_empty() {
        return Err(SettingsError::invalid(
            SECRET_FIELD,
            "empty; send null to remove it",
        ));
    }
    if value.len() > MAX_SECRET_LEN || value.chars().any(char::is_control) {
        return Err(SettingsError::invalid(SECRET_FIELD, "invalid value"));
    }
    Ok(value.to_owned())
}

/// Serde's message without the input value, which could hold user text.
pub(crate) fn serde_message(err: &serde_json::Error) -> String {
    let text = err.to_string();
    match text.find(" at line ") {
        Some(i) => text[..i].to_owned(),
        None => text,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn merge_patch_follows_rfc_7386() {
        let mut v = json!({ "a": 1, "b": { "c": 2, "d": 3 } });
        merge(&mut v, &json!({ "a": null, "b": { "c": 4 }, "e": 5 }));
        assert_eq!(v, json!({ "b": { "c": 4, "d": 3 }, "e": 5 }));
    }

    #[test]
    fn general_ranges() {
        let ok = GeneralSettings::default().check();
        assert!(ok.is_ok());
        let bad = GeneralSettings {
            daily_message_limit: 0,
            ..Default::default()
        };
        assert!(
            matches!(bad.check(), Err(SettingsError::Validation { field, .. }) if field == "dailyMessageLimit")
        );
    }

    #[test]
    fn urls_are_checked_and_normalized() {
        let s = RadarrSettings {
            url: Some(" http://media:7878/ ".into()),
            ..Default::default()
        }
        .check()
        .unwrap();
        assert_eq!(s.url.as_deref(), Some("http://media:7878"));
        let bad = RadarrSettings {
            url: Some("ftp://media".into()),
            ..Default::default()
        };
        assert!(bad.check().is_err());
        let empty = RadarrSettings {
            url: Some("  ".into()),
            ..Default::default()
        }
        .check()
        .unwrap();
        assert_eq!(empty.url, None);
    }

    #[test]
    fn tmdb_language_and_region() {
        assert!(TmdbSettings::default().check().is_ok());
        let bad = TmdbSettings {
            language: "french".into(),
            ..Default::default()
        };
        assert!(bad.check().is_err());
        let bad = TmdbSettings {
            region: "fr".into(),
            ..Default::default()
        };
        assert!(bad.check().is_err());
    }

    #[test]
    fn serde_message_drops_position() {
        let err = serde_json::from_str::<GeneralSettings>(r#"{"nope":1}"#).unwrap_err();
        let msg = serde_message(&err);
        assert!(msg.contains("unknown field `nope`"));
        assert!(!msg.contains("line"));
    }
}
