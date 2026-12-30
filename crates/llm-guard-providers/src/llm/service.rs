//! The common preparation boundary for the CLI and Inspector.
use super::{
    rig_adapter::RigLlmClient, transport, GeminiClient, LlmClient, LlmSettings, NoopLlmClient,
    OpenAiClient, PreparedReview, Protocol, ReviewOptions,
};
use crate::scanner::{LlmVerdict, ScanReport};
use anyhow::{bail, ensure, Result};
use async_trait::async_trait;

enum Adapter {
    Offline,
    Chat(OpenAiClient),
    Gemini(GeminiClient),
    Rig(Box<RigLlmClient>),
}

/// A validated destination with a reusable HTTP client. Does not read the environment.
pub struct ReviewService {
    adapter: Adapter,
    options: ReviewOptions,
}
impl ReviewService {
    pub fn new(settings: &LlmSettings) -> Result<Self> {
        let kind = settings.provider_kind()?;
        transport::validate(settings)?;
        ensure!(
            !settings.api_key.contains(char::is_control),
            "invalid credential"
        );
        let adapter = match kind.capabilities().protocol {
            Protocol::Offline => Adapter::Offline,
            Protocol::Chat => Adapter::Chat(OpenAiClient::new(settings)?),
            Protocol::GenerateContent => Adapter::Gemini(GeminiClient::new(settings)?),
            Protocol::Unspecified => bail!("select a specific provider"),
            Protocol::Responses | Protocol::Messages | Protocol::AzureDeployment => {
                Adapter::Rig(Box::new(RigLlmClient::for_kind(kind, settings)?))
            }
        };
        Ok(Self {
            adapter,
            options: settings.review_options(),
        })
    }

    /// Build and seal the exact request. No network activity occurs until send.
    pub fn prepare(&self, input: &str, report: &ScanReport) -> Result<Option<PreparedReview>> {
        let data = || self.options.data(input, report);
        Ok(Some(match &self.adapter {
            Adapter::Offline => return Ok(None),
            Adapter::Chat(client) => client.prepare(data())?,
            Adapter::Gemini(client) => client.prepare(data())?,
            Adapter::Rig(client) => client.prepare(data())?,
        }))
    }

    /// One-shot execution for callers that already obtained consent.
    pub async fn review(&self, input: &str, report: &ScanReport) -> Result<LlmVerdict> {
        match self.prepare(input, report)? {
            Some(request) => request.send().await,
            None => Ok(NoopLlmClient::verdict()),
        }
    }
}

#[async_trait]
impl LlmClient for ReviewService {
    async fn enrich(&self, input: &str, report: &ScanReport) -> Result<LlmVerdict> {
        self.review(input, report).await
    }
}
