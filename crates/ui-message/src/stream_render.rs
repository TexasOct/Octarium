//! Shared rendering for an original information row, whether standalone or
//! inside an action chain's retained viewport.
use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui_kit::{App, IntoElement, component::ActiveTheme as _};

use super::{
    information,
    locale::SessionLocale,
    presentation::{DisplayBody, DisplayKey, DisplayRow, InformationKind},
};
use crate::theme::MaterialTokens;

/// Presentation requests; the session host retains command and mutation authority.
pub enum TranscriptEvent {
    OpenImage(std::sync::Arc<gpui_kit::Image>, gpui_kit::SharedString),
    RetryModelDiscovery,
    ToggleInformation(DisplayKey),
    ToggleGroup(DisplayKey),
    RemeasureGroup(DisplayKey),
    RemeasureInformation(DisplayKey),
}

pub type TranscriptEvents = Rc<dyn Fn(TranscriptEvent, &mut App)>;
/// Presentation-only layout invalidation; does not change disclosure or source.
pub(crate) type PayloadResized = Rc<dyn Fn(&mut App)>;
/// Read the retained owner's current disclosure, including from cached row callbacks.
pub type DisclosureRead = Rc<dyn Fn(DisplayKey, &App) -> bool>;

/// Borrow the actual retained presentation owners; composing a frame does not
/// clone transcript data or expose the host's synchronization and draft state.
#[non_exhaustive]
pub struct TranscriptInput<'a> {
    pub scroller: &'a gpui_kit::Entity<super::scroller::TranscriptScrollerState>,
    pub activity_groups: &'a Rc<RefCell<super::groups::ActivityGroups>>,
    pub geometry: &'a information::Geometry,
    pub mount_revision: u64,
    pub detail_scrolls: &'a Rc<RefCell<HashMap<DisplayKey, gpui_kit::ScrollHandle>>>,
    pub row_render_observer: &'a Rc<RefCell<Option<super::stream_owner::RowRenderObserver>>>,
    pub work_timer: Option<gpui_kit::Entity<super::work_time::WorkTimer>>,
    pub reading_geometry: Option<&'a super::stream_owner::PaneGeometry>,
    #[cfg(any(test, feature = "test-support"))]
    pub rendered_rows: Rc<RefCell<Vec<usize>>>,
}

#[non_exhaustive]
pub(crate) struct InformationRows {
    pub expanded: DisclosureRead,
    pub events: TranscriptEvents,
    pub locale: SessionLocale,
    pub geometry: information::Geometry,
    pub focus: gpui_kit::FocusHandle,
    pub open_image: Option<information::ImageOpenSink>,
    pub file_host: Option<super::FileOpenHost>,
    pub retry_enabled: bool,
    pub scrolls: Rc<RefCell<HashMap<DisplayKey, gpui_kit::ScrollHandle>>>,
    pub navigation: super::scroller::TranscriptScrollbarHandle,
    pub tool_timers: HashMap<DisplayKey, gpui_kit::Entity<super::tool_time::ToolTimer>>,
    pub detail_height: gpui_kit::Pixels,
}

impl InformationRows {
    pub fn render(
        &self,
        row: &DisplayRow,
        stamp: information::FrameStamp,
        cx: &mut App,
    ) -> gpui_kit::AnyElement {
        let DisplayBody::Information(info) = &row.body else {
            unreachable!()
        };
        let retry = match &info.kind {
            InformationKind::Diagnostic(origin) if origin.is_retryable() => {
                let events = self.events.clone();
                Some(information::DiagnosticRetry {
                    enabled: self.retry_enabled,
                    action: Rc::new(move |_, cx| {
                        events(TranscriptEvent::RetryModelDiscovery, cx);
                    }),
                })
            }
            _ => None,
        };
        let events = self.events.clone();
        let key = row.key;
        let scroll = info
            .kind
            .supports_disclosure()
            .then(|| self.scrolls.borrow_mut().entry(key).or_default().clone());
        let resize_events = self.events.clone();
        information::render_with_file_host(
            row,
            (self.expanded)(key, cx),
            information::InformationStyle {
                tokens: &MaterialTokens::current(cx),
                mono: cx.theme().mono_font_family.clone(),
                selection_focus: &self.focus,
                open_image: self.open_image.clone(),
                detail_height: self.detail_height,
                resized: Some(Rc::new(move |cx| {
                    resize_events(TranscriptEvent::RemeasureInformation(key), cx)
                })),
            },
            &self.locale,
            self.geometry.clone(),
            stamp,
            self.file_host.clone(),
            retry,
            scroll.map(|handle| self.navigation.for_handle(handle)),
            self.tool_timers
                .get(&key)
                .cloned()
                .map(IntoElement::into_any_element),
            move |_, _, cx| {
                events(TranscriptEvent::ToggleInformation(key), cx);
            },
        )
        .into_any_element()
    }
}

impl<'a> TranscriptInput<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        scroller: &'a gpui_kit::Entity<super::scroller::TranscriptScrollerState>,
        activity_groups: &'a Rc<RefCell<super::groups::ActivityGroups>>,
        geometry: &'a information::Geometry,
        mount_revision: u64,
        detail_scrolls: &'a Rc<RefCell<HashMap<DisplayKey, gpui_kit::ScrollHandle>>>,
        row_render_observer: &'a Rc<RefCell<Option<super::stream_owner::RowRenderObserver>>>,
    ) -> Self {
        Self {
            scroller,
            activity_groups,
            geometry,
            mount_revision,
            detail_scrolls,
            row_render_observer,
            work_timer: None,
            reading_geometry: None,
            #[cfg(any(test, feature = "test-support"))]
            rendered_rows: Default::default(),
        }
    }

    pub fn with_reading_geometry(
        mut self,
        geometry: &'a super::stream_owner::PaneGeometry,
    ) -> Self {
        self.reading_geometry = Some(geometry);
        self
    }

    /// Mount the session's existing clock in the transcript's own scroll owner.
    pub fn with_work_timer(mut self, timer: gpui_kit::Entity<super::work_time::WorkTimer>) -> Self {
        self.work_timer = Some(timer);
        self
    }
}
