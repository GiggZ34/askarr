//! Dispatcharr client: the films and series it offers as video on demand
//! (docs/conception/06-connecteurs.md, section 6 quater).
//!
//! Askarr only reads: the version, and the two lists with the TMDB id of each title.

use serde::Deserialize;

use super::{ConnectorError, Service, join, read_json, send_read, tmdb::MediaType};

/// The most Dispatcharr gives in one answer.
pub const PAGE_SIZE: u32 = 100;

#[derive(Debug, Clone, Deserialize)]
pub struct Version {
    pub version: String,
}

/// A film or a series of the lists. Only what Askarr matches a title with.
#[derive(Debug, Clone, Deserialize)]
pub struct VodTitle {
    /// The id of a title on TMDB, as the source of the list gave it. Often absent.
    #[serde(default)]
    pub tmdb_id: Option<String>,
}

impl VodTitle {
    /// The TMDB id, when the list carries a usable one.
    pub fn tmdb(&self) -> Option<i32> {
        self.tmdb_id
            .as_deref()
            .and_then(|raw| raw.trim().parse::<i32>().ok())
            .filter(|id| *id > 0)
    }
}

/// One answer of a list.
#[derive(Debug, Clone, Deserialize)]
pub struct VodPage {
    /// Titles in the whole list.
    pub count: u64,
    /// Absent on the last page.
    pub next: Option<String>,
    #[serde(default)]
    pub results: Vec<VodTitle>,
}

#[derive(Clone)]
pub struct DispatcharrClient {
    http: reqwest::Client,
    base_url: String,
    api_key: String,
}

impl DispatcharrClient {
    pub fn new(http: reqwest::Client, base_url: &str, api_key: &str) -> Self {
        Self {
            http,
            base_url: base_url.to_owned(),
            api_key: api_key.trim().to_owned(),
        }
    }

    /// Checks that the address is a Dispatcharr. It answers without a key: the key is
    /// checked by reading a list.
    pub async fn version(&self) -> Result<Version, ConnectorError> {
        let path = "/api/core/version/";
        let url = join(&self.base_url, path);
        let response = send_read(Service::Dispatcharr, path, || self.http.get(&url)).await?;
        read_json(Service::Dispatcharr, response).await
    }

    /// One page of the films or of the series, from page 1.
    pub async fn page(&self, media_type: MediaType, page: u32, size: u32) -> Result<VodPage, ConnectorError> {
        let path = match media_type {
            MediaType::Movie => "/api/vod/movies/",
            MediaType::Tv => "/api/vod/series/",
        };
        let url = join(&self.base_url, path);
        let (page, size) = (page.to_string(), size.to_string());
        let response = send_read(Service::Dispatcharr, path, || {
            self.http
                .get(&url)
                .header("X-API-Key", &self.api_key)
                .query(&[("page", page.as_str()), ("page_size", size.as_str())])
        })
        .await?;
        read_json(Service::Dispatcharr, response).await
    }

    /// How many films or series the list holds. Checks the key too.
    pub async fn count(&self, media_type: MediaType) -> Result<u64, ConnectorError> {
        Ok(self.page(media_type, 1, 1).await?.count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_tmdb_id_is_read_only_when_it_is_a_number() {
        let title = |raw: Option<&str>| VodTitle {
            tmdb_id: raw.map(str::to_owned),
        };
        assert_eq!(title(Some("1124")).tmdb(), Some(1124));
        assert_eq!(title(Some(" 27205 ")).tmdb(), Some(27205));
        assert_eq!(title(Some("")).tmdb(), None);
        assert_eq!(title(Some("tt0482571")).tmdb(), None);
        assert_eq!(title(Some("0")).tmdb(), None);
        assert_eq!(title(None).tmdb(), None);
    }
}
