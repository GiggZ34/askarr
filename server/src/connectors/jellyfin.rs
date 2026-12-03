//! Jellyfin client: address check, sign-in, token check and sign-out
//! (docs/conception/06-connecteurs.md, section 6). The library import comes with step 4.

use serde::{Deserialize, Serialize};

use super::{ConnectorError, Service, check_status, join, read_json, send_read, send_write};

#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "PascalCase")]
pub struct PublicInfo {
    pub version: String,
    #[serde(default)]
    pub product_name: String,
    #[serde(default)]
    pub server_name: String,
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
