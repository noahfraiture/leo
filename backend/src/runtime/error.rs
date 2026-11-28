use std::{io, path::PathBuf};

/// Model installation failures leave completed assets available for subsequent attempts.
#[derive(Debug, thiserror::Error)]
pub enum AssetError {
    #[error("Local model storage returned an error ({0}).")]
    Storage(#[from] io::Error),
    #[error("Model file verification stopped ({0}).")]
    Worker(#[from] tokio::task::JoinError),
    #[error(
        "Could not download {name} ({source}). Retry or copy the model files into {directory}."
    )]
    Download {
        name: &'static str,
        directory: PathBuf,
        #[source]
        source: reqwest::Error,
    },
    #[error("The download of {0} did not match its pinned size or SHA-256. Retry the download.")]
    Integrity(&'static str),
    #[error(
        "The model needs {needed_gib:.1} GiB of free space in {directory}, which has {available_gib:.1} GiB available."
    )]
    Space {
        directory: PathBuf,
        needed_gib: f64,
        available_gib: f64,
    },
}

/// Failures preparing or starting the private local inference service.
#[derive(Debug, thiserror::Error)]
pub enum ServerError {
    #[error(transparent)]
    Assets(#[from] AssetError),
    #[error(
        "Leo's bundled model runtime is missing. Reinstall the application or run 'just runtime' in a development checkout."
    )]
    MissingRuntime,
    #[error("The local model runtime is shutting down.")]
    ShuttingDown,
    #[error("Could not start the local model runtime: {0}")]
    Process(#[from] io::Error),
    #[error(
        "The local model runtime exited during startup{0}. Check available memory or try Fast preview."
    )]
    Exited(String),
    #[error("The local model took too long to load. Check available memory or try Fast preview.")]
    LoadTimeout,
    #[error("The local model runtime did not confirm the selected model.")]
    UnverifiedModel,
}
