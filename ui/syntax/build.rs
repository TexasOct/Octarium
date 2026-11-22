//! Embed all bundled syntax assets; runtime imports remain a separate registry.
use std::{
    collections::BTreeSet,
    env, fs,
    path::{Path, PathBuf},
};

fn collect(directory: &Path, extension: &str, files: &mut Vec<PathBuf>) {
    println!("cargo:rerun-if-changed={}", directory.display());
    let mut entries: Vec<_> = fs::read_dir(directory)
        .unwrap_or_else(|error| panic!("{}: {error}", directory.display()))
        .map(|entry| entry.expect("reading bundled resource entry"))
        .collect();
    entries.sort_by_key(|entry| entry.file_name());
    for entry in entries {
        let path = entry.path();
        let kind = entry.file_type().expect("reading bundled resource type");
        assert!(
            !kind.is_symlink(),
            "bundled resource symlink: {}",
            path.display()
        );
        if kind.is_dir() {
            collect(&path, extension, files);
        } else if kind.is_file() && path.extension().is_some_and(|ext| ext == extension) {
            println!("cargo:rerun-if-changed={}", path.display());
            files.push(path);
        }
    }
}

fn main() {
    const ASSET_ROOT: &str = "../../assets/syntax";
    let root = Path::new(ASSET_ROOT);
    let mut grammars = Vec::new();
    let mut themes = Vec::new();
    collect(&root.join("grammars"), "sublime-syntax", &mut grammars);
    collect(&root.join("themes"), "tmTheme", &mut themes);

    let mut generated = String::from("const GRAMMARS: &[(&str, &str)] = &[\n");
    for path in grammars {
        let relative = path
            .strip_prefix(root.join("grammars"))
            .expect("grammar root");
        let name = relative
            .to_str()
            .expect("UTF-8 grammar path")
            .replace('\\', "/");
        let include = format!("/{ASSET_ROOT}/grammars/{name}");
        generated.push_str(&format!(
            "    ({name:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {include:?}))),\n"
        ));
    }
    generated.push_str("];\nconst THEMES: &[(&str, &str)] = &[\n");
    let mut ids = BTreeSet::new();
    for path in themes {
        let stem = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .expect("UTF-8 theme filename");
        let id = format!("builtin:{stem}");
        assert!(ids.insert(id.clone()), "duplicate bundled theme ID: {id}");
        let relative = path
            .strip_prefix(root.join("themes"))
            .expect("theme root")
            .to_str()
            .expect("UTF-8 theme path")
            .replace('\\', "/");
        let include = format!("/{ASSET_ROOT}/themes/{relative}");
        generated.push_str(&format!(
            "    ({id:?}, include_str!(concat!(env!(\"CARGO_MANIFEST_DIR\"), {include:?}))),\n"
        ));
    }
    generated.push_str("];\n");
    let output = PathBuf::from(env::var_os("OUT_DIR").expect("Cargo OUT_DIR"));
    fs::write(output.join("bundled_syntax.rs"), generated)
        .expect("write bundled resource manifest");
}
