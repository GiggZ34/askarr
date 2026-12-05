//! Fake provider: plays a written scenario instead of asking a model, and calls the real
//! tools (docs/conception/03-agent.md, section 3.5). The tests and the development
//! server need no account.

use std::{
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use async_trait::async_trait;
use chrono::Utc;
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::mpsc;

use super::{
    AgentBackend, AgentErrorCode, AgentEvent, BackendStatus, LoginError, LoginState, ModelChoice, ReviewStep,
    TurnInput, Usage, with_context,
};
use crate::{
    catalog::MAX_QUERY_CHARS,
    settings::{ClaudeSettings, Language, OpenAiSettings, ProviderId, ProviderMode, SettingsStore},
    tools::{self, ToolBox},
};

pub const MODEL: &str = "fake";
/// Time between two words of an answer on the development server, to watch it arrive.
const DEVELOPMENT_PAUSE: Duration = Duration::from_millis(40);
const DEVELOPMENT_PROPOSALS: usize = 4;
/// The models the development server shows: id, name, description.
const CLAUDE_MODELS: [(&str, &str, &str); 3] = [
    ("claude-opus-5-5", "Claude Opus 5.5", "The most capable"),
    ("claude-sonnet-5-5", "Claude Sonnet 5.5", "Balanced"),
    ("claude-haiku-5-5", "Claude Haiku 5.5", "Fast and affordable"),
];
const OPENAI_MODELS: [(&str, &str, &str); 3] = [
    ("gpt-6.2-sol", "GPT-6.2-Sol", "Fast, for every day"),
    ("gpt-6.2-astra", "GPT-6.2-Astra", "The most capable"),
    ("gpt-6-luna", "GPT-6-Luna", "Fast and affordable"),
];
/// How long the fake sign-in waits before it succeeds on its own, to watch the screen.
const FAKE_LOGIN_DELAY: Duration = Duration::from_secs(8);
const FAKE_LOGIN_VALIDITY: Duration = Duration::from_secs(15 * 60);

/// One thing the fake provider does in a turn.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Step {
    /// A piece of the answer, sent word by word.
    Text(String),
    /// Answers with the message as the model receives it, notes included.
    EchoMessage,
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
    id: ProviderId,
    tools: Arc<ToolBox>,
    /// None: the built-in scenario of the development server.
    scenario: Option<Scenario>,
    pause: Duration,
    /// Development server: where the default model chosen in the app is read.
    settings: Option<SettingsStore>,
    sign_in: Mutex<SignIn>,
    mode: ProviderMode,
}

/// The sign-in the development server plays, so that the screens can be tried.
struct SignIn {
    connected: bool,
    /// When the waiting sign-in succeeds, and what the app was told.
    pending: Option<(Instant, LoginState)>,
}

impl FakeBackend {
    /// Answers any message with a search and a few proposals, slowly enough to watch.
    pub fn for_development(tools: Arc<ToolBox>, settings: SettingsStore) -> Self {
        Self {
            id: ProviderId::Claude,
            tools,
            scenario: None,
            pause: DEVELOPMENT_PAUSE,
            settings: Some(settings),
            sign_in: Mutex::new(SignIn {
                connected: true,
                pending: None,
            }),
            mode: ProviderMode::Subscription,
        }
    }

    /// The same provider paid by use, with a key: every profile may use it, where a
    /// subscription is the owner's alone.
    pub fn paid_by_use(mut self) -> Self {
        self.mode = ProviderMode::ApiKey;
        self
    }

    /// The same answers under OpenAI's name, signed out at first: its sign-in by code
    /// succeeds on its own after a few seconds.
    pub fn for_development_as_openai(tools: Arc<ToolBox>, settings: SettingsStore) -> Self {
        Self {
            id: ProviderId::Openai,
            sign_in: Mutex::new(SignIn {
                connected: false,
                pending: None,
            }),
            ..Self::for_development(tools, settings)
        }
    }

    /// Plays a scenario at once.
    pub fn playing(tools: Arc<ToolBox>, scenario: Scenario) -> Self {
        Self {
            id: ProviderId::Claude,
            tools,
            scenario: Some(scenario),
            pause: Duration::ZERO,
            settings: None,
            sign_in: Mutex::new(SignIn {
                connected: true,
                pending: None,
            }),
            mode: ProviderMode::Subscription,
        }
    }

    /// The sign-in, once a waiting one that reached its time has succeeded.
    fn sign_in(&self) -> std::sync::MutexGuard<'_, SignIn> {
        let mut sign_in = self.sign_in.lock().unwrap_or_else(PoisonError::into_inner);
        if sign_in
            .pending
            .as_ref()
            .is_some_and(|(done_at, _)| Instant::now() >= *done_at)
        {
            sign_in.pending = None;
            sign_in.connected = true;
        }
        sign_in
    }

    fn listed(&self) -> &'static [(&'static str, &'static str, &'static str); 3] {
        match self.id {
            ProviderId::Openai => &OPENAI_MODELS,
            // The fake stands in for the two providers that run a program; OpenRouter
            // has its own fake, a service.
            ProviderId::Claude | ProviderId::Openrouter => &CLAUDE_MODELS,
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

fn development_steps(language: Language, review: Option<ReviewStep>) -> Vec<Step> {
    // A review interview: one question, then a review, without any tool.
    if let Some(step) = review {
        let text = match (step, language) {
            (ReviewStep::Question, Language::Fr) => {
                "Qu'est-ce qui vous a le plus marqué : l'histoire, l'ambiance ou les personnages ?"
            }
            (ReviewStep::Question, Language::En) => {
                "What stayed with you the most: the story, the mood or the characters?"
            }
            (ReviewStep::Draft, Language::Fr) => {
                "Avis écrit par le faux fournisseur du serveur de développement : j'ai aimé ce titre pour son ambiance et son rythme, et je le recommanderais."
            }
            (ReviewStep::Draft, Language::En) => {
                "Review written by the fake provider of the development server: I liked this title for its mood and its pace, and I would recommend it."
            }
        };
        return vec![Step::Text(text.into())];
    }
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
        self.id
    }

    async fn default_model(&self) -> String {
        let Some(settings) = &self.settings else {
            return MODEL.to_owned();
        };
        let chosen = match self.id {
            ProviderId::Claude | ProviderId::Openrouter => settings
                .load::<ClaudeSettings>()
                .await
                .ok()
                .map(|claude| claude.default_model),
            ProviderId::Openai => settings
                .load::<OpenAiSettings>()
                .await
                .ok()
                .and_then(|openai| openai.default_model),
        };
        chosen.unwrap_or_else(|| self.listed()[0].0.to_owned())
    }

    async fn status(&self) -> BackendStatus {
        BackendStatus {
            installed: true,
            connected: self.sign_in().connected,
            mode: self.mode,
        }
    }

    async fn models(&self) -> Result<Vec<ModelChoice>, String> {
        Ok(self
            .listed()
            .iter()
            .enumerate()
            .map(|(position, (id, name, description))| ModelChoice {
                id: (*id).to_owned(),
                name: (*name).to_owned(),
                description: Some((*description).to_owned()),
                is_default: position == 0,
                input_price_per_million: None,
                output_price_per_million: None,
            })
            .collect())
    }

    async fn start_login(&self) -> Result<LoginState, LoginError> {
        if self.id != ProviderId::Openai {
            return Err(LoginError::Unsupported);
        }
        let pending = LoginState::Pending {
            verification_url: "https://example.com/".into(),
            user_code: Some("FAKE-12345".into()),
            expires_at: Utc::now() + FAKE_LOGIN_VALIDITY,
        };
        self.sign_in().pending = Some((Instant::now() + FAKE_LOGIN_DELAY, pending.clone()));
        Ok(pending)
    }

    async fn login_state(&self) -> LoginState {
        match &self.sign_in().pending {
            Some((_, pending)) => pending.clone(),
            None => LoginState::None,
        }
    }

    async fn cancel_login(&self) {
        self.sign_in().pending = None;
    }

    async fn logout(&self) -> Result<(), LoginError> {
        if self.id != ProviderId::Openai {
            return Err(LoginError::Unsupported);
        }
        let mut sign_in = self.sign_in();
        sign_in.pending = None;
        sign_in.connected = false;
        Ok(())
    }

    async fn run_turn(&self, input: TurnInput, events: mpsc::UnboundedSender<AgentEvent>) {
        let steps = match &self.scenario {
            Some(scenario) => scenario.steps.clone(),
            None => development_steps(input.language, input.review.as_ref().map(|review| review.step)),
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
                Step::EchoMessage => {
                    let _ = events.send(AgentEvent::TextDelta {
                        text: with_context(&input, None),
                    });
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
