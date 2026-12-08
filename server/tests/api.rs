//! API tests for step 1: pairing, devices, settings, connections, server status.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use askarr::{
    devfakes,
    store::entities::{pairing_code, secret},
};
use axum::http::{Method, StatusCode};
use common::TestApp;
use sea_orm::{ActiveModelTrait, EntityTrait, IntoActiveModel, Set};
use serde_json::{Value, json};

#[tokio::test]
async fn server_and_health_need_no_token() {
    let app = TestApp::new().await;
    let server = app.call(Method::GET, "/api/v1/server", None, None).await;
    assert_eq!(server.status, StatusCode::OK);
    assert_eq!(server.body["serverId"], json!(app.state.server_id));
    assert!(server.body["minAppVersion"].is_string());

    let health = app.call(Method::GET, "/api/v1/health", None, None).await;
    assert_eq!(health.status, StatusCode::OK);
    assert_eq!(health.body["database"], "ok");
}

#[tokio::test]
async fn the_server_proves_who_it_is_with_the_key_given_at_pairing() {
    use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD};
    use ring::signature::{ED25519, UnparsedPublicKey};

    let app = TestApp::new().await;
    let code = app.state.auth.create_code("test").await.expect("code");
    let paired = app.pair_with(&code.code, "Pixel", "10.0.0.2").await;
    assert_eq!(paired.status, StatusCode::OK, "{}", paired.text);
    let key = paired.body["server"]["identityKey"]
        .as_str()
        .expect("key")
        .to_owned();

    let challenge = "aZ09-_challenge-from-the-phone";
    let answer = app
        .call(
            Method::GET,
            &format!("/api/v1/server?challenge={challenge}"),
            None,
            None,
        )
        .await;
    assert_eq!(answer.status, StatusCode::OK, "{}", answer.text);
    assert_eq!(answer.body["identityKey"], key.as_str());
    let proof = URL_SAFE_NO_PAD
        .decode(answer.body["proof"].as_str().expect("proof"))
        .expect("base64url");
    let public = UnparsedPublicKey::new(&ED25519, URL_SAFE_NO_PAD.decode(&key).expect("base64url"));
    let signed = format!("askarr server proof v1\n{}\n{challenge}", app.state.server_id);
    assert!(public.verify(signed.as_bytes(), &proof).is_ok());
    // Another challenge, another proof: an old one cannot be played again.
    assert!(
        public
            .verify(b"askarr server proof v1\nother\nchallenge", &proof)
            .is_err()
    );

    // Without a challenge, no proof; a challenge of another shape is refused.
    let plain = app.call(Method::GET, "/api/v1/server", None, None).await;
    assert_eq!(plain.body["proof"], Value::Null);
    for bad in ["short", "has%20space%20in%20it-xxxxx"] {
        let refused = app
            .call(
                Method::GET,
                &format!("/api/v1/server?challenge={bad}"),
                None,
                None,
            )
            .await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{bad}: {}", refused.text);
    }

    // The key is kept: built again from the same data, the server has the same one.
    let again = askarr::server_key::ServerKey::load_or_create(&app.state.settings)
        .await
        .expect("key");
    assert_eq!(again.public_key(), key);
}

#[tokio::test]
async fn two_devices_pair_and_a_revoked_one_is_refused_at_once() {
    let app = TestApp::new().await;
    let first = app.pair("Pixel").await;

    // The first phone creates a code for the second one.
    let code = app.post("/api/v1/pairing/codes", &first, json!({})).await;
    assert_eq!(code.status, StatusCode::OK, "{}", code.text);
    let code_text = code.body["code"].as_str().unwrap().to_owned();
    assert!(
        code.body["qrContent"]
            .as_str()
            .unwrap()
            .starts_with("askarr://pair?url=")
    );

    let second = app.pair_with(&code_text, "iPhone", "10.0.0.3").await;
    assert_eq!(second.status, StatusCode::OK, "{}", second.text);
    assert_eq!(second.body["server"]["serverId"], json!(app.state.server_id));
    let second_token = second.body["token"].as_str().unwrap().to_owned();
    let second_id = second.body["device"]["id"].as_str().unwrap().to_owned();

    // A code works once.
    let again = app.pair_with(&code_text, "Other", "10.0.0.4").await;
    assert_eq!(again.status, StatusCode::BAD_REQUEST);
    assert_eq!(again.body["error"]["code"], "pairing_code_invalid");

    let devices = app.get("/api/v1/devices", &first).await;
    let items = devices.body["items"].as_array().unwrap();
    assert_eq!(items.len(), 2);
    assert_eq!(items.iter().filter(|d| d["current"] == true).count(), 1);

    // The first phone removes the second one; its token stops working immediately.
    assert_eq!(
        app.get("/api/v1/settings", &second_token).await.status,
        StatusCode::OK
    );
    let revoked = app
        .call(
            Method::DELETE,
            &format!("/api/v1/devices/{second_id}"),
            Some(&first),
            None,
        )
        .await;
    assert_eq!(revoked.status, StatusCode::NO_CONTENT);
    let refused = app.get("/api/v1/settings", &second_token).await;
    assert_eq!(refused.status, StatusCode::UNAUTHORIZED);
    assert_eq!(refused.body["error"]["code"], "unauthorized");
    assert_eq!(
        app.get("/api/v1/devices", &first).await.body["items"]
            .as_array()
            .unwrap()
            .len(),
        1
    );

    // Renaming.
    let me = app.get("/api/v1/devices", &first).await.body["items"][0]["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let renamed = app
        .patch(
            &format!("/api/v1/devices/{me}"),
            &first,
            json!({ "name": "Pixel 9" }),
        )
        .await;
    assert_eq!(renamed.status, StatusCode::OK);
    assert_eq!(renamed.body["name"], "Pixel 9");
}

#[tokio::test]
async fn expired_code_is_refused() {
    let app = TestApp::new().await;
    let code = app.state.auth.create_code("test").await.unwrap();
    let row = pairing_code::Entity::find()
        .one(&app.state.db)
        .await
        .unwrap()
        .unwrap();
    let mut active = row.clone().into_active_model();
    active.expires_at = Set(row.created_at - chrono::Duration::minutes(1));
    active.update(&app.state.db).await.unwrap();

    let response = app.pair_with(&code.code, "Pixel", "10.0.1.1").await;
    assert_eq!(response.status, StatusCode::BAD_REQUEST);
    assert_eq!(response.body["error"]["code"], "pairing_code_invalid");
}

#[tokio::test]
async fn code_is_cancelled_after_five_wrong_attempts() {
    let app = TestApp::new().await;
    let code = app.state.auth.create_code("test").await.unwrap();
    // Different addresses, so the per-address limit does not kick in first.
    for i in 0..5 {
        let wrong = app.pair_with("2222-2222", "Pixel", &format!("10.0.2.{i}")).await;
        assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
    }
    let right = app.pair_with(&code.code, "Pixel", "10.0.2.99").await;
    assert_eq!(right.status, StatusCode::BAD_REQUEST, "{}", right.text);
}

#[tokio::test]
async fn pairing_attempts_are_limited_per_address() {
    let app = TestApp::new().await;
    for _ in 0..5 {
        let wrong = app.pair_with("2222-2222", "Pixel", "10.0.3.1").await;
        assert_eq!(wrong.status, StatusCode::BAD_REQUEST);
    }
    let limited = app.pair_with("2222-2222", "Pixel", "10.0.3.1").await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
    assert_eq!(limited.body["error"]["code"], "too_many_attempts");
    // Another address is not affected.
    let other = app.pair_with("2222-2222", "Pixel", "10.0.3.2").await;
    assert_eq!(other.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn pairing_body_is_validated() {
    let app = TestApp::new().await;
    let code = app.state.auth.create_code("test").await.unwrap();
    let bad_platform = app
        .call(
            Method::POST,
            "/api/v1/pairing",
            None,
            Some(
                json!({ "code": code.code, "deviceName": "x", "platform": "windows", "appVersion": "1.0.0" }),
            ),
        )
        .await;
    assert_eq!(bad_platform.status, StatusCode::BAD_REQUEST);
    assert_eq!(bad_platform.body["error"]["code"], "validation_failed");
    let empty_name = app.pair_with(&code.code, "   ", "10.0.4.1").await;
    assert_eq!(empty_name.body["error"]["code"], "validation_failed");
    // The code is still usable after those rejected bodies.
    assert_eq!(
        app.pair_with(&code.code, "Pixel", "10.0.4.2").await.status,
        StatusCode::OK
    );
}

/// Every route except `/server`, `/health` and `POST /pairing` needs a valid token.
#[tokio::test]
async fn every_other_route_requires_a_device_token() {
    let app = TestApp::new().await;
    let routes = [
        (Method::POST, "/api/v1/pairing/codes"),
        (Method::GET, "/api/v1/devices"),
        (Method::PATCH, "/api/v1/devices/x"),
        (Method::DELETE, "/api/v1/devices/x"),
        (Method::GET, "/api/v1/settings"),
        (Method::PATCH, "/api/v1/settings/general"),
        (Method::POST, "/api/v1/connections/radarr/test"),
        (Method::GET, "/api/v1/connections/radarr/options"),
        (Method::POST, "/api/v1/connections/jellyfin/connect"),
        (Method::DELETE, "/api/v1/connections/jellyfin"),
        (Method::GET, "/api/v1/server/status"),
        (Method::GET, "/api/v1/titles/search?q=matrix"),
        (Method::GET, "/api/v1/titles/movie/603"),
        (Method::POST, "/api/v1/library/additions"),
        (Method::GET, "/api/v1/library/additions"),
        (Method::GET, "/api/v1/conversations"),
        (Method::POST, "/api/v1/conversations"),
        (Method::GET, "/api/v1/conversations/x"),
        (Method::DELETE, "/api/v1/conversations/x"),
        (Method::POST, "/api/v1/conversations/x/messages"),
        (Method::POST, "/api/v1/conversations/x/cancel"),
        (Method::GET, "/api/v1/proposals/x"),
        (Method::POST, "/api/v1/proposals/x/confirm"),
        (Method::POST, "/api/v1/proposals/x/dismiss"),
        (Method::PUT, "/api/v1/titles/movie/603/fiche"),
        (Method::GET, "/api/v1/fiches"),
        (Method::GET, "/api/v1/library"),
        (Method::POST, "/api/v1/jellyfin/sync"),
        (Method::POST, "/api/v1/rag/reindex"),
        (Method::GET, "/api/v1/providers/openai/models"),
        (Method::POST, "/api/v1/providers/openai/login"),
        (Method::GET, "/api/v1/providers/openai/login"),
        (Method::DELETE, "/api/v1/providers/openai/login"),
        (Method::POST, "/api/v1/providers/openai/logout"),
        (Method::GET, "/api/v1/fiches/x"),
        (Method::DELETE, "/api/v1/fiches/x"),
    ];
    for (method, path) in routes {
        for token in [None, Some("not-a-token")] {
            let response = app.call(method.clone(), path, token, Some(json!({}))).await;
            assert_eq!(
                response.status,
                StatusCode::UNAUTHORIZED,
                "{method} {path} with {token:?}"
            );
        }
    }
}

#[tokio::test]
async fn too_old_app_is_told_to_update() {
    let app = TestApp::new().await;
    let request = axum::http::Request::get("/api/v1/server")
        .header("x-askarr-app-version", "0.0.1")
        .body(axum::body::Body::empty())
        .unwrap();
    let response = app.send(request).await;
    assert_eq!(response.status, StatusCode::UPGRADE_REQUIRED);
    assert_eq!(response.body["error"]["code"], "app_too_old");

    let request = axum::http::Request::get("/api/v1/server")
        .header("x-askarr-app-version", "latest")
        .body(axum::body::Body::empty())
        .unwrap();
    assert_eq!(app.send(request).await.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn unknown_route_gives_json_404() {
    let app = TestApp::new().await;
    let response = app.call(Method::GET, "/api/v1/nope", None, None).await;
    assert_eq!(response.status, StatusCode::NOT_FOUND);
    assert_eq!(response.body["error"]["code"], "not_found");
}

#[tokio::test]
async fn settings_have_defaults_and_merge_patches() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    let settings = app.get("/api/v1/settings", &token).await;
    assert_eq!(settings.status, StatusCode::OK);
    assert_eq!(settings.body["general"]["dailyMessageLimit"], 50);
    assert_eq!(settings.body["general"]["conversationRetentionDays"], 0);
    assert_eq!(settings.body["tmdb"]["language"], "fr-FR");
    assert_eq!(
        settings.body["openai"],
        json!({ "mode": "subscription", "defaultModel": null, "apiKey": { "isSet": false } })
    );
    assert_eq!(settings.body["radarr"]["minFreeSpaceGb"], 50);
    assert_eq!(settings.body["radarr"]["apiKey"]["isSet"], false);
    assert_eq!(settings.body["jellyfin"]["connected"], false);

    let changed = app
        .patch(
            "/api/v1/settings/general",
            &token,
            json!({ "dailyMessageLimit": 20, "language": "en" }),
        )
        .await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(changed.body["general"]["dailyMessageLimit"], 20);
    assert_eq!(changed.body["general"]["conversationRetentionDays"], 0);

    // null resets a field to its default.
    let reset = app
        .patch(
            "/api/v1/settings/general",
            &token,
            json!({ "dailyMessageLimit": null }),
        )
        .await;
    assert_eq!(reset.body["general"]["dailyMessageLimit"], 50);
    assert_eq!(reset.body["general"]["language"], "en");

    let agent = app
        .patch(
            "/api/v1/settings/agent",
            &token,
            json!({ "defaultProvider": "claude" }),
        )
        .await;
    assert_eq!(agent.body["agent"]["defaultProvider"], "claude");
}

#[tokio::test]
async fn invalid_settings_are_refused() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    let cases = [
        ("general", json!({ "dailyMessageLimit": 0 })),
        ("general", json!({ "unknownField": 1 })),
        ("general", json!({ "apiKey": "x" })),
        ("radarr", json!({ "url": "ftp://media" })),
        ("radarr", json!({ "qualityProfileId": -1 })),
        ("radarr", json!({ "apiKey": "" })),
        ("radarr", json!({ "apiKey": 12 })),
        ("tmdb", json!({ "language": "french" })),
        ("jellyfin", json!({ "url": "http://media:8096" })),
        ("jellyfin", json!({ "syncIntervalHours": 0 })),
    ];
    for (section, body) in cases {
        let response = app
            .patch(&format!("/api/v1/settings/{section}"), &token, body.clone())
            .await;
        assert_eq!(
            response.status,
            StatusCode::BAD_REQUEST,
            "{section} {body}: {}",
            response.text
        );
        assert_eq!(response.body["error"]["code"], "validation_failed");
    }
    let unknown = app.patch("/api/v1/settings/plex", &token, json!({})).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
    let not_object = app.patch("/api/v1/settings/general", &token, json!([1])).await;
    assert_eq!(not_object.status, StatusCode::BAD_REQUEST);
    // Nothing was changed by the refused patches.
    let settings = app.get("/api/v1/settings", &token).await;
    assert_eq!(settings.body["general"]["dailyMessageLimit"], 50);
    assert_eq!(settings.body["radarr"]["apiKey"]["isSet"], false);
}

#[tokio::test]
async fn secrets_are_encrypted_and_never_returned() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    let key = "radarr-secret-1234567890";
    let patched = app
        .patch(
            "/api/v1/settings/radarr",
            &token,
            json!({ "url": "http://media:7878/", "apiKey": key, "qualityProfileId": 4 }),
        )
        .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    assert_eq!(patched.body["radarr"]["url"], "http://media:7878");
    assert_eq!(patched.body["radarr"]["apiKey"]["isSet"], true);
    assert!(!patched.text.contains(key));

    // In the database, only ciphertext.
    let row = secret::Entity::find_by_id("radarr.api_key")
        .one(&app.state.db)
        .await
        .unwrap()
        .unwrap();
    assert!(!row.ciphertext.windows(key.len()).any(|w| w == key.as_bytes()));
    assert_eq!(
        app.state
            .settings
            .secret("radarr.api_key")
            .await
            .unwrap()
            .as_deref(),
        Some(key)
    );

    // No route gives it back.
    for path in ["/api/v1/settings", "/api/v1/server/status", "/api/v1/devices"] {
        let response = app.get(path, &token).await;
        assert!(!response.text.contains(key), "{path} leaks the key");
    }

    // null removes it.
    let cleared = app
        .patch("/api/v1/settings/radarr", &token, json!({ "apiKey": null }))
        .await;
    assert_eq!(cleared.body["radarr"]["apiKey"]["isSet"], false);
    assert_eq!(app.state.settings.secret("radarr.api_key").await.unwrap(), None);
}

async fn configure_fakes(app: &TestApp, token: &str) {
    let fakes = &app.fakes;
    for (section, body) in [
        ("tmdb", json!({ "apiKey": devfakes::TMDB_TOKEN })),
        (
            "radarr",
            json!({ "url": fakes.radarr_url, "apiKey": devfakes::RADARR_KEY, "rootFolderPath": "/data/media/movies" }),
        ),
        (
            "sonarr",
            json!({ "url": fakes.sonarr_url, "apiKey": devfakes::SONARR_KEY }),
        ),
    ] {
        let response = app
            .patch(&format!("/api/v1/settings/{section}"), token, body)
            .await;
        assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    }
}

#[tokio::test]
async fn each_connection_test_gives_a_version_or_a_clear_error() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;

    // Nothing configured yet.
    let missing = app.post("/api/v1/connections/tmdb/test", &token, json!({})).await;
    assert_eq!(missing.status, StatusCode::OK);
    assert_eq!(missing.body["ok"], false);
    assert_eq!(missing.body["error"], "setting_missing");

    configure_fakes(&app, &token).await;

    let tmdb = app.post("/api/v1/connections/tmdb/test", &token, json!({})).await;
    assert_eq!(tmdb.body["ok"], true, "{}", tmdb.text);
    let radarr = app
        .post("/api/v1/connections/radarr/test", &token, json!({}))
        .await;
    assert_eq!(radarr.body["ok"], true, "{}", radarr.text);
    assert_eq!(radarr.body["version"], devfakes::RADARR_VERSION);
    let sonarr = app
        .post("/api/v1/connections/sonarr/test", &token, json!({}))
        .await;
    assert_eq!(sonarr.body["version"], devfakes::SONARR_VERSION);

    // An empty body uses the stored values too.
    let empty = app
        .send(
            axum::http::Request::post("/api/v1/connections/radarr/test")
                .header("authorization", format!("Bearer {token}"))
                .body(axum::body::Body::empty())
                .unwrap(),
        )
        .await;
    assert_eq!(empty.body["ok"], true, "{}", empty.text);

    // Values sent override the stored ones and are not saved.
    let wrong_key = app
        .post(
            "/api/v1/connections/radarr/test",
            &token,
            json!({ "apiKey": "wrong" }),
        )
        .await;
    assert_eq!(wrong_key.body["ok"], false);
    assert_eq!(wrong_key.body["error"], "radarr_unauthorized");
    let wrong_service = app
        .post(
            "/api/v1/connections/sonarr/test",
            &token,
            json!({ "url": app.fakes.radarr_url, "apiKey": devfakes::RADARR_KEY }),
        )
        .await;
    assert_eq!(wrong_service.body["error"], "sonarr_wrong_service");
    let down = app
        .post(
            "/api/v1/connections/radarr/test",
            &token,
            json!({ "url": "http://127.0.0.1:9", "apiKey": "k" }),
        )
        .await;
    assert_eq!(down.body["error"], "radarr_unreachable");
    let tmdb_bad = app
        .post(
            "/api/v1/connections/tmdb/test",
            &token,
            json!({ "apiKey": "bad" }),
        )
        .await;
    assert_eq!(tmdb_bad.body["error"], "tmdb_unauthorized");
    assert_eq!(
        app.post("/api/v1/connections/radarr/test", &token, json!({}))
            .await
            .body["ok"],
        true
    );

    let bad_url = app
        .post(
            "/api/v1/connections/radarr/test",
            &token,
            json!({ "url": "file:///etc" }),
        )
        .await;
    assert_eq!(bad_url.status, StatusCode::BAD_REQUEST);
    let unknown = app.post("/api/v1/connections/plex/test", &token, json!({})).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn radarr_and_sonarr_options_are_read_live() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    let missing = app.get("/api/v1/connections/radarr/options", &token).await;
    assert_eq!(missing.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(missing.body["error"]["code"], "setting_missing");

    configure_fakes(&app, &token).await;
    let options = app.get("/api/v1/connections/sonarr/options", &token).await;
    assert_eq!(options.status, StatusCode::OK, "{}", options.text);
    assert_eq!(options.body["qualityProfiles"].as_array().unwrap().len(), 6);
    assert_eq!(options.body["rootFolders"][0]["freeSpaceGb"], 530);
    assert_eq!(options.body["rootFolders"][1]["path"], "/data/media/anime");

    let not_arr = app.get("/api/v1/connections/tmdb/options", &token).await;
    assert_eq!(not_arr.status, StatusCode::NOT_FOUND);

    app.patch("/api/v1/settings/radarr", &token, json!({ "apiKey": "wrong" }))
        .await;
    let refused = app.get("/api/v1/connections/radarr/options", &token).await;
    assert_eq!(refused.status, StatusCode::BAD_GATEWAY);
    assert_eq!(refused.body["error"]["code"], "radarr_unauthorized");
}

#[tokio::test]
async fn jellyfin_connects_keeps_the_token_and_disconnects() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    let url = app.fakes.jellyfin_url.clone();

    let bad = app
        .post(
            "/api/v1/connections/jellyfin/connect",
            &token,
            json!({ "url": url, "username": "dev", "password": "wrong" }),
        )
        .await;
    assert_eq!(bad.status, StatusCode::BAD_GATEWAY);
    assert_eq!(bad.body["error"]["code"], "jellyfin_unauthorized");

    let connected = app
        .post(
            "/api/v1/connections/jellyfin/connect",
            &token,
            json!({ "url": url, "username": devfakes::JELLYFIN_USER, "password": devfakes::JELLYFIN_PASSWORD }),
        )
        .await;
    assert_eq!(connected.status, StatusCode::OK, "{}", connected.text);
    assert_eq!(connected.body["connected"], true);
    assert_eq!(connected.body["userName"], "dev");
    assert!(!connected.text.contains(devfakes::JELLYFIN_TOKEN));
    assert!(!connected.text.contains("password"));

    let test = app
        .post("/api/v1/connections/jellyfin/test", &token, json!({}))
        .await;
    assert_eq!(test.body["ok"], true, "{}", test.text);
    assert_eq!(test.body["version"], devfakes::JELLYFIN_VERSION);

    let disconnected = app
        .call(Method::DELETE, "/api/v1/connections/jellyfin", Some(&token), None)
        .await;
    assert_eq!(disconnected.status, StatusCode::OK);
    assert_eq!(disconnected.body["connected"], false);
    assert_eq!(disconnected.body["url"], json!(url));
    assert_eq!(
        app.state.settings.secret("jellyfin.access_token").await.unwrap(),
        None
    );
}

#[tokio::test]
async fn server_status_reports_services_and_options_without_secrets() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    let before = app.get("/api/v1/server/status", &token).await;
    assert_eq!(before.status, StatusCode::OK, "{}", before.text);
    assert_eq!(before.body["services"]["radarr"]["configured"], false);
    assert_eq!(before.body["services"]["radarr"]["reachable"], Value::Null);
    assert_eq!(before.body["options"][0]["id"], "rag");
    assert_eq!(before.body["options"][0]["enabled"], false);
    assert_eq!(before.body["options"][0]["definedBy"], "server");
    assert_eq!(before.body["limits"]["dailyMessageLimit"], 50);
    let expected_db = match std::env::var("ASKARR_TEST_DATABASE_URL") {
        Ok(url) if url.starts_with("postgres") => "postgres",
        Ok(url) if url.starts_with("mysql") || url.starts_with("mariadb") => "mysql",
        _ => "sqlite",
    };
    assert_eq!(before.body["server"]["database"], expected_db);

    configure_fakes(&app, &token).await;
    let after = app.get("/api/v1/server/status", &token).await;
    let radarr = &after.body["services"]["radarr"];
    assert_eq!(radarr["configured"], true);
    assert_eq!(radarr["reachable"], true);
    assert_eq!(radarr["version"], devfakes::RADARR_VERSION);
    assert_eq!(radarr["freeSpaceGb"], 530);
    assert_eq!(after.body["services"]["tmdb"]["reachable"], true);
    assert_eq!(after.body["services"]["jellyfin"]["configured"], false);
    for secret in [devfakes::RADARR_KEY, devfakes::SONARR_KEY, devfakes::TMDB_TOKEN] {
        assert!(!after.text.contains(secret));
    }

    let refreshed = app.get("/api/v1/server/status?refresh=true", &token).await;
    assert_eq!(refreshed.status, StatusCode::OK);
}

#[tokio::test]
async fn openapi_file_is_up_to_date() {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/../api/openapi.json");
    let committed = std::fs::read_to_string(path).unwrap_or_default();
    let current = askarr::http::openapi::openapi_json();
    assert!(
        committed == current,
        "api/openapi.json is out of date: run `just openapi` (or `cargo run -- openapi > ../api/openapi.json` in server/)"
    );
}

/// The stored key only goes to the stored address (docs/conception/07-securite.md).
#[tokio::test]
async fn stored_key_is_never_sent_to_another_address() {
    use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    configure_fakes(&app, &token).await;

    let elsewhere = MockServer::start().await;
    Mock::given(any())
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({ "appName": "Radarr", "version": "1" })),
        )
        .mount(&elsewhere)
        .await;
    let response = app
        .post(
            "/api/v1/connections/radarr/test",
            &token,
            json!({ "url": elsewhere.uri() }),
        )
        .await;
    assert_eq!(response.body["ok"], false);
    assert_eq!(response.body["error"], "setting_missing");
    let received = elsewhere.received_requests().await.unwrap();
    assert!(
        received.iter().all(|r| r.headers.get("x-api-key").is_none()),
        "the stored key reached another host"
    );

    // Changing the address without a new key drops the old key.
    let moved = app
        .patch(
            "/api/v1/settings/radarr",
            &token,
            json!({ "url": elsewhere.uri() }),
        )
        .await;
    assert_eq!(moved.status, StatusCode::OK);
    assert_eq!(moved.body["radarr"]["apiKey"]["isSet"], false);
    // A new address with its key keeps the key.
    let both = app
        .patch(
            "/api/v1/settings/sonarr",
            &token,
            json!({ "url": format!("{}/", app.fakes.sonarr_url), "apiKey": devfakes::SONARR_KEY }),
        )
        .await;
    assert_eq!(both.body["sonarr"]["apiKey"]["isSet"], true);
    // Same address (after normalization) keeps the key.
    let same = app
        .patch(
            "/api/v1/settings/sonarr",
            &token,
            json!({ "url": app.fakes.sonarr_url }),
        )
        .await;
    assert_eq!(same.body["sonarr"]["apiKey"]["isSet"], true);
}

/// Behind a proxy, the address the proxy appended counts, not one the client forged.
#[tokio::test]
async fn forged_forwarded_addresses_do_not_bypass_the_limit() {
    let app = TestApp::new().await;
    for i in 0..5 {
        let r = app
            .pair_with("2222-2222", "Pixel", &format!("1.2.3.{i}, 10.0.9.9"))
            .await;
        assert_eq!(r.status, StatusCode::BAD_REQUEST);
    }
    let limited = app.pair_with("2222-2222", "Pixel", "9.9.9.9, 10.0.9.9").await;
    assert_eq!(limited.status, StatusCode::TOO_MANY_REQUESTS);
}

/// Two phones racing with the same code: exactly one is paired.
#[tokio::test]
async fn a_code_used_twice_at_once_pairs_one_device() {
    let app = TestApp::new().await;
    let code = app.state.auth.create_code("test").await.unwrap();
    let (a, b) = tokio::join!(
        app.pair_with(&code.code, "A", "10.0.8.1"),
        app.pair_with(&code.code, "B", "10.0.8.2"),
    );
    let ok = [a.status, b.status]
        .iter()
        .filter(|s| **s == StatusCode::OK)
        .count();
    assert_eq!(ok, 1, "{} / {}", a.text, b.text);
}

#[tokio::test]
async fn no_answer_may_be_kept_by_a_cache() {
    let app = TestApp::new().await;
    let paired = app
        .pair_with(askarr::auth::DEV_PAIRING_CODE, "Pixel", "10.0.0.1")
        .await;
    // Refused or accepted, with or without a token: the same header.
    assert_eq!(paired.headers["cache-control"], "no-store", "{}", paired.status);
    let token = app.pair("Pixel").await;
    for path in ["/api/v1/server", "/api/v1/settings", "/api/v1/nope"] {
        let answer = app.get(path, &token).await;
        assert_eq!(answer.headers["cache-control"], "no-store", "{path}");
    }
}

#[tokio::test]
async fn a_page_far_beyond_the_end_is_an_empty_page() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    for path in [
        "/api/v1/fiches",
        "/api/v1/conversations",
        "/api/v1/library/additions",
    ] {
        let far = app.get(&format!("{path}?page={}", u64::MAX), &token).await;
        assert_eq!(far.status, StatusCode::OK, "{path}: {}", far.text);
        assert_eq!(far.body["items"], json!([]), "{path}");
    }
}
