//! Project-default agent picker, before its agent-owned model catalog.
use super::*;

impl NewWorkspacePage {
    pub(super) fn render_agent_control(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<gpui_kit::AnyElement> {
        if self.agents.is_empty() {
            return None;
        }
        let selected = self.agent.clone();
        let enabled = !self.busy && !self.catalog_loading;
        let mut i18n = octarium_i18n::I18n::new(self.locale);
        let label: SharedString = i18n.tr(MessageId::SessionAgentSelect, &[]).into();
        let value = self
            .agents
            .iter()
            .find(|option| Some(&option.key) == selected.as_ref())
            .map(|option| option.name.clone())
            .or(selected.clone())
            .unwrap_or_default();
        let choices = self
            .agents
            .iter()
            .map(|agent| {
                let mut choice = PickerChoice::new(
                    format!("workspace-create-agent-option-{}", agent.key),
                    agent.key.clone(),
                    agent.name.clone(),
                );
                choice.checked = selected.as_ref() == Some(&agent.key);
                choice.disabled = !enabled || !agent.available;
                choice.detail = agent.unavailable_reason.clone().map(Into::into);
                choice
            })
            .collect();
        let picker = self
            .agent_picker
            .get_or_insert_with(|| {
                let weak = cx.weak_entity();
                Picker::new(
                    PickerOptions {
                        popup_id: "workspace-create-agent-popover".into(),
                        content_id: "workspace-create-agent-popup".into(),
                        focus_id: "workspace-create-agent-trigger-focus".into(),
                        trigger_id: "workspace-create-agent".into(),
                        search_placeholder: String::new().into(),
                        empty: String::new().into(),
                        searchable: false,
                        max_width: Some(gpui_kit::rems(18.)),
                        content_width: None,
                        fit_content: true,
                    },
                    Rc::new(move |agent, window, cx| {
                        let _ = weak.update(cx, |page, cx| {
                            page.choose_agent(agent, cx);
                            page.focus(window, cx);
                        });
                    }),
                    None,
                    window,
                    cx,
                )
            })
            .clone();
        Some(picker.update(cx, |picker, cx| {
            picker.sync(choices, selected, enabled, String::new().into(), window, cx);
            picker.element(
                &MaterialTokens::current(cx),
                label.clone(),
                label,
                octarium_ui_composer::composer::setting_value(
                    "workspace-create-agent-value",
                    value,
                ),
                !enabled,
                None,
                window,
                cx,
            )
        }))
    }
}
