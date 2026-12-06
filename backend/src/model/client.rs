use std::time::{Duration, Instant};

use rig_core::{
    client::CompletionClient,
    completion::{AssistantContent, CompletionModel, CompletionRequest, Message},
    providers::openai,
    schemars::{JsonSchema, Schema, schema_for},
};
use serde::de::DeserializeOwned;

use super::{
    Completion, Error, ModelProfile, ProviderConnection, Result, StructuredJob, Transport,
    local::LocalClient, request::parse_completion,
};

enum ClientTransport {
    Local(LocalClient),
    Responses(openai::responses_api::ResponsesCompletionModel),
    Chat(openai::completion::CompletionModel),
}

// Check provider-declared completion before accepting any text, even syntactically valid JSON.
// Only known metadata values affect diagnostics; raw reasons and response payloads stay private.
trait CompletionStatus {
    fn ensure_complete(&self) -> Result<()>;
}

impl CompletionStatus for openai::responses_api::CompletionResponse {
    fn ensure_complete(&self) -> Result<()> {
        use openai::responses_api::ResponseStatus;
        match self.status {
            ResponseStatus::Completed => Ok(()),
            ResponseStatus::Incomplete
                if self
                    .incomplete_details
                    .as_ref()
                    .is_some_and(|details| details.reason == "max_output_tokens") =>
            {
                Err(Error::OutputLimitReached)
            }
            _ => Err(Error::IncompleteResponse),
        }
    }
}

impl CompletionStatus for openai::completion::CompletionResponse {
    fn ensure_complete(&self) -> Result<()> {
        // Rig projects the first choice into its generic response; check that same choice only.
        chat_finish_reason(
            self.choices
                .first()
                .map(|choice| choice.finish_reason.as_str()),
        )
    }
}

pub fn chat_finish_reason(reason: Option<&str>) -> Result<()> {
    match reason {
        Some("stop") => Ok(()),
        Some("length") => Err(Error::OutputLimitReached),
        _ => Err(Error::IncompleteResponse),
    }
}

/// Executes stateless structured requests through exactly the configured provider and transport.
/// Evaluation callers own their authorization and usage journal; this client reads no environment.
pub struct ModelClient {
    transport: ClientTransport,
    timeout: Duration,
    image_limit: usize,
    max_output_tokens: Option<u64>,
    additional_parameters: Option<serde_json::Value>,
}

impl ModelClient {
    /// Resolves a provider explicitly. Credentials are never part of snapshots or client diagnostics.
    pub fn new(
        provider: &ProviderConnection,
        profile: &ModelProfile,
        request_timeout: Duration,
    ) -> Result<Self> {
        profile.validate()?;
        let snapshot = provider.snapshot()?;
        if profile.provider_id != provider.id {
            return Err(Error::ProviderMismatch);
        }
        if request_timeout.is_zero() {
            return Err(Error::InvalidRequest);
        }
        let transport = if provider.id == crate::runtime::ModelPreset::PROVIDER_ID {
            ClientTransport::Local(LocalClient::new(provider, &profile.model)?)
        } else {
            let client = openai::Client::builder()
                .api_key(provider.api_key.clone())
                .base_url(provider.base_url.trim().trim_end_matches('/'))
                .build()
                .map_err(|_| Error::ClientConfiguration)?;
            match snapshot.transport {
                Transport::Responses => {
                    ClientTransport::Responses(client.completion_model(&profile.model))
                }
                Transport::ChatCompletions => {
                    ClientTransport::Chat(client.completions_api().completion_model(&profile.model))
                }
            }
        };
        let additional_parameters = profile
            .reasoning_effort
            .as_ref()
            .map(|effort| match snapshot.transport {
                Transport::Responses => serde_json::json!({"reasoning": {"effort": effort}}),
                Transport::ChatCompletions => serde_json::json!({"reasoning_effort": effort}),
            });
        Ok(Self {
            transport,
            timeout: request_timeout,
            image_limit: profile.image_limit,
            max_output_tokens: profile.max_output_tokens,
            additional_parameters,
        })
    }

    /// Enforces a typed output schema and parses the matching result, without retries or fallback.
    pub async fn complete<T: DeserializeOwned + JsonSchema>(
        &self,
        job: &StructuredJob,
    ) -> Result<Completion<T>> {
        self.complete_with_schema(job, schema_for!(T)).await
    }

    /// Accepts a request-specific refinement of the response type's schema.
    pub async fn complete_with_schema<T: DeserializeOwned>(
        &self,
        job: &StructuredJob,
        schema: Schema,
    ) -> Result<Completion<T>> {
        if job.images.len() > self.image_limit
            || matches!((job.max_output_tokens, self.max_output_tokens), (Some(requested), Some(limit)) if requested > limit)
        {
            return Err(Error::RequestExceedsModelLimits);
        }
        let request = structured_request(
            job,
            job.max_output_tokens.or(self.max_output_tokens),
            self.additional_parameters.clone(),
            schema,
        )?;
        match &self.transport {
            ClientTransport::Local(local) => local.complete(request, self.timeout).await,
            ClientTransport::Responses(model) => complete(model, request, self.timeout).await,
            ClientTransport::Chat(model) => complete(model, request, self.timeout).await,
        }
    }
}

fn structured_request(
    job: &StructuredJob,
    max_tokens: Option<u64>,
    additional_params: Option<serde_json::Value>,
    schema: Schema,
) -> Result<CompletionRequest> {
    let mut chat_history = rig_core::OneOrMany::one(Message::system(&job.instructions));
    chat_history.push(job.message()?);
    Ok(CompletionRequest {
        model: None,
        preamble: None,
        chat_history,
        documents: Vec::new(),
        tools: Vec::new(),
        temperature: None,
        max_tokens,
        tool_choice: None,
        additional_params,
        output_schema: Some(schema),
        record_telemetry_content: false,
    })
}

async fn complete<M: CompletionModel, T: DeserializeOwned>(
    model: &M,
    request: CompletionRequest,
    timeout: Duration,
) -> Result<Completion<T>>
where
    M::Response: CompletionStatus,
{
    let started = Instant::now();
    let response = tokio::time::timeout(timeout, model.completion(request))
        .await
        .map_err(|_| Error::Timeout)?
        // Raw provider errors may contain credentials, prompts, or returned image bytes.
        .map_err(Error::from)?;
    response.raw_response.ensure_complete()?;
    let text = response
        .choice
        .iter()
        .filter_map(|content| match content {
            AssistantContent::Text(text) => Some(text.text.as_str()),
            _ => None,
        })
        .collect::<Vec<_>>()
        .join("\n");
    parse_completion(&text, response.usage, started.elapsed())
}

#[cfg(test)]
#[path = "tests/client.rs"]
mod tests;
