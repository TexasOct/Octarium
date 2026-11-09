//! Native Window close consumes original preparations, captures and finalizers.
use std::{
    sync::mpsc::{self, Receiver},
    time::{Duration, Instant},
};

use gpui_kit::{Context, Window};
use octarium_ui_framework::{CloseResolution, WindowCloseRequest, WindowHost};
use octarium_ui_sessions::{CloseDecisionStatus, CloseIntentKey};
use octarium_ui_terminal::runtime::TerminalRuntime;

use super::AppView;
use crate::client::{
    CloseFailure, CloseFailureReason, ClosePhase, NativeWindowResources, SessionCapture,
    WorkspaceCapture, WorkspaceLayoutCapture,
};

type DraftResult = Result<Vec<octarium_ui_files::client::DraftPersisted>, String>;
pub(super) struct Work {
    pub(super) deadline: Instant,
    writer_deadline: Option<Instant>,
    pub(super) keys: Vec<CloseIntentKey>,
    capture: Option<WorkspaceCapture>,
    pub(super) files: Option<octarium_ui_files::FilesCapture>,
    drafts: Option<Receiver<DraftResult>>,
    pub(super) receipts: Option<Vec<octarium_ui_files::client::DraftPersisted>>,
    pub(super) committed: bool,
    log_phase: &'static str,
    log_reason: &'static str,
    extra: Vec<ScopeCapture>,
    terminal_checkpoints: Vec<WorkspaceCapture>,
}
struct ScopeCapture {
    capture: Option<WorkspaceCapture>,
    files: Option<octarium_ui_files::FilesCapture>,
    drafts: Receiver<DraftResult>,
    receipts: Option<Vec<octarium_ui_files::client::DraftPersisted>>,
}
enum Phase {
    Decision(Option<bool>),
    Preparing(Box<Work>),
    Retiring {
        native: Receiver<Result<(), CloseFailure>>,
        native_result: Option<Result<(), CloseFailure>>,
    },
    Logging(crate::logging_shutdown::LoggingShutdown),
    Failed,
}
pub(super) struct Closing {
    context: octarium_logging::LogContext,
    started: Instant,
    business_logged: bool,
    failure_metadata: Option<(ClosePhase, CloseFailureReason)>,
    host: WindowHost,
    request: WindowCloseRequest,
    phase: Phase,
}
impl Closing {
    pub(super) fn awaits_choice(&self) -> bool {
        matches!(self.phase, Phase::Decision(None))
    }
}
impl<R: Send + 'static, T: TerminalRuntime> AppView<R, T> {
    pub(super) fn decide_native_close(&mut self, accept: bool) {
        if let Some(Closing {
            phase: Phase::Decision(choice),
            ..
        }) = &mut self.native_close
        {
            *choice = Some(accept);
        }
    }
}
impl<R: NativeWindowResources, T: TerminalRuntime> AppView<R, T>
where
    <R::Binding as crate::client::SelectedBinding<R>>::TerminalFactory:
        octarium_ui_terminal::runtime::TerminalFactory<Runtime = T>,
{
    pub fn enable_native(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self._subscriptions
            .push(cx.observe_window_appearance(window, |view, window, cx| {
                let p = view.settings.read(cx).preferences().clone();
                octarium_ui_theme::apply_theme(p.theme_preset, p.appearance, window, cx);
                view.refresh_files_syntax(window, cx);
            }));
        self.persist_dock_close = Some(Self::persist_dock_close);
        self.persist_session_scope = Some(Self::persist_session_scope);
        self.native_tick = Some(Self::poll_native);
        self.navigation_request = Some(Self::request_navigation);
    }
    fn persist_dock_close(&mut self, cx: &mut Context<Self>) {
        let Some(capture) = self.selected_capture(cx) else {
            return;
        };
        let Some(resources) = self
            .startup
            .as_mut()
            .and_then(|s| s.resources_mut())
            .and_then(|s| s.resources.as_mut())
        else {
            return;
        };
        if let Err(error) = resources.schedule_workspace_capture(capture) {
            self.settings
                .update(cx, |settings, cx| settings.save_failed(error, cx));
        }
    }
    fn persist_session_scope(&mut self, scope: &std::rc::Rc<()>, cx: &mut Context<Self>) -> bool {
        if self.closing || self.removal.is_some() || self.native_close.is_some() {
            return false;
        }
        let capture = if self
            .selected_scope
            .as_ref()
            .is_some_and(|current| std::rc::Rc::ptr_eq(current, scope))
        {
            self.selected.as_ref().map(|features| {
                Self::capture_features(features, self.shell.read(cx).panel_preferences(), cx)
            })
        } else {
            self.residents
                .values()
                .find(|resident| std::rc::Rc::ptr_eq(&resident.scope, scope))
                .map(|resident| Self::capture_features(&resident.features, resident.panels, cx))
        };
        let Some(capture) = capture else {
            return false;
        };
        let Some(resources) = self
            .startup
            .as_mut()
            .and_then(|s| s.resources_mut())
            .and_then(|s| s.resources.as_mut())
        else {
            return false;
        };
        match resources.schedule_workspace_capture(capture) {
            Ok(_) => true,
            Err(error) => {
                self.settings
                    .update(cx, |settings, cx| settings.save_failed(error, cx));
                false
            }
        }
    }
    pub fn apply_native_preferences(
        &mut self,
        change: octarium_ui_settings::PreferenceChange,
        _: &mut Window,
        _: &mut Context<Self>,
    ) {
        if !self.closing {
            self.native_preferences.push(change);
        }
    }
    fn log_close_failure_labels(
        &self,
        context: &octarium_logging::LogContext,
        started: Instant,
        phase: &'static str,
        reason: &'static str,
        committed: bool,
    ) {
        if let Some(logger) = &self.evidence.logger {
            logger.emit(
                if committed {
                    &crate::instrumentation::CLOSE_FAILED
                } else {
                    &crate::instrumentation::CLOSE_REFUSED
                },
                context,
                |f| {
                    f.boolean("committed", committed);
                    f.label("phase", phase);
                    f.label("reason", reason);
                    f.label("effect", if committed { "uncertain" } else { "none" });
                    f.unsigned(
                        "duration_ms",
                        started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                    );
                },
            );
        }
    }
    fn log_close_disposition(&mut self, reason: &'static str) {
        let context = self.evidence.operation();
        if let Some(logger) = &self.evidence.logger {
            logger.emit(&crate::instrumentation::CLOSE_DISPOSITION, &context, |f| {
                f.label("reason", reason);
                f.label("phase", "admission");
                f.label("effect", "none");
            });
        }
    }
    fn native_error(&mut self, error: String, cx: &mut Context<Self>) {
        self.shell.update(cx, |shell, cx| {
            shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
        });
    }
    fn poll_native(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.poll_removal(window, cx);
        let Some(owner) = self.startup.as_mut().and_then(|s| s.resources_mut()) else {
            return;
        };
        if let Some(resources) = owner.resources.as_mut() {
            for change in std::mem::take(&mut self.native_preferences) {
                use octarium_ui_settings::SettingsIntent;
                let p = change.preferences;
                let result = match change.intent {
                    SettingsIntent::Font(..) | SettingsIntent::ResetFonts => {
                        resources.schedule_fonts(p.fonts)
                    }
                    SettingsIntent::SyntaxTheme { dark, id } => {
                        resources.schedule_syntax_theme(if dark {
                            octarium_domain::settings::syntax::SyntaxThemePatch::Dark(id)
                        } else {
                            octarium_domain::settings::syntax::SyntaxThemePatch::Light(id)
                        })
                    }
                    _ => resources.schedule_preferences(crate::client::Preferences {
                        appearance: p.appearance,
                        theme_preset: p.theme_preset,
                        locale_override: p.locale_override,
                    }),
                };
                if let Err(error) = result {
                    self.settings
                        .update(cx, |settings, cx| settings.save_failed(error, cx));
                }
            }
            for event in resources.drain_client_events() {
                if let crate::client::ClientWriteEvent::Failed { error, .. } = event {
                    self.settings
                        .update(cx, |settings, cx| settings.save_failed(error, cx));
                }
            }
        }
        let preferences = self.settings.read(cx).preferences().clone();
        if self.native_presented.as_ref() != Some(&preferences) {
            octarium_ui_theme::apply_theme(
                preferences.theme_preset,
                preferences.appearance,
                window,
                cx,
            );
            octarium_ui_theme::fonts::apply(preferences.fonts.clone(), cx);
            let locale =
                crate::hosting::preference_locale(&preferences, self.system_locale.as_ref());
            self.apply_locale(locale, window, cx);
            self.native_presented = Some(preferences);
        }
        let Some(mut closing) = self.native_close.take() else {
            return;
        };
        let result = match &mut closing.phase {
            Phase::Decision(None) => Ok(false),
            Phase::Decision(Some(false)) => {
                self.evidence.emit(
                    &crate::instrumentation::CLOSE_CANCELLED,
                    &closing.context,
                    Some(closing.started.elapsed()),
                    false,
                );
                closing.host.resolve_close(
                    &closing.request,
                    CloseResolution::Cancelled,
                    window,
                    cx,
                );
                self.set_closing(false, cx);
                return;
            }
            Phase::Decision(Some(true)) => {
                match self.prepare_native_scopes_classified(None, window, cx) {
                    Ok(work) => {
                        closing.phase = Phase::Preparing(Box::new(work));
                        Ok(false)
                    }
                    Err(error) => {
                        closing.failure_metadata = Some((error.phase(), error.reason()));
                        Err((error.into_detail(), false))
                    }
                }
            }
            Phase::Preparing(work) => self.drive_native_close(work, window, cx),
            Phase::Retiring {
                native,
                native_result,
            } => {
                if native_result.is_none() {
                    *native_result = receive_classified(native);
                }
                match native_result.as_ref() {
                    Some(Ok(())) => Ok(true),
                    Some(Err(error)) => {
                        closing.failure_metadata = Some((error.phase(), error.reason()));
                        Err((error.clone().into_detail(), true))
                    }
                    None => Ok(false),
                }
            }
            Phase::Logging(shutdown) => {
                if let Some(status) = shutdown.poll() {
                    self.logging_shutdown_status = Some(status);
                    Ok(true)
                } else {
                    Ok(false)
                }
            }
            Phase::Failed => {
                self.native_close = Some(closing);
                return;
            }
        };
        match result {
            Ok(true) => {
                if !closing.business_logged {
                    closing.business_logged = true;
                    self.evidence.emit(
                        &crate::instrumentation::CLOSE_COMPLETED,
                        &closing.context,
                        Some(closing.started.elapsed()),
                        true,
                    );
                }
                if let Some(shutdown_logging) = self.shutdown_logging.take() {
                    closing.phase = Phase::Logging(
                        crate::logging_shutdown::LoggingShutdown::start(shutdown_logging),
                    );
                    self.native_close = Some(closing);
                    return;
                }
                closing
                    .host
                    .resolve_close(&closing.request, CloseResolution::Accepted, window, cx);
            }
            Ok(false) => {
                if let Phase::Preparing(work) = &mut closing.phase
                    && work.committed
                    && self.native_sessions_complete(&work.keys)
                {
                    let deadline = work.deadline;
                    let writer_deadline = work
                        .writer_deadline
                        .expect("final preferences scheduled before commit");
                    let result = (|| -> Result<_, String> {
                        if let Some(features) = &mut self.selected {
                            features.subagents.hide_presentations(cx);
                        }
                        // Agents can select another native session while Session
                        // close receipts are pending. Refresh only their leaves in
                        // the original captures immediately before PTY shutdown.
                        for original in &mut work.terminal_checkpoints {
                            let mut capture = original.clone();
                            if self.terminals.refresh_restore_capture(
                                &capture.layout.workspace,
                                &mut capture.layout.dock,
                                cx,
                            ) {
                                self.startup
                                    .as_mut()
                                    .and_then(|s| s.resources_mut())
                                    .and_then(|s| s.resources.as_mut())
                                    .ok_or("startup resources unavailable")?
                                    .schedule_workspace_capture(capture.clone())?;
                                *original = capture;
                            }
                        }
                        work.terminal_checkpoints.clear();
                        work.log_phase = "files";
                        work.release_files(window, cx)?;
                        work.log_phase = "publication";
                        work.log_reason = "unavailable";
                        let owner = self
                            .startup
                            .as_mut()
                            .and_then(|s| s.resources_mut())
                            .ok_or("startup owner disappeared")?;
                        let resources = owner
                            .resources
                            .take()
                            .ok_or("startup resources already retiring")?;
                        let mut guards = self.terminals.settlements(cx);
                        guards.extend(owner.terminals.iter().cloned());
                        for guard in &guards {
                            guard.request_close();
                        }
                        let executor = cx.background_executor().clone();
                        let worker_executor = executor.clone();
                        let (send, native) = mpsc::channel();
                        // The worker retains the original bundle AND all admitted guards,
                        // even if the root disappears or the logical request times out.
                        executor
                            .spawn(async move {
                                let mut timed_out = false;
                                while !guards.iter().all(|guard| guard.cleanup_finished()) {
                                    if !timed_out && Instant::now() >= deadline {
                                        let _ = send.send(Err(CloseFailure::new(
                                            ClosePhase::Terminals,
                                            CloseFailureReason::DeadlineExceeded,
                                            "terminal cleanup deadline exceeded".into(),
                                        )));
                                        timed_out = true;
                                    }
                                    worker_executor.timer(Duration::from_millis(2)).await;
                                }
                                // Physical completion precedes joining the original workers and
                                // consuming the original bundle, with the captured deadline intact.
                                let mut terminal_error = None;
                                for guard in &guards {
                                    let result = guard.shutdown_until(deadline);
                                    if terminal_error.is_none() {
                                        terminal_error = result.err();
                                    }
                                }
                                let retirement = resources.retire_window_classified(
                                    worker_executor.clone(),
                                    writer_deadline,
                                );
                                loop {
                                    if let Some(result) = receive_classified(&retirement) {
                                        let result = terminal_error.map_or(result, |detail| {
                                            Err(CloseFailure::new(
                                                ClosePhase::Terminals,
                                                CloseFailureReason::Unknown,
                                                detail,
                                            ))
                                        });
                                        let _ = send.send(result);
                                        break;
                                    }
                                    worker_executor.timer(Duration::from_millis(2)).await;
                                }
                            })
                            .detach();
                        Ok(native)
                    })();
                    match result {
                        Ok(native) => {
                            closing.phase = Phase::Retiring {
                                native,
                                native_result: None,
                            }
                        }
                        Err(error) => {
                            self.log_close_failure_labels(
                                &closing.context,
                                closing.started,
                                work.log_phase,
                                work.log_reason,
                                true,
                            );
                            self.native_error(error, cx);
                            closing.phase = Phase::Failed;
                            closing.host.resolve_close(
                                &closing.request,
                                CloseResolution::Refused,
                                window,
                                cx,
                            );
                        }
                    }
                }
                self.native_close = Some(closing);
            }
            Err((error, committed)) => {
                if let Some(logger) = &self.evidence.logger {
                    logger.emit(
                        if committed {
                            &crate::instrumentation::CLOSE_FAILED
                        } else {
                            &crate::instrumentation::CLOSE_REFUSED
                        },
                        &closing.context,
                        |f| {
                            f.boolean("committed", committed);
                            f.label(
                                "phase",
                                closing
                                    .failure_metadata
                                    .map(|metadata| metadata.0.label())
                                    .unwrap_or_else(|| match &closing.phase {
                                        Phase::Decision(_) => "decision",
                                        Phase::Preparing(work) => work.log_phase,
                                        _ => "retirement",
                                    }),
                            );
                            f.label(
                                "reason",
                                closing
                                    .failure_metadata
                                    .map(|metadata| metadata.1.label())
                                    .unwrap_or_else(|| match &closing.phase {
                                        Phase::Preparing(work) => work.log_reason,
                                        _ => "unknown",
                                    }),
                            );
                            f.label("effect", if committed { "uncertain" } else { "none" });
                            f.unsigned(
                                "duration_ms",
                                closing.started.elapsed().as_millis().min(u64::MAX as u128) as u64,
                            );
                        },
                    );
                }
                closing
                    .host
                    .resolve_close(&closing.request, CloseResolution::Refused, window, cx);
                if !committed {
                    for features in self
                        .selected
                        .iter()
                        .chain(self.residents.values().map(|r| &r.features))
                    {
                        let ids = features.sessions.read().open_ids();
                        for id in ids {
                            if features.background_closes.contains_key(&id) {
                                continue;
                            }
                            features.sessions.withdraw_native_preparation(&id, cx);
                        }
                    }
                    if let Some(resources) = self
                        .startup
                        .as_mut()
                        .and_then(|s| s.resources_mut())
                        .and_then(|s| s.resources.as_mut())
                    {
                        resources.cancel_close_admission();
                    }
                    self.set_closing(false, cx);
                } else {
                    closing.phase = Phase::Failed;
                    self.native_close = Some(closing);
                }
                self.native_error(error, cx);
            }
        }
    }
    pub fn request_native_close(
        &mut self,
        host: WindowHost,
        request: WindowCloseRequest,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.native_close.is_some()
            || self.closing
            || self.switching
            || self
                .startup
                .as_ref()
                .and_then(|s| s.resources())
                .and_then(|s| s.resources.as_ref())
                .is_none()
        {
            self.log_close_disposition("startup_pending");
            host.resolve_close(&request, CloseResolution::Refused, window, cx);
            self.native_error("Startup or another resource transition is still pending; retry close after it settles".into(), cx);
            return;
        }
        if self
            .selected
            .as_ref()
            .is_some_and(|f| !f.session_closes.is_empty())
            || self
                .residents
                .values()
                .any(|r| !r.features.session_closes.is_empty())
            || !self.terminal_closes.is_empty()
        {
            self.log_close_disposition("busy");
            host.resolve_close(&request, CloseResolution::Refused, window, cx);
            return;
        }
        let active = self
            .selected
            .iter()
            .chain(self.residents.values().map(|r| &r.features))
            .any(|f| {
                let read = f.sessions.read();
                read.open_ids().iter().any(|id| {
                    !f.background_closes.contains_key(id)
                        && read
                            .observe_resource(id, cx, |r| r.has_active_work())
                            .unwrap_or(false)
                })
            });
        self.set_closing(true, cx);
        let context = self.evidence.operation();
        if let Some(logger) = &self.evidence.logger {
            let features = self
                .selected
                .iter()
                .chain(self.residents.values().map(|r| &r.features));
            let (sessions, files) = features.fold((0usize, 0usize), |(sessions, files), f| {
                (
                    sessions + f.sessions.read().open_ids().len(),
                    files + f.files.opened(cx).len(),
                )
            });
            logger.emit(&crate::instrumentation::CLOSE_REQUESTED, &context, |f| {
                f.label("origin", "native");
                f.label("phase", "admission");
                f.unsigned("session_count", sessions as u64);
                f.unsigned("file_count", files as u64);
                f.unsigned(
                    "terminal_count",
                    self.terminals.settlements(cx).len() as u64,
                );
            });
        }
        self.native_close = Some(Closing {
            context,
            started: Instant::now(),
            business_logged: false,
            failure_metadata: None,
            host,
            request,
            phase: Phase::Decision(if active { None } else { Some(true) }),
        });
        self.native_tick = Some(Self::poll_native);
    }
    pub(super) fn prepare_native_scopes(
        &mut self,
        targets: Option<&[octarium_domain::workspace::WorkspaceDefinition]>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Work, String> {
        self.prepare_native_scopes_classified(targets, window, cx)
            .map_err(CloseFailure::into_detail)
    }
    fn prepare_native_scopes_classified(
        &mut self,
        targets: Option<&[octarium_domain::workspace::WorkspaceDefinition]>,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<Work, CloseFailure> {
        let mut phase = ClosePhase::Preparation;
        let mut safe_reason = CloseFailureReason::Unknown;
        let result = (|| -> Result<Work, String> {
            let deadline = Instant::now() + crate::persistence::CLOSE_FLUSH_TIMEOUT;
            let mut work = Work {
                deadline,
                writer_deadline: None,
                keys: Vec::new(),
                capture: None,
                files: None,
                drafts: None,
                receipts: None,
                committed: false,
                log_phase: "preparation",
                log_reason: "unknown",
                extra: Vec::new(),
                terminal_checkpoints: Vec::new(),
            };
            if let Some(features) = &self.selected
                && targets.is_none_or(|targets| {
                    features
                        .sessions
                        .read()
                        .typed_client_scope()
                        .is_some_and(|(key, _)| targets.iter().any(|w| w.id == key.workspace))
                })
            {
                let read = features.sessions.read();
                let sessions = read
                    .open_ids()
                    .iter()
                    .filter_map(|id| {
                        read.observe_resource(id, cx, |resource| SessionCapture {
                            id: id.clone(),
                            summary: resource.summary().clone(),
                            prompt: resource.drafts().prompt.clone(),
                            displayed: resource.settings().and_then(|s| s.displayed()).cloned(),
                        })
                    })
                    .collect();
                let workspace = read
                    .typed_client_scope()
                    .ok_or_else(|| {
                        safe_reason = CloseFailureReason::Unavailable;
                        "selected session scope unavailable"
                    })?
                    .0
                    .workspace
                    .clone();
                drop(read);
                let panels = self.shell.read(cx).panel_preferences();
                work.capture = Some(WorkspaceCapture {
                    layout: WorkspaceLayoutCapture {
                        workspace,
                        dock: features.dock.capture(cx),
                        expanded_paths: features.files.expanded_paths(cx),
                        session_width: panels.session_width,
                        session_visible: panels.session_visible,
                        files_width: panels.workspace_width,
                        files_visible: panels.workspace_visible,
                    },
                    sessions,
                });
                phase = ClosePhase::Files;
                let (capture, job) = features.files.capture(cx)?;
                let (send, receive) = mpsc::channel();
                cx.background_executor()
                    .spawn(async move {
                        let _ = send.send(job.run());
                    })
                    .detach();
                work.files = Some(capture);
                work.drafts = Some(receive);
                phase = ClosePhase::Sessions;
                let ids = features.sessions.read().open_ids();
                for id in ids {
                    // Original background cleanup belongs to final resource
                    // retirement, not this fresh native preparation barrier.
                    if features.background_closes.contains_key(&id) {
                        continue;
                    }
                    if features
                        .sessions
                        .prepare_native_close(&id, Instant::now(), deadline, cx)
                        .is_none()
                    {
                        safe_reason = CloseFailureReason::Rejected;
                        return Err("session preparation was refused".into());
                    }
                    work.keys
                        .push(features.sessions.read().backend_close_key(&id).ok_or_else(
                            || {
                                safe_reason = CloseFailureReason::Unavailable;
                                "session preparation identity unavailable"
                            },
                        )?);
                }
            }
            for (id, resident) in &self.residents {
                if targets.is_some_and(|targets| !targets.iter().any(|w| &w.id == id)) {
                    continue;
                }
                let features = &resident.features;
                let capture = Self::capture_features(features, resident.panels, cx);
                phase = ClosePhase::Files;
                let (files, job) = features.files.capture(cx)?;
                let (send, drafts) = mpsc::channel();
                cx.background_executor()
                    .spawn(async move {
                        let _ = send.send(job.run());
                    })
                    .detach();
                work.extra.push(ScopeCapture {
                    capture: Some(capture),
                    files: Some(files),
                    drafts,
                    receipts: None,
                });
                // Drop the controller observation before preparing any session.
                // A for-loop temporary otherwise holds the Ref through its body.
                phase = ClosePhase::Sessions;
                let ids = features.sessions.read().open_ids();
                for id in ids {
                    if features.background_closes.contains_key(&id) {
                        continue;
                    }
                    if features
                        .sessions
                        .prepare_native_close(&id, Instant::now(), deadline, cx)
                        .is_none()
                    {
                        safe_reason = CloseFailureReason::Rejected;
                        return Err("resident session preparation was refused".into());
                    }
                    work.keys
                        .push(features.sessions.read().backend_close_key(&id).ok_or_else(
                            || {
                                safe_reason = CloseFailureReason::Unavailable;
                                "resident session preparation identity unavailable"
                            },
                        )?);
                }
            }
            phase = ClosePhase::Admission;
            let resources = self
                .startup
                .as_mut()
                .and_then(|s| s.resources_mut())
                .and_then(|s| s.resources.as_mut())
                .ok_or_else(|| {
                    safe_reason = CloseFailureReason::Unavailable;
                    "startup resources unavailable"
                })?;
            if let Err(error) = resources.hold_close_admission_classified(deadline) {
                phase = error.phase();
                safe_reason = error.reason();
                return Err(error.into_detail());
            }
            Ok(work)
        })();
        result.map_err(|detail| CloseFailure::new(phase, safe_reason, detail))
    }
    pub(super) fn drive_native_close(
        &mut self,
        work: &mut Work,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<bool, (String, bool)> {
        work.log_phase = "drafts";
        if work.receipts.is_none() {
            if let Some(receive) = &work.drafts {
                match receive.try_recv() {
                    Ok(Ok(receipts)) => work.receipts = Some(receipts),
                    Ok(Err(error)) => return Err((error, work.committed)),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        work.log_reason = "disconnected";
                        return Err(("draft capture disconnected".into(), work.committed));
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            } else {
                work.receipts = Some(Vec::new());
            }
        }
        for scope in &mut work.extra {
            if scope.receipts.is_none() {
                match scope.drafts.try_recv() {
                    Ok(Ok(receipts)) => scope.receipts = Some(receipts),
                    Ok(Err(error)) => return Err((error, work.committed)),
                    Err(mpsc::TryRecvError::Disconnected) => {
                        work.log_reason = "disconnected";
                        return Err(("resident draft capture disconnected".into(), work.committed));
                    }
                    Err(mpsc::TryRecvError::Empty) => {}
                }
            }
        }
        if Instant::now() >= work.deadline {
            work.log_reason = "deadline_exceeded";
            return Err((
                "native close preparation deadline exceeded".into(),
                work.committed,
            ));
        }
        work.log_phase = "sessions";
        let mut prepared = Vec::new();
        for features in self
            .selected
            .iter()
            .chain(self.residents.values().map(|r| &r.features))
        {
            let _ = features.sessions.try_drain(cx);
            let read = features.sessions.read();
            for key in &work.keys {
                match read.backend_close_status(key) {
                    Some(CloseDecisionStatus::Prepared { token, lease }) => {
                        prepared.push((key.clone(), token, lease))
                    }
                    Some(
                        CloseDecisionStatus::Refused(error) | CloseDecisionStatus::Unknown(error),
                    ) => {
                        work.log_reason = CloseFailureReason::from_backend_code(error.code).label();
                        return Err((error.to_string(), work.committed));
                    }
                    _ => {}
                }
            }
        }
        if !work.committed
            && prepared.len() == work.keys.len()
            && work.receipts.is_some()
            && work.extra.iter().all(|scope| scope.receipts.is_some())
        {
            work.log_phase = "files";
            for scope in &work.extra {
                if let Some(files) = &scope.files {
                    files.preflight(cx).map_err(|error| (error, false))?;
                }
            }
            work.log_phase = "persistence";
            // Mandatory even with no selected workspace: degraded startup may
            // have no activated writer. Reject that before consuming captures.
            let preferences = self.settings.read(cx).preferences().clone();
            let writer_deadline = Instant::now() + crate::persistence::CLOSE_FLUSH_TIMEOUT;
            self.startup
                .as_mut()
                .and_then(|s| s.resources_mut())
                .and_then(|s| s.resources.as_mut())
                .ok_or_else(|| ("startup resources unavailable".into(), false))?
                .schedule_preferences(crate::client::Preferences {
                    appearance: preferences.appearance,
                    theme_preset: preferences.theme_preset,
                    locale_override: preferences.locale_override,
                })
                .map_err(|error| (error, false))?;
            work.writer_deadline = Some(writer_deadline);
            for scope in &mut work.extra {
                if let Some(mut capture) = scope.capture.take() {
                    self.terminals.refresh_restore_capture(
                        &capture.layout.workspace,
                        &mut capture.layout.dock,
                        cx,
                    );
                    work.terminal_checkpoints.push(capture.clone());
                    self.startup
                        .as_mut()
                        .and_then(|s| s.resources_mut())
                        .and_then(|s| s.resources.as_mut())
                        .ok_or(("startup resources unavailable".into(), false))?
                        .schedule_workspace_capture(capture)
                        .map_err(|e| (e, false))?;
                }
            }
            work.log_phase = "files";
            if let Some(files) = &work.files {
                files.preflight(cx).map_err(|error| (error, false))?;
            }
            work.log_phase = "persistence";
            if let Some(mut capture) = work.capture.take() {
                self.terminals.refresh_restore_capture(
                    &capture.layout.workspace,
                    &mut capture.layout.dock,
                    cx,
                );
                work.terminal_checkpoints.push(capture.clone());
                self.startup
                    .as_mut()
                    .and_then(|s| s.resources_mut())
                    .and_then(|s| s.resources.as_mut())
                    .ok_or(("startup resources unavailable".into(), false))?
                    .schedule_workspace_capture(capture)
                    .map_err(|e| (e, false))?;
            }
            work.committed = true;
            work.log_phase = "sessions";
            for (key, token, lease) in prepared {
                if let Some(features) = self
                    .selected
                    .iter()
                    .chain(self.residents.values().map(|r| &r.features))
                    .find(|f| f.sessions.read().backend_close_status(&key).is_some())
                {
                    features
                        .sessions
                        .commit_prepared_close(&key, &token, &lease, Instant::now(), cx)
                        .map_err(|e| {
                            work.log_reason = match &e {
                                octarium_ui_sessions::CommandFeedback::Busy => "busy",
                                octarium_ui_sessions::CommandFeedback::Disconnected => {
                                    "disconnected"
                                }
                                octarium_ui_sessions::CommandFeedback::NotOpen => "unavailable",
                                _ => "unknown",
                            };
                            (format!("session commit refused: {e:?}"), true)
                        })?;
                }
            }
        }
        Ok(false)
    }
    pub(super) fn native_sessions_complete(&self, keys: &[CloseIntentKey]) -> bool {
        keys.iter().all(|key| {
            self.selected
                .iter()
                .chain(self.residents.values().map(|r| &r.features))
                .any(|f| f.sessions.read().backend_close_completed(key))
        })
    }
}
fn receive_classified(
    receiver: &Receiver<Result<(), CloseFailure>>,
) -> Option<Result<(), CloseFailure>> {
    match receiver.try_recv() {
        Ok(result) => Some(result),
        Err(mpsc::TryRecvError::Empty) => None,
        Err(mpsc::TryRecvError::Disconnected) => Some(Err(CloseFailure::new(
            ClosePhase::Retirement,
            CloseFailureReason::Disconnected,
            "native cleanup disconnected".into(),
        ))),
    }
}

impl Work {
    pub(super) fn release_files(
        &mut self,
        window: &mut Window,
        cx: &mut gpui_kit::App,
    ) -> Result<(), String> {
        if let (Some(files), Some(receipts)) = (self.files.take(), self.receipts.take()) {
            files.release(receipts, window, cx)?;
        }
        for scope in &mut self.extra {
            if let (Some(files), Some(receipts)) = (scope.files.take(), scope.receipts.take()) {
                files.release(receipts, window, cx)?;
            }
        }
        Ok(())
    }
}
