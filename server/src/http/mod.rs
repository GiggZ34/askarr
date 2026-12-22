//! HTTP API under `/api/v1` (docs/conception/05-api.md).

pub mod conversations;
mod errors;
pub mod extract;
pub mod fiches;
pub mod jellyfin;
pub mod letterboxd;
pub mod library;
pub mod openapi;
pub mod pairing;
pub mod preferences;
pub mod profiles;
pub mod proposals;
pub mod providers;
pub mod reviews;
pub mod settings;
pub mod status;
pub mod streaming;
pub mod titles;
pub mod watchlist;

use axum::http::{HeaderValue, header::CACHE_CONTROL};
use axum::{
    Router,
    extract::DefaultBodyLimit,
    middleware::{from_fn, from_fn_with_state},
    routing::{delete, get, patch, post, put},
};
use tower_http::{set_header::SetResponseHeaderLayer, trace::TraceLayer};

use crate::{app::AppState, error::ApiError};

pub const API_PREFIX: &str = "/api/v1";
pub const SERVER_VERSION: &str = env!("CARGO_PKG_VERSION");
/// Oldest app version this server accepts. Raised only for a breaking change.
pub const MIN_APP_VERSION: &str = "0.1.0";
const MAX_BODY_BYTES: usize = 64 * 1024;

/// Proof that an addition was asked by a tap of the user. Only the routes of this module
/// can create one, and `Library::add` requires it: no other code, and no tool given to a
/// model, can add a title (docs/conception/02-architecture.md, section 3).
pub struct UserAction(());

impl UserAction {
    fn tap() -> Self {
        Self(())
    }
}

/// Runs an addition to its end, even when the phone stops waiting for the answer. Left
/// to the request, the work would stop where it is when the phone hangs up: a title
/// sent to Radarr or Sonarr would miss from the journal, and a proposal would stay
/// taken for ever.
async fn to_the_end<T, F>(work: F) -> Result<T, ApiError>
where
    F: Future<Output = Result<T, ApiError>> + Send + 'static,
    T: Send + 'static,
{
    tokio::spawn(work)
        .await
        .unwrap_or_else(|_| Err(ApiError::internal()))
}

pub fn min_app_version() -> semver::Version {
    semver::Version::parse(MIN_APP_VERSION).unwrap_or_else(|_| unreachable!("valid constant"))
}

/// `askarr://pair?url=<address>&code=<code>`, the content of a pairing QR code.
pub fn pairing_link(address: &str, code: &str) -> String {
    let mut link = url::Url::parse("askarr://pair").unwrap_or_else(|_| unreachable!("valid constant"));
    link.query_pairs_mut()
        .append_pair("url", address)
        .append_pair("code", code);
    link.to_string()
}

pub fn router(state: AppState) -> Router {
    let public = Router::new()
        .route("/server", get(pairing::server_info))
        .route("/health", get(pairing::health))
        .route("/pairing", post(pairing::pair))
        .route("/session/jellyfin", post(profiles::jellyfin_session));

    // The account: connections, models, pairing codes and profiles are the owner's.
    let owner = Router::new()
        .route("/pairing/codes", post(pairing::create_code))
        .route("/settings/{section}", patch(settings::patch_section))
        .route("/connections/{service}/test", post(settings::test_connection))
        .route("/connections/{service}/options", get(settings::arr_options))
        .route("/connections/jellyfin/connect", post(settings::jellyfin_connect))
        .route("/connections/jellyfin", delete(settings::jellyfin_disconnect))
        .route("/providers/{provider}/catalogue", get(providers::catalogue))
        .route("/providers/{provider}/login/code", post(providers::finish_login))
        .route(
            "/providers/{provider}/login",
            get(providers::login_state)
                .post(providers::start_login)
                .delete(providers::cancel_login),
        )
        .route("/providers/{provider}/logout", post(providers::logout))
        .route("/rag/reindex", post(reviews::reindex))
        .route(
            "/profiles",
            get(profiles::list_profiles).post(profiles::invite_profile),
        )
        .route("/profiles/{id}/invitation", post(profiles::new_invitation))
        .route(
            "/profiles/{id}",
            patch(profiles::change_profile).delete(profiles::remove_profile),
        )
        .route("/profiles/{id}/restore", post(profiles::restore_profile))
        .route_layer(from_fn(extract::require_owner));

    let protected = Router::new()
        .route(
            "/me",
            get(profiles::me)
                .patch(profiles::change_me)
                .delete(profiles::erase_me),
        )
        .route("/people", get(profiles::people))
        .route("/me/jellyfin", post(profiles::link_jellyfin))
        .route(
            "/me/preferences",
            get(preferences::get_preferences).put(preferences::put_preferences),
        )
        .route(
            "/me/streaming",
            get(streaming::get_streaming).put(streaming::put_streaming),
        )
        .route("/streaming/countries", get(streaming::countries))
        .route(
            "/me/letterboxd",
            get(letterboxd::followed).post(letterboxd::follow),
        )
        .route("/me/letterboxd/{username}", delete(letterboxd::unfollow))
        .route("/me/watchlist", get(watchlist::get_watchlist))
        .route(
            "/me/watchlist/{media_type}/{tmdb_id}",
            put(watchlist::keep).delete(watchlist::drop_title),
        )
        .route("/streaming/platforms", get(streaming::platforms))
        .route("/devices", get(pairing::list_devices))
        .route(
            "/devices/{id}",
            patch(pairing::rename_device).delete(pairing::revoke_device),
        )
        .route("/settings", get(settings::get_settings))
        .route("/server/status", get(status::server_status))
        .route("/providers/{provider}/models", get(providers::models))
        .route("/titles/search", get(titles::search))
        .route("/titles/shelves/{shelf}", get(titles::shelf))
        .route("/titles/{media_type}/{tmdb_id}", get(titles::title_detail))
        .route("/titles/{media_type}/{tmdb_id}/fiche", put(fiches::put_fiche))
        .route(
            "/titles/{media_type}/{tmdb_id}/watch",
            get(streaming::title_watch),
        )
        .route(
            "/titles/{media_type}/{tmdb_id}/sources",
            get(titles::title_sources),
        )
        .route("/fiches", get(fiches::list_fiches))
        .route(
            "/fiches/{id}",
            get(fiches::get_fiche).delete(fiches::delete_fiche),
        )
        .route("/library", get(library::list_library))
        .route("/sharing", get(library::sharing))
        .route("/jellyfin/sync", post(jellyfin::sync))
        .route(
            "/library/additions",
            get(titles::list_additions).post(titles::add_title),
        )
        .route("/library/seasons", post(titles::preorder_season))
        .route("/library/episodes", post(titles::take_episodes))
        .route("/titles/tv/{tmdb_id}/seasons/{season}", get(titles::season))
        .route(
            "/conversations",
            get(conversations::list_conversations).post(conversations::create_conversation),
        )
        .route(
            "/conversations/{id}",
            get(conversations::get_conversation).delete(conversations::delete_conversation),
        )
        .route("/conversations/{id}/messages", post(conversations::send_message))
        .route(
            "/conversations/{id}/invitation",
            post(conversations::answer_invitation),
        )
        .route("/me/invitations", get(conversations::pending_invitations))
        .route("/conversations/{id}/cancel", post(conversations::cancel_turn))
        .route(
            "/conversations/{id}/review-draft",
            post(conversations::draft_review),
        )
        .route(
            "/titles/{media_type}/{tmdb_id}/review-interview",
            post(conversations::start_review_interview),
        )
        .route("/proposals/{id}", get(proposals::get_proposal))
        .route("/proposals/{id}/confirm", post(proposals::confirm_proposal))
        .route("/proposals/{id}/dismiss", post(proposals::dismiss_proposal))
        .merge(owner)
        // Added last, so that it runs first: the owner check reads what it sets.
        .route_layer(from_fn_with_state(state.clone(), extract::require_device));

    Router::new()
        .nest(API_PREFIX, public.merge(protected))
        .fallback(|| async { ApiError::not_found("Route") })
        .layer(from_fn(extract::check_app_version))
        .layer(DefaultBodyLimit::max(MAX_BODY_BYTES))
        // Answers carry tokens, settings and reviews: a proxy on the way must keep none.
        .layer(SetResponseHeaderLayer::if_not_present(
            CACHE_CONTROL,
            HeaderValue::from_static("no-store"),
        ))
        .layer(TraceLayer::new_for_http())
        .with_state(state)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairing_link_encodes_the_address() {
        assert_eq!(
            pairing_link("http://media:5056", "K7M2-9QXD"),
            "askarr://pair?url=http%3A%2F%2Fmedia%3A5056&code=K7M2-9QXD"
        );
    }
}
