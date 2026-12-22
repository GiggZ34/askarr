//! How the errors of the domain become API errors: one place for every status and
//! code the routes answer with.

use axum::http::StatusCode;
use serde_json::json;

use crate::{
    additions::AdditionError,
    auth::AuthError,
    catalog::CatalogError,
    connections::ConnectionError,
    connectors::{ConnectorError, embeddings::EmbedError},
    error::ApiError,
    fiches::FicheError,
    jellyfin_import::ImportError,
    letterboxd::LetterboxdError,
    library::AddError,
    preferences::PreferencesError,
    profiles::ProfileError,
    reviews_index::IndexError,
    settings::SettingsError,
    sources::SourcesError,
    streaming::StreamingError,
    watchlist::WatchlistError,
};

impl From<AuthError> for ApiError {
    fn from(err: AuthError) -> Self {
        match err {
            AuthError::InvalidCode => ApiError::new(
                StatusCode::BAD_REQUEST,
                "pairing_code_invalid",
                "The pairing code is invalid, expired or already used.",
            ),
            AuthError::TooManyAttempts => ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "too_many_attempts",
                "Too many pairing attempts; wait a minute.",
            ),
            AuthError::Invalid { field, reason } => ApiError::validation(field, reason),
            AuthError::DeviceNotFound => ApiError::not_found("Device"),
            AuthError::Db(e) => e.into(),
        }
    }
}

impl From<ProfileError> for ApiError {
    fn from(err: ProfileError) -> Self {
        match err {
            ProfileError::NotFound => ApiError::not_found("Profile"),
            ProfileError::Removed => ApiError::new(
                StatusCode::FORBIDDEN,
                "profile_removed",
                "This profile was removed by the owner of the installation.",
            ),
            ProfileError::Owner => {
                ApiError::validation("id", "the owner's profile cannot be changed this way")
            }
            ProfileError::NameTaken => ApiError::new(
                StatusCode::CONFLICT,
                "profile_name_taken",
                "Another profile already has this name.",
            ),
            ProfileError::JellyfinTaken => ApiError::new(
                StatusCode::CONFLICT,
                "jellyfin_account_taken",
                "This Jellyfin account is already linked to another profile.",
            ),
            ProfileError::AlreadyLinked => ApiError::new(
                StatusCode::CONFLICT,
                "jellyfin_already_linked",
                "This profile is already linked to a Jellyfin account.",
            ),
            ProfileError::Db(e) => e.into(),
        }
    }
}

impl From<SettingsError> for ApiError {
    fn from(err: SettingsError) -> Self {
        match err {
            SettingsError::Validation { field, reason } => ApiError::validation(&field, reason),
            SettingsError::Db(e) => e.into(),
            SettingsError::Crypto(e) => e.into(),
            SettingsError::Corrupt(key) => {
                tracing::error!(key, "stored setting is unreadable");
                ApiError::internal()
            }
        }
    }
}

impl From<ConnectionError> for ApiError {
    fn from(err: ConnectionError) -> Self {
        match err {
            ConnectionError::Settings(e) => e.into(),
            ConnectionError::Missing(what) => ApiError::setting_missing(what),
            ConnectionError::Connector(e) => e.into(),
        }
    }
}

impl From<ConnectorError> for ApiError {
    fn from(err: ConnectorError) -> Self {
        ApiError::new(StatusCode::BAD_GATEWAY, err.code(), err.to_string())
    }
}

impl From<CatalogError> for ApiError {
    fn from(err: CatalogError) -> Self {
        match err {
            CatalogError::MissingKey => ApiError::setting_missing("TMDB key"),
            CatalogError::NotFound => ApiError::not_found("Title"),
            CatalogError::UnknownGenre { .. } => ApiError::validation("genres", err.to_string()),
            CatalogError::Connector(e) => e.into(),
            CatalogError::Settings(e) => e.into(),
            CatalogError::Db(e) => e.into(),
        }
    }
}

impl From<AddError> for ApiError {
    fn from(err: AddError) -> Self {
        match err {
            AddError::SettingMissing(what) => ApiError::setting_missing(&what),
            AddError::AlreadyInLibrary => ApiError::new(
                StatusCode::CONFLICT,
                "already_in_library",
                "This title is already in the library.",
            ),
            AddError::NotEnoughDiskSpace { free_gb, min_gb } => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "not_enough_disk_space",
                err.to_string(),
            )
            .with_details(json!({ "freeSpaceGb": free_gb, "minFreeSpaceGb": min_gb })),
            AddError::SeasonUnknown => ApiError::new(
                StatusCode::CONFLICT,
                "season_not_known",
                "Sonarr does not know this season of the series yet.",
            ),
            AddError::EpisodeUnknown => ApiError::new(
                StatusCode::CONFLICT,
                "episode_not_known",
                "Sonarr does not know this episode of the series.",
            ),
            AddError::EpisodeNumberedOtherwise => ApiError::new(
                StatusCode::CONFLICT,
                "episode_numbered_otherwise",
                "Sonarr numbers the episodes of this series otherwise: this one cannot be asked for by its number.",
            ),
            AddError::SeriesPaused => ApiError::new(
                StatusCode::CONFLICT,
                "series_not_monitored",
                "The series is paused in Sonarr.",
            ),
            AddError::NoIdentifiedRelease => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "no_identified_source",
                "Another film has this name and this year, and no release says which one it is.",
            ),
            AddError::Connector(e) => e.into(),
            AddError::Settings(e) => e.into(),
        }
    }
}

impl From<AdditionError> for ApiError {
    fn from(err: AdditionError) -> Self {
        let conflict = |code: &str, message: &str| ApiError::new(StatusCode::CONFLICT, code, message);
        match err {
            AdditionError::NoSource {
                found,
                under_limit,
                limit_gb,
            } => ApiError::new(
                StatusCode::UNPROCESSABLE_ENTITY,
                "no_source",
                "The indexers have nothing to download for this title.",
            )
            .with_details(json!({
                "found": found,
                "underLimit": under_limit,
                "limitGb": limit_gb,
            })),
            AdditionError::UnknownProposal => ApiError::not_found("Proposal"),
            AdditionError::ProposalExpired => {
                conflict("proposal_expired", "This proposal is too old to be confirmed.")
            }
            AdditionError::ProposalNotOpen => {
                conflict("proposal_not_open", "This proposal was already handled.")
            }
            AdditionError::UnreadableTitle => ApiError::internal(),
            AdditionError::SeasonNotUpcoming => ApiError::new(
                StatusCode::CONFLICT,
                "season_not_upcoming",
                "Only a season still to come can be pre-ordered.",
            ),
            AdditionError::Add(e) => e.into(),
            AdditionError::Catalog(e) => e.into(),
            AdditionError::Db(e) => e.into(),
        }
    }
}

impl From<PreferencesError> for ApiError {
    fn from(err: PreferencesError) -> Self {
        match err {
            PreferencesError::Invalid { field, reason } => ApiError::validation(field, reason),
            PreferencesError::Db(e) => e.into(),
        }
    }
}

impl From<StreamingError> for ApiError {
    fn from(err: StreamingError) -> Self {
        match err {
            StreamingError::Invalid { field, reason } => ApiError::validation(field, reason),
            StreamingError::Catalog(e) => e.into(),
            StreamingError::Settings(e) => e.into(),
            StreamingError::Db(e) => e.into(),
        }
    }
}

impl From<WatchlistError> for ApiError {
    fn from(err: WatchlistError) -> Self {
        match err {
            WatchlistError::Full => ApiError::new(StatusCode::CONFLICT, "watchlist_full", err.to_string()),
            WatchlistError::Catalog(e) => e.into(),
            WatchlistError::Db(e) => e.into(),
        }
    }
}

impl From<LetterboxdError> for ApiError {
    fn from(err: LetterboxdError) -> Self {
        match err {
            LetterboxdError::InvalidUsername => ApiError::validation("username", err.to_string()),
            LetterboxdError::UnknownUser => {
                ApiError::new(StatusCode::NOT_FOUND, "letterboxd_user_unknown", err.to_string())
            }
            LetterboxdError::TooMany => {
                ApiError::new(StatusCode::CONFLICT, "letterboxd_too_many", err.to_string())
            }
            LetterboxdError::Unreachable(_) => {
                ApiError::new(StatusCode::BAD_GATEWAY, "letterboxd_unreachable", err.to_string())
            }
            LetterboxdError::Db(e) => e.into(),
        }
    }
}

impl From<IndexError> for ApiError {
    fn from(err: IndexError) -> Self {
        match err {
            IndexError::Embed(e) => e.into(),
            IndexError::Store(message) => {
                tracing::error!(error = message, "the review index failed");
                ApiError::internal()
            }
        }
    }
}

impl From<ImportError> for ApiError {
    fn from(err: ImportError) -> Self {
        match err {
            ImportError::NotConnected => ApiError::setting_missing("Jellyfin connection"),
            ImportError::Connector(e) => e.into(),
            ImportError::Settings(e) => e.into(),
            ImportError::Db(e) => e.into(),
        }
    }
}

impl From<FicheError> for ApiError {
    fn from(err: FicheError) -> Self {
        match err {
            FicheError::NotFound => ApiError::not_found("Record"),
            FicheError::Invalid { field, reason } => ApiError::validation(field, reason),
            FicheError::Catalog(e) => e.into(),
            FicheError::Db(e) => e.into(),
        }
    }
}

impl From<EmbedError> for ApiError {
    fn from(err: EmbedError) -> Self {
        ApiError::new(StatusCode::BAD_GATEWAY, err.code(), err.to_string())
    }
}

impl From<SourcesError> for ApiError {
    fn from(err: SourcesError) -> Self {
        match err {
            SourcesError::Settings(e) => e.into(),
            SourcesError::Connector(e) => e.into(),
        }
    }
}
