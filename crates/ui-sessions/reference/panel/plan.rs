//! Read-only, bounded plan shelf; reported step state never becomes a command.
use gpui_kit::{
    AnyElement, App, InteractiveElement as _, IntoElement as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, component::StyledExt as _,
    div, rems,
};
use octarium_domain::session::plan::PlanStepStatus;

use super::SessionPanel;
use crate::{
    i18n::message::MessageId,
    theme::{self, MaterialTokens},
};

impl SessionPanel {
    pub(super) fn render_plan(&self, tokens: &MaterialTokens, cx: &App) -> Option<AnyElement> {
        let resource = self.resource.read(cx);
        let plan = resource.conversation()?.plan.as_ref()?;
        if plan.steps.is_empty() && plan.explanation.as_deref().is_none_or(str::is_empty) {
            return None;
        }
        let mut shelf = div()
            .id("session-plan")
            .w_full()
            .min_w_0()
            .flex_shrink_0()
            .max_h(rems(8.))
            .overflow_y_scroll()
            .v_flex()
            .gap(theme::spacing::XS)
            .px(theme::spacing::MD)
            .py(theme::spacing::SM)
            .border_t_1()
            .border_color(tokens.outline_variant)
            .aria_label(self.text(MessageId::SessionPlanTitle))
            .child(
                div()
                    .text_size(theme::typography::INTERFACE_SECONDARY.size)
                    .font_semibold()
                    .text_color(tokens.on_surface_variant)
                    .child(self.text(MessageId::SessionPlanTitle)),
            );
        if let Some(explanation) = plan.explanation.as_ref().filter(|text| !text.is_empty()) {
            shelf = shelf.child(
                div()
                    .text_size(theme::typography::INTERFACE_SECONDARY.size)
                    .text_color(tokens.on_surface_variant)
                    .child(explanation.clone()),
            );
        }
        for (index, step) in plan.steps.iter().enumerate() {
            let (label, color) = match step.status {
                PlanStepStatus::Pending => {
                    (MessageId::SessionPlanPending, tokens.on_surface_variant)
                }
                PlanStepStatus::Running => (MessageId::SessionPlanRunning, tokens.primary),
                PlanStepStatus::Completed => {
                    (MessageId::SessionPlanCompleted, tokens.on_surface_variant)
                }
            };
            let label = self.text(label);
            shelf = shelf.child(
                div()
                    .id(("session-plan-step", index))
                    .aria_label(format!("{}: {}", label, step.text))
                    .h_flex()
                    .items_start()
                    .gap(theme::spacing::SM)
                    .min_w_0()
                    .text_size(theme::typography::INTERFACE_SECONDARY.size)
                    .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
                    .child(div().flex_shrink_0().text_color(color).child(label))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .text_color(tokens.on_surface)
                            .child(step.text.clone()),
                    )
                    .test_support(),
            );
        }
        Some(shelf.test_support().into_any_element())
    }
}
