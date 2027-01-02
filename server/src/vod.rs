//! The films and series offered as video on demand, through Dispatcharr
//! (docs/conception/06-connecteurs.md, section 6 quater).
//!
//! Dispatcharr cannot be asked about one title by its TMDB id: its lists are read whole,
//! in the background, and kept in memory. A title is matched by its TMDB id only; what a
//! list names without an id is left out.
//!
//! Askarr plays nothing. A title on demand is watched in Jellyfin, where Dispatcharr
//! puts its titles as a library: the link given here opens its page there.

use std::{
    collections::{HashMap, HashSet},
    sync::{Arc, RwLock},
    time::Duration,
};

use serde::Serialize;
use tokio::sync::{Mutex, Notify};
use utoipa::ToSchema;

use crate::{
    agent::Expiring,
    connections::{ConnectionError, Connections},
    connectors::{
        ConnectorError,
        dispatcharr::{DispatcharrClient, PAGE_SIZE},
        jellyfin::{JellyfinClient, LibraryItem},
        tmdb::MediaType,
    },
    settings::{JellyfinSettings, SettingsStore, secret_names},
};

/// The lists are read again this often.
const REFRESH: Duration = Duration::from_secs(6 * 60 * 60);
/// After a failed read, the next try.
const RETRY: Duration = Duration::from_secs(10 * 60);
/// The most pages read of one list: 200 000 titles.
const MAX_PAGES: u32 = 2000;
/// How long the ids of the Jellyfin items are kept.
const JELLYFIN_TTL: Duration = Duration::from_secs(10 * 60);

type Key = (MediaType, i32);

/// A title offered on demand.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct VodOffer {
    /// The page of the title in Jellyfin, where it is watched. Absent when Jellyfin is
    /// not connected, does not hold the title, or has no address a phone can open.
    pub watch_url: Option<String>,
}

/// The Jellyfin items by title, and the id of that Jellyfin.
#[derive(Clone, Default)]
struct JellyfinItems {
    server_id: String,
    items: Arc<HashMap<Key, String>>,
}

#[derive(Clone)]
pub struct Vod {
    connections: Connections,
    settings: SettingsStore,
    http: reqwest::Client,
    /// Sent to Jellyfin as the device id of this installation.
    server_id: String,
    /// The address phones reach this server at, when the owner set one.
    public_url: Option<String>,
    titles: Arc<RwLock<Arc<HashSet<Key>>>>,
    jellyfin: Arc<Mutex<Expiring<JellyfinItems>>>,
    changed: Arc<Notify>,
}

impl Vod {
    pub fn new(
        connections: Connections,
        settings: SettingsStore,
        http: reqwest::Client,
        server_id: String,
        public_url: Option<String>,
    ) -> Self {
        Self {
            connections,
            settings,
            http,
            server_id,
            public_url,
            titles: Arc::default(),
            jellyfin: Arc::new(Mutex::new(Expiring::new(JELLYFIN_TTL))),
            changed: Arc::default(),
        }
    }

    /// Reads the lists now and then, for as long as the server runs.
    pub async fn run(self) {
        loop {
            let wait = match self.refresh().await {
                Ok(()) => REFRESH,
                Err(error) => {
                    tracing::warn!(%error, "the video on demand lists could not be read");
                    RETRY
                }
            };
            tokio::select! {
                () = tokio::time::sleep(wait) => {}
                () = self.changed.notified() => {}
            }
        }
    }

    /// The settings of Dispatcharr changed: the lists are read again.
    pub fn settings_changed(&self) {
        self.changed.notify_one();
    }

    /// Reads both lists whole. Without Dispatcharr, nothing is on demand. A failure
    /// keeps what was read before.
    pub async fn refresh(&self) -> Result<(), ConnectionError> {
        let Some(client) = self.connections.dispatcharr().await? else {
            self.keep(HashSet::new());
            return Ok(());
        };
        let mut titles = HashSet::new();
        for media_type in [MediaType::Movie, MediaType::Tv] {
            read_list(&client, media_type, &mut titles).await?;
        }
        tracing::info!(titles = titles.len(), "video on demand lists read");
        self.keep(titles);
        Ok(())
    }

    fn keep(&self, titles: HashSet<Key>) {
        *self.titles.write().unwrap_or_else(|e| e.into_inner()) = Arc::new(titles);
    }

    fn known(&self) -> Arc<HashSet<Key>> {
        self.titles.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Whether a title is offered on demand.
    pub fn has(&self, media_type: MediaType, tmdb_id: i32) -> bool {
        self.known().contains(&(media_type, tmdb_id))
    }

    /// Among these titles, those offered on demand.
    pub fn among(&self, titles: &[Key]) -> HashSet<Key> {
        let known = self.known();
        titles.iter().filter(|key| known.contains(key)).copied().collect()
    }

    /// What the app shows of a title on demand. None when it is not on demand.
    pub async fn offer(&self, media_type: MediaType, tmdb_id: i32) -> Option<VodOffer> {
        if !self.has(media_type, tmdb_id) {
            return None;
        }
        let watch_url = match self.watch_url(media_type, tmdb_id).await {
            Ok(url) => url,
            Err(error) => {
                tracing::warn!(%error, "the Jellyfin page of a title on demand could not be found");
                None
            }
        };
        Some(VodOffer { watch_url })
    }

    async fn watch_url(
        &self,
        media_type: MediaType,
        tmdb_id: i32,
    ) -> Result<Option<String>, ConnectionError> {
        let settings = self.settings.load::<JellyfinSettings>().await?;
        let token = self.settings.secret(secret_names::JELLYFIN_ACCESS_TOKEN).await?;
        let (Some(url), Some(user_id), Some(token)) = (settings.url, settings.user_id, token) else {
            return Ok(None);
        };
        let Some(base) = phone_address(&url, self.public_url.as_deref()) else {
            return Ok(None);
        };
        let mut kept = self.jellyfin.lock().await;
        let jellyfin = match kept.get() {
            Some(jellyfin) => jellyfin,
            None => {
                let client = JellyfinClient::new(self.http.clone(), &url, &self.server_id, Some(token));
                let read = read_jellyfin(&client, &user_id).await?;
                kept.set(read.clone());
                read
            }
        };
        Ok(jellyfin.items.get(&(media_type, tmdb_id)).map(|item| {
            format!(
                "{}/web/#/details?id={item}&serverId={}",
                base.trim_end_matches('/'),
                jellyfin.server_id
            )
        }))
    }
}

/// Reads one list page after page, keeping the titles that carry a TMDB id.
async fn read_list(
    client: &DispatcharrClient,
    media_type: MediaType,
    titles: &mut HashSet<Key>,
) -> Result<(), ConnectorError> {
    for page in 1..=MAX_PAGES {
        let read = client.page(media_type, page, PAGE_SIZE).await?;
        let last = read.next.is_none() || read.results.is_empty();
        titles.extend(
            read.results
                .iter()
                .filter_map(|title| Some((media_type, title.tmdb()?))),
        );
        if last {
            break;
        }
    }
    Ok(())
}

/// The films and series of Jellyfin, by TMDB id.
async fn read_jellyfin(client: &JellyfinClient, user_id: &str) -> Result<JellyfinItems, ConnectorError> {
    let server_id = client.public_info().await?.id;
    let mut items = HashMap::new();
    let by_tmdb = |media_type: MediaType, list: Vec<LibraryItem>, items: &mut HashMap<Key, String>| {
        for item in list {
            if let Some(tmdb_id) = item.provider_id("Tmdb").and_then(|id| id.parse::<i32>().ok()) {
                items.entry((media_type, tmdb_id)).or_insert(item.id);
            }
        }
    };
    by_tmdb(MediaType::Movie, client.movies(user_id).await?, &mut items);
    by_tmdb(MediaType::Tv, client.series(user_id).await?, &mut items);
    Ok(JellyfinItems {
        server_id,
        items: Arc::new(items),
    })
}

/// The address a phone opens Jellyfin at. The one of the settings is the one this
/// server uses: when it only means "this machine", the host phones reach Askarr at
/// takes its place. None when no such host is known.
fn phone_address(jellyfin_url: &str, public_url: Option<&str>) -> Option<String> {
    let mut url = reqwest::Url::parse(jellyfin_url).ok()?;
    let local = match url.host()? {
        url::Host::Domain(name) => name.eq_ignore_ascii_case("localhost"),
        url::Host::Ipv4(ip) => ip.is_loopback(),
        url::Host::Ipv6(ip) => ip.is_loopback(),
    };
    if local {
        let public = reqwest::Url::parse(public_url?).ok()?;
        url.set_host(Some(public.host_str()?)).ok()?;
    }
    Some(url.as_str().trim_end_matches('/').to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn jellyfin_keeps_its_address_unless_it_only_means_this_machine() {
        assert_eq!(
            phone_address("http://192.168.1.20:8096", None).as_deref(),
            Some("http://192.168.1.20:8096")
        );
        assert_eq!(
            phone_address(
                "https://films.example.org/jellyfin",
                Some("http://192.168.1.20:5056")
            )
            .as_deref(),
            Some("https://films.example.org/jellyfin")
        );
        assert_eq!(
            phone_address("http://localhost:8096", Some("http://192.168.1.20:5056")).as_deref(),
            Some("http://192.168.1.20:8096")
        );
        assert_eq!(
            phone_address("http://127.0.0.1:8096", Some("https://askarr.example.org")).as_deref(),
            Some("http://askarr.example.org:8096")
        );
        assert_eq!(phone_address("http://localhost:8096", None), None);
        assert_eq!(phone_address("http://[::1]:8096", None), None);
    }
}
