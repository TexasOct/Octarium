//! The Git dock tab: a Git window is a registered tab kind, not a leaf-owned
//! overlay. The tab carries its own scope and target, so the Dock never has to
//! know what a Git window contains.
use std::any::Any;

use nsh_core::prelude::*;
use octarium_ui_surface::window::tab::{Tab, TabKind};
use octarium_ui_theme::style::{self, ColorRole, dimension};

use super::tiled::GitTile;
use crate::reader::GitScope;

pub const KIND: GitKind = GitKind;

/// One Git window per scope: the merge key is the scope, not the commit it
/// currently shows, so opening another commit retargets the tab.
pub fn scope_key(scope: &GitScope) -> String {
    format!(
        "{}:{}:{}",
        serde_json::to_string(&scope.workspace).expect("workspace identity is serializable"),
        scope.request,
        scope.incarnation
    )
}

pub struct GitKind;

impl TabKind for GitKind {
    fn id(&self) -> &'static str {
        "git"
    }

    fn tab<'a>(
        &self,
        identity: &'a dyn Any,
        _host: Option<Box<dyn Any>>,
    ) -> Option<Box<dyn Tab + 'a>> {
        let window = identity.downcast_ref::<GitTile>()?;
        Some(Box::new(GitTab(window)))
    }

    /// A Git read is transient: it is never saved or restored.
    fn persisted(&self) -> bool {
        false
    }

    /// A Git tab owns no backend job; closing settles immediately.
    fn requires_backend(&self) -> bool {
        false
    }

    fn merge_key(&self, identity: &dyn Any) -> Option<String> {
        let window = identity.downcast_ref::<GitTile>()?;
        Some(scope_key(&window.scope))
    }
}

struct GitTab<'a>(&'a GitTile);

impl GitTab<'_> {
    fn label(&self) -> String {
        match self.0.target.as_ref() {
            Some(target) => format!("Git · {}", super::head::short_oid(&target.commit.oid)),
            None => "Git".to_owned(),
        }
    }
}

impl Tab for GitTab<'_> {
    fn title(&self) -> String {
        self.label()
    }

    fn close_title(&self) -> String {
        self.label()
    }

    fn accessibility(&self) -> String {
        self.label()
    }

    fn dirty(&self) -> bool {
        false
    }

    fn decoration(&self) -> AnyElement {
        style::icon("git-branch")
            .size(px(dimension::FILE_TREE_ICON))
            .flex_none()
            .text_color(style::color(ColorRole::Accent))
            .into_element()
    }
}
