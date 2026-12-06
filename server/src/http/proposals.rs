//! Proposals of the agent: reading one, confirming it, setting it aside
//! (docs/conception/05-api.md, section 6).
//!
//! `confirm` is, with the addition by hand, the only place that adds a title. Both are
//! taps of the user.

use axum::{
    Json,
    extract::{Path, Query, State, rejection::QueryRejection},
    http::StatusCode,
};
use serde::{Deserialize, Serialize};
use utoipa::ToSchema;

use super::{
    UserAction,
    extract::{CurrentDevice, CurrentProfile},
    to_the_end,
};
use crate::{
    app::AppState,
    connectors::tmdb::MediaType,
    error::{ApiError, ApiResult, ErrorBody},
    library::{self, AddError, AddRequest, TitleRef},
    proposals::{self, Proposal},
    sources::SourceQuery,
    store,
};

#[derive(Debug, Deserialize)]
pub struct ConfirmParams {
    force: Option<bool>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConfirmedAddition {
    /// `radarr` or `sonarr`.
    pub service: String,
    /// Identifier of the film or series there.
    pub service_id: i32,
}

#[derive(Debug, Serialize, ToSchema)]
pub struct Confirmation {
    pub proposal: Proposal,
    pub addition: ConfirmedAddition,
}

fn unknown() -> ApiError {
    ApiError::not_found("Proposal")
}

fn conflict(code: &str, message: &str) -> ApiError {
    ApiError::new(StatusCode::CONFLICT, code, message)
}

#[utoipa::path(
    get, path = "/api/v1/proposals/{id}", tag = "conversations",
    description = "A proposal with the present state of its title.",
    params(("id" = String, Path)),
    responses((status = 200, body = Proposal), (status = 404, body = ErrorBody))
)]
pub async fn get_proposal(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Path(id): Path<String>,
) -> ApiResult<Json<Proposal>> {
    Ok(Json(
        state
            .proposals
            .find(&profile.id, &id)
            .await?
            .ok_or_else(unknown)?,
    ))
}

#[utoipa::path(
    post, path = "/api/v1/proposals/{id}/confirm", tag = "conversations",
    description = "Adds the title of a proposal: a film to Radarr, the first season of a series to Sonarr. Called on a tap of the user, never by the agent. No body: the proposal fixes the title.",
    params(
        ("id" = String, Path),
        ("force" = Option<bool>, Query, description = "Adds the title even when the indexers have nothing for it"),
    ),
    responses(
        (status = 200, body = Confirmation),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "`proposal_expired`, `proposal_not_open` or `already_in_library`"),
        (status = 422, body = ErrorBody, description = "`not_enough_disk_space`, `setting_missing`, `no_source` (the indexers have nothing; `force=true` adds anyway), `no_identified_source` (a film with a namesake, and no release says which film it is; `force=true` lets Radarr choose)"),
        (status = 502, body = ErrorBody, description = "`radarr_unreachable`, `sonarr_unauthorized`, …"),
    )
)]
pub async fn confirm_proposal(
    State(state): State<AppState>,
    CurrentDevice(device): CurrentDevice,
    CurrentProfile(profile): CurrentProfile,
    Path(id): Path<String>,
    params: Result<Query<ConfirmParams>, QueryRejection>,
) -> ApiResult<Json<Confirmation>> {
    let force = params
        .map_err(|rejection| ApiError::validation("query", rejection.body_text()))?
        .0
        .force
        .unwrap_or(false);
    to_the_end(confirmed(state, device.id, profile.id, id, force)).await
}

async fn confirmed(
    state: AppState,
    device_id: String,
    profile_id: String,
    id: String,
    force: bool,
) -> ApiResult<Json<Confirmation>> {
    let (row, title) = state
        .proposals
        .stored(&profile_id, &id)
        .await?
        .ok_or_else(unknown)?;
    // Before the proposal is taken: a refusal leaves it open, to be forced or left.
    if let Some(media_type) = MediaType::parse(&title.media_type) {
        let query = SourceQuery {
            media_type,
            tmdb_id: title.tmdb_id,
            titles: std::iter::once(title.title.clone())
                .chain(title.original_title.clone())
                .collect(),
            year: title.year,
            release_date: None,
        };
        super::titles::check_sources(&state, &query, force).await?;
    }
    // Only one request takes the proposal: two confirmations sent together add once.
    if !state.proposals.claim(&id).await? {
        let open = row.status == proposals::PROPOSED || row.status == proposals::FAILED;
        return Err(if open && row.expires_at <= store::now() {
            conflict("proposal_expired", "This proposal is too old to be confirmed.")
        } else {
            conflict("proposal_not_open", "This proposal was already handled.")
        });
    }
    let Some(media_type) = MediaType::parse(&title.media_type) else {
        state.proposals.settle(&id, proposals::PROPOSED).await?;
        return Err(ApiError::internal());
    };
    let service = library::service_for(media_type);
    let request = AddRequest {
        title: TitleRef {
            media_type,
            tmdb_id: title.tmdb_id,
            tvdb_id: title.tvdb_id,
        },
        is_anime: title.is_anime,
        forced: force,
    };
    match state.library.add(UserAction::tap(), request).await {
        Ok(added) => {
            state
                .additions
                .record(&profile_id, &title.id, Some(&id), service, Ok(added.service_id))
                .await?;
            state.proposals.settle(&id, proposals::ADDED).await?;
            tracing::info!(
                service = service.as_str(),
                media_type = media_type.as_str(),
                tmdb_id = title.tmdb_id,
                proposal_id = %id,
                device_id = %device_id,
                "proposal confirmed"
            );
            let proposal = state
                .proposals
                .find(&profile_id, &id)
                .await?
                .ok_or_else(unknown)?;
            Ok(Json(Confirmation {
                proposal,
                addition: ConfirmedAddition {
                    service: service.as_str().to_owned(),
                    service_id: added.service_id,
                },
            }))
        }
        // The service was asked and failed: the attempt is kept in the journal, and the
        // proposal can be confirmed again.
        Err(AddError::Connector(error)) => {
            state
                .additions
                .record(&profile_id, &title.id, Some(&id), service, Err(&error.code()))
                .await?;
            state.proposals.settle(&id, proposals::FAILED).await?;
            Err(error.into())
        }
        // Refused before anything was sent: the proposal stays open, and shows the state
        // of its title as it is now.
        Err(refusal) => {
            state.proposals.settle(&id, proposals::PROPOSED).await?;
            Err(refusal.into())
        }
    }
}

#[utoipa::path(
    post, path = "/api/v1/proposals/{id}/dismiss", tag = "conversations",
    description = "Sets a proposal aside.",
    params(("id" = String, Path)),
    responses(
        (status = 200, body = Proposal),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "`proposal_not_open`"),
    )
)]
pub async fn dismiss_proposal(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Path(id): Path<String>,
) -> ApiResult<Json<Proposal>> {
    if state.proposals.find(&profile.id, &id).await?.is_none() {
        return Err(unknown());
    }
    if !state.proposals.dismiss(&id).await? {
        return Err(conflict(
            "proposal_not_open",
            "This proposal was already handled.",
        ));
    }
    Ok(Json(
        state
            .proposals
            .find(&profile.id, &id)
            .await?
            .ok_or_else(unknown)?,
    ))
}
