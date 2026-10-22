//! Shared rendering for an original information row, whether standalone or
//! inside an action chain's retained viewport.
use super::presentation::{DisplayBody, DisplayKey, DisplayRow, InformationKind};
use super::{SessionPanel, SessionResource, information, locale::SessionLocale};
use crate::theme::MaterialTokens;
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::{App, Entity, IntoElement as _, WeakEntity};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

pub(super) struct InformationRows {
    pub(super) resource: Entity<SessionResource>,
    pub(super) panel: WeakEntity<SessionPanel>,
    pub(super) locale: SessionLocale,
    pub(super) geometry: information::Geometry,
    pub(super) focus: gpui_kit::FocusHandle,
    pub(super) open_image: Option<information::ImageOpenSink>,
    pub(super) file_host: Option<super::FileOpenHost>,
    pub(super) retry_enabled: bool,
    pub(super) scrolls: Rc<RefCell<HashMap<DisplayKey, gpui_kit::ScrollHandle>>>,
    pub(super) navigation: super::scroller::TranscriptScrollbarHandle,
}

impl InformationRows {
    pub(super) fn render(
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
                let panel = self.panel.clone();
                Some(information::DiagnosticRetry {
                    enabled: self.retry_enabled,
                    action: Rc::new(move |_, cx| {
                        let _ = panel.update(cx, |panel, cx| {
                            panel.retry_model_discovery(cx);
                            cx.notify();
                        });
                    }),
                })
            }
            _ => None,
        };
        let resource = self.resource.clone();
        let panel = self.panel.clone();
        let key = row.key;
        let scroll = info
            .kind
            .supports_disclosure()
            .then(|| self.scrolls.borrow_mut().entry(key).or_default().clone());
        information::render_with_file_host(
            row,
            resource.read(cx).is_expanded(&key.disclosure()),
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
                resource.update(cx, |resource, cx| {
                    let next = !resource.is_expanded(&key.disclosure());
                    resource.set_expanded(key.disclosure(), next);
                    cx.notify();
                });
                let _ = panel.update(cx, |panel, cx| {
                    panel.remeasure_information(key, cx);
                });
            },
        )
        .into_any_element()
    }
}
