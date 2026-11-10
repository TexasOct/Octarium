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
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, Task, Window,
    component::{
        IconName, StyledExt as _,
        input::{InputState, TextareaState},
    },
    div, px,
};
use octarium_api::commands::ExtensionAnswer;
use octarium_domain::session::message::ExtensionMethod;

use crate::{
    domain::{ConversationPhase, RuntimeState, SessionId, settings::locale::SupportedLocale},
    i18n::message::MessageId,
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
/// Opens a distinct session; the source session retains its original agent.
pub type NewAgentSessionSink = Rc<dyn Fn(String, NewSessionCompletion, &mut Window, &mut App)>;

pub(crate) type SubmitSink = Rc<dyn Fn(&SessionId, String, &mut App) -> bool>;
pub(crate) type ImageSubmitSink =
    Rc<dyn Fn(&SessionId, String, Vec<octarium_domain::session::PromptImage>, &mut App) -> bool>;

/// Delivers one extension-dialog reply to the shell's command path.
///
/// The answer is a typed Backend intent; native encoding belongs to the agent
/// adapter. `false` means the command path refused admission, so the panel keeps
/// the typed text and reports the refusal. Admission is not delivery confirmation.
pub(crate) type ExtensionSink = Rc<dyn Fn(&SessionId, ExtensionAnswer, &mut App) -> bool>;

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
    Rc<dyn Fn(&SessionId, octarium_api::commands::SettingsIntent, &mut App)>;
pub(crate) type RenameSink = Rc<dyn Fn(&SessionId, String, &mut App) -> bool>;

/// An inactive panel keeps its reading position but, after this grace period,
/// releases the projection and reading documents it can rebuild from the
/// retained snapshot. Switching tabs quickly therefore stays warm.
const COLD_RECLAIM_AFTER: Duration = Duration::from_secs(30);

pub use composer::ComposerSnapshot;
use composer::DraftSlot;
use dock::FallbackTitle;
use notices::SessionNotice;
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

/// One deferred `/compact` intent. It owns no transport request until the
/// runtime is genuinely idle; the presentation is a normal queued row.
#[derive(Clone, Debug, PartialEq)]
struct QueuedCompact {
    display: String,
    instructions: Option<String>,
}

/// Retained editor and local input jobs; draft payloads stay on the resource.
struct ComposerState {
    composer: Entity<TextareaState>,
    completion: completion::Completion,
    native_pending: bool,
    queued_compact: Option<QueuedCompact>,
    attachments: attachments::Attachments,
    /// Exact editor-to-slot synchronization; resource payloads remain authoritative.
    draft_binding: draft_binding::DraftBinding,
    drafts_ready: bool,
    initial_prompt: Option<(String, Vec<octarium_domain::session::PromptImage>)>,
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
    new_agent_session_sink: Option<NewAgentSessionSink>,
    agent_picker:
        Entity<octarium_component::picker::Picker<octarium_api::snapshots::SettingAction>>,
    agent_change_pending: bool,
    pub(crate) completion_backend: Option<(octarium_api::BackendHandle, octarium_api::SessionKey)>,
    model_picker:
        Entity<octarium_component::picker::Picker<octarium_api::snapshots::SettingAction>>,
    thinking_picker:
        Entity<octarium_component::picker::Picker<octarium_api::snapshots::SettingAction>>,
    options_picker:
        Entity<octarium_component::picker::Picker<octarium_api::snapshots::SettingAction>>,
    settings_connect_pending: bool,
    settings_toolbar: settings::toolbar::SettingsToolbar,
    pending_settings: Option<settings::PendingSettings>,
    settings_cancel_focus: FocusHandle,
    permission_timeout_seen: Option<(u64, String)>,
    permission_pending: Vec<(octarium_api::identity::RuntimeLease, String)>,
    permission_uncertain: Vec<(octarium_api::identity::RuntimeLease, String)>,
    settings_sink: Option<SettingsSink>,
    pub(crate) rename_sink: Option<RenameSink>,
    file_open_sink: Option<FileOpenSink>,
    file_images: Option<octarium_ui_text::image::ImageLoader>,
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
    selection_scope: octarium_component::selection::PaneSelection,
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
    /// Pending cold-cache reclaim for an inactive panel; cancelled on reactivation.
    cold_reclaim: Option<Task<()>>,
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
mod dock;
mod notices;
mod view;
use stream::{content, groups, layout, locale, presentation, scroller, stream_render, work_time};
#[cfg(test)]
use stream::{information, rows};
mod draft_binding;
mod extension_binding;
mod extensions;
mod image_viewer;
mod native_commands;
use octarium_ui_text::markdown;
mod permissions;
mod plan;
mod queue;
pub use markdown::{FileOpenSink, FileTarget};
mod settings;
use octarium_ui_message as stream;
mod transcript;
mod view_state;
pub use view_state::StreamPresentationSnapshot;

impl SessionPanel {
    /// Release derived presentation state once an inactive panel has stayed
    /// cold. The session resource, drafts, disclosures and scroll anchor are
    /// untouched, so reactivation rebuilds the same rows at the same position.
    pub(super) fn schedule_cold_reclaim(&mut self, cx: &mut Context<Self>) {
        self.cold_reclaim = None;
        let timer = cx.background_executor().timer(COLD_RECLAIM_AFTER);
        self.cold_reclaim = Some(cx.spawn(async move |panel, cx| {
            timer.await;
            let _ = panel.update(cx, |panel, cx| {
                panel.cold_reclaim = None;
                if panel.active {
                    return;
                }
                if panel.transcript.reclaim_derived(cx) {
                    cx.notify();
                }
            });
        }));
    }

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
        let drafts_ready = resource.read(cx).drafts_ready();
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
        let thinking_picker = settings::create_thinking_picker(window, cx);
        let model_picker = settings::create_model_picker(&locale, window, cx);
        let options_picker = settings::create_options_picker(&locale, window, cx);
        let agent_picker = settings::create_agent_picker(window, cx);
        let settings_toolbar = settings::toolbar::SettingsToolbar::new(
            [
                agent_picker.read(cx).trigger_focus().clone(),
                cx.focus_handle(),
                model_picker.read(cx).trigger_focus().clone(),
                thinking_picker.read(cx).trigger_focus().clone(),
                options_picker.read(cx).trigger_focus().clone(),
                cx.focus_handle(),
            ],
            window,
            cx,
        );
        Self {
            transcript: TranscriptState::new(scroller, presentation, activity_groups),
            composer_state: ComposerState {
                composer,
                completion: Default::default(),
                native_pending: false,
                queued_compact: None,
                attachments: attachments::Attachments::default(),
                draft_binding: draft_binding::DraftBinding::new(initial_draft_slot, initial_draft),
                drafts_ready,
                initial_prompt: None,
            },
            locale,
            session_id,
            resource,
            fallback_title: Default::default(),
            new_session_sink: None,
            new_agent_session_sink: None,
            agent_picker,
            agent_change_pending: false,
            completion_backend: None,
            model_picker,
            thinking_picker,
            options_picker,
            settings_sink: None,
            settings_connect_pending: false,
            settings_toolbar,
            pending_settings: None,
            settings_cancel_focus: cx.focus_handle(),
            permission_timeout_seen: None,
            permission_pending: Default::default(),
            permission_uncertain: Default::default(),
            rename_sink: None,
            file_open_sink: None,
            file_images: None,
            image_viewer: None,
            extension_input,
            extension_editor,
            extension_binding,
            focus_handle: cx.focus_handle(),
            selection_scope: octarium_component::selection::PaneSelection::new(window, cx),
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
            cold_reclaim: None,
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
        let options_search = self.text(MessageId::SessionSettingsOptionsSearch);
        self.options_picker.update(cx, |picker, cx| {
            picker.close(window, cx);
            picker.set_placeholder(options_search, window, cx);
        });
        let search = self.text(MessageId::SessionModelSearch);
        self.model_picker
            .update(cx, |picker, cx| picker.set_placeholder(search, window, cx));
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

    pub fn set_file_image_loader(&mut self, loader: Option<octarium_ui_text::image::ImageLoader>) {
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
}

#[cfg(test)]
mod tests;
