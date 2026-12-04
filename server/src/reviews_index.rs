//! Search in the reviews by their meaning, when the option is enabled on the server
//! (docs/conception/04-donnees.md, "Recherche dans les avis").
//!
//! The vectors are kept in the database, so that they survive a restart, and loaded in
//! memory for the comparison. A review is computed again when its text changes; all of
//! them are when the provider or the model changes.

use std::{
    collections::HashMap,
    sync::{
        Mutex, PoisonError, RwLock,
        atomic::{AtomicUsize, Ordering},
    },
    time::Duration,
};

use sea_orm::{ActiveValue::Set, ColumnTrait, EntityTrait, QueryFilter};
use sha2::{Digest, Sha256};
use thiserror::Error;
use tokio::sync::Notify;

use crate::{
    connectors::embeddings::{EmbedError, Embedder, Purpose},
    fiches::{Fiche, Fiches},
    store::{self, Db, entities::review_embedding},
};

/// After a failure, the index is brought up to date again this long later.
const RETRY: Duration = Duration::from_secs(10 * 60);

#[derive(Debug, Error)]
pub enum IndexError {
    #[error(transparent)]
    Embed(#[from] EmbedError),
    #[error("database: {0}")]
    Store(String),
}

impl IndexError {
    /// Code shown by the app next to the option.
    pub fn code(&self) -> &'static str {
        match self {
            IndexError::Embed(error) => error.code(),
            IndexError::Store(_) => "internal_error",
        }
    }
}

fn stored(error: impl std::fmt::Display) -> IndexError {
    IndexError::Store(error.to_string())
}

/// A review close to a search, with how close: 1 is the same meaning.
#[derive(Debug, Clone)]
pub struct Match {
    pub fiche: Fiche,
    pub similarity: f32,
}

struct Entry {
    fiche_id: String,
    /// Of length 1, so that comparing two of them is one sum of products.
    vector: Vec<f32>,
}

pub struct ReviewsIndex {
    db: Db,
    fiches: Fiches,
    embedder: Embedder,
    entries: RwLock<Vec<Entry>>,
    /// Reviews there were at the last update, indexed or not.
    known: AtomicUsize,
    /// Why the last update failed. While it lasts, the tool is not offered to the model.
    error: Mutex<Option<&'static str>>,
    wake: Notify,
    /// One update at a time.
    busy: tokio::sync::Mutex<()>,
}

impl ReviewsIndex {
    pub fn new(db: Db, fiches: Fiches, embedder: Embedder) -> Self {
        Self {
            db,
            fiches,
            embedder,
            entries: RwLock::new(Vec::new()),
            known: AtomicUsize::new(0),
            error: Mutex::new(None),
            wake: Notify::new(),
            busy: tokio::sync::Mutex::new(()),
        }
    }

    /// Reviews that can be found.
    pub fn indexed(&self) -> usize {
        self.entries.read().unwrap_or_else(PoisonError::into_inner).len()
    }

    /// Reviews seen at the last update that cannot be found yet.
    pub fn pending(&self) -> usize {
        self.known.load(Ordering::Relaxed).saturating_sub(self.indexed())
    }

    /// Code of what keeps the index from being up to date, if anything does.
    pub fn error(&self) -> Option<&'static str> {
        *self.error.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Asks for an update soon: a review was written, changed or removed.
    pub fn request(&self) {
        self.wake.notify_one();
    }

    /// Keeps the index up to date for as long as the server runs: at start-up, then
    /// each time an update is asked for, and again later after a failure.
    pub async fn run(&self) {
        loop {
            let failed = match self.sync().await {
                Ok(indexed) => {
                    tracing::debug!(indexed, "review index up to date");
                    false
                }
                Err(error) => {
                    tracing::warn!(%error, "the review index could not be brought up to date");
                    true
                }
            };
            if failed {
                let _ = tokio::time::timeout(RETRY, self.wake.notified()).await;
            } else {
                self.wake.notified().await;
            }
        }
    }

    /// Computes every vector again.
    pub async fn reindex(&self) -> Result<usize, IndexError> {
        review_embedding::Entity::delete_many()
            .exec(&self.db)
            .await
            .map_err(stored)?;
        self.sync().await
    }

    /// Brings the stored vectors in line with the reviews, then loads them. Returns how
    /// many reviews are indexed.
    pub async fn sync(&self) -> Result<usize, IndexError> {
        let _one_at_a_time = self.busy.lock().await;
        let result = self.sync_once().await;
        *self.error.lock().unwrap_or_else(PoisonError::into_inner) =
            result.as_ref().err().map(IndexError::code);
        result
    }

    async fn sync_once(&self) -> Result<usize, IndexError> {
        let provider = self.embedder.provider().as_str();
        let model = self.embedder.model();
        let fiches = self.fiches.of_everyone().await.map_err(stored)?;
        let wanted: HashMap<String, (String, String)> = fiches
            .iter()
            .filter_map(|fiche| {
                let text = indexed_text(fiche)?;
                let hash = hex::encode(Sha256::digest(text.as_bytes()));
                Some((fiche.id.clone(), (text, hash)))
            })
            .collect();
        self.known.store(wanted.len(), Ordering::Relaxed);

        let rows = review_embedding::Entity::find()
            .all(&self.db)
            .await
            .map_err(stored)?;
        let mut current: HashMap<String, Vec<f32>> = HashMap::new();
        let mut outdated: Vec<String> = Vec::new();
        for row in rows {
            let up_to_date = row.provider == provider
                && row.model == model
                && wanted
                    .get(&row.fiche_id)
                    .is_some_and(|(_, hash)| *hash == row.content_hash);
            match decode(&row.vector) {
                Some(vector) if up_to_date => {
                    current.insert(row.fiche_id, vector);
                }
                _ => outdated.push(row.fiche_id),
            }
        }
        if !outdated.is_empty() {
            review_embedding::Entity::delete_many()
                .filter(review_embedding::Column::FicheId.is_in(outdated))
                .exec(&self.db)
                .await
                .map_err(stored)?;
        }

        let missing: Vec<(&String, &(String, String))> = wanted
            .iter()
            .filter(|(id, _)| !current.contains_key(*id))
            .collect();
        // What is already computed is usable even if the provider fails now.
        self.load(&current);
        if !missing.is_empty() {
            let texts: Vec<String> = missing.iter().map(|(_, (text, _))| text.clone()).collect();
            let vectors = self.embedder.embed(&texts, Purpose::Document).await?;
            for ((id, (_, hash)), vector) in missing.into_iter().zip(vectors) {
                let row = review_embedding::ActiveModel {
                    fiche_id: Set(id.clone()),
                    provider: Set(provider.to_owned()),
                    model: Set(model.to_owned()),
                    dimensions: Set(i32::try_from(vector.len()).unwrap_or(i32::MAX)),
                    vector: Set(encode(&vector)),
                    content_hash: Set(hash.clone()),
                    created_at: Set(store::now()),
                };
                review_embedding::Entity::insert(row)
                    .exec(&self.db)
                    .await
                    .map_err(stored)?;
                current.insert(id.clone(), vector);
            }
            self.load(&current);
        }
        Ok(current.len())
    }

    fn load(&self, vectors: &HashMap<String, Vec<f32>>) {
        let entries = vectors
            .iter()
            .filter_map(|(id, vector)| {
                Some(Entry {
                    fiche_id: id.clone(),
                    vector: unit(vector)?,
                })
            })
            .collect();
        *self.entries.write().unwrap_or_else(PoisonError::into_inner) = entries;
    }

    /// The reviews of a profile closest in meaning to the text, the closest first.
    pub async fn search(
        &self,
        profile_id: &str,
        query: &str,
        limit: usize,
    ) -> Result<Vec<Match>, IndexError> {
        let vectors = self.embedder.embed(&[query.to_owned()], Purpose::Query).await?;
        let Some(asked) = vectors.first().and_then(|vector| unit(vector)) else {
            return Ok(Vec::new());
        };
        let mut scored: Vec<(String, f32)> = self
            .entries
            .read()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|entry| entry.vector.len() == asked.len())
            .map(|entry| (entry.fiche_id.clone(), dot(&entry.vector, &asked)))
            .collect();
        scored.sort_by(|a, b| b.1.total_cmp(&a.1));
        let mut matches = Vec::with_capacity(limit);
        for (fiche_id, similarity) in scored {
            if matches.len() >= limit {
                break;
            }
            // Of another profile, or removed since the last update: left out.
            if let Ok(fiche) = self.fiches.get(profile_id, &fiche_id).await {
                matches.push(Match { fiche, similarity });
            }
        }
        Ok(matches)
    }
}

/// What is computed for a record: its title, year, genres, rating and review. A record
/// without a review is not indexed.
fn indexed_text(fiche: &Fiche) -> Option<String> {
    let review = fiche
        .review
        .as_deref()
        .map(str::trim)
        .filter(|review| !review.is_empty())?;
    let mut text = fiche.title.title.clone();
    if let Some(year) = fiche.title.year {
        text.push_str(&format!(" ({year})"));
    }
    if !fiche.title.genres.is_empty() {
        text.push_str(&format!("\nGenres: {}", fiche.title.genres.join(", ")));
    }
    if let Some(rating) = fiche.rating {
        text.push_str(&format!("\nRating: {rating}/10"));
    }
    text.push('\n');
    text.push_str(review);
    Some(text)
}

fn encode(vector: &[f32]) -> Vec<u8> {
    vector.iter().flat_map(|value| value.to_le_bytes()).collect()
}

fn decode(bytes: &[u8]) -> Option<Vec<f32>> {
    if bytes.is_empty() || !bytes.len().is_multiple_of(4) {
        return None;
    }
    let (chunks, _) = bytes.as_chunks::<4>();
    Some(chunks.iter().map(|chunk| f32::from_le_bytes(*chunk)).collect())
}

/// The same direction, with length 1. None for a vector without a direction.
fn unit(vector: &[f32]) -> Option<Vec<f32>> {
    let length = vector.iter().map(|value| value * value).sum::<f32>().sqrt();
    (length.is_finite() && length > 0.0).then(|| vector.iter().map(|value| value / length).collect())
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_vector_survives_its_storage() {
        let vector = vec![0.25_f32, -1.5, 3.0e-7, 0.0];
        assert_eq!(decode(&encode(&vector)), Some(vector));
        // Cut short, or empty: not a vector.
        assert_eq!(decode(&[1, 2, 3]), None);
        assert_eq!(decode(&[]), None);
    }

    #[test]
    fn closeness_does_not_depend_on_length() {
        let a = unit(&[3.0, 4.0]).expect("direction");
        let b = unit(&[30.0, 40.0]).expect("direction");
        let across = unit(&[-4.0, 3.0]).expect("direction");
        assert!((dot(&a, &b) - 1.0).abs() < 1e-6);
        assert!(dot(&a, &across).abs() < 1e-6);
        assert_eq!(unit(&[0.0, 0.0]), None);
    }
}
