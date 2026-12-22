//! OpenAPI description of the API, the source of the app's TypeScript types.
//! Written to `api/openapi.json` by `askarr openapi`; a test keeps that file current.

use utoipa::{
    Modify, OpenApi,
    openapi::security::{Http, HttpAuthScheme, SecurityScheme},
};

use super::{
    conversations, fiches, jellyfin, letterboxd, library, pairing, preferences, profiles, proposals,
    providers, reviews, settings, status, streaming, titles, watchlist,
};

#[derive(OpenApi)]
#[openapi(
    info(
        title = "Askarr API",
        description = "API between the Askarr app and its server. Every route except `/server`, `/health`, `POST /pairing` and `POST /session/jellyfin` needs a device token. A token belongs to a profile: the owner's holds the account, a member's only reaches their own records and conversations.",
        license(name = "MIT"),
    ),
    paths(
        pairing::server_info,
        pairing::health,
        pairing::pair,
        pairing::create_code,
        pairing::list_devices,
        pairing::rename_device,
        pairing::revoke_device,
        profiles::me,
        profiles::change_me,
        profiles::erase_me,
        profiles::link_jellyfin,
        profiles::invite_profile,
        profiles::new_invitation,
        profiles::people,
        preferences::get_preferences,
        preferences::put_preferences,
        streaming::get_streaming,
        streaming::put_streaming,
        streaming::countries,
        streaming::platforms,
        streaming::title_watch,
        letterboxd::followed,
        letterboxd::follow,
        letterboxd::unfollow,
        watchlist::get_watchlist,
        watchlist::keep,
        watchlist::drop_title,
        profiles::jellyfin_session,
        profiles::list_profiles,
        profiles::change_profile,
        profiles::remove_profile,
        profiles::restore_profile,
        settings::get_settings,
        settings::patch_section,
        settings::test_connection,
        settings::arr_options,
        settings::jellyfin_connect,
        settings::jellyfin_disconnect,
        status::server_status,
        titles::search,
        titles::shelf,
        titles::title_sources,
        titles::title_detail,
        titles::add_title,
        titles::preorder_season,
        titles::season,
        titles::take_episodes,
        titles::list_additions,
        conversations::list_conversations,
        conversations::create_conversation,
        conversations::get_conversation,
        conversations::delete_conversation,
        conversations::send_message,
        conversations::answer_invitation,
        conversations::pending_invitations,
        conversations::cancel_turn,
        conversations::start_review_interview,
        conversations::draft_review,
        proposals::get_proposal,
        proposals::confirm_proposal,
        proposals::dismiss_proposal,
        fiches::put_fiche,
        fiches::list_fiches,
        fiches::get_fiche,
        fiches::delete_fiche,
        library::list_library,
        library::sharing,
        jellyfin::sync,
        reviews::reindex,
        providers::models,
        providers::catalogue,
        providers::start_login,
        providers::login_state,
        providers::cancel_login,
        providers::finish_login,
        providers::logout,
    ),
    components(schemas(crate::error::ErrorBody)),
    modifiers(&DeviceToken),
    security(("deviceToken" = [])),
    tags(
        (name = "pairing", description = "Server identity, pairing, signing in, devices and profiles"),
        (name = "settings", description = "Settings and connections to the services"),
        (name = "server", description = "Server status and installation options"),
        (name = "titles", description = "Search, detail of a title, addition and its journal"),
        (name = "conversations", description = "Conversations with the agent and its proposals"),
        (name = "fiches", description = "Records: the rating and the review of a title"),
        (name = "library", description = "The titles Radarr and Sonarr hold"),
    )
)]
pub struct ApiDoc;

struct DeviceToken;

impl Modify for DeviceToken {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "deviceToken",
            SecurityScheme::Http(Http::new(HttpAuthScheme::Bearer)),
        );
    }
}

/// The description as pretty JSON with a final newline, as stored in the repository.
pub fn openapi_json() -> String {
    let mut doc = ApiDoc::openapi();
    doc.info.version = super::SERVER_VERSION.to_owned();
    let mut json = doc
        .to_pretty_json()
        .unwrap_or_else(|_| unreachable!("the OpenAPI document serializes"));
    json.push('\n');
    json
}
