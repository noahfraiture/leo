use serde::{Deserialize, Serialize};

use super::{Error, ModelSnapshot, ProviderConnection, Result};
use crate::runtime::ModelPreset;

/// Request limits captured with the model for the lifetime of a recording analysis.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ExecutionPolicy {
    pub memory_budget_mib: u32,
    pub max_concurrent_jobs: usize,
    /// Concurrent requests against the same physical model, including aliased profiles.
    pub max_jobs_per_model: usize,
    /// Maximum time without inference progress for local models, or total request time for external providers.
    pub request_timeout_seconds: u64,
}

impl Default for ExecutionPolicy {
    fn default() -> Self {
        Self {
            memory_budget_mib: 32 * 1024,
            max_concurrent_jobs: 4,
            max_jobs_per_model: 1,
            request_timeout_seconds: 600,
        }
    }
}

impl ExecutionPolicy {
    /// Checks the frozen model and its memory allowance before preparing the first request.
    pub fn validate_model(&self, model: &ModelSnapshot) -> Result<()> {
        if self.memory_budget_mib > 48 * 1024
            || self.max_concurrent_jobs == 0
            || self.max_jobs_per_model == 0
            || self.request_timeout_seconds == 0
        {
            return Err(Error::InvalidExecutionPolicy);
        }
        model.profile.validate()?;
        if model.profile.provider_id != model.provider.id {
            return Err(Error::ProviderMismatch);
        }
        if model.provider.id == ModelPreset::PROVIDER_ID {
            if ModelPreset::from_snapshot(model).is_none() {
                return Err(Error::UnknownLocalModel);
            }
        } else {
            // Research callers can supply a fixed HTTP endpoint as the model's saved destination.
            ProviderConnection {
                id: model.provider.id.clone(),
                name: model.provider.name.clone(),
                base_url: model.provider.base_url.clone(),
                transport: model.provider.transport,
                api_key: String::new(),
            }
            .snapshot()?;
        }
        if model.profile.memory_cost_mib > self.memory_budget_mib {
            return Err(Error::ModelExceedsMemoryBudget);
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn local_runs_require_a_known_build_and_portable_destination() {
        let mut model = ModelPreset::Standard.snapshot();
        model.provider.base_url = "http://127.0.0.1:45123/v1".into();
        assert!(matches!(
            ExecutionPolicy::default().validate_model(&model),
            Err(Error::UnknownLocalModel)
        ));
    }

    #[test]
    fn memory_and_request_limits_must_allow_the_frozen_model_to_run() {
        let model = ModelPreset::Standard.snapshot();
        let mut policy = ExecutionPolicy::default();
        assert!(policy.validate_model(&model).is_ok());
        policy.memory_budget_mib = model.profile.memory_cost_mib - 1;
        assert!(matches!(
            policy.validate_model(&model),
            Err(Error::ModelExceedsMemoryBudget)
        ));
        policy.request_timeout_seconds = 0;
        assert!(matches!(
            policy.validate_model(&model),
            Err(Error::InvalidExecutionPolicy)
        ));
    }
}
