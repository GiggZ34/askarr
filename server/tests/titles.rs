//! API tests for step 2: search by hand, detail of a title, addition and its journal.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use askarr::devfakes::{self, SEEDED_MOVIE, SEEDED_SERIES};
use axum::http::StatusCode;
use common::{Response, TestApp};
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const CHIHIRO: i32 = 129;
const BEBOP: i32 = 30_991;
const GAME_OF_THRONES: i32 = 1399;
/// Nothing listens there.
const DEAD_ADDRESS: &str = "http://127.0.0.1:9";

/// A server with a paired phone and every service set to the fakes.
async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, token)
}

async fn search(app: &TestApp, token: &str, query: &str) -> Response {
    app.get(&format!("/api/v1/titles/search?{query}"), token).await
}

async fn add(app: &TestApp, token: &str, media_type: &str, tmdb_id: i32) -> Response {
    app.post(
        "/api/v1/library/additions",
        token,
        json!({ "mediaType": media_type, "tmdbId": tmdb_id }),
    )
    .await
}

fn items(response: &Response) -> &Vec<Value> {
    assert_eq!(response.status, StatusCode::OK, "{}", response.text);
    response.body["items"].as_array().expect("items")
}

/// The only result of a search.
fn only(response: &Response) -> &Value {
    let items = items(response);
    assert_eq!(items.len(), 1, "{}", response.text);
    &items[0]
}

async fn shelf(app: &TestApp, token: &str, shelf: &str) -> Response {
    app.get(&format!("/api/v1/titles/shelves/{shelf}"), token).await
}

fn ids(response: &Response) -> Vec<i64> {
    items(response)
        .iter()
        .filter_map(|title| title["tmdbId"].as_i64())
        .collect()
}

#[tokio::test]
async fn shelves_list_titles_to_browse_with_their_library_state() {
    let (app, token) = ready().await;

    // What is watched this week, films and series together; the person TMDB lists
    // among them is left out.
    let trending = shelf(&app, &token, "trending").await;
    let listed = items(&trending);
    assert_eq!(listed.len(), 11, "{}", trending.text);
    assert!(listed.iter().any(|title| title["mediaType"] == "movie"));
    assert!(listed.iter().any(|title| title["mediaType"] == "tv"));
    // Each title says whether it is already in the library.
    let seeded = listed
        .iter()
        .find(|title| title["tmdbId"] == SEEDED_SERIES)
        .expect("the series of the library");
    assert_eq!(seeded["library"]["status"], "available");
    let matrix = listed
        .iter()
        .find(|title| title["tmdbId"] == MATRIX)
        .expect("Matrix");
    assert_eq!(matrix["library"]["status"], "absent");
    assert!(matrix["posterUrl"].is_string());

    // One kind only.
    let series = shelf(&app, &token, "trending?type=tv").await;
    assert!(items(&series).iter().all(|title| title["mediaType"] == "tv"));
    assert_eq!(items(&series).len(), 6);

    // The most popular of a kind, which has to be named.
    let films = shelf(&app, &token, "popular?type=movie").await;
    assert_eq!(items(&films).len(), 5);
    assert!(items(&films).iter().all(|title| title["mediaType"] == "movie"));
    let unnamed = shelf(&app, &token, "popular").await;
    assert_eq!(unnamed.status, StatusCode::BAD_REQUEST);
    assert_eq!(unnamed.body["error"]["code"], "validation_failed");

    // Films about to be released: there are no series on this shelf.
    let upcoming = shelf(&app, &token, "upcoming").await;
    assert_eq!(ids(&upcoming), [496_243, SEEDED_MOVIE.into(), 27_205]);
    assert_eq!(ids(&shelf(&app, &token, "upcoming?type=movie").await).len(), 3);
    let no_series = shelf(&app, &token, "upcoming?type=tv").await;
    assert_eq!(no_series.status, StatusCode::BAD_REQUEST);

    assert_eq!(shelf(&app, &token, "best").await.status, StatusCode::NOT_FOUND);
    assert_eq!(
        shelf(&app, &token, "trending?page=0").await.status,
        StatusCode::BAD_REQUEST
    );
    assert_eq!(
        shelf(&app, &token, "trending?type=book").await.status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn a_shelf_is_read_once_from_tmdb_then_kept_a_while() {
    let (app, token) = ready().await;
    shelf(&app, &token, "trending").await;
    let after_first = app.fakes.tmdb.requests();
    shelf(&app, &token, "trending").await;
    assert_eq!(app.fakes.tmdb.requests(), after_first);
}

#[tokio::test]
async fn search_gives_titles_with_their_library_state() {
    let (app, token) = ready().await;

    let arrival = search(&app, &token, "q=premier").await;
    let arrival = only(&arrival);
    assert_eq!(arrival["mediaType"], "movie");
    assert_eq!(arrival["tmdbId"], SEEDED_MOVIE);
    assert_eq!(arrival["title"], "Premier Contact");
    assert_eq!(arrival["originalTitle"], "Arrival");
    assert_eq!(arrival["year"], 2016);
    assert_eq!(arrival["isAnime"], false);
    assert_eq!(arrival["genres"], json!(["Drame", "Science-Fiction", "Mystère"]));
    assert_eq!(arrival["tmdbRating"], 7.6);
    assert_eq!(
        arrival["posterUrl"],
        "https://image.tmdb.org/t/p/w342/mSgYBWMybY9Ug4ZnCGsttPIjUx7.jpg"
    );
    assert_eq!(
        arrival["library"],
        json!({ "status": "available", "step": null, "progress": null })
    );

    let matrix = search(&app, &token, "q=matrix").await;
    assert_eq!(only(&matrix)["library"]["status"], "absent");

    let breaking_bad = search(&app, &token, "q=breaking").await;
    let breaking_bad = only(&breaking_bad);
    assert_eq!(breaking_bad["mediaType"], "tv");
    assert_eq!(breaking_bad["library"]["status"], "available");
    assert_eq!(breaking_bad["library"]["progress"]["episodesAvailable"], 62);
    assert_eq!(breaking_bad["library"]["progress"]["episodesTotal"], 62);
}

#[tokio::test]
async fn animation_from_japan_is_anime() {
    let (app, token) = ready().await;
    for (query, anime) in [
        ("bebop", true),
        ("chihiro", true),
        ("rick", false),
        ("parasite", false),
    ] {
        let found = search(&app, &token, &format!("q={query}")).await;
        assert_eq!(only(&found)["isAnime"], anime, "{query}");
    }
}

#[tokio::test]
async fn search_can_be_narrowed_and_leaves_people_out() {
    let (app, token) = ready().await;

    let all = search(&app, &token, "q=a").await;
    let kinds = |response: &Response| -> Vec<String> {
        items(response)
            .iter()
            .map(|i| i["mediaType"].as_str().unwrap().to_owned())
            .collect()
    };
    assert!(kinds(&all).contains(&"movie".to_owned()) && kinds(&all).contains(&"tv".to_owned()));

    let series = search(&app, &token, "q=a&type=tv").await;
    assert!(!items(&series).is_empty() && kinds(&series).iter().all(|k| k == "tv"));
    let films = search(&app, &token, "q=a&type=movie").await;
    assert!(!items(&films).is_empty() && kinds(&films).iter().all(|k| k == "movie"));

    // The fake TMDB answers this one with a person only.
    let people = search(&app, &token, "q=keanu").await;
    assert!(items(&people).is_empty(), "{}", people.text);
}

#[tokio::test]
async fn search_is_validated() {
    let (app, token) = ready().await;
    let too_long = format!("q={}", "a".repeat(201));
    for (query, field) in [
        ("", "q"),
        ("q=%20", "q"),
        (too_long.as_str(), "q"),
        ("q=matrix&type=book", "type"),
        ("q=matrix&page=0", "page"),
        ("q=matrix&page=501", "page"),
        ("q=matrix&page=two", "query"),
    ] {
        let response = search(&app, &token, query).await;
        assert_eq!(response.status, StatusCode::BAD_REQUEST, "{query}");
        assert_eq!(response.body["error"]["code"], "validation_failed", "{query}");
        assert!(
            response.body["error"]["details"]["fields"][field].is_string(),
            "{query}: {}",
            response.text
        );
    }
}

#[tokio::test]
async fn search_needs_a_tmdb_key() {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    let response = search(&app, &token, "q=matrix").await;
    assert_eq!(response.status, StatusCode::UNPROCESSABLE_ENTITY);
    assert_eq!(response.body["error"]["code"], "setting_missing");
}

#[tokio::test]
async fn tmdb_answers_are_kept() {
    let (app, token) = ready().await;
    only(&search(&app, &token, "q=matrix").await);
    let after_first = app.fakes.tmdb.requests();
    assert!(after_first > 0);

    // Same search, whatever the case: TMDB is not asked again.
    only(&search(&app, &token, "q=matrix").await);
    only(&search(&app, &token, "q=MATRIX").await);
    assert_eq!(app.fakes.tmdb.requests(), after_first);

    let detail = app.get("/api/v1/titles/movie/603", &token).await;
    assert_eq!(detail.status, StatusCode::OK, "{}", detail.text);
    let after_detail = app.fakes.tmdb.requests();
    assert_eq!(after_detail, after_first + 1);
    app.get("/api/v1/titles/movie/603", &token).await;
    assert_eq!(app.fakes.tmdb.requests(), after_detail);
}

#[tokio::test]
async fn library_state_is_unknown_when_a_service_does_not_answer() {
    let (app, token) = ready().await;
    let patched = app
        .patch(
            "/api/v1/settings/radarr",
            &token,
            json!({ "url": DEAD_ADDRESS, "apiKey": devfakes::RADARR_KEY }),
        )
        .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);

    let matrix = search(&app, &token, "q=matrix").await;
    assert_eq!(
        only(&matrix)["library"],
        json!({ "status": "unknown", "step": null, "progress": null })
    );
    // Sonarr still answers.
    let breaking_bad = search(&app, &token, "q=breaking").await;
    assert_eq!(only(&breaking_bad)["library"]["status"], "available");
}

#[tokio::test]
async fn detail_of_a_title() {
    let (app, token) = ready().await;

    let bebop = app.get("/api/v1/titles/tv/30991", &token).await;
    assert_eq!(bebop.status, StatusCode::OK, "{}", bebop.text);
    assert_eq!(bebop.body["title"], "Cowboy Bebop");
    assert_eq!(bebop.body["isAnime"], true);
    assert_eq!(bebop.body["seasons"], 1);
    assert_eq!(bebop.body["episodes"], 26);
    assert_eq!(bebop.body["runtimeMinutes"], Value::Null);
    // An anime has no creator on TMDB: its director comes from the crew.
    assert_eq!(bebop.body["directors"], json!(["Shinichirō Watanabe"]));
    assert_eq!(bebop.body["cast"][0]["name"], "Kōichi Yamadera");
    assert_eq!(bebop.body["cast"][0]["character"], "Spike Spiegel (voix)");
    assert_eq!(bebop.body["library"]["status"], "absent");

    let matrix = app.get("/api/v1/titles/movie/603", &token).await;
    assert_eq!(matrix.body["runtimeMinutes"], 136);
    assert_eq!(matrix.body["seasons"], Value::Null);
    assert_eq!(matrix.body["directors"], json!(["Lana Wachowski"]));
    assert_eq!(matrix.body["genres"], json!(["Action", "Science-Fiction"]));
    // What the page of a title shows besides: pictures, trailer, facts and portraits.
    assert_eq!(
        matrix.body["backdropUrl"],
        "https://image.tmdb.org/t/p/w1280/tlm8UkiQsitc8rSuIAscQDCnP8d.jpg"
    );
    let images = matrix.body["images"].as_array().unwrap();
    assert_eq!(images.len(), 4);
    assert!(
        images.iter().all(|url| url
            .as_str()
            .unwrap()
            .starts_with("https://image.tmdb.org/t/p/w780/")
            && !url
                .as_str()
                .unwrap()
                .ends_with("/tlm8UkiQsitc8rSuIAscQDCnP8d.jpg")),
        "{images:?}"
    );
    // The fake lists a making-of before the trailer.
    assert_eq!(
        matrix.body["trailer"]["url"],
        "https://www.youtube.com/watch?v=8xx91zoASLY"
    );
    assert_eq!(
        matrix.body["trailer"]["thumbnailUrl"],
        "https://img.youtube.com/vi/8xx91zoASLY/hqdefault.jpg"
    );
    assert_eq!(matrix.body["tagline"], "Croire à l'incroyable.");
    assert_eq!(matrix.body["releaseDate"], "1999-01-01");
    assert_eq!(matrix.body["countries"], json!(["US"]));
    assert_eq!(matrix.body["originalLanguage"], "en");
    assert_eq!(matrix.body["tmdbVotes"], 29408);
    assert!(
        matrix.body["cast"][0]["photoUrl"]
            .as_str()
            .unwrap()
            .starts_with("https://image.tmdb.org/t/p/w185/")
    );
    // No slogan and a voice actor without a portrait.
    assert_eq!(bebop.body["tagline"], Value::Null);
    let jujutsu = app.get("/api/v1/titles/tv/95479", &token).await;
    assert_eq!(jujutsu.body["cast"][0]["photoUrl"], Value::Null);

    let breaking_bad = app.get("/api/v1/titles/tv/1396", &token).await;
    assert_eq!(breaking_bad.body["directors"], json!(["Vince Gilligan"]));
    assert_eq!(breaking_bad.body["library"]["status"], "available");

    for path in ["movie/999999", "book/603", "movie/abc", "movie/0"] {
        let missing = app.get(&format!("/api/v1/titles/{path}"), &token).await;
        assert_eq!(missing.status, StatusCode::NOT_FOUND, "{path}");
        assert_eq!(missing.body["error"]["code"], "not_found", "{path}");
    }
}

#[tokio::test]
async fn a_film_is_added_then_wanted_downloading_and_available() {
    let (app, token) = ready().await;

    let added = add(&app, &token, "movie", MATRIX).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);
    assert_eq!(added.body["outcome"], "added");
    assert_eq!(added.body["service"], "radarr");
    assert_eq!(added.body["errorCode"], Value::Null);
    assert_eq!(added.body["title"]["title"], "Matrix");
    assert_eq!(added.body["title"]["library"]["status"], "wanted");

    // What Radarr received: its own record of the film, with Askarr's choices.
    let posted = app.fakes.radarr.posted();
    assert_eq!(posted.len(), 1);
    assert_eq!(posted[0]["tmdbId"], MATRIX);
    assert_eq!(posted[0]["title"], "The Matrix");
    assert_eq!(posted[0]["qualityProfileId"], 4);
    assert_eq!(posted[0]["rootFolderPath"], "/data/media/movies");
    assert_eq!(posted[0]["monitored"], true);
    assert_eq!(posted[0]["minimumAvailability"], "released");
    assert_eq!(posted[0]["addOptions"], json!({ "searchForMovie": true }));

    let state = |response: Response| only(&response)["library"].clone();
    assert_eq!(state(search(&app, &token, "q=matrix").await)["status"], "wanted");

    app.fakes.radarr.set_downloading(MATRIX, 40);
    app.state.library.forget().await;
    assert_eq!(
        state(search(&app, &token, "q=matrix").await),
        json!({
            "status": "downloading",
            "step": "downloading",
            "progress": {
                "percent": 40,
                "episodesAvailable": null,
                "episodesTotal": null,
                "bytesPerSecond": 12 * 1024 * 1024,
                "secondsLeft": 480,
                "sources": 24,
                "searchEpisode": null,
                "searchEpisodes": null
            }
        })
    );

    app.fakes.radarr.set_available(MATRIX);
    app.state.library.forget().await;
    assert_eq!(
        state(search(&app, &token, "q=matrix").await)["status"],
        "available"
    );
}

#[tokio::test]
async fn a_series_is_added_with_its_first_season_and_an_anime_as_anime() {
    let (app, token) = ready().await;

    let series = add(&app, &token, "tv", GAME_OF_THRONES).await;
    assert_eq!(series.status, StatusCode::CREATED, "{}", series.text);
    assert_eq!(series.body["service"], "sonarr");
    let anime = add(&app, &token, "tv", BEBOP).await;
    assert_eq!(anime.status, StatusCode::CREATED, "{}", anime.text);

    let posted = app.fakes.sonarr.posted();
    assert_eq!(posted.len(), 2);
    // Sonarr works with the TVDB id, which it gave itself from the TMDB id.
    assert_eq!(posted[0]["tvdbId"], 121_361);
    assert_eq!(posted[0]["seriesType"], "standard");
    assert_eq!(posted[0]["rootFolderPath"], "/data/media/tv");
    assert_eq!(posted[0]["qualityProfileId"], 4);
    assert_eq!(posted[0]["monitored"], true);
    assert_eq!(posted[0]["seasonFolder"], true);
    assert_eq!(posted[0]["monitorNewItems"], "none");
    assert_eq!(
        posted[0]["addOptions"],
        json!({ "monitor": "firstSeason", "searchForMissingEpisodes": true })
    );
    assert_eq!(posted[1]["tvdbId"], 76_885);
    assert_eq!(posted[1]["seriesType"], "anime");
    assert_eq!(posted[1]["rootFolderPath"], "/data/media/anime");

    // Only the first of the eight seasons is monitored: 9 of the 73 episodes.
    let detail = app.get("/api/v1/titles/tv/1399", &token).await;
    assert_eq!(
        detail.body["library"],
        json!({
            "status": "wanted",
            "step": "waiting",
            "progress": {
                "percent": null,
                "episodesAvailable": 0,
                "episodesTotal": 9,
                "bytesPerSecond": null,
                "secondsLeft": null,
                "sources": null,
                "searchEpisode": null,
                "searchEpisodes": null
            }
        })
    );

    // An anime film is a film: it goes to Radarr.
    let film = add(&app, &token, "movie", CHIHIRO).await;
    assert_eq!(film.status, StatusCode::CREATED, "{}", film.text);
    assert_eq!(film.body["service"], "radarr");
    assert_eq!(film.body["title"]["isAnime"], true);
    assert_eq!(
        app.fakes.radarr.posted()[0]["rootFolderPath"],
        "/data/media/movies"
    );
}

#[tokio::test]
async fn a_title_already_there_is_refused() {
    let (app, token) = ready().await;
    for (media_type, tmdb_id) in [("movie", SEEDED_MOVIE), ("tv", SEEDED_SERIES)] {
        let refused = add(&app, &token, media_type, tmdb_id).await;
        assert_eq!(refused.status, StatusCode::CONFLICT, "{}", refused.text);
        assert_eq!(refused.body["error"]["code"], "already_in_library");
    }
    assert!(app.fakes.radarr.posted().is_empty() && app.fakes.sonarr.posted().is_empty());

    // Added a moment ago: the second request is refused as well.
    assert_eq!(
        add(&app, &token, "movie", MATRIX).await.status,
        StatusCode::CREATED
    );
    assert_eq!(
        add(&app, &token, "movie", MATRIX).await.status,
        StatusCode::CONFLICT
    );
}

#[tokio::test]
async fn two_taps_add_once() {
    let (app, token) = ready().await;
    let (first, second) = tokio::join!(
        add(&app, &token, "movie", MATRIX),
        add(&app, &token, "movie", MATRIX)
    );
    let mut statuses = [first.status, second.status];
    statuses.sort();
    assert_eq!(statuses, [StatusCode::CREATED, StatusCode::CONFLICT]);
    assert_eq!(app.fakes.radarr.posted().len(), 1);

    let journal = app.get("/api/v1/library/additions", &token).await;
    assert_eq!(items(&journal).len(), 1);
}

#[tokio::test]
async fn nothing_is_added_below_the_free_space_threshold() {
    let (app, token) = ready().await;
    app.fakes.radarr.set_free_space_gb(49);

    let refused = add(&app, &token, "movie", MATRIX).await;
    assert_eq!(
        refused.status,
        StatusCode::UNPROCESSABLE_ENTITY,
        "{}",
        refused.text
    );
    assert_eq!(refused.body["error"]["code"], "not_enough_disk_space");
    assert_eq!(
        refused.body["error"]["details"],
        json!({ "freeSpaceGb": 49, "minFreeSpaceGb": 50 })
    );
    assert!(!app.fakes.radarr.holds(MATRIX));

    // The threshold is a setting.
    let patched = app
        .patch("/api/v1/settings/radarr", &token, json!({ "minFreeSpaceGb": 40 }))
        .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    assert_eq!(
        add(&app, &token, "movie", MATRIX).await.status,
        StatusCode::CREATED
    );
    assert!(app.fakes.radarr.holds(MATRIX));
}

#[tokio::test]
async fn an_addition_needs_a_profile_and_a_folder_the_service_knows() {
    let (app, token) = ready().await;
    for patch in [
        json!({ "qualityProfileId": null }),
        json!({ "qualityProfileId": 4, "rootFolderPath": null }),
        // Set, but unknown to Radarr.
        json!({ "qualityProfileId": 99, "rootFolderPath": "/data/media/movies" }),
        json!({ "qualityProfileId": 4, "rootFolderPath": "/elsewhere" }),
    ] {
        let patched = app.patch("/api/v1/settings/radarr", &token, patch.clone()).await;
        assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
        let refused = add(&app, &token, "movie", MATRIX).await;
        assert_eq!(
            refused.status,
            StatusCode::UNPROCESSABLE_ENTITY,
            "{patch}: {}",
            refused.text
        );
        assert_eq!(refused.body["error"]["code"], "setting_missing", "{patch}");
    }
    assert!(!app.fakes.radarr.holds(MATRIX));
}

#[tokio::test]
async fn addition_body_is_validated() {
    let (app, token) = ready().await;
    for body in [
        json!({}),
        json!({ "mediaType": "book", "tmdbId": 603 }),
        json!({ "mediaType": "movie", "tmdbId": 0 }),
        json!({ "mediaType": "movie", "tmdbId": "603" }),
        json!({ "mediaType": "movie", "tmdbId": 603, "qualityProfileId": 1 }),
    ] {
        let response = app.post("/api/v1/library/additions", &token, body.clone()).await;
        assert_eq!(response.status, StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(response.body["error"]["code"], "validation_failed", "{body}");
    }
    let unknown = add(&app, &token, "movie", 999_999).await;
    assert_eq!(unknown.status, StatusCode::NOT_FOUND, "{}", unknown.text);
}

#[tokio::test]
async fn the_journal_keeps_additions_and_failures() {
    let (app, token) = ready().await;
    assert!(items(&app.get("/api/v1/library/additions", &token).await).is_empty());

    assert_eq!(
        add(&app, &token, "movie", MATRIX).await.status,
        StatusCode::CREATED
    );
    // Sonarr stops answering: the attempt fails and is kept.
    let patched = app
        .patch(
            "/api/v1/settings/sonarr",
            &token,
            json!({ "url": DEAD_ADDRESS, "apiKey": devfakes::SONARR_KEY }),
        )
        .await;
    assert_eq!(patched.status, StatusCode::OK, "{}", patched.text);
    let failed = add(&app, &token, "tv", GAME_OF_THRONES).await;
    assert_eq!(failed.status, StatusCode::BAD_GATEWAY, "{}", failed.text);
    assert_eq!(failed.body["error"]["code"], "sonarr_unreachable");
    // A refusal by a rule is not an attempt: it is not kept.
    assert_eq!(
        add(&app, &token, "movie", MATRIX).await.status,
        StatusCode::CONFLICT
    );

    let journal = app.get("/api/v1/library/additions", &token).await;
    let entries = items(&journal);
    assert_eq!(entries.len(), 2, "{}", journal.text);
    assert_eq!(journal.body["page"], 1);
    assert_eq!(journal.body["totalPages"], 1);
    // Newest first.
    assert_eq!(entries[0]["title"]["title"], "Game of Thrones");
    assert_eq!(entries[0]["service"], "sonarr");
    assert_eq!(entries[0]["outcome"], "failed");
    assert_eq!(entries[0]["errorCode"], "sonarr_unreachable");
    assert_eq!(entries[0]["title"]["library"]["status"], "unknown");
    assert_eq!(entries[1]["title"]["title"], "Matrix");
    assert_eq!(entries[1]["title"]["mediaType"], "movie");
    assert_eq!(entries[1]["outcome"], "added");
    assert_eq!(entries[1]["errorCode"], Value::Null);
    assert_eq!(entries[1]["title"]["library"]["status"], "wanted");
    assert!(entries[1]["createdAt"].is_string());

    let beyond = app.get("/api/v1/library/additions?page=2", &token).await;
    assert!(items(&beyond).is_empty());
    let invalid = app.get("/api/v1/library/additions?page=0", &token).await;
    assert_eq!(invalid.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_failed_addition_can_be_tried_again() {
    let (app, token) = ready().await;
    let point_sonarr_at = |url: String| {
        app.patch(
            "/api/v1/settings/sonarr",
            &token,
            json!({ "url": url, "apiKey": devfakes::SONARR_KEY }),
        )
    };
    assert_eq!(
        point_sonarr_at(DEAD_ADDRESS.to_owned()).await.status,
        StatusCode::OK
    );
    assert_eq!(
        add(&app, &token, "tv", GAME_OF_THRONES).await.status,
        StatusCode::BAD_GATEWAY
    );

    // Sonarr is back.
    assert_eq!(
        point_sonarr_at(app.fakes.sonarr_url.clone()).await.status,
        StatusCode::OK
    );
    let added = add(&app, &token, "tv", GAME_OF_THRONES).await;
    assert_eq!(added.status, StatusCode::CREATED, "{}", added.text);

    // Both attempts are kept, on the same title.
    let journal = app.get("/api/v1/library/additions", &token).await;
    let entries = items(&journal);
    let seen: Vec<(&str, &str)> = entries
        .iter()
        .map(|e| {
            (
                e["title"]["title"].as_str().unwrap(),
                e["outcome"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        seen,
        [("Game of Thrones", "added"), ("Game of Thrones", "failed")]
    );
    assert_eq!(entries[0]["title"]["library"]["status"], "wanted");
}
