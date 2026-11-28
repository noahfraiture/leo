//! The model and vision projector shipped for each instructor-facing preset.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::model::{ModelProfile, ModelSnapshot, ProviderSnapshot, Transport};

/// One selection covers checklist preparation and the complete recording review.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ModelPreset {
    #[default]
    Standard,
    FastPreview,
}

#[derive(Clone, Copy)]
pub struct Asset {
    pub name: &'static str,
    pub bytes: u64,
    pub sha256: &'static str,
}

/// The two byte-identical artifacts that must travel together to another machine.
pub struct ModelBuild {
    pub repository: &'static str,
    pub revision: &'static str,
    pub alias: &'static str,
    pub weights: Asset,
    pub projector: Asset,
}

// Git LFS publishes sizes and hashes at /api/models/<repository>/revision/<revision>?blobs=true.
const STANDARD: ModelBuild = ModelBuild {
    repository: "unsloth/Qwen3.8-27B-GGUF",
    revision: "4af51b3542f775b0a8e4b310bfb3f17e01c306c9",
    alias: "qwen3.8-27b-ud-q4_k_m@4af51b3542f7",
    weights: Asset {
        name: "Qwen3.8-27B-UD-Q4_K_M.gguf",
        bytes: 16_564_259_744,
        sha256: "1bce504dfecd84153666928a41d8a66706f0158d3a317bc5196b72819d7dc529",
    },
    projector: Asset {
        name: "mmproj-F16.gguf",
        bytes: 927_607_488,
        sha256: "cbb841a9ee0636b2ec172f5bb8df2ea8dfeb01e90fe7c6126581d662a0b4e43e",
    },
};

const PREVIEW: ModelBuild = ModelBuild {
    repository: "unsloth/Qwen3.5-4B-GGUF",
    revision: "e87f176479d0855a907a41277aca2f8ee7a09523",
    alias: "qwen3.5-4b-q4_k_m@e87f176479d0",
    weights: Asset {
        name: "Qwen3.5-4B-Q4_K_M.gguf",
        bytes: 2_740_937_888,
        sha256: "00fe7986ff5f6b463e62455821146049db6f9313603938a70800d1fb69ef11a4",
    },
    projector: Asset {
        name: "mmproj-F16.gguf",
        bytes: 672_423_616,
        sha256: "cd88edcf8d031894960bb0c9c5b9b7e1fea6ebee02b9f7ce925a00d12891f864",
    },
};

pub fn build(preset: ModelPreset) -> &'static ModelBuild {
    match preset {
        ModelPreset::Standard => &STANDARD,
        ModelPreset::FastPreview => &PREVIEW,
    }
}

impl ModelPreset {
    pub const ALL: [Self; 2] = [Self::Standard, Self::FastPreview];
    pub const PROVIDER_ID: &'static str = "leo-local";
    /// Stable destination saved in runs, independent of the operating system's loopback port.
    pub const LOCAL_URL: &'static str = "leo://local";

    pub fn label(self) -> &'static str {
        match self {
            Self::Standard => "Standard",
            Self::FastPreview => "Fast preview",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::FastPreview => "fast-preview",
        }
    }

    /// Exact identifier advertised by the bundled server and frozen with every run.
    pub fn served_model(self) -> &'static str {
        build(self).alias
    }

    pub fn download_bytes(self) -> u64 {
        let build = build(self);
        build.weights.bytes + build.projector.bytes
    }

    /// Estimated memory for the loaded model, vision encoder and request context.
    pub fn memory_mib(self) -> u32 {
        match self {
            Self::Standard => 28 * 1024,
            Self::FastPreview => 10 * 1024,
        }
    }

    /// Place the original weight and projector filenames here for an offline installation.
    pub fn directory(self, cache_root: &Path) -> PathBuf {
        cache_root.join(self.id()).join(build(self).revision)
    }

    /// Capture a portable model identity. The server receives a fresh loopback port at startup.
    pub fn snapshot(self) -> ModelSnapshot {
        ModelSnapshot {
            profile: ModelProfile {
                id: self.id().into(),
                name: self.label().into(),
                provider_id: Self::PROVIDER_ID.into(),
                model: self.served_model().into(),
                memory_cost_mib: self.memory_mib(),
                image_limit: 32,
                max_output_tokens: Some(12_000),
                reasoning_effort: None,
            },
            provider: ProviderSnapshot {
                id: Self::PROVIDER_ID.into(),
                name: "Leo local runtime".into(),
                base_url: Self::LOCAL_URL.into(),
                transport: Transport::ChatCompletions,
            },
        }
    }

    /// Resolve only a recognized frozen build. A later default cannot take over a paused run.
    pub fn from_snapshot(snapshot: &ModelSnapshot) -> Option<Self> {
        if snapshot.provider.id != Self::PROVIDER_ID
            || snapshot.profile.provider_id != Self::PROVIDER_ID
            || snapshot.provider.base_url != Self::LOCAL_URL
            || snapshot.provider.transport != Transport::ChatCompletions
        {
            return None;
        }
        Self::ALL.into_iter().find(|preset| {
            snapshot.profile.id == preset.id() && snapshot.profile.model == preset.served_model()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resume_recognizes_the_exact_frozen_build_across_preset_changes() {
        for preset in ModelPreset::ALL {
            let mut snapshot = preset.snapshot();
            assert_eq!(ModelPreset::from_snapshot(&snapshot), Some(preset));
            snapshot.profile.model = "same-preset-at-a-different-revision".into();
            assert_eq!(ModelPreset::from_snapshot(&snapshot), None);
        }
    }
}
