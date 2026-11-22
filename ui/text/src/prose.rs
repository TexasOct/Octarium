//! Toolkit-independent eligibility for the existing conversational renderer.

/// Ordinary output is eligible for rich text only after its owner excludes
/// JSON, terminal, source code and Thinking. Incomplete inline syntax is kept
/// readable by the maintained parser.
pub fn has_markdown_structure(input: &str) -> bool {
    input.contains(['`', '*', '_', '~', '[', '|', '@'])
        || input.contains("<http")
        || input.contains("<mailto:")
        || input.contains("https://")
        || input.contains("http://")
        || input.contains("www.")
        || input.lines().any(|line| {
            let line = line.trim();
            line.starts_with(['#', '>', '|'])
                || line.starts_with("- ")
                || line.starts_with("+ ")
                || (!line.is_empty() && line.chars().all(|c| c == '-' || c == '='))
                || line.split_once(['.', ')']).is_some_and(|(number, tail)| {
                    !number.is_empty()
                        && number.len() <= 9
                        && number.bytes().all(|byte| byte.is_ascii_digit())
                        && tail.starts_with(char::is_whitespace)
                })
        })
}
