//! Askarr server.
//!
//! Design documents: docs/conception/ (French). Module map: 02-architecture.md, section 3.

pub mod additions;
pub mod agent;
pub mod app;
pub mod auth;
pub mod catalog;
pub mod config;
pub mod connections;
pub mod connectors;
pub mod devfakes;
pub mod error;
pub mod fiches;
pub mod http;
pub mod jellyfin_import;
pub mod letterboxd;
pub mod library;
pub mod preferences;
pub mod profiles;
pub mod proposals;
pub mod reviews_index;
pub mod secrets;
pub mod server_key;
pub mod settings;
pub mod sharing;
pub mod sources;
pub mod store;
pub mod streaming;
pub mod taste;
pub mod text;
pub mod tools;
pub mod vod;
pub mod watchlist;
