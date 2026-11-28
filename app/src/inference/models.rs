//! Connects each instructor task to its saved preset. Only the desktop test launcher can inject a provider.
use super::InferenceLease;
use backend::{
    analysis::EvidencePolicy,
    model::{ExecutionPolicy, ModelSnapshot, ProviderConnection},
    runtime::{ManagedRuntime, ModelPreset, RuntimeStatus},
};
use std::{path::PathBuf, sync::Arc};

/// The model and request limits frozen together when a recording analysis starts.
#[derive(Clone)]
pub struct ModelConfiguration {
    pub model: ModelSnapshot,
    pub execution: ExecutionPolicy,
    pub evidence: EvidencePolicy,
}

/// One process owner shared across checklist preparation and recording analysis.
#[derive(Clone)]
pub enum DesktopModels {
    Local(Arc<ManagedRuntime>),
    #[cfg(feature = "desktop-e2e")]
    Fixture(Arc<(ModelConfiguration, ProviderConnection)>),
}

impl DesktopModels {
    pub fn local(root: PathBuf) -> Self {
        Self::Local(Arc::new(ManagedRuntime::new(root)))
    }

    pub fn configuration(&self, preset: ModelPreset) -> ModelConfiguration {
        #[cfg(feature = "desktop-e2e")]
        if let Self::Fixture(fixture) = self {
            return fixture.0.clone();
        }
        ModelConfiguration {
            model: preset.snapshot(),
            execution: ExecutionPolicy {
                memory_budget_mib: preset.memory_mib(),
                max_concurrent_jobs: 1,
                request_timeout_seconds: 900,
                ..Default::default()
            },
            evidence: EvidencePolicy {
                max_window_span_ms: 30_000,
                overlap_frame_sets: 2,
                ..Default::default()
            },
        }
    }

    /// Open exactly the model recorded in the run, even after the instructor changes Settings.
    pub async fn connect(
        &self,
        snapshot: &ModelSnapshot,
        lease: &InferenceLease,
    ) -> Result<ProviderConnection, String> {
        let runtime = match self {
            Self::Local(runtime) => runtime,
            #[cfg(feature = "desktop-e2e")]
            Self::Fixture(fixture) => {
                return (fixture.0.model == *snapshot)
                    .then(|| fixture.1.clone())
                    .ok_or_else(|| "The saved test model differs from the active fixture.".into());
            }
        };
        let preset = ModelPreset::from_snapshot(snapshot).ok_or_else(||
            "The model used for this run is unavailable. Start a new analysis to use the current preset.".to_string()
        )?;
        let result = runtime
            .provider(preset, |status| {
                let label = preset.label();
                lease.set_detail(Some(match status {
                    RuntimeStatus::Preparing => format!("Preparing {label}"),
                    RuntimeStatus::Downloading { completed, total } => {
                        let percent = completed
                            .saturating_mul(100)
                            .checked_div(total)
                            .unwrap_or_default();
                        format!("Downloading {label} · {percent}%")
                    }
                    RuntimeStatus::Loading => format!("Loading {label}"),
                }));
            })
            .await;
        lease.set_detail(None);
        result.map_err(|error| error.to_string())
    }

    pub fn shutdown(&self) {
        match self {
            Self::Local(runtime) => runtime.shutdown(),
            #[cfg(feature = "desktop-e2e")]
            Self::Fixture(_) => {}
        }
    }
}
