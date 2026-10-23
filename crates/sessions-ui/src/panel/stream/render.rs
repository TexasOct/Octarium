//! Shared rendering for an original information row, whether standalone or
//! inside an action chain's retained viewport.
use super::presentation::{DisplayBody, DisplayKey, DisplayRow, InformationKind};
use super::{information, locale::SessionLocale};
use crate::theme::MaterialTokens;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, IntoElement as _};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

/// Presentation requests; the session host retains command and mutation authority.
pub(in crate::panel) enum TranscriptEvent {
    OpenImage(std::sync::Arc<gpui_kit::Image>, gpui_kit::SharedString),
    RetryModelDiscovery,
    ToggleInformation(DisplayKey),
    ToggleGroup(DisplayKey),
    RemeasureGroup(DisplayKey),
}

pub(in crate::panel) type TranscriptEvents = Rc<dyn Fn(TranscriptEvent, &mut App)>;
/// Read the retained owner's current disclosure, including from cached row callbacks.
pub(in crate::panel) type DisclosureRead = Rc<dyn Fn(DisplayKey, &App) -> bool>;

/// Borrow the actual retained presentation owners; composing a frame does not
/// clone transcript data or expose the host's synchronization and draft state.
pub(in crate::panel) struct TranscriptInput<'a> {
    pub(in crate::panel) scroller: &'a gpui_kit::Entity<super::scroller::TranscriptScrollerState>,
    pub(in crate::panel) activity_groups: &'a Rc<RefCell<super::groups::ActivityGroups>>,
    pub(in crate::panel) geometry: &'a information::Geometry,
    pub(in crate::panel) mount_revision: u64,
    pub(in crate::panel) detail_scrolls:
        &'a Rc<RefCell<HashMap<DisplayKey, gpui_kit::ScrollHandle>>>,
    pub(in crate::panel) row_render_observer:
        &'a Rc<RefCell<Option<super::stream_owner::RowRenderObserver>>>,
    #[cfg(test)]
    pub(in crate::panel) rendered_rows: &'a Rc<RefCell<Vec<usize>>>,
}

pub(in crate::panel) struct InformationRows {
    pub(in crate::panel) expanded: DisclosureRead,
    pub(in crate::panel) events: TranscriptEvents,
    pub(in crate::panel) locale: SessionLocale,
    pub(in crate::panel) geometry: information::Geometry,
    pub(in crate::panel) focus: gpui_kit::FocusHandle,
    pub(in crate::panel) open_image: Option<information::ImageOpenSink>,
    pub(in crate::panel) file_host: Option<super::FileOpenHost>,
    pub(in crate::panel) retry_enabled: bool,
    pub(in crate::panel) scrolls: Rc<RefCell<HashMap<DisplayKey, gpui_kit::ScrollHandle>>>,
    pub(in crate::panel) navigation: super::scroller::TranscriptScrollbarHandle,
}

impl InformationRows {
    pub(in crate::panel) fn render(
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
        information::render_with_file_host(
            row,
            (self.expanded)(key, cx),
            information::InformationStyle {
                tokens: &MaterialTokens::current(cx),
                mono: cx.theme().mono_font_family.clone(),
                selection_focus: &self.focus,
                open_image: self.open_image.clone(),
            },
            &self.locale,
            self.geometry.clone(),
            stamp,
            self.file_host.clone(),
            retry,
            scroll.map(|handle| self.navigation.for_handle(handle)),
            move |_, _, cx| {
                events(TranscriptEvent::ToggleInformation(key), cx);
            },
        )
        .into_any_element()
    }
}
