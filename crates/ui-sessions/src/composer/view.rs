//! The composer's NSH views: the retained editor panel, its bounded shelf
//! (Agent/connection and permission choices), Model/Thinking in the toolbar,
//! queue receipts, the existing-attachment tray and slash-completion menu.
//!
//! Views read and act only through [`super::state::Composer`]. The app keeps page, selection
//! and created-session navigation: it injects the agent selector's behaviour
//! as [`AgentActions`], while the selector shares the same menu component as
//! Model/Thinking.
use std::rc::Rc;

use octarium_api::snapshots::SettingChoice;

mod attachments;
mod completion;
mod controls;
mod panel;
mod permissions;
#[cfg(test)]
mod probes;
mod queue;
mod selectors;

pub use panel::panel;

/// Window-owned transient feedback sink; session state keeps the original result.
#[derive(Clone)]
pub struct ComposerFeedback(
    pub Rc<dyn Fn(octarium_i18n::message::UiText, octarium_ui_theme::design::FeedbackLevel)>,
);

/// Observe authored feedback without reserving any space in the composer.
fn observe_feedback<K: PartialEq + 'static>(
    read: impl Fn() -> (
        K,
        Vec<(
            octarium_i18n::message::UiText,
            octarium_ui_theme::design::FeedbackLevel,
        )>,
    ) + 'static,
) {
    use nsh_core::prelude::*;
    let notify = use_context::<ComposerFeedback>();
    let last = std::cell::RefCell::new(None);
    effect(move || {
        let next = read();
        if last.borrow().as_ref() == Some(&next) {
            return;
        }
        if let Some(notify) = &notify {
            for (message, level) in &next.1 {
                if !message.is_empty()
                    && !last.borrow().as_ref().is_some_and(
                        |previous: &(
                            K,
                            Vec<(
                                octarium_i18n::message::UiText,
                                octarium_ui_theme::design::FeedbackLevel,
                            )>,
                        )| {
                            previous.0 == next.0 && previous.1.contains(&(message.clone(), *level))
                        },
                    )
                {
                    (notify.0)(message.clone(), *level);
                }
            }
        }
        *last.borrow_mut() = Some(next);
    });
}

/// Optional window-owned focus capability for this exact retained composer.
#[derive(Clone)]
pub struct ComposerFocus {
    pub register: Rc<dyn Fn(nsh_core::prelude::ElementRef)>,
    pub focused: Rc<dyn Fn()>,
}

/// App-owned presentation handles for the retained editor. Grouping them does
/// not create a new focus owner or change the native editor's lifetime.
#[derive(Clone)]
pub struct ComposerOptions {
    pub ui_font_family: nsh_core::prelude::Memo<Option<String>>,
    pub focus: Option<ComposerFocus>,
}

/// The app's existing locale signal; presentation never creates a second locale owner.
type Translations = nsh_core::prelude::ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>;

fn tr(
    copy: Translations,
    id: octarium_i18n::message::MessageId,
    args: &[(&'static str, octarium_i18n::message::UiValue)],
) -> String {
    copy.with(|i18n| i18n.borrow_mut().tr(id, args))
}

/// The app-owned half of the agent selector. Creating an agent session
/// starts app navigation to the created session, so it is not composer state.
#[derive(Clone)]
pub struct AgentActions {
    /// Whether this exact advertised choice may be submitted now.
    pub disabled: Rc<dyn Fn(&SettingChoice) -> bool>,
    /// Submit the atomic create-session intent for this exact choice.
    pub create: Rc<dyn Fn(SettingChoice)>,
}
