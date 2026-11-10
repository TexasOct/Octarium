//! Modern font rows, with explicit family entry rather than an invented inventory.
use nsh_base::{ButtonElement, button};
use nsh_core::{element::input, prelude::*};
use octarium_domain::settings::fonts::{FontPreferences, FontTarget};

use super::{
    super::shell::style::{self, ColorRole},
    panel::SettingsPanel,
};

pub(super) fn category(panel: SettingsPanel) -> impl IntoElement {
    let feedback = panel.feedback;
    let retry = panel.clone();
    let reset = panel.clone();
    view()
        .flex_col()
        .mt(rems(3.0))
        .child(text("Fonts").text_size(rems(1.0)).mb(rems(1.0)))
        .child(
            text("Use a unified family across the interface, or choose an override for each area. Areas without an override inherit the unified family.")
                .text_size(rems(0.9))
                .line_height(rems(1.8))
                .text_color(style::color(ColorRole::Muted)),
        )
        .child(row(panel.clone(), FontTarget::Unified))
        .child(row(panel.clone(), FontTarget::Ui))
        .child(row(panel.clone(), FontTarget::Terminal))
        .child(row(panel, FontTarget::File))
        .child(
            text("Enter family names directly; no installed-font inventory is available. The platform falls back when a family or glyph is unavailable. A requested family is not proof of the rendered face.")
                .text_size(rems(0.8))
                .line_height(rems(1.8))
                .mt(rems(1.0))
                .text_color(style::color(ColorRole::Muted)),
        )
        .child(
            text(move || {
                let value = feedback.get();
                if let Some(error) = value.fonts_error {
                    format!("Font preferences: {error}")
                } else if !value.loaded {
                    "Loading font preferences…".into()
                } else if value.fonts_unsaved {
                    "Font changes are not saved yet.".into()
                } else {
                    "Font preferences saved.".into()
                }
            })
            .text_size(rems(0.8))
            .line_height(rems(1.8))
            .mt(rems(1.0))
            .text_color(move || {
                style::color(if feedback.get().fonts_error.is_some() {
                    ColorRole::Danger
                } else {
                    ColorRole::Muted
                })
            }),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .gap(rems(0.5))
                .mt(rems(1.2))
                .child(
                    quiet_button("Retry font save", "Retry saving font preferences")
                        .disabled(move || {
                            let value = feedback.get();
                            !value.loaded || !value.fonts_unsaved || value.fonts_error.is_none()
                        })
                        .on_press(move || retry.retry_fonts()),
                )
                .child(
                    quiet_button("Reset all fonts", "Reset only font preferences, including terminal")
                        .on_press(move || reset.reset_fonts()),
                ),
        )
}

fn row(panel: SettingsPanel, target: FontTarget) -> impl IntoElement {
    let feedback = panel.feedback;
    let draft = signal(String::new());
    let apply = panel.clone();
    let clear = panel.clone();
    let family = panel.font_family(target);
    let title = title(target);
    let inherit = if target == FontTarget::Unified {
        "System default"
    } else {
        "Inherit unified"
    };
    view()
        .flex_col()
        .py(rems(1.2))
        .when(target != FontTarget::Unified, |row| {
            row.border_t(px(1.0))
                .border_color(style::color(ColorRole::Border))
        })
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .items_center()
                .gap(rems(1.5))
                .child(
                    view()
                        .flex_col()
                        .flex_1()
                        .min_w(rems(12.0))
                        .child(text(title).text_size(rems(0.9)))
                        .child(
                            text(move || resolution(&feedback.get().fonts, target))
                                .text_size(rems(0.8))
                                .line_height(rems(1.8))
                                .text_color(style::color(ColorRole::Muted))
                                .mt(rems(0.25)),
                        ),
                )
                .child(
                    input()
                        .label(format!("{title} family name"))
                        .placeholder("Enter a family name")
                        .value(move || draft.get())
                        .on_change(move |value: &str| draft.set(value.to_owned()))
                        .w(rems(15.0))
                        .max_w(percentage(1.0))
                        .p(rems(0.6))
                        .border(px(1.0))
                        .border_color(style::color(ColorRole::Border))
                        .rounded(rems(0.375))
                        .text_size(rems(0.9))
                        .focus(|s| s.border_color(style::color(ColorRole::Accent))),
                ),
        )
        .child(
            view()
                .flex_row()
                .flex_wrap()
                .justify_end()
                .gap(rems(0.5))
                .mt(rems(0.5))
                .child(
                    quiet_button("Apply", &format!("Apply {title} family"))
                        .disabled(move || draft.get().trim().is_empty())
                        .on_press(move || apply.choose_font(target, Some(draft.get()))),
                )
                .child(
                    quiet_button(inherit, &format!("Reset {title}: {inherit}"))
                        .on_press(move || {
                            clear.choose_font(target, None);
                            draft.set(String::new());
                        }),
                ),
        )
        .child(
            text(sample(target))
                .font_family(move || family.get())
                .text_size(rems(1.0))
                .line_height(rems(1.9))
                .mt(rems(1.0))
                .text_color(style::color(ColorRole::Body)),
        )
        .when(target == FontTarget::Terminal, |row| {
            row.child(
                text("Terminal integration is not mounted. This preference is stored and shown in this sample only; it does not change a live terminal.")
                    .text_size(rems(0.8))
                    .line_height(rems(1.8))
                    .mt(rems(0.4))
                    .text_color(style::color(ColorRole::Muted)),
            )
        })
}

fn quiet_button(label: &'static str, accessible: &str) -> ButtonElement {
    button()
        .accessibility_label(Some(accessible.to_owned().into()))
        .px(rems(0.8))
        .py(rems(0.6))
        .rounded(rems(0.375))
        .text_size(rems(0.8))
        .text_color(style::color(ColorRole::Muted))
        .hover(|s| s.bg(style::color(ColorRole::Selection)))
        .active(|s| s.bg(style::color(ColorRole::Selection)))
        .focus(|s| s.bg(style::color(ColorRole::Selection)))
        .disabled_style(|s| s.opacity(0.4))
        .child(text(label))
}

fn resolution(fonts: &FontPreferences, target: FontTarget) -> String {
    let requested = match fonts.get(target) {
        Some(name) => format!("Requested: {name}"),
        None if target == FontTarget::Unified => "System default".into(),
        None => "Inherits unified".into(),
    };
    let resolved = fonts.resolve(target).map_or_else(
        || match target {
            FontTarget::Unified | FontTarget::Ui => "platform UI default".to_owned(),
            FontTarget::Terminal | FontTarget::File => "platform monospace default".to_owned(),
        },
        |name| format!("{name} (platform fallback if unavailable)"),
    );
    format!("{requested} · Resolves to {resolved}")
}

fn title(target: FontTarget) -> &'static str {
    match target {
        FontTarget::Unified => "Unified font",
        FontTarget::Ui => "Interface panels",
        FontTarget::Terminal => "Terminal — not mounted",
        FontTarget::File => "File editor",
    }
}

fn sample(target: FontTarget) -> &'static str {
    match target {
        FontTarget::Unified => "Octarium · 从这里开始新的想法。Hello, world! 0123456789",
        FontTarget::Ui => "项目、会话与工具，让工作保持连贯。",
        FontTarget::Terminal => "$ cargo check · Finished in 0.42s",
        FontTarget::File => "fn main() { println!(\"Hello, world!\"); }",
    }
}
