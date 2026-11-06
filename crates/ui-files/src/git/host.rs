//! Captured commit requests and generic Dock registration. File/Git view state
//! stays with its original owner; this codec never grants repository authority.
use std::{rc::Rc, sync::Arc};

use gpui_kit::{App, AppContext as _, Entity, Window};
use octarium_api::git::GitCommitTarget;
use octarium_domain::settings::locale::SupportedLocale;
use octarium_ui_framework::{
    HostScope, PanelKey, PanelKind, PanelPresentation, PanelRegistration, PanelRegistry,
};

use super::{GitService, diff::CommitDiffWindow};
pub const COMMIT_KIND: &str = "git-commit.v1";
#[derive(Clone)]
pub struct CommitOpenRequest {
    pub(crate) target: GitCommitTarget,
    pub(crate) service: Arc<dyn GitService>,
    pub(crate) locale: SupportedLocale,
    pub(crate) owner: Rc<()>,
    pub(super) windows: super::diff::NativeWindows,
}
impl std::fmt::Debug for CommitOpenRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("CommitOpenRequest")
            .field("commit", &self.target.commit.oid)
            .finish_non_exhaustive()
    }
}
impl CommitOpenRequest {
    pub fn oid(&self) -> &str {
        &self.target.commit.oid
    }
}
fn valid_oid(oid: &str) -> bool {
    matches!(oid.len(), 40 | 64) && oid.bytes().all(|b| b.is_ascii_hexdigit())
}
pub fn commit_key(scope: HostScope, oid: &str) -> Result<PanelKey, String> {
    if !valid_oid(oid) {
        return Err("invalid captured commit OID".into());
    }
    PanelKey::new(scope, PanelKind::new(COMMIT_KIND)?, oid)
}
pub fn register_commit_kind(registry: &mut PanelRegistry) -> Result<(), String> {
    registry.register_kind(
        PanelKind::new(COMMIT_KIND)?,
        "GitCommitPanel",
        |scope, value| commit_key(scope, value["id"].as_str().ok_or("missing commit OID")?),
        |key| Ok(serde_json::json!({"kind":COMMIT_KIND,"id":key.id()})),
    )
}
#[derive(Clone)]
pub struct CommitPage {
    view: Entity<CommitDiffWindow>,
    request: CommitOpenRequest,
}
impl CommitPage {
    pub(crate) fn new(request: CommitOpenRequest, window: &mut Window, cx: &mut App) -> Self {
        let view = cx.new(|cx| {
            CommitDiffWindow::new_docked(
                request.service.clone(),
                request.target.clone(),
                request.locale,
                window,
                cx,
            )
        });
        view.update(cx, |view, cx| {
            view.native_windows = request.windows.clone();
            view.initialize(window, cx);
        });
        Self { view, request }
    }
    pub fn registration(
        &self,
        scope: HostScope,
        cx: &mut App,
    ) -> Result<PanelRegistration, String> {
        let key = commit_key(scope, &self.request.target.commit.oid)?;
        let identity = gpui_kit::component::dock::PanelState {
            panel_name: "GitCommitPanel".into(),
            children: Vec::new(),
            info: gpui_kit::component::dock::PanelInfo::Panel(
                serde_json::json!({"kind":COMMIT_KIND,"id":key.id()}),
            ),
        };
        Ok(PanelRegistration::new(
            key,
            identity,
            self.view.clone(),
            PanelPresentation::new(format!(
                "{} · {}",
                self.request
                    .target
                    .commit
                    .oid
                    .chars()
                    .take(8)
                    .collect::<String>(),
                self.request.target.commit.subject
            )),
            cx,
        ))
    }
    /// Only the host's accepted original close should call this.
    pub fn retire(&self, cx: &mut App) {
        self.view.update(cx, |view, _| view.retire());
    }
}
