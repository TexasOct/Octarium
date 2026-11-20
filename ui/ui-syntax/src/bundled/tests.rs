use std::path::{Path, PathBuf};

use super::*;

fn resource_paths(root: &Path, extension: &str) -> Vec<PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(root).unwrap() {
        let entry = entry.unwrap();
        if entry.file_type().unwrap().is_dir() {
            files.extend(resource_paths(&entry.path(), extension));
        } else if entry.path().extension().is_some_and(|ext| ext == extension) {
            files.push(entry.path());
        }
    }
    files.sort();
    files
}

#[test]
fn generated_manifest_embeds_every_production_resource_and_no_fixtures() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/syntax");
    let grammar_root = root.join("grammars");
    let files = resource_paths(&grammar_root, "sublime-syntax");
    assert_eq!(GRAMMARS.len(), files.len());
    for path in files {
        let name = path
            .strip_prefix(&grammar_root)
            .unwrap()
            .to_str()
            .unwrap()
            .replace('\\', "/");
        let (_, embedded) = GRAMMARS.iter().find(|(entry, _)| *entry == name).unwrap();
        assert_eq!(*embedded, std::fs::read_to_string(&path).unwrap(), "{name}");
    }
    assert!(!GRAMMARS.iter().any(|(name, _)| name.contains("GraphQL")));
    let files = resource_paths(&root.join("themes"), "tmTheme");
    assert_eq!(THEMES.len(), files.len());
    for path in files {
        let id = format!("builtin:{}", path.file_stem().unwrap().to_str().unwrap());
        let (_, embedded) = THEMES.iter().find(|(entry, _)| *entry == id).unwrap();
        assert_eq!(*embedded, std::fs::read_to_string(&path).unwrap(), "{id}");
    }
}
