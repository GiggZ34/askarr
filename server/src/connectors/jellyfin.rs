//! Jellyfin client: address check, sign-in, token check, sign-out and the items of the
//! library with what the user watched (docs/conception/06-connecteurs.md, section 6).

use std::collections::HashMap;

use serde::{Deserialize, Serialize};

use super::{ConnectorError, Service, check_status, join, read_json, send_read, send_write};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PublicInfo {
    /// The id of the server, which its pages carry in their address.
    #[serde(default)]
    pub id: String,
    pub version: String,
    #[serde(default)]
    pub product_name: String,
    #[serde(default)]
    pub server_name: String,
}

/// The device id Askarr gives Jellyfin for a member: one per account. Jellyfin closes
/// the other sessions of a device when someone signs in on it, so the owner and each
/// member need their own.
pub fn member_device_id(server_id: &str, username: &str) -> String {
    use sha2::{Digest, Sha256};
    let account = hex::encode(Sha256::digest(username.trim().to_lowercase().as_bytes()));
    format!("{server_id}-{}", &account[..12])
}

#[derive(Debug, Clone)]
pub struct SignedIn {
    pub access_token: String,
    pub user_id: String,
    pub user_name: String,
    pub is_administrator: bool,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AuthenticationResult {
    access_token: String,
    user: AuthUser,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AuthUser {
    id: String,
    name: String,
    #[serde(default)]
    policy: Option<AuthPolicy>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct AuthPolicy {
    #[serde(default)]
    is_administrator: bool,
}

#[derive(Serialize)]
#[serde(rename_all = "PascalCase")]
struct AuthenticateByName<'a> {
    username: &'a str,
    pw: &'a str,
}

/// What the user did with an item.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct UserData {
    /// Watched to the end. For a series: every episode.
    #[serde(default)]
    pub played: bool,
    /// Such as `2026-12-02T18:45:14.6604768Z`.
    pub last_played_date: Option<String>,
    /// Series: episodes not watched yet.
    pub unplayed_item_count: Option<i32>,
}

/// A film or a series of the Jellyfin library.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct LibraryItem {
    pub id: String,
    #[serde(default)]
    pub name: String,
    /// Ids of the item on other sites, by site: `Tmdb`, `Tvdb`, `Imdb`.
    #[serde(default)]
    pub provider_ids: HashMap<String, Option<String>>,
    #[serde(default)]
    pub user_data: UserData,
    /// Series: every episode.
    pub recursive_item_count: Option<i32>,
}

impl LibraryItem {
    /// The id of the item on a site. The name of the site is matched whatever its
    /// capitals: Jellyfin and its plugins do not all write it the same way.
    pub fn provider_id(&self, site: &str) -> Option<&str> {
        self.provider_ids
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(site))
            .and_then(|(_, id)| id.as_deref())
            .map(str::trim)
            .filter(|id| !id.is_empty())
    }
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct ItemsPage {
    #[serde(default)]
    items: Vec<LibraryItem>,
    #[serde(default)]
    total_record_count: usize,
}

/// Items asked for at once.
const ITEMS_PAGE_SIZE: usize = 500;

#[derive(Clone)]
pub struct JellyfinClient {
    http: reqwest::Client,
    base_url: String,
    /// Stable id of this installation, so Jellyfin lists one device for Askarr.
    device_id: String,
    token: Option<String>,
}

impl JellyfinClient {
    pub fn new(http: reqwest::Client, base_url: &str, device_id: &str, token: Option<String>) -> Self {
        Self {
            http,
            base_url: base_url.to_owned(),
            device_id: device_id.to_owned(),
            token,
        }
    }

    fn authorization(&self) -> String {
        let mut value = format!(
            r#"MediaBrowser Client="Askarr", Device="Askarr server", DeviceId="{}", Version="{}""#,
            self.device_id,
            env!("CARGO_PKG_VERSION")
        );
        if let Some(token) = &self.token {
            value.push_str(&format!(r#", Token="{token}""#));
        }
        value
    }

    fn request(&self, method: reqwest::Method, path: &str) -> reqwest::RequestBuilder {
        self.http
            .request(method, join(&self.base_url, path))
            .header("Authorization", self.authorization())
    }

    /// Checks that the address is a Jellyfin server. No credentials needed.
    pub async fn public_info(&self) -> Result<PublicInfo, ConnectorError> {
        let path = "/System/Info/Public";
        let response = send_read(Service::Jellyfin, path, || {
            self.request(reqwest::Method::GET, path)
        })
        .await?;
        let info: PublicInfo = read_json(Service::Jellyfin, response).await?;
        if !info.product_name.to_ascii_lowercase().contains("jellyfin") {
            return Err(ConnectorError::WrongService {
                service: Service::Jellyfin,
                found: info.product_name,
            });
        }
        Ok(info)
    }

    /// Signs in with a user name and password. The password is not kept by anyone.
    pub async fn authenticate(&self, username: &str, password: &str) -> Result<SignedIn, ConnectorError> {
        let path = "/Users/AuthenticateByName";
        let request = self
            .request(reqwest::Method::POST, path)
            .json(&AuthenticateByName {
                username,
                pw: password,
            });
        let response = send_write(Service::Jellyfin, path, request).await?;
        let result: AuthenticationResult = read_json(Service::Jellyfin, response).await?;
        Ok(SignedIn {
            access_token: result.access_token,
            user_id: result.user.id,
            user_name: result.user.name,
            is_administrator: result.user.policy.is_some_and(|p| p.is_administrator),
        })
    }

    /// Checks that the stored token still works.
    pub async fn check_token(&self) -> Result<(), ConnectorError> {
        let path = "/Users/Me";
        let response = send_read(Service::Jellyfin, path, || {
            self.request(reqwest::Method::GET, path)
        })
        .await?;
        check_status(Service::Jellyfin, response).map(|_| ())
    }

    /// What became of an account, as an administrator sees it. None when this token
    /// cannot tell: it is not an administrator's.
    pub async fn account_state(&self, user_id: &str) -> Result<Option<AccountState>, ConnectorError> {
        let path = format!("/Users/{user_id}");
        let response = send_read(Service::Jellyfin, &path, || {
            self.request(reqwest::Method::GET, &path)
        })
        .await?;
        match response.status() {
            reqwest::StatusCode::NOT_FOUND => return Ok(Some(AccountState::Removed)),
            reqwest::StatusCode::UNAUTHORIZED | reqwest::StatusCode::FORBIDDEN => return Ok(None),
            _ => {}
        }
        let user: UserState =
            read_json(Service::Jellyfin, check_status(Service::Jellyfin, response)?).await?;
        Ok(Some(if user.policy.is_some_and(|policy| policy.is_disabled) {
            AccountState::Disabled
        } else {
            AccountState::Active
        }))
    }

    /// The films the user watched to the end.
    pub async fn played_movies(&self, user_id: &str) -> Result<Vec<LibraryItem>, ConnectorError> {
        self.items(
            user_id,
            &[
                ("IncludeItemTypes", "Movie"),
                ("Filters", "IsPlayed"),
                ("Fields", "ProviderIds"),
            ],
        )
        .await
    }

    /// Every film, watched or not.
    pub async fn movies(&self, user_id: &str) -> Result<Vec<LibraryItem>, ConnectorError> {
        self.items(
            user_id,
            &[("IncludeItemTypes", "Movie"), ("Fields", "ProviderIds")],
        )
        .await
    }

    /// Every series, with its count of episodes and of those not watched yet: a series
    /// in progress is not "played", so it cannot be asked for by that filter.
    pub async fn series(&self, user_id: &str) -> Result<Vec<LibraryItem>, ConnectorError> {
        self.items(
            user_id,
            &[
                ("IncludeItemTypes", "Series"),
                ("Fields", "ProviderIds,RecursiveItemCount"),
            ],
        )
        .await
    }

    /// Reads a list of items page after page.
    async fn items(
        &self,
        user_id: &str,
        filters: &[(&str, &str)],
    ) -> Result<Vec<LibraryItem>, ConnectorError> {
        let path = "/Items";
        let limit = ITEMS_PAGE_SIZE.to_string();
        let mut items = Vec::new();
        loop {
            let start = items.len().to_string();
            let response = send_read(Service::Jellyfin, path, || {
                self.request(reqwest::Method::GET, path)
                    .query(&[
                        ("userId", user_id),
                        ("Recursive", "true"),
                        ("enableUserData", "true"),
                        ("StartIndex", &start),
                        ("Limit", &limit),
                    ])
                    .query(filters)
            })
            .await?;
            let page: ItemsPage = read_json(Service::Jellyfin, response).await?;
            let received = page.items.len();
            items.extend(page.items);
            if received == 0 || items.len() >= page.total_record_count {
                return Ok(items);
            }
        }
    }

    /// Ends the session on the Jellyfin side; the token stops working.
    pub async fn logout(&self) -> Result<(), ConnectorError> {
        let path = "/Sessions/Logout";
        let response = send_write(Service::Jellyfin, path, self.request(reqwest::Method::POST, path)).await?;
        check_status(Service::Jellyfin, response).map(|_| ())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_json, header_regex, method, path},
    };

    #[tokio::test]
    async fn public_info_checks_product() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/System/Info/Public"))
            .and(header_regex(
                "authorization",
                r#"^MediaBrowser Client="Askarr", .*DeviceId="dev-1""#,
            ))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "Version": "12.4.0", "ProductName": "Jellyfin Server", "ServerName": "media"
            })))
            .mount(&server)
            .await;
        let client = JellyfinClient::new(reqwest::Client::new(), &server.uri(), "dev-1", None);
        assert_eq!(client.public_info().await.unwrap().version, "12.4.0");
    }

    #[tokio::test]
    async fn other_product_is_wrong_service() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "Version": "4.9", "ProductName": "Emby Server"
            })))
            .mount(&server)
            .await;
        let client = JellyfinClient::new(reqwest::Client::new(), &server.uri(), "d", None);
        assert_eq!(
            client.public_info().await.unwrap_err().code(),
            "jellyfin_wrong_service"
        );
    }

    #[tokio::test]
    async fn authenticate_returns_token_and_user() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/Users/AuthenticateByName"))
            .and(body_json(serde_json::json!({ "Username": "alice", "Pw": "pw" })))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({
                "AccessToken": "tok",
                "User": { "Id": "u1", "Name": "alice", "Policy": { "IsAdministrator": true } }
            })))
            .mount(&server)
            .await;
        let client = JellyfinClient::new(reqwest::Client::new(), &server.uri(), "d", None);
        let signed = client.authenticate("alice", "pw").await.unwrap();
        assert_eq!(signed.access_token, "tok");
        assert_eq!(signed.user_id, "u1");
        assert!(signed.is_administrator);
    }

    #[tokio::test]
    async fn wrong_password_is_unauthorized_and_not_retried() {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(401))
            .expect(1)
            .mount(&server)
            .await;
        let client = JellyfinClient::new(reqwest::Client::new(), &server.uri(), "d", None);
        assert_eq!(
            client.authenticate("alice", "bad").await.unwrap_err().code(),
            "jellyfin_unauthorized"
        );
    }

    #[tokio::test]
    async fn items_are_read_page_after_page() {
        let server = MockServer::start().await;
        let page = |start: &str, ids: &[&str]| {
            let items: Vec<serde_json::Value> = ids
                .iter()
                .map(|id| serde_json::json!({ "Id": id, "Type": "Movie", "ProviderIds": { "Tmdb": "603", "Imdb": null } }))
                .collect();
            Mock::given(method("GET"))
                .and(path("/Items"))
                .and(wiremock::matchers::query_param("userId", "u1"))
                .and(wiremock::matchers::query_param("Filters", "IsPlayed"))
                .and(wiremock::matchers::query_param("StartIndex", start))
                .respond_with(
                    ResponseTemplate::new(200)
                        .set_body_json(serde_json::json!({ "Items": items, "TotalRecordCount": 3 })),
                )
        };
        page("0", &["a", "b"]).expect(1).mount(&server).await;
        page("2", &["c"]).expect(1).mount(&server).await;
        let client = JellyfinClient::new(reqwest::Client::new(), &server.uri(), "d", Some("tok".into()));
        let movies = client.played_movies("u1").await.unwrap();
        assert_eq!(
            movies.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(),
            ["a", "b", "c"]
        );
        assert_eq!(movies[0].provider_id("tmdb"), Some("603"));
        assert_eq!(movies[0].provider_id("Imdb"), None);
        assert!(!movies[0].user_data.played);
    }

    #[tokio::test]
    async fn token_is_sent_once_signed_in() {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/Users/Me"))
            .and(header_regex("authorization", r#"Token="tok"$"#))
            .respond_with(ResponseTemplate::new(200).set_body_json(serde_json::json!({})))
            .mount(&server)
            .await;
        let client = JellyfinClient::new(reqwest::Client::new(), &server.uri(), "d", Some("tok".into()));
        client.check_token().await.unwrap();
    }
}

/// What became of a Jellyfin account.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountState {
    Active,
    Disabled,
    Removed,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserState {
    policy: Option<UserStatePolicy>,
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "PascalCase")]
struct UserStatePolicy {
    #[serde(default)]
    is_disabled: bool,
}
