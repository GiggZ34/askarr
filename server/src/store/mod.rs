//! Database access: connection, migrations and entities.
//!
//! The same code runs on SQLite (default), PostgreSQL and MySQL/MariaDB. Nothing outside
//! this module knows which one is in use, except `GET /server/status`, which reports the
//! kind (never the address).

pub mod entities;

use std::time::Duration;

use chrono::{NaiveDateTime, Utc};
use migration::{Migrator, MigratorTrait};
use sea_orm::{ConnectOptions, ConnectionTrait, Database, DatabaseConnection, DbErr};
use serde::Serialize;
use utoipa::ToSchema;

pub type Db = DatabaseConnection;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub enum DatabaseKind {
    Sqlite,
    Postgres,
    Mysql,
}

impl DatabaseKind {
    pub fn from_url(url: &str) -> Option<Self> {
        let scheme = url.split_once(':')?.0.to_ascii_lowercase();
        match scheme.as_str() {
            "sqlite" => Some(Self::Sqlite),
            "postgres" | "postgresql" => Some(Self::Postgres),
            "mysql" | "mariadb" => Some(Self::Mysql),
            _ => None,
        }
    }
}

/// Connects and applies pending migrations. The server refuses to start if either fails.
pub async fn connect(url: &str) -> Result<Db, DbErr> {
    let kind =
        DatabaseKind::from_url(url).ok_or_else(|| DbErr::Custom("unsupported database URL scheme".into()))?;
    // MariaDB speaks the MySQL protocol; sqlx only knows the `mysql` scheme.
    let url = match url.split_once("://") {
        Some(("mariadb", rest)) => format!("mysql://{rest}"),
        _ => url.to_owned(),
    };
    let mut options = ConnectOptions::new(url);
    options
        .connect_timeout(Duration::from_secs(10))
        .sqlx_logging(false);
    if kind == DatabaseKind::Sqlite {
        // One writer at a time; WAL lets readers proceed meanwhile.
        options.max_connections(8);
    }
    let db = Database::connect(options).await?;
    if kind == DatabaseKind::Sqlite {
        db.execute_unprepared("PRAGMA journal_mode=WAL").await?;
    }
    Migrator::up(&db, None).await?;
    Ok(db)
}

/// The last page a list accepts: far beyond any real list, and small enough for its
/// offset to stay a number every database takes.
pub const MAX_LIST_PAGE: u64 = 100_000;

/// The index of a page asked for from 1, kept within what a list accepts.
pub fn page_index(page: u64) -> u64 {
    page.clamp(1, MAX_LIST_PAGE) - 1
}

/// The page of a list held in memory, asked for from 1 and kept within what a list
/// accepts, with the number of pages of `size` items.
pub fn paginate<T>(items: Vec<T>, page: u64, size: u64) -> (Vec<T>, u64) {
    let total_pages = (items.len() as u64).div_ceil(size);
    let start = usize::try_from(page_index(page).saturating_mul(size)).unwrap_or(usize::MAX);
    let size = usize::try_from(size).unwrap_or(usize::MAX);
    (items.into_iter().skip(start).take(size).collect(), total_pages)
}

/// Current time in UTC. Every stored date is UTC.
/// A list kept as JSON text. A column that does not read is logged, then empty: a
/// record whose list was damaged still opens.
pub fn json_list<T: serde::de::DeserializeOwned>(json: &str, what: &'static str) -> Vec<T> {
    serde_json::from_str(json).unwrap_or_else(|error| {
        tracing::warn!(%error, what, "a stored list could not be read");
        Vec::new()
    })
}

/// A list to keep as JSON text.
pub fn json_text<T: serde::Serialize>(list: &[T]) -> String {
    serde_json::to_string(list).unwrap_or_else(|_| "[]".to_owned())
}

pub fn now() -> NaiveDateTime {
    Utc::now().naive_utc()
}

/// A new UUID v7 identifier as text.
pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn database_kind_from_url() {
        assert_eq!(
            DatabaseKind::from_url("sqlite:///data/askarr.db"),
            Some(DatabaseKind::Sqlite)
        );
        assert_eq!(
            DatabaseKind::from_url("postgres://u@h/db"),
            Some(DatabaseKind::Postgres)
        );
        assert_eq!(
            DatabaseKind::from_url("postgresql://u@h/db"),
            Some(DatabaseKind::Postgres)
        );
        assert_eq!(
            DatabaseKind::from_url("mysql://u@h/db"),
            Some(DatabaseKind::Mysql)
        );
        assert_eq!(
            DatabaseKind::from_url("mariadb://u@h/db"),
            Some(DatabaseKind::Mysql)
        );
        assert_eq!(DatabaseKind::from_url("redis://h"), None);
        assert_eq!(DatabaseKind::from_url("nonsense"), None);
    }
}
