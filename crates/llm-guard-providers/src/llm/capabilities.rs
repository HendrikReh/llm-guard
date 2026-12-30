//! Policy shared by configuration, offline preparation and transport.
use super::{transport, ProviderKind};
use reqwest::RequestBuilder;

pub const DEFAULT_TIMEOUT_SECS: u64 = 30;
pub const MAX_OUTPUT_TOKENS: u64 = 200;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Protocol {
    Offline,
    Chat,
    Responses,
    Messages,
    GenerateContent,
    AzureDeployment,
    Unspecified,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Authentication {
    None,
    Bearer,
    OptionalBearer,
    Header(&'static str),
}
impl Authentication {
    pub(super) fn apply(self, post: RequestBuilder, key: &str) -> RequestBuilder {
        match self {
            Self::None => post,
            Self::OptionalBearer if key.is_empty() => post,
            Self::OptionalBearer | Self::Bearer => post.bearer_auth(key),
            Self::Header(name) => post.header(name, key),
        }
    }
}

/// How an adapter asks for a machine-readable verdict. All replies are validated locally.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum StructuredOutput {
    Offline,
    Prompt,
    JsonObject,
    JsonMime,
}

#[derive(Clone, Copy, Debug)]
pub struct ProviderCapabilities {
    pub protocol: Protocol,
    pub auth: Authentication,
    pub output: StructuredOutput,
    pub endpoint: Option<&'static str>,
    pub model: Option<&'static str>,
    pub default_retries: u32,
}

impl ProviderKind {
    pub fn capabilities(self) -> ProviderCapabilities {
        use Authentication::{Bearer, Header, OptionalBearer};
        use Protocol::*;
        let (protocol, auth, endpoint, model) = match self {
            Self::Noop => (Offline, Authentication::None, None, None),
            Self::OpenAi => (
                Responses,
                Bearer,
                Some("https://api.openai.com/v1"),
                Some("gpt-4o-mini"),
            ),
            Self::Anthropic => (
                Messages,
                Header("x-api-key"),
                Some("https://api.anthropic.com"),
                Some("claude-haiku-4-5"),
            ),
            Self::Azure => (AzureDeployment, Header("api-key"), None, None),
            Self::Gemini => (
                GenerateContent,
                Header("x-goog-api-key"),
                Some("https://generativelanguage.googleapis.com"),
                Some("gemini-2.5-flash"),
            ),
            Self::OpenRouter => (Chat, Bearer, Some("https://openrouter.ai/api/v1"), None),
            Self::Ollama => (
                Chat,
                OptionalBearer,
                Some("http://127.0.0.1:11434/v1"),
                None,
            ),
            Self::Omlx => (Chat, OptionalBearer, Some("http://127.0.0.1:8000/v1"), None),
            Self::Hermes => (
                Chat,
                OptionalBearer,
                Some("http://127.0.0.1:8642/v1"),
                Some("hermes-agent"),
            ),
            Self::Rig => (Unspecified, Authentication::None, None, None),
        };
        ProviderCapabilities {
            protocol,
            output: match protocol {
                Offline | Unspecified => StructuredOutput::Offline,
                Responses => StructuredOutput::JsonObject,
                GenerateContent => StructuredOutput::JsonMime,
                Chat | Messages | AzureDeployment => StructuredOutput::Prompt,
            },
            auth,
            endpoint,
            model,
            default_retries: if self == Self::Hermes {
                0
            } else {
                transport::MAX_RETRIES
            },
        }
    }
    pub fn key_optional(self) -> bool {
        matches!(self.capabilities().auth, Authentication::OptionalBearer) || self == Self::Noop
    }
    pub fn default_endpoint(self) -> Option<&'static str> {
        self.capabilities().endpoint
    }
}
