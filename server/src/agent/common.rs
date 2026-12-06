//! What the backends share: how a turn fails and is reported, the key of a provider,
//! the second try of a turn whose session is gone, and what is kept for a while.

use std::{
    future::Future,
    time::{Duration, Instant},
};

use serde_json::Value;
use tokio::sync::mpsc;

use super::{AgentErrorCode, AgentEvent, ModelChoice, TurnInput, Usage, with_context};
use crate::settings::SettingsStore;

/// Why a turn failed, as the app will be told.
pub(crate) struct Failure {
    pub code: AgentErrorCode,
    pub message: String,
}

pub(crate) fn failure(code: AgentErrorCode, message: impl Into<String>) -> Failure {
    Failure {
        code,
        message: message.into(),
    }
}

pub(crate) fn unavailable(message: impl Into<String>) -> Failure {
    failure(AgentErrorCode::ProviderUnavailable, message)
}

/// A turn that could not start because the session to resume is gone.
pub(crate) enum RunError {
    SessionLost,
    Failed(Failure),
}

/// Tells how the turn ended: the last event a backend sends.
pub(crate) fn send_outcome(events: &mpsc::UnboundedSender<AgentEvent>, result: Result<Usage, Failure>) {
    let _ = events.send(match result {
        Ok(usage) => AgentEvent::Completed { usage },
        Err(Failure { code, message }) => AgentEvent::Failed { code, message },
    });
}

/// The key of a provider, which must be there.
pub(crate) async fn required_key(
    settings: &SettingsStore,
    name: &str,
    missing: &str,
) -> Result<String, Failure> {
    match settings.secret(name).await {
        Ok(Some(key)) => Ok(key),
        Ok(None) => Err(failure(AgentErrorCode::ProviderNotConnected, missing)),
        Err(error) => Err(unavailable(error.to_string())),
    }
}

/// Runs a turn in the session the conversation had. When that session is gone (purged,
/// or the program was reinstalled), a new one starts, reminded of what Askarr kept of
/// the conversation. `run_once` is given the session to resume, if any, and the message.
/// `kind` is what the program calls a session.
pub(crate) async fn with_session_retry<F, Fut>(
    input: &TurnInput,
    kind: &str,
    mut run_once: F,
) -> Result<Usage, Failure>
where
    F: FnMut(Option<String>, String) -> Fut,
    Fut: Future<Output = Result<Usage, RunError>>,
{
    match run_once(input.backend_session_id.clone(), with_context(input, None)).await {
        Ok(usage) => Ok(usage),
        Err(RunError::Failed(failure)) => Err(failure),
        Err(RunError::SessionLost) => {
            tracing::info!(conversation_id = %input.conversation_id, "the agent {kind} is gone; starting a new one");
            match run_once(None, with_context(input, input.recap.as_deref())).await {
                Ok(usage) => Ok(usage),
                Err(RunError::Failed(failure)) => Err(failure),
                Err(RunError::SessionLost) => Err(unavailable(format!("the program did not start a {kind}"))),
            }
        }
    }
}

/// A count of tokens, as a provider writes it.
pub(crate) fn tokens(count: &Value) -> Option<i32> {
    count.as_i64().and_then(|count| i32::try_from(count).ok())
}

impl Usage {
    /// Adds what one more request consumed. A count nobody gave stays unknown.
    pub fn add(&mut self, more: Usage) {
        let sum = |total: Option<i32>, more: Option<i32>| match (total, more) {
            (Some(total), Some(more)) => Some(total.saturating_add(more)),
            (total, more) => total.or(more),
        };
        self.input_tokens = sum(self.input_tokens, more.input_tokens);
        self.output_tokens = sum(self.output_tokens, more.output_tokens);
    }
}

impl ModelChoice {
    /// A model known by its id alone.
    pub fn bare(id: String) -> Self {
        Self {
            name: id.clone(),
            id,
            description: None,
            is_default: false,
            input_price_per_million: None,
            output_price_per_million: None,
        }
    }

    /// A fixed list of models, as `(id, name, description)`: the first is the default.
    pub fn fixed(models: &[(&str, &str, &str)]) -> Vec<Self> {
        models
            .iter()
            .enumerate()
            .map(|(position, (id, name, description))| Self {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                description: Some((*description).to_owned()),
                is_default: position == 0,
                input_price_per_million: None,
                output_price_per_million: None,
            })
            .collect()
    }
}

/// A value that is good for a while, then read again.
pub struct Expiring<T> {
    ttl: Duration,
    kept: Option<(Instant, T)>,
}

impl<T: Clone> Expiring<T> {
    pub const fn new(ttl: Duration) -> Self {
        Self { ttl, kept: None }
    }

    /// The value, while it is still good.
    pub fn get(&self) -> Option<T> {
        match &self.kept {
            Some((at, value)) if at.elapsed() < self.ttl => Some(value.clone()),
            _ => None,
        }
    }

    pub fn set(&mut self, value: T) {
        self.kept = Some((Instant::now(), value));
    }

    pub fn forget(&mut self) {
        self.kept = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_nobody_gave_stays_unknown() {
        let mut usage = Usage::default();
        usage.add(Usage {
            input_tokens: Some(3),
            output_tokens: None,
        });
        usage.add(Usage {
            input_tokens: Some(4),
            output_tokens: None,
        });
        assert_eq!(
            usage,
            Usage {
                input_tokens: Some(7),
                output_tokens: None,
            }
        );
    }

    #[test]
    fn an_expired_value_is_not_given() {
        let mut kept = Expiring::new(Duration::from_secs(60));
        assert_eq!(kept.get(), None);
        kept.set(1);
        assert_eq!(kept.get(), Some(1));
        kept.forget();
        assert_eq!(kept.get(), None);
        let mut gone = Expiring::new(Duration::ZERO);
        gone.set(1);
        assert_eq!(gone.get(), None);
    }
}
