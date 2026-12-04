//! The import of the watch history, on demand (docs/conception/05-api.md, section 7).

use axum::{Json, extract::State};

use super::extract::CurrentProfile;
use crate::{
    app::AppState,
    error::{ApiError, ApiResult, ErrorBody},
    jellyfin_import::{ImportError, ImportReport},
};

impl From<ImportError> for ApiError {
    fn from(err: ImportError) -> Self {
        match err {
            ImportError::NotConnected => ApiError::setting_missing("Jellyfin connection"),
            ImportError::Connector(e) => e.into(),
            ImportError::Settings(e) => e.into(),
            ImportError::Db(e) => e.into(),
        }
    }
}

#[utoipa::path(
    post, path = "/api/v1/jellyfin/sync", tag = "fiches",
    description = "Imports the watch history of the profile from its Jellyfin account now: what was watched there becomes records without a rating. Ratings and reviews are never touched. Waits for the import to end.",
    responses(
        (status = 200, body = ImportReport),
        (status = 422, body = ErrorBody, description = "`setting_missing`: Jellyfin is not connected"),
        (status = 502, body = ErrorBody, description = "`jellyfin_unauthorized` (connect again), `jellyfin_unreachable`, …"),
    )
)]
pub async fn sync(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
) -> ApiResult<Json<ImportReport>> {
    let report = state.jellyfin_import.run(&profile.id).await?;
    // The status of the server shows when the last import ran.
    state.invalidate_status().await;
    Ok(Json(report))
}
