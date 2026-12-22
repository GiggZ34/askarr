//! TMDB client: connection test, search by text or by criteria, details and genre lists
//! (docs/conception/06-connecteurs.md, section 2).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{ConnectorError, Service, join, read_json, send_read};

pub const DEFAULT_BASE_URL: &str = "https://api.themoviedb.org/3";

/// TMDB's two kinds of titles. A film goes to Radarr, a series to Sonarr.
// The tools take it as input too: its JSON schema keeps the name and the bare form the
// models were first given (`Kind`, no description). A `///` line here would also reach
// the OpenAPI description.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize, ToSchema, schemars::JsonSchema)]
#[serde(rename_all = "lowercase")]
#[schemars(rename = "Kind", description = "")]
pub enum MediaType {
    Movie,
    Tv,
}

impl MediaType {
    pub fn as_str(self) -> &'static str {
        match self {
            MediaType::Movie => "movie",
            MediaType::Tv => "tv",
        }
    }

    pub fn parse(raw: &str) -> Option<Self> {
        match raw {
            "movie" => Some(MediaType::Movie),
            "tv" => Some(MediaType::Tv),
            _ => None,
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct SearchResponse {
    pub page: u32,
    pub total_pages: u32,
    pub total_results: u32,
    pub results: Vec<SearchResult>,
}

/// One result of a search. Films carry `title` and `release_date`, series `name` and
/// `first_air_date`; a search on both kinds also returns people, with `media_type`.
#[derive(Debug, Deserialize)]
pub struct SearchResult {
    pub id: i32,
    pub media_type: Option<String>,
    pub title: Option<String>,
    pub name: Option<String>,
    pub original_title: Option<String>,
    pub original_name: Option<String>,
    pub release_date: Option<String>,
    pub first_air_date: Option<String>,
    #[serde(default)]
    pub genre_ids: Vec<i32>,
    #[serde(default)]
    pub origin_country: Vec<String>,
    pub original_language: Option<String>,
    pub vote_average: Option<f64>,
    pub poster_path: Option<String>,
    pub overview: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Genre {
    pub id: i32,
    pub name: String,
}

#[derive(Debug, Deserialize)]
struct GenreList {
    genres: Vec<Genre>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ExternalIds {
    pub imdb_id: Option<String>,
    pub tvdb_id: Option<i32>,
}

#[derive(Debug, Deserialize)]
pub struct CastMember {
    pub name: String,
    pub character: Option<String>,
    pub profile_path: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct CrewMember {
    pub name: String,
    pub job: Option<String>,
}

#[derive(Debug, Default, Deserialize)]
pub struct Credits {
    #[serde(default)]
    pub cast: Vec<CastMember>,
    #[serde(default)]
    pub crew: Vec<CrewMember>,
}

#[derive(Debug, Deserialize)]
pub struct Person {
    pub name: String,
}

#[derive(Debug, Deserialize)]
pub struct Country {
    /// Two letters, such as `JP`.
    pub iso_3166_1: String,
}

/// A video of a title. Askarr keeps the trailers hosted by YouTube.
#[derive(Debug, Deserialize)]
pub struct Video {
    /// Identifier of the video on its site.
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub site: String,
    /// `Trailer`, `Teaser`, `Featurette`…
    #[serde(default, rename = "type")]
    pub kind: String,
    pub name: Option<String>,
    pub iso_639_1: Option<String>,
    #[serde(default)]
    pub official: bool,
}

#[derive(Debug, Default, Deserialize)]
pub struct Videos {
    #[serde(default)]
    pub results: Vec<Video>,
}

#[derive(Debug, Deserialize)]
pub struct Image {
    pub file_path: String,
}

#[derive(Debug, Default, Deserialize)]
pub struct Images {
    /// Wide pictures of the title, best voted first.
    #[serde(default)]
    pub backdrops: Vec<Image>,
}

/// Detail of a film or a series, with its external ids, credits, videos and pictures.
#[derive(Debug, Deserialize)]
pub struct Details {
    pub id: i32,
    pub title: Option<String>,
    pub name: Option<String>,
    pub original_title: Option<String>,
    pub original_name: Option<String>,
    pub release_date: Option<String>,
    pub first_air_date: Option<String>,
    #[serde(default)]
    pub genres: Vec<Genre>,
    #[serde(default)]
    pub origin_country: Vec<String>,
    pub original_language: Option<String>,
    pub vote_average: Option<f64>,
    pub vote_count: Option<i32>,
    pub poster_path: Option<String>,
    pub backdrop_path: Option<String>,
    pub overview: Option<String>,
    pub tagline: Option<String>,
    #[serde(default)]
    pub production_countries: Vec<Country>,
    #[serde(default)]
    pub videos: Videos,
    #[serde(default)]
    pub images: Images,
    /// Films: minutes.
    pub runtime: Option<i32>,
    pub number_of_seasons: Option<i32>,
    pub number_of_episodes: Option<i32>,
    /// Films carry their IMDb id here as well.
    pub imdb_id: Option<String>,
    #[serde(default)]
    pub external_ids: ExternalIds,
    #[serde(default)]
    pub credits: Credits,
    /// Series. Empty for most anime: their direction is in the crew.
    #[serde(default)]
    pub created_by: Vec<Person>,
    /// Films: their dates by country and kind of release.
    #[serde(default)]
    pub release_dates: ReleaseDates,
    /// Series: the next episode to air, when one is announced.
    pub next_episode_to_air: Option<NextEpisode>,
    /// Series: their seasons, the specials under the number 0.
    #[serde(default)]
    pub seasons: Vec<SeasonBrief>,
    /// Series: the channels or platforms that broadcast them.
    #[serde(default)]
    pub networks: Vec<Network>,
    /// Themes and moods, in English whatever the language.
    #[serde(default)]
    pub keywords: Keywords,
}

/// The keywords of a title: under `keywords` for a film, `results` for a series.
#[derive(Debug, Default, Deserialize)]
pub struct Keywords {
    #[serde(default, alias = "results")]
    pub keywords: Vec<Keyword>,
}

#[derive(Debug, Deserialize)]
pub struct Keyword {
    pub name: String,
}

/// The reviews viewers wrote on TMDB, mostly in English.
#[derive(Debug, Default, Deserialize)]
pub struct Reviews {
    #[serde(default)]
    pub results: Vec<Review>,
}

#[derive(Debug, Deserialize)]
pub struct Review {
    #[serde(default)]
    pub content: String,
    #[serde(default)]
    pub author_details: ReviewAuthor,
}

#[derive(Debug, Default, Deserialize)]
pub struct ReviewAuthor {
    /// Out of 10, when the viewer gave one.
    pub rating: Option<f64>,
}

#[derive(Debug, Default, Deserialize)]
pub struct ReleaseDates {
    #[serde(default)]
    pub results: Vec<CountryReleases>,
}

#[derive(Debug, Deserialize)]
pub struct CountryReleases {
    pub iso_3166_1: String,
    #[serde(default)]
    pub release_dates: Vec<ReleaseDate>,
}

/// TMDB's kinds of release: 1 premiere, 2 limited cinema, 3 cinema, 4 digital,
/// 5 physical, 6 television.
#[derive(Debug, Deserialize)]
pub struct ReleaseDate {
    /// Such as `2026-12-16T00:00:00.000Z`.
    pub release_date: String,
    #[serde(rename = "type")]
    pub kind: i32,
    /// Often the platform of a digital release, such as `Netflix`.
    pub note: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct NextEpisode {
    pub air_date: Option<String>,
    pub season_number: i32,
    pub episode_number: i32,
}

/// A season as the detail of a series lists it.
#[derive(Debug, Deserialize)]
pub struct SeasonBrief {
    pub season_number: i32,
    #[serde(default)]
    pub episode_count: i32,
    pub air_date: Option<String>,
}

/// One season of a series, with its episodes.
#[derive(Debug, Deserialize)]
pub struct Season {
    #[serde(default)]
    pub episodes: Vec<Episode>,
}

#[derive(Debug, Deserialize)]
pub struct Episode {
    pub episode_number: i32,
    pub name: Option<String>,
    pub overview: Option<String>,
    pub air_date: Option<String>,
    /// Minutes.
    pub runtime: Option<i32>,
    pub still_path: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct Network {
    pub name: String,
}

/// The sites whose ids TMDB can look a title up by.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExternalSource {
    Tvdb,
    Imdb,
}

impl ExternalSource {
    pub fn as_str(self) -> &'static str {
        match self {
            ExternalSource::Tvdb => "tvdb_id",
            ExternalSource::Imdb => "imdb_id",
        }
    }
}

#[derive(Debug, Deserialize)]
pub struct Found {
    pub id: i32,
}

/// What TMDB knows under an id of another site.
#[derive(Debug, Default, Deserialize)]
pub struct FindResponse {
    #[serde(default)]
    pub movie_results: Vec<Found>,
    #[serde(default)]
    pub tv_results: Vec<Found>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Popularity,
    Rating,
    Newest,
}

/// What a discovery filters on.
#[derive(Debug, Clone, Default)]
pub struct DiscoverQuery {
    /// A title must carry all of them.
    pub genre_ids: Vec<i32>,
    pub year_from: Option<i32>,
    pub year_to: Option<i32>,
    /// Two-letter country of origin, such as `JP`.
    pub origin_country: Option<String>,
    /// Films only.
    pub max_runtime_minutes: Option<i32>,
    /// Released, or first aired, from this day: for titles still to come. Takes the
    /// place of `year_from`.
    pub released_from: Option<chrono::NaiveDate>,
    /// And up to this day, in place of `year_to`.
    pub released_to: Option<chrono::NaiveDate>,
    pub sort: Sort,
}

/// The two lists TMDB builds from one title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Relation {
    Similar,
    Recommendations,
}

impl Relation {
    pub fn as_str(self) -> &'static str {
        match self {
            Relation::Similar => "similar",
            Relation::Recommendations => "recommendations",
        }
    }
}

/// Votes a title needs to count in a sort by rating: without it, a film with two votes
/// of 10 comes first.
const MIN_VOTES_FOR_RATING_SORT: &str = "200";

/// TMDB accepts a v4 read access token (`Authorization: Bearer`) or a v3 API key (a
/// 32-character hex string, sent as a query parameter). The settings hold either.
#[derive(Clone)]
enum Credential {
    Bearer(String),
    ApiKey(String),
}

#[derive(Clone)]
pub struct TmdbClient {
    http: reqwest::Client,
    base_url: String,
    credential: Credential,
}

#[derive(Debug, Deserialize)]
struct ConfigurationResponse {
    images: ImagesConfiguration,
}

#[derive(Debug, Deserialize)]
struct ImagesConfiguration {
    secure_base_url: String,
}

impl TmdbClient {
    pub fn new(http: reqwest::Client, base_url: &str, key: &str) -> Self {
        let key = key.trim();
        let credential = if key.len() == 32 && key.bytes().all(|b| b.is_ascii_hexdigit()) {
            Credential::ApiKey(key.to_owned())
        } else {
            Credential::Bearer(key.to_owned())
        };
        Self {
            http,
            base_url: base_url.to_owned(),
            credential,
        }
    }

    fn get(&self, path: &str) -> reqwest::RequestBuilder {
        let request = self.http.get(join(&self.base_url, path));
        match &self.credential {
            Credential::Bearer(token) => request.bearer_auth(token),
            Credential::ApiKey(key) => request.query(&[("api_key", key)]),
        }
    }

    /// Checks that TMDB answers and accepts the key.
    pub async fn check(&self) -> Result<(), ConnectorError> {
        let path = "/configuration";
        let response = send_read(Service::Tmdb, path, || self.get(path)).await?;
        let config: ConfigurationResponse = read_json(Service::Tmdb, response).await?;
        if config.images.secure_base_url.is_empty() {
            return Err(ConnectorError::InvalidResponse {
                service: Service::Tmdb,
                detail: "no image base URL".into(),
            });
        }
        Ok(())
    }

    async fn read<T: serde::de::DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, ConnectorError> {
        let response = send_read(Service::Tmdb, path, || self.get(path).query(query)).await?;
        read_json(Service::Tmdb, response).await
    }

    /// Searches by text among films, series, or both when `scope` is `None`.
    pub async fn search(
        &self,
        scope: Option<MediaType>,
        query: &str,
        page: u32,
        language: &str,
    ) -> Result<SearchResponse, ConnectorError> {
        let path = match scope {
            Some(MediaType::Movie) => "/search/movie",
            Some(MediaType::Tv) => "/search/tv",
            None => "/search/multi",
        };
        let page = page.to_string();
        self.read(
            path,
            &[
                ("query", query),
                ("page", &page),
                ("language", language),
                ("include_adult", "false"),
            ],
        )
        .await
    }

    pub async fn details(
        &self,
        media_type: MediaType,
        id: i32,
        language: &str,
    ) -> Result<Details, ConnectorError> {
        let path = format!("/{}/{id}", media_type.as_str());
        // Trailers in the language of the settings, and in English for the titles that
        // have none.
        let short = language.split('-').next().unwrap_or(language);
        let video_languages = if short == "en" {
            "en".to_owned()
        } else {
            format!("{short},en")
        };
        // Films: their release dates too, to say when one still to come comes out.
        let appended = match media_type {
            MediaType::Movie => "external_ids,credits,videos,images,release_dates,keywords",
            MediaType::Tv => "external_ids,credits,videos,images,keywords",
        };
        self.read(
            &path,
            &[
                ("language", language),
                ("append_to_response", appended),
                // Pictures without a title or a slogan written on them.
                ("include_image_language", "null"),
                ("include_video_language", &video_languages),
            ],
        )
        .await
    }

    /// The first page of the reviews viewers wrote, in any language.
    pub async fn reviews(&self, media_type: MediaType, id: i32) -> Result<Reviews, ConnectorError> {
        let path = format!("/{}/{id}/reviews", media_type.as_str());
        self.read(&path, &[("page", "1")]).await
    }

    /// One season of a series, with the name and the overview of each episode.
    pub async fn season(&self, id: i32, season: i32, language: &str) -> Result<Season, ConnectorError> {
        let path = format!("/tv/{id}/season/{season}");
        self.read(&path, &[("language", language)]).await
    }

    /// Lists films or series by criteria, without text.
    pub async fn discover(
        &self,
        media_type: MediaType,
        query: &DiscoverQuery,
        page: u32,
        language: &str,
    ) -> Result<SearchResponse, ConnectorError> {
        let path = format!("/discover/{}", media_type.as_str());
        let date = match media_type {
            MediaType::Movie => "primary_release_date",
            MediaType::Tv => "first_air_date",
        };
        let sort = match query.sort {
            Sort::Popularity => "popularity.desc".to_owned(),
            Sort::Rating => "vote_average.desc".to_owned(),
            Sort::Newest => format!("{date}.desc"),
        };
        let mut params: Vec<(String, String)> = vec![
            ("page".into(), page.to_string()),
            ("language".into(), language.to_owned()),
            ("include_adult".into(), "false".into()),
            ("sort_by".into(), sort),
        ];
        if query.sort == Sort::Rating {
            params.push(("vote_count.gte".into(), MIN_VOTES_FOR_RATING_SORT.into()));
        }
        if !query.genre_ids.is_empty() {
            let ids: Vec<String> = query.genre_ids.iter().map(i32::to_string).collect();
            params.push(("with_genres".into(), ids.join(",")));
        }
        match (query.released_from, query.year_from) {
            (Some(day), _) => params.push((format!("{date}.gte"), day.to_string())),
            (None, Some(year)) => params.push((format!("{date}.gte"), format!("{year}-01-01"))),
            (None, None) => {}
        }
        match (query.released_to, query.year_to) {
            (Some(day), _) => params.push((format!("{date}.lte"), day.to_string())),
            (None, Some(year)) => params.push((format!("{date}.lte"), format!("{year}-12-31"))),
            (None, None) => {}
        }
        if let Some(country) = &query.origin_country {
            params.push(("with_origin_country".into(), country.clone()));
        }
        if let Some(minutes) = query.max_runtime_minutes {
            params.push(("with_runtime.lte".into(), minutes.to_string()));
        }
        let params: Vec<(&str, &str)> = params.iter().map(|(k, v)| (k.as_str(), v.as_str())).collect();
        self.read(&path, &params).await
    }

    /// What many people watch this week: films, series, or both when `scope` is `None`.
    pub async fn trending(
        &self,
        scope: Option<MediaType>,
        page: u32,
        language: &str,
    ) -> Result<SearchResponse, ConnectorError> {
        let path = format!("/trending/{}/week", scope.map_or("all", MediaType::as_str));
        let page = page.to_string();
        self.read(&path, &[("page", &page), ("language", language)]).await
    }

    /// Films about to reach the cinemas of a country, or just out there.
    pub async fn upcoming(
        &self,
        page: u32,
        language: &str,
        region: &str,
    ) -> Result<SearchResponse, ConnectorError> {
        let page = page.to_string();
        self.read(
            "/movie/upcoming",
            &[("page", &page), ("language", language), ("region", region)],
        )
        .await
    }

    /// Titles TMDB relates to one title: those that look like it, or those its viewers
    /// also liked.
    pub async fn related(
        &self,
        media_type: MediaType,
        id: i32,
        relation: Relation,
        page: u32,
        language: &str,
    ) -> Result<SearchResponse, ConnectorError> {
        let path = format!("/{}/{id}/{}", media_type.as_str(), relation.as_str());
        let page = page.to_string();
        self.read(&path, &[("page", &page), ("language", language)]).await
    }

    /// The titles TMDB knows under the id another site gives them, such as a TVDB id.
    pub async fn find(
        &self,
        external_id: &str,
        source: ExternalSource,
    ) -> Result<FindResponse, ConnectorError> {
        let path = format!("/find/{external_id}");
        self.read(&path, &[("external_source", source.as_str())]).await
    }

    pub async fn genres(&self, media_type: MediaType, language: &str) -> Result<Vec<Genre>, ConnectorError> {
        let path = format!("/genre/{}/list", media_type.as_str());
        let list: GenreList = self.read(&path, &[("language", language)]).await?;
        Ok(list.genres)
    }

    /// The countries where JustWatch, through TMDB, knows where titles are streamed.
    pub async fn watch_regions(&self, language: &str) -> Result<Vec<WatchRegion>, ConnectorError> {
        let list: WatchRegions = self
            .read("/watch/providers/regions", &[("language", language)])
            .await?;
        Ok(list.results)
    }

    /// The platforms that stream films, or series, in a country.
    pub async fn watch_providers(
        &self,
        media_type: MediaType,
        region: &str,
        language: &str,
    ) -> Result<Vec<WatchProvider>, ConnectorError> {
        let path = format!("/watch/providers/{}", media_type.as_str());
        let list: WatchProviders = self
            .read(&path, &[("language", language), ("watch_region", region)])
            .await?;
        Ok(list.results)
    }

    /// Where a title can be watched, by country.
    pub async fn title_providers(
        &self,
        media_type: MediaType,
        id: i32,
    ) -> Result<HashMap<String, CountryOffers>, ConnectorError> {
        let path = format!("/{}/{id}/watch/providers", media_type.as_str());
        let found: TitleProviders = self.read(&path, &[]).await?;
        Ok(found.results)
    }
}

#[derive(Debug, Deserialize)]
struct WatchRegions {
    #[serde(default)]
    results: Vec<WatchRegion>,
}

/// A country, with its name in the language asked for.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchRegion {
    pub iso_3166_1: String,
    pub english_name: Option<String>,
    pub native_name: Option<String>,
}

#[derive(Debug, Deserialize)]
struct WatchProviders {
    #[serde(default)]
    results: Vec<WatchProvider>,
}

/// A streaming platform, a shop or a free service.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WatchProvider {
    pub provider_id: i32,
    pub provider_name: String,
    pub logo_path: Option<String>,
    /// Smaller comes first.
    pub display_priority: Option<i32>,
}

#[derive(Debug, Deserialize)]
struct TitleProviders {
    #[serde(default)]
    results: HashMap<String, CountryOffers>,
}

/// Where a title can be watched in one country, by kind of offer.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct CountryOffers {
    /// TMDB's page of the title's offers in that country.
    pub link: Option<String>,
    /// Included in a subscription.
    #[serde(default)]
    pub flatrate: Vec<WatchProvider>,
    #[serde(default)]
    pub free: Vec<WatchProvider>,
    #[serde(default)]
    pub ads: Vec<WatchProvider>,
    #[serde(default)]
    pub rent: Vec<WatchProvider>,
    #[serde(default)]
    pub buy: Vec<WatchProvider>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{header, method, path, query_param},
    };

    fn config_body() -> serde_json::Value {
        serde_json::json!({ "images": { "secure_base_url": "https://image.tmdb.org/t/p/" } })
    }

    #[tokio::test]
    async fn bearer_token_is_sent_in_header() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/3/configuration"))
            .and(header("authorization", "Bearer eyJ.token"))
            .respond_with(ResponseTemplate::new(200).set_body_json(config_body()))
            .expect(1)
            .mount(&server)
            .await;
        let client = TmdbClient::new(
            reqwest::Client::new(),
            &format!("{}/3", server.uri()),
            "eyJ.token",
        );
        client.check().await.unwrap();
    }

    #[tokio::test]
    async fn v3_key_is_sent_as_query_parameter() {
        let server = MockServer::start().await;
        let key = "0123456789abcdef0123456789abcdef";
        Mock::given(method("GET"))
            .and(path("/3/configuration"))
            .and(query_param("api_key", key))
            .respond_with(ResponseTemplate::new(200).set_body_json(config_body()))
            .expect(1)
            .mount(&server)
            .await;
        let client = TmdbClient::new(reqwest::Client::new(), &format!("{}/3", server.uri()), key);
        client.check().await.unwrap();
    }

    #[tokio::test]
    async fn rejected_key_is_unauthorized() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(401))
            .mount(&server)
            .await;
        let client = TmdbClient::new(reqwest::Client::new(), &server.uri(), "bad");
        let err = client.check().await.unwrap_err();
        assert_eq!(err.code(), "tmdb_unauthorized");
    }

    #[tokio::test]
    async fn read_is_retried_once_on_503() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(503))
            .up_to_n_times(1)
            .mount(&server)
            .await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(config_body()))
            .mount(&server)
            .await;
        let client = TmdbClient::new(reqwest::Client::new(), &server.uri(), "t");
        client.check().await.unwrap();
    }
}
