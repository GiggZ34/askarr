//! What the server shares, read in qBittorrent, in the order where its sharing counts
//! most: few people have the file, and some wait for it.

use std::collections::HashMap;

use serde::Serialize;
use utoipa::ToSchema;

use crate::connectors::{
    qbittorrent::{ServerState, Torrent},
    tmdb::MediaType,
};

const BYTES_PER_GB: f64 = 1024.0 * 1024.0 * 1024.0;
/// At most this many people have the file: it is poorly shared.
const FEW_SEEDERS: i64 = 20;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "snake_case")]
pub enum SharingStatus {
    /// qBittorrent is not set: nothing is known.
    NotConfigured,
    Read,
}

/// One file the server has in full and shares.
#[derive(Debug, Clone, PartialEq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharedFile {
    /// The title read in the name of the torrent, such as `Matrix (1999)`.
    pub name: String,
    /// A film or a series, when the torrent says which.
    pub media_type: Option<MediaType>,
    pub size_gb: f64,
    /// People who have the whole file. `null` when the tracker did not say.
    pub seeders: Option<i64>,
    /// People who wait for it. `null` when the tracker did not say.
    pub leechers: Option<i64>,
    /// Few people have it: sharing it matters.
    pub few_sources: bool,
    /// Sent over received.
    pub ratio: f64,
    pub uploaded_gb: f64,
    /// The indexer Radarr or Sonarr took it from. `null` for a file they did not
    /// download, or took too long ago to remember.
    pub indexer: Option<String>,
}

#[derive(Debug, Clone, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct SharingReport {
    pub status: SharingStatus,
    /// Sent for the files listed.
    pub uploaded_gb: f64,
    /// Sent over received, for the files listed.
    pub ratio: Option<f64>,
    /// Sent since qBittorrent was installed, torrents since removed included: it can be
    /// far above what the files listed sent.
    pub all_time_uploaded_gb: f64,
    /// Sent over received since qBittorrent was installed.
    pub all_time_ratio: Option<f64>,
    /// Bytes per second being sent now.
    pub upload_speed: f64,
    /// The files in full, those where sharing counts most first.
    pub files: Vec<SharedFile>,
}

impl SharingReport {
    pub fn not_configured() -> Self {
        Self {
            status: SharingStatus::NotConfigured,
            uploaded_gb: 0.0,
            ratio: None,
            all_time_uploaded_gb: 0.0,
            all_time_ratio: None,
            upload_speed: 0.0,
            files: Vec::new(),
        }
    }
}

fn rounded(value: f64, digits: i32) -> f64 {
    let scale = 10f64.powi(digits);
    (value * scale).round() / scale
}

/// The title a torrent is named after: the words before its year or its season, with
/// the year when there is one. `Spider-Man.Across.the.Spider-Verse.2023.MULTi.1080p`
/// reads `Spider-Man Across the Spider-Verse (2023)`.
fn readable(name: &str) -> String {
    let spaced = name.replace(['.', '_'], " ");
    let mut kept: Vec<&str> = Vec::new();
    let mut year = None;
    for word in spaced.split_whitespace() {
        let bare = word.trim_matches(|c| c == '(' || c == ')' || c == '[' || c == ']');
        let is_year = bare.len() == 4
            && bare
                .parse::<i32>()
                .is_ok_and(|year| (1900..=2099).contains(&year));
        // A year at the very start is part of the title, as in `2001 A Space Odyssey`.
        if is_year && !kept.is_empty() {
            year = Some(bare);
            break;
        }
        let lower = bare.to_lowercase();
        let season = lower
            .strip_prefix('s')
            .is_some_and(|rest| rest.len() >= 2 && rest.chars().take(2).all(|c| c.is_ascii_digit()));
        if season && !kept.is_empty() {
            break;
        }
        kept.push(word);
    }
    while kept.last().is_some_and(|word| *word == "-") {
        kept.pop();
    }
    if kept.is_empty() {
        return spaced.trim().to_owned();
    }
    match year {
        Some(year) => format!("{} ({year})", kept.join(" ")),
        None => kept.join(" "),
    }
}

/// A film or a series, from the category Radarr and Sonarr give their downloads.
fn kind(torrent: &Torrent) -> Option<MediaType> {
    let category = torrent.category.to_lowercase();
    if category.contains("radarr") || category.contains("movie") || category.contains("film") {
        Some(MediaType::Movie)
    } else if category.contains("sonarr") || category.contains("tv") || category.contains("serie") {
        Some(MediaType::Tv)
    } else {
        None
    }
}

/// How much sharing a file matters: the more people wait for each person who has it,
/// the more. A file whose tracker said nothing comes last.
fn need(file: &SharedFile) -> f64 {
    match (file.seeders, file.leechers) {
        (Some(seeders), Some(leechers)) => (leechers + 1) as f64 / (seeders + 1) as f64,
        _ => -1.0,
    }
}

/// What qBittorrent holds, as the app shows it. Downloads still under way are not
/// shared files yet. `indexers` are those of the downloads Radarr and Sonarr took, by
/// the hash of the torrent in lower case.
pub fn report(
    state: &ServerState,
    torrents: &[Torrent],
    indexers: &HashMap<String, String>,
) -> SharingReport {
    let known = |count: i64| (count >= 0).then_some(count);
    let complete = || torrents.iter().filter(|torrent| torrent.progress >= 1.0);
    let sent: f64 = complete().map(|torrent| torrent.uploaded).sum();
    let received: f64 = complete().map(|torrent| torrent.downloaded).sum();
    let mut files: Vec<SharedFile> = complete()
        .map(|torrent| {
            let seeders = known(torrent.num_complete);
            SharedFile {
                name: readable(&torrent.name),
                media_type: kind(torrent),
                size_gb: rounded(torrent.size / BYTES_PER_GB, 1),
                seeders,
                leechers: known(torrent.num_incomplete),
                few_sources: seeders.is_some_and(|seeders| seeders <= FEW_SEEDERS),
                ratio: rounded(torrent.ratio, 2),
                uploaded_gb: rounded(torrent.uploaded / BYTES_PER_GB, 3),
                indexer: indexers.get(&torrent.hash.to_lowercase()).cloned(),
            }
        })
        .collect();
    files.sort_by(|a, b| {
        need(b)
            .total_cmp(&need(a))
            .then(a.seeders.cmp(&b.seeders))
            .then(a.name.cmp(&b.name))
    });
    SharingReport {
        status: SharingStatus::Read,
        uploaded_gb: rounded(sent / BYTES_PER_GB, 3),
        ratio: (received > 0.0).then(|| rounded(sent / received, 2)),
        all_time_uploaded_gb: rounded(state.alltime_ul / BYTES_PER_GB, 2),
        upload_speed: state.up_info_speed,
        all_time_ratio: state
            .global_ratio
            .as_deref()
            .and_then(|ratio| ratio.parse::<f64>().ok())
            .map(|ratio| rounded(ratio, 2)),
        files,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn torrent(name: &str, category: &str, seeders: i64, leechers: i64, progress: f64) -> Torrent {
        Torrent {
            name: name.to_owned(),
            category: category.to_owned(),
            size: 3.0 * BYTES_PER_GB,
            progress,
            num_complete: seeders,
            num_incomplete: leechers,
            ratio: 0.456,
            uploaded: 1.5 * BYTES_PER_GB,
            downloaded: 3.0 * BYTES_PER_GB,
            ..Torrent::default()
        }
    }

    #[test]
    fn a_torrent_is_named_after_its_title() {
        assert_eq!(
            readable("Spider-Man.Across.the.Spider-Verse.2023.MULTi.VFF.1080p.BluRay.REMUX"),
            "Spider-Man Across the Spider-Verse (2023)"
        );
        assert_eq!(
            readable("Spider-Man - Brand New Day (2026)"),
            "Spider-Man - Brand New Day (2026)"
        );
        assert_eq!(
            readable("Breaking.Bad.S05.MULTI.1080p.BluRay.x265"),
            "Breaking Bad"
        );
        assert_eq!(
            readable("2001.A.Space.Odyssey.1968.1080p"),
            "2001 A Space Odyssey (1968)"
        );
        // Nothing to cut at: the name as it is, without its dots.
        assert_eq!(readable("some_home_video"), "some home video");
    }

    #[test]
    fn the_files_where_sharing_counts_most_come_first() {
        let state = ServerState {
            alltime_ul: 2.5 * BYTES_PER_GB,
            up_info_speed: 1200.0,
            global_ratio: Some("0.03".into()),
        };
        let shared = report(
            &state,
            &[
                torrent("Well.Shared.2020.1080p", "radarr", 1912, 8, 1.0),
                torrent("Rare.2010.1080p", "radarr", 13, 6, 1.0),
                torrent("Quiet.S01.1080p", "tv-sonarr", 19, 0, 1.0),
                torrent("Unknown.2015.1080p", "", -1, -1, 1.0),
                torrent("Still.Coming.2024.1080p", "radarr", 5, 50, 0.4),
            ],
            &HashMap::new(),
        );
        assert_eq!(shared.status, SharingStatus::Read);
        // The totals are those of the four files listed, not of the download under way.
        assert_eq!(shared.uploaded_gb, 6.0);
        assert_eq!(shared.ratio, Some(0.5));
        // What qBittorrent counts since it was installed is told apart.
        assert_eq!(shared.all_time_uploaded_gb, 2.5);
        assert_eq!(shared.all_time_ratio, Some(0.03));
        // The download under way is not a shared file yet.
        let names: Vec<&str> = shared.files.iter().map(|file| file.name.as_str()).collect();
        assert_eq!(
            names,
            ["Rare (2010)", "Quiet", "Well Shared (2020)", "Unknown (2015)"]
        );
        let rare = &shared.files[0];
        assert!(rare.few_sources);
        assert_eq!(rare.media_type, Some(MediaType::Movie));
        assert_eq!((rare.seeders, rare.leechers), (Some(13), Some(6)));
        assert_eq!((rare.size_gb, rare.uploaded_gb, rare.ratio), (3.0, 1.5, 0.46));
        assert_eq!(shared.files[1].media_type, Some(MediaType::Tv));
        assert!(!shared.files[2].few_sources);
        // A tracker that said nothing: neither few nor many.
        assert_eq!(shared.files[3].seeders, None);
        assert!(!shared.files[3].few_sources);
        assert_eq!(shared.files[3].media_type, None);
    }

    #[test]
    fn a_file_says_the_indexer_it_was_taken_from() {
        let from_radarr = Torrent {
            hash: "ABC123".into(),
            ..torrent("Rare.2010.1080p", "radarr", 13, 6, 1.0)
        };
        let by_hand = Torrent {
            hash: "def456".into(),
            ..torrent("Added.By.Hand.2015.1080p", "", 40, 2, 1.0)
        };
        // The services write the hash in upper case, qBittorrent in lower case.
        let indexers = HashMap::from([("abc123".to_owned(), "C411".to_owned())]);
        let shared = report(&ServerState::default(), &[from_radarr, by_hand], &indexers);
        let of = |name: &str| {
            shared
                .files
                .iter()
                .find(|file| file.name == name)
                .and_then(|file| file.indexer.clone())
        };
        assert_eq!(of("Rare (2010)"), Some("C411".to_owned()));
        // What neither Radarr nor Sonarr downloaded has no indexer to name.
        assert_eq!(of("Added By Hand (2015)"), None);
    }
}
