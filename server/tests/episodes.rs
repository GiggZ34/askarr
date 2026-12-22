//! API tests for the seasons and the episodes of a series: what Sonarr holds of them,
//! and asking it for one episode or a whole season. Run on SQLite by default, and on
//! PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use std::sync::Arc;

use askarr::{
    agent::fake::{FakeBackend, Scenario, Step},
    devfakes,
    profiles::OWNER_PROFILE_ID,
    settings::Language,
    tools::{GET_SEASON, PROPOSE_TITLES, Turn},
};
use axum::http::StatusCode;
use common::TestApp;
use serde_json::{Value, json};

/// Held whole by the fake Sonarr: 5 seasons of 12 episodes.
const HELD: i32 = 1396;
/// Not held: 4 seasons of 8 episodes.
const ABSENT: i32 = 66_732;

async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let owner = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, owner)
}

async fn ask(app: &TestApp, token: &str, body: Value) -> common::Response {
    app.post("/api/v1/library/episodes", token, body).await
}

fn statuses(season: &common::Response) -> Vec<&str> {
    season.body["episodes"]
        .as_array()
        .expect("episodes")
        .iter()
        .map(|episode| episode["status"].as_str().expect("status"))
        .collect()
}

#[tokio::test]
async fn a_series_lists_its_seasons_and_a_season_its_episodes() {
    let (app, owner) = ready().await;
    let held = app.get(&format!("/api/v1/titles/tv/{HELD}"), &owner).await;
    assert_eq!(held.status, StatusCode::OK, "{}", held.text);
    let seasons = held.body["seasonList"].as_array().expect("seasons");
    assert_eq!(seasons.len(), 5, "{}", held.text);
    assert_eq!(
        seasons[1],
        json!({ "number": 2, "episodes": 12, "available": 12 })
    );

    let season = app
        .get(&format!("/api/v1/titles/tv/{HELD}/seasons/2"), &owner)
        .await;
    assert_eq!(season.status, StatusCode::OK, "{}", season.text);
    assert_eq!(season.body["title"], "Breaking Bad");
    assert_eq!(season.body["number"], 2);
    assert_eq!(statuses(&season), vec!["available"; 12]);
    let first = &season.body["episodes"][0];
    assert_eq!(first["number"], 1);
    assert_eq!(first["name"], "Chapitre 1");
    assert_eq!(first["airDate"], "2009-01-01");
    assert_eq!(first["runtimeMinutes"], 45);
    assert!(first["overview"].as_str().is_some_and(|text| !text.is_empty()));

    // A series Sonarr does not hold: its seasons all the same, with nothing there.
    let absent = app.get(&format!("/api/v1/titles/tv/{ABSENT}"), &owner).await;
    assert_eq!(
        absent.body["seasonList"][0],
        json!({ "number": 1, "episodes": 8, "available": 0 }),
        "{}",
        absent.text
    );
    let season = app
        .get(&format!("/api/v1/titles/tv/{ABSENT}/seasons/1"), &owner)
        .await;
    assert_eq!(statuses(&season), vec!["absent"; 8], "{}", season.text);

    // A film has no season, and a series no ninth one.
    let film = app.get("/api/v1/titles/movie/27205", &owner).await;
    assert_eq!(film.body["seasonList"], json!([]), "{}", film.text);
    let unknown = app
        .get(&format!("/api/v1/titles/tv/{ABSENT}/seasons/9"), &owner)
        .await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{}", unknown.text);
}

#[tokio::test]
async fn one_episode_of_a_series_not_held_is_asked_for() {
    let (app, owner) = ready().await;
    let asked = ask(
        &app,
        &owner,
        json!({ "tmdbId": ABSENT, "season": 2, "episode": 3 }),
    )
    .await;
    assert_eq!(asked.status, StatusCode::NO_CONTENT, "{}", asked.text);

    // Sonarr was given the series with nothing to monitor, then that episode alone.
    let sonarr = &app.fakes.sonarr;
    assert!(sonarr.holds(ABSENT));
    let posted = sonarr.posted();
    let options = &posted.last().expect("an addition")["addOptions"];
    assert_eq!(
        options,
        &json!({ "monitor": "none", "searchForMissingEpisodes": false })
    );
    assert_eq!(sonarr.episodes_taken(ABSENT), vec![(2, 3)]);
    assert_eq!(sonarr.seasons_monitored(ABSENT), Vec::<i32>::new());
    let commands = sonarr.commands_asked();
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert_eq!(commands[0]["name"], "EpisodeSearch");
    assert_eq!(commands[0]["episodeIds"].as_array().map(Vec::len), Some(1));

    let season = app
        .get(&format!("/api/v1/titles/tv/{ABSENT}/seasons/2"), &owner)
        .await;
    let mut expected = vec!["absent"; 8];
    expected[2] = "requested";
    assert_eq!(statuses(&season), expected, "{}", season.text);

    // Written in the journal, by the profile that asked.
    let journal = app.get("/api/v1/library/additions", &owner).await;
    assert_eq!(
        journal.body["items"][0]["title"]["tmdbId"], ABSENT,
        "{}",
        journal.text
    );
    assert_eq!(journal.body["items"][0]["service"], "sonarr");

    // A second episode: the series is there now, and is not given again.
    let again = ask(
        &app,
        &owner,
        json!({ "tmdbId": ABSENT, "season": 1, "episode": 8 }),
    )
    .await;
    assert_eq!(again.status, StatusCode::NO_CONTENT, "{}", again.text);
    assert_eq!(sonarr.posted().len(), posted.len());
    assert_eq!(sonarr.episodes_taken(ABSENT), vec![(2, 3), (1, 8)]);
}

#[tokio::test]
async fn a_whole_season_is_asked_for() {
    let (app, owner) = ready().await;
    let asked = ask(&app, &owner, json!({ "tmdbId": ABSENT, "season": 2 })).await;
    assert_eq!(asked.status, StatusCode::NO_CONTENT, "{}", asked.text);

    let sonarr = &app.fakes.sonarr;
    assert_eq!(sonarr.seasons_monitored(ABSENT), vec![2]);
    let commands = sonarr.commands_asked();
    assert_eq!(commands.len(), 1, "{commands:?}");
    assert_eq!(commands[0]["name"], "SeasonSearch");
    assert_eq!(commands[0]["seasonNumber"], 2);

    let season = app
        .get(&format!("/api/v1/titles/tv/{ABSENT}/seasons/2"), &owner)
        .await;
    assert_eq!(statuses(&season), vec!["requested"; 8], "{}", season.text);
    assert_eq!(season.body["monitored"], true);
    // The other seasons are left alone.
    let other = app
        .get(&format!("/api/v1/titles/tv/{ABSENT}/seasons/1"), &owner)
        .await;
    assert_eq!(statuses(&other), vec!["absent"; 8], "{}", other.text);
    assert_eq!(other.body["monitored"], false);
}

#[tokio::test]
async fn what_is_there_or_unknown_is_not_asked_for() {
    let (app, owner) = ready().await;
    let sonarr = &app.fakes.sonarr;
    for (body, code) in [
        // Its file is there already.
        (
            json!({ "tmdbId": HELD, "season": 1, "episode": 1 }),
            "already_in_library",
        ),
        (json!({ "tmdbId": HELD, "season": 1 }), "already_in_library"),
        // TMDB knows no such season, no such episode: Sonarr is given nothing.
        (json!({ "tmdbId": ABSENT, "season": 9 }), "season_not_known"),
        (
            json!({ "tmdbId": ABSENT, "season": 1, "episode": 99 }),
            "episode_not_known",
        ),
    ] {
        let refused = ask(&app, &owner, body.clone()).await;
        assert_eq!(refused.status, StatusCode::CONFLICT, "{body}: {}", refused.text);
        assert_eq!(refused.body["error"]["code"], code, "{body}");
    }
    assert!(!sonarr.holds(ABSENT));
    assert!(sonarr.commands_asked().is_empty());

    for body in [
        json!({ "tmdbId": ABSENT, "season": 0 }),
        json!({ "tmdbId": ABSENT, "season": 1, "episode": 0 }),
        json!({ "tmdbId": 0, "season": 1 }),
    ] {
        let bad = ask(&app, &owner, body.clone()).await;
        assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{body}: {}", bad.text);
    }

    // The same room is needed as for an addition.
    sonarr.set_free_space_gb(1);
    let full = ask(
        &app,
        &owner,
        json!({ "tmdbId": ABSENT, "season": 1, "episode": 1 }),
    )
    .await;
    assert_eq!(full.status, StatusCode::UNPROCESSABLE_ENTITY, "{}", full.text);
    assert_eq!(full.body["error"]["code"], "not_enough_disk_space");
    assert!(!sonarr.holds(ABSENT));
}

#[tokio::test]
async fn the_agent_reads_a_season_and_proposes_one_episode() {
    let (app, owner) = ready().await;
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario {
            steps: vec![Step::EchoMessage],
        },
    )));
    let created = app.post("/api/v1/conversations", &owner, json!({})).await;
    assert_eq!(created.status, StatusCode::CREATED, "{}", created.text);
    let talk = created.body["id"].as_str().expect("id").to_owned();
    let said = app
        .post(
            &format!("/api/v1/conversations/{talk}/messages"),
            &owner,
            json!({ "text": "Un épisode où ils cuisinent dans un camping-car" }),
        )
        .await;
    assert_eq!(said.status, StatusCode::OK, "{}", said.text);
    let found = app.get(&format!("/api/v1/conversations/{talk}"), &owner).await;
    let last = found.body["messages"]
        .as_array()
        .and_then(|all| all.last())
        .and_then(|message| message["id"].as_str())
        .expect("message")
        .to_owned();
    let token = app.state.tools.open_turn(Turn {
        conversation_id: talk.clone(),
        profile_id: OWNER_PROFILE_ID.into(),
        message_id: last,
        language: Language::Fr,
        interview: false,
        people: Vec::new(),
        events: Box::new(|_| {}),
    });
    let call = |name: &'static str, input: Value| {
        let tools = app.state.tools.clone();
        let token = token.clone();
        async move { tools.call(&token, name, input).await.expect("turn") }
    };

    // Before the season is read, the series cannot be proposed.
    let early = call(
        PROPOSE_TITLES,
        json!({ "proposals": [{ "media_type": "tv", "tmdb_id": HELD, "reason": "Celui-là.", "season": 1, "episode": 2 }] }),
    )
    .await;
    assert!(!early.ok, "{}", early.text);

    let read = call(GET_SEASON, json!({ "tmdb_id": HELD, "season": 1 })).await;
    assert!(read.ok, "{}", read.text);
    let season: Value = serde_json::from_str(&read.text).expect("json");
    assert_eq!(season["title"], "Breaking Bad");
    assert_eq!(season["seasons"], 5);
    assert_eq!(season["episodes"].as_array().map(Vec::len), Some(12));
    assert_eq!(
        season["episodes"][1],
        json!({
            "episode": 2,
            "name": "Chapitre 2",
            "overview": "Épisode 2 de la saison 1 de Breaking Bad.",
            "air_date": "2008-01-02",
            "library": "available",
        })
    );
    // A season the series does not have is said so, with how many it has.
    let none = call(GET_SEASON, json!({ "tmdb_id": HELD, "season": 9 })).await;
    assert!(!none.ok);
    assert!(none.text.contains("it has 5"), "{}", none.text);

    // An episode goes with its season, and must be one of it.
    for (season, episode) in [(json!(1), json!(null)), (json!(1), json!(99))] {
        let refused = call(
            PROPOSE_TITLES,
            json!({ "proposals": [{ "media_type": "tv", "tmdb_id": HELD, "reason": "Celui-là.", "season": season, "episode": episode }] }),
        )
        .await;
        assert!(!refused.ok, "{}", refused.text);
    }
    let proposed = call(
        PROPOSE_TITLES,
        json!({ "proposals": [{ "media_type": "tv", "tmdb_id": HELD, "reason": "Celui-là.", "season": 1, "episode": 2 }] }),
    )
    .await;
    assert!(proposed.ok, "{}", proposed.text);
    app.state.tools.close_turn(&token);

    // The card of the proposal names the episode.
    let found = app.get(&format!("/api/v1/conversations/{talk}"), &owner).await;
    let proposal = found.body["messages"]
        .as_array()
        .and_then(|all| all.last())
        .map(|message| message["proposals"][0].clone())
        .expect("proposal");
    assert_eq!(proposal["title"]["tmdbId"], HELD, "{}", found.text);
    assert_eq!(
        proposal["episode"],
        json!({ "season": 1, "number": 2, "name": "Chapitre 2" })
    );
}

#[tokio::test]
async fn a_series_given_for_an_episode_is_taken_back_when_it_cannot_be_asked_for() {
    let (app, owner) = ready().await;
    let sonarr = &app.fakes.sonarr;
    // Sonarr numbers the episodes otherwise: the third aired on another day there.
    sonarr.number_new_series_otherwise();
    let refused = ask(
        &app,
        &owner,
        json!({ "tmdbId": ABSENT, "season": 2, "episode": 3 }),
    )
    .await;
    assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.text);
    assert_eq!(refused.body["error"]["code"], "episode_numbered_otherwise");
    // The series was given, then taken back: nothing is left in Sonarr.
    assert_eq!(sonarr.posted().len(), 1);
    assert!(!sonarr.holds(ABSENT));
    assert!(sonarr.commands_asked().is_empty());
    let detail = app.get(&format!("/api/v1/titles/tv/{ABSENT}"), &owner).await;
    assert_eq!(detail.body["library"]["status"], "absent", "{}", detail.text);

    // A whole season is asked for by its number alone, and goes through.
    let season = ask(&app, &owner, json!({ "tmdbId": ABSENT, "season": 2 })).await;
    assert_eq!(season.status, StatusCode::NO_CONTENT, "{}", season.text);
    assert!(sonarr.holds(ABSENT));
}

#[tokio::test]
async fn a_season_says_when_sonarr_could_not_be_read() {
    let (app, owner) = ready().await;
    let path = format!("/api/v1/titles/tv/{HELD}/seasons/1");
    let read = app.get(&path, &owner).await;
    assert_eq!(read.body["libraryKnown"], true, "{}", read.text);
    // Not held: nothing there, and that is known.
    let absent = app
        .get(&format!("/api/v1/titles/tv/{ABSENT}/seasons/1"), &owner)
        .await;
    assert_eq!(absent.body["libraryKnown"], true, "{}", absent.text);

    // Sonarr no longer accepts the key.
    app.patch("/api/v1/settings/sonarr", &owner, json!({ "apiKey": "wrong" }))
        .await;
    app.state.library.forget().await;
    let unread = app.get(&path, &owner).await;
    assert_eq!(unread.status, StatusCode::OK, "{}", unread.text);
    assert_eq!(unread.body["libraryKnown"], false, "{}", unread.text);
}

#[tokio::test]
async fn confirming_a_proposal_that_names_an_episode_asks_for_that_episode() {
    let (app, owner) = ready().await;
    app.state.agent.register(Arc::new(FakeBackend::playing(
        app.state.tools.clone(),
        Scenario {
            steps: vec![Step::EchoMessage],
        },
    )));
    let created = app.post("/api/v1/conversations", &owner, json!({})).await;
    let talk = created.body["id"].as_str().expect("id").to_owned();
    let said = app
        .post(
            &format!("/api/v1/conversations/{talk}/messages"),
            &owner,
            json!({ "text": "Un épisode" }),
        )
        .await;
    assert_eq!(said.status, StatusCode::OK, "{}", said.text);
    let found = app.get(&format!("/api/v1/conversations/{talk}"), &owner).await;
    let last = found.body["messages"]
        .as_array()
        .and_then(|all| all.last())
        .and_then(|message| message["id"].as_str())
        .expect("message")
        .to_owned();
    let token = app.state.tools.open_turn(Turn {
        conversation_id: talk.clone(),
        profile_id: OWNER_PROFILE_ID.into(),
        message_id: last,
        language: Language::Fr,
        interview: false,
        people: Vec::new(),
        events: Box::new(|_| {}),
    });
    let tools = app.state.tools.clone();
    let read = tools
        .call(&token, GET_SEASON, json!({ "tmdb_id": ABSENT, "season": 2 }))
        .await
        .expect("turn");
    assert!(read.ok, "{}", read.text);
    let proposed = tools
        .call(
            &token,
            PROPOSE_TITLES,
            json!({ "proposals": [{ "media_type": "tv", "tmdb_id": ABSENT, "reason": "Celui-là.", "season": 2, "episode": 3 }] }),
        )
        .await
        .expect("turn");
    assert!(proposed.ok, "{}", proposed.text);
    app.state.tools.close_turn(&token);

    let found = app.get(&format!("/api/v1/conversations/{talk}"), &owner).await;
    let id = found.body["messages"]
        .as_array()
        .and_then(|all| all.last())
        .and_then(|message| message["proposals"][0]["id"].as_str())
        .expect("proposal")
        .to_owned();
    // An app one version behind shows "Add" on the card: the episode alone is asked for.
    let confirmed = app
        .post(&format!("/api/v1/proposals/{id}/confirm"), &owner, json!({}))
        .await;
    assert_eq!(confirmed.status, StatusCode::OK, "{}", confirmed.text);
    assert_eq!(confirmed.body["proposal"]["status"], "added");
    let sonarr = &app.fakes.sonarr;
    assert_eq!(sonarr.episodes_taken(ABSENT), vec![(2, 3)]);
    assert_eq!(sonarr.seasons_monitored(ABSENT), Vec::<i32>::new());
}
