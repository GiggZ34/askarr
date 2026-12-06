//! The library: the titles Radarr and Sonarr hold, whether watched or not
//! (docs/conception/05-api.md, section 7).

use std::collections::HashMap;

use axum::{
    Json,
    extract::{Query, State, rejection::QueryRejection},
};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use tokio::task::JoinSet;
use utoipa::ToSchema;

use super::extract::{CurrentDevice, CurrentProfile};
use crate::{
    app::AppState,
    catalog::TitleInfo,
    connectors::{Service, tmdb::MediaType},
    error::{ApiError, ApiResult, ErrorBody},
    fiches::{FicheSummary, WatchStatus},
    library::{OwnedTitle, Reading, Title},
    sharing::{self, SharingReport},
};

/// Titles per page.
const PAGE_SIZE: usize = 20;

/// A title of the library.
#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryEntry {
    #[serde(flatten)]
    pub title: Title,
    /// When the title entered Radarr or Sonarr.
    pub added_at: Option<DateTime<Utc>>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct LibraryList {
    pub items: Vec<LibraryEntry>,
    pub page: u64,
    pub total_pages: u64,
    /// Titles the filters keep, on every page.
    pub total: u64,
    /// `radarr`, `sonarr`: the services asked for that gave no title because they are
    /// not set up or do not answer.
    pub unread: Vec<String>,
}

#[derive(Debug, Deserialize)]
pub struct ListParams {
    #[serde(rename = "type")]
    kind: Option<String>,
    watch: Option<String>,
    rated: Option<bool>,
    sort: Option<String>,
    page: Option<u64>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Watch {
    Watched,
    InProgress,
    Unwatched,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Sort {
    /// Last added first.
    Added,
    /// By name, as Radarr and Sonarr write it.
    Name,
}

/// What is watched is what has a record: the person rated it, or the import of the
/// watch history saw it.
fn watch_of(fiche: Option<&FicheSummary>) -> Watch {
    match fiche.map(|fiche| fiche.watch_status) {
        Some(WatchStatus::Watched) => Watch::Watched,
        Some(WatchStatus::InProgress) => Watch::InProgress,
        None => Watch::Unwatched,
    }
}

fn key(title: &OwnedTitle) -> (MediaType, i32) {
    (title.reference.media_type, title.reference.tmdb_id)
}

/// The titles the filters keep, in the order asked.
fn select(
    mut titles: Vec<OwnedTitle>,
    fiches: &HashMap<(MediaType, i32), FicheSummary>,
    watch: Option<Watch>,
    rated: Option<bool>,
    sort: Sort,
) -> Vec<OwnedTitle> {
    titles.retain(|title| {
        let fiche = fiches.get(&key(title));
        watch.is_none_or(|wanted| watch_of(fiche) == wanted)
            && rated.is_none_or(|wanted| fiche.is_some_and(|fiche| fiche.rating.is_some()) == wanted)
    });
    match sort {
        // A title without a date comes last; the id settles what the date leaves equal.
        Sort::Added => titles.sort_by(|a, b| {
            b.added_at
                .cmp(&a.added_at)
                .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
                .then_with(|| key(a).1.cmp(&key(b).1))
        }),
        Sort::Name => titles.sort_by(|a, b| {
            a.name
                .to_lowercase()
                .cmp(&b.name.to_lowercase())
                .then_with(|| key(a).1.cmp(&key(b).1))
        }),
    }
    titles
}

/// What is shown of a title TMDB cannot describe right now: what the service says.
fn bare(title: &OwnedTitle) -> TitleInfo {
    TitleInfo {
        media_type: title.reference.media_type,
        tmdb_id: title.reference.tmdb_id,
        title: title.name.clone(),
        original_title: None,
        year: title.year,
        is_anime: false,
        genres: Vec::new(),
        seasons: None,
        episodes: None,
        tmdb_rating: None,
        poster_url: None,
        overview: None,
    }
}

/// Describes the titles of one page with TMDB, all at once. The answers are kept a day,
/// so that only the first reading of a page asks TMDB.
async fn describe(state: &AppState, titles: &[OwnedTitle]) -> Vec<TitleInfo> {
    let mut readings = JoinSet::new();
    for (position, title) in titles.iter().enumerate() {
        let catalog = state.catalog.clone();
        let (media_type, tmdb_id) = key(title);
        readings.spawn(async move { (position, catalog.details(media_type, tmdb_id).await) });
    }
    let mut described: Vec<TitleInfo> = titles.iter().map(bare).collect();
    while let Some(reading) = readings.join_next().await {
        match reading {
            Ok((position, Ok(details))) => described[position] = details.info,
            Ok((position, Err(error))) => {
                tracing::debug!(tmdb_id = titles[position].reference.tmdb_id, %error, "title of the library not described");
            }
            Err(error) => tracing::warn!(%error, "reading of a title stopped"),
        }
    }
    described
}

#[utoipa::path(
    get, path = "/api/v1/library", tag = "library",
    description = "The titles Radarr and Sonarr hold, 20 per page, each with its state, its record and when it was added. Described by TMDB; a title TMDB cannot describe keeps the name its service gives it.",
    params(
        ("type" = Option<String>, Query, description = "`movie` or `tv`; both when absent"),
        ("watch" = Option<String>, Query, description = "`watched`, `in_progress` or `unwatched`"),
        ("rated" = Option<bool>, Query, description = "`true`: only the rated titles; `false`: only those without a rating"),
        ("sort" = Option<String>, Query, description = "`added` (default, last added first) or `title`"),
        ("page" = Option<u64>, Query, description = "From 1"),
    ),
    responses((status = 200, body = LibraryList), (status = 400, body = ErrorBody))
)]
pub async fn list_library(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    params: Result<Query<ListParams>, QueryRejection>,
) -> ApiResult<Json<LibraryList>> {
    let Query(params) = params.map_err(|rejection| ApiError::validation("query", rejection.body_text()))?;
    let media_type = match params.kind.as_deref() {
        None | Some("") => None,
        Some(raw) => {
            Some(MediaType::parse(raw).ok_or_else(|| ApiError::validation("type", "expected movie or tv"))?)
        }
    };
    let watch = match params.watch.as_deref() {
        None | Some("") => None,
        Some("watched") => Some(Watch::Watched),
        Some("in_progress") => Some(Watch::InProgress),
        Some("unwatched") => Some(Watch::Unwatched),
        Some(_) => {
            return Err(ApiError::validation(
                "watch",
                "expected watched, in_progress or unwatched",
            ));
        }
    };
    let sort = match params.sort.as_deref() {
        None | Some("" | "added") => Sort::Added,
        Some("title") => Sort::Name,
        Some(_) => return Err(ApiError::validation("sort", "expected added or title")),
    };
    let page = params.page.unwrap_or(1);
    if page == 0 {
        return Err(ApiError::validation("page", "starts at 1"));
    }

    let owned = state.library.owned(media_type).await;
    let unread = [
        (MediaType::Movie, Service::Radarr),
        (MediaType::Tv, Service::Sonarr),
    ]
    .into_iter()
    .filter(|(kind, _)| media_type.is_none_or(|asked| asked == *kind))
    .filter(|(kind, _)| owned.reading(*kind) != Reading::Read)
    .map(|(_, service)| service.as_str().to_owned())
    .collect();

    let keys: Vec<(MediaType, i32)> = owned.titles.iter().map(key).collect();
    let mut fiches = state.fiches.summaries(&profile.id, &keys).await?;
    let kept = select(owned.titles, &fiches, watch, params.rated, sort);
    let total = kept.len();
    let start = usize::try_from(page - 1)
        .unwrap_or(usize::MAX)
        .saturating_mul(PAGE_SIZE);
    let shown: Vec<OwnedTitle> = kept.into_iter().skip(start).take(PAGE_SIZE).collect();
    let described = describe(&state, &shown).await;

    Ok(Json(LibraryList {
        items: shown
            .into_iter()
            .zip(described)
            .map(|(title, info)| LibraryEntry {
                title: Title {
                    info,
                    fiche: fiches.remove(&key(&title)),
                    library: title.state,
                },
                added_at: title.added_at,
            })
            .collect(),
        page,
        total_pages: (total.div_ceil(PAGE_SIZE)) as u64,
        total: total as u64,
        unread,
    }))
}

#[utoipa::path(
    get, path = "/api/v1/sharing", tag = "library",
    description = "What the server shares, read in qBittorrent: the totals, and the files it has in full, those where sharing counts most first (few people have them, some wait for them), each with the indexer Radarr or Sonarr took it from. Without qBittorrent, `status` is `not_configured`.",
    responses(
        (status = 200, body = SharingReport),
        (status = 502, body = ErrorBody, description = "`qbittorrent_unreachable`, `qbittorrent_unauthorized`, …"),
    )
)]
pub async fn sharing(
    State(state): State<AppState>,
    _device: CurrentDevice,
) -> ApiResult<Json<SharingReport>> {
    let Some(client) = state.connections.qbittorrent().await? else {
        return Ok(Json(SharingReport::not_configured()));
    };
    let (overview, indexers) = tokio::join!(client.overview(), state.library.indexers_by_download());
    let (totals, torrents) = overview?;
    Ok(Json(sharing::report(&totals, &torrents, &indexers)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::{LibraryState, LibraryStatus, TitleRef};

    fn owned(tmdb_id: i32, name: &str, added: Option<&str>) -> OwnedTitle {
        OwnedTitle {
            reference: TitleRef {
                media_type: MediaType::Movie,
                tmdb_id,
                tvdb_id: None,
            },
            name: name.to_owned(),
            year: None,
            added_at: added.map(|date| date.parse().expect("date")),
            state: LibraryState {
                status: LibraryStatus::Available,
                step: None,
                progress: None,
            },
        }
    }

    fn fiche(rating: Option<i32>, watch_status: WatchStatus) -> FicheSummary {
        FicheSummary {
            id: "f".into(),
            rating,
            has_review: false,
            watch_status,
            watched_at: None,
        }
    }

    fn ids(titles: &[OwnedTitle]) -> Vec<i32> {
        titles.iter().map(|title| title.reference.tmdb_id).collect()
    }

    fn shelf() -> Vec<OwnedTitle> {
        vec![
            owned(1, "the Matrix", Some("2024-01-01T00:00:00Z")),
            owned(2, "Arrival", Some("2024-03-01T00:00:00Z")),
            owned(3, "Inception", None),
        ]
    }

    #[test]
    fn the_last_added_comes_first_and_a_title_without_a_date_last() {
        let none = HashMap::new();
        assert_eq!(ids(&select(shelf(), &none, None, None, Sort::Added)), [2, 1, 3]);
        // Capitals do not count in a sort by name.
        assert_eq!(ids(&select(shelf(), &none, None, None, Sort::Name)), [2, 3, 1]);
    }

    #[test]
    fn a_title_is_watched_when_it_has_a_record() {
        let fiches = HashMap::from([
            ((MediaType::Movie, 1), fiche(Some(8), WatchStatus::Watched)),
            ((MediaType::Movie, 2), fiche(None, WatchStatus::InProgress)),
        ]);
        let kept = |watch, rated| ids(&select(shelf(), &fiches, watch, rated, Sort::Name));
        assert_eq!(kept(Some(Watch::Watched), None), [1]);
        assert_eq!(kept(Some(Watch::InProgress), None), [2]);
        assert_eq!(kept(Some(Watch::Unwatched), None), [3]);
        assert_eq!(kept(None, Some(true)), [1]);
        // Without a rating: watched or not.
        assert_eq!(kept(None, Some(false)), [2, 3]);
        assert_eq!(kept(Some(Watch::Watched), Some(false)), Vec::<i32>::new());
    }
}
