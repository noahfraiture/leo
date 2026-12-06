//! Stream one managed inference request. llama.cpp reports prompt progress before the first
//! generated token and reports reasoning separately from the final answer.

use std::{future::Future, time::Duration};

use eventsource_stream::{Event, Eventsource};
use futures_util::{Stream, StreamExt};
use rig_core::{
    completion::{CompletionRequest, GetTokenUsage, Usage},
    providers::openai,
};
use serde::Deserialize;
use tokio::time::Instant;

use super::{Completion, Error, ProviderConnection, Result, request::parse_completion};

/// Authenticated loopback connection to the process owned by the desktop.
pub struct LocalClient {
    http: reqwest::Client,
    endpoint: String,
    key: String,
    model: String,
}

impl LocalClient {
    pub fn new(provider: &ProviderConnection, model: &str) -> Result<Self> {
        // Never forward private frames or access tokens to a proxy or redirect target.
        let http = reqwest::Client::builder()
            .no_proxy()
            .redirect(reqwest::redirect::Policy::none())
            .build()
            .map_err(|_| Error::ClientConfiguration)?;
        Ok(Self {
            http,
            endpoint: format!(
                "{}/chat/completions",
                provider.base_url.trim().trim_end_matches('/')
            ),
            key: provider.api_key.clone(),
            model: model.into(),
        })
    }

    pub async fn complete<T: serde::de::DeserializeOwned>(
        &self,
        mut request: CompletionRequest,
        idle_timeout: Duration,
    ) -> Result<Completion<T>> {
        // The standard Rig stream omits the prompt counters and the provider's finish reason.
        // Keep its wire conversion for the exact same schema, image messages and output budget.
        let params = request
            .additional_params
            .get_or_insert_with(|| serde_json::json!({}));
        params["stream"] = true.into();
        params["stream_options"] = serde_json::json!({"include_usage": true});
        params["return_progress"] = true.into();
        params["timings_per_token"] = true.into();
        let body = openai::completion::CompletionRequest::try_from((self.model.clone(), request))?;
        let send = self
            .http
            .post(&self.endpoint)
            .bearer_auth(&self.key)
            .json(&body);
        let progress = Progress::new();
        let response = progress
            .wait(idle_timeout, send.send())
            .await?
            .map_err(|_| Error::RequestFailed)?;
        if !response.status().is_success() {
            return Err(Error::ProviderStatus {
                status: response.status().as_u16(),
            });
        }
        read_completion(
            response.bytes_stream().eventsource(),
            progress,
            idle_timeout,
        )
        .await
    }
}

#[derive(Deserialize)]
struct Chunk {
    choices: Vec<Choice>,
    prompt_progress: Option<PromptProgress>,
    timings: Option<Timings>,
    // Some servers stream partial usage counters before their complete final usage report.
    usage: Option<serde_json::Value>,
}

#[derive(Deserialize)]
struct PromptProgress {
    processed: Option<u64>,
}

#[derive(Deserialize)]
struct Timings {
    predicted_n: Option<u64>,
}

#[derive(Deserialize)]
struct Choice {
    index: usize,
    delta: Delta,
    finish_reason: Option<String>,
}

#[derive(Deserialize)]
struct Delta {
    content: Option<String>,
    reasoning_content: Option<String>,
}

/// Monotonic counters from this request only. SSE pings and repeated snapshots give no extension.
struct Progress {
    started: Instant,
    last: Instant,
    stage: &'static str,
    prompt_tokens: Option<u64>,
    generated_tokens: Option<u64>,
}

impl Progress {
    fn new() -> Self {
        let started = Instant::now();
        Self {
            started,
            last: started,
            stage: "waiting for the model",
            prompt_tokens: None,
            generated_tokens: None,
        }
    }

    fn observe(&mut self, chunk: &Chunk, delta: Option<&Delta>) {
        let processed = chunk.prompt_progress.as_ref().and_then(|p| p.processed);
        let generated = chunk
            .timings
            .as_ref()
            .and_then(|t| t.predicted_n)
            .or_else(|| chunk.usage.as_ref()?.get("completion_tokens")?.as_u64());
        let has_reasoning = delta
            .and_then(|d| d.reasoning_content.as_deref())
            .is_some_and(|s| !s.is_empty());
        let has_text = delta
            .and_then(|d| d.content.as_deref())
            .is_some_and(|s| !s.is_empty());
        if has_text || has_reasoning || generated.unwrap_or(0) > self.generated_tokens.unwrap_or(0)
        {
            self.stage = if has_reasoning {
                "generating reasoning"
            } else {
                "generating output"
            };
            self.last = Instant::now();
        } else if processed.unwrap_or(0) > self.prompt_tokens.unwrap_or(0) {
            self.stage = "processing the prompt";
            self.last = Instant::now();
        }
        self.prompt_tokens = self.prompt_tokens.max(processed);
        self.generated_tokens = self.generated_tokens.max(generated);
    }

    async fn wait<F: Future>(&self, idle_timeout: Duration, operation: F) -> Result<F::Output> {
        let remaining = idle_timeout.saturating_sub(self.last.elapsed());
        if !remaining.is_zero()
            && let Ok(value) = tokio::time::timeout(remaining, operation).await
        {
            return Ok(value);
        }
        Err(Error::Stalled {
            stage: self.stage,
            last_progress_secs: self.last.duration_since(self.started).as_secs(),
            idle_secs: self.last.elapsed().as_secs(),
            prompt_tokens: self.prompt_tokens,
            generated_tokens: self.generated_tokens,
        })
    }
}

async fn read_completion<T: serde::de::DeserializeOwned, E>(
    events: impl Stream<Item = std::result::Result<Event, E>>,
    mut progress: Progress,
    idle_timeout: Duration,
) -> Result<Completion<T>> {
    let mut events = std::pin::pin!(events);
    let mut answer = String::new();
    let mut usage = Usage::default();
    let mut stopped = false;
    loop {
        let event = progress
            .wait(idle_timeout, events.next())
            .await?
            .ok_or(Error::IncompleteResponse)?
            .map_err(|_| Error::RequestFailed)?;
        if event.data == "[DONE]" {
            if !stopped {
                return Err(Error::IncompleteResponse);
            }
            return parse_completion(&answer, usage, progress.started.elapsed());
        }
        // Do not persist or expose reasoning, provider error bodies, or partial answers.
        let chunk: Chunk = serde_json::from_str(&event.data).map_err(|_| Error::RequestFailed)?;
        let choice = chunk.choices.iter().find(|choice| choice.index == 0);
        progress.observe(&chunk, choice.map(|c| &c.delta));
        if let Some(choice) = choice {
            if let Some(text) = &choice.delta.content {
                answer.push_str(text);
            }
            if let Some(reason) = &choice.finish_reason {
                super::client::chat_finish_reason(Some(reason))?;
                stopped = true;
            }
        }
        if let Some(counts) = chunk
            .usage
            .and_then(|raw| serde_json::from_value::<openai::completion::Usage>(raw).ok())
        {
            usage = counts.token_usage();
        }
    }
}

#[cfg(test)]
#[path = "tests/local.rs"]
mod tests;
