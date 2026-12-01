//! One session as a Dock tab: merged title/agent, labels, glyph and close and
//! rename policy.
//!
//! The merge rules live here so the window persists exactly what this tab
//! shows: an observed row wins once it is not loading history, a saved label
//! carries a cold or still-loading session.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_api::terminal_agents::TerminalAgentKind;
use octarium_domain::RuntimeState;
use octarium_i18n::message::{MessageId, UiText, UiValue};
use octarium_ui_surface::window::{
    close::{CloseKind, ClosePrompt, Closeable},
    rename::{Renamable, RenameError, RenameLabel},
    tab::Tab,
};
use octarium_ui_theme::{
    brand::{self, AgentMark},
    style::{self, StatusLight},
};

pub type Copy = ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>;
/// The crate's own rename commit, injected by the host.
pub type CommitRename = Rc<dyn Fn(&str) -> Result<(), UiText>>;

/// The session's observed settings entry, when the window has one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsFacts<'a> {
    pub agent: Option<&'a str>,
    pub history_loading: bool,
}

/// A persisted tab label: the window's saved title and adapted agent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SavedLabel<'a> {
    pub title: &'a str,
    pub agent: Option<TerminalAgentKind>,
}

/// What the window knows about one session at publication time.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SessionTabFacts<'a> {
    pub observed_title: Option<&'a str>,
    pub settings: Option<SettingsFacts<'a>>,
    pub saved: Option<SavedLabel<'a>>,
}

impl SessionTabFacts<'_> {
    /// The close title and identity mark this session shows: an observed row
    /// wins unless it is still loading history, and a saved label fills a cold
    /// or unnamed session.
    pub fn merged(&self) -> (String, Option<&'static AgentMark>) {
        let agent = match self.settings {
            Some(settings) if settings.agent.is_some() || !settings.history_loading => {
                settings.agent.and_then(brand::agent_mark)
            }
            _ => self
                .saved
                .and_then(|label| label.agent)
                .map(brand::adapted_mark),
        };
        let observed = self.observed_title.unwrap_or_default();
        let loading = self
            .settings
            .is_some_and(|settings| settings.history_loading);
        let waiting_for_title = self.observed_title.is_none()
            || (loading && (observed.trim().is_empty() || observed == "Untitled session"));
        let title = if waiting_for_title {
            self.saved.map_or(observed, |label| label.title)
        } else {
            observed
        };
        (title.to_owned(), agent)
    }
}

/// One session tab's presentation, close policy and rename rules.
pub struct SessionTab<'a> {
    pub facts: SessionTabFacts<'a>,
    pub state: Option<RuntimeState>,
    /// The activity light, absent when the host only projects labels.
    pub status: Option<Memo<StatusLight>>,
    /// Localized copy, absent when the host only asks for close policy.
    pub copy: Option<Copy>,
    pub commit_rename: Option<CommitRename>,
}

impl SessionTab<'_> {
    pub fn close_title(&self) -> String {
        self.facts.merged().0
    }

    pub fn agent(&self) -> Option<&'static AgentMark> {
        self.facts.merged().1
    }

    fn title(&self) -> String {
        let raw = self.close_title();
        if raw.trim().is_empty() || raw == "Untitled session" {
            match self.copy {
                Some(copy) => {
                    copy.with(|i18n| i18n.borrow_mut().tr(MessageId::SessionsUntitled, &[]))
                }
                None => raw,
            }
        } else {
            raw
        }
    }

    fn running(&self) -> bool {
        self.state
            .as_ref()
            .is_some_and(|state| state.blocks_archive())
    }

    /// A session that may still be running asks before stopping; any other
    /// state closes directly.
    pub fn close_kind(&self) -> CloseKind {
        Self::close_kind_for(self.state.as_ref(), &self.close_title())
    }

    /// The same rule for a host that already holds the merged label.
    pub fn close_kind_for(state: Option<&RuntimeState>, title: &str) -> CloseKind {
        if state.is_some_and(RuntimeState::blocks_archive) {
            CloseKind::Confirm(session_close_prompt(title))
        } else {
            CloseKind::Direct
        }
    }
}

impl Tab for SessionTab<'_> {
    fn title(&self) -> String {
        Self::title(self)
    }

    fn close_title(&self) -> String {
        Self::close_title(self)
    }

    fn accessibility(&self) -> String {
        let title = self.title();
        let status = self
            .state
            .as_ref()
            .and_then(|state| {
                self.copy.map(|copy| {
                    copy.with(|i18n| {
                        i18n.borrow_mut()
                            .tr(octarium_ui_message::locale::runtime(state), &[])
                    })
                })
            })
            .unwrap_or_default();
        match self.copy {
            Some(copy) => copy.with(|i18n| {
                i18n.borrow_mut().tr(
                    MessageId::SessionsOpen,
                    &[
                        ("title", UiValue::Text(title)),
                        ("state", UiValue::Text(status)),
                    ],
                )
            }),
            None => title,
        }
    }

    fn dirty(&self) -> bool {
        false
    }

    /// The status light sits on the agent brand: nothing is drawn while the
    /// session is normal, and the brand keeps its authored fills.
    fn decoration(&self) -> AnyElement {
        let agent = self.agent();
        let brand = |agent: Option<&'static AgentMark>| match agent {
            Some(mark) => brand::mark_icon(mark).into_element(),
            None => style::icon("message-square").into_element(),
        };
        match self.status {
            Some(status) => {
                octarium_ui_surface::dock::marks::status_mark(status, brand(agent)).into_element()
            }
            None => brand(agent),
        }
    }
}

impl Closeable for SessionTab<'_> {
    fn close_kind(&self) -> CloseKind {
        Self::close_kind(self)
    }

    fn active(&self) -> bool {
        self.running()
    }
}

impl Renamable for SessionTab<'_> {
    fn label(&self) -> RenameLabel {
        RenameLabel {
            field: UiText::message(MessageId::NavigatorRenameNewName),
            confirm: UiText::message(MessageId::NavigatorSave),
        }
    }

    fn validate(&self, candidate: &str) -> Result<(), RenameError> {
        validate_session_title(candidate)
    }

    fn commit(&self, candidate: &str) -> Result<(), UiText> {
        match &self.commit_rename {
            Some(commit) => commit(candidate),
            None => Err(UiText::message(MessageId::NavigatorRenameUnavailable)),
        }
    }
}

/// A session name is nonempty and already trimmed; the agent rejects anything
/// else at admission.
pub fn validate_session_title(name: &str) -> Result<(), RenameError> {
    if name.is_empty() {
        return Err(RenameError::Empty);
    }
    if name.trim() != name {
        return Err(RenameError::Invalid);
    }
    Ok(())
}

/// This kind's row in a window close summary.
pub struct Summary;
/// What the window knows about sessions, for counting.
pub struct CloseSnapshot {
    pub states: Vec<RuntimeState>,
}
impl octarium_ui_surface::window::close::CloseSummary for Summary {
    fn id(&self) -> &'static str {
        "session"
    }

    fn count(&self, snapshots: &dyn octarium_ui_surface::window::close::CloseSnapshots) -> usize {
        snapshots
            .snapshot(self.id())
            .and_then(|snapshot| snapshot.downcast_ref::<CloseSnapshot>())
            .map_or(0, |snapshot| {
                snapshot
                    .states
                    .iter()
                    .filter(|state| state.blocks_archive())
                    .count()
            })
    }

    fn row(&self, count: usize) -> Option<octarium_ui_surface::window::close::ClosePromptItem> {
        (count > 0).then(|| octarium_ui_surface::window::close::ClosePromptItem {
            icon: "message-square",
            label: UiText::message(MessageId::WorkspaceCloseCountSessions)
                .with_arg("count", UiValue::Unsigned(count as u64)),
            danger: true,
        })
    }
}
pub const SUMMARY: Summary = Summary;

/// Facts the window publishes for a session's close consent.
pub struct CloseHost {
    /// The merged label the tab already shows.
    pub title: String,
    pub state: Option<RuntimeState>,
}

/// This kind's close-consent implementation.
pub struct CloseSource;
impl octarium_ui_surface::window::close::CloseKindSource for CloseSource {
    fn id(&self) -> &'static str {
        "session"
    }

    fn close_kind(
        &self,
        identity: &dyn std::any::Any,
        host: Option<&dyn std::any::Any>,
    ) -> Option<CloseKind> {
        identity.downcast_ref::<octarium_api::SessionKey>()?;
        let host = host?.downcast_ref::<CloseHost>()?;
        Some(SessionTab::close_kind_for(host.state.as_ref(), &host.title))
    }
}
pub const CLOSE_SOURCE: CloseSource = CloseSource;

/// Confirmation copy for stopping a running session.
pub fn session_close_prompt(title: &str) -> ClosePrompt {
    ClosePrompt::new(
        UiText::message(MessageId::SessionConfirmCloseTitle)
            .with_arg("title", UiValue::Text(title.to_owned())),
        UiText::message(MessageId::SessionConfirmCloseDetail),
    )
    .with_confirm_label(UiText::message(MessageId::NoticeStopAndClose))
    .with_danger(true)
    .with_icon("message-square")
}

#[cfg(test)]
mod tests;
