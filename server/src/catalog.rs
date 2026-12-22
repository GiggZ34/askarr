//! Search, discovery and details of titles: what TMDB knows, in the shape the app shows, with the
//! anime rule and the TMDB cache (docs/conception/06-connecteurs.md, section 2).
//!
//! Nothing here knows Radarr or Sonarr: the state of a title in the library is added by
//! the routes, from [`crate::library`].

use std::collections::HashMap;

use chrono::{Duration, NaiveDate};
use sea_orm::{ColumnTrait, EntityTrait, QueryFilter, Set, sea_query::OnConflict};
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use sha2::{Digest, Sha256};
use thiserror::Error;
use utoipa::ToSchema;

use crate::{
    connectors::{
        ConnectorError,
        tmdb::{self, DiscoverQuery, ExternalSource, MediaType, Relation, Sort, TmdbClient},
    },
    settings::{SettingsError, SettingsStore, TmdbSettings, secret_names},
    store::{
        self, Db,
        entities::{title, tmdb_cache},
    },
};

const POSTER_BASE_URL: &str = "https://image.tmdb.org/t/p/w342";
const BACKDROP_BASE_URL: &str = "https://image.tmdb.org/t/p/w1280";
const STILL_BASE_URL: &str = "https://image.tmdb.org/t/p/w780";
const PORTRAIT_BASE_URL: &str = "https://image.tmdb.org/t/p/w185";
const ANIMATION_GENRE: i32 = 16;
/// People listed in the detail of a title.
const CAST_SHOWN: usize = 12;
/// Pictures listed in the detail of a title, besides its backdrop.
const STILLS_SHOWN: usize = 10;

const SEARCH_TTL_HOURS: i64 = 1;
const DETAILS_TTL_HOURS: i64 = 24;
const GENRES_TTL_HOURS: i64 = 24 * 7;
const WATCH_LISTS_TTL_HOURS: i64 = 24;
const TITLE_OFFERS_TTL_HOURS: i64 = 12;
/// A series TMDB does not know yet is asked for again the next day.
const FIND_TTL_HOURS: i64 = 24;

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
    /// A title still to come: when, and where, it comes out. Absent once it is out.
    #[serde(default)]
    pub upcoming: Option<Upcoming>,
}

/// Where a title still to come comes out first.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum ReleaseKind {
    /// In the cinemas of the country of the settings.
    Cinema,
    /// On a streaming platform or a channel, named when it is known.
    Platform,
    /// Somewhere TMDB does not say.
    Release,
}

/// When a title still to come comes out, as the app says it: "In cinemas on 16 December",
/// "On Netflix on 14 January", "Season 3 on Apple TV+ on 9 January".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Upcoming {
    pub date: NaiveDate,
    pub kind: ReleaseKind,
    pub platform: Option<String>,
    /// Series: the season that starts then. Absent for a series that starts.
    pub season: Option<i32>,
}

/// Today, where the server is: its `TZ`. In UTC, a French evening after midnight
/// would still be the day before.
pub fn today() -> NaiveDate {
    chrono::Local::now().date_naive()
}

/// Whether a title out on `date` is still to come: on the day itself, it is out.
pub fn still_to_come(date: NaiveDate, today: NaiveDate) -> bool {
    date > today
}

/// The title still to come, from the date of a list: where is not known there.
fn upcoming_on(date: Option<&str>, today: NaiveDate) -> Option<Upcoming> {
    let date = NaiveDate::parse_from_str(date?, "%Y-%m-%d").ok()?;
    still_to_come(date, today).then_some(Upcoming {
        date,
        kind: ReleaseKind::Release,
        platform: None,
        season: None,
    })
}

/// The first release of a film still to come in a country: in its cinemas, or else on
/// a platform. None once it is out there.
fn film_release(dates: &tmdb::ReleaseDates, region: &str, today: NaiveDate) -> Option<Upcoming> {
    const CINEMA: [i32; 2] = [2, 3];
    const DIGITAL: i32 = 4;
    let releases = &dates
        .results
        .iter()
        .find(|country| country.iso_3166_1 == region)?
        .release_dates;
    let day = |release: &tmdb::ReleaseDate| {
        NaiveDate::parse_from_str(release.release_date.get(..10)?, "%Y-%m-%d").ok()
    };
    // Already out, in cinemas or on a platform: nothing to wait for.
    if releases
        .iter()
        .filter(|release| CINEMA.contains(&release.kind) || release.kind == DIGITAL)
        .filter_map(day)
        .any(|date| !still_to_come(date, today))
    {
        return None;
    }
    let first = |kinds: &[i32]| {
        releases
            .iter()
            .filter(|release| kinds.contains(&release.kind))
            .filter_map(|release| Some((day(release)?, release)))
            .min_by_key(|(date, _)| *date)
    };
    if let Some((date, _)) = first(&CINEMA) {
        return Some(Upcoming {
            date,
            kind: ReleaseKind::Cinema,
            platform: None,
            season: None,
        });
    }
    let (date, release) = first(&[DIGITAL])?;
    Some(Upcoming {
        date,
        kind: ReleaseKind::Platform,
        platform: release.note.clone().filter(|note| !note.trim().is_empty()),
        season: None,
    })
}

/// A series that starts, or the next season of one, and where it airs.
fn series_release(details: &tmdb::Details, today: NaiveDate) -> Option<Upcoming> {
    let network = details.networks.first().map(|network| network.name.clone());
    let kind = if network.is_some() {
        ReleaseKind::Platform
    } else {
        ReleaseKind::Release
    };
    let parse = |date: Option<&str>| NaiveDate::parse_from_str(date?, "%Y-%m-%d").ok();
    if let Some(first) = parse(details.first_air_date.as_deref())
        && still_to_come(first, today)
    {
        return Some(Upcoming {
            date: first,
            kind,
            platform: network,
            season: None,
        });
    }
    let next = details.next_episode_to_air.as_ref()?;
    let date = parse(next.air_date.as_deref())?;
    // A season under way is not to come: only its first episode starts one.
    (next.episode_number == 1 && still_to_come(date, today)).then_some(Upcoming {
        date,
        kind,
        platform: network,
        season: Some(next.season_number),
    })
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct CastMember {
    pub name: String,
    pub character: Option<String>,
    pub photo_url: Option<String>,
}

/// The trailer of a title, on YouTube.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct Trailer {
    pub name: Option<String>,
    /// Page of the video.
    pub url: String,
    pub thumbnail_url: String,
}

/// A title with what only its detail gives.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TitleDetails {
    pub info: TitleInfo,
    pub tvdb_id: Option<i32>,
    pub imdb_id: Option<String>,
    pub runtime_minutes: Option<i32>,
    pub poster_path: Option<String>,
    pub backdrop_url: Option<String>,
    pub tagline: Option<String>,
    /// First release of a film, first broadcast of a series.
    pub release_date: Option<NaiveDate>,
    /// Two-letter codes, such as `JP`.
    pub countries: Vec<String>,
    /// Two-letter code, such as `ja`.
    pub original_language: Option<String>,
    pub tmdb_votes: Option<i32>,
    pub trailer: Option<Trailer>,
    /// Wide pictures of the title, without its backdrop.
    pub images: Vec<String>,
    pub cast: Vec<CastMember>,
    pub directors: Vec<String>,
    /// Themes and moods from TMDB, in English.
    #[serde(default)]
    pub keywords: Vec<String>,
    /// Series: their seasons in order, without the specials.
    #[serde(default)]
    pub season_list: Vec<SeasonInfo>,
}

/// One season of a series, as its detail lists it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SeasonInfo {
    pub number: i32,
    pub episodes: i32,
}

/// One episode of a season, in the language of the TMDB settings.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EpisodeInfo {
    pub number: i32,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub air_date: Option<NaiveDate>,
    pub runtime_minutes: Option<i32>,
    pub still_url: Option<String>,
}

/// What a viewer wrote of a title on TMDB.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ViewerReview {
    /// Out of 10, when they gave one.
    pub rating: Option<f64>,
    pub text: String,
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
    /// Titles still to come only: out in the coming months.
    pub upcoming: bool,
    pub sort: Sort,
}

/// TMDB lookups run at the same time for one request: more would be answered 429.
pub const LOOKUPS_AT_ONCE: usize = 8;

/// How far ahead titles still to come are looked for.
const UPCOMING_DAYS: i64 = 270;

/// A ready-made list of titles, to browse without searching.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shelf {
    /// What many people watch this week: films, series, or both.
    Trending(Option<MediaType>),
    /// The most popular films, or series.
    Popular(MediaType),
    /// Films about to be released, or just released, in the country of the settings.
    UpcomingMovies,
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
            self.mixed_page(&client, &language, response, scope).await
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
            released_from: criteria.upcoming.then(|| today() + Duration::days(1)),
            released_to: criteria.upcoming.then(|| today() + Duration::days(UPCOMING_DAYS)),
            sort: criteria.sort,
        };
        let key = format!("discover|{}|{language}|{page}|{query:?}", media_type.as_str());
        self.cached(&key, Duration::hours(SEARCH_TTL_HOURS), || async {
            let response = client.discover(media_type, &query, page, &language).await?;
            Ok(page_of(response, media_type, names))
        })
        .await
    }

    /// One of the ready-made lists.
    pub async fn shelf(&self, shelf: Shelf, page: u32) -> Result<SearchPage, CatalogError> {
        match shelf {
            Shelf::Popular(media_type) => self.discover(media_type, &Criteria::default(), page).await,
            Shelf::Trending(scope) => {
                let (client, language) = self.client().await?;
                let key = format!(
                    "trending|{}|{language}|{page}",
                    scope.map_or("all", MediaType::as_str)
                );
                self.cached(&key, Duration::hours(SEARCH_TTL_HOURS), || async {
                    let response = client.trending(scope, page, &language).await?;
                    self.mixed_page(&client, &language, response, scope).await
                })
                .await
            }
            Shelf::UpcomingMovies => {
                let (client, language) = self.client().await?;
                let region = self.settings.load::<TmdbSettings>().await?.region;
                let names = self.genre_names(&client, MediaType::Movie, &language).await?;
                let key = format!("upcoming|{region}|{language}|{page}");
                self.cached(&key, Duration::hours(SEARCH_TTL_HOURS), || async {
                    let response = client.upcoming(page, &language, &region).await?;
                    Ok(page_of(response, MediaType::Movie, names))
                })
                .await
            }
        }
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
        let region = self.settings.load::<TmdbSettings>().await?.region;
        // `v3`: the details kept before the dates of the titles still to come are not
        // read again.
        // `v4`: with the keywords.
        // `v5`: with the seasons of a series.
        let key = format!("details|v5|{}|{tmdb_id}|{language}|{region}", media_type.as_str());
        let today = today();
        let mut details = self
            .cached(&key, Duration::hours(DETAILS_TTL_HOURS), || async {
                let details = client.details(media_type, tmdb_id, &language).await?;
                title_details(media_type, details, &language, &region, today).ok_or(CatalogError::NotFound)
            })
            .await?;
        // Kept for a day: a date passed since is no longer to come.
        details.info.upcoming = details
            .info
            .upcoming
            .filter(|upcoming| still_to_come(upcoming.date, today));
        Ok(details)
    }

    /// The episodes of one season of a series, in order.
    pub async fn season(&self, tmdb_id: i32, season: i32) -> Result<Vec<EpisodeInfo>, CatalogError> {
        let (client, language) = self.client().await?;
        let key = format!("season|{tmdb_id}|{season}|{language}");
        self.cached(&key, Duration::hours(DETAILS_TTL_HOURS), || async {
            let mut episodes: Vec<EpisodeInfo> = client
                .season(tmdb_id, season, &language)
                .await?
                .episodes
                .into_iter()
                .map(|episode| EpisodeInfo {
                    number: episode.episode_number,
                    name: non_empty(episode.name),
                    overview: non_empty(episode.overview),
                    air_date: episode
                        .air_date
                        .as_deref()
                        .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
                    runtime_minutes: episode.runtime.filter(|minutes| *minutes > 0),
                    still_url: image_url(STILL_BASE_URL, episode.still_path.as_deref()),
                })
                .collect();
            episodes.sort_by_key(|episode| episode.number);
            Ok(episodes)
        })
        .await
    }

    /// The reviews viewers wrote of a title on TMDB, the first page, without the empty ones.
    pub async fn viewer_reviews(
        &self,
        media_type: MediaType,
        tmdb_id: i32,
    ) -> Result<Vec<ViewerReview>, CatalogError> {
        let (client, _) = self.client().await?;
        let key = format!("reviews|{}|{tmdb_id}", media_type.as_str());
        self.cached(&key, Duration::hours(DETAILS_TTL_HOURS), || async {
            let reviews = client.reviews(media_type, tmdb_id).await?;
            Ok(reviews
                .results
                .into_iter()
                .filter(|review| !review.content.trim().is_empty())
                .map(|review| ViewerReview {
                    rating: review.author_details.rating,
                    text: review.content.trim().to_owned(),
                })
                .collect())
        })
        .await
    }

    /// The TMDB id of a series from its TVDB id, or from its IMDb id when TMDB does not
    /// know the first. Sonarr names its series by TVDB and does not always know TMDB's id.
    pub async fn series_tmdb_id(
        &self,
        tvdb_id: Option<i32>,
        imdb_id: Option<&str>,
    ) -> Result<Option<i32>, CatalogError> {
        let tvdb_id = tvdb_id.filter(|id| *id > 0);
        let imdb_id = imdb_id.filter(|id| is_imdb_id(id));
        if tvdb_id.is_none() && imdb_id.is_none() {
            return Ok(None);
        }
        let (client, _) = self.client().await?;
        let key = format!(
            "find|tv|{}|{}",
            tvdb_id.unwrap_or_default(),
            imdb_id.unwrap_or_default()
        );
        self.cached(&key, Duration::hours(FIND_TTL_HOURS), || async {
            if let Some(tvdb_id) = tvdb_id {
                let by_tvdb = client.find(&tvdb_id.to_string(), ExternalSource::Tvdb).await?;
                if let Some(found) = by_tvdb.tv_results.first() {
                    return Ok(Some(found.id));
                }
            }
            let Some(imdb_id) = imdb_id else {
                return Ok(None);
            };
            let by_imdb = client.find(imdb_id, ExternalSource::Imdb).await?;
            Ok(by_imdb.tv_results.first().map(|found| found.id))
        })
        .await
    }

    /// The TMDB id of a film from its IMDb id.
    pub async fn movie_tmdb_id(&self, imdb_id: &str) -> Result<Option<i32>, CatalogError> {
        if !is_imdb_id(imdb_id) {
            return Ok(None);
        }
        let (client, _) = self.client().await?;
        let key = format!("find|movie|{imdb_id}");
        self.cached(&key, Duration::hours(FIND_TTL_HOURS), || async {
            let by_imdb = client.find(imdb_id, ExternalSource::Imdb).await?;
            Ok(by_imdb.movie_results.first().map(|found| found.id))
        })
        .await
    }

    /// The countries where TMDB knows where titles are streamed, named in the language
    /// of the settings.
    pub async fn watch_regions(&self) -> Result<Vec<tmdb::WatchRegion>, CatalogError> {
        let (client, language) = self.client().await?;
        let key = format!("watch-regions|{language}");
        self.cached(&key, Duration::hours(WATCH_LISTS_TTL_HOURS), || async {
            Ok(client.watch_regions(&language).await?)
        })
        .await
    }

    /// The platforms of a country, films and series together, the most watched first.
    pub async fn watch_platforms(&self, region: &str) -> Result<Vec<tmdb::WatchProvider>, CatalogError> {
        let (client, language) = self.client().await?;
        let key = format!("watch-platforms|{region}|{language}");
        self.cached(&key, Duration::hours(WATCH_LISTS_TTL_HOURS), || async {
            let mut all = client
                .watch_providers(MediaType::Movie, region, &language)
                .await?;
            for provider in client.watch_providers(MediaType::Tv, region, &language).await? {
                if !all.iter().any(|known| known.provider_id == provider.provider_id) {
                    all.push(provider);
                }
            }
            all.sort_by_key(|provider| provider.display_priority.unwrap_or(i32::MAX));
            Ok(all)
        })
        .await
    }

    /// Where a title can be watched, by country.
    pub async fn title_offers(
        &self,
        media_type: MediaType,
        tmdb_id: i32,
    ) -> Result<HashMap<String, tmdb::CountryOffers>, CatalogError> {
        let (client, _) = self.client().await?;
        let key = format!("title-offers|{}|{tmdb_id}", media_type.as_str());
        self.cached(&key, Duration::hours(TITLE_OFFERS_TTL_HOURS), || async {
            Ok(client.title_providers(media_type, tmdb_id).await?)
        })
        .await
    }

    /// A page of films, series, or both when `scope` is `None`, with the genres named.
    async fn mixed_page(
        &self,
        client: &TmdbClient,
        language: &str,
        response: tmdb::SearchResponse,
        scope: Option<MediaType>,
    ) -> Result<SearchPage, CatalogError> {
        let mut genres = HashMap::new();
        for media_type in [MediaType::Movie, MediaType::Tv] {
            if scope.is_none_or(|s| s == media_type) {
                genres.insert(media_type, self.genre_names(client, media_type, language).await?);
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
        let genres = store::json_text(&info.genres);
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
            upcoming: Set(info
                .upcoming
                .as_ref()
                .and_then(|upcoming| serde_json::to_string(upcoming).ok())),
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
                    title::Column::Upcoming,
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
        genres: store::json_list(&row.genres, "title genres"),
        seasons: row.seasons,
        episodes: row.episodes,
        tmdb_rating: row.tmdb_rating,
        poster_url: poster_url(row.poster_path.as_deref()),
        overview: row.overview.clone(),
        upcoming: row
            .upcoming
            .as_deref()
            .and_then(|json| serde_json::from_str::<Upcoming>(json).ok())
            .filter(|upcoming| still_to_come(upcoming.date, today())),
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

/// The genre a name designates: the one called exactly so, else the one whose name
/// contains it (`science-fiction` for the series genre "Science-Fiction & Fantastique").
fn genre_id(wanted: &str, names: &HashMap<i32, String>) -> Option<i32> {
    let wanted = crate::text::letters(wanted);
    if wanted.is_empty() {
        return None;
    }
    let mut folded: Vec<(i32, String)> = names
        .iter()
        .map(|(id, name)| (*id, crate::text::letters(name)))
        .collect();
    folded.sort();
    folded
        .iter()
        .find(|(_, name)| *name == wanted)
        .or_else(|| folded.iter().find(|(_, name)| name.contains(&wanted)))
        .map(|(id, _)| *id)
}

/// The address of a TMDB picture, at the size `base` names.
fn image_url(base: &str, path: Option<&str>) -> Option<String> {
    path.filter(|p| !p.is_empty()).map(|p| format!("{base}{p}"))
}

fn poster_url(path: Option<&str>) -> Option<String> {
    image_url(POSTER_BASE_URL, path)
}

/// The trailer to show: one hosted by YouTube, a trailer before a teaser, in the language
/// of the settings before another, official before not.
fn trailer(videos: Vec<tmdb::Video>, language: &str) -> Option<Trailer> {
    let wanted = language.split('-').next().unwrap_or(language);
    let video = videos
        .into_iter()
        .filter(|video| video.site == "YouTube" && is_youtube_key(&video.key))
        .filter(|video| video.kind == "Trailer" || video.kind == "Teaser")
        .min_by_key(|video| {
            (
                video.kind != "Trailer",
                video.iso_639_1.as_deref() != Some(wanted),
                !video.official,
            )
        })?;
    Some(Trailer {
        name: non_empty(video.name),
        url: format!("https://www.youtube.com/watch?v={}", video.key),
        thumbnail_url: format!("https://img.youtube.com/vi/{}/hqdefault.jpg", video.key),
    })
}

/// The id goes into an address: only the shape IMDb gives its ids is let in.
fn is_imdb_id(id: &str) -> bool {
    id.strip_prefix("tt")
        .is_some_and(|digits| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
}

/// The key goes into two addresses: only what YouTube uses in its identifiers is let in.
fn is_youtube_key(key: &str) -> bool {
    !key.is_empty()
        && key
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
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
        upcoming: upcoming_on(date.as_deref(), today()),
    })
}

fn title_details(
    media_type: MediaType,
    details: tmdb::Details,
    language: &str,
    region: &str,
    today: NaiveDate,
) -> Option<TitleDetails> {
    let upcoming = match media_type {
        MediaType::Movie => film_release(&details.release_dates, region, today).or_else(|| {
            // Without dates for the country: the first release, wherever it is.
            upcoming_on(details.release_date.as_deref(), today).filter(|_| {
                !details
                    .release_dates
                    .results
                    .iter()
                    .any(|c| c.iso_3166_1 == region)
            })
        }),
        MediaType::Tv => series_release(&details, today),
    };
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
    let mut countries: Vec<String> = details
        .production_countries
        .into_iter()
        .map(|country| country.iso_3166_1)
        .filter(|code| !code.is_empty())
        .collect();
    if countries.is_empty() {
        countries.clone_from(&details.origin_country);
    }
    let backdrop_path = non_empty(details.backdrop_path);
    let images = details
        .images
        .backdrops
        .iter()
        .filter(|image| Some(&image.file_path) != backdrop_path.as_ref())
        .filter_map(|image| image_url(STILL_BASE_URL, Some(&image.file_path)))
        .take(STILLS_SHOWN)
        .collect();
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
            upcoming,
        },
        tvdb_id: details.external_ids.tvdb_id.filter(|id| *id > 0),
        imdb_id: non_empty(details.external_ids.imdb_id.or(details.imdb_id)),
        runtime_minutes: details
            .runtime
            .filter(|minutes| *minutes > 0 && media_type == MediaType::Movie),
        poster_path: non_empty(details.poster_path),
        backdrop_url: image_url(BACKDROP_BASE_URL, backdrop_path.as_deref()),
        tagline: non_empty(details.tagline),
        release_date: date
            .as_deref()
            .and_then(|date| NaiveDate::parse_from_str(date, "%Y-%m-%d").ok()),
        countries,
        original_language: non_empty(details.original_language),
        tmdb_votes: details.vote_count.filter(|votes| *votes > 0),
        trailer: trailer(details.videos.results, language),
        images,
        cast: details
            .credits
            .cast
            .into_iter()
            .take(CAST_SHOWN)
            .map(|member| CastMember {
                name: member.name,
                character: non_empty(member.character),
                photo_url: image_url(PORTRAIT_BASE_URL, member.profile_path.as_deref()),
            })
            .collect(),
        directors,
        keywords: details
            .keywords
            .keywords
            .into_iter()
            .map(|keyword| keyword.name)
            .collect(),
        season_list: {
            let mut seasons: Vec<SeasonInfo> = details
                .seasons
                .into_iter()
                .filter(|season| season.season_number > 0 && media_type == MediaType::Tv)
                .map(|season| SeasonInfo {
                    number: season.season_number,
                    episodes: season.episode_count,
                })
                .collect();
            seasons.sort_by_key(|season| season.number);
            seasons
        },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(text: &str) -> NaiveDate {
        NaiveDate::parse_from_str(text, "%Y-%m-%d").unwrap()
    }

    fn dates(value: serde_json::Value) -> tmdb::ReleaseDates {
        serde_json::from_value(value).unwrap()
    }

    #[test]
    fn on_its_day_a_title_is_out() {
        let today = day("2026-12-16");
        assert!(still_to_come(day("2026-12-17"), today));
        assert!(!still_to_come(today, today));
        assert_eq!(upcoming_on(Some("2026-12-16"), today), None);
    }

    #[test]
    fn a_film_to_come_comes_to_the_cinemas_or_else_to_a_platform() {
        let today = day("2026-12-08");
        let cinema = dates(serde_json::json!({ "results": [
            { "iso_3166_1": "US", "release_dates": [{ "release_date": "2026-12-12T00:00:00.000Z", "type": 3 }] },
            { "iso_3166_1": "FR", "release_dates": [
                { "release_date": "2027-04-10T00:00:00.000Z", "type": 4, "note": "Canal+" },
                { "release_date": "2026-12-16T00:00:00.000Z", "type": 3, "note": "" },
            ] },
        ] }));
        let found = film_release(&cinema, "FR", today).unwrap();
        assert_eq!((found.date, found.kind), (day("2026-12-16"), ReleaseKind::Cinema));

        let streamed = dates(serde_json::json!({ "results": [
            { "iso_3166_1": "FR", "release_dates": [{ "release_date": "2027-01-14T00:00:00.000Z", "type": 4, "note": "Netflix" }] },
        ] }));
        let found = film_release(&streamed, "FR", today).unwrap();
        assert_eq!(found.kind, ReleaseKind::Platform);
        assert_eq!(found.platform.as_deref(), Some("Netflix"));

        // In cinemas already: nothing to wait for, even if a platform comes later.
        let out = dates(serde_json::json!({ "results": [
            { "iso_3166_1": "FR", "release_dates": [
                { "release_date": "2026-11-20T00:00:00.000Z", "type": 3 },
                { "release_date": "2027-03-01T00:00:00.000Z", "type": 4, "note": "Netflix" },
            ] },
        ] }));
        assert_eq!(film_release(&out, "FR", today), None);
        assert_eq!(film_release(&cinema, "BE", today), None);
    }

    #[test]
    fn a_series_to_come_starts_or_starts_a_season() {
        let today = day("2026-12-08");
        let mut details: tmdb::Details = serde_json::from_value(serde_json::json!({
            "id": 1,
            "name": "Severance",
            "first_air_date": "2022-02-18",
            "networks": [{ "name": "Apple TV+" }],
            "next_episode_to_air": { "air_date": "2027-01-09", "season_number": 3, "episode_number": 1 },
        }))
        .unwrap();
        let found = series_release(&details, today).unwrap();
        assert_eq!(found.season, Some(3));
        assert_eq!(found.platform.as_deref(), Some("Apple TV+"));
        // An episode in the middle of a season: nothing starts.
        details.next_episode_to_air.as_mut().unwrap().episode_number = 4;
        assert_eq!(series_release(&details, today), None);
        // A series not started yet.
        details.first_air_date = Some("2027-02-01".into());
        let found = series_release(&details, today).unwrap();
        assert_eq!((found.date, found.season), (day("2027-02-01"), None));
    }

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
    fn only_imdb_ids_go_into_an_address() {
        assert!(is_imdb_id("tt0213338"));
        for refused in ["", "tt", "0213338", "tt02/../x", "nm0000001"] {
            assert!(!is_imdb_id(refused), "{refused}");
        }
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

    fn videos(raw: serde_json::Value) -> Vec<tmdb::Video> {
        serde_json::from_value(raw).unwrap()
    }

    #[test]
    fn the_trailer_is_a_youtube_trailer_in_the_language_asked() {
        let found = trailer(
            videos(serde_json::json!([
                { "key": "feat", "site": "YouTube", "type": "Featurette", "iso_639_1": "fr", "official": true },
                { "key": "teaser-fr", "site": "YouTube", "type": "Teaser", "iso_639_1": "fr", "official": true },
                { "key": "vimeo", "site": "Vimeo", "type": "Trailer", "iso_639_1": "fr", "official": true },
                { "key": "en_1", "site": "YouTube", "type": "Trailer", "iso_639_1": "en", "official": true },
                { "key": "fr_fan", "site": "YouTube", "type": "Trailer", "iso_639_1": "fr", "official": false },
                { "key": "fr_1", "site": "YouTube", "type": "Trailer", "iso_639_1": "fr", "official": true, "name": " Bande-annonce " },
            ])),
            "fr-FR",
        )
        .unwrap();
        assert_eq!(found.url, "https://www.youtube.com/watch?v=fr_1");
        assert_eq!(
            found.thumbnail_url,
            "https://img.youtube.com/vi/fr_1/hqdefault.jpg"
        );
        assert_eq!(found.name.as_deref(), Some("Bande-annonce"));
    }

    #[test]
    fn without_a_trailer_a_teaser_is_shown_and_odd_keys_are_left_out() {
        let teaser = trailer(
            videos(serde_json::json!([
                { "key": "a/b?c", "site": "YouTube", "type": "Trailer", "iso_639_1": "fr", "official": true },
                { "key": "teaser", "site": "YouTube", "type": "Teaser", "iso_639_1": "en" },
            ])),
            "fr-FR",
        )
        .unwrap();
        assert_eq!(teaser.url, "https://www.youtube.com/watch?v=teaser");
        assert_eq!(teaser.name, None);

        let none = videos(serde_json::json!([{ "key": "x", "site": "YouTube", "type": "Clip" }]));
        assert_eq!(trailer(none, "fr-FR"), None);
    }

    #[test]
    fn the_detail_carries_pictures_countries_and_cast() {
        let raw: tmdb::Details = serde_json::from_value(serde_json::json!({
            "id": 9323,
            "title": "Ghost in the Shell",
            "original_title": "攻殻機動隊",
            "release_date": "1995-11-18",
            "genres": [{ "id": 16, "name": "Animation" }],
            "origin_country": ["JP"],
            "original_language": "ja",
            "vote_average": 7.9,
            "vote_count": 4178,
            "poster_path": "/poster.jpg",
            "backdrop_path": "/main.jpg",
            "tagline": "",
            "runtime": 83,
            "production_countries": [
                { "iso_3166_1": "JP", "name": "Japan" },
                { "iso_3166_1": "GB", "name": "United Kingdom" }
            ],
            "images": { "backdrops": [
                { "file_path": "/main.jpg" }, { "file_path": "/one.jpg" }, { "file_path": "/two.jpg" }
            ] },
            "credits": { "cast": [
                { "name": "Atsuko Tanaka", "character": "Motoko Kusanagi (voice)", "profile_path": "/atsuko.jpg" },
                { "name": "Akio Ōtsuka", "character": "", "profile_path": null }
            ] }
        }))
        .unwrap();
        let details = title_details(
            MediaType::Movie,
            raw,
            "fr-FR",
            "FR",
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        )
        .unwrap();
        assert_eq!(
            details.backdrop_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w1280/main.jpg")
        );
        // The backdrop is not repeated among the pictures.
        assert_eq!(
            details.images,
            [
                "https://image.tmdb.org/t/p/w780/one.jpg",
                "https://image.tmdb.org/t/p/w780/two.jpg"
            ]
        );
        assert_eq!(details.tagline, None);
        assert_eq!(details.release_date, NaiveDate::from_ymd_opt(1995, 11, 18));
        assert_eq!(details.countries, ["JP", "GB"]);
        assert_eq!(details.original_language.as_deref(), Some("ja"));
        assert_eq!(details.tmdb_votes, Some(4178));
        assert_eq!(details.trailer, None);
        assert_eq!(
            details.cast[0].photo_url.as_deref(),
            Some("https://image.tmdb.org/t/p/w185/atsuko.jpg")
        );
        assert_eq!(details.cast[1].photo_url, None);
        assert_eq!(details.cast[1].character, None);
    }

    #[test]
    fn without_production_countries_the_origin_is_given() {
        let raw: tmdb::Details = serde_json::from_value(serde_json::json!({
            "id": 1, "name": "Série", "first_air_date": "not a date", "origin_country": ["KR"]
        }))
        .unwrap();
        let details = title_details(
            MediaType::Tv,
            raw,
            "fr-FR",
            "FR",
            NaiveDate::from_ymd_opt(2026, 1, 1).unwrap(),
        )
        .unwrap();
        assert_eq!(details.countries, ["KR"]);
        assert_eq!(details.release_date, None);
        assert!(details.images.is_empty());
    }
}
