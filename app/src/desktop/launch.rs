use dioxus::desktop::{Config, WindowBuilder, tao::event::Event};

use super::{
    bootstrap::{Bootstrap, DesktopRuntime, Startup, prepare},
    shell::App,
};
use crate::{inference::DesktopModels, preview::PreviewAddresses, settings::SettingsStore};

/// Launches the production desktop app from the platform settings location.
pub fn launch() {
    let store = SettingsStore::platform();
    let models = DesktopModels::local(store.default_data_root.join("models"));
    launch_with_store(store, models, PreviewAddresses::DESKTOP);
}

/// Launches the desktop shell with an explicit settings store.
pub fn launch_with_store(
    store: SettingsStore,
    models: DesktopModels,
    preview_addresses: PreviewAddresses,
) {
    let Startup {
        bootstrap,
        settings,
        runtime,
    } = prepare(store, preview_addresses);
    let desktop = desktop_config(runtime, models.clone());
    let launcher = dioxus::LaunchBuilder::desktop();
    let launcher = match &bootstrap {
        Bootstrap::Ready {
            config,
            preview,
            recorder,
            operator,
        } => launcher
            .with_context(config.as_ref().clone())
            .with_context(preview.clone())
            .with_context(recorder.clone())
            .with_context(operator.clone()),
        Bootstrap::SetupRequired | Bootstrap::Failed { .. } => launcher,
    };
    launcher
        .with_context(models)
        .with_context(settings)
        .with_context(bootstrap)
        .with_cfg(desktop)
        .launch(App);
}

fn desktop_config(mut runtime: DesktopRuntime, models: DesktopModels) -> Config {
    Config::new()
        .with_window(
            WindowBuilder::new()
                .with_title("Leo")
                .with_always_on_top(false),
        )
        .with_custom_event_handler(move |event, _| {
            if matches!(event, Event::LoopDestroyed) {
                models.shutdown();
                runtime.shutdown();
            }
        })
}
