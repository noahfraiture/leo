use super::*;
use crate::settings::Settings;

#[test]
fn camera_ids_remain_monotonic_after_removing_the_selected_camera() {
    let mut state = SettingsPageState::new(Settings::default());
    assert_eq!(state.add_camera(), Some(1));
    state.remove_selected_camera();
    assert_eq!(state.add_camera(), Some(2));
}

#[test]
fn exhausted_camera_ids_leave_the_settings_draft_unchanged() {
    let settings = Settings {
        next_camera_id: u32::MAX,
        ..Settings::default()
    };
    settings.validate_recording().unwrap();
    let mut state = SettingsPageState::new(settings);
    let original = state.draft.clone();

    assert!(state.add_camera().is_none());

    assert!(state.draft == original);
    assert!(
        state
            .save_error
            .as_deref()
            .is_some_and(|message| message.contains("exhausted"))
    );
}

#[test]
fn removing_a_camera_clears_only_its_field_errors() {
    let mut state = SettingsPageState::new(Settings::default());
    state.add_camera().unwrap();
    let removed_id = state.add_camera().unwrap();
    for field in [
        SettingsField::CameraName(removed_id),
        SettingsField::CameraRtspUrl(removed_id),
    ] {
        state.field_errors.insert(field, "invalid".into());
    }
    state
        .field_errors
        .insert(SettingsField::CameraName(1), "keep".into());

    state.remove_selected_camera();

    assert!(
        state
            .field_errors
            .contains_key(&SettingsField::CameraName(1))
    );
    assert!(!state.field_errors.keys().any(|field| matches!(
        field,
        SettingsField::CameraName(id)
            | SettingsField::CameraRtspUrl(id)
            if *id == removed_id
    )));
}

#[test]
fn draft_conversion_reports_camera_and_numeric_fields() {
    let mut state = SettingsPageState::new(Settings::default());
    state.add_camera().unwrap();
    state.draft.cameras[0].rtsp_url = "http://wrong".into();
    state.draft.recorder_timeout_secs.clear();
    let errors = match state.submission() {
        Err(errors) => errors,
        Ok(_) => panic!("invalid draft should not produce settings"),
    };
    assert!(errors.contains_key(&SettingsField::CameraRtspUrl(1)));
    assert!(errors.contains_key(&SettingsField::RecorderTimeout));
}

#[test]
fn the_effective_preset_tracks_the_finished_save_while_later_edits_remain_in_the_draft() {
    let mut page = SettingsPageState::new(Settings::default());
    page.draft.workflow.preset = ModelPreset::FastPreview;
    assert_eq!(page.saved_preset(), Some(ModelPreset::Standard));
    let submitted = page.draft.clone();
    page.draft.workflow.preset = ModelPreset::Standard;

    page.finish_save(submitted.clone(), SaveOutcome::Applied);

    assert_eq!(page.saved_preset(), Some(ModelPreset::FastPreview));
    assert_eq!(page.draft.workflow.preset, ModelPreset::Standard);
    assert!(page.has_unsaved_changes());
    page.draft = submitted;
    assert!(!page.has_unsaved_changes());
}

#[test]
fn repairing_an_invalid_preset_enables_model_work_only_after_the_save_succeeds() {
    let mut page = SettingsPageState::new(Settings::default());
    page.preset_error = Some("Invalid saved preset".into());
    page.draft.workflow.preset = ModelPreset::FastPreview;
    assert_eq!(page.saved_preset(), None);

    page.finish_save(page.draft.clone(), SaveOutcome::Applied);

    assert_eq!(page.saved_preset(), Some(ModelPreset::FastPreview));
    assert!(page.preset_error.is_none());
}
