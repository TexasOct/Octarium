//! Display-only extraction of Pi's generated leading skill invocation.
use std::borrow::Cow;

/// The user-visible message body. A recognized skill invocation stays visible as
/// `/skill:<name>`, followed by the user's own text; an ordinary prompt is
/// returned verbatim. The original prompt remains authoritative for provider
/// delivery and source Copy.
pub fn user_text(text: &str) -> Cow<'_, str> {
    match invocation(text) {
        Some(invocation) => Cow::Owned(invocation.display()),
        None => Cow::Borrowed(text),
    }
}

/// Compact session-title form: the user's own text when present, otherwise the
/// invocation marker. Titles never repeat the skill body or a second line.
pub fn user_title(text: &str) -> Cow<'_, str> {
    match invocation(text) {
        Some(invocation) if invocation.suffix.trim().is_empty() => Cow::Owned(invocation.marker()),
        Some(invocation) => Cow::Borrowed(invocation.suffix),
        None => Cow::Borrowed(text),
    }
}

struct Invocation<'a> {
    name: &'a str,
    suffix: &'a str,
}

impl Invocation<'_> {
    fn marker(&self) -> String {
        format!("/skill:{}", self.name)
    }

    /// Keep the invocation and the user's request as two visible parts. A
    /// command-only message therefore never becomes an empty body.
    fn display(&self) -> String {
        let marker = self.marker();
        if self.suffix.trim().is_empty() {
            marker
        } else {
            format!("{marker}\n\n{}", self.suffix)
        }
    }
}

fn invocation(text: &str) -> Option<Invocation<'_>> {
    strict_invocation(text).or_else(|| loose_invocation(text))
}

/// Pi 1.4.0 expands one command only, with literal attributes and a baseDir
/// preamble. Never scan prose/fences or recursively interpret skill examples.
fn strict_invocation(text: &str) -> Option<Invocation<'_>> {
    let rest = text.strip_prefix("<skill name=\"")?;
    let (name, rest) = rest.split_once("\" location=\"")?;
    valid_name(name).then_some(())?;
    let (location, rest) = rest.split_once("\">\n")?;
    valid_location(location)?;
    // Pi also loads direct root .md files; baseDir is dirname(filePath),
    // including "/" for a skill file directly beneath the filesystem root.
    let (parent, _) = location.rsplit_once('/')?;
    let base = if parent.is_empty() { "/" } else { parent };
    let body = rest.strip_prefix(&format!("References are relative to {base}.\n\n"))?;
    let (body, tail) = body.split_once("\n</skill>")?;
    if body.contains("<skill") || body.contains("</skill>") {
        return None;
    }
    let suffix = suffix_after_close(tail)?;
    Some(Invocation { name, suffix })
}

/// The same producer wrapper without depending on its body wording. Pi may
/// refine the baseDir preamble, and a generated prompt the display cannot
/// classify must still never reach Markdown as a raw `<skill ...>` HTML block:
/// that would hide the whole message. The body itself is never displayed.
fn loose_invocation(text: &str) -> Option<Invocation<'_>> {
    let rest = text.strip_prefix("<skill name=\"")?;
    let (name, rest) = rest.split_once("\" location=\"")?;
    valid_name(name).then_some(())?;
    let (location, rest) = rest.split_once("\">\n")?;
    valid_location(location)?;
    // Close on the producer's own line; the last one cannot be part of the
    // wrapper's leading body line, and a fenced example in the body keeps the
    // body out of display either way.
    let close = rest.rfind("\n</skill>")?;
    let suffix = suffix_after_close(&rest[close + "\n</skill>".len()..])?;
    Some(Invocation { name, suffix })
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || b"-_".contains(&c))
}

fn valid_location(location: &str) -> Option<()> {
    (location.starts_with('/')
        && location.ends_with(".md")
        && !location.contains(['<', '>', '"', '\n', '\r']))
    .then_some(())
}

/// Pi appends `\n\n<user text>` after the closing tag, or nothing at all.
fn suffix_after_close(tail: &str) -> Option<&str> {
    if tail.is_empty() {
        Some("")
    } else {
        tail.strip_prefix("\n\n")
    }
}

#[cfg(test)]
mod tests;
