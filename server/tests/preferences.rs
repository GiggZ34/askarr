//! API tests for what a person states of their own taste: each profile has its own, and
//! the agent receives it with every message. Run on SQLite by default, and on
//! PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::sync::Arc;

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes,
};
use axum::http::{Method, StatusCode};
use common::{APP_VERSION, Response, TestApp, answer};
use serde_json::{Value, json};

const CAMILLE: &str = "Camille";
const PASSWORD: &str = "a-password";
const OWNER: &str = devfakes::JELLYFIN_USER;
const PATH: &str = "/api/v1/me/preferences";

/// The owner's phone paired, Jellyfin linked, one more person signed in, and a provider
/// that answers with the message as the model receives it.
async fn ready() -> (TestApp, String, String, String) {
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
    app.fakes.jellyfin.add_member(CAMILLE, PASSWORD);
    let signed_in = app
        .call_from(
            Method::POST,
            "/api/v1/session/jellyfin",
            None,
            Some(json!({
                "username": CAMILLE,
                "password": PASSWORD,
                "deviceName": "iPhone",
                "platform": "ios",
                "appVersion": APP_VERSION,
            })),
            "10.0.0.3",
        )
        .await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.text);
    let camille = signed_in.body["token"].as_str().expect("token").to_owned();
    let camille_id = signed_in.body["profile"]["id"].as_str().expect("id").to_owned();
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario {
            steps: vec![Step::EchoMessage],
        },
    )));
    (app, owner, camille, camille_id)
}

async fn save(app: &TestApp, token: &str, stated: Value) -> Response {
    app.call(Method::PUT, PATH, Some(token), Some(stated)).await
}

async fn conversation(app: &TestApp, token: &str) -> String {
    let created = app.post("/api/v1/conversations", token, json!({})).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    created.body["id"].as_str().expect("id").to_owned()
}

async fn say(app: &TestApp, token: &str, conversation: &str, text: &str, mentions: &[&str]) -> Response {
    app.post(
        &format!("/api/v1/conversations/{conversation}/messages"),
        token,
        json!({ "text": text, "mentions": mentions }),
    )
    .await
}

#[tokio::test]
async fn each_profile_states_its_own_taste() {
    let (app, owner, camille, _) = ready().await;

    // Nothing stated: the defaults, which say nothing.
    let nothing = app.get(PATH, &owner).await;
    assert_eq!(nothing.status, StatusCode::OK, "{}", nothing.text);
    assert_eq!(
        nothing.body,
        json!({
            "about": "",
            "likedGenres": [],
            "avoidedGenres": [],
            "watches": [],
            "audience": "adults",
            "maxFilmMinutes": null,
            "filmsFromYear": null,
        })
    );

    let stated = json!({
        "about": "  De la SF   posée. ",
        "likedGenres": ["science_fiction", "thriller", "thriller"],
        "avoidedGenres": ["horror"],
        "watches": ["film", "series"],
        "audience": "from12",
        "maxFilmMinutes": 120,
        "filmsFromYear": 1980,
    });
    let saved = save(&app, &owner, stated).await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
    assert_eq!(saved.body["about"], "De la SF posée.");
    assert_eq!(saved.body["likedGenres"], json!(["science_fiction", "thriller"]));
    assert_eq!(app.get(PATH, &owner).await.body, saved.body);

    // Hers are untouched, and a partial body states only what it names.
    assert_eq!(app.get(PATH, &camille).await.body["audience"], "adults");
    let hers = save(&app, &camille, json!({ "avoidedGenres": ["romance"] })).await;
    assert_eq!(hers.status, StatusCode::OK, "{}", hers.text);
    assert_eq!(hers.body["avoidedGenres"], json!(["romance"]));
    assert_eq!(hers.body["about"], "");
    assert_eq!(app.get(PATH, &owner).await.body["audience"], "from12");

    // Saving again replaces everything.
    let cleared = save(&app, &owner, json!({})).await;
    assert_eq!(cleared.body, nothing.body);

    for refused in [
        json!({ "likedGenres": ["horror"], "avoidedGenres": ["horror"] }),
        json!({ "about": "a".repeat(601) }),
        json!({ "maxFilmMinutes": 5 }),
        json!({ "filmsFromYear": 1500 }),
        json!({ "likedGenres": ["polka"] }),
        json!({ "audience": "nobody" }),
        json!({ "unknown": true }),
    ] {
        let response = save(&app, &owner, refused.clone()).await;
        assert_eq!(
            response.status,
            StatusCode::BAD_REQUEST,
            "{refused}: {}",
            response.text
        );
    }
    assert_eq!(
        app.call(Method::GET, PATH, None, None).await.status,
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn the_agent_is_told_what_each_person_stated() {
    let (app, owner, camille, camille_id) = ready().await;
    let talk = conversation(&app, &owner).await;

    // Nothing stated: nothing is said of it.
    let before = say(&app, &owner, &talk, "Un film", &[]).await;
    assert!(
        !answer(&before).contains("stated of their taste"),
        "{}",
        before.text
    );

    save(
        &app,
        &owner,
        json!({ "avoidedGenres": ["horror"], "audience": "from12", "about": "De la SF posée." }),
    )
    .await;
    let alone = say(&app, &owner, &talk, "Un film", &[]).await;
    assert!(
        answer(&alone).contains(
            "[What the person stated of their taste: avoids Horror; titles must suit viewers from 12 years \
             old. In their own words: \"De la SF posée.\"]"
        ),
        "{}",
        alone.text
    );

    // For several people, each one's is named; who stated nothing has no note.
    let invited = say(&app, &owner, &talk, "Avec @Camille", &[&camille_id]).await;
    assert_eq!(invited.status, StatusCode::OK, "{}", invited.text);
    app.accept_invitation(&camille, &talk).await;
    let together = say(&app, &owner, &talk, "Avec Camille", &[]).await;
    let told = answer(&together);
    assert!(
        told.contains(&format!("[What {OWNER} stated of their taste: avoids Horror;")),
        "{told}"
    );
    assert!(!told.contains(&format!("What {CAMILLE} stated")), "{told}");

    save(
        &app,
        &camille,
        json!({ "likedGenres": ["comedy"], "maxFilmMinutes": 100 }),
    )
    .await;
    let reply = say(&app, &camille, &talk, "Une comédie", &[]).await;
    let told = answer(&reply);
    assert!(
        told.contains(&format!(
            "[What {CAMILLE} stated of their taste: likes Comedy; films of at most 100 minutes]"
        )),
        "{told}"
    );
    assert!(
        told.contains(&format!("[What {OWNER} stated of their taste:")),
        "{told}"
    );

    // A review interview is about one title: no note of tastes there.
    let interview = app
        .call(
            Method::POST,
            "/api/v1/titles/movie/603/review-interview",
            Some(&owner),
            None,
        )
        .await;
    assert_eq!(interview.status, StatusCode::CREATED, "{}", interview.text);
    let id = interview.body["id"].as_str().expect("id");
    let question = say(&app, &owner, id, "J'ai bien aimé", &[]).await;
    assert!(
        !answer(&question).contains("stated of their taste"),
        "{}",
        question.text
    );
}

#[tokio::test]
async fn each_profile_has_the_whole_daily_limit() {
    let (app, owner, camille, camille_id) = ready().await;
    let limited = app
        .patch(
            "/api/v1/settings/general",
            &owner,
            json!({ "dailyMessageLimit": 1 }),
        )
        .await;
    assert_eq!(limited.status, StatusCode::OK, "{}", limited.text);

    let talk = conversation(&app, &owner).await;
    let invited = say(&app, &owner, &talk, "Avec @Camille", &[&camille_id]).await;
    assert_eq!(invited.status, StatusCode::OK, "{}", invited.text);
    app.accept_invitation(&camille, &talk).await;
    let refused = say(&app, &owner, &talk, "Un autre", &[]).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS, "{}", refused.text);

    // The owner's messages do not count against hers.
    let first = say(&app, &camille, &talk, "Une série", &[]).await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.text);
    let status = app.get("/api/v1/server/status", &camille).await;
    assert_eq!(status.body["limits"]["messagesToday"], 1, "{}", status.text);
    let second = say(&app, &camille, &talk, "Une autre", &[]).await;
    assert_eq!(second.status, StatusCode::TOO_MANY_REQUESTS, "{}", second.text);
}
