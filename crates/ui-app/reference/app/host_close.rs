//! Original owner outcomes resolve original framework requests only.
use std::time::Instant;

use gpui_kit::{Context, Window};
use octarium_ui_framework::CloseResolution;
use octarium_ui_sessions::{CloseDecisionStatus, CloseIntentKey};
use octarium_ui_terminal::runtime::TerminalRuntime;

use crate::{app::AppView, hosting::SessionClose};

impl<R: Send + 'static, T: TerminalRuntime> AppView<R, T> {
    pub(crate) fn poll_hosting(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.poll_hosting_closes(window, cx);
        // Coalesce accepted removals, including file closes before an early return.
        // Native teardown must keep its original restart capture.
        if std::mem::take(&mut self.dock_close_removed)
            && !self.closing
            && let Some(persist) = self.persist_dock_close
        {
            persist(self, cx);
        }
    }

    fn poll_hosting_closes(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // A dismissed tab may still own preparation/stop receipts. Workspace
        // selection must not pause those original best-effort cleanup requests.
        for features in self
            .selected
            .iter_mut()
            .chain(self.residents.values_mut().map(|r| &mut r.features))
        {
            let _ = features.sessions.try_drain(cx);
            if let Ok(read) = features.sessions.try_read() {
                features
                    .background_closes
                    .retain(|id, key| read.backend_close_key(id).as_ref() == Some(key));
            }
        }
        if self.switching {
            return;
        }
        if let Some(restore) = self.restore_selected_terminals {
            restore(self, window, cx);
        }
        self.drain_eligible(window, cx);
        self.refresh_files_syntax(window, cx);
        self.poll_file_hosting(window, cx);
        let Some(features) = self.selected.as_mut() else {
            return;
        };
        features.set_locale(
            crate::hosting::preference_locale(
                self.settings.read(cx).preferences(),
                self.system_locale.as_ref(),
            ),
            window,
            cx,
        );
        for (_, reason) in std::mem::take(&mut features.restore_report.admission_errors) {
            self.shell.update(cx, |shell, cx| {
                shell.show_notice(octarium_ui_shell::NoticeKind::Error, reason, cx)
            });
        }
        if !self.closing {
            match features.poll_subagents(window, cx) {
                Ok(true) => cx.notify(),
                Ok(false) => {}
                Err(error) => self.shell.update(cx, |shell, cx| {
                    shell.show_notice(octarium_ui_shell::NoticeKind::Error, error, cx)
                }),
            }
        }
        // Borrow conflicts preserve the original queued request and suppress
        // duplicate owner work until the next bounded reconciliation pass.
        if features.sessions.try_drain(cx).is_err() {
            return;
        }
        let requests = std::mem::take(&mut *features.close_requests.lock().expect("close queue"));
        if !requests.is_empty() {
            cx.notify();
        }
        for request in requests {
            if !features.dock.is_close_current(&request, cx) {
                continue;
            }
            if self.closing {
                features
                    .dock
                    .resolve_close(&request, CloseResolution::Refused, window, cx);
                continue;
            }
            if request.is_unavailable() {
                self.dock_close_removed |=
                    features
                        .dock
                        .resolve_close(&request, CloseResolution::Accepted, window, cx);
                continue;
            }
            let Some(key) = request.key().cloned() else {
                continue;
            };
            let Some(registration) = features.registrations.get(&key).cloned() else {
                features
                    .dock
                    .resolve_close(&request, CloseResolution::Refused, window, cx);
                continue;
            };
            match key.kind().as_str() {
                "file" => features.request_file_close(request, registration, window, cx),
                octarium_ui_files::git::host::COMMIT_KIND => {
                    if features.dock.is_mounted(&registration, cx)
                        && features.dock.resolve_close(
                            &request,
                            CloseResolution::Accepted,
                            window,
                            cx,
                        )
                    {
                        self.dock_close_removed = true;
                        if let Some(page) = features.commit_pages.remove(&key) {
                            page.retire(cx);
                        }
                        features.registrations.remove(&key);
                        features.dock.retire_detached(&registration, cx);
                    }
                }
                "session" => {
                    let id = octarium_domain::SessionId::new(key.id());
                    let result = features.sessions.request_close(&id, Instant::now(), cx);
                    let intent = features.sessions.read().backend_close_key(&id);
                    if let (Some(result), Some(intent)) = (result, intent) {
                        features.session_closes.push(SessionClose {
                            request,
                            intent,
                            registration,
                            decision: result == octarium_ui_sessions::CloseRequest::AwaitDecision,
                            dismiss: result != octarium_ui_sessions::CloseRequest::AwaitDecision,
                            completed: false,
                        });
                    } else {
                        features
                            .dock
                            .resolve_close(&request, CloseResolution::Refused, window, cx);
                    }
                }
                "terminal" => {
                    let Some(workspace) = self.terminal_active.clone() else {
                        features
                            .dock
                            .resolve_close(&request, CloseResolution::Refused, window, cx);
                        continue;
                    };
                    let Ok(id) = octarium_domain::workspace::WorkspaceTerminalId::parse(key.id())
                    else {
                        continue;
                    };
                    if let Some(panel) = self.terminals.get(&workspace, &id) {
                        let settlement = panel.read(cx).settlement();
                        self.terminals.close(&workspace, &id, cx);
                        self.terminal_closes
                            .push(crate::app::terminals::TerminalClose {
                                request: Some(request),
                                registration,
                                settlement,
                            });
                    } else {
                        features
                            .dock
                            .resolve_close(&request, CloseResolution::Refused, window, cx);
                    }
                }
                "subagents_browser" | "subagents" | "agent" => {
                    // View-only: the exact retained registration is removed by
                    // the original request. Session and accepted steering owners survive.
                    if features.dock.is_mounted(&registration, cx) {
                        self.dock_close_removed |= features.dock.resolve_close(
                            &request,
                            CloseResolution::Accepted,
                            window,
                            cx,
                        );
                    }
                }
                _ => {
                    features
                        .dock
                        .resolve_close(&request, CloseResolution::Refused, window, cx);
                }
            }
        }
        let mut pending = Vec::new();
        for mut close in std::mem::take(&mut features.session_closes) {
            if close.decision
                && !features.dock.is_close_current(&close.request, cx)
                && features.sessions.cancel_close_intent(&close.intent, cx)
            {
                close.decision = false;
            }
            let read = features.sessions.read();
            close.completed |= read.backend_close_completed(&close.intent);
            let completed = close.completed;
            let dismiss = close.dismiss || completed;
            let status = read.backend_close_status(&close.intent);
            drop(read);
            let resolution = if dismiss {
                Some(CloseResolution::Accepted)
            } else {
                match status {
                    // Disappearance without an accepted completion is cancellation
                    // or a retired incarnation, never authority to remove a page.
                    None => Some(CloseResolution::Cancelled),
                    Some(CloseDecisionStatus::Refused(_)) => {
                        features.sessions.cancel_close_intent(&close.intent, cx);
                        Some(CloseResolution::Refused)
                    }
                    _ => None,
                }
            };
            if let Some(resolution) = resolution {
                let resolved = features
                    .dock
                    .resolve_close(&close.request, resolution, window, cx);
                self.dock_close_removed |= resolved && resolution == CloseResolution::Accepted;
                if dismiss {
                    // Layout replacement can prune the original request and
                    // later remount this exact registration. Local approval
                    // authorizes retiring only that view; the Session owner
                    // retains the original asynchronous cleanup receipts.
                    if !resolved
                        && features.dock.is_mounted(&close.registration, cx)
                        && let Some(current) = features.dock.request_close(&close.registration, cx)
                    {
                        self.dock_close_removed |= features.dock.resolve_close(
                            &current,
                            CloseResolution::Accepted,
                            window,
                            cx,
                        );
                    }
                    features.dock.retire_detached(&close.registration, cx);
                    if features.dock.is_retained(&close.registration)
                        || features.dock.is_mounted(&close.registration, cx)
                    {
                        // Another exact close request may still fence removal.
                        // Retain the approved owner's correlation and retry;
                        // never turn a failed removal into forgotten cleanup.
                        pending.push(close);
                        continue;
                    }
                    if features
                        .registrations
                        .get(close.registration.key())
                        .is_some_and(|current| current.same_instance(&close.registration))
                    {
                        features.registrations.remove(close.registration.key());
                    }
                    if close.dismiss && !completed {
                        features.background_closes.insert(
                            octarium_domain::SessionId::new(close.registration.key().id()),
                            close.intent.clone(),
                        );
                    }
                }
                cx.notify();
            } else {
                pending.push(close);
            }
        }
        features.session_closes = pending;
        // A Terminal removed by a layout replacement still owes physical cleanup.
        let detached = features
            .registrations
            .values()
            .filter(|registration| {
                registration.key().kind().as_str() == "terminal"
                    && !features.dock.is_mounted(registration, cx)
                    && !self
                        .terminal_closes
                        .iter()
                        .any(|close| close.registration.same_instance(registration))
            })
            .cloned()
            .collect::<Vec<_>>();
        if let Some(workspace) = &self.terminal_active {
            for registration in detached {
                let Ok(id) =
                    octarium_domain::workspace::WorkspaceTerminalId::parse(registration.key().id())
                else {
                    continue;
                };
                if let Some(panel) = self.terminals.get(workspace, &id) {
                    let settlement = panel.read(cx).settlement();
                    self.terminals.close(workspace, &id, cx);
                    self.terminal_closes
                        .push(crate::app::terminals::TerminalClose {
                            request: None,
                            registration,
                            settlement,
                        });
                }
            }
        }
        self.terminal_closes.retain(|close| {
            if !close.settlement.cleanup_finished() {
                return true;
            }
            if let Some(request) = &close.request {
                self.dock_close_removed |=
                    features
                        .dock
                        .resolve_close(request, CloseResolution::Accepted, window, cx);
            }
            // A layout restore may remount the exact settling registration.
            // Its original owner has finished; remove only that exact instance.
            if features.dock.is_mounted(&close.registration, cx)
                && let Some(request) = features.dock.request_close(&close.registration, cx)
            {
                self.dock_close_removed |=
                    features
                        .dock
                        .resolve_close(&request, CloseResolution::Accepted, window, cx);
            }
            features.dock.retire_detached(&close.registration, cx);
            if features
                .registrations
                .get(close.registration.key())
                .is_some_and(|current| current.same_instance(&close.registration))
            {
                features.registrations.remove(close.registration.key());
            }
            cx.notify();
            false
        });
        // The launcher mirrors the retained projection, so it refreshes on the
        // same pass that consumes the owner's queue and keeps the panel honest.
        self.sync_subagents_launcher(cx);
        self.sync_subagents_drawer(cx);
    }

    fn sync_subagents_launcher(&mut self, cx: &mut Context<Self>) {
        let chrome = self.navigator.as_ref().map(|navigator| {
            let navigator = navigator.read(cx);
            navigator
                .active_workspace()
                .and_then(|id| {
                    navigator.projects().iter().find_map(|project| {
                        project
                            .workspaces
                            .iter()
                            .find(|workspace| &workspace.id == id)
                            .map(|workspace| {
                                (Some(project.display_name.clone()), workspace.name.clone())
                            })
                    })
                })
                .unwrap_or_else(|| (None, "Octarium".to_owned()))
        });
        let launcher = self
            .selected
            .as_ref()
            .and_then(|features| features.subagents_launcher(cx));
        let git_context = self
            .selected
            .as_ref()
            .and_then(|features| features.files.git_context(cx));
        let git_drawer = self
            .selected
            .as_ref()
            .and_then(|features| features.files.git_mount(cx));
        self.shell.update(cx, |shell, cx| {
            // The window navigator is hydrated from the registry on selection
            // and rename. Retained feature-local navigators can be stale.
            if let Some((project, title)) = chrome {
                shell.set_chrome_project(project.map(Into::into), cx);
                shell.set_chrome_title(title.into(), cx);
            }
            shell.set_subagents_launcher(launcher, cx);
            shell.set_git_context(git_context, cx);
            shell.set_git_drawer(git_drawer, cx);
        });
    }

    /// The right drawer shows the retained sidebar browser whenever the owner
    /// placed one there; the shell keeps the pane cards around it.
    fn sync_subagents_drawer(&mut self, cx: &mut Context<Self>) {
        let drawer = self
            .selected
            .as_ref()
            .and_then(|features| features.subagents_drawer());
        self.shell
            .update(cx, |shell, cx| shell.set_subagents_drawer(drawer, cx));
    }

    pub(crate) fn decide_session_close(
        &mut self,
        intent: &CloseIntentKey,
        accept: bool,
        cx: &mut Context<Self>,
    ) {
        let Some(features) = &mut self.selected else {
            return;
        };
        let Some(close) = features
            .session_closes
            .iter_mut()
            .find(|close| &close.intent == intent && close.decision)
        else {
            return;
        };
        if accept && !features.dock.is_close_current(&close.request, cx) {
            return;
        }
        if accept {
            // The captured user decision closes the presentation even if
            // best-effort backend cleanup is refused or later times out.
            let _ = features
                .sessions
                .commit_close_intent(&close.intent, Instant::now(), cx);
            close.decision = false;
            close.dismiss = true;
        } else if features.sessions.cancel_close_intent(&close.intent, cx) {
            close.decision = false;
        }
        cx.notify();
    }
}
