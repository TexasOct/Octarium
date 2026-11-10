use std::sync::{Arc, Mutex};

use gpui_kit::{App, SharedString, Window};

type Title = dyn Fn(&App) -> SharedString + Send + Sync;
type Active = dyn Fn(bool, &mut Window, &mut App) + Send + Sync;
type Removed = dyn Fn(&mut Window, &mut App) + Send + Sync;

struct Labels {
    title: Option<Arc<Title>>,
    close: SharedString,
}

/// Small retained presentation values and hooks; content/resource state remains
/// with the original page. Clones share label refreshes without remounting it.
#[derive(Clone)]
pub struct PanelPresentation {
    labels: Arc<Mutex<Labels>>,
    group_menu: bool,
    active: Option<Arc<Active>>,
    removed: Option<Arc<Removed>>,
}

impl Default for PanelPresentation {
    fn default() -> Self {
        Self {
            labels: Arc::new(Mutex::new(Labels {
                title: None,
                close: "Close".into(),
            })),
            group_menu: true,
            active: None,
            removed: None,
        }
    }
}

impl PanelPresentation {
    pub fn new(title: impl Into<SharedString>) -> Self {
        let presentation = Self::default();
        presentation.update(title, "Close");
        presentation
    }
    pub fn update(&self, title: impl Into<SharedString>, close: impl Into<SharedString>) {
        let title = title.into();
        *self.labels.lock().expect("panel labels lock") = Labels {
            title: Some(Arc::new(move |_| title.clone())),
            close: close.into(),
        };
    }
    pub fn with_title(self, title: impl Fn(&App) -> SharedString + Send + Sync + 'static) -> Self {
        self.labels.lock().expect("panel labels lock").title = Some(Arc::new(title));
        self
    }
    pub fn set_close_label(&self, close: impl Into<SharedString>) {
        self.labels.lock().expect("panel labels lock").close = close.into();
    }
    /// Include feature commands in the group's overflow menu (default true).
    /// Disabling this keeps them available in the tab's object context menu.
    pub fn group_menu(mut self, visible: bool) -> Self {
        self.group_menu = visible;
        self
    }
    pub(crate) fn has_group_menu(&self) -> bool {
        self.group_menu
    }
    pub fn on_active(
        mut self,
        active: impl Fn(bool, &mut Window, &mut App) + Send + Sync + 'static,
    ) -> Self {
        self.active = Some(Arc::new(active));
        self
    }
    pub fn on_removed(
        mut self,
        removed: impl Fn(&mut Window, &mut App) + Send + Sync + 'static,
    ) -> Self {
        self.removed = Some(Arc::new(removed));
        self
    }
    pub(crate) fn title(&self, cx: &App) -> Option<SharedString> {
        let title = self.labels.lock().expect("panel labels lock").title.clone();
        title.map(|title| title(cx))
    }
    pub(crate) fn close_label(&self) -> SharedString {
        self.labels.lock().expect("panel labels lock").close.clone()
    }
    pub(crate) fn active(&self, active: bool, window: &mut Window, cx: &mut App) {
        if let Some(callback) = &self.active {
            callback(active, window, cx);
        }
    }
    pub(crate) fn removed(&self, window: &mut Window, cx: &mut App) {
        if let Some(callback) = &self.removed {
            callback(window, cx);
        }
    }
}
