//! Dock presentation for one retained workspace file editor.

use gpui_kit::base::input::{EditorState, RopeExt as _};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::IconName;
use gpui_kit::component::button::Button;
use gpui_kit::component::dock::{BasePanel, Panel, PanelEvent, PanelState};
use gpui_kit::component::input::Editor;
use gpui_kit::component::{Disableable as _, Sizable as _, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, Context, Entity, EventEmitter, FocusHandle, Focusable, Font,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Role, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, TestSupportExt as _, TextRun,
    WeakEntity, Window, canvas, div, fill, point, px, size,
};

use super::copy::{FilesCopy, FilesText, english_copy};
use super::editor::{
    CloseRequest, FileEditorController, FileEditorResource, FileEditorStatus, SaveActiveFile,
};
use crate::domain::workspace::{FILE_PANEL_NAME, WorkspaceFileId, WorkspacePanelPayload};
use crate::files::{CloseDecision, FileResourceState};
use crate::theme::{self, MaterialTokens};
use crate::ui::components::controls::icon_action;
use crate::ui::components::selector::{Choice, Selector, select};
use crate::ui::workspace::snapshot::encode_panel_state;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
enum DecisionStrip {
    Close,
    Conflict,
    Deleted,
    WaitingForWrite,
}

/// A dock adapter, not the owner of the open buffer or its background work.
pub(crate) struct FilePanel {
    copy: FilesCopy,
    file_id: WorkspaceFileId,
    resource: Entity<FileEditorResource>,
    controller: WeakEntity<FileEditorController>,
    focus_handle: FocusHandle,
    decision_focus_handle: FocusHandle,
    active: bool,
    close_prompt: bool,
    waiting_write: bool,
    observed_strip: Option<DecisionStrip>,
    language_selector: Selector<Option<String>>,
    _resource_observer: Subscription,
}

impl FilePanel {
    /// `resource` must be the controller's canonical resource for `file_id`.
    pub(crate) fn new(
        file_id: WorkspaceFileId,
        resource: Entity<FileEditorResource>,
        controller: WeakEntity<FileEditorController>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        assert_eq!(resource.read(cx).file_id(), &file_id);
        if let Some(controller) = controller.upgrade() {
            assert_eq!(
                controller
                    .read(cx)
                    .resource(&file_id)
                    .map(Entity::entity_id),
                Some(resource.entity_id()),
                "file panel must use the controller's canonical resource"
            );
        }
        let observer = cx.observe_in(&resource, window, |panel, resource, window, cx| {
            let strip = panel.decision_strip(&resource.read(cx).status());
            if panel.active && strip.is_some() && strip != panel.observed_strip {
                panel.decision_focus_handle.focus(window, cx);
            }
            panel.observed_strip = strip;
            cx.notify();
        });
        Self {
            copy: english_copy(),
            file_id,
            resource,
            controller,
            focus_handle: cx.focus_handle(),
            decision_focus_handle: cx.focus_handle(),
            active: false,
            close_prompt: false,
            waiting_write: false,
            observed_strip: None,
            language_selector: Selector::default(),
            _resource_observer: observer,
        }
    }

    pub(super) fn matches_resource(&self, resource: &Entity<FileEditorResource>) -> bool {
        self.resource.entity_id() == resource.entity_id()
    }

    pub(crate) fn set_copy(&mut self, copy: FilesCopy, cx: &mut Context<Self>) {
        self.copy = copy;
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn locale_editor_probe(
        &self,
        cx: &App,
    ) -> (gpui_kit::EntityId, std::ops::Range<usize>, usize) {
        let editor = self.resource.read(cx).editor().expect("loaded editor");
        (
            editor.entity_id(),
            editor.read(cx).selected_range(),
            editor.read(cx).cursor(),
        )
    }

    pub(super) fn with_copy(mut self, copy: FilesCopy) -> Self {
        self.copy = copy;
        self
    }

    pub(super) fn deactivate_for_replacement(&mut self, cx: &mut Context<Self>) {
        self.active = false;
        self.resource.update(cx, |resource, cx| {
            resource.set_visible(false, cx);
            resource.set_active(false, cx);
        });
        cx.notify();
    }

    pub(super) fn cancel_batch_ui(&mut self, cx: &mut Context<Self>) {
        self.close_prompt = false;
        self.waiting_write = false;
        self.observed_strip = None;
        cx.notify();
    }

    pub(super) fn request_close(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CloseRequest {
        let Some(controller) = self.controller.upgrade() else {
            return CloseRequest::Ready;
        };
        let result = controller.update(cx, |controller, cx| {
            controller.request_close(&self.file_id, window, cx)
        });
        self.close_prompt = matches!(
            result,
            CloseRequest::DecisionRequired
                | CloseRequest::ConflictDecisionRequired
                | CloseRequest::RecreateConfirmationRequired
                | CloseRequest::Deferred
        );
        self.waiting_write = false;
        if self.close_prompt {
            self.decision_focus_handle.focus(window, cx);
        }
        cx.notify();
        result
    }

    pub(crate) fn focus_panel(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.focus_for_close(window, cx);
    }

    pub(super) fn focus_for_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self
            .decision_strip(&self.resource.read(cx).status())
            .is_some()
        {
            self.decision_focus_handle.focus(window, cx);
        } else if self.resource.read(cx).editor().is_some() {
            self.resource
                .update(cx, |resource, cx| resource.focus(window, cx));
        } else {
            self.focus_handle.focus(window, cx);
        }
    }

    pub(super) fn activate_pending_close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.active = true;
        if let Some(controller) = self.controller.upgrade() {
            controller.update(cx, |controller, cx| {
                controller.set_active_file(Some(self.file_id.clone()), cx);
                controller.set_file_visible(&self.file_id, true, cx);
            });
        }
        self.focus_for_close(window, cx);
        cx.notify();
    }

    pub(super) fn resolve_close(
        &mut self,
        decision: CloseDecision,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> CloseRequest {
        let Some(controller) = self.controller.upgrade() else {
            return CloseRequest::Ready;
        };
        let result = controller.update(cx, |controller, cx| {
            controller.resolve_close(&self.file_id, decision, window, cx)
        });
        self.close_prompt = matches!(
            result,
            CloseRequest::DecisionRequired
                | CloseRequest::ConflictDecisionRequired
                | CloseRequest::RecreateConfirmationRequired
                | CloseRequest::Deferred
        );
        self.waiting_write = matches!(result, CloseRequest::Deferred);
        if self.close_prompt {
            self.decision_focus_handle.focus(window, cx);
        } else if result == CloseRequest::Cancelled && self.active {
            if self.resource.read(cx).editor().is_some() {
                self.resource
                    .update(cx, |resource, cx| resource.focus(window, cx));
            } else {
                self.focus_handle.focus(window, cx);
            }
        }
        cx.notify();
        result
    }

    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.update(cx, |controller, cx| {
                controller.save_file(&self.file_id, window, cx)
            });
        }
    }

    fn reload(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.update(cx, |controller, cx| {
                let _ = controller.reload_file(&self.file_id, window, cx);
            });
        }
    }

    fn overwrite(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.update(cx, |controller, cx| {
                let _ = controller.overwrite_file(&self.file_id, window, cx);
            });
        }
    }

    fn cancel_conflict(&mut self, cx: &mut Context<Self>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.update(cx, |controller, cx| {
                let _ = controller.cancel_conflict(&self.file_id, cx);
            });
        }
        self.close_prompt = false;
        self.waiting_write = false;
        cx.notify();
    }

    fn recreate(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.update(cx, |controller, cx| {
                let _ = controller.recreate_file(&self.file_id, window, cx);
            });
        }
    }

    fn cancel_recreate(&mut self, cx: &mut Context<Self>) {
        if let Some(controller) = self.controller.upgrade() {
            controller.update(cx, |controller, cx| {
                let _ = controller.cancel_recreate(&self.file_id, cx);
            });
        }
        self.close_prompt = false;
        self.waiting_write = false;
        cx.notify();
    }

    fn decision_strip(&self, status: &FileEditorStatus) -> Option<DecisionStrip> {
        match status {
            FileEditorStatus::Conflict => Some(DecisionStrip::Conflict),
            FileEditorStatus::Deleted { .. } => Some(DecisionStrip::Deleted),
            FileEditorStatus::Saving if self.waiting_write => Some(DecisionStrip::WaitingForWrite),
            _ if self.close_prompt => Some(DecisionStrip::Close),
            _ => None,
        }
    }

    fn decision_button(&self, id: &'static str, label: FilesText) -> Button {
        let label = (self.copy)(label);
        Button::new(id)
            .label(label.clone())
            .tooltip(label.clone())
            .accessibility_label(label)
    }

    fn render_decision(
        &self,
        strip: DecisionStrip,
        tokens: MaterialTokens,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let mut row = div()
            .id("file-decision")
            .test_support()
            .role(Role::Alert)
            .aria_label((self.copy)(match strip {
                DecisionStrip::Close => FilesText::ClosePrompt,
                DecisionStrip::Conflict => FilesText::ConflictPrompt,
                DecisionStrip::Deleted => FilesText::DeletedPrompt,
                DecisionStrip::WaitingForWrite => FilesText::WaitingForWrite,
            }))
            .track_focus(&self.decision_focus_handle)
            .h_flex()
            .w_full()
            .min_w_0()
            .flex_wrap()
            .flex_shrink_0()
            .items_center()
            .gap(theme::spacing::SM)
            .px(theme::spacing::SM)
            .py(theme::spacing::XS)
            .bg(tokens.surface_container_high)
            .border_b_1()
            .border_color(tokens.outline_variant)
            .text_size(theme::typography::BODY_SMALL.size)
            .text_color(tokens.on_surface);
        match strip {
            DecisionStrip::Close => {
                row = row
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .child((self.copy)(FilesText::ClosePrompt)),
                    )
                    .child(
                        self.decision_button("file-close-save", FilesText::Save)
                            .on_click(cx.listener(|panel, _, window, cx| {
                                panel.resolve_close(CloseDecision::Save, window, cx);
                            })),
                    )
                    .child(
                        self.decision_button("file-close-discard", FilesText::Discard)
                            .on_click(cx.listener(|panel, _, window, cx| {
                                panel.resolve_close(CloseDecision::Discard, window, cx);
                            })),
                    )
                    .child(
                        self.decision_button("file-close-cancel", FilesText::Cancel)
                            .on_click(cx.listener(|panel, _, window, cx| {
                                panel.resolve_close(CloseDecision::Cancel, window, cx);
                            })),
                    );
            }
            DecisionStrip::Conflict => {
                row = row
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .child((self.copy)(FilesText::ConflictPrompt)),
                    )
                    .child(
                        self.decision_button("file-reload", FilesText::Reload)
                            .on_click(cx.listener(|panel, _, window, cx| panel.reload(window, cx))),
                    )
                    .child(
                        self.decision_button("file-overwrite", FilesText::Overwrite)
                            .on_click(
                                cx.listener(|panel, _, window, cx| panel.overwrite(window, cx)),
                            ),
                    )
                    .child(
                        self.decision_button("file-conflict-cancel", FilesText::Cancel)
                            .on_click(cx.listener(|panel, _, _, cx| panel.cancel_conflict(cx))),
                    );
                if self.close_prompt {
                    row = row.child(
                        self.decision_button("file-conflict-discard", FilesText::DiscardAndClose)
                            .on_click(cx.listener(|panel, _, window, cx| {
                                panel.resolve_close(CloseDecision::Discard, window, cx);
                            })),
                    );
                }
            }
            DecisionStrip::Deleted => {
                row = row
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .child((self.copy)(FilesText::DeletedPrompt)),
                    )
                    .child(
                        self.decision_button("file-recreate", FilesText::Recreate)
                            .on_click(
                                cx.listener(|panel, _, window, cx| panel.recreate(window, cx)),
                            ),
                    )
                    .child(
                        self.decision_button("file-recreate-cancel", FilesText::Cancel)
                            .on_click(cx.listener(|panel, _, _, cx| panel.cancel_recreate(cx))),
                    );
                if self.close_prompt {
                    row = row.child(
                        self.decision_button("file-deleted-discard", FilesText::DiscardAndClose)
                            .on_click(cx.listener(|panel, _, window, cx| {
                                panel.resolve_close(CloseDecision::Discard, window, cx);
                            })),
                    );
                }
            }
            DecisionStrip::WaitingForWrite => {
                row = row
                    .child(
                        div()
                            .w_full()
                            .min_w_0()
                            .child((self.copy)(FilesText::WaitingForWrite)),
                    )
                    .child(
                        self.decision_button("file-write-cancel", FilesText::Cancel)
                            .on_click(cx.listener(|panel, _, window, cx| {
                                panel.resolve_close(CloseDecision::Cancel, window, cx);
                            })),
                    );
            }
        }
        row
    }
}

impl EventEmitter<PanelEvent> for FilePanel {}

impl Focusable for FilePanel {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus_handle.clone()
    }
}

impl BasePanel for FilePanel {
    fn panel_name(&self) -> &'static str {
        FILE_PANEL_NAME
    }

    fn closable(&self, _: &App) -> bool {
        false
    }

    fn set_active(&mut self, active: bool, window: &mut Window, cx: &mut Context<Self>) {
        if self.active == active {
            return;
        }
        self.active = active;
        if let Some(controller) = self.controller.upgrade() {
            controller.update(cx, |controller, cx| {
                if active {
                    controller.set_active_file(Some(self.file_id.clone()), cx);
                    controller.set_file_visible(&self.file_id, true, cx);
                    controller.check_external_change(&self.file_id, window, cx);
                } else {
                    controller.set_file_visible(&self.file_id, false, cx);
                    if controller.active_file() == Some(&self.file_id) {
                        controller.set_active_file(None, cx);
                    }
                }
            });
        }
        if active {
            if self
                .decision_strip(&self.resource.read(cx).status())
                .is_some()
            {
                self.decision_focus_handle.focus(window, cx);
            } else {
                self.resource
                    .update(cx, |resource, cx| resource.focus(window, cx));
            }
        }
        cx.notify();
    }

    fn on_removed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.set_active(false, window, cx);
        if let Some(controller) = self.controller.upgrade() {
            controller.update(cx, |controller, cx| {
                controller.set_file_visible(&self.file_id, false, cx);
                if controller.active_file() == Some(&self.file_id) {
                    controller.set_active_file(None, cx);
                }
            });
        }
    }

    fn dump(&self, _: &App) -> PanelState {
        encode_panel_state(&WorkspacePanelPayload::File(self.file_id.clone()))
    }
}

/// gpui-base paints the line-number gutter as a filled quad and exposes no
/// separator, so the panel draws the faint divider itself. The gutter edge is
/// reproduced from gpui-base's layout: the shaped `"+" * digits` line in the
/// editor's mono font, plus its right margin and fold-icon reservation.
fn gutter_separator(editor: Entity<EditorState>, tokens: MaterialTokens) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, cx| {
            let total_lines = editor.read(cx).text().lines_len();
            let digits = (total_lines.max(1).ilog10() as usize + 1).clamp(3, 7);
            let width = window
                .text_system()
                .shape_line(
                    "+".repeat(digits).into(),
                    cx.theme().mono_font_size,
                    &[TextRun {
                        len: digits,
                        font: Font {
                            family: cx.theme().mono_font_family.clone(),
                            ..Default::default()
                        },
                        color: tokens.on_surface_variant,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    }],
                    None,
                )
                .width;
            // 6px right margin and an 18px fold-icon slot, matching
            // `LINE_NUMBER_RIGHT_MARGIN` and `FOLD_ICON_HITBOX_WIDTH`.
            let divider = width + px(6.) + px(18.);
            window.paint_quad(fill(
                Bounds::new(
                    point(bounds.left() + divider - px(0.5), bounds.top()),
                    size(px(1.), bounds.size.height),
                ),
                tokens.outline_variant.opacity(0.8),
            ));
        },
    )
    .absolute()
    .inset_0()
}

impl Panel for FilePanel {
    fn tab_name(&self, cx: &App) -> Option<SharedString> {
        let name = self
            .file_id
            .as_path()
            .file_name()
            .expect("file identity has a final component")
            .to_string_lossy();
        Some(if self.resource.read(cx).draft_revision().is_some() {
            format!("{name} ({}) *", (self.copy)(FilesText::Draft)).into()
        } else if self.resource.read(cx).is_dirty() {
            format!("{name} *").into()
        } else {
            name.into_owned().into()
        })
    }

    fn title(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let suffix = if self.resource.read(cx).draft_revision().is_some() {
            format!(" ({}) *", (self.copy)(FilesText::Draft))
        } else if self.resource.read(cx).is_dirty() {
            " *".to_owned()
        } else {
            String::new()
        };
        format!("{}{suffix}", self.file_id)
    }

    fn inner_padding(&self, _: &App) -> bool {
        false
    }

    fn title_bar(&self, _: &App) -> bool {
        false
    }
}

impl Render for FilePanel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tokens = MaterialTokens::current(cx);
        let resource = self.resource.read(cx);
        let status = resource.status();
        let detail = resource
            .action_error()
            .cloned()
            .map(FilesText::ActionError)
            .or_else(|| match resource.state() {
                FileResourceState::Error { error, .. } => {
                    Some(FilesText::OperationError(error.clone()))
                }
                _ => None,
            })
            .map(|text| (self.copy)(text))
            .or_else(|| resource.syntax_diagnostic());
        let languages = resource
            .syntax_registry()
            .map(|registry| registry.languages());
        let manual_language = resource.language_override().map(str::to_owned);
        let language_label = (self.copy)(FilesText::Language);
        let automatic_label = (self.copy)(FilesText::AutomaticLanguage);
        let plain_label = (self.copy)(FilesText::PlainText);
        let language_controller = self.controller.clone();
        let language_file = self.file_id.clone();
        let editor = resource.editor().cloned();
        let file_label = if resource.draft_revision().is_some() {
            format!("{} ({})", self.file_id, (self.copy)(FilesText::Draft))
        } else {
            self.file_id.to_string()
        };
        let save_controller = self.active.then(|| self.controller.upgrade()).flatten();
        let language_control = languages.map(|languages| {
            let entries = [
                (None, automatic_label.clone()),
                (Some("text.plain".to_owned()), plain_label),
            ]
            .into_iter()
            .chain(
                languages
                    .iter()
                    .filter(|language| language.id != "text.plain")
                    .map(|language| (Some(language.id.clone()), language.name.clone())),
            )
            .enumerate()
            .map(|(index, (value, name))| {
                Choice::new(format!("file-language-{index}"), value, name)
            })
            .collect();
            let state = self.language_selector.sync(
                entries,
                Some(manual_language.clone()),
                true,
                std::rc::Rc::new(move |id, window, cx| {
                    let _ = language_controller.update(cx, |controller, cx| {
                        controller.select_language(&language_file, id, window, cx)
                    });
                }),
                window,
                cx,
            );
            div().h(px(28.)).w(px(140.)).flex_shrink_0().child(
                select("file-language", &state, language_label, cx)
                    .small()
                    .h(px(28.))
                    .placeholder(manual_language.unwrap_or(automatic_label))
                    .menu_width(
                        px(280.).min((window.viewport_size().width - px(32.)).max(px(120.))),
                    ),
            )
        });

        let status_color = match &status {
            FileEditorStatus::Clean => tokens.success,
            FileEditorStatus::Dirty | FileEditorStatus::Saving => tokens.primary,
            FileEditorStatus::Conflict | FileEditorStatus::Deleted { .. } => tokens.warning,
            FileEditorStatus::Failed { .. } | FileEditorStatus::Unsupported { .. } => tokens.error,
            FileEditorStatus::Loading => tokens.on_surface_variant,
        };
        let can_save = matches!(
            &status,
            FileEditorStatus::Dirty | FileEditorStatus::Failed { dirty: true, .. }
        );
        let status_label = match &status {
            FileEditorStatus::Loading => FilesText::StatusLoading,
            FileEditorStatus::Clean => FilesText::StatusSaved,
            FileEditorStatus::Dirty => FilesText::StatusDirty,
            FileEditorStatus::Saving => FilesText::StatusSaving,
            FileEditorStatus::Conflict => FilesText::StatusConflict,
            FileEditorStatus::Deleted { .. } => FilesText::StatusDeleted,
            FileEditorStatus::Unsupported { .. } => FilesText::StatusUnsupported,
            FileEditorStatus::Failed { .. } => FilesText::StatusFailed,
        };
        let header = div()
            .h_flex()
            .w_full()
            .min_w_0()
            .h(px(40.))
            .flex_shrink_0()
            .items_center()
            .gap(theme::spacing::SM)
            .px(theme::spacing::MD)
            .bg(tokens.surface_container_low)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(theme::typography::BODY_SMALL.size)
                    .text_color(tokens.on_surface)
                    .child(file_label),
            )
            .when(status.is_dirty(), |header| {
                header.child(div().text_color(tokens.warning).child("*"))
            })
            .child(
                div()
                    .min_w_0()
                    .flex_shrink_0()
                    .rounded(theme::shape::BADGE)
                    .bg(match &status {
                        FileEditorStatus::Dirty | FileEditorStatus::Saving => {
                            tokens.primary.alpha(0.12)
                        }
                        FileEditorStatus::Conflict | FileEditorStatus::Deleted { .. } => {
                            tokens.warning_container
                        }
                        FileEditorStatus::Failed { .. } | FileEditorStatus::Unsupported { .. } => {
                            tokens.error_container
                        }
                        FileEditorStatus::Clean | FileEditorStatus::Loading => {
                            tokens.surface_container_high
                        }
                    })
                    .px(theme::spacing::XS)
                    .py(px(2.))
                    .text_size(theme::typography::LABEL_SMALL.size)
                    .text_color(status_color)
                    .child((self.copy)(status_label)),
            )
            .child(
                icon_action(
                    "file-save",
                    gpui_kit::assets::IconName::Save,
                    (self.copy)(FilesText::SaveFile),
                )
                .small()
                .disabled(!can_save)
                .on_click(cx.listener(|panel, _, window, cx| panel.save(window, cx))),
            )
            .when_some(language_control, |header, control| header.child(control))
            .child(
                icon_action(
                    "file-close",
                    IconName::Close,
                    (self.copy)(FilesText::CloseFile),
                )
                .small()
                .on_click(cx.listener(|panel, _, window, cx| {
                    panel.request_close(window, cx);
                })),
            );

        div()
            .id("file-panel-body")
            .test_support()
            .size_full()
            .min_w_0()
            .v_flex()
            // This panel paints the dock card's bottom strip, so it owns the
            // card's bottom corners. GPUI clips with a rectangle only, so a
            // rounded ancestor background cannot round a child that paints over
            // it.
            .rounded_b(theme::shape::PANEL)
            .track_focus(&self.focus_handle)
            .when_some(save_controller, |panel, controller| {
                // Element action listeners are installed during paint. Binding
                // here also keeps dispatch on this focused panel's bubble path.
                panel.on_action(move |_: &SaveActiveFile, window, cx| {
                    controller.update(cx, |controller, cx| controller.save_active(window, cx));
                })
            })
            .bg(tokens.surface)
            .text_color(tokens.on_surface)
            .child(header)
            .when_some(detail, |panel, detail| {
                panel.child(
                    div()
                        .px(theme::spacing::SM)
                        .py(theme::spacing::XS)
                        .text_size(theme::typography::BODY_SMALL.size)
                        .text_color(tokens.error)
                        .child(detail),
                )
            })
            .when_some(self.decision_strip(&status), |panel, strip| {
                panel.child(self.render_decision(strip, tokens, cx))
            })
            .child(div().flex_1().min_h_0().when_some(
                editor.filter(|_| status.is_editable()),
                |body, editor| {
                    body.child(
                        div()
                            .id("file-editor-viewport")
                            .test_support()
                            .capture_any_mouse_down(|_, window, cx| {
                                crate::ui::components::selector::dismiss_before_input(window, cx);
                            })
                            // Inset by position, not by margin. This surface fills
                            // its parent, and a 100%-height child with a top margin
                            // pushes its bottom past the parent; the enclosing clip
                            // is rectangular, so that overflow paints square corners
                            // over the dock card's rounded bottom.
                            .absolute()
                            .top(theme::spacing::XS)
                            .left(theme::spacing::XS)
                            .right(theme::spacing::XS)
                            .bottom(theme::spacing::XS)
                            .rounded(theme::shape::SURFACE)
                            .bg(tokens.surface_container_low)
                            .child(
                                div()
                                    .relative()
                                    .size_full()
                                    .min_h_0()
                                    .rounded(theme::shape::SURFACE)
                                    .overflow_hidden()
                                    .bg(tokens.surface)
                                    .child(
                                        Editor::new(&editor)
                                            .appearance(false)
                                            .bordered(false)
                                            .size_full()
                                            .min_h_0()
                                            .aria_label(self.file_id.to_string()),
                                    )
                                    .child(gutter_separator(editor, tokens)),
                            ),
                    )
                },
            ))
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::component::dock::BasePanel;
    use gpui_kit::component::dock::Panel;
    use gpui_kit::prelude::FluentBuilder as _;
    use gpui_kit::test::TestWindowExt as _;
    use gpui_kit::{
        Action as _, AppContext as _, Context, Entity, EntityInputHandler as _, IntoElement,
        ParentElement as _, Render, Styled as _, TestAppContext, VisualTestContext, Window, div,
        px,
    };
    use std::cell::Cell;
    use std::rc::Rc;

    use super::{DecisionStrip, FileEditorController, FileEditorStatus, FilePanel};
    use crate::domain::workspace::{FILE_PANEL_NAME, WorkspaceFileId, WorkspacePanelPayload};
    use crate::files::CloseDecision;
    use crate::files::WorkspaceService;
    use crate::ui::files::editor::SaveActiveFile;
    use crate::ui::workspace::snapshot::encode_panel_state;

    struct Harness {
        controller: Entity<FileEditorController>,
        panel: Option<Entity<FilePanel>>,
        narrow: bool,
    }

    impl Render for Harness {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            let mut root = div().size_full().when(self.narrow, |root| root.w(px(190.)));
            if let Some(panel) = &self.panel {
                root = root.child(panel.clone());
            }
            root
        }
    }

    fn setup(
        cx: &mut TestAppContext,
    ) -> (
        tempfile::TempDir,
        WorkspaceFileId,
        Entity<Harness>,
        Entity<FileEditorController>,
        Entity<FilePanel>,
        &mut VisualTestContext,
    ) {
        cx.update(gpui_kit::init);
        let directory = tempfile::tempdir().unwrap();
        std::fs::write(directory.path().join("main.rs"), "alpha\n").unwrap();
        let service = WorkspaceService::new(directory.path()).unwrap();
        let file_id = WorkspaceFileId::new("main.rs").unwrap();
        let (root, cx) = cx.add_window_view(|_, cx| Harness {
            controller: cx.new(|_| FileEditorController::new(service).unwrap()),
            panel: None,
            narrow: false,
        });
        let controller = root.read_with(cx, |harness, _| harness.controller.clone());
        controller.update_in(cx, |controller, window, cx| {
            controller.open_or_focus(&file_id, window, cx);
        });
        cx.run_until_parked();
        let resource = controller.read_with(cx, |controller, _| {
            controller.resource(&file_id).unwrap().clone()
        });
        let panel = root.update_in(cx, |harness, window, cx| {
            let panel = cx.new(|cx| {
                FilePanel::new(
                    file_id.clone(),
                    resource,
                    controller.downgrade(),
                    window,
                    cx,
                )
            });
            harness.panel = Some(panel.clone());
            cx.notify();
            panel
        });
        (directory, file_id, root, controller, panel, cx)
    }

    fn edit(
        controller: &Entity<FileEditorController>,
        file_id: &WorkspaceFileId,
        cx: &mut VisualTestContext,
    ) {
        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |editor, window, cx| {
            editor.set_selected_range(0..0, cx);
            editor.replace_text_in_range(None, "# ", window, cx);
        });
    }

    #[gpui_kit::test]
    fn editor_viewport_fills_a_large_file_panel(cx: &mut TestAppContext) {
        let (_directory, file_id, root, controller, panel, cx) = setup(cx);
        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        editor.update_in(cx, |editor, window, cx| {
            editor.set_value("line\n".repeat(200), window, cx);
        });
        panel.update_in(cx, |panel, window, cx| panel.set_active(true, window, cx));
        cx.run_until_parked();
        cx.update(|window, cx| window.render_frame(cx));
        cx.update(|window, _| {
            let panel_height = window.find("file-panel-body").bounds().size.height;
            let editor_height = window.find("file-editor-viewport").bounds().size.height;
            assert!(panel_height > px(500.));
            assert!(
                editor_height > px(400.),
                "editor viewport {editor_height:?} must fill the available panel area"
            );
        });
        let _ = root;
    }

    #[gpui_kit::test]
    fn panel_identity_activation_and_removal_retain_editor(cx: &mut TestAppContext) {
        let (_directory, file_id, _root, controller, panel, cx) = setup(cx);
        let editor_id = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .entity_id()
        });
        panel.read_with(cx, |panel, app| {
            assert_eq!(panel.panel_name(), FILE_PANEL_NAME);
            assert_eq!(
                panel.dump(app),
                encode_panel_state(&WorkspacePanelPayload::File(file_id.clone()))
            );
            assert!(
                !panel.closable(app),
                "stock dock close cannot bypass confirmation"
            );
        });
        panel.update_in(cx, |panel, window, cx| panel.set_active(true, window, cx));
        assert!(
            controller.read_with(cx, |controller, _| controller.active_file()
                == Some(&file_id))
        );
        panel.update_in(cx, |panel, window, cx| panel.set_active(false, window, cx));
        panel.update_in(cx, |panel, window, cx| panel.set_active(true, window, cx));
        panel.update_in(cx, |panel, window, cx| {
            panel.on_removed(window, cx);
            panel.on_removed(window, cx);
        });
        controller.read_with(cx, |controller, cx| {
            let resource = controller.resource(&file_id).unwrap().read(cx);
            assert_eq!(resource.editor().unwrap().entity_id(), editor_id);
            assert!(!resource.is_visible());
            assert!(!resource.is_active());
        });
    }

    #[gpui_kit::test]
    fn rendered_save_action_uses_active_panel_and_cleans_buffer(cx: &mut TestAppContext) {
        let (directory, file_id, root, controller, panel, cx) = setup(cx);
        edit(&controller, &file_id, cx);
        assert_eq!(
            panel.read_with(cx, |panel, cx| panel.resource.read(cx).status()),
            FileEditorStatus::Dirty
        );
        panel.update_in(cx, |panel, window, cx| panel.set_active(true, window, cx));
        root.update_in(cx, |_, _, cx| cx.notify());
        let focus = panel.read_with(cx, |panel, _| panel.focus_handle.clone());
        cx.update(|window, cx| {
            _ = window.draw(cx);
            focus.focus(window, cx);
            _ = window.draw(cx);
        });
        cx.update(|window, cx| window.dispatch_action(SaveActiveFile.boxed_clone(), cx));
        cx.run_until_parked();
        assert_eq!(
            std::fs::read_to_string(directory.path().join("main.rs")).unwrap(),
            "# alpha\n"
        );
        assert_eq!(
            panel.read_with(cx, |panel, cx| panel.resource.read(cx).status()),
            FileEditorStatus::Clean
        );
    }

    #[gpui_kit::test]
    fn close_cancel_and_discard_keep_the_buffer_until_decided(cx: &mut TestAppContext) {
        let (_directory, file_id, _root, controller, panel, cx) = setup(cx);
        panel.update_in(cx, |panel, window, cx| panel.set_active(true, window, cx));
        edit(&controller, &file_id, cx);
        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        let editor_id = editor.entity_id();
        panel.update_in(cx, |panel, window, cx| panel.request_close(window, cx));
        let decision_focus = panel.read_with(cx, |panel, _| panel.decision_focus_handle.clone());
        cx.update(|window, _| {
            assert!(decision_focus.is_focused(window));
        });
        assert_eq!(
            panel.read_with(cx, |panel, _| panel
                .decision_strip(&FileEditorStatus::Dirty)),
            Some(DecisionStrip::Close)
        );
        panel.update_in(cx, |panel, window, cx| {
            panel.resolve_close(CloseDecision::Cancel, window, cx)
        });
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.input(" typed", cx);
        });
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        assert!(!panel.read_with(cx, |panel, _| panel.close_prompt));
        assert_eq!(editor.entity_id(), editor_id);
        assert!(editor.read_with(cx, |editor, _| editor.text().to_string().contains(" typed")));
        panel.update_in(cx, |panel, window, cx| panel.request_close(window, cx));
        panel.update_in(cx, |panel, window, cx| {
            panel.resolve_close(CloseDecision::Discard, window, cx)
        });
        assert!(!controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
    }

    #[gpui_kit::test]
    fn panel_close_callback_can_remove_the_panel_after_its_update(cx: &mut TestAppContext) {
        let (_directory, file_id, root, controller, panel, cx) = setup(cx);
        edit(&controller, &file_id, cx);
        let removed = Rc::new(Cell::new(0));
        let callback_root = root.downgrade();
        let callback_removed = removed.clone();
        controller.update_in(cx, |controller, _, _| {
            controller.set_panel_commands(
                Rc::new(|_, _, _| {}),
                Rc::new(move |_, window, cx| {
                    if let Some(root) = callback_root.upgrade() {
                        root.update(cx, |harness, cx| {
                            let panel = harness.panel.take().expect("panel still in dock");
                            panel.update(cx, |panel, cx| panel.on_removed(window, cx));
                            callback_removed.set(callback_removed.get() + 1);
                            cx.notify();
                        });
                    }
                }),
            );
        });
        root.update_in(cx, |harness, window, cx| {
            panel.update(cx, |panel, cx| panel.request_close(window, cx));
            panel.update(cx, |panel, cx| {
                panel.resolve_close(CloseDecision::Discard, window, cx)
            });
            assert!(harness.panel.is_some());
            assert_eq!(removed.get(), 0);
        });
        cx.run_until_parked();
        assert_eq!(removed.get(), 1);
        assert!(root.read_with(cx, |harness, _| harness.panel.is_none()));
        assert!(!controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        panel.update_in(cx, |panel, window, cx| panel.request_close(window, cx));
        cx.run_until_parked();
        assert_eq!(removed.get(), 1, "a repeated close must not remove twice");
    }

    #[gpui_kit::test]
    fn inactive_tab_name_tracks_retained_dirty_state(cx: &mut TestAppContext) {
        let (_directory, file_id, _root, controller, panel, cx) = setup(cx);
        assert_eq!(
            panel.read_with(cx, |panel, app| panel.tab_name(app)),
            Some("main.rs".into())
        );
        edit(&controller, &file_id, cx);
        assert_eq!(
            panel.read_with(cx, |panel, app| panel.tab_name(app)),
            Some("main.rs *".into())
        );
        assert!(!panel.read_with(cx, |panel, _| panel.active));
        panel.update_in(cx, |panel, window, cx| panel.save(window, cx));
        cx.run_until_parked();
        assert_eq!(
            panel.read_with(cx, |panel, app| panel.tab_name(app)),
            Some("main.rs".into())
        );
    }

    #[gpui_kit::test]
    fn waiting_write_cancel_keeps_the_file_and_write_alive(cx: &mut TestAppContext) {
        let (_directory, file_id, _root, controller, panel, cx) = setup(cx);
        panel.update_in(cx, |panel, window, cx| panel.set_active(true, window, cx));
        edit(&controller, &file_id, cx);
        let editor = controller.read_with(cx, |controller, cx| {
            controller
                .resource(&file_id)
                .unwrap()
                .read(cx)
                .editor()
                .unwrap()
                .clone()
        });
        panel.update_in(cx, |panel, window, cx| {
            panel.save(window, cx);
            panel.request_close(window, cx);
            panel.resolve_close(CloseDecision::Discard, window, cx);
            assert_eq!(
                panel.decision_strip(&panel.resource.read(cx).status()),
                Some(DecisionStrip::WaitingForWrite)
            );
            panel.resolve_close(CloseDecision::Cancel, window, cx);
            assert!(!panel.close_prompt);
            assert!(!panel.waiting_write);
            assert_eq!(panel.resource.read(cx).status(), FileEditorStatus::Saving);
        });
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        cx.update(|window, cx| {
            window.render_frame(cx);
            window.input(" typed", cx);
        });
        assert!(editor.read_with(cx, |editor, _| editor.text().to_string().contains(" typed")));
        cx.run_until_parked();
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        assert_eq!(
            panel.read_with(cx, |panel, cx| panel.resource.read(cx).status()),
            FileEditorStatus::Dirty
        );
    }

    #[gpui_kit::test]
    fn narrow_close_strip_wraps_controls_within_panel(cx: &mut TestAppContext) {
        let (_directory, file_id, root, controller, panel, cx) = setup(cx);
        edit(&controller, &file_id, cx);
        root.update_in(cx, |harness, _, cx| {
            harness.narrow = true;
            cx.notify();
        });
        panel.update_in(cx, |panel, window, cx| panel.request_close(window, cx));
        cx.update(|window, cx| {
            window.render_frame(cx);
            let strip = window.find("file-decision").bounds();
            let save = window.find("file-close-save").bounds();
            let discard = window.find("file-close-discard").bounds();
            let cancel = window.find("file-close-cancel").bounds();
            assert!(strip.size.width <= px(190.));
            for button in [save, discard, cancel] {
                assert!(button.left() >= strip.left() && button.right() <= strip.right());
                assert!(button.top() >= strip.top() && button.bottom() <= strip.bottom());
            }
            assert!(save.bottom() <= discard.top() || save.right() <= discard.left());
            assert!(discard.bottom() <= cancel.top() || discard.right() <= cancel.left());
        });
    }

    #[gpui_kit::test]
    fn conflict_and_deleted_decisions_preserve_in_memory_edits(cx: &mut TestAppContext) {
        let (directory, file_id, _root, controller, panel, cx) = setup(cx);
        edit(&controller, &file_id, cx);
        std::fs::write(directory.path().join("main.rs"), "external\n").unwrap();
        panel.update_in(cx, |panel, window, cx| panel.set_active(true, window, cx));
        cx.run_until_parked();
        assert_eq!(
            panel.read_with(cx, |panel, cx| panel.resource.read(cx).status()),
            FileEditorStatus::Conflict
        );
        assert_eq!(
            panel.read_with(cx, |panel, _| panel
                .decision_strip(&FileEditorStatus::Conflict)),
            Some(DecisionStrip::Conflict)
        );
        panel.update_in(cx, |panel, _, cx| panel.cancel_conflict(cx));
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        panel.update_in(cx, |panel, window, cx| panel.reload(window, cx));
        cx.run_until_parked();
        assert_eq!(
            panel.read_with(cx, |panel, cx| panel.resource.read(cx).status()),
            FileEditorStatus::Clean
        );
        edit(&controller, &file_id, cx);
        std::fs::remove_file(directory.path().join("main.rs")).unwrap();
        controller.update_in(cx, |controller, window, cx| {
            controller.check_external_change(&file_id, window, cx)
        });
        cx.run_until_parked();
        assert_eq!(
            panel.read_with(cx, |panel, cx| panel.resource.read(cx).status()),
            FileEditorStatus::Deleted { dirty: true }
        );
        assert_eq!(
            panel.read_with(cx, |panel, _| panel
                .decision_strip(&FileEditorStatus::Deleted { dirty: true })),
            Some(DecisionStrip::Deleted)
        );
        panel.update_in(cx, |panel, _, cx| panel.cancel_recreate(cx));
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        panel.update_in(cx, |panel, window, cx| panel.recreate(window, cx));
        cx.run_until_parked();
        assert_eq!(
            std::fs::read_to_string(directory.path().join("main.rs")).unwrap(),
            "# external\n"
        );
    }

    #[gpui_kit::test]
    fn pending_write_defers_discard_until_completion(cx: &mut TestAppContext) {
        let (_directory, file_id, _root, controller, panel, cx) = setup(cx);
        edit(&controller, &file_id, cx);
        panel.update_in(cx, |panel, window, cx| {
            panel.save(window, cx);
            assert_eq!(panel.resource.read(cx).status(), FileEditorStatus::Saving);
            panel.request_close(window, cx);
            panel.resolve_close(CloseDecision::Discard, window, cx);
            assert_eq!(
                panel.decision_strip(&FileEditorStatus::Saving),
                Some(DecisionStrip::WaitingForWrite)
            );
        });
        assert!(controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
        cx.run_until_parked();
        assert!(!controller.read_with(cx, |controller, _| controller.is_open(&file_id)));
    }
}
