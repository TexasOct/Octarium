use std::{rc::Rc, sync::Arc};

use gpui_kit::{AppContext as _, TestAppContext};
use octarium_api::{
    BackendError, ErrorCode,
    git::{GitMutation, GitMutationReceipt},
};

use super::snapshot;
use crate::{
    FilesNavigator, WorkspaceService,
    git::{GitCompletion, GitJob, GitPane, GitScope, GitService},
};
struct Never;
impl GitService for Never {
    fn prepare(&self, _: Option<GitMutation>) -> Box<dyn GitJob> {
        panic!("no job expected")
    }
}

struct EmptyFiles;
impl crate::client::FilePolicyFactory for EmptyFiles {
    fn resolve(
        &self,
        _: &octarium_domain::workspace::WorkspaceId,
        _: &octarium_domain::workspace::WorkspaceFileId,
    ) -> Result<Box<dyn crate::client::ResolveFileJob>, String> {
        Err("no open expected".into())
    }
    fn bind(
        &self,
        _: &octarium_domain::workspace::WorkspaceId,
        _: &octarium_domain::workspace::WorkspaceFileId,
    ) -> Result<Box<dyn crate::client::FilePolicy>, String> {
        Err("no open expected".into())
    }
}
struct FileOnly(crate::FilesSurface);
impl gpui_kit::Render for FileOnly {
    fn render(
        &mut self,
        _: &mut gpui_kit::Window,
        _: &mut gpui_kit::Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::{ParentElement as _, Styled as _};
        gpui_kit::div().size_full().child(self.0.mount())
    }
}
#[gpui_kit::test]
fn files_mount_remains_only_the_original_tree_even_with_git_attached(cx: &mut TestAppContext) {
    use gpui_kit::test::TestWindowExt as _;
    cx.update(gpui_kit::init);
    let scope = snapshot().workspace;
    let (host, cx) = cx.add_window_view(|window, cx| {
        let files = crate::FilesSurface::new_inactive(
            WorkspaceService::new(scope.workspace.clone(), |_| Ok(Vec::new()))
                .with_root("/repo".into()),
            Arc::new(EmptyFiles),
            "repo".into(),
            Vec::new(),
            window,
            cx,
        )
        .unwrap();
        files.attach_git(scope, Arc::new(Never), window, cx);
        FileOnly(files)
    });
    cx.update(|window, cx| {
        window.render_frame(cx);
        window.render_frame(cx);
        assert!(window.try_find("files-card-gutter").is_some());
        for id in ["git-all", "git-status", "git-changes", "git-commit-footer"] {
            assert!(
                window.try_find(id).is_none(),
                "{id} must not be under Files"
            );
        }
        assert!(host.read(cx).0.git_mount(cx).is_some());
    });
}

#[gpui_kit::test]
fn original_write_success_is_distinct_from_read_failure_and_foreign_receipt(
    cx: &mut TestAppContext,
) {
    cx.update(gpui_kit::init);
    let original = snapshot();
    let key = original.workspace.clone();
    let (pane, cx) = cx.add_window_view(|window, cx| {
        let navigator = cx.new(|cx| {
            FilesNavigator::new_inactive(
                WorkspaceService::new(key.workspace.clone(), |_| Ok(Vec::new())),
                "repo",
                Vec::new(),
                Rc::new(|_, _, _| {}),
                window,
                cx,
            )
            .unwrap()
        });
        GitPane::new(
            Arc::new(Never),
            navigator,
            GitScope {
                workspace: key,
                root: "/repo".into(),
            },
            Rc::new(|_, _, _| {}),
            Rc::new(|_, _| false),
            window,
            cx,
        )
    });
    pane.update_in(cx, |pane, window, cx| {
        pane.apply(
            GitCompletion {
                mutation: None,
                observation: Ok(original.clone()),
            },
            window,
            cx,
        );
        let receipt = GitMutationReceipt {
            service: original.service.clone(),
            workspace: original.workspace.clone(),
            repository: original.repository.clone(),
            revision: 2,
        };
        pane.apply(
            GitCompletion {
                mutation: Some(Ok(receipt.clone())),
                observation: Err(BackendError::new(
                    ErrorCode::ReadFailed,
                    "read failed after write",
                )),
            },
            window,
            cx,
        );
        assert_eq!(
            pane.notice,
            Some(octarium_i18n::message::MessageId::GitWriteRefreshFailed)
        );
        assert_eq!(
            pane.observation.as_ref().unwrap().revision,
            1,
            "last good observation remains explicitly stale"
        );
        let mut foreign = receipt;
        foreign.service.epoch += 1;
        let mut fresh = original.clone();
        fresh.revision = 3;
        pane.apply(
            GitCompletion {
                mutation: Some(Ok(foreign)),
                observation: Ok(fresh),
            },
            window,
            cx,
        );
        assert_eq!(pane.error.as_ref().unwrap().code, ErrorCode::WrongBackend);
        assert_eq!(pane.observation.as_ref().unwrap().revision, 1);
        pane.apply(
            GitCompletion {
                mutation: Some(Err(BackendError::new(
                    ErrorCode::DeadlineExceeded,
                    "interrupted",
                ))),
                observation: Err(BackendError::new(ErrorCode::Cancelled, "cancelled")),
            },
            window,
            cx,
        );
        assert_eq!(
            pane.notice,
            Some(octarium_i18n::message::MessageId::GitMutationUncertain)
        );
        assert_eq!(pane.error.as_ref().unwrap().code, ErrorCode::Cancelled);
    });
}
