//! Provider configuration, structured model requests, and run policy.

mod client;
mod configuration;
mod error;
mod local;
mod policy;
mod request;

pub use client::ModelClient;
pub use configuration::{
    ModelProfile, ModelSnapshot, ProviderConnection, ProviderSnapshot, Transport,
};
pub use error::{Error, Result};
pub use policy::ExecutionPolicy;
pub use request::{
    Completion, ImageFormat, ImageRole, JobRole, StructuredImage, StructuredJob, TokenUsage,
};
