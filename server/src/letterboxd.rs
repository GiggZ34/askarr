//! The Letterboxd accounts a profile follows, read from their public RSS feeds.
//!
//! Letterboxd has no open API: each account's feed (`letterboxd.com/<name>/rss/`) holds
//! its last fifty or so diary entries, reviews among them, each with the TMDB id of the
//! film. The server reads the feeds of the accounts followed every few hours and keeps the
//! reviews, so they pile up beyond what one feed shows. The agent is given those of the
//! accounts the person follows when it reads a film. Nothing is ever written to
//! Letterboxd.

use std::{collections::HashSet, time::Duration};

use chrono::{DateTime, NaiveDateTime, Utc};
use quick_xml::{Reader, events::Event};
use sea_orm::{
    ColumnTrait, DbErr, EntityTrait, PaginatorTrait, QueryFilter, QueryOrder, QuerySelect, Set,
    sea_query::{NullOrdering, OnConflict, Order},
};
use serde::Serialize;
use thiserror::Error;
use utoipa::ToSchema;

use crate::store::{
    self, Db,
    entities::{letterboxd_follow, letterboxd_review},
};

pub const DEFAULT_BASE_URL: &str = "https://letterboxd.com";
/// Accounts a profile follows at most: each one is a feed to read.
pub const MAX_FOLLOWED: u64 = 50;
/// How often the feeds are read again.
const REFRESH: Duration = Duration::from_secs(6 * 3600);
/// A feed larger than this is not a Letterboxd feed.
const MAX_FEED_BYTES: usize = 4 * 1024 * 1024;
/// Letterboxd names: letters, digits and underscores.
const MAX_USERNAME_CHARS: usize = 40;

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Followed {
    pub username: String,
    /// The reviews of the account kept so far.
    pub reviews: u64,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct FollowedList {
    /// In the order they were followed.
    pub items: Vec<Followed>,
}

/// A film an account the person follows reviewed, with that review.
#[derive(Debug, Clone, Serialize)]
pub struct ReviewedFilm {
    pub username: String,
    pub tmdb_id: i32,
    pub title: String,
    pub year: Option<i32>,
    /// Out of 10.
    pub rating: Option<i32>,
    pub text: String,
}

/// A review of a film by an account the person follows.
#[derive(Debug, Clone, Serialize)]
pub struct FollowedReview {
    pub username: String,
    /// Out of 10.
    pub rating: Option<i32>,
    pub text: String,
}

#[derive(Debug, Error)]
pub enum LetterboxdError {
    #[error("a Letterboxd name is made of letters, digits and underscores")]
    InvalidUsername,
    #[error("no Letterboxd account has this name")]
    UnknownUser,
    #[error("{MAX_FOLLOWED} accounts at most")]
    TooMany,
    #[error("Letterboxd did not answer: {0}")]
    Unreachable(String),
    #[error(transparent)]
    Db(#[from] DbErr),
}

#[derive(Clone)]
pub struct Letterboxd {
    db: Db,
    http: reqwest::Client,
    base_url: String,
}

impl Letterboxd {
    pub fn new(db: Db, http: reqwest::Client, base_url: String) -> Self {
        Self { db, http, base_url }
    }

    pub async fn followed(&self, profile_id: &str) -> Result<FollowedList, DbErr> {
        let follows = letterboxd_follow::Entity::find()
            .filter(letterboxd_follow::Column::ProfileId.eq(profile_id))
            .order_by_asc(letterboxd_follow::Column::CreatedAt)
            .all(&self.db)
            .await?;
        let mut items = Vec::with_capacity(follows.len());
        for follow in follows {
            let reviews = letterboxd_review::Entity::find()
                .filter(letterboxd_review::Column::Username.eq(&follow.username))
                .count(&self.db)
                .await?;
            items.push(Followed {
                username: follow.username,
                reviews,
            });
        }
        Ok(FollowedList { items })
    }

    /// Follows an account, once its feed is read: a name that leads nowhere is refused.
    pub async fn follow(&self, profile_id: &str, username: &str) -> Result<FollowedList, LetterboxdError> {
        let username = checked_username(username)?;
        let already = letterboxd_follow::Entity::find_by_id((profile_id.to_owned(), username.clone()))
            .one(&self.db)
            .await?
            .is_some();
        if !already {
            let count = letterboxd_follow::Entity::find()
                .filter(letterboxd_follow::Column::ProfileId.eq(profile_id))
                .count(&self.db)
                .await?;
            if count >= MAX_FOLLOWED {
                return Err(LetterboxdError::TooMany);
            }
        }
        self.refresh(&username).await?;
        if !already {
            letterboxd_follow::Entity::insert(letterboxd_follow::ActiveModel {
                profile_id: Set(profile_id.to_owned()),
                username: Set(username),
                created_at: Set(store::now()),
            })
            .on_conflict_do_nothing()
            .exec(&self.db)
            .await?;
        }
        Ok(self.followed(profile_id).await?)
    }

    pub async fn unfollow(&self, profile_id: &str, username: &str) -> Result<FollowedList, DbErr> {
        let username = username.trim().to_lowercase();
        letterboxd_follow::Entity::delete_by_id((profile_id.to_owned(), username.clone()))
            .exec(&self.db)
            .await?;
        self.forget_unfollowed().await?;
        self.followed(profile_id).await
    }

    /// The accounts these profiles follow, by name.
    pub async fn names_followed(&self, profile_ids: &[String]) -> Result<Vec<String>, DbErr> {
        let mut names: Vec<String> = letterboxd_follow::Entity::find()
            .select_only()
            .column(letterboxd_follow::Column::Username)
            .filter(letterboxd_follow::Column::ProfileId.is_in(profile_ids.iter().cloned()))
            .distinct()
            .into_tuple()
            .all(&self.db)
            .await?;
        names.sort();
        Ok(names)
    }

    /// The films the accounts these profiles follow reviewed, the best rated first, then
    /// the newest. `username` keeps one of them; `min_rating` (out of 10) the films rated
    /// at least that.
    pub async fn reviewed_films(
        &self,
        profile_ids: &[String],
        username: Option<&str>,
        min_rating: Option<i32>,
        limit: u64,
    ) -> Result<Vec<ReviewedFilm>, DbErr> {
        let mut followed = self.names_followed(profile_ids).await?;
        if let Some(name) = username {
            let name = name.trim().trim_start_matches('@').to_lowercase();
            followed.retain(|followed| *followed == name);
        }
        if followed.is_empty() {
            return Ok(Vec::new());
        }
        let mut query =
            letterboxd_review::Entity::find().filter(letterboxd_review::Column::Username.is_in(followed));
        if let Some(min) = min_rating {
            query = query.filter(letterboxd_review::Column::Rating.gte(min));
        }
        let rows = query
            // Unrated reviews last, whatever the database's habit.
            .order_by_with_nulls(letterboxd_review::Column::Rating, Order::Desc, NullOrdering::Last)
            .order_by_desc(letterboxd_review::Column::PublishedAt)
            .limit(limit)
            .all(&self.db)
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| ReviewedFilm {
                username: row.username,
                tmdb_id: row.tmdb_id,
                title: row.film_title,
                year: row.film_year,
                rating: row.rating,
                text: row.text,
            })
            .collect())
    }

    /// What the model is told with a message: the accounts the person follows. None
    /// when they follow none. `who`: the person's name in a conversation for several.
    pub async fn note(&self, profile_id: &str, who: Option<&str>) -> Result<Option<String>, DbErr> {
        let names = self.names_followed(&[profile_id.to_owned()]).await?;
        if names.is_empty() {
            return Ok(None);
        }
        let whose = who.unwrap_or("the person");
        Ok(Some(format!(
            "[Letterboxd cinephiles {whose} follows: {}. get_followed_reviews lists the films they reviewed, with their rating and words; get_title gives their reviews of one film.]",
            names.join(", ")
        )))
    }

    /// The reviews of a film by the accounts these profiles follow, the newest first.
    pub async fn reviews_of(
        &self,
        profile_ids: &[String],
        tmdb_id: i32,
    ) -> Result<Vec<FollowedReview>, DbErr> {
        let followed: Vec<String> = letterboxd_follow::Entity::find()
            .select_only()
            .column(letterboxd_follow::Column::Username)
            .filter(letterboxd_follow::Column::ProfileId.is_in(profile_ids.iter().cloned()))
            .distinct()
            .into_tuple()
            .all(&self.db)
            .await?;
        if followed.is_empty() {
            return Ok(Vec::new());
        }
        let rows = letterboxd_review::Entity::find()
            .filter(letterboxd_review::Column::TmdbId.eq(tmdb_id))
            .filter(letterboxd_review::Column::Username.is_in(followed))
            .order_by_desc(letterboxd_review::Column::PublishedAt)
            .all(&self.db)
            .await?;
        Ok(rows
            .into_iter()
            .map(|row| FollowedReview {
                username: row.username,
                rating: row.rating,
                text: row.text,
            })
            .collect())
    }

    /// Reads the feeds of every account followed, now and then every few hours. A feed
    /// that fails is tried again at the next pass.
    pub async fn run(self) {
        let mut passes = tokio::time::interval(REFRESH);
        loop {
            passes.tick().await;
            if let Err(error) = self.refresh_all().await {
                tracing::warn!(%error, "Letterboxd feeds not read");
            }
        }
    }

    async fn refresh_all(&self) -> Result<(), DbErr> {
        let usernames: Vec<String> = letterboxd_follow::Entity::find()
            .select_only()
            .column(letterboxd_follow::Column::Username)
            .distinct()
            .into_tuple()
            .all(&self.db)
            .await?;
        for username in usernames {
            if let Err(error) = self.refresh(&username).await {
                tracing::warn!(%error, %username, "Letterboxd feed not read");
            }
        }
        self.forget_unfollowed().await
    }

    /// Reads one feed and keeps its reviews; those already kept are updated.
    async fn refresh(&self, username: &str) -> Result<usize, LetterboxdError> {
        let url = format!("{}/{username}/rss/", self.base_url.trim_end_matches('/'));
        let response = self
            .http
            .get(&url)
            .send()
            .await
            .map_err(|error| LetterboxdError::Unreachable(error.without_url().to_string()))?;
        match response.status() {
            status if status.is_success() => {}
            reqwest::StatusCode::NOT_FOUND => return Err(LetterboxdError::UnknownUser),
            status => return Err(LetterboxdError::Unreachable(format!("HTTP {status}"))),
        }
        let body = response
            .bytes()
            .await
            .map_err(|error| LetterboxdError::Unreachable(error.without_url().to_string()))?;
        if body.len() > MAX_FEED_BYTES {
            return Err(LetterboxdError::Unreachable("feed too large".into()));
        }
        let reviews = parse_feed(&String::from_utf8_lossy(&body));
        let count = reviews.len();
        for review in reviews {
            letterboxd_review::Entity::insert(letterboxd_review::ActiveModel {
                guid: Set(review.guid),
                username: Set(username.to_owned()),
                tmdb_id: Set(review.tmdb_id),
                film_title: Set(review.film_title),
                film_year: Set(review.film_year),
                rating: Set(review.rating),
                text: Set(review.text),
                link: Set(review.link),
                published_at: Set(review.published_at),
            })
            .on_conflict(
                OnConflict::column(letterboxd_review::Column::Guid)
                    .update_columns([
                        letterboxd_review::Column::Rating,
                        letterboxd_review::Column::Text,
                        letterboxd_review::Column::PublishedAt,
                    ])
                    .to_owned(),
            )
            .exec_without_returning(&self.db)
            .await?;
        }
        Ok(count)
    }

    /// Reviews of accounts nobody follows any more are not kept.
    async fn forget_unfollowed(&self) -> Result<(), DbErr> {
        let followed: HashSet<String> = letterboxd_follow::Entity::find()
            .select_only()
            .column(letterboxd_follow::Column::Username)
            .distinct()
            .into_tuple::<String>()
            .all(&self.db)
            .await?
            .into_iter()
            .collect();
        let kept: Vec<String> = letterboxd_review::Entity::find()
            .select_only()
            .column(letterboxd_review::Column::Username)
            .distinct()
            .into_tuple()
            .all(&self.db)
            .await?;
        let gone: Vec<String> = kept.into_iter().filter(|name| !followed.contains(name)).collect();
        if !gone.is_empty() {
            letterboxd_review::Entity::delete_many()
                .filter(letterboxd_review::Column::Username.is_in(gone))
                .exec(&self.db)
                .await?;
        }
        Ok(())
    }
}

/// A Letterboxd name as its feed's address takes it: lower case, letters, digits and
/// underscores. `@name` and a profile link are taken too.
fn checked_username(input: &str) -> Result<String, LetterboxdError> {
    let mut name = input.trim();
    for prefix in ["https://", "http://", "www.", "letterboxd.com/", "@"] {
        name = name.strip_prefix(prefix).unwrap_or(name);
    }
    let name = name.trim_end_matches('/').to_lowercase();
    let valid = !name.is_empty()
        && name.chars().count() <= MAX_USERNAME_CHARS
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if valid {
        Ok(name)
    } else {
        Err(LetterboxdError::InvalidUsername)
    }
}

/// A review as a feed gives it.
#[derive(Debug, PartialEq)]
struct FeedReview {
    guid: String,
    tmdb_id: i32,
    film_title: String,
    film_year: Option<i32>,
    rating: Option<i32>,
    text: String,
    link: String,
    published_at: NaiveDateTime,
}

/// The reviews of a feed: entries whose id says `review` and that name their film on
/// TMDB. Plain diary entries and lists are left out.
fn parse_feed(xml: &str) -> Vec<FeedReview> {
    let mut reader = Reader::from_str(xml);
    let mut reviews = Vec::new();
    let mut in_item = false;
    let mut field = String::new();
    let mut item = Item::default();
    loop {
        match reader.read_event() {
            Ok(Event::Start(start)) => {
                let name = start.name().as_ref().to_owned();
                if name == "item" {
                    in_item = true;
                    item = Item::default();
                }
                field = name;
            }
            Ok(Event::Text(text)) if in_item => {
                item.push(&field, &text.into_inner());
            }
            Ok(Event::CData(data)) if in_item => {
                item.push(&field, &data.into_inner());
            }
            Ok(Event::GeneralRef(reference)) if in_item => {
                // An entity between two pieces of text: `&amp;` in a title.
                let name = reference.into_inner();
                if let Some(text) = entity(&name) {
                    item.push(&field, &text);
                }
            }
            Ok(Event::End(end)) => {
                if end.name().as_ref() == "item" {
                    in_item = false;
                    if let Some(review) = item.take().review() {
                        reviews.push(review);
                    }
                }
                field.clear();
            }
            Ok(Event::Eof) | Err(_) => break,
            _ => {}
        }
    }
    reviews
}

#[derive(Default)]
struct Item {
    guid: String,
    link: String,
    pub_date: String,
    film_title: String,
    film_year: String,
    rating: String,
    tmdb_id: String,
    description: String,
}

impl Item {
    fn push(&mut self, field: &str, text: &str) {
        let target = match field {
            "guid" => &mut self.guid,
            "link" => &mut self.link,
            "pubDate" => &mut self.pub_date,
            "letterboxd:filmTitle" => &mut self.film_title,
            "letterboxd:filmYear" => &mut self.film_year,
            "letterboxd:memberRating" => &mut self.rating,
            "tmdb:movieId" => &mut self.tmdb_id,
            "description" => &mut self.description,
            _ => return,
        };
        target.push_str(text);
    }

    fn take(&mut self) -> Item {
        std::mem::take(self)
    }

    fn review(self) -> Option<FeedReview> {
        if !self.guid.trim().starts_with("letterboxd-review-") {
            return None;
        }
        let tmdb_id = self.tmdb_id.trim().parse().ok().filter(|id| *id > 0)?;
        let text = review_text(&self.description);
        if text.is_empty() {
            return None;
        }
        let published_at = DateTime::parse_from_rfc2822(self.pub_date.trim())
            .map(|date| date.with_timezone(&Utc).naive_utc())
            .unwrap_or_else(|_| store::now());
        Some(FeedReview {
            guid: self.guid.trim().to_owned(),
            tmdb_id,
            film_title: self.film_title.trim().to_owned(),
            film_year: self.film_year.trim().parse().ok(),
            // Half stars out of five: doubled, out of ten.
            rating: self
                .rating
                .trim()
                .parse::<f64>()
                .ok()
                .filter(|stars| (0.5..=5.0).contains(stars))
                .map(|stars| (stars * 2.0).round() as i32),
            text,
            link: self.link.trim().to_owned(),
            published_at,
        })
    }
}

/// The words of a review from the HTML of its description: the poster and the links
/// out are left out, paragraphs become blank lines.
fn review_text(html: &str) -> String {
    let mut text = String::new();
    let mut rest = html;
    while let Some(start) = rest.find('<') {
        text.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else {
            rest = "";
            break;
        };
        let tag = rest[start + 1..start + end].trim().to_ascii_lowercase();
        if tag == "/p" || tag.starts_with("br") {
            text.push_str("\n\n");
        }
        rest = &rest[start + end + 1..];
    }
    text.push_str(rest);
    let decoded = decode_entities(&text);
    let paragraphs: Vec<&str> = decoded
        .split("\n\n")
        .map(str::trim)
        .filter(|paragraph| !paragraph.is_empty())
        // Letterboxd's own lines around a review, not the member's words.
        .filter(|paragraph| !paragraph.starts_with("Watched on ") && !paragraph.starts_with('~'))
        .collect();
    paragraphs.join("\n\n")
}

fn decode_entities(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find(';').filter(|end| *end <= 10) {
            Some(end) => match entity(&after[..end]) {
                Some(decoded) => {
                    out.push_str(&decoded);
                    rest = &after[end + 1..];
                }
                None => {
                    out.push('&');
                    rest = after;
                }
            },
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn entity(name: &str) -> Option<String> {
    let named = match name {
        "amp" => "&",
        "lt" => "<",
        "gt" => ">",
        "quot" => "\"",
        "apos" => "'",
        "nbsp" => " ",
        _ => {
            let code = if let Some(hex) = name.strip_prefix("#x").or_else(|| name.strip_prefix("#X")) {
                u32::from_str_radix(hex, 16).ok()?
            } else {
                name.strip_prefix('#')?.parse().ok()?
            };
            return char::from_u32(code).map(String::from);
        }
    };
    Some(named.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    const FEED: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<rss version="2.0" xmlns:dc="http://purl.org/dc/elements/1.1/" xmlns:letterboxd="https://letterboxd.com" xmlns:tmdb="https://themoviedb.org">
<channel>
<title>Letterboxd - Ciné du Clair</title>
<item>
<title>Inception, 2010 - ★★★★½</title>
<link>https://letterboxd.com/cinemaduclair/film/inception/</link>
<guid isPermaLink="false">letterboxd-review-101</guid>
<pubDate>Thu, 26 Nov 2026 06:29:46 +1300</pubDate>
<letterboxd:filmTitle>Inception</letterboxd:filmTitle>
<letterboxd:filmYear>2010</letterboxd:filmYear>
<letterboxd:memberRating>4.5</letterboxd:memberRating>
<tmdb:movieId>27205</tmdb:movieId>
<description><![CDATA[ <p><img src="https://a.ltrbxd.com/poster.jpg"/></p> <p>Un rêve dans un r&#234;ve &amp; un vertige.</p><p>J&#039;y retourne.</p> ]]></description>
</item>
<item>
<title>Matrix, 1999</title>
<link>https://letterboxd.com/cinemaduclair/film/the-matrix/</link>
<guid isPermaLink="false">letterboxd-watch-102</guid>
<pubDate>Wed, 25 Nov 2026 06:29:46 +1300</pubDate>
<tmdb:movieId>603</tmdb:movieId>
<description><![CDATA[ <p><img src="x"/></p> <p>Watched on Wednesday November 25, 2026.</p> ]]></description>
</item>
<item>
<title>Best of 2026</title>
<guid isPermaLink="false">letterboxd-list-103</guid>
<description><![CDATA[ <ol><li>Inception</li></ol> ]]></description>
</item>
</channel>
</rss>"#;

    #[test]
    fn only_the_reviews_are_kept_with_their_words() {
        let reviews = parse_feed(FEED);
        assert_eq!(reviews.len(), 1, "{reviews:?}");
        let review = &reviews[0];
        assert_eq!(review.guid, "letterboxd-review-101");
        assert_eq!(review.tmdb_id, 27_205);
        assert_eq!(review.film_title, "Inception");
        assert_eq!(review.film_year, Some(2010));
        assert_eq!(review.rating, Some(9));
        assert_eq!(review.text, "Un rêve dans un rêve & un vertige.\n\nJ'y retourne.");
        assert_eq!(review.published_at.to_string(), "2026-11-25 17:29:46");
    }

    #[test]
    fn a_name_is_taken_from_a_link_or_a_handle() {
        assert_eq!(checked_username("CinemaDuClair").unwrap(), "cinemaduclair");
        assert_eq!(checked_username("@kinoblog").unwrap(), "kinoblog");
        assert_eq!(
            checked_username("https://letterboxd.com/lumiere_noire/").unwrap(),
            "lumiere_noire"
        );
        for bad in ["", "a b", "../etc", "name?x=1", &"a".repeat(41)] {
            assert!(checked_username(bad).is_err(), "{bad}");
        }
    }
}
