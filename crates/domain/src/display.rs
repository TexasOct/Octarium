//! Display-only extraction of Pi's generated leading skill invocation.
use std::borrow::Cow;

/// Preserve ordinary prose verbatim; only recognize the producer's complete wrapper.
/// The original prompt remains authoritative for provider delivery and source Copy.
pub fn user_text(text: &str) -> Cow<'_, str> {
    match skill_invocation(text) {
        Some((name, suffix)) if suffix.trim().is_empty() => Cow::Owned(format!("/skill:{name}")),
        Some((_, suffix)) => Cow::Borrowed(suffix),
        None => Cow::Borrowed(text),
    }
}

fn skill_invocation(text: &str) -> Option<(&str, &str)> {
    // Pi 1.4.0 expands one command only, with literal attributes and a baseDir
    // preamble. Never scan prose/fences or recursively interpret skill examples.
    let rest = text.strip_prefix("<skill name=\"")?;
    let (name, rest) = rest.split_once("\" location=\"")?;
    if name.is_empty()
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
    {
        return None;
    }
    let (location, rest) = rest.split_once("\">\n")?;
    if !location.ends_with(".md") {
        return None;
    }
    // Pi also loads direct root .md files; baseDir is dirname(filePath),
    // including "/" for a skill file directly beneath the filesystem root.
    let (parent, _) = location.rsplit_once('/')?;
    let base = if parent.is_empty() { "/" } else { parent };
    if !location.starts_with('/') || location.contains(['<', '>', '"', '\n', '\r']) {
        return None;
    }
    let body = rest.strip_prefix(&format!("References are relative to {base}.\n\n"))?;
    let (body, tail) = body.split_once("\n</skill>")?;
    if body.contains("<skill") || body.contains("</skill>") {
        return None;
    }
    let suffix = if tail.is_empty() {
        ""
    } else {
        tail.strip_prefix("\n\n")?
    };
    Some((name, suffix))
}

#[cfg(test)]
mod tests;
