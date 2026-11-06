//! Font page leaves: inherit/saved choices, effective-family copy and samples.
use std::rc::Rc;

use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    component::StyledExt as _, div, prelude::FluentBuilder as _, px,
};
use octarium_component::{selector::Choice, settings::value_select};
use octarium_domain::settings::fonts::FontTarget;
use octarium_i18n::message::MessageId;
use octarium_ui_theme::{self as theme, MaterialTokens};

use super::SettingsView;
use crate::SettingsIntent;

pub(super) fn page(
    view: &mut SettingsView,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> impl IntoElement + use<> {
    let tokens = MaterialTokens::current(cx);
    let narrow = window.viewport_size().width < px(900.);
    let hint = view.i18n.tr(MessageId::SettingsFontsHint, &[]);
    let names = view
        .names
        .get_or_insert_with(|| {
            let mut names = cx.text_system().all_font_names();
            names.sort_unstable_by_key(|name| name.to_lowercase());
            names.dedup();
            names
        })
        .clone();
    let mut page = div()
        .id("settings-fonts-page")
        .test_support()
        .w_full()
        .v_flex()
        .gap(theme::spacing::MD)
        .child(
            div()
                .id("settings-fonts-hint")
                .test_support()
                .aria_label(hint.clone())
                .text_size(theme::typography::BODY_SMALL.size)
                .line_height(theme::typography::BODY_SMALL.line_height)
                .max_w(px(520.))
                .text_color(tokens.on_surface_variant)
                .child(hint),
        );
    for (target, key) in [
        (FontTarget::Unified, MessageId::SettingsFontUnified),
        (FontTarget::Ui, MessageId::SettingsFontUi),
        (FontTarget::Terminal, MessageId::SettingsFontTerminal),
        (FontTarget::File, MessageId::SettingsFontFile),
    ] {
        let label = view.i18n.tr(key, &[]);
        let inherit = view.i18n.tr(
            if target == FontTarget::Unified {
                MessageId::SettingsFontSystem
            } else {
                MessageId::SettingsFontInherit
            },
            &[],
        );
        let effective_label = view.i18n.tr(MessageId::SettingsFontEffective, &[]);
        let sample = view.i18n.tr(MessageId::SettingsFontSample, &[]);
        let selected = view.preferences().fonts.get(target).map(str::to_owned);
        let mut entries = vec![Choice::new("inherit", None, inherit.clone())];
        for (index, name) in names.iter().enumerate() {
            entries.push(Choice::new(
                format!("font-option-{index}"),
                Some(name.clone()),
                name.clone(),
            ));
        }
        // Keep saved fonts readable if this machine no longer has them.
        if let Some(name) = &selected
            && !names.contains(name)
        {
            entries.push(Choice::new("saved", selected.clone(), name.clone()));
        }
        let weak = cx.weak_entity();
        let selector = view.fonts[target.index()].sync(
            entries,
            Some(selected.clone()),
            true,
            Rc::new(move |family, window, cx| {
                let _ = weak.update(cx, |view, cx| {
                    view.select(SettingsIntent::Font(target, family), window, cx)
                });
            }),
            window,
            cx,
        );
        // Each section uses its own family, then the unified one, then the
        // target's system default; the sample and copy show that value.
        let effective = view
            .preferences()
            .fonts
            .resolve(target)
            .map(str::to_owned)
            .unwrap_or_else(|| theme::fonts::family(target, cx).to_string());
        page = page.child(
            div()
                .w_full()
                .min_w_0()
                .v_flex()
                .gap(theme::spacing::SM)
                .py(theme::spacing::SM)
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .when(narrow, |row| row.v_flex())
                        .when(!narrow, |row| row.h_flex().items_center())
                        .gap(theme::spacing::SM)
                        .child(
                            div()
                                .v_flex()
                                .flex_1()
                                .min_w_0()
                                .gap(theme::spacing::XS)
                                .child(
                                    div()
                                        .text_size(theme::typography::FIELD_LABEL.size)
                                        .line_height(theme::typography::FIELD_LABEL.line_height)
                                        .font_medium()
                                        .child(label.clone()),
                                )
                                .child(
                                    div()
                                        .id(format!("font-effective-{}", target.index()))
                                        .test_support()
                                        .min_w_0()
                                        .whitespace_nowrap()
                                        .text_ellipsis()
                                        .text_size(theme::typography::LABEL_SMALL.size)
                                        .line_height(theme::typography::LABEL_SMALL.line_height)
                                        .text_color(tokens.on_surface_variant)
                                        .aria_label(format!("{effective_label}: {effective}"))
                                        .child(format!("{effective_label}: {effective}")),
                                ),
                        )
                        .child(
                            div()
                                .min_w_0()
                                .when(narrow, |control| control.w_full())
                                .when(!narrow, |control| control.w(px(260.)).flex_none())
                                .child(value_select(
                                    format!("font-{}", target.index()),
                                    &selector,
                                    label,
                                    cx,
                                )),
                        ),
                )
                .child(
                    div()
                        .id(format!("font-sample-{}", target.index()))
                        .test_support()
                        .w_full()
                        .min_w_0()
                        .py(px(4.))
                        .text_size(px(13.))
                        .line_height(px(22.))
                        .text_color(tokens.on_surface_variant)
                        .font_family(effective)
                        .child(sample),
                ),
        );
    }
    page
}

impl SettingsView {
    /// TestPlatform has no installed OS font catalogue; exercise the actual
    /// searchable controls with deterministic names, using its test fonts.
    #[cfg(test)]
    pub(super) fn set_test_font_names(&mut self, names: Vec<String>) {
        self.names = Some(names);
    }
}
