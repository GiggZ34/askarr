//! API tests for the records of step 4: rating, review, lists.
//! Run on SQLite by default, and on PostgreSQL or MySQL with ASKARR_TEST_DATABASE_URL.

mod common;

use askarr::devfakes;
use axum::http::{Method, StatusCode};
use common::{Response, TestApp};
use serde_json::{Value, json};

const MATRIX: i32 = 603;
const INCEPTION: i32 = 27_205;
const BEBOP: i32 = 30_991;

async fn ready() -> (TestApp, String) {
    let app = TestApp::new().await;
    let token = app.pair("Pixel").await;
    devfakes::configure(&app.state.settings, &app.fakes)
        .await
        .expect("settings");
    (app, token)
}

async fn write(app: &TestApp, token: &str, media_type: &str, tmdb_id: i32, body: Value) -> Response {
    app.call(
        Method::PUT,
        &format!("/api/v1/titles/{media_type}/{tmdb_id}/fiche"),
        Some(token),
        Some(body),
    )
    .await
}

/// The titles of a list of records, in order.
async fn listed(app: &TestApp, token: &str, query: &str) -> Vec<String> {
    let list = app.get(&format!("/api/v1/fiches{query}"), token).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    list.body["items"]
        .as_array()
        .expect("items")
        .iter()
        .map(|fiche| fiche["title"]["title"].as_str().unwrap_or_default().to_owned())
        .collect()
}

#[tokio::test]
async fn a_record_is_created_then_changed() {
    let (app, token) = ready().await;

    let created = write(
        &app,
        &token,
        "movie",
        MATRIX,
        json!({ "rating": 8, "review": "  Un classique.  " }),
    )
    .await;
    assert_eq!(created.status, StatusCode::OK, "{}", created.text);
    assert_eq!(created.body["rating"], 8);
    assert_eq!(created.body["review"], "Un classique.");
    assert_eq!(created.body["watchStatus"], "watched");
    assert_eq!(created.body["source"], "manual");
    assert_eq!(created.body["title"]["title"], "Matrix");
    let id = created.body["id"].as_str().expect("id").to_owned();

    // The title carries its record wherever it is shown with its state.
    let found = app.get("/api/v1/titles/search?q=matrix", &token).await;
    let fiche = &found.body["items"][0]["fiche"];
    assert_eq!(fiche["id"], id.as_str());
    assert_eq!(fiche["rating"], 8);
    assert_eq!(fiche["hasReview"], true);
    let detail = app.get(&format!("/api/v1/titles/movie/{MATRIX}"), &token).await;
    assert_eq!(detail.body["fiche"]["rating"], 8);
    let other = app
        .get(&format!("/api/v1/titles/movie/{INCEPTION}"), &token)
        .await;
    assert_eq!(other.body["fiche"], Value::Null);

    // Writing again changes the same record; what is left out is emptied.
    let changed = write(&app, &token, "movie", MATRIX, json!({ "rating": 9 })).await;
    assert_eq!(changed.status, StatusCode::OK, "{}", changed.text);
    assert_eq!(changed.body["id"], id.as_str());
    assert_eq!(changed.body["rating"], 9);
    assert_eq!(changed.body["review"], Value::Null);
    assert_eq!(listed(&app, &token, "").await, ["Matrix"]);

    let read = app.get(&format!("/api/v1/fiches/{id}"), &token).await;
    assert_eq!(read.status, StatusCode::OK, "{}", read.text);
    assert_eq!(read.body["rating"], 9);
}

#[tokio::test]
async fn what_is_written_is_checked() {
    let (app, token) = ready().await;

    // Half points are no longer taken, and the scale starts at 1.
    for rating in [7.5, 0.0, 11.0, -1.0] {
        let refused = write(&app, &token, "movie", MATRIX, json!({ "rating": rating })).await;
        assert_eq!(refused.status, StatusCode::BAD_REQUEST, "{rating}");
        assert_eq!(refused.body["error"]["code"], "validation_failed");
    }
    let unknown_field = write(&app, &token, "movie", MATRIX, json!({ "note": 8 })).await;
    assert_eq!(unknown_field.status, StatusCode::BAD_REQUEST);
    let unknown_title = write(&app, &token, "movie", 999_999, json!({ "rating": 8 })).await;
    assert_eq!(unknown_title.status, StatusCode::NOT_FOUND);
    let unknown_kind = write(&app, &token, "book", MATRIX, json!({ "rating": 8 })).await;
    assert_eq!(unknown_kind.status, StatusCode::NOT_FOUND);
    assert!(listed(&app, &token, "").await.is_empty());
}

#[tokio::test]
async fn records_are_filtered_and_sorted() {
    let (app, token) = ready().await;
    for (media_type, tmdb_id, body) in [
        ("movie", MATRIX, json!({ "rating": 6 })),
        ("movie", INCEPTION, json!({ "rating": 9 })),
        ("tv", BEBOP, json!({ "review": "À finir." })),
    ] {
        let written = write(&app, &token, media_type, tmdb_id, body).await;
        assert_eq!(written.status, StatusCode::OK, "{}", written.text);
    }

    // The last one changed comes first.
    assert_eq!(
        listed(&app, &token, "").await,
        ["Cowboy Bebop", "Inception", "Matrix"]
    );
    assert_eq!(listed(&app, &token, "?rated=false").await, ["Cowboy Bebop"]);
    assert_eq!(
        listed(&app, &token, "?rated=true&type=movie").await,
        ["Inception", "Matrix"]
    );
    assert_eq!(listed(&app, &token, "?type=tv").await, ["Cowboy Bebop"]);
    // Best rated first; a record without a rating comes last on every database.
    assert_eq!(
        listed(&app, &token, "?sort=rating").await,
        ["Inception", "Matrix", "Cowboy Bebop"]
    );

    let bad = app.get("/api/v1/fiches?sort=alphabet", &token).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn a_record_can_be_deleted() {
    let (app, token) = ready().await;
    let created = write(&app, &token, "movie", MATRIX, json!({ "rating": 8 })).await;
    let path = format!("/api/v1/fiches/{}", created.body["id"].as_str().expect("id"));

    let deleted = app.call(Method::DELETE, &path, Some(&token), None).await;
    assert_eq!(deleted.status, StatusCode::NO_CONTENT, "{}", deleted.text);
    assert_eq!(app.get(&path, &token).await.status, StatusCode::NOT_FOUND);
    let again = app.call(Method::DELETE, &path, Some(&token), None).await;
    assert_eq!(again.status, StatusCode::NOT_FOUND);
    let found = app.get("/api/v1/titles/search?q=matrix", &token).await;
    assert_eq!(found.body["items"][0]["fiche"], Value::Null);
}
