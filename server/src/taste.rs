//! The taste profile: what the person's ratings say, as the agent reads it
//! (docs/conception/03-agent.md, section 4).
//!
//! It is computed by code, not by a model: the same records give the same profile, at no
//! cost. It is bounded so that it does not fill the model's context.

use std::collections::HashMap;

use chrono::{DateTime, Utc};
use serde::Serialize;

use crate::{catalog::TitleInfo, connectors::tmdb::MediaType};

const TOP_RATED: usize = 15;
const LOWEST_RATED: usize = 10;
const GENRES_LISTED: usize = 6;
const REVIEW_EXCERPT_CHARS: usize = 140;
/// A genre says something of the taste from this many rated titles.
const MIN_TITLES_PER_GENRE: usize = 2;
/// From this rating a title is liked, and a genre with this average is a favourite.
const LIKED_FROM: i32 = 7;
/// Up to this rating a title is disliked, and a genre with this average is avoided.
const DISLIKED_UP_TO: i32 = 4;

/// A title the person rated.
#[derive(Debug, Clone)]
pub struct Rated {
    pub title: TitleInfo,
    /// From 1 to 10.
    pub rating: i32,
    pub review: Option<String>,
    pub updated_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct GenreTaste {
    pub genre: String,
    /// Average of the ratings, out of 10, with one decimal.
    pub average_rating: f64,
    /// Rated titles of this genre.
    pub titles: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct RatedTitle {
    pub media_type: MediaType,
    pub tmdb_id: i32,
    pub title: String,
    pub year: Option<i32>,
    pub my_rating: i32,
    /// Start of the review, when there is one.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub my_review: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct TasteProfile {
    /// Titles with a record: rated, reviewed or seen as watched.
    pub records: u64,
    /// Titles with a rating.
    pub rated: usize,
    pub average_rating: Option<f64>,
    /// Genres rated high on average, the best first.
    pub liked_genres: Vec<GenreTaste>,
    /// Genres rated low on average, the worst first.
    pub disliked_genres: Vec<GenreTaste>,
    /// The best rated titles, the best first.
    pub top_rated: Vec<RatedTitle>,
    /// The worst rated titles, the worst first.
    pub lowest_rated: Vec<RatedTitle>,
}

fn one_decimal(value: f64) -> f64 {
    (value * 10.0).round() / 10.0
}

fn excerpt(review: &str) -> String {
    let review = review.split_whitespace().collect::<Vec<_>>().join(" ");
    if review.chars().count() <= REVIEW_EXCERPT_CHARS {
        return review;
    }
    let mut short: String = review.chars().take(REVIEW_EXCERPT_CHARS).collect();
    short.push('…');
    short
}

fn rated_title(rated: &Rated) -> RatedTitle {
    RatedTitle {
        media_type: rated.title.media_type,
        tmdb_id: rated.title.tmdb_id,
        title: rated.title.title.clone(),
        year: rated.title.year,
        my_rating: rated.rating,
        my_review: rated.review.as_deref().map(excerpt),
    }
}

/// The profile of these rated titles. `records` counts every record, rated or not.
pub fn profile(records: u64, rated: &[Rated]) -> TasteProfile {
    let count = rated.len();
    let sum: i32 = rated.iter().map(|title| title.rating).sum();

    let mut by_genre: HashMap<&str, (i32, usize)> = HashMap::new();
    for title in rated {
        for genre in &title.title.genres {
            let entry = by_genre.entry(genre.as_str()).or_default();
            entry.0 += title.rating;
            entry.1 += 1;
        }
    }
    let mut genres: Vec<GenreTaste> = by_genre
        .into_iter()
        .filter(|(_, (_, titles))| *titles >= MIN_TITLES_PER_GENRE)
        .map(|(genre, (sum, titles))| GenreTaste {
            genre: genre.to_owned(),
            average_rating: one_decimal(f64::from(sum) / titles as f64),
            titles,
        })
        .collect();
    // The name settles what the average and the count leave equal, so that the same
    // records always give the same order.
    genres.sort_by(|a, b| {
        b.average_rating
            .total_cmp(&a.average_rating)
            .then(b.titles.cmp(&a.titles))
            .then_with(|| a.genre.cmp(&b.genre))
    });
    let liked_genres: Vec<GenreTaste> = genres
        .iter()
        .filter(|genre| genre.average_rating >= f64::from(LIKED_FROM))
        .take(GENRES_LISTED)
        .cloned()
        .collect();
    let disliked_genres: Vec<GenreTaste> = genres
        .iter()
        .rev()
        .filter(|genre| genre.average_rating <= f64::from(DISLIKED_UP_TO))
        .take(GENRES_LISTED)
        .cloned()
        .collect();

    // The most recently rated first among equal ratings.
    let mut by_rating: Vec<&Rated> = rated.iter().collect();
    by_rating.sort_by(|a, b| {
        b.rating
            .cmp(&a.rating)
            .then(b.updated_at.cmp(&a.updated_at))
            .then(a.title.tmdb_id.cmp(&b.title.tmdb_id))
    });
    let top_rated = by_rating
        .iter()
        .filter(|title| title.rating >= LIKED_FROM)
        .take(TOP_RATED)
        .map(|title| rated_title(title))
        .collect();
    let lowest_rated = by_rating
        .iter()
        .rev()
        .filter(|title| title.rating <= DISLIKED_UP_TO)
        .take(LOWEST_RATED)
        .map(|title| rated_title(title))
        .collect();

    TasteProfile {
        records,
        rated: count,
        average_rating: (count > 0).then(|| one_decimal(f64::from(sum) / count as f64)),
        liked_genres,
        disliked_genres,
        top_rated,
        lowest_rated,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rated(tmdb_id: i32, title: &str, genres: &[&str], rating: i32, review: Option<&str>) -> Rated {
        Rated {
            title: TitleInfo {
                media_type: MediaType::Movie,
                tmdb_id,
                title: title.to_owned(),
                original_title: None,
                year: Some(2000),
                is_anime: false,
                genres: genres.iter().map(|genre| (*genre).to_owned()).collect(),
                seasons: None,
                episodes: None,
                tmdb_rating: None,
                poster_url: None,
                overview: None,
                upcoming: None,
            },
            rating,
            review: review.map(str::to_owned),
            updated_at: DateTime::from_timestamp(i64::from(tmdb_id), 0).expect("date"),
        }
    }

    fn names(genres: &[GenreTaste]) -> Vec<&str> {
        genres.iter().map(|genre| genre.genre.as_str()).collect()
    }

    fn titles(list: &[RatedTitle]) -> Vec<&str> {
        list.iter().map(|title| title.title.as_str()).collect()
    }

    #[test]
    fn genres_are_liked_or_disliked_from_two_rated_titles() {
        let taste = profile(
            7,
            &[
                rated(1, "Matrix", &["Science-Fiction", "Action"], 9, None),
                rated(2, "Arrival", &["Science-Fiction", "Drame"], 8, None),
                rated(3, "Inception", &["Science-Fiction", "Action"], 8, None),
                rated(4, "Scream", &["Horreur"], 2, None),
                rated(5, "Saw", &["Horreur"], 3, None),
                // One title says nothing of a genre.
                rated(6, "Amélie", &["Romance"], 10, None),
            ],
        );
        assert_eq!(taste.records, 7);
        assert_eq!(taste.rated, 6);
        assert_eq!(taste.average_rating, Some(6.7));
        assert_eq!(names(&taste.liked_genres), ["Action", "Science-Fiction"]);
        assert_eq!(taste.liked_genres[0].average_rating, 8.5);
        assert_eq!(taste.liked_genres[1].titles, 3);
        assert_eq!(names(&taste.disliked_genres), ["Horreur"]);
        assert_eq!(taste.disliked_genres[0].average_rating, 2.5);
    }

    #[test]
    fn the_best_and_the_worst_titles_are_listed_with_their_review() {
        let long = "mot ".repeat(60);
        let taste = profile(
            4,
            &[
                rated(1, "Matrix", &[], 9, Some("  Une claque,\n encore. ")),
                rated(2, "Arrival", &[], 9, None),
                rated(3, "Bof", &[], 5, None),
                rated(4, "Navet", &[], 1, Some(&long)),
            ],
        );
        // Equal ratings: the most recently rated first.
        assert_eq!(titles(&taste.top_rated), ["Arrival", "Matrix"]);
        assert_eq!(
            taste.top_rated[1].my_review.as_deref(),
            Some("Une claque, encore.")
        );
        assert_eq!(taste.top_rated[0].my_review, None);
        assert_eq!(titles(&taste.lowest_rated), ["Navet"]);
        let excerpt = taste.lowest_rated[0].my_review.as_deref().expect("review");
        assert_eq!(excerpt.chars().count(), REVIEW_EXCERPT_CHARS + 1);
        assert!(excerpt.ends_with('…'));
    }

    #[test]
    fn without_ratings_the_profile_is_empty() {
        let taste = profile(3, &[]);
        assert_eq!(taste.rated, 0);
        assert_eq!(taste.average_rating, None);
        assert!(taste.liked_genres.is_empty() && taste.top_rated.is_empty());
    }

    #[test]
    fn the_lists_are_bounded() {
        let many: Vec<Rated> = (1..=40)
            .map(|id| rated(id, "Titre", &["Drame"], if id % 2 == 0 { 9 } else { 2 }, None))
            .collect();
        let taste = profile(40, &many);
        assert_eq!(taste.top_rated.len(), TOP_RATED);
        assert_eq!(taste.lowest_rated.len(), LOWEST_RATED);
    }
}
