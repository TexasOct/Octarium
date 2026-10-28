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

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, Task, Window, canvas,
    component::{
        IconName, StyledExt as _,
        dock::{BasePanel, Panel, PanelEvent, PanelState},
        input::{InputState, TextareaState},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use minipi_domain::session::message::ExtensionMethod;
use minipi_ui_framework::encode_panel_state;
use serde_json::{Value, json};

use crate::{
    domain::{
        ConversationPhase, RuntimeState, SessionId,
        settings::locale::SupportedLocale,
        workspace::{SESSION_PANEL_NAME, WorkspacePanelPayload},
    },
    i18n::message::{MessageId, UiText},
    resource::{ComposerMode, SessionResource},
    theme::{self, MaterialTokens},
};

/// Delivers one composer prompt to the shell's command path.
///
/// The panel never talks to Pi. The sink returns `false` when the command path
/// cannot accept the prompt yet, such as a full or disconnected runtime queue,
/// so the panel keeps the draft instead of dropping it or replaying an accepted
/// command.
pub type NewSessionCompletion = Box<dyn FnOnce(Result<(), String>, &mut Window, &mut App)>;
pub type NewSessionSink = Rc<dyn Fn(NewSessionCompletion, &mut Window, &mut App)>;

pub(crate) type SubmitSink = Rc<dyn Fn(&SessionId, String, &mut App) -> bool>;
pub(crate) type ImageSubmitSink =
    Rc<dyn Fn(&SessionId, String, Vec<minipi_domain::session::PromptImage>, &mut App) -> bool>;

/// Delivers one extension-dialog reply to the shell's command path.
///
/// The value is the raw Pi extension payload the dialog produced, such as
/// `{"value": ...}`, `{"confirmed": ...}`, or `{"cancelled": true}`.
/// `false` means the command path refused it, so the panel keeps the typed
/// text and reports the refusal instead of pretending the dialog was answered.
pub(crate) type ExtensionSink = Rc<dyn Fn(&SessionId, Value, &mut App) -> bool>;

/// Requests Stop for the owning session through the controller.
///
/// The shell's command path owns queue clearing and the `abort` verb; the panel
/// only signals intent, so a tab move or an inactive panel can never reach the
/// supervisor by itself.
pub(crate) type StopSink = Rc<dyn Fn(&SessionId, &mut App)>;
pub(crate) type QueueSink = Rc<
    dyn Fn(
        &SessionId,
        super::controller::QueueTarget,
        super::controller::QueueAction,
        &mut App,
    ) -> bool,
>;
pub(crate) type SettingsSink =
    Rc<dyn Fn(&SessionId, minipi_api::commands::SettingsIntent, &mut App)>;

const SESSION_NOTICE_DURATION: Duration = Duration::from_secs(5);

/// Severity of a session-scoped notice shown above the conversation.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum NoticeLevel {
    Warning,
    Error,
}

pub(crate) type RenameSink = Rc<dyn Fn(&SessionId, String, &mut App) -> bool>;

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

pub use composer::ComposerSnapshot;
use composer::DraftSlot;
use stream::stream_owner;
pub use stream_owner::RowRenderObserver;
use stream_owner::TranscriptState;

/// Copied position of the retained timeline. Display keys support equality
/// within this panel's lifetime; they are not persisted document identities.
#[derive(Clone, Debug, PartialEq)]
pub struct StreamScrollSnapshot {
    pub row_keys: Vec<u64>,
    pub item_ix: usize,
    pub offset_in_item: gpui_kit::Pixels,
    pub following_tail: bool,
}

/// Retained editor and local input jobs; draft payloads stay on the resource.
struct ComposerState {
    composer: Entity<TextareaState>,
    completion: completion::Completion,
    native_pending: bool,
    attachments: attachments::Attachments,
    /// Exact editor-to-slot synchronization; resource payloads remain authoritative.
    draft_binding: draft_binding::DraftBinding,
}

pub struct SessionPanel {
    transcript: TranscriptState,
    composer_state: ComposerState,
    /// Shared with virtual row closures; each panel retains its own locale state.
    locale: locale::SessionLocale,
    pub(crate) session_id: SessionId,
    resource: Entity<SessionResource>,
    fallback_title: std::cell::RefCell<Option<FallbackTitle>>,
    new_session_sink: Option<NewSessionSink>,
    pub(crate) completion_backend: Option<(minipi_api::BackendHandle, minipi_api::SessionKey)>,
    model_list: Entity<settings::ModelList>,
    model_search: Entity<minipi_component::search::PopupSearch>,
    _model_query_events: Subscription,
    thinking_menu: Option<Entity<gpui_kit::component::menu::PopupMenu>>,
    thinking_subscription: Option<Subscription>,
    model_open: bool,
    thinking_open: bool,
    model_trigger_focus: FocusHandle,
    thinking_trigger_focus: FocusHandle,
    settings_sink: Option<SettingsSink>,
    pub(crate) rename_sink: Option<RenameSink>,
    file_open_sink: Option<FileOpenSink>,
    file_images: Option<minipi_ui_text::image::ImageLoader>,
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
    /// Request identity and independent unsent answers for the retained widgets.
    extension_binding: extension_binding::ExtensionBinding,
    focus_handle: FocusHandle,
    active: bool,
    work_timer: Entity<work_time::WorkTimer>,
    submit_sink: Option<SubmitSink>,
    image_submit_sink: Option<ImageSubmitSink>,
    extension_sink: Option<ExtensionSink>,
    stop_sink: Option<StopSink>,
    queue_sink: Option<QueueSink>,
    queue_cards: Vec<super::controller::QueueCard>,
    queue_busy: bool,
    /// Refusal or failure from the last command-path interaction.
    notice: Option<SessionNotice>,
    /// Replacing or clearing a notice cancels its previous dismissal timer.
    notice_dismissal: Option<Task<()>>,
    _resource_observer: Subscription,
    _composer_observer: Subscription,
    _composer_submit: Subscription,
    _composer_focus_observers: [Subscription; 2],
    _scroller_observer: Subscription,
    _render_observer: Subscription,
}

mod activity;
mod attachments;
mod completion;
mod composer;
use stream::{content, groups, layout, locale, presentation, scroller, stream_render, work_time};
#[cfg(test)]
use stream::{information, rows};
#[path = "panel/composer/draft_binding.rs"]
mod draft_binding;
#[path = "panel/extensions/binding.rs"]
mod extension_binding;
mod extensions;
mod image_viewer;
mod native_commands;
use minipi_ui_text::markdown;
mod queue;
pub use markdown::{FileOpenSink, FileTarget};
mod setting_trigger;
mod settings;
use minipi_ui_message as stream;
mod transcript;
mod view_state;
pub use view_state::StreamPresentationSnapshot;

impl SessionPanel {
    pub fn scroller_identity(&self) -> gpui_kit::EntityId {
        self.transcript.scroller.entity_id()
    }

    /// Focuses this retained session panel after programmatic selection.
    ///
    /// `set_active` controls which content is mounted. It does not move native
    /// keyboard focus, so workspace/sidebar callers must use this method after
    /// selecting an existing panel.
    pub fn focus(&self, window: &mut Window, cx: &mut App) {
        self.focus_handle.focus(window, cx);
    }

    /// Reads the current viewport without lending the mutable scroller entity.
    pub fn stream_viewport(&self, cx: &App) -> gpui_kit::Bounds<gpui_kit::Pixels> {
        self.transcript.scroller.read(cx).viewport_bounds()
    }

    pub fn stream_scroll_snapshot(&self, cx: &App) -> StreamScrollSnapshot {
        let state = self.transcript.scroller.read(cx);
        let offset = state.logical_scroll_top();
        StreamScrollSnapshot {
            row_keys: self
                .transcript
                .activity_groups
                .borrow()
                .rows
                .iter()
                .map(|row| row.key.0)
                .collect(),
            item_ix: offset.item_ix,
            offset_in_item: offset.offset_in_item,
            following_tail: state.is_following_tail(),
        }
    }

    /// Current display identity for a source block, when it has been projected.
    pub fn disclosure_key(&self, source: usize, block: usize) -> Option<String> {
        let projection = self.transcript.presentation.borrow();
        let (index, _) = projection.source_location(source, block)?;
        projection.rows.get(index).map(|row| row.key.disclosure())
    }

    /// Replaces the shell's row observer without rebuilding the timeline or
    /// changing its scroll position. Existing row closures read this same slot.
    /// The callback has no mutable view context and should only record events.
    pub fn set_row_render_observer(&mut self, observer: Option<RowRenderObserver>) {
        *self.transcript.row_render_observer.borrow_mut() = observer;
    }

    /// `resource` must be the retained resource for `session_id`.
    ///
    /// Exactly one resource is retained per open session identity, so a second
    /// panel for the same session is a call-site error rather than something
    /// this adapter can repair.
    pub(crate) fn new(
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
        if let Some(read) = resource.read(cx).transcript_read() {
            projection.update_read(read, |_, _| true);
        }
        let mut groups = groups::ActivityGroups::default();
        groups.rebuild(&projection.rows, |key| {
            resource.read(cx).is_expanded(&key.disclosure())
        });
        let scroller = cx.new(|cx| scroller::TranscriptScrollerState::new(groups.rows.len(), cx));
        let activity_groups = Rc::new(std::cell::RefCell::new(groups));
        let presentation = Rc::new(std::cell::RefCell::new(projection));
        let initial_draft_slot = Self::draft_slot(resource.read(cx));
        let initial_draft = Self::draft_value(resource.read(cx), initial_draft_slot);
        let locale = locale::SessionLocale::new(SupportedLocale::EnUs);
        let work_timer = cx.new(|_| work_time::WorkTimer::new(locale.clone()));
        let composer = cx.new(|cx| {
            TextareaState::new(window, cx)
                .submit_on_enter(true)
                .auto_grow(1, layout::COMPOSER_MAX_ROWS)
                .soft_wrap(true)
                .placeholder(locale.text(MessageId::SessionComposerPlaceholder))
                .default_value(initial_draft.clone())
        });
        let mut extension_binding = extension_binding::ExtensionBinding::default();
        let initial_extension_values = extension_binding
            .sync(
                resource
                    .read(cx)
                    .conversation()
                    .and_then(|conversation| conversation.pending_extension_request.as_ref()),
                "",
                "",
            )
            .unwrap_or_default();
        let extension_input =
            cx.new(|cx| InputState::new(window, cx).default_value(initial_extension_values.input));
        let extension_editor = cx.new(|cx| {
            TextareaState::new(window, cx).default_value(initial_extension_values.editor)
        });
        let resource_observer = cx.observe_in(&resource, window, |panel, resource, window, cx| {
            panel.transcript.render_inputs_dirty = true;
            panel.sync_completion_runtime(cx);
            panel.sync_model_choices(window, cx);
            panel.sync_rows(cx);
            panel.sync_work_timer(cx);
            panel.observed_resource_change(&resource, window, cx);
        });
        let composer_observer = cx.observe(&composer, |panel, _, cx| {
            panel.refresh_completion(cx);
            panel.transcript.render_inputs_dirty = true;
            panel.store_draft(cx);
            cx.notify();
        });
        let composer_focus = composer.read(cx).presentation().focus_handle().clone();
        let composer_submit =
            cx.subscribe_in(&composer, window, |panel, composer, event, window, cx| {
                if let gpui_kit::component::input::InputEvent::PressEnter { shift: false, .. } =
                    event
                {
                    // Read the stock input's marked range through its public platform
                    // bridge. Candidate confirmation is never a composer submission.
                    use gpui_kit::InputHandler as _;
                    let mut handler = gpui_kit::ElementInputHandler::new(
                        composer.read(cx).input_bounds(),
                        composer.clone(),
                    );
                    if handler.marked_text_range(window, cx).is_none() {
                        panel.submit_draft(window, cx);
                    }
                }
            });
        let composer_focus_observers = [
            cx.on_focus(&composer_focus, window, |_, _, cx| cx.notify()),
            cx.on_blur(&composer_focus, window, |_, _, cx| cx.notify()),
        ];
        let scroller_observer = cx.observe_in(&scroller, window, |panel, _, window, cx| {
            if panel.transcript.pairing_needs_sync(cx) || panel.transcript.restore_request.is_some()
            {
                panel.sync_rows(cx);
                panel.schedule_frame(window, cx);
            }
        });
        let render_observer = cx.observe(&cx.entity(), |panel, _, _| {
            panel.transcript.render_inputs_dirty = true;
        });
        let model_list = settings::new_model_list(cx.weak_entity(), window, cx);
        let target = model_list.clone();
        let model_search = cx.new(|cx| {
            minipi_component::search::PopupSearch::new(
                locale.text(MessageId::SessionModelSearch),
                move |cx| target.read(cx).focus_handle(cx),
                window,
                cx,
            )
        });
        let model_query_events = cx.subscribe_in(
            &model_search,
            window,
            |panel, _, event, window, cx| match event {
                minipi_component::search::PopupSearchEvent::Query(query) => {
                    panel
                        .model_list
                        .update(cx, |list, cx| list.set_query(query, window, cx));
                }
                minipi_component::search::PopupSearchEvent::Cancel => {
                    panel.model_open = false;
                    panel.clear_model_search_later(window, cx);
                    panel.model_trigger_focus.focus(window, cx);
                    cx.notify();
                }
            },
        );
        Self {
            transcript: TranscriptState::new(scroller, presentation, activity_groups),
            composer_state: ComposerState {
                composer,
                completion: Default::default(),
                native_pending: false,
                attachments: attachments::Attachments::default(),
                draft_binding: draft_binding::DraftBinding::new(initial_draft_slot, initial_draft),
            },
            locale,
            session_id,
            resource,
            fallback_title: Default::default(),
            new_session_sink: None,
            completion_backend: None,
            model_list,
            model_search,
            _model_query_events: model_query_events,
            thinking_menu: None,
            thinking_subscription: None,
            model_open: false,
            thinking_open: false,
            model_trigger_focus: cx.focus_handle(),
            thinking_trigger_focus: cx.focus_handle(),
            settings_sink: None,
            rename_sink: None,
            file_open_sink: None,
            file_images: None,
            image_viewer: None,
            extension_input,
            extension_editor,
            extension_binding,
            focus_handle: cx.focus_handle(),
            active: false,
            work_timer,
            submit_sink: None,
            image_submit_sink: None,
            extension_sink: None,
            stop_sink: None,
            queue_sink: None,
            queue_cards: Vec::new(),
            queue_busy: false,
            notice: None,
            notice_dismissal: None,
            _resource_observer: resource_observer,
            _composer_observer: composer_observer,
            _composer_submit: composer_submit,
            _composer_focus_observers: composer_focus_observers,
            _scroller_observer: scroller_observer,
            _render_observer: render_observer,
        }
    }

    /// Refreshes only app-owned widget copy on this retained panel.
    pub fn set_locale(
        &mut self,
        locale: SupportedLocale,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.locale.set_locale(locale);
        self.work_timer.update(cx, |_, cx| cx.notify());
        self.close_thinking_popup(window, cx);
        self.sync_model_choices(window, cx);
        let search = self.text(MessageId::SessionModelSearch);
        self.model_search
            .update(cx, |field, cx| field.set_placeholder(search, window, cx));
        let placeholder = self.text(MessageId::SessionComposerPlaceholder);
        self.composer_state.composer.update(cx, |composer, cx| {
            composer.set_placeholder(placeholder, window, cx);
        });
        let pending = self
            .resource
            .read(cx)
            .conversation()
            .and_then(|conversation| conversation.pending_extension_request.clone());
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
    pub(crate) fn set_submit_sink(&mut self, sink: SubmitSink) {
        self.submit_sink = Some(sink);
    }
    pub(crate) fn set_image_submit_sink(&mut self, sink: ImageSubmitSink) {
        self.image_submit_sink = Some(sink);
    }
    pub(crate) fn set_settings_sink(&mut self, sink: SettingsSink) {
        self.settings_sink = Some(sink);
    }

    pub fn set_file_image_loader(&mut self, loader: Option<minipi_ui_text::image::ImageLoader>) {
        self.file_images = loader;
        self.transcript.render_inputs_dirty = true;
    }
    pub fn set_file_open_sink(&mut self, sink: FileOpenSink) {
        self.file_open_sink = Some(sink);
        self.transcript.render_inputs_dirty = true;
    }

    /// Installs the shell's command path for extension-dialog replies.
    pub(crate) fn set_extension_sink(&mut self, sink: ExtensionSink) {
        self.extension_sink = Some(sink);
    }

    /// Installs the controller-backed Stop path. The shell's closure captures a
    /// weak reference so the panel never keeps the controller alive.
    pub(crate) fn set_stop_sink(&mut self, sink: StopSink) {
        self.stop_sink = Some(sink);
    }

    #[cfg(test)]
    fn matches_resource(&self, resource: &Entity<SessionResource>) -> bool {
        self.resource.entity_id() == resource.entity_id()
    }

    /// The panel's retained virtual-list state.
    #[cfg(test)]
    pub(crate) fn scroller(&self) -> &Entity<scroller::TranscriptScrollerState> {
        &self.transcript.scroller
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn opening_viewport(&self, cx: &App) -> gpui_kit::Bounds<gpui_kit::Pixels> {
        self.transcript.scroller.read(cx).viewport_bounds()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn opening_painted_rows(&self) -> Vec<usize> {
        self.transcript.rendered_rows.borrow().clone()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn locale_stream_probe(&self, cx: &App) -> (Vec<u64>, usize, gpui_kit::Pixels, bool) {
        let state = self.transcript.scroller.read(cx);
        let offset = state.logical_scroll_top();
        (
            self.transcript
                .activity_groups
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

    #[cfg(any(test, feature = "test-support"))]
    pub fn locale_disclosure_probe(&self, source: usize, block: usize) -> String {
        let projection = self.transcript.presentation.borrow();
        let (index, _) = projection
            .source_location(source, block)
            .expect("populated source");
        projection.rows[index].key.disclosure()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn restored_composer_value(&self, cx: &App) -> String {
        self.composer_state.composer.read(cx).value().to_string()
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn locale_composer_probe(
        &self,
        cx: &App,
    ) -> (gpui_kit::EntityId, std::ops::Range<usize>, usize) {
        (
            self.composer_state.composer.entity_id(),
            self.composer_state.composer.read(cx).selected_range(),
            self.composer_state.composer.read(cx).cursor(),
        )
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn pause_locale_probe(&mut self, offset: gpui_kit::Pixels, cx: &mut Context<Self>) {
        self.scroll_to_stream(
            gpui_kit::ListOffset {
                item_ix: 0,
                offset_in_item: offset,
            },
            cx,
        );
    }

    fn set_notice(&mut self, notice: Option<SessionNotice>, cx: &mut Context<Self>) {
        self.notice_dismissal = None;
        self.notice = notice;
        if self.notice.is_some() {
            let timer = cx.background_executor().timer(SESSION_NOTICE_DURATION);
            self.notice_dismissal = Some(cx.spawn(async move |panel, cx| {
                timer.await;
                let _ = panel.update(cx, |panel, cx| {
                    panel.notice = None;
                    panel.notice_dismissal = None;
                    cx.notify();
                });
            }));
        }
        cx.notify();
    }

    /// Admission failures belong to the retained pane, independently of the
    /// Backend conversation and its transcript provenance.
    pub fn show_command_failure(&mut self, detail: String, cx: &mut Context<Self>) {
        self.set_notice(Some(SessionNotice::error(UiText::verbatim(detail))), cx);
    }

    #[cfg(test)]
    pub(crate) fn command_notice_text(&self) -> Option<String> {
        self.notice
            .as_ref()
            .map(|notice| self.locale.render(&notice.message).to_string())
    }

    fn request_stop(&mut self, cx: &mut Context<Self>) {
        if let Some(sink) = self.stop_sink.clone() {
            sink(&self.session_id, cx);
            self.set_notice(None, cx);
        } else {
            self.set_notice(
                Some(SessionNotice::warning(UiText::message(
                    MessageId::SessionStopDisconnected,
                ))),
                cx,
            );
        }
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
        let geometry = self.transcript.pane_geometry.clone();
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
        self.sync_work_timer(cx);
        if !active {
            self.model_open = false;
            self.clear_model_search_later(window, cx);
            self.close_thinking_popup(window, cx);
        }
        self.transcript.mount_revision += 1;
        self.transcript.geometry.borrow_mut().clear();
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
        // Probe the dimensions here, on the open event, rather than on every
        // overlay frame: the retained bytes are already in memory and the
        // header read is cheap once per image.
        let (meta, aspect) = image_viewer::metadata(&image);
        self.image_viewer = Some(image_viewer::ViewerImage {
            image,
            text,
            meta,
            aspect,
        });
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
    fn dropdown_menu(
        &mut self,
        menu: gpui_kit::component::menu::PopupMenu,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::component::menu::PopupMenu {
        let weak = cx.weak_entity();
        menu.item(
            gpui_kit::component::menu::PopupMenuItem::new(self.text(MessageId::SessionRename))
                .icon(gpui_kit::assets::IconName::Pencil)
                .on_click(move |_, window, cx| {
                    let _ = weak.update(cx, |panel, cx| panel.open_rename(window, cx));
                }),
        )
    }

    fn tab_name(&self, cx: &App) -> Option<SharedString> {
        let summary = self.resource.read(cx).summary();
        Some(self.session_title(summary, summary.unread_activity))
    }

    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let resource = self.resource.read(cx);
        let summary = resource.summary();
        div()
            .id(("session-tab-title", self.resource.entity_id()))
            .h_flex()
            .min_w_0()
            .items_center()
            .gap(theme::spacing::SM)
            .when_some(
                resource
                    .conversation()
                    .and_then(|conversation| conversation.extension_title.clone()),
                |title, text| {
                    title.tooltip(move |window, cx| {
                        minipi_component::overlay::tooltip(text.clone()).build(window, cx)
                    })
                },
            )
            .when_some(self.tab_status(cx), |title, status| title.child(status))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .child(self.session_title(summary, summary.unread_activity)),
            )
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
        use gpui_kit::TestSupportExt as _;

        #[cfg(test)]
        let performance = self.resource.read(cx).performance();
        #[cfg(test)]
        let _sample = crate::resource::RenderSample::new(performance.clone());
        if self.active {
            self.resource.read(cx).record_active_render();
        }
        #[cfg(test)]
        if !self.active {
            performance
                .inactive_renders
                .set(performance.inactive_renders.get() + 1);
        }
        let tokens = MaterialTokens::current(cx);
        self.transcript.note_layout_metrics(window, cx);
        self.sync_work_timer(cx);
        self.sync_model_choices(window, cx);
        self.sync_attachment_previews(cx);
        // Descendant list/motion invalidation reaches this shell in GPUI. Only
        // explicit panel/resource changes or geometry changes refresh the
        // retained transcript renderer and its composition inputs. The window
        // viewport stays fixed when the dock resizes this pane, so the retained
        // composition keys off the panel's own measured bounds; the viewport
        // only stands in until the first prepaint measurement arrives.
        let geometry_input = self
            .transcript
            .pane_geometry
            .measured
            .get()
            .unwrap_or_else(|| window.viewport_size());
        let geometry_changed = self.transcript.pane_geometry.composed.get() != Some(geometry_input);
        if geometry_changed {
            self.transcript.invalidate_pairing_layout();
        }
        let wheel_only = !self.transcript.render_inputs_dirty
            && !geometry_changed
            && !self.transcript.pairing_needs_sync(cx)
            && self.transcript.restore_request.is_none();
        self.transcript
            .pane_geometry
            .composed
            .set(Some(geometry_input));
        self.transcript.render_inputs_dirty = false;
        if !wheel_only {
            self.sync_rows(cx);
        }
        self.schedule_frame(window, cx);
        #[cfg(test)]
        if !wheel_only {
            self.transcript
                .layout_renders
                .set(self.transcript.layout_renders.get() + 1);
        }

        let resource = self.resource.clone();
        let mounts = resource.read(cx).mounts_conversation();

        let body = stream::render_conversation(
            {
                #[allow(unused_mut)]
                let mut value = stream::ConversationRender::new(
                    {
                        #[allow(unused_mut)]
                        let mut value = stream_render::TranscriptInput::new(
                            &self.transcript.scroller,
                            &self.transcript.activity_groups,
                            &self.transcript.geometry,
                            self.transcript.mount_revision,
                            &self.transcript.detail_scrolls,
                            &self.transcript.row_render_observer,
                        )
                        .with_work_timer(self.work_timer.clone())
                        .with_reading_geometry(&self.transcript.pane_geometry);
                        #[cfg(any(test, feature = "test-support"))]
                        {
                            value.rendered_rows = self.transcript.rendered_rows.clone();
                        }
                        value
                    },
                    &self.locale,
                    &self.focus_handle,
                    self.file_open_sink.as_ref(),
                    Self::transcript_events(cx),
                    self.transcript_disclosures(),
                    resource
                        .read(cx)
                        .settings()
                        .is_some_and(|settings| settings.operation.is_none()),
                    mounts,
                    !wheel_only,
                    &tokens,
                );
                value.file_images = self.file_images.as_ref();
                #[cfg(test)]
                {
                    value.performance =
                        transcript::stream_performance_observer(performance.clone());
                }
                value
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
            .when_some(self.notice.clone(), |panel, notice| {
                let (foreground, background) = match notice.level {
                    NoticeLevel::Warning => (tokens.warning, tokens.warning_container),
                    NoticeLevel::Error => (tokens.error, tokens.error_container),
                };
                panel.child(
                    div()
                        .id("session-notice")
                        .test_support()
                        .role(gpui_kit::Role::Status)
                        .aria_label(self.locale.render(&notice.message))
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
