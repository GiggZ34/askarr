//! API tests for joining without Jellyfin: the owner creates a profile and gives its
//! person a code, and a profile can then be linked to a Jellyfin account, keeping what it
//! holds.

mod common;

use askarr::devfakes;
use axum::http::{Method, StatusCode};
use common::{APP_VERSION, Response, TestApp};
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const MEMBER: &str = "Camille";
const PASSWORD: &str = "her-password";

async fn invite(app: &TestApp, owner: &str, name: &str) -> Response {
    app.post("/api/v1/profiles", owner, json!({ "name": name })).await
}

/// Invites someone and pairs their phone with the code; returns the profile and token.
async fn join(app: &TestApp, owner: &str, name: &str) -> (Value, String) {
    let invited = invite(app, owner, name).await;
    assert_eq!(invited.status, StatusCode::OK, "{}", invited.text);
    let code = invited.body["code"]["code"].as_str().expect("code");
    assert!(
        invited.body["code"]["qrContent"]
            .as_str()
            .expect("qr")
            .starts_with("askarr://pair?")
    );
    let paired = app.pair_with(code, "Phone", "10.0.0.4").await;
    assert_eq!(paired.status, StatusCode::OK, "{}", paired.text);
    assert_eq!(paired.body["profile"]["name"], name);
    assert_eq!(paired.body["profile"]["role"], "member");
    (
        invited.body["profile"].clone(),
        paired.body["token"].as_str().expect("token").to_owned(),
    )
}

async fn jellyfin(app: &TestApp, owner: &str) {
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    let connected = app
        .post(
            "/api/v1/connections/jellyfin/connect",
            owner,
            json!({
                "url": app.fakes.jellyfin_url,
                "username": devfakes::JELLYFIN_USER,
                "password": devfakes::JELLYFIN_PASSWORD,
            }),
        )
        .await;
    assert_eq!(connected.status, StatusCode::OK, "{}", connected.text);
    app.fakes.jellyfin.add_member(MEMBER, PASSWORD);
}

async fn sign_in(app: &TestApp, username: &str) -> Response {
    app.call_from(
        Method::POST,
        "/api/v1/session/jellyfin",
        None,
        Some(json!({
            "username": username,
            "password": PASSWORD,
            "deviceName": "iPhone",
            "platform": "ios",
            "appVersion": APP_VERSION,
        })),
        "10.0.0.3",
    )
    .await
}

#[tokio::test]
async fn someone_joins_with_the_code_the_owner_gave() {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;

    let (profile, token) = join(&app, &owner, "Léo").await;
    let me = app.get("/api/v1/me", &token).await;
    assert_eq!(me.status, StatusCode::OK, "{}", me.text);
    assert_eq!(me.body["profile"]["id"], profile["id"]);
    assert_eq!(me.body["profile"]["name"], "Léo");
    assert_eq!(me.body["profile"]["role"], "member");
    assert_eq!(me.body["profile"]["jellyfin"], Value::Null);

    // The owner sees them, with their phone.
    let list = app.get("/api/v1/profiles", &owner).await;
    let leo = list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .find(|item| item["id"] == profile["id"])
        .expect("Léo listed");
    assert_eq!(leo["devices"], 1);

    // A member creates nobody, and a name is taken once.
    let refused = invite(&app, &token, "Noa").await;
    assert_eq!(refused.status, StatusCode::FORBIDDEN, "{}", refused.text);
    let taken = invite(&app, &owner, "léo").await;
    assert_eq!(taken.status, StatusCode::CONFLICT, "{}", taken.text);
    assert_eq!(taken.body["error"]["code"], "profile_name_taken");
    let empty = invite(&app, &owner, " ").await;
    assert_eq!(empty.status, StatusCode::BAD_REQUEST, "{}", empty.text);
}

#[tokio::test]
async fn a_new_code_replaces_the_last_and_a_removed_profile_cannot_join() {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    let invited = invite(&app, &owner, "Noa").await;
    let first = invited.body["code"]["code"].as_str().expect("code").to_owned();
    let id = invited.body["profile"]["id"].as_str().expect("id").to_owned();

    let again = app
        .post(&format!("/api/v1/profiles/{id}/invitation"), &owner, json!({}))
        .await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    let second = again.body["code"].as_str().expect("code").to_owned();
    let stale = app.pair_with(&first, "Phone", "10.0.0.5").await;
    assert_eq!(stale.status, StatusCode::BAD_REQUEST, "{}", stale.text);

    // Removed before using it: the code leads nowhere.
    let removed = app
        .call(
            Method::DELETE,
            &format!("/api/v1/profiles/{id}"),
            Some(&owner),
            None,
        )
        .await;
    assert_eq!(removed.status, StatusCode::NO_CONTENT, "{}", removed.text);
    let refused = app.pair_with(&second, "Phone", "10.0.0.6").await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{}", refused.text);

    // The owner's own profile gets no invitation.
    let me = app.get("/api/v1/me", &owner).await;
    let owner_id = me.body["profile"]["id"].as_str().expect("id");
    let own = app
        .post(
            &format!("/api/v1/profiles/{owner_id}/invitation"),
            &owner,
            json!({}),
        )
        .await;
    assert_eq!(own.status, StatusCode::BAD_REQUEST, "{}", own.text);
}

#[tokio::test]
async fn linking_jellyfin_keeps_what_the_profile_holds() {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    jellyfin(&app, &owner).await;
    let (profile, token) = join(&app, &owner, "Léo").await;

    // Léo rates a film before linking.
    let rated = app
        .call(
            Method::PUT,
            &format!("/api/v1/titles/movie/{MATRIX}/fiche"),
            Some(&token),
            Some(json!({ "rating": 9, "review": "Toujours aussi fort." })),
        )
        .await;
    assert_eq!(rated.status, StatusCode::OK, "{}", rated.text);
    let fiche_id = rated.body["id"].as_str().expect("id").to_owned();

    let wrong = app
        .post(
            "/api/v1/me/jellyfin",
            &token,
            json!({ "username": MEMBER, "password": "nope" }),
        )
        .await;
    assert_eq!(wrong.status, StatusCode::BAD_GATEWAY, "{}", wrong.text);

    let linked = app
        .post(
            "/api/v1/me/jellyfin",
            &token,
            json!({ "username": MEMBER, "password": PASSWORD }),
        )
        .await;
    assert_eq!(linked.status, StatusCode::OK, "{}", linked.text);
    assert_eq!(linked.body["name"], "Léo");
    assert_eq!(linked.body["jellyfin"], MEMBER);

    // The rating and review are still there.
    let title = app.get(&format!("/api/v1/titles/movie/{MATRIX}"), &token).await;
    assert_eq!(title.body["fiche"]["rating"], 9, "{}", title.text);
    let read = app.get(&format!("/api/v1/fiches/{fiche_id}"), &token).await;
    assert_eq!(read.body["review"], "Toujours aussi fort.", "{}", read.text);

    // Signing in with that Jellyfin account now leads to Léo's profile.
    let signed_in = sign_in(&app, MEMBER).await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.text);
    assert_eq!(signed_in.body["profile"]["id"], profile["id"]);
    assert_eq!(signed_in.body["profile"]["name"], "Léo");

    // Another profile cannot take the same account, nor the owner link one this way.
    let (_, noa) = join(&app, &owner, "Noa").await;
    let taken = app
        .post(
            "/api/v1/me/jellyfin",
            &noa,
            json!({ "username": MEMBER, "password": PASSWORD }),
        )
        .await;
    assert_eq!(taken.status, StatusCode::CONFLICT, "{}", taken.text);
    assert_eq!(taken.body["error"]["code"], "jellyfin_account_taken");
    let own = app
        .post(
            "/api/v1/me/jellyfin",
            &owner,
            json!({ "username": MEMBER, "password": PASSWORD }),
        )
        .await;
    assert_eq!(own.status, StatusCode::BAD_REQUEST, "{}", own.text);
}

#[tokio::test]
async fn a_jellyfin_sign_in_never_takes_a_name_already_used() {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    jellyfin(&app, &owner).await;
    let invited = invite(&app, &owner, MEMBER).await;
    assert_eq!(invited.status, StatusCode::OK, "{}", invited.text);

    let signed_in = sign_in(&app, MEMBER).await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.text);
    assert_ne!(signed_in.body["profile"]["id"], invited.body["profile"]["id"]);
    assert_eq!(signed_in.body["profile"]["name"], format!("{MEMBER} 2"));
    assert_eq!(signed_in.body["profile"]["jellyfin"], MEMBER);
}
