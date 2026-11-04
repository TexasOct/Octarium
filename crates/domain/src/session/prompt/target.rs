//! Visible, durable command routing retained as part of the original draft.
//! The leading token chooses the route. A reserved alias on any subsequent line
//! is rejected: concatenated recovery payloads must never silently change target.
//! Literal multiline command examples must quote or indent them with non-whitespace
//! text (for example `> /agent:new`). Arguments otherwise keep exact separators;
//! adapters, not this parser, own inventory validation and transport translation.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandTarget {
    Application,
    Agent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CommandTargetError {
    InvalidName,
    /// Independently restored command payloads must be separated by the user,
    /// never silently turned into arguments or an ordinary message.
    AmbiguousPayload,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TargetedCommand<'a> {
    target: CommandTarget,
    name: &'a str,
    tail: &'a str,
}
impl<'a> TargetedCommand<'a> {
    pub fn target(self) -> CommandTarget {
        self.target
    }
    pub fn name(self) -> &'a str {
        self.name
    }
    /// Native command text only. Never replace the retained original payload
    /// with this value: refusal, transcript and recovery own the visible alias.
    pub fn native_text(self) -> String {
        format!("/{}{}", self.name, self.tail)
    }
}

pub fn targeted_command(text: &str) -> Result<Option<TargetedCommand<'_>>, CommandTargetError> {
    let text = text.trim();
    if text.lines().skip(1).any(|line| {
        let line = line.trim_start();
        line.starts_with("/agent:") || line.starts_with("/app:")
    }) {
        return Err(CommandTargetError::AmbiguousPayload);
    }
    let (target, body) = if let Some(body) = text.strip_prefix("/agent:") {
        (CommandTarget::Agent, body)
    } else if let Some(body) = text.strip_prefix("/app:") {
        (CommandTarget::Application, body)
    } else {
        return Ok(None);
    };
    let end = body.find(char::is_whitespace).unwrap_or(body.len());
    let name = &body[..end];
    if name.is_empty()
        || name.len() > 512
        || name.starts_with('/')
        || name.chars().any(char::is_control)
    {
        return Err(CommandTargetError::InvalidName);
    }
    Ok(Some(TargetedCommand {
        target,
        name,
        tail: &body[end..],
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn explicit_targets_keep_arguments_and_never_match_embedded_text() {
        let command = targeted_command(" \n/agent:new\t  中文 \narg \n")
            .unwrap()
            .unwrap();
        assert_eq!(command.target(), CommandTarget::Agent);
        assert_eq!(command.name(), "new");
        assert_eq!(command.native_text(), "/new\t  中文 \narg");
        assert_eq!(
            targeted_command("/app:compact instructions")
                .unwrap()
                .unwrap()
                .target(),
            CommandTarget::Application
        );
        for ordinary in [
            "explain /agent:new",
            "/new",
            "/Agent:new",
            "@/agent:new",
            "",
        ] {
            assert_eq!(targeted_command(ordinary), Ok(None));
        }
    }
    #[test]
    fn malformed_reserved_tokens_cannot_fall_through_as_plain_prompts() {
        for text in ["/agent:", "/app: x", "/agent:/new", "/agent:new\0"] {
            assert_eq!(targeted_command(text), Err(CommandTargetError::InvalidName));
        }
        assert!(targeted_command(&format!("/agent:{}", "x".repeat(513))).is_err());
        for merged in [
            "newer edits\n\n/agent:new",
            "/agent:new args\n\n/app:abort",
            "/app:new\n/agent:review",
        ] {
            assert_eq!(
                targeted_command(merged),
                Err(CommandTargetError::AmbiguousPayload)
            );
        }
    }
}
