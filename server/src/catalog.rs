//! Search, discovery and details of titles: what TMDB knows, in the shape the app shows, with the
//! anime rule and the TMDB cache (docs/conception/06-connecteurs.md, section 2).
//!
//! Nothing here knows Radarr or Sonarr: the state of a title in the library is added by
//! the routes, from [`crate::library`].

use std::collections::HashMap;

use chrono::Duration;
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, Set, sea_query::OnConflict};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use thiserror::Error;
use utoipa::ToSchema;

use crate::{
    connectors::{
        ConnectorError,
        tmdb::{self, DiscoverQuery, MediaType, Relation, Sort, TmdbClient},
    },
    settings::{SettingsError, SettingsStore, TmdbSettings, secret_names},
    store::{
        self, Db,
        entities::{title, tmdb_cache},
    },
};

const POSTER_BASE_URL: &str = "https://image.tmdb.org/t/p/w342";
const ANIMATION_GENRE: i32 = 16;
/// People listed in the detail of a title.
const CAST_SHOWN: usize = 8;

const SEARCH_TTL_HOURS: i64 = 1;
const DETAILS_TTL_HOURS: i64 = 24;
const GENRES_TTL_HOURS: i64 = 24 * 7;

/// Longest search text accepted.
pub const MAX_QUERY_CHARS: usize = 200;
/// TMDB serves no page beyond this one.
pub const MAX_PAGE: u32 = 500;

#[derive(Debug, Error)]
pub enum CatalogError {
    #[error("the TMDB key is not configured")]
    MissingKey,
    #[error("TMDB has no such title")]
    NotFound,
    #[error("unknown genre \"{name}\"; known genres: {}", known.join(", "))]
    UnknownGenre { name: String, known: Vec<String> },
    #[error(transparent)]
    Connector(ConnectorError),
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    Db(#[from] sea_orm::DbErr),
}

impl From<ConnectorError> for CatalogError {
    fn from(err: ConnectorError) -> Self {
        match err {
            ConnectorError::NotFound { .. } => CatalogError::NotFound,
            other => CatalogError::Connector(other),
        }
    }
}

/// What TMDB says of a title, in the language of the TMDB settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct TitleInfo {
    pub media_type: MediaType,
    pub tmdb_id: i32,
    pub title: String,
    pub original_title: Option<String>,
    pub year: Option<i32>,
    /// Animation from Japan. An anime series is added to Sonarr with the `anime` type.
    pub is_anime: bool,
    pub genres: Vec<String>,
    /// Series only, and only in the detail of a title.
    pub seasons: Option<i32>,
    /// Series only, and only in the detail of a title.
    pub episodes: Option<i32>,
    /// Out of 10. Absent when nobody voted.
    pub tmdb_rating: Option<f64>,
    pub poster_url: Option<String>,
    pub overview: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
pub struct CastMember {
    pub name: String,
    pub character: Option<String>,
}

/// A title with what only its detail gives.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleDetails {
    pub info: TitleInfo,
    pub tvdb_id: Option<i32>,
    pub imdb_id: Option<String>,
    pub runtime_minutes: Option<i32>,
    pub poster_path: Option<String>,
    pub cast: Vec<CastMember>,
    pub directors: Vec<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct SearchPage {
    pub items: Vec<TitleInfo>,
    pub page: u32,
    pub total_pages: u32,
}

/// What a discovery filters on, with genres by name.
#[derive(Debug, Clone, Default)]
pub struct Criteria {
    /// In the language of the TMDB settings or in English. A title must carry them all.
    pub genres: Vec<String>,
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    /// Animation from Japan only.
    pub anime_only: bool,
    /// Films only.
    pub max_runtime_minutes: Option<i32>,
    pub sort: Sort,
}

/// Genre names are also matched in this language, whatever the settings say.
const ENGLISH: &str = "en-US";
const JAPAN: &str = "JP";

#[derive(Clone)]
pub struct Catalog {
    db: Db,
    settings: SettingsStore,
    http: reqwest::Client,
    tmdb_base_url: String,
}

impl Catalog {
    pub fn new(db: Db, settings: SettingsStore, http: reqwest::Client, tmdb_base_url: String) -> Self {
        Self {
            db,
            settings,
            http,
            tmdb_base_url,
        }
    }

    /// The TMDB client and the language to ask for.
    async fn client(&self) -> Result<(TmdbClient, String), CatalogError> {
        let key = self
            .settings
            .secret(secret_names::TMDB_API_KEY)
            .await?
            .ok_or(CatalogError::MissingKey)?;
        let language = self.settings.load::<TmdbSettings>().await?.language;
        Ok((
            TmdbClient::new(self.http.clone(), &self.tmdb_base_url, &key),
            language,
        ))
    }

    /// Searches by text among films, series, or both when `scope` is `None`.
    pub async fn search(
        &self,
        query: &str,
        scope: Option<MediaType>,
        page: u32,
    ) -> Result<SearchPage, CatalogError> {
        let (client, language) = self.client().await?;
        let key = format!(
            "search|{}|{language}|{page}|{}",
            scope.map_or("multi", MediaType::as_str),
            query.to_lowercase()
        );
        self.cached(&key, Duration::hours(SEARCH_TTL_HOURS), || async {
            let response = client.search(scope, query, page, &language).await?;
            let mut genres = HashMap::new();
            for media_type in [MediaType::Movie, MediaType::Tv] {
                if scope.is_none_or(|s| s == media_type) {
                    genres.insert(
                        media_type,
                        self.genre_names(&client, media_type, &language).await?,
                    );
                }
            }
            Ok(SearchPage {
                items: response
                    .results
                    .into_iter()
                    .filter_map(|result| search_item(result, scope, &genres))
                    .collect(),
                page: response.page,
                total_pages: response.total_pages.min(MAX_PAGE),
            })
        })
        .await
    }

    /// Lists films or series by criteria, without text.
    pub async fn discover(
        &self,
        media_type: MediaType,
        criteria: &Criteria,
        page: u32,
    ) -> Result<SearchPage, CatalogError> {
        let (client, language) = self.client().await?;
        let names = self.genre_names(&client, media_type, &language).await?;
        let english = self.genre_names(&client, media_type, ENGLISH).await?;
        let mut genre_ids = Vec::new();
        for wanted in &criteria.genres {
            let id = genre_id(wanted, &names)
                .or_else(|| genre_id(wanted, &english))
                .ok_or_else(|| {
                    let mut known: Vec<String> = names.values().cloned().collect();
                    known.sort();
                    CatalogError::UnknownGenre {
                        name: wanted.clone(),
                        known,
                    }
                })?;
            if !genre_ids.contains(&id) {
                genre_ids.push(id);
            }
        }
        if criteria.anime_only && !genre_ids.contains(&ANIMATION_GENRE) {
            genre_ids.push(ANIMATION_GENRE);
        }
        let query = DiscoverQuery {
            genre_ids,
            year_from: criteria.year_from,
            year_to: criteria.year_to,
            origin_country: criteria.anime_only.then(|| JAPAN.to_owned()),
            max_runtime_minutes: criteria
                .max_runtime_minutes
                .filter(|_| media_type == MediaType::Movie),
            sort: criteria.sort,
        };
        let key = format!("discover|{}|{language}|{page}|{query:?}", media_type.as_str());
        self.cached(&key, Duration::hours(SEARCH_TTL_HOURS), || async {
            let response = client.discover(media_type, &query, page, &language).await?;
            Ok(page_of(response, media_type, names))
        })
        .await
    }

    /// Titles TMDB relates to one title.
    pub async fn related(
        &self,
        media_type: MediaType,
        tmdb_id: i32,
        relation: Relation,
        page: u32,
    ) -> Result<SearchPage, CatalogError> {
        let (client, language) = self.client().await?;
        let names = self.genre_names(&client, media_type, &language).await?;
        let key = format!(
            "{}|{}|{tmdb_id}|{language}|{page}",
            relation.as_str(),
            media_type.as_str()
        );
        self.cached(&key, Duration::hours(SEARCH_TTL_HOURS), || async {
            let response = client
                .related(media_type, tmdb_id, relation, page, &language)
                .await?;
            Ok(page_of(response, media_type, names))
        })
        .await
    }

    pub async fn details(&self, media_type: MediaType, tmdb_id: i32) -> Result<TitleDetails, CatalogError> {
        let (client, language) = self.client().await?;
        let key = format!("details|{}|{tmdb_id}|{language}", media_type.as_str());
        self.cached(&key, Duration::hours(DETAILS_TTL_HOURS), || async {
            let details = client.details(media_type, tmdb_id, &language).await?;
            title_details(media_type, details).ok_or(CatalogError::NotFound)
        })
        .await
    }

    async fn genre_names(
        &self,
        client: &TmdbClient,
        media_type: MediaType,
        language: &str,
    ) -> Result<HashMap<i32, String>, CatalogError> {
        let key = format!("genres|{}|{language}", media_type.as_str());
        let names: Vec<(i32, String)> = self
            .cached(&key, Duration::hours(GENRES_TTL_HOURS), || async {
                let genres = client.genres(media_type, language).await?;
                Ok(genres.into_iter().map(|g| (g.id, g.name)).collect())
            })
            .await?;
        Ok(names.into_iter().collect())
    }

    /// Answers from the cache while it is fresh; otherwise fetches and keeps the answer.
    async fn cached<T, F, Fut>(&self, key: &str, ttl: Duration, fetch: F) -> Result<T, CatalogError>
    where
        T: Serialize + DeserializeOwned,
        F: FnOnce() -> Fut,
        Fut: Future<Output = Result<T, CatalogError>>,
    {
        let hashed = hex::encode(Sha256::digest(key.as_bytes()));
        if let Some(row) = tmdb_cache::Entity::find_by_id(hashed.clone())
            .one(&self.db)
            .await?
            && row.expires_at > store::now()
            && let Ok(value) = serde_json::from_str(&row.body)
        {
            return Ok(value);
        }
        let value = fetch().await?;
        if let Ok(body) = serde_json::to_string(&value) {
            tmdb_cache::Entity::insert(tmdb_cache::ActiveModel {
                key: Set(hashed),
                body: Set(body),
                expires_at: Set(store::now() + ttl),
            })
            .on_conflict(
                OnConflict::column(tmdb_cache::Column::Key)
                    .update_columns([tmdb_cache::Column::Body, tmdb_cache::Column::ExpiresAt])
                    .to_owned(),
            )
            .exec(&self.db)
            .await?;
        }
        Ok(value)
    }

    /// Deletes the cache entries that are no longer fresh.
    pub async fn purge_cache(&self) -> Result<(), sea_orm::DbErr> {
        tmdb_cache::Entity::delete_many()
            .filter(tmdb_cache::Column::ExpiresAt.lt(store::now()))
            .exec(&self.db)
            .await?;
        Ok(())
    }

    /// Keeps a local copy of a title Askarr acted on, and returns it.
    pub async fn remember(&self, details: &TitleDetails) -> Result<title::Model, CatalogError> {
        let info = &details.info;
        let genres = serde_json::to_string(&info.genres).unwrap_or_else(|_| "[]".into());
        title::Entity::insert(title::ActiveModel {
            id: Set(store::new_id()),
            media_type: Set(info.media_type.as_str().to_owned()),
            tmdb_id: Set(info.tmdb_id),
            tvdb_id: Set(details.tvdb_id),
            imdb_id: Set(details.imdb_id.clone()),
            title: Set(info.title.clone()),
            original_title: Set(info.original_title.clone()),
            year: Set(info.year),
            is_anime: Set(info.is_anime),
            genres: Set(genres),
            runtime_minutes: Set(details.runtime_minutes),
            seasons: Set(info.seasons),
            episodes: Set(info.episodes),
            tmdb_rating: Set(info.tmdb_rating),
            poster_path: Set(details.poster_path.clone()),
            overview: Set(info.overview.clone()),
            fetched_at: Set(store::now()),
        })
        .on_conflict(
            // The id of a title already known is kept: additions point at it.
            OnConflict::columns([title::Column::MediaType, title::Column::TmdbId])
                .update_columns([
                    title::Column::TvdbId,
                    title::Column::ImdbId,
                    title::Column::Title,
                    title::Column::OriginalTitle,
                    title::Column::Year,
                    title::Column::IsAnime,
                    title::Column::Genres,
                    title::Column::RuntimeMinutes,
                    title::Column::Seasons,
                    title::Column::Episodes,
                    title::Column::TmdbRating,
                    title::Column::PosterPath,
                    title::Column::Overview,
                    title::Column::FetchedAt,
                ])
                .to_owned(),
        )
        .exec(&self.db)
        .await?;
        title::Entity::find()
            .filter(title::Column::MediaType.eq(info.media_type.as_str()))
            .filter(title::Column::TmdbId.eq(info.tmdb_id))
            .one(&self.db)
            .await?
            .ok_or_else(|| sea_orm::DbErr::RecordNotFound("title just written".into()).into())
    }
}

/// The local copy of a title, in the shape the app shows. `None` when the row holds a
/// media type this server does not know.
pub fn stored_title(row: &title::Model) -> Option<TitleInfo> {
    Some(TitleInfo {
        media_type: MediaType::parse(&row.media_type)?,
        tmdb_id: row.tmdb_id,
        title: row.title.clone(),
        original_title: row.original_title.clone(),
        year: row.year,
        is_anime: row.is_anime,
        genres: serde_json::from_str(&row.genres).unwrap_or_default(),
        seasons: row.seasons,
        episodes: row.episodes,
        tmdb_rating: row.tmdb_rating,
        poster_url: poster_url(row.poster_path.as_deref()),
        overview: row.overview.clone(),
    })
}

/// Askarr's rule, since TMDB has no "anime" type: animation from Japan, or animation in
/// Japanese when TMDB gives no country.
fn is_anime(genre_ids: &[i32], origin_countries: &[String], original_language: Option<&str>) -> bool {
    if !genre_ids.contains(&ANIMATION_GENRE) {
        return false;
    }
    if origin_countries.is_empty() {
        original_language == Some("ja")
    } else {
        origin_countries.iter().any(|c| c == "JP")
    }
}

/// A page of titles that are all of one kind.
fn page_of(response: tmdb::SearchResponse, media_type: MediaType, names: HashMap<i32, String>) -> SearchPage {
    let genres = HashMap::from([(media_type, names)]);
    SearchPage {
        items: response
            .results
            .into_iter()
            .filter_map(|result| search_item(result, Some(media_type), &genres))
            .collect(),
        page: response.page,
        total_pages: response.total_pages.min(MAX_PAGE),
    }
}

/// Lower case, without accents, spaces or punctuation: `Science-Fiction` and
/// `science fiction` are the same genre.
fn fold(text: &str) -> String {
    text.to_lowercase()
        .chars()
        .filter_map(|c| match c {
            'à' | 'â' | 'ä' => Some('a'),
            'é' | 'è' | 'ê' | 'ë' => Some('e'),
            'î' | 'ï' => Some('i'),
            'ô' | 'ö' => Some('o'),
            'ù' | 'û' | 'ü' => Some('u'),
            'ç' => Some('c'),
            c if c.is_alphanumeric() => Some(c),
            _ => None,
        })
        .collect()
}

/// The genre a name designates: the one called exactly so, else the one whose name
/// contains it (`science-fiction` for the series genre "Science-Fiction & Fantastique").
fn genre_id(wanted: &str, names: &HashMap<i32, String>) -> Option<i32> {
    let wanted = fold(wanted);
    if wanted.is_empty() {
        return None;
    }
    let mut folded: Vec<(i32, String)> = names.iter().map(|(id, name)| (*id, fold(name))).collect();
    folded.sort();
    folded
        .iter()
        .find(|(_, name)| *name == wanted)
        .or_else(|| folded.iter().find(|(_, name)| name.contains(&wanted)))
        .map(|(id, _)| *id)
}

fn poster_url(path: Option<&str>) -> Option<String> {
    path.filter(|p| !p.is_empty())
        .map(|p| format!("{POSTER_BASE_URL}{p}"))
}

/// The year of a TMDB date such as `1998-04-03`.
fn year_of(date: Option<&str>) -> Option<i32> {
    date?.get(..4)?.parse().ok()
}

/// One decimal; TMDB gives 0 to a title nobody voted for.
fn rating(vote_average: Option<f64>) -> Option<f64> {
    vote_average
        .filter(|v| *v > 0.0)
        .map(|v| (v * 10.0).round() / 10.0)
}

fn non_empty(text: Option<String>) -> Option<String> {
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty())
}

fn search_item(
    result: tmdb::SearchResult,
    scope: Option<MediaType>,
    genres: &HashMap<MediaType, HashMap<i32, String>>,
) -> Option<TitleInfo> {
    // A search on both kinds also returns people: they have no media type Askarr knows.
    let media_type = scope.or_else(|| result.media_type.as_deref().and_then(MediaType::parse))?;
    let (title, original_title, date) = match media_type {
        MediaType::Movie => (result.title, result.original_title, result.release_date),
        MediaType::Tv => (result.name, result.original_name, result.first_air_date),
    };
    let names = genres.get(&media_type);
    Some(TitleInfo {
        media_type,
        tmdb_id: result.id,
        title: non_empty(title)?,
        original_title: non_empty(original_title),
        year: year_of(date.as_deref()),
        is_anime: is_anime(
            &result.genre_ids,
            &result.origin_country,
            result.original_language.as_deref(),
        ),
        genres: result
            .genre_ids
            .iter()
            .filter_map(|id| names?.get(id).cloned())
            .collect(),
        seasons: None,
        episodes: None,
        tmdb_rating: rating(result.vote_average),
        poster_url: poster_url(result.poster_path.as_deref()),
        overview: non_empty(result.overview),
    })
}

fn title_details(media_type: MediaType, details: tmdb::Details) -> Option<TitleDetails> {
    let (title, original_title, date) = match media_type {
        MediaType::Movie => (details.title, details.original_title, details.release_date),
        MediaType::Tv => (details.name, details.original_name, details.first_air_date),
    };
    let genre_ids: Vec<i32> = details.genres.iter().map(|g| g.id).collect();
    let directed = |jobs: &[&str]| -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        for member in &details.credits.crew {
            if member.job.as_deref().is_some_and(|job| jobs.contains(&job)) && !names.contains(&member.name) {
                names.push(member.name.clone());
            }
        }
        names
    };
    let directors = match media_type {
        MediaType::Movie => directed(&["Director"]),
        MediaType::Tv if details.created_by.is_empty() => directed(&["Series Director", "Director"]),
        MediaType::Tv => details.created_by.iter().map(|p| p.name.clone()).collect(),
    };
    let for_series = |value: Option<i32>| value.filter(|_| media_type == MediaType::Tv);
    Some(TitleDetails {
        info: TitleInfo {
            media_type,
            tmdb_id: details.id,
            title: non_empty(title)?,
            original_title: non_empty(original_title),
            year: year_of(date.as_deref()),
            is_anime: is_anime(
                &genre_ids,
                &details.origin_country,
                details.original_language.as_deref(),
            ),
            genres: details.genres.into_iter().map(|g| g.name).collect(),
            seasons: for_series(details.number_of_seasons),
            episodes: for_series(details.number_of_episodes),
            tmdb_rating: rating(details.vote_average),
            poster_url: poster_url(details.poster_path.as_deref()),
            overview: non_empty(details.overview),
        },
        tvdb_id: details.external_ids.tvdb_id.filter(|id| *id > 0),
        imdb_id: non_empty(details.external_ids.imdb_id.or(details.imdb_id)),
        runtime_minutes: details
            .runtime
            .filter(|minutes| *minutes > 0 && media_type == MediaType::Movie),
        poster_path: non_empty(details.poster_path),
        cast: details
            .credits
            .cast
            .into_iter()
            .take(CAST_SHOWN)
            .map(|member| CastMember {
                name: member.name,
                character: non_empty(member.character),
            })
            .collect(),
        directors,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn countries(codes: &[&str]) -> Vec<String> {
        codes.iter().map(|c| (*c).to_owned()).collect()
    }

    #[test]
    fn anime_is_animation_from_japan() {
        assert!(is_anime(&[16, 10759], &countries(&["JP"]), Some("ja")));
        // Animation from elsewhere, and a live-action Japanese title.
        assert!(!is_anime(&[16, 35], &countries(&["US"]), Some("en")));
        assert!(!is_anime(&[18], &countries(&["JP"]), Some("ja")));
        // A co-production counts.
        assert!(is_anime(&[16], &countries(&["US", "JP"]), Some("en")));
    }

    #[test]
    fn without_a_country_the_language_decides() {
        assert!(is_anime(&[16], &[], Some("ja")));
        assert!(!is_anime(&[16], &[], Some("en")));
        assert!(!is_anime(&[16], &[], None));
    }

    #[test]
    fn dates_ratings_and_posters() {
        assert_eq!(year_of(Some("1998-04-03")), Some(1998));
        assert_eq!(year_of(Some("")), None);
        assert_eq!(year_of(None), None);
        assert_eq!(rating(Some(8.456)), Some(8.5));
        assert_eq!(rating(Some(0.0)), None);
        assert_eq!(
            poster_url(Some("/abc.jpg")).as_deref(),
            Some("https://image.tmdb.org/t/p/w342/abc.jpg")
        );
        assert_eq!(poster_url(Some("")), None);
    }
}
