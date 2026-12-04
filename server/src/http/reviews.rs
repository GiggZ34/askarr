//! The search in reviews, an option of the server (docs/conception/05-api.md).

use axum::{Json, extract::State, http::StatusCode};
use serde::Serialize;
use utoipa::ToSchema;

use super::extract::CurrentDevice;
use crate::{
    app::AppState,
    error::{ApiError, ApiResult, ErrorBody},
    reviews_index::IndexError,
};

#[derive(Debug, Serialize, ToSchema)]
pub struct ReindexReport {
    /// Reviews that can be found now.
    pub indexed: usize,
}

impl From<IndexError> for ApiError {
    fn from(err: IndexError) -> Self {
        match err {
            IndexError::Embed(error) => {
                ApiError::new(StatusCode::BAD_GATEWAY, error.code(), error.to_string())
            }
            IndexError::Store(message) => {
                tracing::error!(error = message, "the review index failed");
                ApiError::internal()
            }
        }
    }
}

#[utoipa::path(
    post, path = "/api/v1/rag/reindex", tag = "settings",
    description = "Computes the vector of every review again. Waits for the end.",
    responses(
        (status = 200, body = ReindexReport),
        (status = 422, body = ErrorBody, description = "`option_disabled`: the search in reviews is not enabled on this server"),
        (status = 502, body = ErrorBody, description = "`rag_unauthorized`, `rag_unreachable`, `rag_invalid_response`"),
    )
)]
pub async fn reindex(
    State(state): State<AppState>,
    _device: CurrentDevice,
) -> ApiResult<Json<ReindexReport>> {
    let Some(index) = &state.reviews else {
        return Err(ApiError::new(
            StatusCode::UNPROCESSABLE_ENTITY,
            "option_disabled",
            "The search in reviews is not enabled on this server.",
        ));
    };
    let indexed = index.reindex().await?;
    Ok(Json(ReindexReport { indexed }))
}
