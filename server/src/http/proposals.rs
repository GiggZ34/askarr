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
    error::{ApiError, ApiResult, ErrorBody},
    proposals::Proposal,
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
    let added = state
        .add_flow()
        .confirm(UserAction::tap(), &profile_id, &device_id, &id, force)
        .await?;
    let proposal = state
        .proposals
        .find(&profile_id, &id)
        .await?
        .ok_or_else(unknown)?;
    Ok(Json(Confirmation {
        proposal,
        addition: ConfirmedAddition {
            service: added.service.as_str().to_owned(),
            service_id: added.service_id,
        },
    }))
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
