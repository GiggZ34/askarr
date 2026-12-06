//! What the indexers have for a title, read through Prowlarr: how many releases, how
//! many people share the best one, how many fit under the size limit of the films.
//!
//! This is an estimate. An indexer that knows TMDB ids answers exactly; the others are
//! searched by words, and what they return is kept when its name is the title followed
//! by its year (a film) or by a season, a year or a language (a series).

use std::{
    collections::{HashMap, VecDeque},
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use chrono::{DateTime, Datelike, NaiveDate, Utc};
use serde::Serialize;
use thiserror::Error;
use utoipa::ToSchema;

use crate::{
    connectors::{
        ConnectorError,
        prowlarr::{self, ProwlarrClient, Release, SearchKind},
        tmdb::MediaType,
    },
    settings::{ProwlarrSettings, RadarrSettings, SettingsError, SettingsStore, secret_names},
};

/// What was found is shown as it is this long: a title looked at twice is searched once.
const FRESH: Duration = Duration::from_secs(30 * 60);
/// What was found says this long whether a title can be downloaded at all: the lists
/// rely on it, and a title is not asked for again at each visit.
const KNOWN: Duration = Duration::from_secs(12 * 60 * 60);
const CACHE_SIZE: usize = 2000;
/// Titles waiting to be checked in the background. Beyond, the newest are left for a
/// later visit.
const QUEUE_SIZE: usize = 300;
/// The pause between two titles checked in the background: the indexers are asked
/// little at a time.
const PACE: Duration = Duration::from_secs(2);
/// Releases listed in a report, the most shared first.
const LISTED: usize = 5;
const BYTES_PER_GB: f64 = 1024.0 * 1024.0 * 1024.0;

#[derive(Debug, Error)]
pub enum SourcesError {
    #[error(transparent)]
    Settings(#[from] SettingsError),
    #[error(transparent)]
    Connector(#[from] ConnectorError),
}

/// The title whose releases are looked for.
#[derive(Debug, Clone)]
pub struct SourceQuery {
    pub media_type: MediaType,
    pub tmdb_id: i32,
    /// Its names: in the language of the catalogue, and the original one.
    pub titles: Vec<String>,
    pub year: Option<i32>,
    pub release_date: Option<NaiveDate>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SourcesStatus {
    /// Prowlarr is not set: nothing is known.
    NotConfigured,
    /// The title is not out yet: no release can exist, and none was looked for.
    NotReleased,
    Checked,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourceRelease {
    pub title: String,
    pub size_gb: f64,
    pub seeders: Option<i64>,
    pub leechers: Option<i64>,
    pub indexer: Option<String>,
}

/// What the indexers have for a title.
#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SourcesReport {
    pub status: SourcesStatus,
    /// Releases found. 0 unless `status` is `checked`.
    pub found: u32,
    /// Films with a size limit: the releases that fit under it.
    pub under_limit: Option<u32>,
    pub limit_gb: Option<f64>,
    /// People sharing the most shared release.
    pub best_seeders: Option<i64>,
    /// The most shared releases, at most 5.
    pub releases: Vec<SourceRelease>,
    pub checked_at: Option<DateTime<Utc>>,
    /// Films: another film has this name and this year. Radarr tells a release by its
    /// name and its year, and could download the other one: on an addition, Askarr
    /// then chooses the release itself, among those that say which film they are.
    pub namesake: bool,
    /// Films: the releases that carry the id of the film, on TMDB or on IMDb.
    pub identified: Option<u32>,
    /// The TMDB and IMDb ids each release carries, 0 for none.
    #[serde(skip)]
    ids: Vec<(i64, i64)>,
}

impl SourcesReport {
    fn unchecked(status: SourcesStatus) -> Self {
        Self {
            status,
            found: 0,
            under_limit: None,
            limit_gb: None,
            best_seeders: None,
            releases: Vec::new(),
            checked_at: None,
            namesake: false,
            identified: None,
            ids: Vec::new(),
        }
    }

    /// How many releases carry the id of this film. `imdb` is the number of its IMDb id.
    pub fn identified_as(&self, tmdb_id: i32, imdb: Option<i64>) -> u32 {
        let identified = self
            .ids
            .iter()
            .filter(|(tmdb, found)| *tmdb == i64::from(tmdb_id) || imdb.is_some_and(|imdb| imdb == *found))
            .count();
        u32::try_from(identified).unwrap_or(u32::MAX)
    }

    /// Whether adding the title would be asking for something the indexers do not
    /// have, or only have too large for the limit.
    pub fn nothing_to_download(&self) -> bool {
        self.status == SourcesStatus::Checked && (self.found == 0 || self.under_limit == Some(0))
    }
}

#[derive(Clone)]
pub struct Sources {
    settings: SettingsStore,
    http: reqwest::Client,
    cache: Arc<Mutex<HashMap<String, (Instant, SourcesReport)>>>,
    /// Titles of the lists, to be checked one by one in the background.
    queue: Arc<Mutex<VecDeque<SourceQuery>>>,
    wake: Arc<tokio::sync::Notify>,
}

fn entry(media_type: MediaType, tmdb_id: i32) -> String {
    format!("{}-{tmdb_id}", media_type.as_str())
}

impl Sources {
    pub fn new(settings: SettingsStore, http: reqwest::Client) -> Self {
        Self {
            settings,
            http,
            cache: Arc::default(),
            queue: Arc::default(),
            wake: Arc::default(),
        }
    }

    fn queue(&self) -> std::sync::MutexGuard<'_, VecDeque<SourceQuery>> {
        self.queue.lock().unwrap_or_else(PoisonError::into_inner)
    }

    async fn configured(&self) -> bool {
        let url = self.settings.load::<ProwlarrSettings>().await.map(|s| s.url);
        let key = self.settings.secret_is_set(secret_names::PROWLARR_API_KEY).await;
        matches!((url, key), (Ok(Some(_)), Ok(true)))
    }

    /// Whether the indexers are known to have something to download for a title:
    /// `None` when it was not checked, or too long ago.
    pub fn known(&self, media_type: MediaType, tmdb_id: i32) -> Option<bool> {
        let cache = self.cache();
        let (at, report) = cache.get(&entry(media_type, tmdb_id))?;
        (at.elapsed() < KNOWN && report.status == SourcesStatus::Checked)
            .then(|| !report.nothing_to_download())
    }

    /// Asks for these titles to be checked in the background, those that are not known
    /// yet. Without Prowlarr, nothing is asked.
    pub async fn check_later(&self, titles: Vec<SourceQuery>) {
        if titles.is_empty() || !self.configured().await {
            return;
        }
        let today = Utc::now().date_naive();
        let mut added = false;
        {
            let mut queue = self.queue();
            for title in titles {
                let waiting = queue
                    .iter()
                    .any(|other| other.media_type == title.media_type && other.tmdb_id == title.tmdb_id);
                if waiting
                    || queue.len() >= QUEUE_SIZE
                    || not_released(&title, today)
                    || self.known(title.media_type, title.tmdb_id).is_some()
                {
                    continue;
                }
                queue.push_back(title);
                added = true;
            }
        }
        if added {
            self.wake.notify_one();
        }
    }

    /// Checks every title that waits, without a pause. For the tests, which cannot
    /// wait for the background.
    pub async fn check_waiting(&self) {
        loop {
            let next = self.queue().pop_front();
            let Some(title) = next else { return };
            if let Err(error) = self.report(&title).await {
                tracing::debug!(%error, "could not check the sources of a title");
            }
        }
    }

    /// Checks the titles that wait, one at a time with a pause in between, for as long
    /// as the server runs.
    pub async fn run(self) {
        loop {
            let next = self.queue().pop_front();
            match next {
                Some(title) => {
                    if let Err(error) = self.report(&title).await {
                        tracing::debug!(%error, "could not check the sources of a title");
                        // The indexers do not answer: what waits is dropped, and asked
                        // for again by a later visit.
                        self.queue().clear();
                    }
                    tokio::time::sleep(PACE).await;
                }
                None => self.wake.notified().await,
            }
        }
    }

    fn cache(&self) -> std::sync::MutexGuard<'_, HashMap<String, (Instant, SourcesReport)>> {
        self.cache.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Forgets what was found, after a change of the settings.
    pub fn forget(&self) {
        self.cache().clear();
        self.queue().clear();
    }

    /// What the indexers have for a title. Without Prowlarr, or for a title that is not
    /// out yet, nothing is looked for.
    pub async fn report(&self, title: &SourceQuery) -> Result<SourcesReport, SourcesError> {
        let url = self.settings.load::<ProwlarrSettings>().await?.url;
        let key = self.settings.secret(secret_names::PROWLARR_API_KEY).await?;
        let (Some(url), Some(key)) = (url, key) else {
            return Ok(SourcesReport::unchecked(SourcesStatus::NotConfigured));
        };
        if not_released(title, Utc::now().date_naive()) {
            return Ok(SourcesReport::unchecked(SourcesStatus::NotReleased));
        }
        let cache_key = entry(title.media_type, title.tmdb_id);
        if let Some((at, report)) = self.cache().get(&cache_key)
            && at.elapsed() < FRESH
        {
            return Ok(report.clone());
        }

        let client = ProwlarrClient::new(self.http.clone(), &url, &key);
        let (category, by_id) = match title.media_type {
            MediaType::Movie => (prowlarr::MOVIES, SearchKind::MovieId),
            MediaType::Tv => (prowlarr::SERIES, SearchKind::SeriesId),
        };
        // By words, a film is asked for with its year: fewer strangers come back.
        let worded: Vec<String> = distinct(&title.titles)
            .into_iter()
            .map(|name| match (title.media_type, title.year) {
                (MediaType::Movie, Some(year)) => format!("{name} {year}"),
                _ => name,
            })
            .collect();
        let id_query = prowlarr::tmdb_query(title.tmdb_id);
        let exact = client.search(&id_query, by_id, category);
        let first = async {
            match worded.first() {
                Some(words) => Some(client.search(words, SearchKind::Text, category).await),
                None => None,
            }
        };
        let second = async {
            match worded.get(1) {
                Some(words) => Some(client.search(words, SearchKind::Text, category).await),
                None => None,
            }
        };
        let (exact, first, second) = tokio::join!(exact, first, second);

        let mut failure = None;
        let mut answered = false;
        let mut kept: Vec<Release> = Vec::new();
        match exact {
            // What an indexer gives for the id is the title: no need to read names.
            Ok(releases) => {
                answered = true;
                kept.extend(releases);
            }
            Err(error) => failure = Some(error),
        }
        for searched in [first, second].into_iter().flatten() {
            match searched {
                Ok(releases) => {
                    answered = true;
                    kept.extend(
                        releases
                            .into_iter()
                            .filter(|release| names(title, &release.title)),
                    );
                }
                Err(error) => failure = failure.or(Some(error)),
            }
        }
        // One search that answered is enough to say something; none is a failure.
        if let (false, Some(error)) = (answered, failure) {
            return Err(error.into());
        }

        let limit_gb = match title.media_type {
            MediaType::Movie => self.settings.load::<RadarrSettings>().await?.max_movie_size_gb,
            MediaType::Tv => None,
        };
        let report = summarize(kept, limit_gb);
        let mut cache = self.cache();
        if cache.len() >= CACHE_SIZE {
            cache.retain(|_, (at, _)| at.elapsed() < FRESH);
        }
        cache.insert(cache_key, (Instant::now(), report.clone()));
        Ok(report)
    }
}

/// The names given, each once, without the empty ones.
fn distinct(names: &[String]) -> Vec<String> {
    let mut kept: Vec<String> = Vec::new();
    for name in names {
        let name = name.trim();
        if !name.is_empty() && !kept.iter().any(|known| words(known) == words(name)) {
            kept.push(name.to_owned());
        }
    }
    kept
}

/// Whether the title is still to come: its date is in the future, or, without a date,
/// its year is.
fn not_released(title: &SourceQuery, today: NaiveDate) -> bool {
    match (title.release_date, title.year) {
        (Some(date), _) => date > today,
        (None, Some(year)) => year > today.year(),
        (None, None) => false,
    }
}

/// The words of a name, in lower case and without accents: `Spider-Man: No Way Home`
/// and `Spider.Man.No.Way.Home` read the same.
fn words(text: &str) -> Vec<String> {
    let plain: String = text
        .to_lowercase()
        .chars()
        .map(|c| match c {
            'à' | 'â' | 'ä' | 'á' | 'ã' => 'a',
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'î' | 'ï' | 'í' => 'i',
            'ô' | 'ö' | 'ó' | 'õ' => 'o',
            'ù' | 'û' | 'ü' | 'ú' => 'u',
            'ç' => 'c',
            'ñ' => 'n',
            c if c.is_alphanumeric() => c,
            _ => ' ',
        })
        .collect();
    plain.split_whitespace().map(str::to_owned).collect()
}

/// What follows the name of a series in the name of a release: a season, an episode, a
/// year, a picture size, a language, or a word for the whole series.
fn follows_a_series(word: &str) -> bool {
    let digits = |text: &str| !text.is_empty() && text.chars().all(|c| c.is_ascii_digit());
    let numbered = |prefix: char| {
        word.strip_prefix(prefix)
            .is_some_and(|rest| digits(&rest.replace('e', "")))
    };
    numbered('s')
        || numbered('e')
        || (digits(word) && word.len() == 4)
        || word.strip_suffix('p').is_some_and(digits)
        || matches!(
            word,
            "saison"
                | "season"
                | "integrale"
                | "integral"
                | "complete"
                | "int"
                | "multi"
                | "french"
                | "truefrench"
                | "vostfr"
                | "vf"
                | "vff"
                | "vfq"
                | "vfi"
                | "vf2"
                | "subfrench"
        )
}

/// Whether what stands before the name of a series, in the name of a release, is
/// nothing or an article: `The.Office.S01` is `Office`, `Paradise.Lost.S01` is not `Lost`.
fn leads(before: &[String]) -> bool {
    match before {
        [] => true,
        [article] => matches!(
            article.as_str(),
            "the" | "le" | "la" | "les" | "l" | "a" | "un" | "une"
        ),
        _ => false,
    }
}

/// Whether the name of a release is the name of the title: followed by its year, give
/// or take one, for a film; followed by a season, a year or a language for a series.
fn names(title: &SourceQuery, release: &str) -> bool {
    let release = words(release);
    title.titles.iter().any(|name| {
        let name = words(name);
        if name.is_empty() || name.len() > release.len() {
            return false;
        }
        (0..=release.len() - name.len()).any(|start| {
            if release[start..start + name.len()] != name[..] {
                return false;
            }
            let next = release.get(start + name.len()).map(String::as_str);
            match (title.media_type, title.year) {
                (MediaType::Movie, Some(year)) => next
                    .and_then(|word| word.parse::<i32>().ok())
                    .is_some_and(|found| (found - year).abs() <= 1),
                // A film without a known year: its name at the start is all there is.
                (MediaType::Movie, None) => start == 0,
                (MediaType::Tv, _) => leads(&release[..start]) && next.is_none_or(follows_a_series),
            }
        })
    })
}

/// Counts what was kept, each release once.
fn summarize(releases: Vec<Release>, limit_gb: Option<f64>) -> SourcesReport {
    let mut seen = std::collections::HashSet::new();
    let mut unique: Vec<Release> = releases
        .into_iter()
        .filter(|release| {
            let key = release
                .guid
                .clone()
                .unwrap_or_else(|| format!("{:?}|{}", release.indexer, release.title));
            seen.insert(key)
        })
        .collect();
    unique.sort_by_key(|release| std::cmp::Reverse(release.seeders.unwrap_or(-1)));
    let size_gb = |release: &Release| release.size / BYTES_PER_GB;
    SourcesReport {
        status: SourcesStatus::Checked,
        found: u32::try_from(unique.len()).unwrap_or(u32::MAX),
        under_limit: limit_gb.map(|limit| {
            u32::try_from(unique.iter().filter(|r| size_gb(r) <= limit).count()).unwrap_or(u32::MAX)
        }),
        limit_gb,
        best_seeders: unique.iter().filter_map(|release| release.seeders).max(),
        releases: unique
            .iter()
            .take(LISTED)
            .map(|release| SourceRelease {
                title: release.title.clone(),
                size_gb: (size_gb(release) * 10.0).round() / 10.0,
                seeders: release.seeders,
                leechers: release.leechers,
                indexer: release.indexer.clone(),
            })
            .collect(),
        checked_at: Some(Utc::now()),
        namesake: false,
        identified: None,
        ids: unique
            .iter()
            .map(|release| (release.tmdb_id.unwrap_or(0), release.imdb_id.unwrap_or(0)))
            .collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn film(titles: &[&str], year: i32) -> SourceQuery {
        SourceQuery {
            media_type: MediaType::Movie,
            tmdb_id: 1,
            titles: titles.iter().map(|t| (*t).to_owned()).collect(),
            year: Some(year),
            release_date: None,
        }
    }

    fn series(titles: &[&str]) -> SourceQuery {
        SourceQuery {
            media_type: MediaType::Tv,
            ..film(titles, 2008)
        }
    }

    fn release(title: &str, gb: f64, seeders: Option<i64>, guid: &str) -> Release {
        Release {
            title: title.to_owned(),
            size: gb * BYTES_PER_GB,
            seeders,
            leechers: None,
            indexer: Some("C411".into()),
            guid: Some(guid.to_owned()),
            tmdb_id: None,
            imdb_id: None,
        }
    }

    #[test]
    fn a_release_is_identified_by_the_id_it_carries() {
        let with = |guid: &str, tmdb_id: Option<i64>, imdb_id: Option<i64>| Release {
            tmdb_id,
            imdb_id,
            ..release("Alone.2020.1080p", 2.0, Some(10), guid)
        };
        let report = summarize(
            vec![
                with("on-tmdb", Some(509_635), None),
                with("on-imdb", Some(0), Some(7_711_170)),
                with("the-other-film", Some(0), Some(10_192_566)),
                with("unknown", None, None),
            ],
            None,
        );
        assert_eq!(report.found, 4);
        assert_eq!(report.identified_as(509_635, Some(7_711_170)), 2);
        // Without the IMDb id of the film, only the TMDB id counts.
        assert_eq!(report.identified_as(509_635, None), 1);
    }

    #[test]
    fn a_film_is_named_by_its_title_followed_by_its_year() {
        let matrix = film(&["Matrix", "The Matrix"], 1999);
        assert!(names(&matrix, "Matrix.1999.MULTI.VFF.2160p.BluRay.x265-QTZ"));
        assert!(names(&matrix, "The Matrix (1999) 1080p BrRip x264 - YIFY"));
        // Its sequels, and a pack of the four films, are other things.
        assert!(!names(&matrix, "The.Matrix.Reloaded.2003.1080p"));
        assert!(!names(&matrix, "The Matrix 1-4 Pack 1999-2021 REMASTERED"));
        assert!(!names(&matrix, "Matrix.Resurrections.2021.MULTI"));
    }

    #[test]
    fn accents_and_punctuation_do_not_matter() {
        let devil = film(&["J'ai rencontré le Diable", "악마를 보았다"], 2010);
        assert!(names(
            &devil,
            "J.ai.rencontre.le.Diable.2010.MULTI.VFF.1080p.BluRay.REMUX"
        ));
        let spider = film(&["Spider-Man : Across the Spider-Verse"], 2023);
        assert!(names(
            &spider,
            "Spider.Man.Across.The.Spider.Verse.2023.MULTi.1080p"
        ));
        // A year next to the one TMDB gives is the same film.
        assert!(names(&spider, "Spider-Man Across the Spider-Verse (2024) VOSTFR"));
        assert!(!names(&spider, "Spider-Man Across the Spider-Verse 2026"));
    }

    #[test]
    fn a_series_is_named_by_its_title_followed_by_a_season_or_a_language() {
        let lost = series(&["Lost"]);
        assert!(names(&lost, "Lost.S01.MULTI.1080p.BluRay.x265"));
        assert!(names(&lost, "Lost Saison 2 FRENCH HDTV"));
        assert!(names(&lost, "Lost.INTEGRALE.MULTI.1080p"));
        assert!(names(&lost, "Lost S03E04 VOSTFR"));
        assert!(names(&lost, "Lost"));
        // Another series whose name starts the same way.
        assert!(!names(&lost, "Lost.in.Space.S01.MULTI.1080p"));
        assert!(!names(&lost, "Paradise.Lost.S01"));
    }

    #[test]
    fn a_title_still_to_come_is_not_looked_for() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 4).unwrap();
        let mut soon = film(&["Shrek 5"], 2027);
        assert!(not_released(&soon, today));
        soon.release_date = NaiveDate::from_ymd_opt(2026, 12, 3);
        assert!(!not_released(&soon, today));
        soon.release_date = NaiveDate::from_ymd_opt(2026, 12, 25);
        assert!(not_released(&soon, today));
    }

    #[test]
    fn releases_are_counted_once_and_against_the_limit() {
        let report = summarize(
            vec![
                release("A", 1.9, Some(924), "g1"),
                release("A again", 1.9, Some(924), "g1"),
                release("B", 6.2, Some(849), "g2"),
                release("C", 3.9, None, "g3"),
            ],
            Some(4.0),
        );
        assert_eq!(report.found, 3);
        assert_eq!(report.under_limit, Some(2));
        assert_eq!(report.best_seeders, Some(924));
        assert_eq!(report.releases[0].title, "A");
        assert_eq!(report.releases[1].size_gb, 6.2);
        assert!(!report.nothing_to_download());

        // Releases exist, but none fits: Radarr would refuse them all.
        let too_large = summarize(vec![release("B", 6.2, Some(849), "g2")], Some(4.0));
        assert!(too_large.nothing_to_download());
        // Without a limit, what is found can be downloaded.
        assert!(!summarize(vec![release("B", 6.2, Some(849), "g2")], None).nothing_to_download());
        assert!(summarize(Vec::new(), None).nothing_to_download());
        assert!(!SourcesReport::unchecked(SourcesStatus::NotConfigured).nothing_to_download());
    }

    #[test]
    fn the_same_name_is_asked_for_once() {
        let asked = distinct(&["Matrix".into(), "  ".into(), "MATRIX".into(), "The Matrix".into()]);
        assert_eq!(asked, ["Matrix", "The Matrix"]);
    }
}
