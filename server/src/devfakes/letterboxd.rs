//! A fake Letterboxd: the public feeds of two accounts, the rest unknown.

use axum::{
    Router,
    extract::Path,
    http::{StatusCode, header},
    response::{IntoResponse, Response},
    routing::get,
};

/// An account with a review of Inception, a plain diary entry and a list.
pub const CINEPHILE: &str = "cinemaduclair";
/// An account with a review of Inception too, without a rating.
pub const OTHER_CINEPHILE: &str = "kinoblog";

pub(super) fn router() -> Router {
    Router::new().route("/{username}/rss/", get(feed))
}

async fn feed(Path(username): Path<String>) -> Response {
    let items = match username.as_str() {
        CINEPHILE => {
            r#"<item>
<title>Inception, 2010 - ★★★★½</title>
<link>https://letterboxd.com/cinemaduclair/film/inception/</link>
<guid isPermaLink="false">letterboxd-review-101</guid>
<pubDate>Thu, 26 Nov 2026 06:29:46 +1300</pubDate>
<letterboxd:filmTitle>Inception</letterboxd:filmTitle>
<letterboxd:filmYear>2010</letterboxd:filmYear>
<letterboxd:memberRating>4.5</letterboxd:memberRating>
<tmdb:movieId>27205</tmdb:movieId>
<description><![CDATA[ <p><img src="https://a.ltrbxd.com/poster.jpg"/></p> <p>Un rêve dans un rêve, et un vertige qui dure.</p> ]]></description>
</item>
<item>
<title>Matrix, 1999</title>
<link>https://letterboxd.com/cinemaduclair/film/the-matrix/</link>
<guid isPermaLink="false">letterboxd-watch-102</guid>
<pubDate>Wed, 25 Nov 2026 06:29:46 +1300</pubDate>
<tmdb:movieId>603</tmdb:movieId>
<description><![CDATA[ <p>Watched on Wednesday November 25, 2026.</p> ]]></description>
</item>
<item>
<title>Best of 2026</title>
<guid isPermaLink="false">letterboxd-list-103</guid>
<description><![CDATA[ <ol><li>Inception</li></ol> ]]></description>
</item>"#
        }
        OTHER_CINEPHILE => {
            r#"<item>
<title>Inception, 2010</title>
<link>https://letterboxd.com/kinoblog/film/inception/</link>
<guid isPermaLink="false">letterboxd-review-201</guid>
<pubDate>Mon, 30 Nov 2026 10:00:00 +0100</pubDate>
<letterboxd:filmTitle>Inception</letterboxd:filmTitle>
<letterboxd:filmYear>2010</letterboxd:filmYear>
<tmdb:movieId>27205</tmdb:movieId>
<description><![CDATA[ <p>Brillant, mais froid.</p> ]]></description>
</item>"#
        }
        _ => return StatusCode::NOT_FOUND.into_response(),
    };
    let body = format!(
        r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:letterboxd="https://letterboxd.com" xmlns:tmdb="https://themoviedb.org">
<channel><title>Letterboxd - {username}</title>
{items}
</channel></rss>"#
    );
    (
        [(header::CONTENT_TYPE, "application/rss+xml; charset=utf-8")],
        body,
    )
        .into_response()
}
