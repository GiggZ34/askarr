//! Conversations with the agent: history, messages, and the stream of events of a turn
//! (docs/conception/05-api.md, section 5).

use std::{convert::Infallible, time::Duration};

use axum::{
    Json,
    extract::{Path, State},
    http::StatusCode,
    response::sse::{Event, KeepAlive, Sse},
};
use serde::{Deserialize, Serialize};
use tokio_stream::{Stream, StreamExt, wrappers::UnboundedReceiverStream};
use utoipa::ToSchema;

use super::extract::{ApiJson, ApiQuery, CurrentProfile, OptionalJson, TitlePath};
use crate::{
    agent::{
        AgentError, Conversation, ConversationDetail, ConversationSummary, PendingInvitation, TurnEvent,
    },
    app::AppState,
    error::{ApiError, ApiResult, ErrorBody},
    settings::ProviderId,
};

/// An empty comment is sent this often, to keep the connection of a quiet turn open.
const KEEP_ALIVE: Duration = Duration::from_secs(15);

#[derive(Debug, Default, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct NewConversation {
    /// The default provider when absent.
    pub provider: Option<ProviderId>,
    /// The default model of the provider when absent.
    pub model: Option<String>,
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub struct NewMessage {
    pub text: String,
    /// Ids of the profiles this message invites to the conversation, as the person
    /// who opened it mentioned them. They then find it in their history, read it and
    /// write in it, and the agent looks for what suits everyone.
    #[serde(default)]
    pub mentions: Vec<String>,
}

#[derive(Debug, Serialize, ToSchema)]
#[serde(rename_all = "camelCase")]
pub struct ConversationList {
    pub items: Vec<ConversationSummary>,
    pub page: u64,
    pub total_pages: u64,
}

#[derive(Debug, Deserialize)]
pub struct PageParams {
    page: Option<u64>,
}

impl From<AgentError> for ApiError {
    fn from(err: AgentError) -> Self {
        match err {
            AgentError::NotFound => ApiError::not_found("Conversation"),
            AgentError::TurnInProgress => ApiError::new(
                StatusCode::CONFLICT,
                "turn_in_progress",
                "An answer is already being written in this conversation.",
            ),
            AgentError::DailyLimitReached => ApiError::new(
                StatusCode::TOO_MANY_REQUESTS,
                "daily_limit_reached",
                "The daily message limit is reached.",
            ),
            AgentError::InvitationPending => ApiError::new(
                StatusCode::FORBIDDEN,
                "invitation_pending",
                "Accept the invitation to this conversation before writing in it.",
            ),
            AgentError::NoProvider => ApiError::setting_missing("A model provider"),
            AgentError::ProviderReserved => ApiError::new(
                StatusCode::FORBIDDEN,
                "provider_reserved",
                "This provider runs on the owner's subscription, which only its holder may use.",
            ),
            AgentError::Invalid { field, reason } => ApiError::validation(field, reason),
            AgentError::Settings(e) => e.into(),
            AgentError::Db(e) => e.into(),
        }
    }
}

/// The events of a turn, as server-sent events.
fn turn_stream(
    events: tokio::sync::mpsc::UnboundedReceiver<TurnEvent>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let stream = UnboundedReceiverStream::new(events).map(|event| {
        Ok(Event::default()
            .event(event.name())
            .data(event.data().to_string()))
    });
    Sse::new(stream).keep_alive(KeepAlive::new().interval(KEEP_ALIVE))
}

#[utoipa::path(
    get, path = "/api/v1/conversations", tag = "conversations",
    description = "History of the conversations, the most recently active first, 20 per page. Each one says what it proposed. Review interviews are not listed.",
    params(("page" = Option<u64>, Query, description = "From 1")),
    responses((status = 200, body = ConversationList), (status = 400, body = ErrorBody))
)]
pub async fn list_conversations(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    ApiQuery(params): ApiQuery<PageParams>,
) -> ApiResult<Json<ConversationList>> {
    let page = params.page.unwrap_or(1);
    if page == 0 {
        return Err(ApiError::validation("page", "starts at 1"));
    }
    let (items, total_pages) = state.agent.list(&profile.id, page).await?;
    Ok(Json(ConversationList {
        items,
        page,
        total_pages,
    }))
}

#[utoipa::path(
    post, path = "/api/v1/conversations", tag = "conversations",
    description = "Creates an empty conversation. The body is optional.",
    request_body(content = Option<NewConversation>),
    responses(
        (status = 201, body = Conversation),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no model provider is available"),
    )
)]
pub async fn create_conversation(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    OptionalJson(wanted): OptionalJson<NewConversation>,
) -> ApiResult<(StatusCode, Json<Conversation>)> {
    let conversation = state
        .agent
        .create(&profile, wanted.provider, wanted.model)
        .await?;
    Ok((StatusCode::CREATED, Json(conversation)))
}

#[utoipa::path(
    get, path = "/api/v1/conversations/{id}", tag = "conversations",
    description = "A conversation with its messages, what the tools did, and the proposals with the present state of each title. An answer still being written has the status `streaming`.",
    params(("id" = String, Path)),
    responses((status = 200, body = ConversationDetail), (status = 404, body = ErrorBody))
)]
pub async fn get_conversation(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Path(id): Path<String>,
) -> ApiResult<Json<ConversationDetail>> {
    Ok(Json(state.agent.get(&profile.id, &id).await?))
}

#[derive(Debug, Deserialize, ToSchema)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct InvitationAnswer {
    pub accept: bool,
}

#[utoipa::path(
    post, path = "/api/v1/conversations/{id}/invitation", tag = "conversations",
    description = "Accepts or refuses the invitation of the profile of the request to a conversation. Accepted: it writes in it, and the agent sees its records. Refused: it no longer reaches it, and is not invited to it again. Only an invitation not answered yet.",
    params(("id" = String, Path)),
    request_body = InvitationAnswer,
    responses((status = 200, body = Conversation), (status = 404, body = ErrorBody, description = "No invitation of this profile waits for an answer here"))
)]
pub async fn answer_invitation(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<InvitationAnswer>,
) -> ApiResult<Json<Conversation>> {
    Ok(Json(
        state
            .agent
            .answer_invitation(&profile.id, &id, body.accept)
            .await?,
    ))
}

#[utoipa::path(
    get, path = "/api/v1/me/invitations", tag = "conversations",
    description = "The conversations the profile of the request was invited to and has not answered yet, the last first.",
    responses((status = 200, body = Vec<PendingInvitation>))
)]
pub async fn pending_invitations(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
) -> ApiResult<Json<Vec<PendingInvitation>>> {
    Ok(Json(state.agent.pending_invitations(&profile.id).await?))
}

#[utoipa::path(
    delete, path = "/api/v1/conversations/{id}", tag = "conversations",
    description = "Deletes a conversation and its messages. The journal of additions is kept.",
    params(("id" = String, Path)),
    responses(
        (status = 204),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "`turn_in_progress`"),
    )
)]
pub async fn delete_conversation(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    state.agent.delete(&profile.id, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[utoipa::path(
    post, path = "/api/v1/conversations/{id}/messages", tag = "conversations",
    description = "Sends a message, as the person who opened the conversation or as someone invited to it. The answer is a stream of server-sent events: `message.started`, `text.delta`, `tool.started`, `tool.finished`, `proposals`, then `message.completed` or `message.failed`. The turn goes on if the connection drops: read the conversation again to get its result. In a review interview, `message.started` says with `reviewDraft` whether the answer is a question or the review itself. `mentions` invites other profiles: only the person who opened the conversation invites, at most five people. Someone invited writes on the provider the conversation was opened with, a subscription included.",
    params(("id" = String, Path)),
    request_body = NewMessage,
    responses(
        (status = 200, content_type = "text/event-stream", body = String),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "`turn_in_progress`"),
        (status = 403, body = ErrorBody, description = "`provider_reserved`: the provider runs on the owner's subscription"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: the provider of the conversation is not available"),
        (status = 429, body = ErrorBody, description = "`daily_limit_reached`"),
    )
)]
pub async fn send_message(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Path(id): Path<String>,
    ApiJson(body): ApiJson<NewMessage>,
) -> ApiResult<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let events = state
        .agent
        .send(&profile, &id, &body.text, &body.mentions)
        .await?;
    tracing::info!(conversation_id = %id, profile_id = %profile.id, "turn started");
    Ok(turn_stream(events))
}

#[utoipa::path(
    post, path = "/api/v1/titles/{mediaType}/{tmdbId}/review-interview", tag = "conversations",
    description = "Starts a review interview about a title: a conversation in which the agent asks up to five short questions about what the person thought of it, knowing its synopsis and its cast, then writes the review, which the person saves with `PUT /titles/{mediaType}/{tmdbId}/fiche`. Messages are sent as in any conversation. It is not listed in the history and is deleted a day after its last message. The body is optional.",
    params(
        ("mediaType" = String, Path, description = "`movie` or `tv`"),
        ("tmdbId" = i32, Path, description = "TMDB id"),
    ),
    request_body(content = Option<NewConversation>),
    responses(
        (status = 201, body = Conversation),
        (status = 400, body = ErrorBody, description = "`validation_failed`"),
        (status = 403, body = ErrorBody, description = "`provider_reserved`: the provider runs on the owner's subscription"),
        (status = 404, body = ErrorBody, description = "TMDB has no such title"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: no model provider is available, or no TMDB key"),
    )
)]
pub async fn start_review_interview(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    TitlePath { media_type, tmdb_id }: TitlePath,
    OptionalJson(wanted): OptionalJson<NewConversation>,
) -> ApiResult<(StatusCode, Json<Conversation>)> {
    let details = state.catalog.details(media_type, tmdb_id).await?;
    let about = state.catalog.remember(&details).await?;
    let conversation = state
        .agent
        .start_review(&profile, &about, wanted.provider, wanted.model)
        .await?;
    Ok((StatusCode::CREATED, Json(conversation)))
}

#[utoipa::path(
    post, path = "/api/v1/conversations/{id}/review-draft", tag = "conversations",
    description = "Review interview: asks for the review now, from what was said so far, without waiting for the questions left. The answer is the same stream of events as for a message, with `reviewDraft` true in `message.started`.",
    params(("id" = String, Path)),
    responses(
        (status = 200, content_type = "text/event-stream", body = String),
        (status = 400, body = ErrorBody, description = "`validation_failed`: not a review interview"),
        (status = 404, body = ErrorBody),
        (status = 409, body = ErrorBody, description = "`turn_in_progress`"),
        (status = 403, body = ErrorBody, description = "`provider_reserved`: the provider runs on the owner's subscription"),
        (status = 422, body = ErrorBody, description = "`setting_missing`: the provider of the conversation is not available"),
        (status = 429, body = ErrorBody, description = "`daily_limit_reached`"),
    )
)]
pub async fn draft_review(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Path(id): Path<String>,
) -> ApiResult<Sse<impl Stream<Item = Result<Event, Infallible>>>> {
    let events = state.agent.draft_review(&profile, &id).await?;
    tracing::info!(conversation_id = %id, profile_id = %profile.id, "review asked for");
    Ok(turn_stream(events))
}

#[utoipa::path(
    post, path = "/api/v1/conversations/{id}/cancel", tag = "conversations",
    description = "Stops the answer being written, if any. What was already written and proposed is kept.",
    params(("id" = String, Path)),
    responses((status = 204), (status = 404, body = ErrorBody))
)]
pub async fn cancel_turn(
    State(state): State<AppState>,
    CurrentProfile(profile): CurrentProfile,
    Path(id): Path<String>,
) -> ApiResult<StatusCode> {
    state.agent.cancel(&profile.id, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}
