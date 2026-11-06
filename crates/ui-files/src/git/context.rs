//! Title-bar context shares the retained observation, never runs a Git query.
use gpui_kit::{
    AnyElement, App, Context, Entity, InteractiveElement as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _,
    Window,
    assets::IconName,
    component::{Icon, StyledExt as _, scroll::ScrollableElement as _},
    div, rems,
};
use octarium_component::{
    clipboard::CopyButton,
    controls::{context_trigger, quiet_action},
    overlay::{framed_popover, tooltip},
};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::{MaterialTokens, typography};

use super::GitPane;

pub(crate) struct GitContext {
    pane: Entity<GitPane>,
    pub(super) open: bool,
    _observation: Subscription,
}
impl GitContext {
    pub(crate) fn close(&mut self, cx: &mut Context<Self>) {
        if self.open {
            self.open = false;
            cx.notify();
        }
    }
    pub(crate) fn new(pane: Entity<GitPane>, cx: &mut Context<Self>) -> Self {
        let observation = cx.observe(&pane, |_, _, cx| cx.notify());
        Self {
            pane,
            open: false,
            _observation: observation,
        }
    }
}
fn short_ref(reference: &str) -> &str {
    reference
        .strip_prefix("refs/heads/")
        .or_else(|| reference.strip_prefix("refs/remotes/"))
        .unwrap_or(reference)
}
fn section(label: String, count: usize, tokens: &MaterialTokens) -> impl IntoElement {
    div()
        .h_flex()
        .gap_2()
        .px_3()
        .pt_3()
        .pb_1()
        .text_size(typography::INTERFACE_SECONDARY.size)
        .line_height(typography::INTERFACE_SECONDARY.line_height)
        .text_color(tokens.on_surface_variant)
        .child(div().flex_1().child(label))
        .child(count.to_string())
}
fn text(
    id: String,
    value: String,
    tokens: &MaterialTokens,
) -> impl IntoElement + gpui_kit::Styled + gpui_kit::StatefulInteractiveElement {
    full_text(id, value.clone(), value, tokens)
}
fn full_text(
    id: String,
    value: String,
    full: String,
    tokens: &MaterialTokens,
) -> impl IntoElement + gpui_kit::Styled + gpui_kit::StatefulInteractiveElement {
    div()
        .id(id)
        .test_support()
        .flex_1()
        .min_w_0()
        .truncate()
        .aria_label(full.clone())
        .tooltip(move |window, cx| tooltip(full.clone()).build(window, cx))
        .text_color(tokens.on_surface)
        .child(value)
}
fn details(handle: &Entity<GitPane>, cx: &App) -> AnyElement {
    let pane = handle.read(cx);
    let Some(observation) = pane.observation.as_ref() else {
        return div().into_any_element();
    };
    let tokens = MaterialTokens::current(cx);
    let primary = typography::INTERFACE_PRIMARY;
    let secondary = typography::INTERFACE_SECONDARY;
    let head = &observation.value.status.head;
    let branch = head
        .branch
        .clone()
        .unwrap_or_else(|| pane.text(MessageId::GitDetached));
    let path = observation.repository.worktree_root.display().to_string();
    let name = observation
        .repository
        .worktree_root
        .file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned();
    let mut content = div()
        .v_flex()
        .min_w_0()
        .pb_2()
        .child(
            div()
                .v_flex()
                .gap_1()
                .px_3()
                .py_3()
                .border_b_1()
                .border_color(tokens.outline_variant)
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .min_w_0()
                        .child(
                            Icon::new(IconName::GitBranch)
                                .size(typography::INTERFACE_ICON)
                                .text_color(tokens.on_surface_variant),
                        )
                        .child(text("git-context-branch".into(), branch, &tokens).font_medium())
                        .child(CopyButton::new(
                            "git-context-copy-root",
                            observation
                                .repository
                                .worktree_root
                                .to_str()
                                .map(|s| s.to_owned().into()),
                            pane.text(MessageId::GitCopyPath),
                        )),
                )
                .child(
                    div()
                        .h_flex()
                        .gap_2()
                        .text_size(secondary.size)
                        .line_height(secondary.line_height)
                        .text_color(tokens.on_surface_variant)
                        .child(
                            text("git-context-root".into(), path, &tokens)
                                .text_color(tokens.on_surface_variant),
                        ),
                )
                .children(head.oid.is_none().then(|| {
                    div()
                        .text_size(secondary.size)
                        .text_color(tokens.on_surface_variant)
                        .child(pane.text(MessageId::GitUnborn))
                })),
        )
        .child(section(
            pane.text(MessageId::GitBranches),
            observation.value.branches.len(),
            &tokens,
        ));
    let mut branches = observation.value.branches.iter().collect::<Vec<_>>();
    branches.sort_by_key(|branch| (branch.remote, !branch.current));
    for branch in branches.into_iter().take(20) {
        let reference = branch.reference.clone();
        content = content.child(
            div()
                .id(format!("git-context-ref-{reference}"))
                .test_support()
                .h_flex()
                .min_w_0()
                .gap_2()
                .px_3()
                .py_1()
                .child(
                    div()
                        .w_4()
                        .flex_shrink_0()
                        .children(branch.current.then(|| {
                            Icon::new(IconName::Check)
                                .size(typography::INTERFACE_ICON)
                                .text_color(tokens.on_surface_variant)
                        })),
                )
                .child(full_text(
                    format!("git-context-ref-name-{reference}"),
                    short_ref(&reference).to_owned(),
                    reference.clone(),
                    &tokens,
                ))
                .children(branch.current.then(|| {
                    div()
                        .flex_shrink_0()
                        .text_size(secondary.size)
                        .text_color(tokens.on_surface_variant)
                        .child(pane.text(MessageId::GitCurrent))
                }))
                .child(CopyButton::new(
                    format!("git-context-copy-ref-{reference}"),
                    Some(reference.into()),
                    pane.text(MessageId::GitCopyBranch),
                )),
        );
    }
    if observation.value.branches.len() > 20 {
        content = content.child(
            div()
                .px_3()
                .py_1()
                .text_size(secondary.size)
                .text_color(tokens.on_surface_variant)
                .child(pane.text(MessageId::GitContextBranchLimit)),
        );
    }
    if observation.value.branches.is_empty() {
        content = content.child(
            div()
                .px_3()
                .py_1()
                .text_color(tokens.on_surface_variant)
                .child(pane.text(MessageId::GitNoBranches)),
        );
    }
    content = content.child(section(
        pane.text(MessageId::GitWorktrees),
        observation.value.worktrees.len(),
        &tokens,
    ));
    let mut worktrees = observation.value.worktrees.iter().collect::<Vec<_>>();
    worktrees.sort_by_key(|tree| {
        (
            tree.path != observation.repository.worktree_root,
            !tree.main,
        )
    });
    for tree in worktrees {
        let full = tree.path.display().to_string();
        let current = tree.path == observation.repository.worktree_root;
        let name = tree
            .path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let id = format!("git-context-tree-{:?}", tree.path);
        content = content.child(
            div()
                .id(id.clone())
                .test_support()
                .v_flex()
                .min_w_0()
                .px_3()
                .py_2()
                .gap_1()
                .child(
                    div()
                        .h_flex()
                        .min_w_0()
                        .gap_2()
                        .child(
                            Icon::new(IconName::Folder)
                                .size(typography::INTERFACE_ICON)
                                .text_color(tokens.on_surface_variant),
                        )
                        .child(text(format!("{id}-name"), name, &tokens))
                        .children(current.then(|| {
                            div()
                                .flex_shrink_0()
                                .text_size(secondary.size)
                                .text_color(tokens.on_surface_variant)
                                .child(pane.text(MessageId::GitCurrent))
                        }))
                        .children(tree.main.then(|| {
                            div()
                                .flex_shrink_0()
                                .text_size(secondary.size)
                                .text_color(tokens.on_surface_variant)
                                .child(pane.text(MessageId::GitMainWorktree))
                        }))
                        .child(CopyButton::new(
                            format!("{id}-copy"),
                            tree.path.to_str().map(|s| s.to_owned().into()),
                            pane.text(MessageId::GitCopyPath),
                        )),
                )
                .child(
                    text(format!("{id}-path"), full, &tokens)
                        .text_size(secondary.size)
                        .line_height(secondary.line_height)
                        .text_color(tokens.on_surface_variant),
                ),
        );
    }
    content = content.child(section(
        pane.text(MessageId::GitRemote),
        observation.value.remotes.len(),
        &tokens,
    ));
    // URLs may contain credentials. Only configured names belong in this popup.
    for remote in &observation.value.remotes {
        content = content.child(div().px_3().py_1().min_w_0().child(text(
            format!("git-context-remote-{}", remote.name),
            remote.name.clone(),
            &tokens,
        )));
    }
    if observation.value.remotes.is_empty() {
        content = content.child(
            div()
                .px_3()
                .py_1()
                .text_size(secondary.size)
                .text_color(tokens.on_surface_variant)
                .child(pane.text(MessageId::GitNoRemotes)),
        );
    }
    let refresh = pane.text(MessageId::GitRefresh);
    let handle = handle.clone();
    div()
        .id("git-context-details")
        .test_support()
        .v_flex()
        .w(rems(28.))
        .max_w_full()
        .min_w_0()
        .text_size(primary.size)
        .line_height(primary.line_height)
        .text_color(tokens.on_surface)
        .child(content.max_h(rems(30.)).overflow_y_scrollbar())
        .child(
            div()
                .h_flex()
                .px_2()
                .py_2()
                .border_t_1()
                .border_color(tokens.outline_variant)
                .child(
                    quiet_action("git-context-refresh")
                        .icon(IconName::RefreshCw)
                        .label(refresh)
                        .on_click(move |_, window, cx| {
                            handle.update(cx, |pane, cx| pane.refresh_explicit(window, cx))
                        }),
                ),
        )
        .aria_label(name)
        .into_any_element()
}
impl Render for GitContext {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let pane = self.pane.read(cx);
        let Some(observation) = pane.observation.as_ref() else {
            return div().into_any_element();
        };
        let branch = observation
            .value
            .status
            .head
            .branch
            .clone()
            .unwrap_or_else(|| pane.text(MessageId::GitDetached));
        let name = observation
            .repository
            .worktree_root
            .file_name()
            .unwrap_or_default()
            .to_string_lossy();
        let caption = format!(
            "{branch} · {name}{}",
            if pane.error.is_some() { " !" } else { "" }
        );
        let label = format!("{} · {caption}", pane.text(MessageId::GitContext));
        let handle = self.pane.clone();
        let tokens = MaterialTokens::current(cx);
        framed_popover("git-context-popup", cx)
            .open(self.open)
            .on_open_change(cx.listener(|this, open, _, cx| {
                this.open = *open;
                cx.notify();
            }))
            .trigger(
                context_trigger("git-context-trigger", &tokens, cx)
                    .icon(IconName::GitBranch)
                    .label(caption)
                    .max_w(rems(22.))
                    .overflow_hidden()
                    .child(Icon::new(IconName::ChevronDown).size(typography::INTERFACE_ICON))
                    .accessibility_label(label),
            )
            .content(move |_, _, cx| details(&handle, cx))
            .into_any_element()
    }
}
