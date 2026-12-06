//! Embeddings: turns texts into vectors with Voyage AI or Mistral, for the optional
//! search in reviews (docs/conception/06-connecteurs.md, section 7).
//!
//! The text of the reviews and of the searches leaves the server through here, and
//! nowhere else.

use std::time::Duration;

use reqwest::StatusCode;
use serde::Deserialize;
use serde_json::json;
use thiserror::Error;

use super::{MAX_ANSWER_BYTES, decode_json, send_logged};
use crate::config::RagProvider;

const TIMEOUT: Duration = Duration::from_secs(30);
/// Texts sent in one call.
const BATCH: usize = 32;
const VOYAGE_URL: &str = "https://api.voyageai.com";
const MISTRAL_URL: &str = "https://api.mistral.ai";
const PATH: &str = "/v1/embeddings";

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum EmbedError {
    #[error("the embeddings provider refused the key")]
    Unauthorized,
    #[error("the embeddings provider cannot be reached: {0}")]
    Unreachable(String),
    #[error("the embeddings provider answered something unexpected: {0}")]
    Invalid(String),
}

impl EmbedError {
    /// Code shown by the app next to the option.
    pub fn code(&self) -> &'static str {
        match self {
            EmbedError::Unauthorized => "rag_unauthorized",
            EmbedError::Unreachable(_) => "rag_unreachable",
            EmbedError::Invalid(_) => "rag_invalid_response",
        }
    }
}

/// What a text is: Voyage computes a stored text and a question differently.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Purpose {
    Document,
    Query,
}

#[derive(Deserialize)]
struct Answer {
    data: Vec<Item>,
}

#[derive(Deserialize)]
struct Item {
    embedding: Vec<f32>,
    index: usize,
}

#[derive(Clone)]
pub struct Embedder {
    http: reqwest::Client,
    provider: RagProvider,
    model: String,
    api_key: String,
    base_url: String,
}

impl Embedder {
    pub fn new(
        http: reqwest::Client,
        provider: RagProvider,
        model: String,
        api_key: String,
        base_url: Option<String>,
    ) -> Self {
        let base_url = base_url.unwrap_or_else(|| {
            match provider {
                RagProvider::Voyage => VOYAGE_URL,
                RagProvider::Mistral => MISTRAL_URL,
            }
            .to_owned()
        });
        Self {
            http,
            provider,
            model,
            api_key,
            base_url,
        }
    }

    pub fn provider(&self) -> RagProvider {
        self.provider
    }

    pub fn model(&self) -> &str {
        &self.model
    }

    /// One vector per text, in the order of the texts.
    pub async fn embed(&self, texts: &[String], purpose: Purpose) -> Result<Vec<Vec<f32>>, EmbedError> {
        let mut vectors = Vec::with_capacity(texts.len());
        for batch in texts.chunks(BATCH) {
            vectors.extend(self.embed_batch(batch, purpose).await?);
        }
        Ok(vectors)
    }

    async fn embed_batch(&self, texts: &[String], purpose: Purpose) -> Result<Vec<Vec<f32>>, EmbedError> {
        let mut body = json!({ "model": self.model, "input": texts });
        if self.provider == RagProvider::Voyage {
            body["input_type"] = json!(match purpose {
                Purpose::Document => "document",
                Purpose::Query => "query",
            });
        }
        let request = self
            .http
            .post(format!("{}{PATH}", self.base_url))
            .bearer_auth(&self.api_key)
            .json(&body);
        let response = send_logged("rag", PATH, request, TIMEOUT)
            .await
            // The address may carry nothing secret, but the error text is kept short.
            .map_err(|error| EmbedError::Unreachable(error.without_url().to_string()))?;
        // Not `check_status`: a busy provider (429) is unreachable for now, and the
        // codes are the option's own.
        match response.status() {
            status if status.is_success() => {}
            StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN => return Err(EmbedError::Unauthorized),
            status if status == StatusCode::TOO_MANY_REQUESTS || status.is_server_error() => {
                return Err(EmbedError::Unreachable(format!("HTTP {}", status.as_u16())));
            }
            status => return Err(EmbedError::Invalid(format!("HTTP {}", status.as_u16()))),
        }
        let mut answer: Answer = decode_json(response, MAX_ANSWER_BYTES)
            .await
            .map_err(EmbedError::Invalid)?;
        if answer.data.len() != texts.len() {
            return Err(EmbedError::Invalid(format!(
                "{} vectors for {} texts",
                answer.data.len(),
                texts.len()
            )));
        }
        answer.data.sort_by_key(|item| item.index);
        if answer.data.iter().any(|item| item.embedding.is_empty()) {
            return Err(EmbedError::Invalid("an empty vector".into()));
        }
        Ok(answer.data.into_iter().map(|item| item.embedding).collect())
    }
}
