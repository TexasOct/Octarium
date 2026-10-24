use super::super::{ShellLabels, ShellSlots, ShellView, SubagentsLauncher};
use gpui_kit::{
    AppContext as _, Context, Entity, IntoElement, Render, Styled as _, TestAppContext,
    VisualTestContext, Window, div,
};

/// An empty retained view standing in for a host-owned pane slot.
pub(super) struct Child;

impl Render for Child {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().size_full()
    }
}

/// One shell window, optionally carrying the host's launcher projection.
pub(super) fn shell(
    cx: &mut TestAppContext,
    launcher: Option<SubagentsLauncher>,
) -> (Entity<ShellView>, &mut VisualTestContext) {
    let (view, cx) = bare_shell(cx);
    view.update(cx, |view, cx| view.set_subagents_launcher(launcher, cx));
    (view, cx)
}

pub(super) fn bare_shell(cx: &mut TestAppContext) -> (Entity<ShellView>, &mut VisualTestContext) {
    cx.update(|cx| {
        gpui_kit::init(cx);
        minipi_ui_theme::register_themes(cx);
        cx.set_reduce_motion(true);
    });
    let (view, cx) = cx.add_window_view(|_, cx| {
        let navigator = cx.new(|_| Child).into();
        let center = cx.new(|_| Child).into();
        ShellView::new(
            ShellSlots {
                navigator,
                center,
                workspace: Some(cx.new(|_| Child).into()),
            },
            ShellLabels {
                sessions: "Sessions".into(),
                files: "Files".into(),
                settings: "Settings".into(),
                dismiss: "Dismiss".into(),
                new_session: "New session".into(),
                subagents: "Subagents".into(),
            },
            cx,
        )
    });
    (view, cx)
}
