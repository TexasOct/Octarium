//! Live keyboard shortcuts and per-command preference edits.
use nsh_core::{element::Composition, prelude::*};
use octarium_domain::settings::shortcuts::{Platform, Shortcut, ShortcutError, ShortcutOverride};
use octarium_ui_component::{
    button::{ButtonSize, ButtonTone, icon_button, labeled_button},
    input::text_field,
    menu::tooltip,
};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space};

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
        .child(
            view()
                .pt(px(dimension::SETTINGS_ROW_INSET_Y))
                .pb(px(space::SM))
                .child(
                    text(move || copy.text(T::SettingsShortcutFormat))
                        .modern_type(style::typography::SETTINGS_NOTE)
                        .text_color(style::color(ColorRole::Muted)),
                ),
        )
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
    let composing = signal(false);
    let apply = move || {
        if blocked.get_untracked() || composing.get_untracked() {
            return;
        }
        let chord = draft.with_untracked(|value| {
            if value.trim().is_empty() {
                return None;
            }
            Some(
                value
                    .split('+')
                    .map(|p| p.trim().to_ascii_lowercase())
                    .collect::<Vec<_>>()
                    .join("-"),
            )
        });
        let Some(chord) = chord else {
            return;
        };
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
    };
    let submit = apply.clone();
    view()
        .flex_col()
        .gap(px(space::XS))
        .py(px(12.0))
        .border_t(px(dimension::BORDER))
        .border_color(style::color(ColorRole::SoftBorder))
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap(px(space::MD))
                .child(
                    text(move || copy.text(caption(action)))
                        .flex_1()
                        .min_w(px(140.0))
                        .modern_type(style::typography::SETTINGS_ROW)
                        .font_weight(style::weight::EMPHASIS)
                        .text_color(style::color(ColorRole::Text)),
                )
                .child(
                    view()
                        .flex_row()
                        .flex_wrap()
                        .items_center()
                        .gap(px(6.0))
                        .child(dynamic(move || {
                            let hint = keys.get().hint(action, platform);
                            let Some(binding) = hint else {
                                return text(copy.text(T::SettingsShortcutUnbound))
                                    .modern_type(style::typography::SETTINGS_NOTE)
                                    .text_color(style::color(ColorRole::Quiet))
                                    .px(px(6.0))
                                    .into_element();
                            };
                            view()
                                .flex_row()
                                .items_center()
                                .gap(px(3.0))
                                .children(
                                    binding
                                        .split_whitespace()
                                        .map(|part| style::kbd(part.to_owned())),
                                )
                                .into_element()
                        }))
                        .child(
                            text_field()
                                .label(move || {
                                    format!(
                                        "{}: {}",
                                        copy.text(caption(action)),
                                        copy.text(T::SettingsShortcutInput)
                                    )
                                })
                                .placeholder(move || copy.text(T::SettingsShortcutInput))
                                .value(move || draft.get())
                                .disabled(move || blocked.get())
                                .on_change(move |value: &str| {
                                    draft.set(value.to_owned());
                                    error.set(None);
                                })
                                .on_composition_change(move |event: &Composition| {
                                    composing.set(event.composing)
                                })
                                .on_submit(move |_: &str| submit())
                                .w(px(148.0))
                                .max_w(percentage(1.0))
                                .min_h(px(ButtonSize::Dense.height()))
                                .h(px(ButtonSize::Dense.height()))
                                .bg(style::color(ColorRole::Pane))
                                .border_color(style::color(ColorRole::SoftBorder))
                                .modern_type(style::typography::SETTINGS_NOTE)
                                .font_family(style::typography::KEYBOARD_FAMILY),
                        )
                        .child(
                            labeled_button(ButtonTone::AccentSoft, ButtonSize::Dense, "check")
                                .accessibility_label(move || {
                                    Some(
                                        format!(
                                            "{}: {}",
                                            copy.text(caption(action)),
                                            copy.text(T::SettingsShortcutApply)
                                        )
                                        .into(),
                                    )
                                })
                                .child(
                                    text(move || copy.text(T::SettingsShortcutApply))
                                        .modern_type(style::typography::SETTINGS_NOTE),
                                )
                                .disabled(move || {
                                    blocked.get()
                                        || composing.get()
                                        || draft.with(|v| v.trim().is_empty())
                                })
                                .on_press(apply),
                        )
                        .child(shortcut_icon_button(
                            "ban",
                            move || copy.text(T::SettingsShortcutUnbind),
                            move || {
                                format!(
                                    "{}: {}",
                                    copy.text(caption(action)),
                                    copy.text(T::SettingsShortcutUnbind)
                                )
                            },
                            move || blocked.get(),
                            move || {
                                unbind.choose_shortcuts(
                                    [(action, Some(ShortcutOverride::Unbound))].into(),
                                );
                                error.set(None);
                            },
                        ))
                        .child(shortcut_icon_button(
                            "undo-2",
                            move || copy.text(T::SettingsShortcutReset),
                            move || {
                                format!(
                                    "{}: {}",
                                    copy.text(caption(action)),
                                    copy.text(T::SettingsShortcutReset)
                                )
                            },
                            move || blocked.get(),
                            move || {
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
                            },
                        )),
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
            .modern_type(style::typography::SETTINGS_NOTE)
            .text_color(style::color(ColorRole::Danger))
            .style_when(move || error.get().is_none(), |s| s.hidden()),
        )
}

fn shortcut_icon_button(
    icon: &'static str,
    hint: impl Fn() -> String + 'static,
    aria_label: impl Fn() -> String + 'static,
    disabled: impl Fn() -> bool + 'static,
    on_press: impl Fn() + 'static,
) -> impl IntoElement {
    view().tooltip(tooltip(hint)).child(
        icon_button(ButtonTone::Surface, ButtonSize::Dense, icon)
            .accessibility_label(move || Some(aria_label().into()))
            .disabled(disabled)
            .on_press(on_press),
    )
}
