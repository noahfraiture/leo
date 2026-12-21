use super::{super::state::SettingsField, SaveOutcome, begin_save, save_outcome};
use crate::{
    settings::{Settings, SettingsStore},
    views::SettingsPageState,
};
use backend::runtime::ModelPreset;

#[test]
fn valid_draft_begins_save() {
    let mut page = SettingsPageState::new(Settings::default());
    assert!(begin_save(&mut page).is_some());
    assert!(page.field_errors.is_empty());
    assert!(page.saving);
}

#[test]
fn an_in_flight_settings_save_cannot_be_submitted_twice() {
    let mut page = SettingsPageState::new(Settings::default());
    begin_save(&mut page).unwrap();
    assert!(begin_save(&mut page).is_none());
    page.finish_save(page.draft.clone(), SaveOutcome::Applied);
    assert!(begin_save(&mut page).is_some());
}

#[test]
fn failed_begin_save_selects_the_first_camera_with_an_error() {
    let mut page = SettingsPageState::new(Settings::default());
    page.add_camera().unwrap();
    page.add_camera().unwrap();
    page.draft.cameras[0].rtsp_url = "rtsp://camera-one.example/stream".into();
    page.draft.cameras[1].rtsp_url = "http://wrong".into();
    page.selected_camera_id = Some(1);

    assert!(begin_save(&mut page).is_none());
    assert!(!page.saving);

    assert_eq!(page.selected_camera_id, Some(2));
    assert!(
        page.field_errors
            .contains_key(&SettingsField::CameraRtspUrl(2))
    );
}

#[test]
fn repairing_participation_requires_restart_even_when_the_fallback_is_saved() {
    let root = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(root.path().join("settings.json"), root.path().join("data"));
    let mut active = store.resolve(Settings::default()).unwrap();
    active.participation_error = Some("Invalid initial participation".into());
    assert_eq!(
        save_outcome(Some(&active), &active.settings),
        SaveOutcome::RestartRequired
    );
}

#[test]
fn preset_applies_on_save_while_other_runtime_changes_require_restart() {
    let root = tempfile::tempdir().unwrap();
    let store = SettingsStore::new(root.path().join("settings.json"), root.path().join("data"));
    let active = store.resolve(Settings::default()).unwrap();
    let mut edits = active.settings.clone();
    edits.workflow.preset = ModelPreset::FastPreview;
    assert_eq!(save_outcome(Some(&active), &edits), SaveOutcome::Applied);
    edits.recorder_timeout_secs += 1;
    assert_eq!(
        save_outcome(Some(&active), &edits),
        SaveOutcome::RestartRequired
    );
    assert_eq!(
        save_outcome(None, &Settings::default()),
        SaveOutcome::RestartRequired
    );
}
