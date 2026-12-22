//! Database migrations for Askarr.
//!
//! Every migration must run unchanged on SQLite, PostgreSQL and MySQL/MariaDB: only
//! portable column types are used (see docs/conception/04-donnees.md, "Règles pour rester
//! portable"). Indexed text columns always have a bounded length because MySQL cannot
//! index unbounded text.

pub use sea_orm_migration::prelude::*;

mod m20261203_000001_access_and_settings;
mod m20261203_000002_titles_and_additions;
mod m20261203_000003_conversations_and_proposals;
mod m20261203_000004_fiches;
mod m20261203_000005_whole_ratings;
mod m20261204_000006_review_embeddings;
mod m20261204_000007_profiles;
mod m20261205_000008_review_interviews;
mod m20261206_000009_owners_own_profiles;
mod m20261206_000010_shared_conversations;
mod m20261206_000011_profile_preferences;
mod m20261208_000012_profile_streaming;
mod m20261208_000013_watchlist;
mod m20261209_000014_upcoming_titles;
mod m20261209_000015_invitation_answers;
mod m20261210_000016_letterboxd;
mod m20261218_000017_invitation_codes;
mod m20261222_000018_proposed_episodes;

pub use m20261204_000007_profiles::OWNER_PROFILE_ID;

pub struct Migrator;

#[async_trait::async_trait]
impl MigratorTrait for Migrator {
    fn migrations() -> Vec<Box<dyn MigrationTrait>> {
        vec![
            Box::new(m20261203_000001_access_and_settings::Migration),
            Box::new(m20261203_000002_titles_and_additions::Migration),
            Box::new(m20261203_000003_conversations_and_proposals::Migration),
            Box::new(m20261203_000004_fiches::Migration),
            Box::new(m20261203_000005_whole_ratings::Migration),
            Box::new(m20261204_000006_review_embeddings::Migration),
            Box::new(m20261204_000007_profiles::Migration),
            Box::new(m20261205_000008_review_interviews::Migration),
            Box::new(m20261206_000009_owners_own_profiles::Migration),
            Box::new(m20261206_000010_shared_conversations::Migration),
            Box::new(m20261206_000011_profile_preferences::Migration),
            Box::new(m20261208_000012_profile_streaming::Migration),
            Box::new(m20261208_000013_watchlist::Migration),
            Box::new(m20261209_000014_upcoming_titles::Migration),
            Box::new(m20261209_000015_invitation_answers::Migration),
            Box::new(m20261210_000016_letterboxd::Migration),
            Box::new(m20261218_000017_invitation_codes::Migration),
            Box::new(m20261222_000018_proposed_episodes::Migration),
        ]
    }
}
