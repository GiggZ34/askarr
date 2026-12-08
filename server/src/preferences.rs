//! What a person states of their own taste (docs/conception/01-produit.md, "Mes goûts").
//!
//! Ratings say what someone liked among what they watched. This says the rest: a few
//! words of their own, genres they like and avoid, what they watch, who watches with
//! them, how long and how old a film may be. Every profile fills it for itself, and the
//! agent receives it with each message of a conversation.

use sea_orm::{DbErr, EntityTrait, Set, sea_query::OnConflict};
use serde::{Deserialize, Serialize};
use thiserror::Error;
use utoipa::ToSchema;

use crate::store::{self, Db, entities::profile_preference};

pub const MAX_ABOUT_CHARS: usize = 600;
const FILM_MINUTES: std::ops::RangeInclusive<i32> = 30..=600;
const YEARS: std::ops::RangeInclusive<i32> = 1900..=2100;

/// A genre a person can like or avoid. Films and series do not name their genres the
/// same way: these keys stand for both.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Genre {
    Action,
    Animation,
    Adventure,
    Comedy,
    Crime,
    Documentary,
    Drama,
    Family,
    Fantasy,
    History,
    Horror,
    Music,
    Mystery,
    Romance,
    ScienceFiction,
    Thriller,
    War,
    Western,
}

impl Genre {
    /// The name the model is given.
    fn name(self) -> &'static str {
        match self {
            Genre::Action => "Action",
            Genre::Animation => "Animation",
            Genre::Adventure => "Adventure",
            Genre::Comedy => "Comedy",
            Genre::Crime => "Crime",
            Genre::Documentary => "Documentary",
            Genre::Drama => "Drama",
            Genre::Family => "Family",
            Genre::Fantasy => "Fantasy",
            Genre::History => "History",
            Genre::Horror => "Horror",
            Genre::Music => "Music",
            Genre::Mystery => "Mystery",
            Genre::Romance => "Romance",
            Genre::ScienceFiction => "Science Fiction",
            Genre::Thriller => "Thriller",
            Genre::War => "War",
            Genre::Western => "Western",
        }
    }
}

/// A kind of title a person watches.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum Watched {
    Film,
    Series,
    Anime,
}

/// Who the titles must suit: the youngest person watching.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum Audience {
    /// Everyone, the youngest children included.
    All,
    From10,
    From12,
    From16,
    /// No limit.
    #[default]
    Adults,
}

impl Audience {
    fn as_str(self) -> &'static str {
        match self {
            Audience::All => "all",
            Audience::From10 => "from10",
            Audience::From12 => "from12",
            Audience::From16 => "from16",
            Audience::Adults => "adults",
        }
    }

    fn parse(text: &str) -> Self {
        match text {
            "all" => Audience::All,
            "from10" => Audience::From10,
            "from12" => Audience::From12,
            "from16" => Audience::From16,
            _ => Audience::Adults,
        }
    }
}

/// What a person states of their own taste. Everything is optional: the defaults say
/// nothing.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct Preferences {
    /// A few words of their own.
    #[serde(default)]
    pub about: String,
    #[serde(default)]
    pub liked_genres: Vec<Genre>,
    /// A limit for the agent, not a hint.
    #[serde(default)]
    pub avoided_genres: Vec<Genre>,
    /// What they watch. Empty: everything.
    #[serde(default)]
    pub watches: Vec<Watched>,
    #[serde(default)]
    pub audience: Audience,
    /// Longest film accepted, in minutes.
    #[serde(default)]
    pub max_film_minutes: Option<i32>,
    /// Nothing released before this year.
    #[serde(default)]
    pub films_from_year: Option<i32>,
}

#[derive(Debug, Error)]
pub enum PreferencesError {
    #[error("{field}: {reason}")]
    Invalid { field: &'static str, reason: String },
    #[error(transparent)]
    Db(#[from] DbErr),
}

fn once<T: PartialEq + Copy>(list: &[T]) -> Vec<T> {
    let mut kept = Vec::with_capacity(list.len());
    for item in list {
        if !kept.contains(item) {
            kept.push(*item);
        }
    }
    kept
}

fn enumerate(words: &[&str]) -> String {
    match words {
        [] => String::new(),
        [only] => (*only).to_owned(),
        [first @ .., last] => format!("{} and {last}", first.join(", ")),
    }
}

impl Preferences {
    /// The same, tidied: no genre twice, none both liked and avoided, and numbers
    /// that make sense.
    fn checked(self) -> Result<Self, PreferencesError> {
        let invalid = |field: &'static str, reason: String| PreferencesError::Invalid { field, reason };
        let about = self.about.split_whitespace().collect::<Vec<_>>().join(" ");
        if about.chars().count() > MAX_ABOUT_CHARS {
            return Err(invalid("about", format!("at most {MAX_ABOUT_CHARS} characters")));
        }
        let liked_genres = once(&self.liked_genres);
        let avoided_genres = once(&self.avoided_genres);
        if liked_genres.iter().any(|genre| avoided_genres.contains(genre)) {
            return Err(invalid(
                "avoidedGenres",
                "a genre cannot be both liked and avoided".into(),
            ));
        }
        if self
            .max_film_minutes
            .is_some_and(|minutes| !FILM_MINUTES.contains(&minutes))
        {
            return Err(invalid(
                "maxFilmMinutes",
                format!(
                    "expected {} to {} minutes",
                    FILM_MINUTES.start(),
                    FILM_MINUTES.end()
                ),
            ));
        }
        if self.films_from_year.is_some_and(|year| !YEARS.contains(&year)) {
            return Err(invalid(
                "filmsFromYear",
                format!("expected a year from {} to {}", YEARS.start(), YEARS.end()),
            ));
        }
        Ok(Self {
            about,
            liked_genres,
            avoided_genres,
            watches: once(&self.watches),
            ..self
        })
    }

    /// What the model is told with a message, in one line. `who`: the name of the
    /// person in a conversation for several people. None when nothing was stated.
    pub fn note(&self, who: Option<&str>) -> Option<String> {
        let names = |genres: &[Genre]| {
            genres
                .iter()
                .map(|genre| genre.name())
                .collect::<Vec<_>>()
                .join(", ")
        };
        let mut said = Vec::new();
        if !self.liked_genres.is_empty() {
            said.push(format!("likes {}", names(&self.liked_genres)));
        }
        if !self.avoided_genres.is_empty() {
            said.push(format!("avoids {}", names(&self.avoided_genres)));
        }
        // Naming the three kinds says no more than naming none.
        if !self.watches.is_empty() && self.watches.len() < 3 {
            let kinds: Vec<&str> = self
                .watches
                .iter()
                .map(|kind| match kind {
                    Watched::Film => "films",
                    Watched::Series => "series",
                    Watched::Anime => "anime",
                })
                .collect();
            said.push(format!("watches {} only", enumerate(&kinds)));
        }
        match self.audience {
            Audience::All => said.push("titles must suit all ages, young children included".into()),
            Audience::From10 => said.push("titles must suit viewers from 10 years old".into()),
            Audience::From12 => said.push("titles must suit viewers from 12 years old".into()),
            Audience::From16 => said.push("titles must suit viewers from 16 years old".into()),
            Audience::Adults => {}
        }
        if let Some(minutes) = self.max_film_minutes {
            said.push(format!("films of at most {minutes} minutes"));
        }
        if let Some(year) = self.films_from_year {
            said.push(format!("nothing released before {year}"));
        }
        let mut line = said.join("; ");
        if !self.about.is_empty() {
            // Their words, kept from closing the note they travel in.
            let words = self.about.replace(['[', ']'], " ");
            if !line.is_empty() {
                line.push_str(". ");
            }
            line.push_str(&format!("In their own words: \"{}\"", words.replace('"', "'")));
        }
        if line.is_empty() {
            return None;
        }
        Some(match who {
            Some(name) => format!("[What {name} stated of their taste: {line}]"),
            None => format!("[What the person stated of their taste: {line}]"),
        })
    }
}

fn list<T: serde::de::DeserializeOwned>(json: &str) -> Vec<T> {
    store::json_list(json, "profile preferences")
}

/// A list of keys as JSON text.
fn json<T: Serialize>(list: &[T]) -> String {
    serde_json::to_string(list).unwrap_or_else(|_| "[]".to_owned())
}

#[derive(Clone)]
pub struct PreferencesStore {
    db: Db,
}

impl PreferencesStore {
    pub fn new(db: Db) -> Self {
        Self { db }
    }

    /// What a profile stated; the defaults when it stated nothing.
    pub async fn of(&self, profile_id: &str) -> Result<Preferences, DbErr> {
        let Some(row) = profile_preference::Entity::find_by_id(profile_id)
            .one(&self.db)
            .await?
        else {
            return Ok(Preferences::default());
        };
        Ok(Preferences {
            about: row.about,
            liked_genres: list(&row.liked_genres),
            avoided_genres: list(&row.avoided_genres),
            watches: list(&row.watches),
            audience: Audience::parse(&row.audience),
            max_film_minutes: row.max_film_minutes,
            films_from_year: row.films_from_year,
        })
    }

    /// Replaces what a profile stated.
    pub async fn save(&self, profile_id: &str, stated: Preferences) -> Result<Preferences, PreferencesError> {
        let stated = stated.checked()?;
        let row = profile_preference::ActiveModel {
            profile_id: Set(profile_id.to_owned()),
            about: Set(stated.about.clone()),
            liked_genres: Set(json(&stated.liked_genres)),
            avoided_genres: Set(json(&stated.avoided_genres)),
            watches: Set(json(&stated.watches)),
            audience: Set(stated.audience.as_str().to_owned()),
            max_film_minutes: Set(stated.max_film_minutes),
            films_from_year: Set(stated.films_from_year),
            updated_at: Set(store::now()),
        };
        // One statement: two first saves at once must not both insert.
        profile_preference::Entity::insert(row)
            .on_conflict(
                OnConflict::column(profile_preference::Column::ProfileId)
                    .update_columns([
                        profile_preference::Column::About,
                        profile_preference::Column::LikedGenres,
                        profile_preference::Column::AvoidedGenres,
                        profile_preference::Column::Watches,
                        profile_preference::Column::Audience,
                        profile_preference::Column::MaxFilmMinutes,
                        profile_preference::Column::FilmsFromYear,
                        profile_preference::Column::UpdatedAt,
                    ])
                    .to_owned(),
            )
            .exec_without_returning(&self.db)
            .await?;
        Ok(stated)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nothing_stated_gives_no_note() {
        assert_eq!(Preferences::default().note(None), None);
        let all_kinds = Preferences {
            watches: vec![Watched::Film, Watched::Series, Watched::Anime],
            ..Preferences::default()
        };
        assert_eq!(all_kinds.note(None), None);
    }

    #[test]
    fn the_note_says_what_was_stated_in_one_line() {
        let stated = Preferences {
            about: "J'aime la SF posée [et] les \"thrillers\" lents.".into(),
            liked_genres: vec![Genre::ScienceFiction, Genre::Thriller],
            avoided_genres: vec![Genre::Horror],
            watches: vec![Watched::Film, Watched::Series],
            audience: Audience::From12,
            max_film_minutes: Some(120),
            films_from_year: Some(1980),
        };
        assert_eq!(
            stated.note(None).as_deref(),
            Some(
                "[What the person stated of their taste: likes Science Fiction, Thriller; avoids Horror; \
                 watches films and series only; titles must suit viewers from 12 years old; films of at most \
                 120 minutes; nothing released before 1980. In their own words: \"J'aime la SF posée  et  les \
                 'thrillers' lents.\"]"
            )
        );
        let named = Preferences {
            avoided_genres: vec![Genre::Romance],
            ..Preferences::default()
        };
        assert_eq!(
            named.note(Some("Camille")).as_deref(),
            Some("[What Camille stated of their taste: avoids Romance]")
        );
    }

    #[test]
    fn what_is_saved_is_tidied_and_checked() {
        let tidy = Preferences {
            about: "  Deux   mots \n ici ".into(),
            liked_genres: vec![Genre::Drama, Genre::Drama],
            ..Preferences::default()
        }
        .checked()
        .unwrap();
        assert_eq!(tidy.about, "Deux mots ici");
        assert_eq!(tidy.liked_genres, vec![Genre::Drama]);

        let both = Preferences {
            liked_genres: vec![Genre::Horror],
            avoided_genres: vec![Genre::Horror],
            ..Preferences::default()
        };
        assert!(both.checked().is_err());
        let long = Preferences {
            about: "a".repeat(MAX_ABOUT_CHARS + 1),
            ..Preferences::default()
        };
        assert!(long.checked().is_err());
        let short_film = Preferences {
            max_film_minutes: Some(5),
            ..Preferences::default()
        };
        assert!(short_film.checked().is_err());
        let old = Preferences {
            films_from_year: Some(1500),
            ..Preferences::default()
        };
        assert!(old.checked().is_err());
    }
}
