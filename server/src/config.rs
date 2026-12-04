//! Server configuration read from the environment.
//!
//! Only start-up settings and installation options live here (see
//! docs/conception/08-exploitation.md, section 4). Everyday settings live in the database
//! and are edited from the app.

use std::{net::SocketAddr, path::PathBuf};

use thiserror::Error;

pub const DEFAULT_PORT: u16 = 5056;

#[derive(Debug, Error)]
pub enum ConfigError {
    #[error("{name} is invalid: {reason}")]
    Invalid { name: &'static str, reason: String },
    #[error("ASKARR_RAG_ENABLED is true but {0} is not set")]
    RagIncomplete(&'static str),
}

/// Embedding providers available for the optional review search (RAG).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RagProvider {
    Voyage,
    Mistral,
}

impl RagProvider {
    pub fn as_str(self) -> &'static str {
        match self {
            RagProvider::Voyage => "voyage",
            RagProvider::Mistral => "mistral",
        }
    }

    pub fn default_model(self) -> &'static str {
        match self {
            RagProvider::Voyage => "voyage-4",
            RagProvider::Mistral => "mistral-embed",
        }
    }
}

/// Review search option, defined on the server only.
#[derive(Clone)]
pub enum RagConfig {
    Disabled,
    Enabled {
        provider: RagProvider,
        model: String,
        api_key: String,
        /// Another address for the provider's API: the tests, or a gateway.
        base_url: Option<String>,
    },
}

impl std::fmt::Debug for RagConfig {
    // Never print the API key.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RagConfig::Disabled => f.write_str("Disabled"),
            RagConfig::Enabled { provider, model, .. } => f
                .debug_struct("Enabled")
                .field("provider", provider)
                .field("model", model)
                .finish_non_exhaustive(),
        }
    }
}

#[derive(Clone)]
pub struct Config {
    pub port: u16,
    pub data_dir: PathBuf,
    pub database_url: String,
    pub public_url: Option<String>,
    /// Base64-encoded master key, when not stored in `<data_dir>/secret.key`.
    pub secret_key: Option<String>,
    pub log_level: String,
    pub trust_proxy: bool,
    pub rag: RagConfig,
    /// Name or path of the Claude Code program.
    pub claude_bin: String,
    /// Name or path of the Codex program.
    pub codex_bin: String,
    /// OpenRouter's API. Changed only to try Askarr against a stand-in.
    pub openrouter_base_url: String,
    /// Development mode: fake services and a fixed pairing code.
    pub dev: bool,
}

impl std::fmt::Debug for Config {
    // The database URL may hold a password and the secret key is secret.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Config")
            .field("port", &self.port)
            .field("data_dir", &self.data_dir)
            .field(
                "database",
                &crate::store::DatabaseKind::from_url(&self.database_url),
            )
            .field("public_url", &self.public_url)
            .field("secret_key", &self.secret_key.as_ref().map(|_| "<set>"))
            .field("log_level", &self.log_level)
            .field("trust_proxy", &self.trust_proxy)
            .field("rag", &self.rag)
            .field("claude_bin", &self.claude_bin)
            .field("codex_bin", &self.codex_bin)
            .field("openrouter_base_url", &self.openrouter_base_url)
            .field("dev", &self.dev)
            .finish()
    }
}

impl Config {
    /// Reads the configuration from the process environment.
    pub fn from_env() -> Result<Self, ConfigError> {
        Self::from_lookup(|name| std::env::var(name).ok())
    }

    /// Reads the configuration through `lookup`, so tests do not touch the real
    /// environment.
    pub fn from_lookup(lookup: impl Fn(&str) -> Option<String>) -> Result<Self, ConfigError> {
        let get = |name: &str| lookup(name).filter(|v| !v.trim().is_empty());

        let port = match get("ASKARR_PORT") {
            Some(v) => v.trim().parse().map_err(|_| ConfigError::Invalid {
                name: "ASKARR_PORT",
                reason: format!("expected a port number, got {v:?}"),
            })?,
            None => DEFAULT_PORT,
        };
        let data_dir = PathBuf::from(get("ASKARR_DATA_DIR").unwrap_or_else(|| "/data".into()));
        let database_url = get("ASKARR_DATABASE_URL")
            .unwrap_or_else(|| format!("sqlite://{}?mode=rwc", data_dir.join("askarr.db").display()));
        if crate::store::DatabaseKind::from_url(&database_url).is_none() {
            return Err(ConfigError::Invalid {
                name: "ASKARR_DATABASE_URL",
                reason: "expected a sqlite://, postgres:// or mysql:// URL".into(),
            });
        }
        let public_url = get("ASKARR_PUBLIC_URL").map(|u| u.trim_end_matches('/').to_owned());
        if let Some(url) = &public_url {
            parse_http_url(url).map_err(|reason| ConfigError::Invalid {
                name: "ASKARR_PUBLIC_URL",
                reason,
            })?;
        }

        let openrouter_base_url = get("ASKARR_OPENROUTER_BASE_URL")
            .map(|url| url.trim_end_matches('/').to_owned())
            .unwrap_or_else(|| crate::agent::openrouter::DEFAULT_BASE_URL.to_owned());
        parse_http_url(&openrouter_base_url).map_err(|reason| ConfigError::Invalid {
            name: "ASKARR_OPENROUTER_BASE_URL",
            reason,
        })?;

        Ok(Config {
            port,
            data_dir,
            database_url,
            public_url,
            secret_key: get("ASKARR_SECRET_KEY"),
            claude_bin: get("ASKARR_CLAUDE_BIN").unwrap_or_else(|| "claude".into()),
            codex_bin: get("ASKARR_CODEX_BIN").unwrap_or_else(|| "codex".into()),
            openrouter_base_url,
            log_level: get("ASKARR_LOG_LEVEL").unwrap_or_else(|| "info".into()),
            trust_proxy: parse_bool("ASKARR_TRUST_PROXY", get("ASKARR_TRUST_PROXY"))?,
            rag: rag_from(&get)?,
            dev: false,
        })
    }

    pub fn listen_addr(&self) -> SocketAddr {
        SocketAddr::from(([0, 0, 0, 0], self.port))
    }
}

fn rag_from(get: &impl Fn(&str) -> Option<String>) -> Result<RagConfig, ConfigError> {
    if !parse_bool("ASKARR_RAG_ENABLED", get("ASKARR_RAG_ENABLED"))? {
        return Ok(RagConfig::Disabled);
    }
    let provider = match get("ASKARR_RAG_PROVIDER").as_deref().map(str::trim) {
        Some("voyage") => RagProvider::Voyage,
        Some("mistral") => RagProvider::Mistral,
        Some(other) => {
            return Err(ConfigError::Invalid {
                name: "ASKARR_RAG_PROVIDER",
                reason: format!("expected voyage or mistral, got {other:?}"),
            });
        }
        None => return Err(ConfigError::RagIncomplete("ASKARR_RAG_PROVIDER")),
    };
    let api_key = get("ASKARR_RAG_API_KEY").ok_or(ConfigError::RagIncomplete("ASKARR_RAG_API_KEY"))?;
    let model = get("ASKARR_RAG_MODEL").unwrap_or_else(|| provider.default_model().to_owned());
    Ok(RagConfig::Enabled {
        provider,
        model,
        api_key,
        base_url: get("ASKARR_RAG_BASE_URL").map(|url| url.trim_end_matches('/').to_owned()),
    })
}

fn parse_bool(name: &'static str, value: Option<String>) -> Result<bool, ConfigError> {
    match value.as_deref().map(|v| v.trim().to_ascii_lowercase()) {
        None => Ok(false),
        Some(v) if matches!(v.as_str(), "true" | "1" | "yes") => Ok(true),
        Some(v) if matches!(v.as_str(), "false" | "0" | "no") => Ok(false),
        Some(v) => Err(ConfigError::Invalid {
            name,
            reason: format!("expected true or false, got {v:?}"),
        }),
    }
}

/// Accepts `http://` and `https://` URLs with a host, and nothing else.
pub fn parse_http_url(raw: &str) -> Result<url::Url, String> {
    let url = url::Url::parse(raw.trim()).map_err(|e| e.to_string())?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err("only http:// and https:// URLs are accepted".into());
    }
    if url.host_str().is_none_or(str::is_empty) {
        return Err("the URL has no host".into());
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err("credentials in the URL are not accepted".into());
    }
    if url.query().is_some() || url.fragment().is_some() {
        return Err("the URL must not have a query or a fragment".into());
    }
    Ok(url)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn config(vars: &[(&str, &str)]) -> Result<Config, ConfigError> {
        let map: HashMap<String, String> = vars
            .iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect();
        Config::from_lookup(|name| map.get(name).cloned())
    }

    #[test]
    fn defaults_use_sqlite_in_data_dir() {
        let c = config(&[]).unwrap();
        assert_eq!(c.port, 5056);
        assert_eq!(c.database_url, "sqlite:///data/askarr.db?mode=rwc");
        assert!(matches!(c.rag, RagConfig::Disabled));
        assert!(!c.trust_proxy);
    }

    #[test]
    fn rag_enabled_without_key_refuses_to_start() {
        let err = config(&[("ASKARR_RAG_ENABLED", "true"), ("ASKARR_RAG_PROVIDER", "voyage")]).unwrap_err();
        assert!(matches!(err, ConfigError::RagIncomplete("ASKARR_RAG_API_KEY")));
        let err = config(&[("ASKARR_RAG_ENABLED", "true")]).unwrap_err();
        assert!(matches!(err, ConfigError::RagIncomplete("ASKARR_RAG_PROVIDER")));
    }

    #[test]
    fn rag_enabled_with_provider_and_key() {
        let c = config(&[
            ("ASKARR_RAG_ENABLED", "true"),
            ("ASKARR_RAG_PROVIDER", "mistral"),
            ("ASKARR_RAG_API_KEY", "k"),
        ])
        .unwrap();
        match &c.rag {
            RagConfig::Enabled { provider, model, .. } => {
                let provider = *provider;
                assert_eq!(provider, RagProvider::Mistral);
                assert_eq!(model, "mistral-embed");
            }
            RagConfig::Disabled => panic!("RAG should be enabled"),
        }
        assert!(!format!("{c:?}").contains("\"k\""));
    }

    #[test]
    fn rejects_unknown_database_scheme_and_bad_values() {
        assert!(config(&[("ASKARR_DATABASE_URL", "redis://x")]).is_err());
        assert!(config(&[("ASKARR_PORT", "abc")]).is_err());
        assert!(config(&[("ASKARR_TRUST_PROXY", "maybe")]).is_err());
        assert!(config(&[("ASKARR_PUBLIC_URL", "ftp://media")]).is_err());
    }

    #[test]
    fn debug_output_hides_database_password() {
        let c = config(&[("ASKARR_DATABASE_URL", "postgres://u:hunter2@db/askarr")]).unwrap();
        assert!(!format!("{c:?}").contains("hunter2"));
    }

    #[test]
    fn http_url_validation() {
        assert!(parse_http_url("http://media:7878").is_ok());
        assert!(parse_http_url("https://media.example/radarr").is_ok());
        assert!(parse_http_url("file:///etc/passwd").is_err());
        assert!(parse_http_url("http://user:pw@media").is_err());
        assert!(parse_http_url("http://media/?apikey=x").is_err());
        assert!(parse_http_url("not a url").is_err());
    }
}
