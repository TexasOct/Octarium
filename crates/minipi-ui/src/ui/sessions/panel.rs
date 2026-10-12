//! Dock presentation for one retained Pi session.
//!
//! `SessionPanel` is the dock adapter and view owner for one session tab. It
//! references the retained [`SessionResource`] that owns the conversation,
//! drafts, queues, scroll identity, runtime generation, and close state machine,
//! and it never owns the Pi process. The shell's runtime supervisor is the only
//! component that starts, stops, or writes to Pi, so moving this panel between
//! panes, hiding it behind another tab, or switching theme or locale cannot
//! restart the runtime or drop transient session state.
//!
//! The conversation uses a panel-retained GPUI virtual list. Cached display
//! rows preserve source identities through tool pairing; painting reads those
//! rows without rebuilding the projection. A long transcript paints only the
//! rows its viewport needs, and an inactive panel paints none.
//!
//! The panel consumes normalized conversation state; Pi transport decoding
//! stays in `src/pi`. The shell installs a [`SubmitSink`] when it mounts the
//! panel so rendering never reaches into the runtime supervisor.

use std::cell::Cell;
use std::collections::HashMap;
use std::rc::Rc;
use std::time::Instant;

use gpui_kit::component::button::Button;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent, PanelState};
use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::component::{IconName, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    Subscription, Window, canvas, div, px,
};

use serde_json::{Value, json};

use crate::domain::settings::locale::SupportedLocale;
use crate::domain::workspace::{SESSION_PANEL_NAME, WorkspacePanelPayload};
use crate::domain::{ActivityState, ConversationPhase, MarkerKind, RuntimeState, SessionId};
use crate::i18n::message::{MessageId, UiText};
use crate::pi::protocol::{ExtensionMethod, ExtensionNotificationLevel, MessageRole};
use crate::theme::{self, MaterialTokens};
use crate::ui::sessions::resource::{ComposerMode, SessionResource};
use crate::ui::workspace::snapshot::encode_panel_state;

/// Delivers one composer prompt to the shell's command path.
///
/// The panel never talks to Pi. The sink returns `false` when the command path
/// cannot accept the prompt yet, such as a full or disconnected runtime queue,
/// so the panel keeps the draft instead of dropping it or replaying an accepted
/// command.
pub(in crate::ui) type SubmitSink = Rc<dyn Fn(&SessionId, String, &mut App) -> bool>;

/// Delivers one extension-dialog reply to the shell's command path.
///
/// The value is the raw Pi extension payload the dialog produced, such as
/// `{"value": ...}`, `{"confirmed": ...}`, or `{"cancelled": true}`.
/// `false` means the command path refused it, so the panel keeps the typed
/// text and reports the refusal instead of pretending the dialog was answered.
pub(in crate::ui) type ExtensionSink = Rc<dyn Fn(&SessionId, Value, &mut App) -> bool>;

/// Requests Stop for the owning session through the controller.
///
/// The shell's command path owns queue clearing and the `abort` verb; the panel
/// only signals intent, so a tab move or an inactive panel can never reach the
/// supervisor by itself.
pub(in crate::ui) type StopSink = Rc<dyn Fn(&SessionId, &mut App)>;
pub(in crate::ui) type SettingsSink =
    Rc<dyn Fn(&SessionId, crate::sessions::SettingsIntent, &mut App)>;

/// Severity of a session-scoped notice shown above the conversation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NoticeLevel {
    Warning,
    Error,
}

/// One session-scoped notice: a refused command, a refused extension reply, or
/// a crashed runtime. Kept on the panel so it never leaks into another tab.
#[derive(Clone, Debug, PartialEq)]
struct SessionNotice {
    level: NoticeLevel,
    message: UiText,
}

impl SessionNotice {
    fn warning(message: UiText) -> Self {
        Self {
            level: NoticeLevel::Warning,
            message,
        }
    }

    fn error(message: UiText) -> Self {
        Self {
            level: NoticeLevel::Error,
            message,
        }
    }
}

/// A dock adapter for one open session; the resource owns the model.
struct FallbackTitle {
    source: std::sync::Arc<str>,
    plain: SharedString,
    marked: SharedString,
}

/// Retained pane geometry for one session panel.
///
/// GPUI allocates this panel inside a dock pane, so the pane can change size
/// while the window viewport stays fixed. A prepaint probe records the panel's
/// actual bounds; the render pass consumes that measurement and only reuses the
/// retained transcript composition while it still matches the size the last
/// composition was built against. A disagreeing measurement requests one
/// coalesced follow-up frame, so a pane resize reaches the composition even
/// though nothing else dirties the panel.
///
/// The state is shared by reference-counted cells instead of being re-entered
/// through the entity, so the prepaint probe and its follow-up callback never
/// call back into the panel while a frame is being drawn.
struct PaneGeometry {
    /// Pane size measured during the most recent prepaint; `None` until the
    /// probe has run at least once.
    measured: Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    /// Size the retained composition was last built against. Before the first
    /// pane measurement this holds the window viewport as a stand-in.
    composed: Cell<Option<gpui_kit::Size<gpui_kit::Pixels>>>,
    /// A changed measurement already requested its one follow-up refresh.
    refresh_scheduled: Cell<bool>,
}

pub(in crate::ui) struct SessionPanel {
    /// Shared with virtual row closures; each panel retains its own locale state.
    locale: locale::SessionLocale,
    session_id: SessionId,
    resource: Entity<SessionResource>,
    fallback_title: std::cell::RefCell<Option<FallbackTitle>>,
    /// Virtual-list bookkeeping for the conversation timeline.
    ///
    /// Retained by the panel entity so selection, locale, theme, and pane moves
    /// re-render the same viewport instead of a new one, and so the resource
    /// stays a non-GPUI type.
    scroller: Entity<scroller::TranscriptScrollerState>,
    presentation: Rc<std::cell::RefCell<presentation::Presentation>>,
    geometry: information::Geometry,
    mount_revision: u64,
    tracked_disclosures: std::collections::HashSet<String>,
    migrated_legacy: bool,
    navigation_source: Option<(presentation::SourceKey, u64)>,
    frame_pending: bool,
    pane_geometry: Rc<PaneGeometry>,
    render_inputs_dirty: bool,
    synchronized_stream: Option<(u64, u64)>,
    synchronized_phase: Option<(ConversationPhase, bool)>,
    restore_request: Option<transcript::RestoreRequest>,
    verified_anchor: Option<(presentation::DisplayKey, gpui_kit::ListOffset)>,
    composer: Entity<TextareaState>,
    model_list: Entity<settings::ModelList>,
    model_open: bool,
    thinking_open: bool,
    thinking_menu: Option<Entity<gpui_kit::component::menu::PopupMenu>>,
    thinking_subscription: Option<gpui_kit::Subscription>,
    model_trigger_focus: FocusHandle,
    thinking_trigger_focus: FocusHandle,
    settings_sink: Option<SettingsSink>,
    file_open_sink: Option<FileOpenSink>,
    /// Full-size image opened from an expanded payload thumbnail. The panel
    /// owns it, so a locale switch reformats the overlay and closing the session
    /// drops it with the panel.
    image_viewer: Option<image_viewer::ViewerImage>,
    /// Per-panel single-line answer for an `Input` extension request.
    ///
    /// Retained by the panel so two open tabs never share one dialog buffer and
    /// a pane move keeps the text the user already typed.
    extension_input: Entity<InputState>,
    /// Per-panel multi-line answer for an `Editor` extension request.
    extension_editor: Entity<TextareaState>,
    /// Request id the extension widgets currently display.
    ///
    /// A reply is only delivered when this still matches the resource's pending
    /// request, so a re-shown dialog (A to B and back to A) can never submit
    /// another request's text.
    bound_extension_request: Option<String>,
    /// Unsubmitted `Input` text keyed by request id, so re-showing a request
    /// restores that request's own text instead of the newest one.
    extension_input_drafts: HashMap<String, String>,
    /// Unsubmitted `Editor` text keyed by request id.
    extension_editor_drafts: HashMap<String, String>,
    /// Slot currently shown in the textarea, independent of the runtime's next slot.
    bound_draft_slot: DraftSlot,
    /// Last value synchronized with the resource (also suppresses delayed set_value observers).
    synchronized_composer_value: String,
    preserve_composer_on_next_resource_change: bool,
    focus_handle: FocusHandle,
    active: bool,
    submit_sink: Option<SubmitSink>,
    extension_sink: Option<ExtensionSink>,
    stop_sink: Option<StopSink>,
    /// Refusal or failure from the last command-path interaction.
    notice: Option<SessionNotice>,
    _resource_observer: Subscription,
    _composer_observer: Subscription,
    _composer_focus_observers: [Subscription; 2],
    _scroller_observer: Subscription,
    _render_observer: Subscription,
    #[cfg(test)]
    layout_renders: Rc<std::cell::Cell<usize>>,
    #[cfg(test)]
    rendered_rows: Rc<std::cell::RefCell<Vec<usize>>>,
}

mod activity;
mod composer;
mod content;
mod draft_binding;
mod extension_binding;
mod extensions;
mod image_tile;
mod image_viewer;
mod information;
mod layout;
mod locale;
mod markdown;
pub(in crate::ui) use markdown::{FileOpenHost, FileOpenSink, FileTarget};
mod presentation;
mod retained_text;
mod rows;
mod scroller;
mod setting_trigger;
mod settings;
mod tool_summary;
mod transcript;
use super::status::chip;
use rows::{phase_appearance, runtime_color};

impl SessionPanel {
    /// Focuses this retained session panel after programmatic selection.
    ///
    /// `set_active` controls which content is mounted. It does not move native
    /// keyboard focus, so workspace/sidebar callers must use this method after
    /// selecting an existing panel.
    pub(in crate::ui) fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle.focus(window, cx);
    }

    /// Returns the retained composer focus handle for accessibility and shell
    /// keyboard routing. Callers use the panel's own focus method when making
    /// this handle active.
    #[cfg(test)]
    pub(in crate::ui) fn composer_focus_handle(&self, cx: &App) -> FocusHandle {
        self.composer.read(cx).focus_handle(cx)
    }

    /// `resource` must be the retained resource for `session_id`.
    ///
    /// Exactly one resource is retained per open session identity, so a second
    /// panel for the same session is a call-site error rather than something
    /// this adapter can repair.
    pub(in crate::ui) fn new(
        session_id: SessionId,
        resource: Entity<SessionResource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        assert_eq!(
            resource.read(cx).session_id(),
            &session_id,
            "session panel must use the resource that owns its session identity"
        );
        let mut projection = presentation::Presentation::default();
        projection.update_read(resource.read(cx).transcript_read(), |_, _| true);
        let scroller =
            cx.new(|cx| scroller::TranscriptScrollerState::new(projection.rows.len(), cx));
        let presentation = Rc::new(std::cell::RefCell::new(projection));
        let bound_draft_slot = Self::draft_slot(resource.read(cx));
        let initial_draft = Self::draft_value(resource.read(cx), bound_draft_slot);
        let locale = locale::SessionLocale::new(SupportedLocale::EnUs);
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .placeholder(locale.text(MessageId::SessionComposerPlaceholder))
                .default_value(initial_draft.clone())
        });
        let model_list = settings::new_model_list(cx.weak_entity(), window, cx);
        let (initial_extension_request, initial_extension_text) = {
            let conversation = resource.read(cx).conversation();
            match &conversation.pending_extension_request {
                Some(request) => (
                    Some(request.id.clone()),
                    request.prefill.clone().unwrap_or_default(),
                ),
                None => (None, String::new()),
            }
        };
        let extension_input =
            cx.new(|cx| InputState::new(window, cx).default_value(initial_extension_text.clone()));
        let extension_editor = cx
            .new(|cx| TextareaState::new(window, cx).default_value(initial_extension_text.clone()));
        let resource_observer = cx.observe_in(&resource, window, |panel, resource, window, cx| {
            panel.render_inputs_dirty = true;
            panel.sync_model_choices(window, cx);
            panel.sync_rows(cx);
            panel.observed_resource_change(&resource, window, cx);
        });
        let composer_observer = cx.observe(&composer, |panel, _, cx| {
            panel.render_inputs_dirty = true;
            panel.store_draft(cx);
            cx.notify();
        });
        let composer_focus = composer.read(cx).presentation().focus_handle().clone();
        let composer_focus_observers = [
            cx.on_focus(&composer_focus, window, |_, _, cx| cx.notify()),
            cx.on_blur(&composer_focus, window, |_, _, cx| cx.notify()),
        ];
        let scroller_observer = cx.observe_in(&scroller, window, |panel, _, window, cx| {
            if panel.presentation.borrow().pending || panel.restore_request.is_some() {
                panel.sync_rows(cx);
                panel.schedule_frame(window, cx);
            }
        });
        let render_observer = cx.observe(&cx.entity(), |panel, _, _| {
            panel.render_inputs_dirty = true;
        });
        Self {
            locale,
            session_id,
            resource,
            fallback_title: Default::default(),
            scroller,
            presentation,
            geometry: Rc::default(),
            mount_revision: 0,
            tracked_disclosures: std::collections::HashSet::new(),
            migrated_legacy: false,
            navigation_source: None,
            frame_pending: false,
            pane_geometry: Rc::new(PaneGeometry {
                measured: Cell::new(None),
                composed: Cell::new(None),
                refresh_scheduled: Cell::new(false),
            }),
            render_inputs_dirty: true,
            synchronized_stream: None,
            synchronized_phase: None,
            restore_request: None,
            verified_anchor: None,
            composer,
            model_list,
            model_open: false,
            thinking_open: false,
            thinking_menu: None,
            thinking_subscription: None,
            model_trigger_focus: cx.focus_handle(),
            thinking_trigger_focus: cx.focus_handle(),
            settings_sink: None,
            file_open_sink: None,
            image_viewer: None,
            extension_input,
            extension_editor,
            bound_extension_request: initial_extension_request,
            extension_input_drafts: HashMap::new(),
            extension_editor_drafts: HashMap::new(),
            bound_draft_slot,
            synchronized_composer_value: initial_draft,
            preserve_composer_on_next_resource_change: false,
            focus_handle: cx.focus_handle(),
            active: false,
            submit_sink: None,
            extension_sink: None,
            stop_sink: None,
            notice: None,
            _resource_observer: resource_observer,
            _composer_observer: composer_observer,
            _composer_focus_observers: composer_focus_observers,
            _scroller_observer: scroller_observer,
            _render_observer: render_observer,
            #[cfg(test)]
            layout_renders: Rc::new(std::cell::Cell::new(0)),
            #[cfg(test)]
            rendered_rows: Rc::new(std::cell::RefCell::new(Vec::new())),
        }
    }

    /// Refreshes only app-owned widget copy on this retained panel.
    pub(in crate::ui) fn set_locale(
        &mut self,
        locale: SupportedLocale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.locale.set_locale(locale);
        self.close_thinking_popup(window, cx);
        self.sync_model_choices(window, cx);
        let placeholder = self.text(MessageId::SessionComposerPlaceholder);
        self.composer.update(cx, |composer, cx| {
            composer.set_placeholder(placeholder, window, cx);
        });
        let pending = self
            .resource
            .read(cx)
            .conversation()
            .pending_extension_request
            .clone();
        if let Some(request) = pending {
            let placeholder = request
                .placeholder
                .unwrap_or_else(|| self.text(MessageId::SessionExtensionResponsePlaceholder));
            self.extension_input.update(cx, |input, cx| {
                input.set_placeholder(placeholder, window, cx);
            });
        }
        cx.notify();
    }

    /// Installs the shell's command path for composer prompts.
    pub(in crate::ui) fn set_submit_sink(&mut self, sink: SubmitSink) {
        self.submit_sink = Some(sink);
    }
    pub(in crate::ui) fn set_settings_sink(&mut self, sink: SettingsSink) {
        self.settings_sink = Some(sink);
    }

    pub(in crate::ui) fn set_file_open_sink(&mut self, sink: FileOpenSink) {
        self.file_open_sink = Some(sink);
        self.render_inputs_dirty = true;
    }

    /// Installs the shell's command path for extension-dialog replies.
    pub(in crate::ui) fn set_extension_sink(&mut self, sink: ExtensionSink) {
        self.extension_sink = Some(sink);
    }

    /// Installs the controller-backed Stop path. The shell's closure captures a
    /// weak reference so the panel never keeps the controller alive.
    pub(in crate::ui) fn set_stop_sink(&mut self, sink: StopSink) {
        self.stop_sink = Some(sink);
    }

    #[cfg(test)]
    fn matches_resource(&self, resource: &Entity<SessionResource>) -> bool {
        self.resource.entity_id() == resource.entity_id()
    }

    /// The panel's retained virtual-list state.
    #[cfg(test)]
    pub(in crate::ui) fn scroller(&self) -> &Entity<scroller::TranscriptScrollerState> {
        &self.scroller
    }

    #[cfg(test)]
    pub(in crate::ui) fn opening_viewport(&self, cx: &App) -> gpui_kit::Bounds<gpui_kit::Pixels> {
        self.scroller.read(cx).viewport_bounds()
    }

    #[cfg(test)]
    pub(in crate::ui) fn opening_painted_rows(&self) -> Vec<usize> {
        self.rendered_rows.borrow().clone()
    }

    #[cfg(test)]
    pub(in crate::ui) fn locale_stream_probe(
        &self,
        cx: &App,
    ) -> (Vec<u64>, usize, gpui_kit::Pixels, bool) {
        let state = self.scroller.read(cx);
        let offset = state.logical_scroll_top();
        (
            self.presentation
                .borrow()
                .rows
                .iter()
                .map(|row| row.key.0)
                .collect(),
            offset.item_ix,
            offset.offset_in_item,
            state.is_following_tail(),
        )
    }

    #[cfg(test)]
    pub(in crate::ui) fn locale_disclosure_probe(&self, source: usize, block: usize) -> String {
        let projection = self.presentation.borrow();
        let (index, _) = projection
            .source_location(source, block)
            .expect("populated source");
        projection.rows[index].key.disclosure()
    }

    #[cfg(test)]
    pub(in crate::ui) fn locale_composer_probe(
        &self,
        cx: &App,
    ) -> (gpui_kit::EntityId, std::ops::Range<usize>, usize) {
        (
            self.composer.entity_id(),
            self.composer.read(cx).selected_range(),
            self.composer.read(cx).cursor(),
        )
    }

    #[cfg(test)]
    pub(in crate::ui) fn pause_locale_probe(
        &mut self,
        offset: gpui_kit::Pixels,
        cx: &mut Context<Self>,
    ) {
        self.scroller.update(cx, |state, cx| {
            state.scroll_to(
                gpui_kit::ListOffset {
                    item_ix: 0,
                    offset_in_item: offset,
                },
                cx,
            );
        });
    }

    fn request_stop(&mut self, cx: &mut Context<Self>) {
        if let Some(sink) = self.stop_sink.clone() {
            sink(&self.session_id, cx);
            self.notice = None;
        } else {
            self.notice = Some(SessionNotice::warning(UiText::message(
                MessageId::SessionStopDisconnected,
            )));
        }
        cx.notify();
    }

    /// Records the panel's actual bounds during prepaint and coalesces one
    /// follow-up frame when they no longer match the retained composition.
    ///
    /// The probe is an absolutely positioned canvas, so it adds no layout of its
    /// own. It shares [`PaneGeometry`] with the render pass rather than reaching
    /// back into the panel, and the follow-up asks for a redraw with
    /// `App::notify` instead of re-entering the entity while a frame is drawn.
    /// The refresh is requested only while the measurement disagrees with the
    /// last composition, so stable frames never schedule another one.
    fn pane_geometry_probe(&self, cx: &Context<Self>) -> impl IntoElement {
        let geometry = self.pane_geometry.clone();
        let entity_id = cx.entity_id();
        canvas(
            move |bounds, window, _cx| {
                let size = bounds.size;
                geometry.measured.set(Some(size));
                if geometry.composed.get() != Some(size)
                    && !geometry.refresh_scheduled.replace(true)
                {
                    let geometry = geometry.clone();
                    window.on_next_frame(move |_, cx| {
                        geometry.refresh_scheduled.set(false);
                        if geometry.composed.get() != geometry.measured.get() {
                            cx.notify(entity_id);
                        }
                    });
                }
            },
            |_, (), _, _| {},
        )
        .absolute()
        .size_full()
    }
}

/// Draft slot a composer writes into.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DraftSlot {
    Prompt,
    Steer,
    FollowUp,
}

impl EventEmitter<PanelEvent> for SessionPanel {}

impl Focusable for SessionPanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for SessionPanel {
    fn panel_name(&self) -> &'static str {
        SESSION_PANEL_NAME
    }

    /// The product tab renderer owns session close, so the stock dock close is
    /// never allowed to remove a running tab behind the user's back.
    fn closable(&self, _: &App) -> bool {
        false
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.active == active {
            return;
        }
        self.active = active;
        if !active {
            self.model_open = false;
            self.close_thinking_popup(window, cx);
        }
        self.mount_revision += 1;
        self.geometry.borrow_mut().clear();
        self.resource.update(cx, |resource, cx| {
            resource.set_active(active);
            cx.notify();
        });
        if active {
            self.load_draft(window, cx);
        }
        cx.notify();
    }

    /// Notification only. Releasing a runtime, its subscriptions, or the
    /// resource itself belongs to the shell's close coordinator, which asks the
    /// resource for its close directive first.
    fn on_removed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_active(false, window, cx);
    }

    fn dump(&self, _: &App) -> PanelState {
        encode_panel_state(&WorkspacePanelPayload::Session(self.session_id.clone()))
    }
}

impl SessionPanel {
    /// Opens one prepared payload image in the panel's full-size overlay.
    pub(super) fn open_image_viewer(
        &mut self,
        image: std::sync::Arc<gpui_kit::Image>,
        text: SharedString,
    ) {
        self.image_viewer = Some(image_viewer::ViewerImage { image, text });
    }

    fn session_title(&self, summary: &crate::domain::SessionSummary, unread: bool) -> SharedString {
        if let Some(first) = summary.name_display.as_ref().or_else(|| {
            summary
                .name
                .is_none()
                .then_some(summary.first_message.as_ref())
                .flatten()
        }) {
            let mut cached = self.fallback_title.borrow_mut();
            if cached
                .as_ref()
                .is_none_or(|title| !std::sync::Arc::ptr_eq(&title.source, first))
            {
                *cached = Some(FallbackTitle {
                    source: first.clone(),
                    plain: SharedString::from(first.clone()),
                    marked: SharedString::from(format!("{first} •")),
                });
            }
            let title = cached.as_ref().expect("fallback cached");
            return if unread {
                title.marked.clone()
            } else {
                title.plain.clone()
            };
        }
        let empty = self.locale.text(MessageId::AppNewSessionName);
        let name = summary.display_name_or(&empty);
        if unread {
            format!("{name} •").into()
        } else {
            name.to_owned().into()
        }
    }
}

impl Panel for SessionPanel {
    fn tab_name(&self, cx: &App) -> Option<SharedString> {
        let summary = self.resource.read(cx).summary();
        Some(self.session_title(summary, summary.unread_activity))
    }

    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.session_title(self.resource.read(cx).summary(), false)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }

    fn title_bar(&self, _: &App) -> bool {
        false
    }
}

impl Render for SessionPanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        #[cfg(test)]
        let performance = self.resource.read(cx).performance();
        #[cfg(test)]
        let _sample = crate::ui::sessions::resource::RenderSample::new(performance.clone());
        #[cfg(test)]
        if self.active {
            performance
                .active_renders
                .set(performance.active_renders.get() + 1);
        } else {
            performance
                .inactive_renders
                .set(performance.inactive_renders.get() + 1);
        }
        let tokens = MaterialTokens::current(cx);
        // Descendant list/motion invalidation reaches this shell in GPUI. Only
        // explicit panel/resource changes or geometry changes refresh the
        // retained transcript renderer and its composition inputs. The window
        // viewport stays fixed when the dock resizes this pane, so the retained
        // composition keys off the panel's own measured bounds; the viewport
        // only stands in until the first prepaint measurement arrives.
        let geometry_input = self
            .pane_geometry
            .measured
            .get()
            .unwrap_or_else(|| window.viewport_size());
        let geometry_changed = self.pane_geometry.composed.get() != Some(geometry_input);
        let wheel_only = !self.render_inputs_dirty
            && !geometry_changed
            && !self.presentation.borrow().pending
            && self.restore_request.is_none();
        self.pane_geometry.composed.set(Some(geometry_input));
        self.render_inputs_dirty = false;
        if !wheel_only {
            self.sync_rows(cx);
        }
        self.schedule_frame(window, cx);
        #[cfg(test)]
        if !wheel_only {
            self.layout_renders.set(self.layout_renders.get() + 1);
        }

        let resource = self.resource.clone();
        let (name, unread, runtime, phase, mounts) = {
            let state = resource.read(cx);
            let conversation = state.conversation();
            (
                // A `setTitle` extension title names the tab's content while it
                // is set; the session name remains the tab identity.
                conversation
                    .extension_title
                    .clone()
                    .map(SharedString::from)
                    .unwrap_or_else(|| self.session_title(state.summary(), false)),
                state.summary().unread_activity,
                state.runtime_state().clone(),
                conversation.phase.clone(),
                state.mounts_conversation(),
            )
        };

        let header = div()
            .h_flex()
            .w_full()
            .min_w_0()
            .h(px(36.))
            .flex_shrink_0()
            .items_center()
            .gap(theme::spacing::SM)
            .px(theme::spacing::LG)
            .bg(tokens.surface_container_low)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .truncate()
                    .text_size(theme::typography::LABEL_MEDIUM.size)
                    .line_height(theme::typography::LABEL_MEDIUM.line_height)
                    .text_color(tokens.on_surface)
                    .child(name),
            )
            .when(unread, |header| {
                header.child(chip(
                    tokens.primary,
                    tokens.primary_container,
                    &self.text(MessageId::SessionUnreadActivity),
                ))
            })
            .child(self.runtime_chip(&runtime, &tokens))
            .when_some(self.phase_chip(&phase, &tokens), |header, phase| {
                header.child(phase)
            });

        let body = transcript::render_conversation(
            transcript::ConversationRender {
                panel: self,
                resource: &self.resource,
                mounts,
                refresh_renderer: !wheel_only,
                tokens: &tokens,
                #[cfg(test)]
                performance: &performance,
            },
            window,
            cx,
        );
        let mut panel = div()
            .size_full()
            .min_w_0()
            .v_flex()
            // The panel is the positioning context for the image-viewer overlay,
            // which mounts above the transcript and composer.
            .relative()
            .child(self.pane_geometry_probe(cx))
            // This panel paints the dock card's bottom strip, so it owns the
            // card's bottom corners. GPUI clips with a rectangle only, so a
            // rounded ancestor background cannot round a child that paints over
            // it.
            .rounded_b(theme::shape::PANEL)
            .track_focus(&self.focus_handle)
            .on_action(cx.listener(Self::copy_details))
            .bg(tokens.surface)
            .text_color(tokens.on_surface)
            .child(header)
            .when_some(self.notice.clone(), |panel, notice| {
                let (foreground, background) = match notice.level {
                    NoticeLevel::Warning => (tokens.warning, tokens.warning_container),
                    NoticeLevel::Error => (tokens.error, tokens.error_container),
                };
                panel.child(
                    div()
                        .flex_shrink_0()
                        .px(theme::spacing::MD)
                        .py(theme::spacing::XS)
                        .bg(background)
                        .text_color(foreground)
                        .text_size(theme::typography::LABEL_SMALL.size)
                        .line_height(theme::typography::LABEL_SMALL.line_height)
                        .child(self.locale.render(&notice.message)),
                )
            })
            .child(body)
            .when_some(
                self.render_extension_dialog(&tokens, cx),
                |panel, dialog| panel.child(dialog),
            )
            .when_some(
                self.render_extension_widgets(&tokens, cx),
                |panel, widgets| panel.child(widgets),
            )
            .child(self.render_composer(&tokens, window, cx));
        if let Some(viewer) = self.image_viewer.clone() {
            let close: image_viewer::ViewerClose = Rc::new(cx.listener(|panel, _, _, cx| {
                panel.image_viewer = None;
                cx.notify();
            }));
            panel = panel.child(image_viewer::render(&viewer, &tokens, &self.locale, close));
        }
        panel
    }
}

#[cfg(test)]
mod tests;
