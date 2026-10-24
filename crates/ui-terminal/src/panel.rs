use crate::runtime::{TerminalFactory, TerminalRuntime, TerminalSize};
use crate::{
    domain::{
        settings::locale::SupportedLocale,
        workspace::{TERMINAL_PANEL_NAME, WorkspacePanelPayload, WorkspaceTerminalId},
    },
    i18n::{
        I18n,
        message::{MessageId, UiValue},
    },
};
use alacritty_terminal::{
    grid::Scroll,
    index::{Column, Line, Point as TermPoint, Side},
    selection::{Selection, SelectionType},
    term::TermMode,
};
use gpui_kit::{
    App, Context, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, Render,
    SharedString, Styled, Task, TestSupportExt as _, UTF16Selection, Window,
    component::{
        StyledExt as _,
        dock::{BasePanel, Panel, PanelEvent, PanelState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use minipi_ui_theme as theme;
use std::{ops::Range, path::PathBuf, sync::Arc};

mod input;
mod paint;
#[cfg(test)]
mod tests;

pub struct TerminalPanel<R: TerminalRuntime> {
    id: WorkspaceTerminalId,
    focus: FocusHandle,
    runtime: Option<Arc<R>>,
    start_task: Option<Task<()>>,
    settlement: crate::settlement::StartSettlement<R>,
    closing: bool,
    error: Option<String>,
    bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
    cursor_bounds: gpui_kit::Bounds<gpui_kit::Pixels>,
    size: TerminalSize,
    cell_width: gpui_kit::Pixels,
    cell_height: gpui_kit::Pixels,
    composing: String,
    composing_selection: Range<usize>,
    selecting: bool,
}

impl<R: TerminalRuntime> TerminalPanel<R> {
    pub fn new(
        id: WorkspaceTerminalId,
        root: PathBuf,
        factory: impl TerminalFactory<Runtime = R>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settlement = crate::settlement::StartSettlement::pending();
        let owned = settlement.clone();
        cx.background_executor()
            .spawn(async move {
                let result = factory.spawn(&root);
                owned.complete(result.clone());
            })
            .detach();
        let mut panel = Self::starting(id, settlement.clone(), window, cx);
        panel.settlement = settlement;
        panel
    }

    fn starting(
        id: WorkspaceTerminalId,
        launch: crate::settlement::StartSettlement<R>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self::unstarted(id, cx);
        let start_task = cx.spawn_in(window, async move |this, cx| {
            let result = launch.result().await;
            let _ = this.update(cx, |panel, cx| {
                match result {
                    Ok(runtime) => {
                        if !panel.closing && !panel.settlement.closing() {
                            panel.runtime = Some(runtime);
                        }
                    }
                    Err(error) => panel.error = Some(error),
                }
                cx.notify();
            });
        });
        panel.start_task = Some(start_task);
        panel
    }

    pub(crate) fn unstarted(id: WorkspaceTerminalId, cx: &mut Context<Self>) -> Self {
        Self {
            id,
            focus: cx.focus_handle(),
            runtime: None,
            start_task: None,
            settlement: crate::settlement::StartSettlement::pending(),
            closing: false,
            error: None,
            bounds: gpui_kit::Bounds::default(),
            cursor_bounds: gpui_kit::Bounds::default(),
            size: TerminalSize::default(),
            cell_width: px(8.),
            cell_height: px(18.),
            composing: String::new(),
            composing_selection: 0..0,
            selecting: false,
        }
    }

    pub fn runtime(&self) -> Option<&Arc<R>> {
        self.runtime.as_ref()
    }
    pub fn cleanup_finished(&self) -> bool {
        self.settlement.cleanup_finished()
    }
    pub fn take_start_task(&mut self) -> Option<Task<()>> {
        self.start_task.take()
    }
    pub fn request_close(&mut self) {
        self.closing = true;
        self.settlement.request_close();
    }
    pub fn settlement(&self) -> crate::settlement::StartSettlement<R> {
        self.settlement.clone()
    }
    pub fn focus_panel(&self, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus, cx);
    }
    pub fn poll(&mut self, cx: &mut Context<Self>) -> bool {
        let changed = self
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.take_changed());
        if changed {
            cx.notify();
        }
        changed
    }
    fn write(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if let Some(runtime) = &self.runtime {
            if let Err(error) = runtime.write(bytes) {
                self.error = Some(error);
            }
            runtime.with_term(|term| {
                term.scroll_display(Scroll::Bottom);
                term.selection = None;
            });
            cx.notify();
        }
    }
    fn term_point(&self, position: gpui_kit::Point<gpui_kit::Pixels>) -> TermPoint {
        let row = ((position.y - self.bounds.origin.y) / self.cell_height).floor() as i32;
        let col = ((position.x - self.bounds.origin.x) / self.cell_width).floor() as usize;
        let offset = self.runtime.as_ref().map_or(0, |runtime| {
            runtime.with_term(|term| term.grid().display_offset())
        });
        TermPoint::new(
            Line(row.clamp(0, self.size.rows as i32 - 1) - offset as i32),
            Column(col.min(self.size.columns as usize - 1)),
        )
    }
}

impl<R: TerminalRuntime> Drop for TerminalPanel<R> {
    fn drop(&mut self) {
        self.request_close();
        if let Some(start) = self.start_task.take() {
            start.detach();
        }
    }
}
impl<R: TerminalRuntime> EventEmitter<PanelEvent> for TerminalPanel<R> {}
impl<R: TerminalRuntime> Focusable for TerminalPanel<R> {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}
impl<R: TerminalRuntime> BasePanel for TerminalPanel<R> {
    fn panel_name(&self) -> &'static str {
        TERMINAL_PANEL_NAME
    }
    fn closable(&self, _: &App) -> bool {
        false
    }
    fn dump(&self, _: &App) -> PanelState {
        minipi_ui_framework::encode_panel_state(&WorkspacePanelPayload::Terminal(self.id.clone()))
    }
}
impl<R: TerminalRuntime> Panel for TerminalPanel<R> {
    fn title(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let title = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.title())
            .filter(|title| !title.trim().is_empty());
        SharedString::from(title.unwrap_or_else(|| copy(MessageId::TerminalTitle, &[])))
    }
}

fn copy(id: MessageId, args: &[(&'static str, UiValue)]) -> String {
    let locale = SupportedLocale::from_candidate(&gpui_kit::component::locale())
        .unwrap_or(SupportedLocale::EnUs);
    I18n::new(locale).tr(id, args)
}

impl<R: TerminalRuntime> Render for TerminalPanel<R> {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = theme::MaterialTokens::current(cx);
        let status = self
            .error
            .clone()
            .or_else(|| self.runtime.as_ref().and_then(|runtime| runtime.error()));
        let status = if let Some(reason) = status {
            Some(copy(
                MessageId::TerminalFailed,
                &[("reason", UiValue::Text(reason))],
            ))
        } else if self
            .runtime
            .as_ref()
            .is_some_and(|runtime| runtime.exited())
        {
            Some(copy(MessageId::TerminalExited, &[]))
        } else if self.runtime.is_none() {
            Some(copy(MessageId::TerminalStarting, &[]))
        } else {
            None
        };
        div()
            .id("terminal-panel")
            .test_support()
            .v_flex()
            .size_full()
            .min_w_0()
            .min_h_0()
            .rounded_b(theme::shape::PANEL)
            .bg(tokens.surface)
            .text_color(tokens.on_surface)
            .font_family(theme::fonts::family(theme::fonts::FontTarget::Terminal, cx))
            .text_size(px(13.))
            .track_focus(&self.focus)
            .key_context("Terminal")
            .on_key_down(cx.listener(|panel, event: &KeyDownEvent, window, cx| {
                panel.key_down(event, window, cx)
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|panel, event: &gpui_kit::MouseDownEvent, window, cx| {
                    panel.focus_panel(window, cx);
                    let point = panel.term_point(event.position);
                    if let Some(runtime) = &panel.runtime {
                        runtime.with_term(|term| {
                            let kind = match event.click_count {
                                2 => SelectionType::Semantic,
                                3.. => SelectionType::Lines,
                                _ => SelectionType::Simple,
                            };
                            term.selection = Some(Selection::new(kind, point, Side::Left));
                        });
                    }
                    panel.selecting = true;
                    cx.notify();
                }),
            )
            .on_mouse_move(
                cx.listener(|panel, event: &gpui_kit::MouseMoveEvent, _, cx| {
                    if panel.selecting && event.pressed_button == Some(MouseButton::Left) {
                        let point = panel.term_point(event.position);
                        if let Some(runtime) = &panel.runtime {
                            runtime.with_term(|term| {
                                if let Some(selection) = &mut term.selection {
                                    selection.update(point, Side::Right);
                                }
                            });
                        }
                        cx.notify();
                    }
                }),
            )
            .on_mouse_up(
                MouseButton::Left,
                cx.listener(|panel, _, _, _| panel.selecting = false),
            )
            .on_scroll_wheel(
                cx.listener(|panel, event: &gpui_kit::ScrollWheelEvent, _, cx| {
                    let lines = match event.delta {
                        gpui_kit::ScrollDelta::Lines(delta) => delta.y,
                        gpui_kit::ScrollDelta::Pixels(delta) => delta.y / panel.cell_height,
                    };
                    if let Some(runtime) = &panel.runtime {
                        runtime.with_term(|term| {
                            if term.mode().contains(TermMode::ALT_SCREEN)
                                && term.mode().contains(TermMode::ALTERNATE_SCROLL)
                            {
                                let key = if lines > 0. { b"\x1b[A" } else { b"\x1b[B" };
                                for _ in 0..lines.abs().ceil().min(20.) as usize {
                                    let _ = runtime.write(key.to_vec());
                                }
                            } else {
                                term.scroll_display(Scroll::Delta(lines.round() as i32));
                            }
                        });
                    }
                    cx.stop_propagation();
                    cx.notify();
                }),
            )
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .p(theme::spacing::SM)
                    .child(paint::viewport(cx)),
            )
            .when_some(status, |root, status| {
                root.child(
                    div()
                        .px(theme::spacing::SM)
                        .pb(theme::spacing::SM)
                        .text_color(tokens.on_surface_variant)
                        .child(status),
                )
            })
    }
}

impl<R: TerminalRuntime> EntityInputHandler for TerminalPanel<R> {
    fn paste(&mut self, item: gpui_kit::ClipboardItem, _: &mut Window, cx: &mut Context<Self>) {
        if let Some(text) = item.text() {
            self.paste_text(&text, cx);
        }
    }
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted: &mut Option<Range<usize>>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<String> {
        let units: Vec<_> = self.composing.encode_utf16().collect();
        let range = range.start.min(units.len())..range.end.min(units.len());
        *adjusted = Some(range.clone());
        String::from_utf16(&units[range]).ok()
    }
    fn selected_text_range(
        &mut self,
        _: bool,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        Some(UTF16Selection {
            range: self.composing_selection.clone(),
            reversed: false,
        })
    }
    fn marked_text_range(&self, _: &mut Window, _: &mut Context<Self>) -> Option<Range<usize>> {
        (!self.composing.is_empty()).then(|| 0..self.composing.encode_utf16().count())
    }
    fn unmark_text(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.composing.clear();
        self.composing_selection = 0..0;
        cx.notify();
    }
    fn replace_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing.clear();
        self.composing_selection = 0..0;
        self.write(text.as_bytes().to_vec(), cx);
    }
    fn replace_and_mark_text_in_range(
        &mut self,
        _: Option<Range<usize>>,
        text: &str,
        selected: Option<Range<usize>>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.composing = text.to_owned();
        let len = text.encode_utf16().count();
        self.composing_selection = selected.unwrap_or(len..len);
        cx.notify();
    }
    fn bounds_for_range(
        &mut self,
        _: Range<usize>,
        _: gpui_kit::Bounds<gpui_kit::Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<gpui_kit::Bounds<gpui_kit::Pixels>> {
        Some(self.cursor_bounds)
    }
    fn character_index_for_point(
        &mut self,
        _: gpui_kit::Point<gpui_kit::Pixels>,
        _: &mut Window,
        _: &mut Context<Self>,
    ) -> Option<usize> {
        Some(self.composing_selection.end)
    }
}
