/// Configuration and operational failures. These are never candidate assessments.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("model configuration field {0} must not be blank")]
    BlankField(&'static str),
    #[error(
        "provider endpoint must be an HTTP(S) base URL without credentials, query, or fragment"
    )]
    InvalidEndpoint,
    #[error("selected provider connection is missing or has a duplicate identifier")]
    UnknownProvider,
    #[error("model profile belongs to a different provider connection")]
    ProviderMismatch,
    #[error("the saved local model does not match a known runtime preset")]
    UnknownLocalModel,
    #[error("model image and optional output-token limits must be positive")]
    InvalidModelLimits,
    #[error("request exceeds the selected model's image or output-token limit")]
    RequestExceedsModelLimits,
    #[error("concurrency and timeout must be positive and the memory budget cannot exceed 48 GiB")]
    InvalidExecutionPolicy,
    #[error("one selected model exceeds the configured memory budget")]
    ModelExceedsMemoryBudget,
    #[error("model images must have unique nonblank identifiers and nonempty bytes")]
    InvalidImage,
    #[error(
        "model request requires instructions, content, a positive timeout, and positive token limits"
    )]
    InvalidRequest,
    #[error("could not create the configured model client")]
    ClientConfiguration,
    #[error("model request timed out")]
    Timeout,
    #[error(
        "local model stalled while {stage}. Last progress {last_progress_secs}s into the request. Paused after {idle_secs}s without progress. Prompt tokens processed {}. Generated tokens {}.", reported_count(.prompt_tokens), reported_count(.generated_tokens)
    )]
    Stalled {
        stage: &'static str,
        last_progress_secs: u64,
        idle_secs: u64,
        prompt_tokens: Option<u64>,
        generated_tokens: Option<u64>,
    },
    #[error("model request failed; check the configured endpoint, transport, and model")]
    RequestFailed,
    #[error(
        "model provider rejected the request (HTTP {status}); check the connection and model settings"
    )]
    ProviderStatus { status: u16 },
    #[error("model provider stopped at its output-token limit before completing the response")]
    OutputLimitReached,
    #[error("model provider reported an unfinished response; no structured result was accepted")]
    IncompleteResponse,
    #[error("model response contained no text")]
    MissingText,
    #[error(
        "model response did not match the expected JSON structure (line {line}, column {column})"
    )]
    InvalidResponse { line: usize, column: usize },
}

/// Result returned by model configuration and completion operations.
pub type Result<T> = std::result::Result<T, Error>;

impl From<rig_core::completion::CompletionError> for Error {
    fn from(error: rig_core::completion::CompletionError) -> Self {
        // Provider messages and error sources can echo request payloads or credentials.
        match error.provider_response_status() {
            Some(status) => Self::ProviderStatus {
                status: status.as_u16(),
            },
            None => Self::RequestFailed,
        }
    }
}

fn reported_count(value: &Option<u64>) -> String {
    value.map_or_else(|| "unavailable".to_owned(), |count| count.to_string())
}
