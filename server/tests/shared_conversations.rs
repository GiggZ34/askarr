//! API tests for conversations shared between profiles: the person who opens one
//! invites others by mentioning them, they read it and write in it, and the agent
//! answers for everyone. Run on SQLite by default, and on PostgreSQL or MySQL with
//! ASKARR_TEST_DATABASE_URL.

mod common;

use std::sync::Arc;

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes,
    profiles::Person,
    settings::Language,
    tools::{self, Turn},
};
use axum::http::{Method, StatusCode};
use common::{APP_VERSION, Response, TestApp, answer};
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const INCEPTION: i32 = 27_205;
const CAMILLE: &str = "Camille";
const SAM: &str = "Sam";
const PASSWORD: &str = "a-password";
/// The owner's profile carries the name of the Jellyfin account linked to the server.
const OWNER: &str = devfakes::JELLYFIN_USER;

struct Household {
    app: TestApp,
    owner: String,
    camille: String,
    sam: String,
    camille_id: String,
    sam_id: String,
}

impl Household {
    async fn conversation(&self, token: &str) -> String {
        let created = self.app.post("/api/v1/conversations", token, json!({})).await;
        assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
        created.body["id"].as_str().expect("id").to_owned()
    }

    async fn say(&self, token: &str, conversation: &str, text: &str, mentions: &[&str]) -> Response {
        self.app
            .post(
                &format!("/api/v1/conversations/{conversation}/messages"),
                token,
                json!({ "text": text, "mentions": mentions }),
            )
            .await
    }

    async fn detail(&self, token: &str, conversation: &str) -> Response {
        self.app
            .get(&format!("/api/v1/conversations/{conversation}"), token)
            .await
    }

    async fn history(&self, token: &str) -> Vec<Value> {
        let listed = self.app.get("/api/v1/conversations", token).await;
        assert_eq!(listed.status, StatusCode::OK, "{}", listed.text);
        listed.body["items"].as_array().expect("items").clone()
    }
}

async fn sign_in(app: &TestApp, name: &str, client_ip: &str) -> (String, String) {
    let signed_in = app
        .call_from(
            Method::POST,
            "/api/v1/session/jellyfin",
            None,
            Some(json!({
                "username": name,
                "password": PASSWORD,
                "deviceName": "iPhone",
                "platform": "ios",
                "appVersion": APP_VERSION,
            })),
            client_ip,
        )
        .await;
    assert_eq!(signed_in.status, StatusCode::OK, "{}", signed_in.text);
    (
        signed_in.body["token"].as_str().expect("token").to_owned(),
        signed_in.body["profile"]["id"].as_str().expect("id").to_owned(),
    )
}

/// The owner's phone paired, Jellyfin linked, two more people signed in, and a
/// provider on the owner's subscription that plays these steps.
async fn household(steps: Vec<Step>) -> Household {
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
    app.fakes.jellyfin.add_member(SAM, PASSWORD);
    let (camille, camille_id) = sign_in(&app, CAMILLE, "10.0.0.3").await;
    let (sam, sam_id) = sign_in(&app, SAM, "10.0.0.4").await;
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario { steps },
    )));
    Household {
        app,
        owner,
        camille,
        sam,
        camille_id,
        sam_id,
    }
}

async fn rate(app: &TestApp, token: &str, tmdb_id: i32, rating: i32, review: Option<&str>) {
    let saved = app
        .call(
            Method::PUT,
            &format!("/api/v1/titles/movie/{tmdb_id}/fiche"),
            Some(token),
            Some(json!({ "rating": rating, "review": review })),
        )
        .await;
    assert_eq!(saved.status, StatusCode::OK, "{}", saved.text);
}

#[tokio::test]
async fn a_mention_invites_someone_who_then_reads_and_writes() {
    let home = household(vec![Step::EchoMessage]).await;
    let conversation = home.conversation(&home.owner).await;

    // Everyone can name the others of the household.
    let people = home.app.get("/api/v1/people", &home.owner).await;
    let names: Vec<&str> = people.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .filter_map(|person| person["name"].as_str())
        .collect();
    assert_eq!(names, [CAMILLE, SAM]);
    let people = home.app.get("/api/v1/people", &home.camille).await;
    assert_eq!(people.body["items"][0]["name"], OWNER);

    // Alone, the model is told nothing of other people.
    let alone = home
        .say(&home.owner, &conversation, "Un film pour ce soir", &[])
        .await;
    assert!(
        !answer(&alone).contains("This conversation is for"),
        "{}",
        alone.text
    );
    assert!(home.history(&home.camille).await.is_empty());

    let invited = home
        .say(&home.owner, &conversation, "Avec @Camille", &[&home.camille_id])
        .await;
    // Invited, she has not answered: the model is told nothing of her yet.
    assert!(
        !answer(&invited).contains("This conversation is for"),
        "{}",
        invited.text
    );
    let read = home.detail(&home.owner, &conversation).await;
    assert_eq!(read.body["participants"], json!([]));
    assert_eq!(read.body["invitations"][0]["status"], "pending");

    // She is asked: she reads it, does not write in it, and it is not in her history
    // until she accepts.
    let waiting = home.app.get("/api/v1/me/invitations", &home.camille).await;
    assert_eq!(
        waiting.body[0]["conversationId"],
        conversation.as_str(),
        "{}",
        waiting.text
    );
    assert_eq!(waiting.body[0]["invitedBy"]["name"], OWNER);
    assert!(home.history(&home.camille).await.is_empty());
    assert_eq!(
        home.detail(&home.camille, &conversation).await.status,
        StatusCode::OK
    );
    let early = home.say(&home.camille, &conversation, "Moi aussi", &[]).await;
    assert_eq!(early.status, StatusCode::FORBIDDEN, "{}", early.text);
    assert_eq!(early.body["error"]["code"], "invitation_pending");
    home.app.accept_invitation(&home.camille, &conversation).await;
    assert_eq!(
        home.app.get("/api/v1/me/invitations", &home.camille).await.body,
        json!([])
    );
    let together = home.say(&home.owner, &conversation, "Avec Camille", &[]).await;
    assert!(
        answer(&together).contains(&format!(
            "[This conversation is for {OWNER} and {CAMILLE}. {OWNER} is writing.]"
        )),
        "{}",
        together.text
    );

    // She finds it in her history, with who opened it, and reads all of it.
    let hers = home.history(&home.camille).await;
    assert_eq!(hers.len(), 1);
    assert_eq!(hers[0]["id"], conversation.as_str());
    assert_eq!(hers[0]["openedBy"]["name"], OWNER);
    assert_eq!(hers[0]["participants"][0]["id"], home.camille_id.as_str());
    let read = home.detail(&home.camille, &conversation).await;
    assert_eq!(read.status, StatusCode::OK, "{}", read.text);
    assert_eq!(read.body["messages"].as_array().expect("messages").len(), 6);
    assert_eq!(read.body["messages"][0]["author"]["name"], OWNER);
    assert_eq!(read.body["messages"][1]["author"], Value::Null);

    // She writes in it, on the provider it was opened with: the owner's subscription,
    // which she cannot open a conversation of her own with.
    let own = home
        .app
        .post("/api/v1/conversations", &home.camille, json!({}))
        .await;
    assert_eq!(own.body["error"]["code"], "provider_reserved");
    let reply = home
        .say(&home.camille, &conversation, "Plutôt une comédie", &[])
        .await;
    assert!(
        answer(&reply).contains(&format!("{CAMILLE} is writing.]")),
        "{}",
        reply.text
    );
    let read = home.detail(&home.owner, &conversation).await;
    assert_eq!(read.body["messages"][6]["author"]["id"], home.camille_id.as_str());
    assert_eq!(read.body["participants"][0]["name"], CAMILLE);

    // It stays the owner's: she neither invites nor deletes.
    let invites = home
        .say(&home.camille, &conversation, "Avec @Sam", &[&home.sam_id])
        .await;
    assert_eq!(invites.status, StatusCode::BAD_REQUEST, "{}", invites.text);
    let path = format!("/api/v1/conversations/{conversation}");
    let deleted = home
        .app
        .call(Method::DELETE, &path, Some(&home.camille), None)
        .await;
    assert_eq!(deleted.status, StatusCode::NOT_FOUND, "{}", deleted.text);

    // Someone who was not invited sees nothing of it.
    assert!(home.history(&home.sam).await.is_empty());
    assert_eq!(
        home.detail(&home.sam, &conversation).await.status,
        StatusCode::NOT_FOUND
    );
    let intrusion = home.say(&home.sam, &conversation, "Et moi ?", &[]).await;
    assert_eq!(intrusion.status, StatusCode::NOT_FOUND, "{}", intrusion.text);

    // Only people of the household are invited; oneself and someone already there
    // change nothing.
    let unknown = home.say(&home.owner, &conversation, "Avec @X", &["nobody"]).await;
    assert_eq!(unknown.status, StatusCode::BAD_REQUEST, "{}", unknown.text);
    let again = home
        .say(
            &home.owner,
            &conversation,
            "Toujours avec @Camille",
            &[&home.camille_id, askarr::profiles::OWNER_PROFILE_ID],
        )
        .await;
    assert_eq!(again.status, StatusCode::OK, "{}", again.text);
    let read = home.detail(&home.owner, &conversation).await;
    assert_eq!(
        read.body["participants"].as_array().expect("participants").len(),
        1
    );

    // The owner deletes it: it leaves her history too.
    let deleted = home
        .app
        .call(Method::DELETE, &path, Some(&home.owner), None)
        .await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);
    assert!(home.history(&home.camille).await.is_empty());
}

#[tokio::test]
async fn the_tools_answer_for_everyone_and_give_nobodys_reviews() {
    let home = household(vec![]).await;
    rate(&home.app, &home.owner, MATRIX, 9, Some("Mes mots à moi.")).await;
    rate(&home.app, &home.camille, MATRIX, 4, Some("Ses mots à elle.")).await;
    rate(&home.app, &home.camille, INCEPTION, 8, None).await;

    let conversation = home.conversation(&home.owner).await;
    let turn = home.app.state.tools.open_turn(Turn {
        conversation_id: conversation,
        profile_id: askarr::profiles::OWNER_PROFILE_ID.into(),
        message_id: "message".into(),
        language: Language::Fr,
        interview: false,
        people: vec![
            Person {
                id: askarr::profiles::OWNER_PROFILE_ID.into(),
                name: OWNER.into(),
            },
            Person {
                id: home.camille_id.clone(),
                name: CAMILLE.into(),
            },
        ],
        events: Box::new(|_| {}),
    });
    let call = async |name: &str, input: Value| {
        let output = home.app.state.tools.call(&turn, name, input).await.expect("turn");
        assert!(
            !output.text.contains("mots à"),
            "{name} gave a review: {}",
            output.text
        );
        output
    };

    let title = call(
        tools::GET_TITLE,
        json!({ "media_type": "movie", "tmdb_id": MATRIX }),
    )
    .await;
    assert!(title.ok, "{}", title.text);
    let title: Value = serde_json::from_str(&title.text).expect("json");
    assert_eq!(
        title["people"],
        json!([
            { "name": OWNER, "watch": "watched", "rating": 9 },
            { "name": CAMILLE, "watch": "watched", "rating": 4 },
        ])
    );
    assert_eq!(title["my_rating"], Value::Null);
    assert_eq!(title["my_review"], Value::Null);

    let found = call(
        tools::SEARCH_TITLES,
        json!({ "mode": "search", "query": "Inception" }),
    )
    .await;
    assert!(found.ok, "{}", found.text);
    let found: Value = serde_json::from_str(&found.text).expect("json");
    let inception = found["results"]
        .as_array()
        .expect("results")
        .iter()
        .find(|result| result["tmdb_id"] == INCEPTION)
        .expect("Inception");
    assert_eq!(
        inception["people"],
        json!([{ "name": CAMILLE, "watch": "watched", "rating": 8 }])
    );

    let taste = call(tools::GET_TASTE_PROFILE, json!({})).await;
    assert!(taste.ok, "{}", taste.text);
    let taste: Value = serde_json::from_str(&taste.text).expect("json");
    let people = taste["people"].as_array().expect("people");
    assert_eq!(people.len(), 2);
    assert_eq!(people[0]["name"], OWNER);
    assert_eq!(people[0]["rated"], 1);
    assert_eq!(people[1]["name"], CAMILLE);
    assert_eq!(people[1]["rated"], 2);
    assert_eq!(people[1]["top_rated"][0]["rating"], 8);

    let history = call(tools::GET_WATCH_HISTORY, json!({})).await;
    assert!(history.ok, "{}", history.text);
    let history: Value = serde_json::from_str(&history.text).expect("json");
    assert_eq!(history["people"][0]["name"], OWNER);
    assert_eq!(history["people"][0]["titles"][0]["rating"], 9);
    assert_eq!(
        history["people"][1]["titles"].as_array().expect("titles").len(),
        2
    );

    let reviews = call(tools::SEARCH_REVIEWS, json!({ "query": "mots" })).await;
    assert!(!reviews.ok, "{}", reviews.text);
    let offered: Vec<&str> = home
        .app
        .state
        .tools
        .offered(&turn)
        .iter()
        .map(|tool| tool.name)
        .collect();
    assert!(!offered.contains(&tools::SEARCH_REVIEWS));
}

#[tokio::test]
async fn someone_invited_adds_a_proposed_title() {
    let home = household(vec![
        Step::SearchMessage,
        Step::ProposeFound {
            count: 1,
            reason: "It fits you both.".into(),
        },
    ])
    .await;
    let conversation = home.conversation(&home.owner).await;
    let asked = home
        .say(&home.owner, &conversation, "Inception", &[&home.camille_id])
        .await;
    assert_eq!(asked.status, StatusCode::OK, "{}", asked.text);
    home.app.accept_invitation(&home.camille, &conversation).await;

    let read = home.detail(&home.camille, &conversation).await;
    let proposal = read.body["messages"][1]["proposals"][0]["id"]
        .as_str()
        .expect("a proposal")
        .to_owned();
    let path = format!("/api/v1/proposals/{proposal}");
    assert_eq!(home.app.get(&path, &home.sam).await.status, StatusCode::NOT_FOUND);
    assert_eq!(home.app.get(&path, &home.camille).await.status, StatusCode::OK);

    let added = home
        .app
        .call(
            Method::POST,
            &format!("{path}/confirm"),
            Some(&home.camille),
            None,
        )
        .await;
    assert_eq!(added.status, StatusCode::OK, "{}", added.text);
    // The journal says she added it, and the owner sees the proposal as added.
    let journal = home.app.get("/api/v1/library/additions", &home.owner).await;
    assert_eq!(journal.body["items"][0]["addedBy"], CAMILLE, "{}", journal.text);
    let read = home.detail(&home.owner, &conversation).await;
    assert_eq!(read.body["messages"][1]["proposals"][0]["status"], "added");
}

#[tokio::test]
async fn someone_who_refuses_stays_out() {
    let home = household(vec![Step::EchoMessage]).await;
    let conversation = home.conversation(&home.owner).await;
    home.say(&home.owner, &conversation, "Avec @Sam", &[&home.sam_id])
        .await;
    let path = format!("/api/v1/conversations/{conversation}/invitation");

    // Only the person invited answers, and only once.
    let not_hers = home
        .app
        .post(&path, &home.camille, json!({ "accept": true }))
        .await;
    assert_eq!(not_hers.status, StatusCode::NOT_FOUND, "{}", not_hers.text);
    let refused = home.app.post(&path, &home.sam, json!({ "accept": false })).await;
    assert_eq!(refused.status, StatusCode::OK, "{}", refused.text);
    assert_eq!(refused.body["invitations"][0]["status"], "refused");
    assert!(refused.body["invitations"][0]["answeredAt"].is_string());
    let twice = home.app.post(&path, &home.sam, json!({ "accept": true })).await;
    assert_eq!(twice.status, StatusCode::NOT_FOUND, "{}", twice.text);

    // He no longer reaches it, and is not invited to it again.
    assert_eq!(
        home.detail(&home.sam, &conversation).await.status,
        StatusCode::NOT_FOUND
    );
    home.say(&home.owner, &conversation, "Encore @Sam", &[&home.sam_id])
        .await;
    assert_eq!(
        home.app.get("/api/v1/me/invitations", &home.sam).await.body,
        json!([])
    );
    let read = home.detail(&home.owner, &conversation).await;
    assert_eq!(read.body["invitations"].as_array().map(Vec::len), Some(1));
}

#[tokio::test]
async fn someone_who_erases_their_account_leaves_nothing_behind() {
    let home = household(vec![Step::EchoMessage]).await;
    let app = &home.app;
    rate(app, &home.camille, MATRIX, 9, Some("Un classique")).await;
    let streaming = app
        .call(
            Method::PUT,
            "/api/v1/me/streaming",
            Some(&home.camille),
            Some(json!({ "subscriptions": [{ "providerId": 8, "country": "FR" }] })),
        )
        .await;
    assert_eq!(streaming.status, StatusCode::OK, "{}", streaming.text);
    let kept = app
        .call(
            Method::PUT,
            &format!("/api/v1/me/watchlist/movie/{INCEPTION}"),
            Some(&home.camille),
            None,
        )
        .await;
    assert!(kept.status.is_success(), "{}", kept.text);

    // Invited by the owner, she writes in the owner's conversation.
    let conversation = home.conversation(&home.owner).await;
    let asked = home
        .say(&home.owner, &conversation, "Un film", &[&home.camille_id])
        .await;
    assert_eq!(asked.status, StatusCode::OK, "{}", asked.text);
    app.accept_invitation(&home.camille, &conversation).await;
    let hers = home
        .say(&home.camille, &conversation, "Plutôt une comédie", &[])
        .await;
    assert_eq!(hers.status, StatusCode::OK, "{}", hers.text);

    // The owner's account is the installation: not erased this way.
    let refused = app
        .call(Method::DELETE, "/api/v1/me", Some(&home.owner), None)
        .await;
    assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{}", refused.text);

    let erased = app
        .call(Method::DELETE, "/api/v1/me", Some(&home.camille), None)
        .await;
    assert_eq!(erased.status, StatusCode::NO_CONTENT, "{}", erased.text);
    assert_eq!(
        app.get("/api/v1/me", &home.camille).await.status,
        StatusCode::UNAUTHORIZED
    );

    // The owner's conversation stays, without what she wrote.
    let left = home.detail(&home.owner, &conversation).await;
    assert_eq!(left.status, StatusCode::OK, "{}", left.text);
    assert!(left.text.contains("Un film"), "{}", left.text);
    let messages = left.body["messages"].as_array().expect("messages");
    assert!(
        messages
            .iter()
            .all(|message| message["author"]["id"] != home.camille_id.as_str()),
        "{}",
        left.text
    );
    let profiles = app.get("/api/v1/profiles", &home.owner).await;
    assert!(!profiles.text.contains(&home.camille_id), "{}", profiles.text);
    assert_eq!(app.get("/api/v1/me", &home.sam).await.status, StatusCode::OK);

    // Signing in again starts afresh.
    let (again, again_id) = sign_in(app, CAMILLE, "10.0.0.3").await;
    assert_ne!(again_id, home.camille_id);
    let fiches = app.get("/api/v1/fiches", &again).await;
    assert_eq!(fiches.body["items"], json!([]), "{}", fiches.text);
    let list = app.get("/api/v1/me/watchlist", &again).await;
    assert!(!list.text.contains(&INCEPTION.to_string()), "{}", list.text);
    let streaming = app.get("/api/v1/me/streaming", &again).await;
    assert_eq!(streaming.body["subscriptions"], json!([]), "{}", streaming.text);
}
