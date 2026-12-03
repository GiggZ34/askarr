//! Fake provider: plays a written scenario instead of asking a model, and calls the real
//! tools (docs/conception/03-agent.md, section 3.4). The tests and the development
//! server need no account.

use std::{sync::Arc, time::Duration};

use async_trait::async_trait;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::{AgentBackend, AgentErrorCode, AgentEvent, BackendStatus, TurnInput, Usage};
use crate::{
    catalog::MAX_QUERY_CHARS,
    settings::{Language, ProviderId, ProviderMode},
    tools::{self, ToolBox},
};

pub const MODEL: &str = "fake";
/// Time between two words of an answer on the development server, to watch it arrive.
const DEVELOPMENT_PAUSE: Duration = Duration::from_millis(40);
const DEVELOPMENT_PROPOSALS: usize = 4;

/// One thing the fake provider does in a turn.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// A piece of the answer, sent word by word.
    Text(String),
    /// Calls a tool with this input.
    Tool { name: String, input: Value },
    /// Searches for the message of the person, then by rating when nothing matches.
    SearchMessage,
    /// Proposes the first titles the tools returned in this turn, each with this reason.
    ProposeFound { count: usize, reason: String },
    /// Waits, to leave time to cancel or to send another message.
    Wait { ms: u64 },
    /// Ends the turn as a provider that failed would.
    Fail { code: AgentErrorCode },
}

#[derive(Debug, Clone, Default, Deserialize)]
pub struct Scenario {
    pub steps: Vec<Step>,
}

pub struct FakeBackend {
    tools: Arc<ToolBox>,
    /// None: the built-in scenario of the development server.
    scenario: Option<Scenario>,
    pause: Duration,
}

impl FakeBackend {
    /// Answers any message with a search and a few proposals, slowly enough to watch.
    pub fn for_development(tools: Arc<ToolBox>) -> Self {
        Self {
            tools,
            scenario: None,
            pause: DEVELOPMENT_PAUSE,
        }
    }

    /// Plays a scenario at once.
    pub fn playing(tools: Arc<ToolBox>, scenario: Scenario) -> Self {
        Self {
            tools,
            scenario: Some(scenario),
            pause: Duration::ZERO,
        }
    }

    /// Calls a tool and notes the titles it returned.
    async fn call(&self, token: &str, name: &str, input: Value, found: &mut Vec<(String, i64)>) {
        let Ok(output) = self.tools.call(token, name, input).await else {
            return;
        };
        if !output.ok {
            return;
        }
        let Ok(body) = serde_json::from_str::<Value>(&output.text) else {
            return;
        };
        for result in body["results"].as_array().into_iter().flatten() {
            if let (Some(media_type), Some(tmdb_id)) =
                (result["media_type"].as_str(), result["tmdb_id"].as_i64())
            {
                let key = (media_type.to_owned(), tmdb_id);
                if !found.contains(&key) {
                    found.push(key);
                }
            }
        }
    }
}

fn development_steps(language: Language) -> Vec<Step> {
    let (opening, reason, closing) = match language {
        Language::Fr => (
            "Je regarde ce qui correspond à votre demande. ",
            "Proposé par le faux fournisseur du serveur de développement : ce titre correspond à votre recherche.",
            "Voici ce que j'ai trouvé. Dites-moi si vous voulez autre chose.",
        ),
        Language::En => (
            "Let me look for what fits your request. ",
            "Proposed by the fake provider of the development server: this title matches your search.",
            "Here is what I found. Tell me if you would like something else.",
        ),
    };
    vec![
        Step::Text(opening.into()),
        Step::SearchMessage,
        Step::ProposeFound {
            count: DEVELOPMENT_PROPOSALS,
            reason: reason.into(),
        },
        Step::Text(closing.into()),
    ]
}

#[async_trait]
impl AgentBackend for FakeBackend {
    fn id(&self) -> ProviderId {
        ProviderId::Claude
    }

    async fn default_model(&self) -> String {
        MODEL.to_owned()
    }

    async fn status(&self) -> BackendStatus {
        BackendStatus {
            installed: true,
            connected: true,
            mode: ProviderMode::Subscription,
        }
    }

    async fn run_turn(&self, input: TurnInput, events: mpsc::UnboundedSender<AgentEvent>) {
        let steps = match &self.scenario {
            Some(scenario) => scenario.steps.clone(),
            None => development_steps(input.language),
        };
        let token = input.tools_token.as_str();
        let mut found: Vec<(String, i64)> = Vec::new();
        for step in steps {
            match step {
                Step::Text(text) => {
                    for word in text.split_inclusive(' ') {
                        let _ = events.send(AgentEvent::TextDelta {
                            text: word.to_owned(),
                        });
                        if !self.pause.is_zero() {
                            tokio::time::sleep(self.pause).await;
                        }
                    }
                }
                Step::Tool { name, input } => self.call(token, &name, input, &mut found).await,
                Step::SearchMessage => {
                    let query: String = input.user_message.chars().take(MAX_QUERY_CHARS).collect();
                    let search = json!({ "mode": "search", "query": query });
                    self.call(token, tools::SEARCH_TITLES, search, &mut found).await;
                    if found.is_empty() {
                        let discover = json!({ "mode": "discover", "sort": "rating" });
                        self.call(token, tools::SEARCH_TITLES, discover, &mut found).await;
                    }
                }
                Step::ProposeFound { count, reason } => {
                    let proposals: Vec<Value> = found
                        .iter()
                        .take(count)
                        .map(|(media_type, tmdb_id)| {
                            json!({ "media_type": media_type, "tmdb_id": tmdb_id, "reason": reason })
                        })
                        .collect();
                    if !proposals.is_empty() {
                        let propose = json!({ "proposals": proposals });
                        self.call(token, tools::PROPOSE_TITLES, propose, &mut found).await;
                    }
                }
                Step::Wait { ms } => tokio::time::sleep(Duration::from_millis(ms)).await,
                Step::Fail { code } => {
                    let _ = events.send(AgentEvent::Failed {
                        code,
                        message: "the scenario says the provider fails".into(),
                    });
                    return;
                }
            }
        }
        let _ = events.send(AgentEvent::Completed {
            usage: Usage::default(),
        });
    }
}
