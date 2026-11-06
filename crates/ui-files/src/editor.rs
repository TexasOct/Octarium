//! Retained toolkit buffer with desktop-owned policy and operation authority.
use std::sync::Arc;

use gpui_kit::{
    App, AppContext as _, Context, Entity, Subscription, Window,
    base::input::{EditorState, InputEvent},
};
pub mod batch;
pub use octarium_ui_text::markdown::{FileOpenHost, FileOpenSink};
mod image;
mod language;
mod preview;
mod search;
pub use search::FilesSearchCopy;

use crate::{
    client::{CloseState, EditorEffect, FileIntent, FilePolicy},
    wake,
};
#[derive(Clone)]
pub struct FilesPanelCopy {
    pub save: String,
    pub source: String,
    pub preview: String,
    pub search: FilesSearchCopy,
    pub status: std::rc::Rc<dyn Fn(&crate::client::EditorStatus) -> String>,
}
impl FilesPanelCopy {
    /// Resolve the editor footer copy for one language.
    pub fn localized(locale: octarium_domain::settings::locale::SupportedLocale) -> Self {
        use octarium_i18n::message::MessageId;
        let mut i18n = octarium_i18n::I18n::new(locale);
        Self {
            save: i18n.tr(MessageId::FileSave, &[]),
            source: i18n.tr(MessageId::FileShowSource, &[]),
            preview: i18n.tr(MessageId::FileShowPreview, &[]),
            search: FilesSearchCopy::localized(locale),
            status: std::rc::Rc::new(move |status| {
                use octarium_i18n::message::MessageId;

                use crate::client::EditorStatus;
                let id = match status {
                    EditorStatus::Loading => MessageId::FileLoading,
                    EditorStatus::Clean => MessageId::FileStatusSaved,
                    EditorStatus::Dirty => MessageId::FileStatusDirty,
                    EditorStatus::Saving => MessageId::FileStatusSaving,
                    EditorStatus::Conflict => MessageId::FileStatusConflict,
                    EditorStatus::Deleted { .. } => MessageId::FileStatusDeleted,
                    EditorStatus::Unsupported { .. } => MessageId::FileStatusUnsupported,
                    EditorStatus::Failed { .. } => MessageId::FileStatusFailed,
                };
                octarium_i18n::I18n::new(locale).tr(id, &[])
            }),
        }
    }
}

impl Default for FilesPanelCopy {
    fn default() -> Self {
        Self {
            save: "Save file".into(),
            source: "Source".into(),
            preview: "Preview".into(),
            search: FilesSearchCopy::default(),
            status: std::rc::Rc::new(|status| {
                match status {
                    crate::client::EditorStatus::Loading => "Loading",
                    crate::client::EditorStatus::Clean => "Saved",
                    crate::client::EditorStatus::Dirty => "Unsaved",
                    crate::client::EditorStatus::Saving => "Saving",
                    crate::client::EditorStatus::Conflict => "Conflict",
                    crate::client::EditorStatus::Deleted { .. } => "Deleted",
                    crate::client::EditorStatus::Unsupported { .. } => "Unsupported",
                    crate::client::EditorStatus::Failed { .. } => "Failed",
                }
                .into()
            }),
        }
    }
}

/// Read-only policy text allocations; these are not persisted draft values.
pub struct PolicyText {
    pub baseline: Option<Arc<String>>,
    pub pending_save: Option<Arc<String>>,
}

/// Desktop retains the canonical resource and its original operation tokens.
/// Implementations must not perform disk IO on these synchronous UI calls.
pub trait EditorPolicy {
    fn text(&self) -> PolicyText;
    fn observe_dirty(&mut self, dirty: bool);
    /// Invoke `materialize` only if the canonical policy admits a write.
    fn save(&mut self, materialize: &mut dyn FnMut() -> String);
}

/// Owns one editor entity throughout reloads, preserving focus/search/undo.
pub struct RetainedEditor {
    language_control: Option<FileLanguageControl>,
    language_selector: language::LanguageChooser,
    applied_language: Option<String>,
    editor: Option<Entity<EditorState>>,
    image: Option<image::ImageState>,
    image_task: Option<gpui_kit::Task<()>>,
    image_generation: u64,
    preview: bool,
    diagram_preview: preview::PreviewState,
    preview_scroll: gpui_kit::ScrollHandle,
    file_host: Option<FileOpenHost>,
    preview_focus: gpui_kit::FocusHandle,
    preview_source: Option<gpui_kit::SharedString>,
    search_bar: Option<Entity<search::SearchBar>>,
    policy: Box<dyn FilePolicy>,
    subscription: Option<Subscription>,
    edit_revision: u64,
    pump: Option<gpui_kit::Task<()>>,
    close: Option<CloseState>,
    error: Option<String>,
    pending_focus: Option<Option<gpui_kit::FocusHandle>>,
    file_label: String,
    panel_copy: FilesPanelCopy,
    syntax: Option<octarium_ui_syntax::EditorSyntax>,
    syntax_dispatch: Option<Arc<dyn octarium_ui_syntax::SyntaxDispatch>>,
    syntax_config: Option<(
        std::path::PathBuf,
        Entity<octarium_ui_syntax::SyntaxResources>,
        octarium_ui_syntax::SyntaxAppearance,
        Option<String>,
    )>,
}

pub(crate) struct FileLanguageControl {
    pub choices: Vec<octarium_component::selector::Choice<Option<String>>>,
    pub selected: Option<String>,
    pub copy: crate::surface::FilesLanguageCopy,
    pub choose: octarium_component::selector::Choose<Option<String>>,
}

impl RetainedEditor {
    pub(crate) fn set_language_control(
        &mut self,
        control: FileLanguageControl,
        cx: &mut Context<Self>,
    ) {
        self.language_control = Some(control);
        cx.notify();
    }
    pub(crate) fn set_language_copy(
        &mut self,
        copy: crate::surface::FilesLanguageCopy,
        cx: &mut Context<Self>,
    ) {
        if let Some(control) = &mut self.language_control {
            control.choices[0].label = copy.automatic.clone().into();
            control.choices[1].label = copy.plain.clone().into();
            control.copy = copy;
            cx.notify();
        }
    }
    pub(crate) fn configure_presentation(
        &mut self,
        file: String,
        copy: FilesPanelCopy,
        cx: &mut Context<Self>,
    ) {
        self.file_label = file;
        if let Some(bar) = &self.search_bar {
            bar.update(cx, |bar, cx| bar.set_copy(copy.search.clone(), cx));
        }
        self.panel_copy = copy;
        cx.notify();
    }
    pub fn new(
        mut policy: Box<dyn FilePolicy>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let wake = wake::CompletionWake::default();
        let notify = wake.clone();
        policy.set_wake(Arc::new(move || notify.notify()));
        let pump = cx.spawn_in(window, async move |this, cx| {
            loop {
                wake.wait().await;
                if this
                    .update_in(cx, |this, window, cx| this.poll(window, cx))
                    .is_err()
                {
                    break;
                }
            }
        });
        Self {
            language_control: None,
            language_selector: Default::default(),
            applied_language: None,
            editor: None,
            image: None,
            image_task: None,
            image_generation: 0,
            preview: false,
            diagram_preview: Default::default(),
            preview_scroll: gpui_kit::ScrollHandle::new(),
            file_host: None,
            preview_focus: cx.focus_handle(),
            preview_source: None,
            search_bar: None,
            policy,
            subscription: None,
            edit_revision: 0,
            pump: Some(pump),
            close: None,
            error: None,
            pending_focus: None,
            file_label: String::new(),
            panel_copy: FilesPanelCopy::default(),
            syntax: None,
            syntax_dispatch: None,
            syntax_config: None,
        }
    }

    pub fn set_file_open_host(&mut self, host: FileOpenHost, cx: &mut Context<Self>) {
        self.file_host = Some(host);
        cx.notify();
    }

    pub(crate) fn admitted_io_count(&self) -> Option<u64> {
        self.policy.admitted_io_count()
    }
    pub fn status(&self) -> crate::client::EditorRead {
        self.policy.read()
    }

    pub fn close_state(&self) -> Option<&CloseState> {
        self.close.as_ref()
    }

    pub fn error(&self) -> Option<&str> {
        self.error.as_deref()
    }

    pub(crate) fn syntax_diagnostic(&self) -> Option<String> {
        self.syntax.as_ref().and_then(|syntax| syntax.diagnostic())
    }

    pub fn stop(&mut self) {
        if let Some(syntax) = &self.syntax {
            syntax.close();
        }
        self.diagram_preview.retire();
        self.invalidate_image();
        self.pump.take();
    }

    pub(crate) fn configure_syntax(
        &mut self,
        owner: std::path::PathBuf,
        registry: gpui_kit::Entity<octarium_ui_syntax::SyntaxResources>,
        appearance: octarium_ui_syntax::SyntaxAppearance,
        language: Option<String>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.syntax_config = Some((owner, registry, appearance, language));
        self.apply_syntax(window, cx);
    }

    pub(crate) fn initial_syntax_dispatch(
        &mut self,
        dispatch: Option<Arc<dyn octarium_ui_syntax::SyntaxDispatch>>,
    ) {
        if self.syntax.is_none() {
            self.syntax_dispatch = dispatch;
        }
    }

    fn apply_syntax(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (Some(editor), Some((owner, registry, appearance, manual))) =
            (self.editor.clone(), self.syntax_config.as_ref())
        else {
            return;
        };
        let registry = registry.read(cx).registry();
        let language = manual.clone().unwrap_or_else(|| {
            registry.detect(
                owner,
                &editor
                    .read(cx)
                    .text()
                    .chars()
                    .take(4096)
                    .take_while(|c| *c != '\n')
                    .collect::<String>(),
            )
        });
        let snapshot = registry.snapshot();
        let applied = snapshot.syntax(&language);
        self.applied_language =
            (!std::ptr::eq(applied, snapshot.syntax("text.plain"))).then(|| {
                registry
                    .languages()
                    .into_iter()
                    .find(|item| item.id == language)
                    .map(|item| item.name)
                    .unwrap_or_else(|| applied.name.clone())
            });
        if self.syntax.is_none() {
            let syntax = if let Some(dispatch) = &self.syntax_dispatch {
                octarium_ui_syntax::EditorSyntax::with_dispatch(
                    registry.clone(),
                    owner.clone(),
                    language.clone(),
                    appearance.clone(),
                    dispatch.clone(),
                )
            } else {
                octarium_ui_syntax::EditorSyntax::new(
                    registry.clone(),
                    owner.clone(),
                    language.clone(),
                    appearance.clone(),
                )
            };
            editor.update(cx, |editor, cx| {
                editor.set_highlighter(language.clone(), cx);
                editor.set_highlighter_factory(syntax.factory(), cx);
            });
            self.syntax = Some(syntax);
        }
        let syntax = self.syntax.as_ref().unwrap();
        editor.update(cx, |editor, cx| {
            syntax.set_language(language, editor, cx);
            syntax.refresh(appearance.clone(), editor, window, cx);
        });
    }

    pub fn capture(
        &self,
        cx: &App,
    ) -> Result<Option<Box<dyn crate::client::DraftCapture>>, String> {
        if matches!(
            self.policy.read().status,
            crate::client::EditorStatus::Saving
        ) {
            return Err(
                "A file save is still running; retry the workspace switch after it finishes".into(),
            );
        }
        let editor = self.editor.clone();
        self.policy.capture(self.edit_revision, &mut || {
            editor
                .as_ref()
                .map(|e| e.read(cx).text().to_string())
                .unwrap_or_default()
        })
    }

    pub fn acknowledge_capture(
        &mut self,
        receipt: &crate::client::DraftPersisted,
    ) -> Result<(), String> {
        self.policy.acknowledge_capture(receipt, self.edit_revision)
    }

    /// Caller validates workspace/file, resource identity and close cutoff before
    /// passing this single-use lease. Desktop rechecks policy admission.
    pub fn restore(
        &mut self,
        ticket: Box<dyn crate::client::DraftRestoreTicket>,
        incarnation: u64,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let read = self.policy.read();
        if read.dirty || read.draft_revision.is_some() {
            return Err("Retained editor already owns changes or a draft".into());
        }
        let restored = self.policy.restore(ticket, incarnation)?;
        self.install_text(restored.text, window, cx);
        self.edit_revision = restored.edit_revision;
        cx.notify();
        Ok(())
    }

    pub fn command(&mut self, intent: FileIntent, window: &mut Window, cx: &mut Context<Self>) {
        // Every command starts a fresh decision: only this command's effects may
        // leave a close verdict for the surface to read.
        self.close = None;
        let editor = self.editor.clone();
        match self.policy.command(intent, &mut || {
            editor
                .as_ref()
                .map(|e| e.read(cx).text().to_string())
                .unwrap_or_default()
        }) {
            Ok(effects) => self.effects(effects, window, cx),
            Err(error) => self.error = Some(error),
        }
        self.jobs(cx);
        cx.notify();
    }

    fn jobs(&mut self, cx: &mut Context<Self>) {
        for job in self.policy.take_jobs() {
            cx.background_executor()
                .spawn(async move {
                    job.run();
                })
                .detach();
        }
    }

    fn poll(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        loop {
            let changed = self.changed_since_pending_save(cx);
            let Some(effects) = self.policy.poll_one(changed) else {
                break;
            };
            self.effects(effects, window, cx);
        }
        self.jobs(cx);
        cx.notify();
    }

    fn effects(&mut self, effects: Vec<EditorEffect>, window: &mut Window, cx: &mut Context<Self>) {
        for effect in effects {
            match effect {
                EditorEffect::ReplaceText(text) => self.install_text(text, window, cx),
                EditorEffect::ReplaceImage(bytes) => self.install_image(bytes, window, cx),
                EditorEffect::ReplaceTextAndClose(text) => {
                    self.install_text(text, window, cx);
                    self.close = Some(CloseState::Blocked(
                        "Replacement close requires durable retirement acknowledgment".into(),
                    ));
                }
                EditorEffect::Close(state) => self.close = Some(state),
                EditorEffect::Error(error) => self.error = Some(error),
                EditorEffect::Changed => {}
            }
        }
    }

    pub fn editor(&self) -> Option<&Entity<EditorState>> {
        self.editor.as_ref()
    }
    pub fn edit_revision(&self) -> u64 {
        self.edit_revision
    }
    fn supports_preview(&self) -> bool {
        std::path::Path::new(&self.file_label)
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| {
                ["md", "markdown", "mdown", "mkd", "mmd", "mermaid"]
                    .iter()
                    .any(|candidate| extension.eq_ignore_ascii_case(candidate))
            })
    }

    pub(crate) fn focus_handle(&self, cx: &App) -> Option<gpui_kit::FocusHandle> {
        use gpui_kit::Focusable as _;
        if self.preview || self.image.is_some() {
            Some(self.preview_focus.clone())
        } else {
            self.editor.as_ref().map(|editor| editor.focus_handle(cx))
        }
    }

    fn toggle_preview(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.editor.is_none() || !self.supports_preview() {
            return;
        }
        self.preview = !self.preview;
        self.focus(window, cx);
        cx.notify();
    }

    pub(crate) fn focus(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview || self.image.is_some() {
            self.preview_focus.focus(window, cx);
        } else if let Some(editor) = self.editor.clone() {
            editor.update(cx, |editor, cx| editor.focus(window, cx));
        } else {
            self.pending_focus = Some(window.focused(cx));
        }
    }
    pub(crate) fn cancel_pending_focus(&mut self) {
        self.pending_focus = None;
    }

    /// Called only for a text replacement admitted by the policy owner.
    pub fn install_text(&mut self, text: String, window: &mut Window, cx: &mut Context<Self>) {
        self.invalidate_image();
        self.error = None;
        self.diagram_preview.invalidate();
        self.preview_source = None;
        match self.editor.clone() {
            Some(editor) => editor.update(cx, |state, cx| state.set_value(text, window, cx)),
            None => {
                let editor = cx.new(|cx| {
                    EditorState::new(window, cx)
                        .indent_guides(false)
                        .searchable(false)
                        .default_value(text)
                });
                self.subscription =
                    Some(
                        cx.subscribe_in(&editor, window, |this, _, event: &InputEvent, _, cx| {
                            if matches!(event, InputEvent::Change) {
                                this.diagram_preview.invalidate();
                                this.preview_source = None;
                                this.edit_revision = this.edit_revision.saturating_add(1);
                                this.observe_change(cx);
                                cx.notify();
                            }
                        }),
                    );
                self.search_bar = Some(cx.new(|cx| {
                    search::SearchBar::new(
                        editor.clone(),
                        self.panel_copy.search.clone(),
                        window,
                        cx,
                    )
                }));
                self.editor = Some(editor);
            }
        }
        self.apply_syntax(window, cx);
        if let Some(prior) = self.pending_focus.take()
            && window.focused(cx) == prior
        {
            self.focus(window, cx);
        }
        cx.notify();
    }

    /// Compare the rope in place rather than materializing on every edit.
    pub fn observe_change(&mut self, cx: &App) {
        let Some(editor) = self.editor.as_ref() else {
            return;
        };
        let text = editor.read(cx).text();
        let dirty = self
            .policy
            .read()
            .baseline
            .as_ref()
            .is_none_or(|baseline| *text != baseline.as_str());
        self.policy.observe_dirty(dirty, self.edit_revision);
    }

    pub fn changed_since_pending_save(&self, cx: &App) -> bool {
        let Some(editor) = self.editor.as_ref() else {
            return true;
        };
        self.policy
            .read()
            .pending_save
            .as_ref()
            .is_none_or(|pending| *editor.read(cx).text() != pending.as_str())
    }

    pub fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.command(FileIntent::Save, window, cx);
    }
}

impl gpui_kit::Render for RetainedEditor {
    fn render(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> impl gpui_kit::IntoElement {
        use gpui_kit::{
            Focusable as _, InteractiveElement as _, IntoElement as _, ParentElement as _,
            StatefulInteractiveElement as _, Styled as _, TestSupportExt as _,
            base::Disableable as _, component::Sizable as _,
        };
        use octarium_ui_theme::{self as theme, MaterialTokens};
        self.prepare_diagrams(window, cx);
        let tokens = MaterialTokens::current(cx);
        let read = self.policy.read();
        let status = match (&read.status, &self.image) {
            (crate::client::EditorStatus::Clean, Some(image::ImageState::Loading)) => {
                crate::client::EditorStatus::Loading
            }
            (crate::client::EditorStatus::Clean, Some(image::ImageState::Failed(detail))) => {
                crate::client::EditorStatus::Failed {
                    detail: detail.clone(),
                    dirty: false,
                }
            }
            _ => read.status.clone(),
        };
        let status = &status;
        let (color, background) = match status {
            crate::client::EditorStatus::Clean if self.image.is_some() => {
                (tokens.on_surface_variant, tokens.surface_container_high)
            }
            crate::client::EditorStatus::Clean => (tokens.success, tokens.surface_container_high),
            crate::client::EditorStatus::Dirty | crate::client::EditorStatus::Saving => {
                (tokens.primary, tokens.primary.alpha(0.12))
            }
            crate::client::EditorStatus::Conflict | crate::client::EditorStatus::Deleted { .. } => {
                (tokens.warning, tokens.warning_container)
            }
            crate::client::EditorStatus::Failed { .. }
            | crate::client::EditorStatus::Unsupported { .. } => {
                (tokens.error, tokens.error_container)
            }
            crate::client::EditorStatus::Loading => {
                (tokens.on_surface_variant, tokens.surface_container_high)
            }
        };
        let can_save = matches!(
            status,
            crate::client::EditorStatus::Dirty
                | crate::client::EditorStatus::Failed { dirty: true, .. }
        );
        let mut header = gpui_kit::div()
            .flex()
            .w_full()
            .min_w_0()
            .h(gpui_kit::px(40.))
            .flex_shrink_0()
            .items_center()
            .gap(theme::spacing::SM)
            .px(theme::spacing::MD)
            .bg(tokens.surface_container_low)
            .child(
                gpui_kit::div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(theme::typography::BODY_SMALL.size)
                    .text_color(tokens.on_surface)
                    .child(self.file_label.clone()),
            )
            .child(
                gpui_kit::div()
                    .text_color(tokens.warning)
                    .child(if read.dirty { "*" } else { "" }),
            )
            .child(
                gpui_kit::div()
                    .min_w_0()
                    .flex_shrink_0()
                    .rounded(theme::shape::BADGE)
                    .bg(background)
                    .px(theme::spacing::XS)
                    .py(gpui_kit::px(2.))
                    .text_size(theme::typography::LABEL_SMALL.size)
                    .text_color(color)
                    .child(
                        if self.image.is_some()
                            && matches!(status, crate::client::EditorStatus::Clean)
                        {
                            self.panel_copy.preview.clone()
                        } else {
                            (self.panel_copy.status)(status)
                        },
                    ),
            )
            .children(self.editor.as_ref().map(|_| {
                octarium_component::controls::icon_action(
                    "file-save",
                    gpui_kit::assets::IconName::Save,
                    self.panel_copy.save.clone(),
                )
                .small()
                .disabled(!can_save)
                .on_click(cx.listener(|this, _, window, cx| this.save(window, cx)))
            }));
        if self.editor.is_some()
            && let Some(control) = &self.language_control
        {
            header = header.child(
                gpui_kit::div()
                    .flex_shrink_0()
                    .rounded(theme::shape::CONTROL)
                    .hover(|this| this.bg(tokens.surface_container_high))
                    .child(
                        self.language_selector.render(
                            control,
                            self.applied_language
                                .as_deref()
                                .unwrap_or(&control.copy.plain),
                            window,
                            cx,
                        ),
                    ),
            );
        }
        if self.supports_preview() {
            header = header.child(
                octarium_component::controls::icon_action(
                    "file-toggle-preview",
                    if self.preview {
                        gpui_kit::assets::IconName::Code
                    } else {
                        gpui_kit::assets::IconName::Eye
                    },
                    if self.preview {
                        self.panel_copy.source.clone()
                    } else {
                        self.panel_copy.preview.clone()
                    },
                )
                .small()
                .disabled(self.editor.is_none())
                .on_click(cx.listener(|this, _, window, cx| {
                    this.toggle_preview(window, cx);
                })),
            );
        }
        let mut body = gpui_kit::div()
            .size_full()
            .min_w_0()
            .flex()
            .flex_col()
            .rounded_b(theme::shape::PANEL)
            .bg(tokens.surface)
            .text_color(tokens.on_surface)
            .on_action(
                cx.listener(|this, _: &gpui_kit::base::input::Search, window, cx| {
                    if !this.preview
                        && let Some(bar) = &this.search_bar
                    {
                        bar.update(cx, |bar, cx| bar.show(false, window, cx));
                    }
                }),
            )
            .on_action(
                cx.listener(|this, _: &gpui_kit::base::input::Replace, window, cx| {
                    if !this.preview
                        && let Some(bar) = &this.search_bar
                    {
                        bar.update(cx, |bar, cx| bar.show(true, window, cx));
                    }
                }),
            )
            .child(header);
        if !self.preview
            && let Some(bar) = &self.search_bar
        {
            body = body.child(bar.clone());
        }
        if let Some(image) = &self.image {
            body = body
                .track_focus(&self.preview_focus)
                .child(image.render(&self.file_label, &tokens));
        } else if self.preview {
            if let Some(editor) = &self.editor {
                let source = self
                    .preview_source
                    .get_or_insert_with(|| editor.read(cx).text().to_string().into())
                    .clone();
                body = body
                    .track_focus(&self.preview_focus)
                    .on_action(cx.listener(|this, _: &crate::SaveActiveFile, window, cx| {
                        this.save(window, cx)
                    }))
                    .child(
                        gpui_kit::div()
                            .id("file-preview")
                            .test_support()
                            .flex_1()
                            .min_h(gpui_kit::px(0.))
                            .overflow_y_scroll()
                            .track_scroll(&self.preview_scroll)
                            .p(theme::spacing::MD)
                            .child(theme::sizing::session_content_box().child(
                                if self.standalone_mermaid() {
                                    self.diagram_preview
                                        .prepared
                                        .render(&source)
                                        .into_any_element()
                                } else {
                                    octarium_ui_text::markdown::render_files_preview_shared(
                                        format!("file-preview-{}", cx.entity_id()),
                                        source,
                                        &tokens,
                                        theme::fonts::family(theme::fonts::FontTarget::File, cx),
                                        self.file_host.clone(),
                                        self.preview_scroll.clone(),
                                        self.diagram_preview.prepared.clone(),
                                    )
                                    .into_any_element()
                                },
                            )),
                    );
            }
        } else if let Some(editor) = self.editor.as_ref() {
            body =
                body.track_focus(&editor.focus_handle(cx))
                    .on_action(cx.listener(|this, _: &crate::SaveActiveFile, window, cx| {
                        this.save(window, cx)
                    }))
                    .child(
                        gpui_kit::div()
                            .flex_1()
                            .min_h(gpui_kit::px(0.))
                            .px(theme::shape::PANEL)
                            .child(
                                gpui_kit::component::input::Editor::new(editor)
                                    .appearance(false)
                                    .bg(tokens.surface)
                                    .h(gpui_kit::relative(1.)),
                            ),
                    );
        }
        if self.editor.is_none() && self.image.is_none() {
            let message = match status {
                crate::client::EditorStatus::Failed { detail, .. }
                | crate::client::EditorStatus::Unsupported { detail } => detail.clone(),
                _ => (self.panel_copy.status)(status),
            };
            body = body.child(
                gpui_kit::div()
                    .id("file-load-message")
                    .test_support()
                    .aria_label(message.clone())
                    .p_4()
                    .child(message),
            );
        }
        if let Some(error) = &self.error {
            body = body.child(
                gpui_kit::div()
                    .p_3()
                    .text_color(tokens.error)
                    .child(error.clone()),
            );
        }
        if let Some(diagnostic) = self.syntax_diagnostic() {
            body = body.child(
                gpui_kit::div()
                    .px(theme::spacing::MD)
                    .pb(theme::shape::PANEL)
                    .text_color(tokens.warning)
                    .child(diagnostic),
            );
        }
        body
    }
}
