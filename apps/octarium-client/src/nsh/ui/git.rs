//! Bounded, read-only Git pane. Exact returned targets, never display labels,
//! are captured for history and immutable first-parent file reads.
use std::{
    hash::{Hash, Hasher},
    rc::Rc,
};

use nsh_core::prelude::*;
use octarium_api::git::{GitCommitFile, GitCommitTarget, GitDiffContent};

use super::{
    shell::{
        layout::Layout,
        style::{self, ModernStyled, dimension, space},
    },
    state::ViewState,
};
use crate::nsh::controller::git::{GitAction, GitIntent, GitScope, GitView};

// Row ownership follows immutable authority, not an individual read operation.
#[derive(Clone, PartialEq, Eq)]
struct HistoryIdentity(GitScope, GitCommitTarget);
impl Hash for HistoryIdentity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.workspace.hash(state);
        self.0.request.hash(state);
        self.0.incarnation.hash(state);
        self.1.workspace.hash(state);
        self.1.service.hash(state);
        self.1.repository.common_directory.hash(state);
        self.1.repository.git_directory.hash(state);
        self.1.repository.worktree_root.hash(state);
        self.1.repository.workspace_root.hash(state);
        self.1.commit.oid.hash(state);
    }
}

#[derive(Clone, PartialEq, Eq)]
struct FileIdentity(HistoryIdentity, GitCommitFile);
impl Hash for FileIdentity {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.0.hash(state);
        self.1.path.as_bytes().hash(state);
        self.1
            .original_path
            .as_ref()
            .map(|path| path.as_bytes())
            .hash(state);
    }
}

fn history_available(view: &GitView, identity: &HistoryIdentity) -> bool {
    !view.loading
        && view.scope.as_ref() == Some(&identity.0)
        && view.snapshot.as_ref().is_some_and(|snapshot| {
            snapshot.workspace == identity.1.workspace
                && snapshot.service == identity.1.service
                && snapshot.repository == identity.1.repository
                && snapshot.value.log.contains(&identity.1.commit)
        })
}

fn file_available(view: &GitView, identity: &FileIdentity) -> bool {
    history_available(view, &identity.0)
        && view.target.as_ref() == Some(&identity.0.1)
        && view.changes.as_ref().is_some_and(|changes| {
            changes.commit == identity.0.1.commit && changes.files.contains(&identity.1)
        })
}

pub(crate) fn git_panel(state: ViewState, layout: Layout) -> impl IntoElement {
    let model = state.model;
    let connection = state.connection.clone();
    let refused = signal(None::<(crate::nsh::controller::git::GitScope, String)>);
    let submit = Rc::new(move |intent: GitIntent| {
        let scope = intent.scope.clone();
        let result = connection
            .as_ref()
            .ok_or_else(|| "Git connection unavailable".to_owned())
            .and_then(|connection| connection.git_intent(intent));
        refused.set(result.err().map(|error| (scope, error)));
    });
    let refresh = submit.clone();
    let history = submit.clone();
    let files = submit;
    let visible = layout.git_visible;
    let desktop = layout.desktop;
    let width = layout.navigation_width;
    let composing = state.composing;
    let file_composing = state.file_composing;
    let disabled = computed(move || {
        composing.get()
            || file_composing.get()
            || model.with(|m| m.git.loading || m.git.scope.is_none())
    });
    view().flex_col().flex_none()
        .w(move || px(if desktop.get() { dimension::AUXILIARY_MIN } else { width.get() }))
        .h_full().min_h(px(0.0)).modern_pane()
        .style_when(move || !visible.get(), |s| s.hidden())
        .child(view().flex_row().items_center().p(px(space::SM))
            .child(text("Git · read only").modern_secondary().flex_1())
            .child(read_button().disabled(move || disabled.get()).on_press(move || {
                let view = model.get_untracked().git;
                if let Some(scope) = view.scope { refresh(GitIntent { scope, generation: view.generation, action: GitAction::Observe }); }
            }).child(text("Refresh"))))
        .child(text(move || model.with(|m| {
            refused.get().filter(|(scope, _)| m.git.scope.as_ref() == Some(scope)).map(|(_, error)| error)
                .or_else(|| m.git.error.clone()).unwrap_or_else(|| {
                    if m.git.scope.is_none() { "Select a workspace · Git unavailable".into() }
                    else if m.git.loading { "Reading Git…".into() }
                    else { "Manual refresh · disk/index only".into() }
                })
        })).modern_secondary().px(px(space::SM)))
        .child(scroll().flex_1().min_h(px(0.0)).child(
            view().p(px(space::SM)).gap(px(space::SM))
                .child(text(move || model.with(|m| m.git.snapshot.as_ref().map_or_else(String::new, |s| {
                    let head = &s.value.status.head;
                    format!("{}\nHEAD {}\nStatus · workspace subtree (first 200 paths)\n{}", head.branch.as_deref().unwrap_or("Detached / unborn HEAD"), head.oid.as_deref().unwrap_or("No commits"),
                        if s.value.status.is_clean() { "Clean in this scope".into() } else {
                            s.value.status.paths.iter().take(200).map(|p| format!("{:?} / {:?}  {}", p.index, p.worktree, String::from_utf8_lossy(p.path.as_bytes()))).collect::<Vec<_>>().join("\n")
                        })
                }))).modern_secondary())
                .child(text("History · repository-wide · up to 100 commits").modern_secondary())
                .child(text(move || model.with(|m| if m.git.snapshot.as_ref().is_some_and(|s| s.value.log.is_empty()) { "No local commits" } else { "" })).modern_secondary())
                .child(each(move || model.with(|m| m.git.scope.as_ref().zip(m.git.snapshot.as_ref()).map(|(scope, snapshot)| snapshot.value.log.iter().take(100).map(|commit| (scope.clone(), m.git.generation, GitCommitTarget {
                    service: snapshot.service.clone(), workspace: snapshot.workspace.clone(), repository: snapshot.repository.clone(), commit: commit.clone(),
                })).collect::<Vec<_>>()).unwrap_or_default()), |row| HistoryIdentity(row.0.clone(), row.2.clone()), move |commit, _| {
                    let history = history.clone();
                    let row = commit.get_untracked();
                    let identity = Rc::new(HistoryIdentity(row.0, row.2));
                    let enabled_identity = identity.clone();
                    read_button().disabled(move || disabled.get()
                        || !model.with(|m| history_available(&m.git, &enabled_identity)))
                        .selected(move || model.with(|m| m.git.target.as_ref().is_some_and(|t| *t == commit.get().2)))
                        .on_press(move || {
                            let row = commit.get_untracked();
                            let current = model.get_untracked().git;
                            if disabled.get_untracked() || row.0 != identity.0 || row.2 != identity.1
                                || row.1 != current.generation || !history_available(&current, &identity) { return; }
                            // Activation captures one immutable intent. A queued intent never
                            // rereads generation; native pre-callback press timing is not a token.
                            history(GitIntent { scope: identity.0.clone(), generation: current.generation,
                                action: GitAction::Changes(identity.1.clone()) });
                        }).child(text(move || { let c = commit.get().2.commit; format!("{} · {}", c.oid.chars().take(8).collect::<String>(), c.subject) }))
                }))
                .child(text(move || model.with(|m| m.git.changes.as_ref().map_or_else(String::new, |changes| format!("Commit files · {}\nFirst parent / empty tree · {} files{}", changes.commit.subject, changes.files.len(), if changes.files.len() > 200 { " · first 200 shown" } else { "" })))).modern_secondary())
                .child(text(move || model.with(|m| if m.git.changes.as_ref().is_some_and(|c| c.files.is_empty()) { "No changed files in this commit" } else { "" })).modern_secondary())
                .child(each(move || model.with(|m| m.git.scope.as_ref().zip(m.git.target.as_ref()).zip(m.git.changes.as_ref()).map(|((scope, target), changes)| changes.files.iter().take(200).map(|file| (scope.clone(), m.git.generation, target.clone(), file.clone())).collect::<Vec<_>>()).unwrap_or_default()), |row| FileIdentity(HistoryIdentity(row.0.clone(), row.2.clone()), row.3.clone()), move |file, _| {
                    let files = files.clone();
                    let row = file.get_untracked();
                    let identity = Rc::new(FileIdentity(HistoryIdentity(row.0, row.2), row.3));
                    let enabled_identity = identity.clone();
                    read_button().disabled(move || disabled.get()
                        || !model.with(|m| file_available(&m.git, &enabled_identity))).on_press(move || {
                        let row = file.get_untracked();
                        let current = model.get_untracked().git;
                        if disabled.get_untracked() || row.0 != identity.0.0 || row.2 != identity.0.1
                            || row.3 != identity.1 || row.1 != current.generation
                            || !file_available(&current, &identity) { return; }
                        files(GitIntent { scope: identity.0.0.clone(), generation: current.generation,
                            action: GitAction::Diff(identity.0.1.clone(), identity.1.clone()) });
                    }).child(text(move || { let f = file.get().3; format!("{:?}  {}", f.change, String::from_utf8_lossy(f.path.as_bytes())) }))
                }))
                .child(text(move || model.with(|m| m.git.diff.as_ref().map_or_else(String::new, |diff| match &diff.content {
                    GitDiffContent::Text(patch) | GitDiffContent::Sides { patch, .. } => patch.clone(),
                    GitDiffContent::Binary { before_bytes, after_bytes } => format!("Binary · {before_bytes} → {after_bytes} bytes"),
                    GitDiffContent::TooLarge { actual_bytes, limit } => format!("Diff too large · {actual_bytes} bytes · limit {limit}"),
                    GitDiffContent::UnsupportedEncoding => "Unsupported text encoding".into(),
                    GitDiffContent::Submodule => "Submodule change".into(),
                    GitDiffContent::MetadataOnly => "Metadata-only change".into(),
                }))).modern_secondary())
        ))
}

fn read_button() -> nsh_base::ButtonElement {
    nsh_base::button()
        .min_h(px(dimension::CONTROL))
        .px(px(space::SM))
        .modern_type(style::typography::UI)
        .text_color(style::color(style::ColorRole::Text))
        .hover(|s| s.bg(style::color(style::ColorRole::Hover)))
        .active(|s| s.bg(style::color(style::ColorRole::Raised)))
        .focus(|s| {
            s.border(px(dimension::BORDER))
                .border_color(style::color(style::ColorRole::Focus))
        })
        .disabled_style(|s| s.opacity(0.5))
        .selected_style(|s| s.bg(style::color(style::ColorRole::Raised)))
}
