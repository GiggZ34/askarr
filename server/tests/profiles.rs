//! API tests for profiles: the owner pairs with a code, the others sign in with their
//! Jellyfin account, and each one has their own records, conversations and additions.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::sync::Arc;

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes,
};
use axum::http::{Method, StatusCode};
use common::{APP_VERSION, Response, TestApp};
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const INCEPTION: i32 = 27_205;
const NOVEMBER: &str = "2026-11-20T21:00:00.0000000Z";

const MEMBER: &str = "Camille";
const PASSWORD: &str = "her-password";

/// A server with the owner's phone paired, every service set to the fakes, Jellyfin
/// linked to the owner's account, and one more account in that Jellyfin.
async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    let connected = app
        .post(
            "/api/v1/connections/jellyfin/connect",
            &owner,
            json!({
                "url": app.fakes.jellyfin_url,
                "username": devfakes::JELLYFIN_USER,
                "password": devfakes::JELLYFIN_PASSWORD,
            }),
        )
        .await;
    assert_eq!(connected.status, StatusCode::OK, "{}", connected.text);
    app.fakes.jellyfin.add_member(MEMBER, PASSWORD);
    (app, owner)
}

async fn sign_in(app: &TestApp, username: &str, password: &str, client_ip: &str) -> Response {
    app.call_from(
        Method::POST,
        "/api/v1/session/jellyfin",
        None,
        Some(json!({
            "username": username,
            "password": password,
            "deviceName": "iPhone",
            "platform": "ios",
            "appVersion": APP_VERSION,
        })),
        client_ip,
    )
    .await
}

/// Signs the member in and returns their token.
async fn member(app: &TestApp) -> String {
    let signed_in = sign_in(app, MEMBER, PASSWORD, "10.0.0.3").await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.text);
    signed_in.body["token"].as_str().expect("token").to_owned()
}

async fn rate(app: &TestApp, token: &str, tmdb_id: i32, rating: i32) -> Response {
    app.call(
        Method::PUT,
        &format!("/api/v1/titles/movie/{tmdb_id}/fiche"),
        Some(token),
        Some(json!({ "rating": rating })),
    )
    .await
}

/// Declares a profile as the owner's own, or takes that back.
async fn declare(app: &TestApp, token: &str, path: &str, own: bool) -> Response {
    app.call(
        Method::PATCH,
        path,
        Some(token),
        Some(json!({ "ownersOwn": own })),
    )
    .await
}

/// The record a profile has for a film, or `null`.
async fn fiche(app: &TestApp, token: &str, tmdb_id: i32) -> Value {
    let title = app.get(&format!("/api/v1/titles/movie/{tmdb_id}"), token).await;
    assert_eq!(title.status, StatusCode::OK, "{}", title.text);
    title.body["fiche"].clone()
}

#[tokio::test]
async fn a_phone_paired_with_a_code_is_the_owners() {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    let me = app.get("/api/v1/me", &owner).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.text);
    assert_eq!(me.body["profile"]["role"], "owner");
    assert_eq!(me.body["profile"]["id"], askarr::profiles::OWNER_PROFILE_ID);
    // No Jellyfin account linked yet: the profile has no name.
    assert_eq!(me.body["profile"]["name"], "");
    assert_eq!(me.body["device"]["name"], "Pixel");
    assert_eq!(me.body["device"]["current"], true);

    // Without Jellyfin, nobody else can sign in.
    let refused = sign_in(&app, MEMBER, PASSWORD, "10.0.0.3").await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["error"]["code"], "setting_missing");
}

#[tokio::test]
async fn an_owner_linked_before_profiles_takes_the_name_at_start() {
    let (app, owner) = ready().await;
    // As the migration leaves it: Jellyfin linked, the owner's profile without a name.
    let me = app.get("/api/v1/me", &owner).await;
    let owner_id = me.body["profile"]["id"].as_str().expect("id").to_owned();
    app.state.profiles.rename(&owner_id, "").await.expect("unnamed");
    let me = app.get("/api/v1/me", &owner).await;
    assert_eq!(me.body["profile"]["name"], "");

    // The server starts again on the same data.
    let again = askarr::app::AppState::build(app.state.config.clone(), app.fakes.tmdb_base_url.clone())
        .await
        .expect("second start");
    let me = app.get("/api/v1/me", &owner).await;
    assert_eq!(me.body["profile"]["name"], devfakes::JELLYFIN_USER);

    // A name already there is kept.
    again.profiles.rename(&owner_id, "Alex").await.expect("named");
    askarr::app::AppState::build(app.state.config.clone(), app.fakes.tmdb_base_url.clone())
        .await
        .expect("third start");
    let me = app.get("/api/v1/me", &owner).await;
    assert_eq!(me.body["profile"]["name"], "Alex");
}

#[tokio::test]
async fn a_person_signs_in_with_their_jellyfin_account() {
    let (app, owner) = ready().await;
    // The owner's profile took the name of the account they linked.
    let me = app.get("/api/v1/me", &owner).await;
    assert_eq!(me.body["profile"]["name"], devfakes::JELLYFIN_USER);

    // The name is taken as typed; the profile gets the one Jellyfin knows.
    let signed_in = sign_in(&app, "camille", PASSWORD, "10.0.0.3").await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.text);
    assert_eq!(signed_in.body["profile"]["role"], "member");
    assert_eq!(signed_in.body["profile"]["name"], MEMBER);
    assert_eq!(signed_in.body["device"]["profileName"], MEMBER);
    let token = signed_in.body["token"].as_str().expect("token");
    let me = app.get("/api/v1/me", token).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.text);
    assert_eq!(me.body["profile"]["id"], signed_in.body["profile"]["id"]);

    // A second phone joins the same profile.
    let again = sign_in(&app, MEMBER, PASSWORD, "10.0.0.4").await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    assert_eq!(again.body["profile"]["id"], signed_in.body["profile"]["id"]);
    assert_ne!(again.body["device"]["id"], signed_in.body["device"]["id"]);

    let wrong = sign_in(&app, MEMBER, "not-her-password", "10.0.0.5").await;
    assert_eq!(wrong.status, StatusCode::BAD_GATEWAY, "{}", wrong.text);
    assert_eq!(wrong.body["error"]["code"], "jellyfin_unauthorized");

    // The account the owner linked does not make a member: the owner pairs with a code.
    let owners = sign_in(
        &app,
        devfakes::JELLYFIN_USER,
        devfakes::JELLYFIN_PASSWORD,
        "10.0.0.6",
    )
    .await;
    assert_eq!(owners.status, StatusCode::FORBIDDEN, "{}", owners.text);
    assert_eq!(owners.body["error"]["code"], "owner_uses_pairing_code");
    // And the owner's own session at Jellyfin still works.
    let synced = app.post("/api/v1/jellyfin/sync", &owner, json!({})).await;
    assert_eq!(synced.status, StatusCode::OK, "{}", synced.text);

    let incomplete = app
        .call(
            Method::POST,
            "/api/v1/session/jellyfin",
            None,
            Some(json!({ "username": " ", "password": "x", "deviceName": "iPhone", "platform": "ios", "appVersion": APP_VERSION })),
        )
        .await;
    assert_eq!(incomplete.status, StatusCode::BAD_REQUEST, "{}", incomplete.text);
}

#[tokio::test]
async fn sign_in_attempts_are_limited_per_address() {
    let (app, _owner) = ready().await;
    for _ in 0..5 {
        let wrong = sign_in(&app, MEMBER, "guess", "10.0.0.9").await;
        assert_eq!(wrong.status, StatusCode::BAD_GATEWAY, "{}", wrong.text);
    }
    let blocked = sign_in(&app, MEMBER, PASSWORD, "10.0.0.9").await;
    assert_eq!(blocked.status, StatusCode::TOO_MANY_REQUESTS, "{}", blocked.text);
    assert_eq!(blocked.body["error"]["code"], "too_many_attempts");
}

#[tokio::test]
async fn each_profile_has_its_own_records_and_watch_history() {
    let (app, owner) = ready().await;
    app.fakes.jellyfin.member_movie(MEMBER, MATRIX, NOVEMBER);
    let her = member(&app).await;

    // Her history comes from her own Jellyfin account, and only goes to her.
    let synced = app.post("/api/v1/jellyfin/sync", &her, json!({})).await;
    assert_eq!(synced.status, StatusCode::OK, "{}", synced.text);
    assert_eq!(synced.body["created"], 1);
    assert_eq!(fiche(&app, &her, MATRIX).await["watchStatus"], "watched");
    assert_eq!(fiche(&app, &owner, MATRIX).await, Value::Null);

    // The same film, two ratings.
    assert_eq!(rate(&app, &owner, INCEPTION, 9).await.status, StatusCode::OK);
    assert_eq!(fiche(&app, &her, INCEPTION).await, Value::Null);
    let hers = rate(&app, &her, INCEPTION, 4).await;
    assert_eq!(hers.status, StatusCode::OK, "{}", hers.text);
    assert_eq!(fiche(&app, &owner, INCEPTION).await["rating"], 9);
    assert_eq!(fiche(&app, &her, INCEPTION).await["rating"], 4);

    // A record is only reached by its profile.
    let id = hers.body["id"].as_str().expect("id");
    let path = format!("/api/v1/fiches/{id}");
    assert_eq!(app.get(&path, &her).await.status, StatusCode::OK);
    assert_eq!(app.get(&path, &owner).await.status, StatusCode::NOT_FOUND);
    let deleted = app.call(Method::DELETE, &path, Some(&owner), None).await;
    assert_eq!(deleted.status, StatusCode::NOT_FOUND, "{}", deleted.text);
    let listed = app.get("/api/v1/fiches", &owner).await;
    assert_eq!(listed.body["items"].as_array().expect("items").len(), 1);
    let listed = app.get("/api/v1/fiches", &her).await;
    assert_eq!(listed.body["items"].as_array().expect("items").len(), 2);
}

#[tokio::test]
async fn the_library_is_shared_and_the_journal_says_who_added() {
    let (app, owner) = ready().await;
    let her = member(&app).await;
    let added = app
        .post(
            "/api/v1/library/additions",
            &her,
            json!({ "mediaType": "movie", "tmdbId": INCEPTION }),
        )
        .await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    assert_eq!(added.body["addedBy"], MEMBER);

    // The owner sees her addition in the journal, and the film in the library.
    let journal = app.get("/api/v1/library/additions", &owner).await;
    assert_eq!(journal.status, StatusCode::OK, "{}", journal.text);
    assert_eq!(journal.body["items"][0]["addedBy"], MEMBER);
    let title = app
        .get(&format!("/api/v1/titles/movie/{INCEPTION}"), &owner)
        .await;
    assert_ne!(title.body["library"]["status"], "absent", "{}", title.text);
}

#[tokio::test]
async fn conversations_belong_to_their_profile() {
    let (app, owner) = ready().await;
    let her = member(&app).await;
    let scenario = || Scenario {
        steps: vec![Step::Text("Oui.".into())],
    };

    // On the owner's subscription, a member gets no conversation.
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        scenario(),
    )));
    let reserved = app.post("/api/v1/conversations", &her, json!({})).await;
    assert_eq!(reserved.status, StatusCode::FORBIDDEN, "{}", reserved.text);
    assert_eq!(reserved.body["error"]["code"], "provider_reserved");
    let owners = app.post("/api/v1/conversations", &owner, json!({})).await;
    assert_eq!(owners.status, StatusCode::CREATED, "{}", owners.text);

    // Paid by use, the provider serves everyone.
    app.state.agent.register(Arc::new(
        FakeBackend::playing(app.state.tools.clone(), scenario()).paid_by_use(),
    ));
    let hers = app.post("/api/v1/conversations", &her, json!({})).await;
    assert_eq!(hers.status, StatusCode::CREATED, "{}", hers.text);
    let id = hers.body["id"].as_str().expect("id");

    let listed = app.get("/api/v1/conversations", &her).await;
    assert_eq!(listed.body["items"].as_array().expect("items").len(), 1);
    let listed = app.get("/api/v1/conversations", &owner).await;
    assert_eq!(listed.body["items"].as_array().expect("items").len(), 1);
    assert_ne!(listed.body["items"][0]["id"], id);

    // The owner reaches neither her conversation nor what it holds.
    let path = format!("/api/v1/conversations/{id}");
    assert_eq!(app.get(&path, &her).await.status, StatusCode::OK);
    assert_eq!(app.get(&path, &owner).await.status, StatusCode::NOT_FOUND);
    let sent = app
        .post(&format!("{path}/messages"), &owner, json!({ "text": "Bonjour" }))
        .await;
    assert_eq!(sent.status, StatusCode::NOT_FOUND, "{}", sent.text);
    let deleted = app.call(Method::DELETE, &path, Some(&owner), None).await;
    assert_eq!(deleted.status, StatusCode::NOT_FOUND, "{}", deleted.text);
    let sent = app
        .post(&format!("{path}/messages"), &her, json!({ "text": "Bonjour" }))
        .await;
    assert_eq!(sent.status, StatusCode::OK, "{}", sent.text);
}

#[tokio::test]
async fn a_profile_the_owner_declares_as_theirs_runs_on_their_subscriptions() {
    let (app, owner) = ready().await;
    let second = member(&app).await;
    // The only provider runs on the owner's subscription.
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario {
            steps: vec![Step::Text("Oui.".into())],
        },
    )));
    let me = app.get("/api/v1/me", &second).await;
    assert_eq!(me.body["profile"]["ownersOwn"], false);
    let id = me.body["profile"]["id"].as_str().expect("id").to_owned();
    let path = format!("/api/v1/profiles/{id}");
    let refused = app.post("/api/v1/conversations", &second, json!({})).await;
    assert_eq!(refused.body["error"]["code"], "provider_reserved");

    // Nobody declares themselves the owner.
    let alone = declare(&app, &second, &path, true).await;
    assert_eq!(alone.status, StatusCode::FORBIDDEN, "{}", alone.text);
    assert_eq!(alone.body["error"]["code"], "owner_only");

    let declared = declare(&app, &owner, &path, true).await;
    assert_eq!(declared.status, StatusCode::NO_CONTENT, "{}", declared.text);
    let me = app.get("/api/v1/me", &second).await;
    assert_eq!(me.body["profile"]["ownersOwn"], true);
    assert_eq!(me.body["profile"]["role"], "member");
    let listed = app.get("/api/v1/profiles", &owner).await;
    let items = listed.body["items"].as_array().expect("items");
    assert_eq!(
        items[0]["ownersOwn"], false,
        "the owner's profile needs no declaration"
    );
    assert_eq!(items[1]["ownersOwn"], true);

    // The subscription now answers this profile, in a conversation that stays its own.
    let created = app.post("/api/v1/conversations", &second, json!({})).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let conversation = format!(
        "/api/v1/conversations/{}",
        created.body["id"].as_str().expect("id")
    );
    let said = app
        .post(
            &format!("{conversation}/messages"),
            &second,
            json!({ "text": "Bonjour" }),
        )
        .await;
    assert_eq!(said.status, StatusCode::OK, "{}", said.text);
    assert!(said.text.contains("message.completed"), "{}", said.text);
    assert_eq!(app.get(&conversation, &owner).await.status, StatusCode::NOT_FOUND);
    // The account itself stays with the owner's profile.
    let settings = app
        .call(
            Method::PATCH,
            "/api/v1/settings/general",
            Some(&second),
            Some(json!({ "language": "en" })),
        )
        .await;
    assert_eq!(settings.body["error"]["code"], "owner_only");

    // Taken back: the conversation is still there, and answers no more.
    let undone = declare(&app, &owner, &path, false).await;
    assert_eq!(undone.status, StatusCode::NO_CONTENT, "{}", undone.text);
    let said = app
        .post(
            &format!("{conversation}/messages"),
            &second,
            json!({ "text": "Encore ?" }),
        )
        .await;
    assert_eq!(said.status, StatusCode::FORBIDDEN, "{}", said.text);
    assert_eq!(said.body["error"]["code"], "provider_reserved");

    // Not for the owner's profile, nor for one that does not exist.
    let owners = format!("/api/v1/profiles/{}", askarr::profiles::OWNER_PROFILE_ID);
    let own = app
        .call(
            Method::PATCH,
            &owners,
            Some(&owner),
            Some(json!({ "ownersOwn": true })),
        )
        .await;
    assert_eq!(own.status, StatusCode::BAD_REQUEST, "{}", own.text);
    let unknown = app
        .call(
            Method::PATCH,
            "/api/v1/profiles/nobody",
            Some(&owner),
            Some(json!({ "ownersOwn": true })),
        )
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{}", unknown.text);
}

#[tokio::test]
async fn a_member_reads_which_services_are_set_not_where() {
    let (app, owner) = ready().await;
    let her = member(&app).await;

    let full = app.get("/api/v1/settings", &owner).await;
    assert_eq!(full.status, StatusCode::OK, "{}", full.text);
    assert_ne!(full.body["radarr"]["url"], "hidden");
    assert!(full.body["jellyfin"]["userName"].is_string(), "{}", full.text);

    let seen = app.get("/api/v1/settings", &her).await;
    assert_eq!(seen.status, StatusCode::OK, "{}", seen.text);
    for service in ["radarr", "sonarr", "prowlarr", "qbittorrent", "jellyfin"] {
        assert_eq!(seen.body[service]["url"], "hidden", "{service}: {}", seen.text);
    }
    assert_eq!(seen.body["radarr"]["rootFolderPath"], Value::Null);
    assert_eq!(seen.body["sonarr"]["rootFolderPath"], Value::Null);
    assert_eq!(seen.body["qbittorrent"]["username"], Value::Null);
    assert_eq!(seen.body["jellyfin"]["userId"], Value::Null);
    assert_eq!(seen.body["jellyfin"]["userName"], Value::Null);
    // Whether each one is set still shows.
    assert_eq!(seen.body["radarr"]["apiKey"], full.body["radarr"]["apiKey"]);
}

#[tokio::test]
async fn a_member_whose_jellyfin_account_is_gone_loses_askarr() {
    for gone in ["removed", "disabled", "signed out"] {
        let (app, _owner) = ready().await;
        let her = member(&app).await;
        assert_eq!(app.get("/api/v1/me", &her).await.status, StatusCode::OK);
        match gone {
            "removed" => app.fakes.jellyfin.remove_member(MEMBER),
            "disabled" => app.fakes.jellyfin.disable_member(MEMBER),
            _ => app.fakes.jellyfin.end_member_session(MEMBER),
        }
        // The next reading of her history finds out.
        app.post("/api/v1/jellyfin/sync", &her, json!({})).await;
        let after = app.get("/api/v1/me", &her).await;
        if gone == "signed out" {
            // Only her session ended: she signs in again, her phone stays paired.
            assert_eq!(after.status, StatusCode::OK, "{gone}: {}", after.text);
        } else {
            assert_eq!(after.status, StatusCode::UNAUTHORIZED, "{gone}: {}", after.text);
        }
    }
}

#[tokio::test]
async fn the_account_is_the_owners_alone() {
    let (app, owner) = ready().await;
    let her = member(&app).await;

    for (method, path, body) in [
        (Method::POST, "/api/v1/pairing/codes", None),
        (
            Method::PATCH,
            "/api/v1/settings/general",
            Some(json!({ "language": "en" })),
        ),
        (Method::POST, "/api/v1/connections/radarr/test", Some(json!({}))),
        (Method::DELETE, "/api/v1/connections/jellyfin", None),
        (Method::POST, "/api/v1/providers/claude/logout", Some(json!({}))),
        (Method::GET, "/api/v1/profiles", None),
    ] {
        let refused = app.call(method.clone(), path, Some(&her), body).await;
        assert_eq!(
            refused.status,
            StatusCode::FORBIDDEN,
            "{method} {path}: {}",
            refused.text
        );
        assert_eq!(refused.body["error"]["code"], "owner_only", "{method} {path}");
    }
    // What she needs to use the app stays readable.
    for path in ["/api/v1/settings", "/api/v1/server/status", "/api/v1/library"] {
        assert_eq!(app.get(path, &her).await.status, StatusCode::OK, "{path}");
    }

    // She sees and manages her own devices; the owner sees them all.
    let hers = app.get("/api/v1/devices", &her).await;
    let hers = hers.body["items"].as_array().expect("items").clone();
    assert_eq!(hers.len(), 1);
    assert_eq!(hers[0]["profileName"], MEMBER);
    let all = app.get("/api/v1/devices", &owner).await;
    let all = all.body["items"].as_array().expect("items").clone();
    assert_eq!(all.len(), 2);
    let owners = all
        .iter()
        .find(|device| device["profileName"] != MEMBER)
        .expect("the owner's device");
    let path = format!("/api/v1/devices/{}", owners["id"].as_str().expect("id"));
    let revoked = app.call(Method::DELETE, &path, Some(&her), None).await;
    assert_eq!(revoked.status, StatusCode::NOT_FOUND, "{}", revoked.text);
    assert_eq!(app.get("/api/v1/me", &owner).await.status, StatusCode::OK);
}

#[tokio::test]
async fn the_owner_removes_and_restores_a_profile() {
    let (app, owner) = ready().await;
    let her = member(&app).await;
    assert_eq!(rate(&app, &her, INCEPTION, 7).await.status, StatusCode::OK);

    let profiles = app.get("/api/v1/profiles", &owner).await;
    assert_eq!(profiles.status, StatusCode::OK, "{}", profiles.text);
    let items = profiles.body["items"].as_array().expect("items");
    assert_eq!(items.len(), 2);
    assert_eq!(items[0]["role"], "owner");
    assert_eq!(items[0]["devices"], 1);
    assert_eq!(items[1]["name"], MEMBER);
    assert_eq!(items[1]["devices"], 1);
    let id = items[1]["id"].as_str().expect("id").to_owned();
    let path = format!("/api/v1/profiles/{id}");

    let removed = app.call(Method::DELETE, &path, Some(&owner), None).await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.text);
    // Her phone stops working at once, and her account cannot sign in.
    assert_eq!(app.get("/api/v1/me", &her).await.status, StatusCode::UNAUTHORIZED);
    let refused = sign_in(&app, MEMBER, PASSWORD, "10.0.0.7").await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
    assert_eq!(refused.body["error"]["code"], "profile_removed");
    let profiles = app.get("/api/v1/profiles", &owner).await;
    assert_eq!(profiles.body["items"][1]["removed"], true);
    assert_eq!(profiles.body["items"][1]["devices"], 0);

    let restored = app.post(&format!("{path}/restore"), &owner, json!({})).await;
    assert_eq!(restored.status, StatusCode::NO_CONTENT, "{}", restored.text);
    // She signs in again and finds her records.
    let her = member(&app).await;
    assert_eq!(fiche(&app, &her, INCEPTION).await["rating"], 7);

    // The owner's profile stays.
    let owners = format!("/api/v1/profiles/{}", askarr::profiles::OWNER_PROFILE_ID);
    let kept = app.call(Method::DELETE, &owners, Some(&owner), None).await;
    assert_eq!(kept.status, StatusCode::BAD_REQUEST, "{}", kept.text);
    let unknown = app
        .call(Method::DELETE, "/api/v1/profiles/nobody", Some(&owner), None)
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{}", unknown.text);
}

#[tokio::test]
async fn a_name_is_chosen_kept_and_never_shared() {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;

    // The first step of the assistant: the owner gives their name.
    let named = app
        .patch("/api/v1/me", &owner, json!({ "name": "  Alex " }))
        .await;
    assert_eq!(named.status, StatusCode::OK, "{}", named.text);
    assert_eq!(named.body["name"], "Alex");
    let empty = app.patch("/api/v1/me", &owner, json!({ "name": "  " })).await;
    assert_eq!(empty.status, StatusCode::BAD_REQUEST, "{}", empty.text);

    // Linking Jellyfin afterwards keeps the name they chose.
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    let connected = app
        .post(
            "/api/v1/connections/jellyfin/connect",
            &owner,
            json!({
                "url": app.fakes.jellyfin_url,
                "username": devfakes::JELLYFIN_USER,
                "password": devfakes::JELLYFIN_PASSWORD,
            }),
        )
        .await;
    assert_eq!(connected.status, StatusCode::OK, "{}", connected.text);
    let me = app.get("/api/v1/me", &owner).await;
    assert_eq!(me.body["profile"]["name"], "Alex");

    // A member cannot take a name already used, whatever its case.
    app.fakes.jellyfin.add_member(MEMBER, PASSWORD);
    let camille = member(&app).await;
    let taken = app.patch("/api/v1/me", &camille, json!({ "name": "alex" })).await;
    assert_eq!(taken.status, StatusCode::CONFLICT, "{}", taken.text);
    assert_eq!(taken.body["error"]["code"], "profile_name_taken");
    let renamed = app.patch("/api/v1/me", &camille, json!({ "name": "Cam" })).await;
    assert_eq!(renamed.status, StatusCode::OK, "{}", renamed.text);
}
