//! Live keyboard shortcuts and per-command preference edits.
use nsh_base::button;
use nsh_core::{element::input, prelude::*};
use octarium_domain::settings::shortcuts::{Platform, Shortcut, ShortcutError, ShortcutOverride};
use octarium_ui_theme::style::{self, ModernStyled, space};

use super::{copy::MessageId as T, panel::SettingsPanel};

fn caption(action: Shortcut) -> T {
    match action {
        Shortcut::ComposerSend => T::SettingsShortcutSend,
        Shortcut::ToggleSidebar => T::SettingsShortcutSidebar,
        Shortcut::ToggleInspector => T::SettingsShortcutInspector,
        Shortcut::OpenSettings => T::SettingsShortcutOpenSettings,
        _ => unreachable!("only editable shortcuts are shown"),
    }
}

pub(super) fn category(panel: SettingsPanel) -> impl IntoElement {
    let copy = panel.copy;
    view()
        .flex_col()
        .gap(px(space::SM))
        .child(
            text(move || copy.text(T::SettingsShortcuts))
                .modern_type(style::typography::SETTINGS_TITLE),
        )
        .child(text(move || copy.text(T::SettingsShortcutFormat)).modern_secondary())
        .children(
            Shortcut::EDITABLE
                .iter()
                .map(|&action| row(panel.clone(), action))
                .collect::<Vec<_>>(),
        )
}

fn row(panel: SettingsPanel, action: Shortcut) -> impl IntoElement {
    let copy = panel.copy;
    let keys = panel.shortcuts();
    let draft = signal(String::new());
    let error = signal(None::<ShortcutError>);
    let blocked = panel.interaction_blocked();
    let edit = panel.clone();
    let unbind = panel.clone();
    let platform = Platform::current();
    view()
        .flex_col()
        .gap(px(space::XS))
        .child(text(move || copy.text(caption(action))))
        .child(
            text(move || {
                keys.get()
                    .hint(action, platform)
                    .unwrap_or_else(|| copy.text(T::SettingsShortcutUnbound))
            })
            .modern_secondary(),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(px(space::SM))
                .child(
                    input()
                        .label(move || {
                            format!(
                                "{}: {}",
                                copy.text(caption(action)),
                                copy.text(T::SettingsShortcutInput)
                            )
                        })
                        .value(move || draft.get())
                        .on_change(move |value: &str| {
                            draft.set(value.to_owned());
                            error.set(None);
                        }),
                )
                .child(
                    button()
                        .child(text(move || copy.text(T::SettingsShortcutApply)))
                        .disabled(move || blocked.get() || draft.with(|v| v.trim().is_empty()))
                        .on_press(move || {
                            let chord = draft.with_untracked(|value| {
                                value
                                    .split('+')
                                    .map(|p| p.trim().to_ascii_lowercase())
                                    .collect::<Vec<_>>()
                                    .join("-")
                            });
                            let patch = [(action, Some(ShortcutOverride::Bound(chord)))].into();
                            let mut candidate = keys.get_untracked();
                            candidate.apply(&patch);
                            match candidate.validate(platform) {
                                Ok(()) => {
                                    edit.choose_shortcuts(patch);
                                    error.set(None);
                                    draft.set(String::new());
                                }
                                Err(reason) => error.set(Some(reason)),
                            }
                        }),
                )
                .child(
                    button()
                        .child(text(move || copy.text(T::SettingsShortcutUnbind)))
                        .disabled(move || blocked.get())
                        .on_press(move || {
                            unbind.choose_shortcuts(
                                [(action, Some(ShortcutOverride::Unbound))].into(),
                            );
                            error.set(None);
                        }),
                )
                .child(
                    button()
                        .child(text(move || copy.text(T::SettingsShortcutReset)))
                        .disabled(move || blocked.get())
                        .on_press(move || {
                            let patch = [(action, None)].into();
                            let mut candidate = keys.get_untracked();
                            candidate.apply(&patch);
                            match candidate.validate(platform) {
                                Ok(()) => {
                                    panel.choose_shortcuts(patch);
                                    error.set(None);
                                    draft.set(String::new());
                                }
                                Err(reason) => error.set(Some(reason)),
                            }
                        }),
                ),
        )
        .child(
            text(move || match error.get() {
                Some(ShortcutError::Conflict(other)) => copy.format(
                    T::SettingsShortcutConflict,
                    &[("action", copy.text(caption(other)))],
                ),
                Some(_) => copy.text(T::SettingsShortcutInvalid),
                None => String::new(),
            })
            .modern_secondary(),
        )
}
