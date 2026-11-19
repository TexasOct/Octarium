//! Linking/validation of accepted grammar definitions and theme building from
//! the bundled baseline plus the user resource sources.
use std::{collections::BTreeMap, io::Cursor, sync::Arc};

use syntect::{
    highlighting::{Theme, ThemeSet},
    parsing::{
        SyntaxDefinition, SyntaxSet, SyntaxSetBuilder,
        syntax_definition::{ContextReference, MatchOperation, Pattern},
    },
};

use super::Sources;
use crate::bundled;

pub(super) fn build_syntaxes(sources: &Sources) -> Result<SyntaxSet, String> {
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

pub(super) fn build_themes(sources: &Sources) -> Result<BTreeMap<String, Arc<Theme>>, String> {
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
