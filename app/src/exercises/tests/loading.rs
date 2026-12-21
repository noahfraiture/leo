use super::load_editor;
use backend::exercise::{Criterion, ExerciseStore};

#[test]
fn a_damaged_publication_requires_a_matching_republication_before_reuse() {
    let temporary = tempfile::tempdir().unwrap();
    let store = ExerciseStore::new(temporary.path().join("exercises"));
    let mut draft = store.create_draft("Repairable configuration").unwrap();
    draft.checklist.criteria.push(Criterion {
        id: uuid::Uuid::new_v4(),
        title: String::new(),
        text: "Place the item in the case".into(),
    });
    let mut draft = store.save_draft(&draft).unwrap();
    store.publish_revision(&draft).unwrap();
    draft.checklist.criteria[0].text = "Place both items in the case".into();
    let draft = store.save_draft(&draft).unwrap();
    let revision = store.publish_revision(&draft).unwrap();
    let revision_path = store
        .root
        .join(draft.id.to_string())
        .join("revisions")
        .join(format!("{}.json", revision.id));
    std::fs::write(&revision_path, b"damaged revision").unwrap();

    // Never silently grade against the older checklist if the latest publication is damaged.
    let editor = load_editor(&store, draft.clone());

    assert_eq!(editor.draft, draft);
    assert_eq!(editor.saved, draft);
    assert!(editor.published.is_none());
    assert!(
        editor
            .storage_error
            .unwrap()
            .contains("Saved publications could not load")
    );
    let saved = store.save_draft(&draft).unwrap();
    let replacement = store.publish_revision(&saved).unwrap();
    let reopened = load_editor(&store, store.load_draft(draft.id).unwrap());
    assert_eq!(reopened.published, Some(replacement));
    assert!(
        reopened
            .storage_error
            .unwrap()
            .contains("current publication is available")
    );
    assert!(store.revisions(draft.id).is_err());
    assert_eq!(std::fs::read(revision_path).unwrap(), b"damaged revision");
}
