use backend::model::{ModelProfile, ModelSet, ProviderConnection};
use dioxus::prelude::*;

use crate::{settings::WorkflowSettings, views::SettingsPageState};

pub fn connection<'a>(
    workflow: &'a mut WorkflowSettings,
    id: &str,
) -> Option<&'a mut ProviderConnection> {
    workflow.providers.iter_mut().find(|item| item.id == id)
}

pub fn model<'a>(workflow: &'a mut WorkflowSettings, id: &str) -> Option<&'a mut ModelProfile> {
    workflow.models.iter_mut().find(|item| item.id == id)
}

pub fn model_set<'a>(workflow: &'a mut WorkflowSettings, id: &str) -> Option<&'a mut ModelSet> {
    workflow.model_sets.iter_mut().find(|item| item.id == id)
}

/// Resolve the row when a native event arrives. An event from a removed row is harmless.
pub fn edit_row<T: 'static, V: 'static>(
    mut state: Signal<SettingsPageState>,
    id: &str,
    find: for<'a> fn(&'a mut WorkflowSettings, &str) -> Option<&'a mut T>,
    apply: impl Fn(&mut T, V) + 'static,
) -> impl FnMut(V) + 'static {
    let id = id.to_owned();
    move |value| {
        if let Some(row) = find(&mut state.write().draft.workflow, &id) {
            apply(row, value);
        }
    }
}
