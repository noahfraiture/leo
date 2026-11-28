//! Native local-file selection for exercise instructional material.
use std::path::PathBuf;

use dioxus::prelude::*;

/// Self-contained containers supported by the demonstration importer.
pub const VIDEO_FORMATS: &str = ".mp4,.m4v,.mov,.mkv,.webm,.avi";

/// Clear the native chooser after selection so choosing the same file again emits a change.
#[component]
pub fn AssetPicker(
    id: &'static str,
    label: &'static str,
    accept: &'static str,
    disabled: bool,
    on_select: EventHandler<PathBuf>,
) -> Element {
    let mut generation = use_signal(|| 0u64);
    rsx! {
        for version in [generation()] {
            label { key: "{version}", class: "btn btn-outline btn-sm relative focus-within:outline", class: if disabled { "btn-disabled" },
                "{label}"
                input { id, r#type: "file", accept, disabled, aria_label: label,
                    class: "absolute inset-0 w-full cursor-pointer opacity-0",
                    onchange: move |event| {
                        if let Some(file) = event.files().into_iter().next() {
                            on_select.call(file.path());
                        }
                        generation.set(version.wrapping_add(1));
                    }
                }
            }
        }
    }
}
