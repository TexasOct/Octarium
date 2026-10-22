//! Font page leaves: inherit/saved choices, effective-family copy and samples.
use super::SettingsView;
use crate::SettingsIntent;
use gpui_kit::StatefulInteractiveElement as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::{
    Context, InteractiveElement as _, IntoElement, ParentElement as _, Styled as _,
    TestSupportExt as _, Window, div,
};
use minipi_domain::settings::fonts::FontTarget;
use minipi_i18n::message::MessageId;
use minipi_ui::components::selector::{Choice, select};
use minipi_ui::theme::{self, MaterialTokens};
use std::rc::Rc;

pub(super) fn page(
    view: &mut SettingsView,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> impl IntoElement + use<> {
    let tokens = MaterialTokens::current(cx);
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
        // active theme's system family; the sample and copy show that value.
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
                .child(
                    div()
                        .h_flex()
                        .justify_between()
                        .gap(theme::spacing::SM)
                        .child(
                            div()
                                .text_size(theme::typography::LABEL_MEDIUM.size)
                                .font_medium()
                                .child(label.clone()),
                        )
                        .child(
                            div()
                                .id(format!("font-effective-{}", target.index()))
                                .test_support()
                                .text_size(theme::typography::LABEL_SMALL.size)
                                .text_color(tokens.on_surface_variant)
                                .aria_label(format!("{effective_label}: {effective}"))
                                .child(format!("{effective_label}: {effective}")),
                        ),
                )
                .child(select(
                    format!("font-{}", target.index()),
                    &selector,
                    label,
                    cx,
                ))
                .child(
                    div()
                        .id(format!("font-sample-{}", target.index()))
                        .test_support()
                        .w_full()
                        .p(theme::spacing::MD)
                        .rounded(theme::shape::CONTROL)
                        .bg(tokens.surface_container_low)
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
