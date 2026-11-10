use std::{ops::Range, path::PathBuf, sync::Arc};

use alacritty_terminal::{
    grid::Scroll,
    index::{Column, Line, Point as TermPoint, Side},
    selection::{Selection, SelectionType},
    term::TermMode,
};
use gpui_kit::{
    App, Context, EntityInputHandler, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, MouseButton, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled, Task, TestSupportExt as _, UTF16Selection, Window,
    component::{
        StyledExt as _,
        dock::{BasePanel, Panel, PanelEvent, PanelState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use octarium_ui_theme as theme;

use crate::{
    brand,
    domain::{
        settings::locale::SupportedLocale,
        workspace::{TERMINAL_PANEL_NAME, WorkspacePanelPayload, WorkspaceTerminalId},
    },
    i18n::{
        I18n,
        message::{MessageId, UiValue},
    },
    runtime::{TerminalFactory, TerminalRuntime, TerminalSize},
};

mod activity;
mod input;
mod mouse;
mod paint;
#[cfg(test)]
mod tests;

pub struct TerminalPanel<R: TerminalRuntime> {
    id: WorkspaceTerminalId,
    focus: FocusHandle,
    runtime: Option<Arc<R>>,
    managed: Option<octarium_api::terminal_agents::TerminalAgentRestore>,
    saved_locator: Option<String>,
    saved_leaf: Option<PanelState>,
    restore_dirty: bool,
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
    mouse: mouse::MouseState,
    paint: paint::PaintState,
    /// An observed shell exit already owes one dock close request; repeated
    /// polls must not request it again.
    exit_close_claimed: bool,
    /// Keeps the focused terminal's key-binding shield registered while the
    /// panel is retained; the subscription owns no other state.
    _binding_shield: gpui_kit::Subscription,
}

impl<R: TerminalRuntime> TerminalPanel<R> {
    pub fn new(
        id: WorkspaceTerminalId,
        root: PathBuf,
        factory: impl TerminalFactory<Runtime = R>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let settlement =
            crate::settlement::StartSettlement::pending_with_logging(factory.logging_context());
        let owned = settlement.clone();
        cx.background_executor()
            .spawn(async move {
                let (result, stage, reason) = match factory.spawn_classified(&root) {
                    Ok(runtime) => (Ok(runtime), "adoption", "none"),
                    Err(error) => {
                        let stage = error.stage();
                        let reason = error.reason();
                        (Err(error.into_detail()), stage, reason)
                    }
                };
                owned.complete_classified(result.clone(), stage, reason);
            })
            .detach();
        let mut panel = Self::starting(id, settlement.clone(), window, cx);
        panel.settlement = settlement;
        panel
    }

    /// Retains managed intent even while launch is pending or fails.
    pub fn new_managed(
        id: WorkspaceTerminalId,
        root: PathBuf,
        factory: impl TerminalFactory<Runtime = R>,
        restore: octarium_api::terminal_agents::TerminalAgentRestore,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut panel = Self::new(id, root, factory, window, cx);
        panel.saved_locator = restore.locator().map(str::to_owned);
        panel.managed = Some(restore);
        panel.restore_dirty = true;
        panel
    }
    /// A pending or failed restore must round-trip its original dock leaf.
    /// Successful runtime adoption returns ownership to the live panel dump.
    pub fn preserve_saved_leaf(&mut self, leaf: PanelState) {
        self.saved_leaf = Some(leaf);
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
                            panel.saved_leaf = None;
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
        octarium_component::shortcuts::init(cx);
        let binding_shield = Self::binding_shield(cx);
        Self {
            id,
            focus: cx.focus_handle(),
            runtime: None,
            managed: None,
            saved_locator: None,
            saved_leaf: None,
            restore_dirty: false,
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
            mouse: mouse::MouseState::default(),
            paint: paint::PaintState::default(),
            exit_close_claimed: false,
            _binding_shield: binding_shield,
        }
    }

    /// Key bindings resolve, and `on_key_down` listeners run, only while the
    /// dispatch still propagates. A focused terminal therefore takes the key here:
    /// a `Root`-scoped binding such as Tab or Shift+Tab would otherwise reach the
    /// application first and move focus, and the terminal would never see the key.
    /// Declared global and terminal-context commands stay with the keymap,
    /// platform-modifier commands stay with the application because `encoded`
    /// refuses them, and a composing terminal leaves everything to the input
    /// handler. Encoding here is the only PTY key path, so a keystroke reaches the
    /// shell exactly once.
    fn binding_shield(cx: &mut Context<Self>) -> gpui_kit::Subscription {
        let panel = cx.weak_entity();
        cx.intercept_keystrokes(move |event, window, cx| {
            let Some(panel) = panel.upgrade() else {
                return;
            };
            if !panel.read_with(cx, |panel, _| {
                panel.owns_keystroke(&event.keystroke, window)
            }) {
                return;
            }
            panel.update(cx, |panel, cx| {
                // The shield decided ownership; encoding cannot differ here.
                if let Some(bytes) = panel.encoded(&event.keystroke) {
                    panel.write(bytes, cx);
                }
                cx.stop_propagation();
            });
        })
    }

    /// A launched, focused, non-composing terminal owns the keystroke when it has
    /// PTY bytes for it. Declared global commands and terminal Copy/Paste
    /// keep the keymap path, and platform-modifier commands stay
    /// with the application because `encoded` refuses them.
    fn owns_keystroke(&self, keystroke: &gpui_kit::Keystroke, window: &Window) -> bool {
        self.runtime.is_some()
            && self.composing.is_empty()
            && self.focus.is_focused(window)
            && octarium_component::shortcuts::command_in(
                octarium_component::shortcuts::TERMINAL_CONTEXT,
                keystroke,
            )
            .is_none()
            && self.encoded(keystroke).is_some()
    }

    /// The single PTY key encoding shared by ownership and the write. Ordinary
    /// text stays `None`: it belongs to GPUI's native input handler (including IME).
    fn encoded(&self, keystroke: &gpui_kit::Keystroke) -> Option<Vec<u8>> {
        let app_cursor = self.runtime.as_ref().is_some_and(|runtime| {
            runtime.with_term(|term| term.mode().contains(TermMode::APP_CURSOR))
        });
        input::encode_key(keystroke, app_cursor)
    }

    pub fn runtime(&self) -> Option<&Arc<R>> {
        self.runtime.as_ref()
    }
    pub fn cleanup_finished(&self) -> bool {
        self.settlement.cleanup_finished()
    }
    /// The shell reported exit; the tab is dead even before physical cleanup ends.
    pub fn exited(&self) -> bool {
        self.runtime
            .as_ref()
            .is_some_and(|runtime| runtime.exited())
    }
    /// A close was already requested, so no second dock request is owed.
    pub fn closing(&self) -> bool {
        self.closing
    }
    /// Claim the one automatic close owed by an observed shell exit. The caller
    /// turns the first `true` into the same owner request as the tab control.
    pub fn claim_exit_close(&mut self) -> bool {
        if self.managed.is_some()
            || self
                .runtime
                .as_ref()
                .is_some_and(|runtime| runtime.agent_snapshot().is_some())
        {
            return false;
        }
        if self.closing || self.exit_close_claimed || !self.exited() {
            return false;
        }
        self.exit_close_claimed = true;
        true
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
    /// Called independently of output polling, including for hidden workspaces.
    pub fn restore_changed(&mut self) -> bool {
        if let Some(snapshot) = self
            .runtime
            .as_ref()
            .and_then(|r| r.agent_snapshot())
            .filter(|s| s.resume_observed)
            && let Some(managed) = &self.managed
            && snapshot.resume_locator != self.saved_locator
        {
            self.saved_locator = snapshot.resume_locator.clone();
            self.managed = Some(managed.clone().with_locator(self.saved_locator.clone()));
            self.restore_dirty = true;
        }
        self.restore_dirty
    }
    /// A capture admission, not a poll or PTY event, consumes metadata dirtiness.
    pub fn acknowledge_restore_capture(&mut self) {
        self.restore_dirty = false;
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
        if let Some(leaf) = &self.saved_leaf {
            return leaf.clone();
        }
        let payload = match &self.managed {
            Some(restore) => {
                let locator = self
                    .runtime
                    .as_ref()
                    .and_then(|runtime| runtime.agent_snapshot())
                    .filter(|snapshot| snapshot.resume_observed)
                    .map(|snapshot| snapshot.resume_locator.clone())
                    .unwrap_or_else(|| restore.locator().map(str::to_owned));
                WorkspacePanelPayload::ManagedTerminal {
                    id: self.id.clone(),
                    restore: restore.clone().with_locator(locator),
                }
            }
            None => WorkspacePanelPayload::Terminal(self.id.clone()),
        };
        octarium_ui_framework::encode_panel_state(&payload)
    }
}
impl<R: TerminalRuntime> Panel for TerminalPanel<R> {
    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if let Some(agent) = self
            .runtime
            .as_ref()
            .and_then(|runtime| runtime.agent_snapshot())
        {
            let name = SharedString::from(
                agent
                    .session_name
                    .clone()
                    .unwrap_or_else(|| agent.kind.name().into()),
            );
            return div()
                .h_flex()
                .min_w_0()
                .items_center()
                .gap(px(6.))
                .child(self.agent_icon(&agent, cx))
                .child(
                    div()
                        .id(SharedString::from(format!(
                            "terminal-agent-name-{}",
                            self.id.as_str()
                        )))
                        .min_w_0()
                        .truncate()
                        .aria_label(name.clone())
                        .aria_value(name.clone())
                        .child(name)
                        .test_support(),
                )
                .into_any_element();
        }
        let title = self
            .runtime
            .as_ref()
            .map(|runtime| runtime.title())
            .filter(|title| !title.trim().is_empty());
        SharedString::from(title.unwrap_or_else(|| copy(MessageId::TerminalTitle, &[])))
            .into_any_element()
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
        let agent = self
            .runtime
            .as_ref()
            .and_then(|runtime| runtime.agent_snapshot());
        let status = if let Some(reason) = status {
            Some(copy(
                MessageId::TerminalFailed,
                &[("reason", UiValue::Text(reason))],
            ))
        } else if agent.is_some() {
            None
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
            .key_context(octarium_component::shortcuts::TERMINAL_CONTEXT)
            .on_action(cx.listener(
                |panel, _: &octarium_component::shortcuts::TerminalCopy, _, cx| {
                    panel.copy_selection(cx);
                },
            ))
            .on_action(cx.listener(
                |panel, _: &octarium_component::shortcuts::TerminalPaste, _, cx| {
                    panel.paste_clipboard(cx);
                },
            ))
            .on_any_mouse_down(cx.listener(Self::mouse_down))
            .on_mouse_move(cx.listener(Self::mouse_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Middle, cx.listener(Self::mouse_up))
            .on_mouse_up_out(MouseButton::Right, cx.listener(Self::mouse_up))
            .on_scroll(cx.listener(Self::scroll))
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
