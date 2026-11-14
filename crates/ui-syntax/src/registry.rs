use std::{
    collections::BTreeMap,
    fs,
    io::{Cursor, Read},
    path::{Path, PathBuf},
    sync::{Arc, RwLock},
};

use octarium_sync::RwLockExt;
use syntect::{
    highlighting::{Theme, ThemeSet},
    parsing::{
        Scope, SyntaxDefinition, SyntaxReference, SyntaxSet, SyntaxSetBuilder,
        syntax_definition::{ContextReference, MatchOperation, Pattern},
    },
};

use super::bundled;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ResourceKind {
    Syntax,
    Theme,
    Directory,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ResourceDiagnostic {
    pub kind: ResourceKind,
    pub path: Option<PathBuf>,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanguageInfo {
    /// Stable manual language identity: the grammar's Sublime scope.
    pub id: String,
    pub name: String,
    pub extensions: Vec<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ThemeInfo {
    pub id: String,
    pub name: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ResourceStatus {
    pub syntax_revision: u64,
    pub theme_revision: u64,
    pub diagnostics: Vec<ResourceDiagnostic>,
}

pub struct Snapshot {
    pub syntaxes: Arc<SyntaxSet>,
    pub themes: BTreeMap<String, Arc<Theme>>,
    pub syntax_revision: u64,
    pub theme_revision: u64,
}

impl Snapshot {
    pub fn syntax(&self, id: &str) -> &SyntaxReference {
        let id = if id == "source.jsx" { "source.tsx" } else { id };
        Scope::new(id)
            .ok()
            .and_then(|scope| self.syntaxes.find_syntax_by_scope(scope))
            .unwrap_or_else(|| self.syntaxes.find_syntax_plain_text())
    }

    /// The canonical language ID for this accepted grammar allocation. Does no
    /// I/O: the path and first line come from the owning file resource.
    pub fn detect(&self, path: &Path, first_line: &str) -> String {
        if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| e.eq_ignore_ascii_case("jsx"))
        {
            return "source.jsx".into();
        }
        let syntaxes = &self.syntaxes;
        // Preserve case-sensitive upstream extensions before Syntect's
        // case-insensitive fallback: .c/.C and .m/.M name different languages.
        // Search backwards so accepted external definitions retain precedence.
        let by_extension = |extension: &str| {
            syntaxes
                .syntaxes()
                .iter()
                .rev()
                .find(|syntax| syntax.file_extensions.iter().any(|ext| ext == extension))
                .or_else(|| syntaxes.find_syntax_by_extension(extension))
        };
        let syntax = path
            .file_name()
            .and_then(|name| name.to_str())
            .and_then(by_extension)
            .or_else(|| {
                path.extension()
                    .and_then(|extension| extension.to_str())
                    .and_then(by_extension)
            })
            .or_else(|| syntaxes.find_syntax_by_first_line(first_line))
            .unwrap_or_else(|| syntaxes.find_syntax_plain_text());
        syntax.scope.to_string()
    }
    pub fn theme(&self, dark: bool, selected: Option<&str>) -> (Arc<Theme>, Option<String>) {
        let fallback = if dark {
            bundled::DARK_THEME
        } else {
            bundled::LIGHT_THEME
        };
        let error = selected
            .filter(|id| !self.themes.contains_key(*id))
            .map(|id| format!("Highlight theme '{id}' is unavailable; using {fallback}"));
        let id = selected
            .filter(|id| self.themes.contains_key(*id))
            .unwrap_or(fallback);
        (self.themes[id].clone(), error)
    }
}

type Sources = BTreeMap<PathBuf, String>;
struct Accepted {
    snapshot: Arc<Snapshot>,
    syntax_sources: Option<Sources>,
    theme_sources: Option<Sources>,
    diagnostics: Vec<ResourceDiagnostic>,
}

/// Cheap thread-safe handle. Candidate I/O/parsing is explicitly background work;
/// acceptance swaps an Arc and is safe on the foreground thread.
#[derive(Clone)]
pub struct ResourceRegistry(Arc<RwLock<Accepted>>);

pub struct ReloadCandidate {
    base: (u64, u64),
    syntax: Option<Result<Arc<SyntaxSet>, String>>,
    themes: Option<Result<BTreeMap<String, Arc<Theme>>, String>>,
    syntax_sources: Option<Sources>,
    theme_sources: Option<Sources>,
    diagnostics: Vec<ResourceDiagnostic>,
}

impl ResourceRegistry {
    /// Call on a background executor at startup, then construct SyntaxResources.
    pub fn bundled() -> Result<Self, String> {
        let syntaxes = build_syntaxes(&Sources::new())?;
        let themes = build_themes(&Sources::new())?;
        Ok(Self(Arc::new(RwLock::new(Accepted {
            snapshot: Arc::new(Snapshot {
                syntaxes: Arc::new(syntaxes),
                themes,
                syntax_revision: 1,
                theme_revision: 1,
            }),
            // Bundled resources were already built from this empty user-source
            // baseline. A missing/empty import directory is not a new revision.
            syntax_sources: Some(Sources::new()),
            theme_sources: Some(Sources::new()),
            diagnostics: Vec::new(),
        }))))
    }

    pub fn snapshot(&self) -> Arc<Snapshot> {
        self.0.read_or_recover().snapshot.clone()
    }

    pub fn status(&self) -> ResourceStatus {
        let state = self.0.read_or_recover();
        ResourceStatus {
            syntax_revision: state.snapshot.syntax_revision,
            theme_revision: state.snapshot.theme_revision,
            diagnostics: state.diagnostics.clone(),
        }
    }

    /// Observe accepted parser/theme allocations without exposing mutable state.
    #[cfg(test)]
    pub fn accepted_resource_identity(&self) -> Vec<usize> {
        let snapshot = self.snapshot();
        std::iter::once(Arc::as_ptr(&snapshot.syntaxes) as usize)
            .chain(
                snapshot
                    .themes
                    .values()
                    .map(|theme| Arc::as_ptr(theme) as usize),
            )
            .collect()
    }

    pub fn languages(&self) -> Vec<LanguageInfo> {
        let snapshot = self.snapshot();
        let mut by_id = BTreeMap::new();
        for syntax in snapshot.syntaxes.syntaxes().iter().filter(|s| !s.hidden) {
            let id = syntax.scope.to_string();
            by_id.insert(
                id.clone(),
                LanguageInfo {
                    id,
                    name: syntax.name.clone(),
                    extensions: syntax.file_extensions.clone(),
                },
            );
        }
        let mut languages: Vec<_> = by_id.into_values().collect();
        languages.push(LanguageInfo {
            id: "source.jsx".into(),
            name: "JavaScript (JSX)".into(),
            extensions: vec!["jsx".into()],
        });
        languages.sort_by(|a, b| a.name.cmp(&b.name));
        languages
    }

    pub fn themes(&self) -> Vec<ThemeInfo> {
        self.snapshot()
            .themes
            .iter()
            .map(|(id, theme)| ThemeInfo {
                id: id.clone(),
                name: theme.name.clone().unwrap_or_else(|| id.clone()),
            })
            .collect()
    }

    /// Does no I/O. The path is supplied by the existing canonical file owner.
    pub fn detect(&self, path: &Path, first_line: &str) -> String {
        self.snapshot().detect(path, first_line)
    }

    pub fn prepare_reload(&self, directory: &Path, force: bool) -> ReloadCandidate {
        let state = self.0.read_or_recover();
        let base = (
            state.snapshot.syntax_revision,
            state.snapshot.theme_revision,
        );
        let old_syntax = state.syntax_sources.clone();
        let old_themes = state.theme_sources.clone();
        let retry_syntax = force
            && state
                .diagnostics
                .iter()
                .any(|d| d.kind == ResourceKind::Syntax);
        let retry_themes = force
            && state
                .diagnostics
                .iter()
                .any(|d| d.kind == ResourceKind::Theme);
        drop(state);
        let mut candidate = ReloadCandidate {
            base,
            syntax: None,
            themes: None,
            syntax_sources: None,
            theme_sources: None,
            diagnostics: Vec::new(),
        };
        let (syntax_sources, theme_sources) = match discover(directory) {
            Ok(sources) => sources,
            Err(error) => {
                candidate.diagnostics.push(ResourceDiagnostic {
                    kind: ResourceKind::Directory,
                    path: Some(directory.to_owned()),
                    message: error,
                });
                return candidate;
            }
        };
        if retry_syntax || old_syntax.as_ref() != Some(&syntax_sources) {
            candidate.syntax = Some(build_syntaxes(&syntax_sources).map(Arc::new));
            candidate.syntax_sources = Some(syntax_sources);
        }
        if retry_themes || old_themes.as_ref() != Some(&theme_sources) {
            candidate.themes = Some(build_themes(&theme_sources));
            candidate.theme_sources = Some(theme_sources);
        }
        candidate
    }

    /// Reject candidates prepared against replaced resources. Each resource kind
    /// adopts independently; an invalid syntax cannot suppress a valid theme.
    pub fn accept(&self, candidate: ReloadCandidate) -> bool {
        let mut state = self.0.write_or_recover();
        let old = state.snapshot.clone();
        if candidate.base != (old.syntax_revision, old.theme_revision) {
            return false;
        }
        let mut diagnostics = state.diagnostics.clone();
        diagnostics.retain(|d| d.kind != ResourceKind::Directory);
        diagnostics.extend(candidate.diagnostics);
        let mut syntaxes = old.syntaxes.clone();
        let mut themes = old.themes.clone();
        let mut syntax_revision = old.syntax_revision;
        let mut theme_revision = old.theme_revision;
        if let Some(result) = candidate.syntax {
            diagnostics.retain(|d| d.kind != ResourceKind::Syntax);
            state.syntax_sources = candidate.syntax_sources;
            match result {
                Ok(set) => {
                    syntaxes = set;
                    syntax_revision += 1;
                }
                Err(message) => diagnostics.push(ResourceDiagnostic {
                    kind: ResourceKind::Syntax,
                    path: None,
                    message,
                }),
            }
        }
        if let Some(result) = candidate.themes {
            diagnostics.retain(|d| d.kind != ResourceKind::Theme);
            state.theme_sources = candidate.theme_sources;
            match result {
                Ok(set) => {
                    themes = set;
                    theme_revision += 1;
                }
                Err(message) => diagnostics.push(ResourceDiagnostic {
                    kind: ResourceKind::Theme,
                    path: None,
                    message,
                }),
            }
        }
        let changed = syntax_revision != old.syntax_revision
            || theme_revision != old.theme_revision
            || diagnostics != state.diagnostics;
        state.snapshot = Arc::new(Snapshot {
            syntaxes,
            themes,
            syntax_revision,
            theme_revision,
        });
        state.diagnostics = diagnostics;
        changed
    }
}

fn build_syntaxes(sources: &Sources) -> Result<SyntaxSet, String> {
    let mut definitions = bundled::definitions()?;
    for (path, source) in sources {
        definitions.push(
            SyntaxDefinition::load_from_str(
                source,
                true,
                path.file_stem().and_then(|n| n.to_str()),
            )
            .map_err(|e| format!("{}: {e}", path.display()))?,
        );
    }
    // Validate *before* linking: Syntect's find_unlinked_contexts omits include
    // and with_prototype references and permits missing embeds to Plain Text.
    // Neither behavior is sufficient for accepting a resource update.
    for definition in &definitions {
        for (name, context) in &definition.contexts {
            for pattern in &context.patterns {
                let mut references = Vec::new();
                match pattern {
                    Pattern::Include(reference) => references.push(reference),
                    Pattern::Match(pattern) => {
                        if let MatchOperation::Push(refs) | MatchOperation::Set(refs) =
                            &pattern.operation
                        {
                            references.extend(refs);
                        }
                        references.extend(pattern.with_prototype.iter());
                    }
                }
                for reference in references {
                    if !reference_exists(reference, &definitions) {
                        return Err(format!(
                            "{} ({}) context '{name}': missing dependency {reference:?}",
                            definition.name, definition.scope
                        ));
                    }
                }
            }
        }
    }
    let mut builder = SyntaxSetBuilder::new();
    for definition in definitions {
        builder.add(definition);
    }
    let syntaxes = builder.build();
    // Public resolve() also catches unresolved local includes/prototypes which
    // find_unlinked_contexts does not inspect. No private ContextId fields or
    // non-exhaustive tuple variants are accessed.
    for definition in syntaxes.clone().into_builder().syntaxes() {
        for (name, context) in &definition.contexts {
            for pattern in &context.patterns {
                let mut references = Vec::new();
                match pattern {
                    Pattern::Include(reference) => references.push(reference),
                    Pattern::Match(pattern) => {
                        if let MatchOperation::Push(refs) | MatchOperation::Set(refs) =
                            &pattern.operation
                        {
                            references.extend(refs);
                        }
                        references.extend(pattern.with_prototype.iter());
                    }
                }
                for reference in references {
                    reference
                        .resolve(&syntaxes)
                        .map_err(|e| format!("{} context '{name}': {e}", definition.name))?;
                }
            }
        }
    }
    let unresolved = syntaxes.find_unlinked_contexts();
    if !unresolved.is_empty() {
        return Err(unresolved.into_iter().collect::<Vec<_>>().join("\n"));
    }
    Ok(syntaxes)
}

fn reference_exists(reference: &ContextReference, definitions: &[SyntaxDefinition]) -> bool {
    let (target, context) = match reference {
        ContextReference::ByScope {
            scope, sub_context, ..
        } => (
            definitions.iter().rev().find(|d| d.scope == *scope),
            sub_context.as_deref().unwrap_or("main"),
        ),
        ContextReference::File {
            name, sub_context, ..
        } => (
            definitions.iter().rev().find(|d| d.name == *name),
            sub_context.as_deref().unwrap_or("main"),
        ),
        _ => return true,
    };
    target.is_some_and(|d| d.contexts.contains_key(context))
}

fn build_themes(sources: &Sources) -> Result<BTreeMap<String, Arc<Theme>>, String> {
    let mut themes: BTreeMap<_, _> = bundled::themes()?
        .into_iter()
        .map(|(id, theme)| (id.to_owned(), Arc::new(theme)))
        .collect();
    for (path, source) in sources {
        let theme = ThemeSet::load_from_reader(&mut Cursor::new(source))
            .map_err(|e| format!("{}: {e}", path.display()))?;
        if theme.settings.foreground.is_none() || theme.scopes.is_empty() {
            return Err(format!(
                "{}: theme needs foreground and at least one scope rule",
                path.display()
            ));
        }
        let id = format!("user:{}", path.to_string_lossy().replace('\\', "/"));
        themes.insert(id, Arc::new(theme));
    }
    Ok(themes)
}

const RESOURCE_LIMIT: u64 = 2 * 1024 * 1024;

/// Bounded reads shared by discovery and import; checks the opened file.
fn read_resource(path: &Path) -> Result<String, String> {
    let file = fs::File::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let metadata = file.metadata().map_err(|e| e.to_string())?;
    if !metadata.is_file() || metadata.len() > RESOURCE_LIMIT {
        return Err(format!(
            "{}: resource must be a regular file up to 2 MiB",
            path.display()
        ));
    }
    let mut source = String::new();
    file.take(RESOURCE_LIMIT + 1)
        .read_to_string(&mut source)
        .map_err(|e| format!("{}: {e}", path.display()))?;
    if source.len() as u64 > RESOURCE_LIMIT {
        return Err(format!("{}: resource exceeded 2 MiB", path.display()));
    }
    Ok(source)
}

fn discover(directory: &Path) -> Result<(Sources, Sources), String> {
    let mut syntax = Sources::new();
    let mut themes = Sources::new();
    if !directory.exists() {
        return Ok((syntax, themes));
    }
    let mut pending = vec![(directory.to_owned(), 0)];
    let mut total_bytes = 0;
    let mut count = 0;
    while let Some((dir, depth)) = pending.pop() {
        if depth > 8 {
            return Err("Resource directory exceeds eight levels".into());
        }
        for entry in fs::read_dir(&dir).map_err(|e| format!("{}: {e}", dir.display()))? {
            let entry = entry.map_err(|e| e.to_string())?;
            count += 1;
            if count > 1024 {
                return Err("Resource directory exceeds 1024 entries".into());
            }
            let kind = entry.file_type().map_err(|e| e.to_string())?;
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                pending.push((entry.path(), depth + 1));
                continue;
            }
            if !kind.is_file() {
                continue;
            }
            let path = entry.path();
            let target = match path.extension().and_then(|e| e.to_str()) {
                Some("sublime-syntax") => &mut syntax,
                Some("tmTheme") => &mut themes,
                _ => continue,
            };
            let source = read_resource(&path)?;
            total_bytes += source.len();
            if total_bytes > 32 * 1024 * 1024 {
                return Err("Resource directory exceeds 32 MiB".into());
            }
            target.insert(
                path.strip_prefix(directory)
                    .map_err(|e| e.to_string())?
                    .to_owned(),
                source,
            );
        }
    }
    Ok((syntax, themes))
}

/// Import on the background executor, then request a reload. Writes resource
/// files only; the accepted registry remains intact until validation succeeds.
pub fn import_file(source: &Path, directory: &Path) -> Result<PathBuf, String> {
    let extension = source
        .extension()
        .and_then(|e| e.to_str())
        .ok_or("Resource has no extension")?;
    if !matches!(extension, "sublime-syntax" | "tmTheme") {
        return Err("Expected .sublime-syntax or .tmTheme".into());
    }
    let contents = read_resource(source)?;
    let name = source.file_name().ok_or("Resource has no filename")?;
    fs::create_dir_all(directory).map_err(|e| e.to_string())?;
    let destination = directory.join(name);
    // The worker is serial. A non-resource staging extension is never discovered.
    let temporary = tempfile_name(&destination);
    let mut created = false;
    let result = (|| {
        use std::io::Write;
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&temporary)
            .map_err(|e| e.to_string())?;
        created = true;
        file.write_all(contents.as_bytes())
            .map_err(|e| e.to_string())?;
        file.sync_all().map_err(|e| e.to_string())?;
        fs::rename(&temporary, &destination).map_err(|e| e.to_string())?;
        Ok(destination)
    })();
    if result.is_err() && created {
        let _ = fs::remove_file(&temporary);
    }
    result
}

fn tempfile_name(destination: &Path) -> PathBuf {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    destination.with_extension(format!(
        "octarium-import-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}
