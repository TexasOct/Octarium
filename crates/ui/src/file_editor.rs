//! Neutral action identity shared by file editor surfaces.

gpui_kit::actions!(file_editor, [SaveActiveFile]);

#[cfg(test)]
mod tests {
    use super::SaveActiveFile;
    use gpui_kit::Action;

    #[test]
    fn save_action_preserves_registered_name_and_json_construction() {
        assert_eq!(
            SaveActiveFile::name_for_type(),
            "file_editor::SaveActiveFile"
        );
        let action = SaveActiveFile::build(serde_json::json!({})).unwrap();
        assert_eq!(action.name(), "file_editor::SaveActiveFile");
        assert!(action.as_any().is::<SaveActiveFile>());
        assert!(action.partial_eq(&SaveActiveFile));
        assert!(action.boxed_clone().partial_eq(&SaveActiveFile));
    }
}
