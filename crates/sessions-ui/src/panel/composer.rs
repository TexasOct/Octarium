use super::layout;
use super::{
    Button, ComposerMode, Context, IconName, MaterialTokens, SessionResource, Textarea, Window,
    div, theme,
};
use super::{SessionNotice, SessionPanel};
use crate::i18n::message::{MessageId, UiText};
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::{Disableable as _, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::px;
use gpui_kit::{Focusable as _, IntoElement as _};
use gpui_kit::{InteractiveElement as _, ParentElement as _, Styled as _, TestSupportExt as _};
use minipi_ui::components::controls::icon_action;

/// Copied editor state for shell presentation and focus restoration.
pub struct ComposerSnapshot {
    pub identity: gpui_kit::EntityId,
    pub text: String,
    pub selection: std::ops::Range<usize>,
    pub cursor: usize,
}

/// Draft slot a composer writes into; payloads stay on the retained resource.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub(super) enum DraftSlot {
    Prompt,
    Steer,
    FollowUp,
}

pub(super) fn composer_spacing() -> gpui_kit::Div {
    div()
        .flex_shrink_0()
        .min_w_0()
        .px(layout::GUTTER)
        .pb(theme::spacing::MD)
}

/// The composer's input area, exposed directly on the stream surface instead of
/// nesting a container of its own: it draws one border and no fill. The radius is
/// `shape::ROW` (8 px): a 16 px corner arc reached to within two pixels of the
/// first text line, so the border curve cut across it.
/// `composer_spacing` still supplies the side insets that hold the composer and the
/// stream content on one reading column, and the input/toolbar padding below
/// (`layout::composer_input_padding` / `composer_toolbar_padding`) carries the
/// draft text and the controls to the shared text inset inside this frame.
pub(super) fn composer_input_frame(tokens: &MaterialTokens) -> gpui_kit::Div {
    // The same column the transcript's reading column uses, so the stream's
    // containing block and this frame are one pair of edges rather than two
    // expressions that have to agree.
    layout::column()
        .v_flex()
        .overflow_hidden()
        .rounded(theme::shape::ROW)
        .border_1()
        .border_color(tokens.outline_variant.alpha(0.65))
}

impl SessionPanel {
    /// Returns the retained composer focus handle for accessibility and shell
    /// keyboard routing. Callers use the panel's own focus method when making
    /// this handle active.
    pub fn composer_focus_handle(&self, cx: &gpui_kit::App) -> gpui_kit::FocusHandle {
        self.composer_state.composer.read(cx).focus_handle(cx)
    }

    /// Reads the current editor without changing its focus or retained identity.
    pub fn composer_snapshot(&self, cx: &gpui_kit::App) -> super::ComposerSnapshot {
        let composer = self.composer_state.composer.read(cx);
        super::ComposerSnapshot {
            identity: self.composer_state.composer.entity_id(),
            text: composer.value().to_string(),
            selection: composer.selected_range(),
            cursor: composer.cursor(),
        }
    }

    /// Draft slot the composer edits for this session.
    pub(super) fn draft_slot(resource: &SessionResource) -> DraftSlot {
        if !resource.uses_queue_drafts() {
            DraftSlot::Prompt
        } else {
            match resource.composer_mode() {
                ComposerMode::Steer => DraftSlot::Steer,
                ComposerMode::FollowUp => DraftSlot::FollowUp,
            }
        }
    }

    pub(super) fn draft_value(resource: &SessionResource, slot: DraftSlot) -> String {
        let drafts = resource.drafts();
        match slot {
            DraftSlot::Prompt => drafts.prompt.clone(),
            DraftSlot::Steer => drafts.steer.clone(),
            DraftSlot::FollowUp => drafts.follow_up.clone(),
        }
    }

    /// Flushes only input that changed since the last resource synchronization.
    /// The write deliberately does not notify other observers on every keystroke.
    pub(super) fn store_draft(&mut self, cx: &mut Context<Self>) -> bool {
        let value = self.composer_state.composer.read(cx).value().to_string();
        self.resource.update(cx, |resource, _| {
            self.composer_state
                .draft_binding
                .save(&value, resource.drafts_mut())
        })
    }

    pub(super) fn set_composer_value(
        &mut self,
        value: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.composer_state.composer.read(cx).value().as_ref() != value {
            self.composer_state
                .composer
                .update(cx, |composer, cx| composer.set_value(value, window, cx));
        }
    }

    /// Save the old slot before binding the textarea to the runtime's new slot.
    /// A pending user edit wins over an asynchronous update to the same slot.
    pub(super) fn load_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let slot = Self::draft_slot(self.resource.read(cx));
        let source = self.composer_state.draft_binding.slot();
        let editor = self.composer_state.composer.read(cx).value().to_string();
        let replacement = self.resource.update(cx, |resource, _| {
            self.composer_state
                .draft_binding
                .reconcile(slot, &editor, resource.drafts_mut())
        });
        if source != DraftSlot::Prompt
            && self.composer_state.draft_binding.slot() == DraftSlot::Prompt
        {
            self.transfer_pending_images(source);
        }
        if let Some(value) = replacement {
            self.set_composer_value(value, window, cx);
        }
    }

    /// Submits the composer prompt through the shell's command path.
    ///
    /// A refused prompt keeps the draft in both the composer and the resource,
    /// and surfaces the refusal instead of silently discarding the text.
    pub(crate) fn submit_draft(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.store_draft(cx);
        let submitted_slot = self.composer_state.draft_binding.slot();
        let prompt = self.composer_state.composer.read(cx).value().to_string();
        let images = self
            .resource
            .read(cx)
            .draft_images(submitted_slot.image_mode())
            .to_vec();
        if self.submit_native(&prompt, &images, window, cx) {
            return;
        }
        if self.composer_state.native_pending
            || self.queue_busy
            || self.attachments_loading()
            || (prompt.trim().is_empty() && images.is_empty())
        {
            return;
        }
        let connected = if images.is_empty() {
            self.submit_sink.is_some()
        } else {
            self.image_submit_sink.is_some()
        };
        if !connected {
            self.notice = Some(SessionNotice::warning(UiText::message(
                MessageId::SessionCommandDisconnected,
            )));
            cx.notify();
            return;
        }
        let accepted = if images.is_empty() {
            self.submit_sink.clone().expect("connected")(&self.session_id, prompt.clone(), cx)
        } else {
            self.image_submit_sink.clone().expect("connected")(
                &self.session_id,
                prompt.clone(),
                images.clone(),
                cx,
            )
        };
        if accepted {
            self.notice = None;
            self.resource.update(cx, |resource, _| {
                let drafts = resource.drafts_mut();
                drafts.replace_if_matches(
                    submitted_slot.image_mode(),
                    &prompt,
                    &images,
                    String::new(),
                    Vec::new(),
                );
            });
            let editor = self.composer_state.composer.read(cx).value().to_string();
            if let Some(value) =
                self.composer_state
                    .draft_binding
                    .accepted(submitted_slot, &prompt, &editor)
            {
                self.set_composer_value(value, window, cx);
            }
            self.load_draft(window, cx);
        } else {
            let editor = self.composer_state.composer.read(cx).value().to_string();
            let restored = self.resource.update(cx, |resource, _| {
                let drafts = resource.drafts_mut();
                self.composer_state.draft_binding.save(&editor, drafts);
                drafts.restore_payload(submitted_slot.image_mode(), prompt.clone(), images.clone());
                drafts.draft(submitted_slot.image_mode()).to_owned()
            });
            let value = self
                .composer_state
                .draft_binding
                .refused(submitted_slot, restored);
            self.set_composer_value(value, window, cx);
            self.load_draft(window, cx);
            self.notice = Some(SessionNotice::error(UiText::message(
                MessageId::SessionCommandRefused,
            )));
        }
        cx.notify();
    }

    pub(super) fn render_composer(
        &self,
        tokens: &MaterialTokens,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Div {
        let resource = self.resource.read(cx);
        // Transcript presentation can stream a background notification while
        // the parent is idle. Only runtime ownership authorizes Stop.
        let active_generation = resource.uses_queue_drafts();
        let attachments_loading = self.attachments_loading();
        let has_draft = attachments_loading
            || !self
                .composer_state
                .composer
                .read(cx)
                .value()
                .trim()
                .is_empty()
            || !resource
                .draft_images(self.composer_state.draft_binding.slot().image_mode())
                .is_empty();
        let send_enabled = has_draft && !attachments_loading;
        render_composer(
            ComposerRender {
                editor: &self.composer_state.composer,
                events: cx.weak_entity(),
                locale: &self.locale,
                active_generation,
                has_draft,
                send_enabled,
                queue_busy: self.queue_busy,
                completion: self.render_completion(tokens, cx).into_any_element(),
                queue: self.render_queue_cards(tokens, cx).into_any_element(),
                attachments: self
                    .render_attachments(tokens, cx)
                    .map(|view| view.into_any_element()),
                model: self.render_model_control(cx).into_any_element(),
                thinking: self.render_thinking_control(cx).into_any_element(),
                context: self.render_context_control(cx),
            },
            tokens,
            window,
            cx,
        )
    }
}

impl SessionPanel {
    pub(super) fn open_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::{
            AppContext as _,
            component::{
                WindowExt as _,
                input::{Input, InputState},
            },
        };
        if window.has_active_dialog(cx) {
            return;
        }
        let input = cx.new(|cx| {
            InputState::new(window, cx).default_value(
                self.resource
                    .read(cx)
                    .summary()
                    .name
                    .clone()
                    .unwrap_or_default(),
            )
        });
        let owner = cx.weak_entity();
        let focus = self.composer_focus_handle(cx);
        let input_focus = input.read(cx).focus_handle(cx);
        let locale = self.locale.clone();
        window.open_dialog(cx, move |dialog, window, cx| {
            let tokens = MaterialTokens::current(cx);
            let title = locale.text(MessageId::SessionRename);
            let label = locale.text(MessageId::SessionRenameName);
            let hint = locale.text(MessageId::SessionRenameHint);
            let save_label = locale.text(MessageId::SessionRenameSave);
            let cancel_label = locale.text(MessageId::SessionCancel);
            input.update(cx, |input, cx| {
                input.set_placeholder(
                    locale.text(MessageId::AppSessionNamePlaceholder),
                    window,
                    cx,
                );
            });
            let focused = input.read(cx).focus_handle(cx).is_focused(window);
            let input = input.clone();
            let input_for_dialog = input.clone();
            let owner = owner.clone();
            let focus = focus.clone();
            let save_focus = focus.clone();
            let cancel_focus = focus.clone();
            type SaveRename = std::rc::Rc<dyn Fn(&mut Window, &mut gpui_kit::App) -> bool>;
            let save: SaveRename = std::rc::Rc::new(move |_, cx| {
                let name = input.read(cx).value().trim().to_owned();
                if name.is_empty() {
                    return false;
                }
                owner
                    .update(cx, |panel, cx| {
                        let accepted = panel
                            .rename_sink
                            .as_ref()
                            .is_some_and(|sink| sink(&panel.session_id, name.clone(), cx));
                        if !accepted {
                            panel.notice = Some(SessionNotice::error(UiText::message(
                                MessageId::SessionCommandRefused,
                            )));
                            cx.notify();
                        }
                        accepted
                    })
                    .unwrap_or(false)
            });
            let keyboard_save = save.clone();
            let keyboard_focus = save_focus.clone();
            let confirm_save = save.clone();
            minipi_ui::components::dialog::surface(dialog, cx)
                .w(px(440.))
                .title(title)
                // Default confirmation uses the same validation as the input
                // and Save button, including refusal by the command owner.
                .on_ok(move |_, window, cx| confirm_save(window, cx))
                .on_close(move |_, window, cx| focus.focus(window, cx))
                .child(
                    div()
                        .v_flex()
                        .min_w_0()
                        .gap(px(8.))
                        .capture_action(move |action: &gpui_kit::base::input::Enter, window, cx| {
                            if !action.shift {
                                if keyboard_save(window, cx) {
                                    window.close_dialog(cx);
                                    keyboard_focus.focus(window, cx);
                                }
                                cx.stop_propagation();
                            }
                        })
                        .child(div().text_size(px(13.)).font_medium().child(label.clone()))
                        .child(
                            Input::new(&input_for_dialog)
                                .id("session-rename-input")
                                .accessibility_id("session-rename-input")
                                .aria_label(label)
                                .appearance(false)
                                .h(px(36.))
                                .rounded(theme::shape::CONTROL)
                                .border_1()
                                .border_color(if focused {
                                    tokens.primary
                                } else {
                                    tokens.outline_variant
                                })
                                .bg(tokens.surface_container)
                                .text_color(tokens.on_surface),
                        )
                        .child(
                            div()
                                .text_size(px(12.))
                                .line_height(px(18.))
                                .text_color(tokens.on_surface_variant)
                                .child(hint),
                        ),
                )
                .footer(
                    div()
                        .h_flex()
                        .w_full()
                        .justify_end()
                        .gap(px(8.))
                        .child(
                            Button::new("cancel-session-rename")
                                .ghost()
                                .label(cancel_label)
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    cancel_focus.focus(window, cx);
                                }),
                        )
                        .child(
                            Button::new("save-session-rename")
                                .primary()
                                .label(save_label)
                                .on_click(move |_, window, cx| {
                                    if save(window, cx) {
                                        window.close_dialog(cx);
                                        save_focus.focus(window, cx);
                                    }
                                }),
                        ),
                )
        });
        input_focus.focus(window, cx);
    }
}

/// Borrowed editor input and already-composed auxiliary controls. Event listeners
/// target the retained panel; submission keeps its single semantic owner.
struct ComposerRender<'a> {
    events: gpui_kit::WeakEntity<SessionPanel>,
    editor: &'a gpui_kit::Entity<super::TextareaState>,
    locale: &'a super::locale::SessionLocale,
    active_generation: bool,
    has_draft: bool,
    send_enabled: bool,
    queue_busy: bool,
    completion: gpui_kit::AnyElement,
    queue: gpui_kit::AnyElement,
    attachments: Option<gpui_kit::AnyElement>,
    model: gpui_kit::AnyElement,
    thinking: gpui_kit::AnyElement,
    context: gpui_kit::AnyElement,
}

fn render_composer(
    input: ComposerRender<'_>,
    tokens: &MaterialTokens,
    window: &Window,
    cx: &mut Context<SessionPanel>,
) -> gpui_kit::Div {
    let ComposerRender {
        events,
        editor,
        locale,
        active_generation,
        has_draft,
        send_enabled,
        queue_busy,
        completion,
        queue,
        attachments,
        model,
        thinking,
        context,
    } = input;
    let focus = tokens.focus;
    composer_spacing()
        .v_flex()
        .gap(theme::spacing::XS)
        .capture_key_down(
            cx.listener(|panel, event: &gpui_kit::KeyDownEvent, window, cx| {
                panel.completion_key(event, window, cx)
            }),
        )
        .capture_action(
            cx.listener(|panel, _: &gpui_kit::base::input::MoveUp, window, cx| {
                panel.completion_action("up", window, cx)
            }),
        )
        .capture_action(
            cx.listener(|panel, _: &gpui_kit::base::input::MoveDown, window, cx| {
                panel.completion_action("down", window, cx)
            }),
        )
        .capture_action(cx.listener(
            |panel, _: &gpui_kit::base::input::IndentInline, window, cx| {
                panel.completion_action("tab", window, cx)
            },
        ))
        .capture_action(
            cx.listener(|panel, _: &gpui_kit::base::input::Escape, window, cx| {
                panel.completion_action("escape", window, cx)
            }),
        )
        .capture_action(
            cx.listener(|panel, action: &gpui_kit::base::input::Enter, window, cx| {
                if !action.shift {
                    panel.completion_action("enter", window, cx);
                }
            }),
        )
        .child(completion)
        .child(queue)
        .child(
            composer_input_frame(tokens)
                .id("session-composer-column")
                .test_support()
                .on_drop::<gpui_kit::ExternalPaths>(
                    cx.listener(|panel, paths, _, cx| panel.drop_images(paths, cx)),
                )
                .drag_over::<gpui_kit::ExternalPaths>(move |style, _, _, _| {
                    style.border_color(focus)
                })
                .when(
                    editor
                        .read(cx)
                        .presentation()
                        .focus_handle()
                        .is_focused(window),
                    |frame| frame.border_color(tokens.focus),
                )
                .when_some(attachments, |frame, attachments| frame.child(attachments))
                .child(
                    // Observed so tests can measure the Kit input frame the
                    // production composer actually mounts. The wrapper is a
                    // plain full-width block, so it adds no layout of its own.
                    div()
                        .id("session-composer-input")
                        .test_support()
                        .capture_any_mouse_down(|_, window, cx| {
                            minipi_ui::components::selector::dismiss_before_input(window, cx);
                        })
                        .on_mouse_down(
                            gpui_kit::MouseButton::Left,
                            cx.listener(|panel, _, window, cx| {
                                panel
                                    .composer_state
                                    .composer
                                    .read(cx)
                                    .presentation()
                                    .focus_handle()
                                    .focus(window, cx);
                            }),
                        )
                        .w_full()
                        .min_w_0()
                        .child(
                            Textarea::new(editor)
                                .with_size(layout::COMPOSER_SIZE)
                                // Match wrapping and painted CoreText metrics,
                                // including after a live UI-font change.
                                .font_family(theme::fonts::reading_family(cx))
                                // Kit centers a content-sized editor in its
                                // minimum frame unless alignment is explicit.
                                .items_start()
                                .min_h(theme::sizing::TEXTAREA_HEIGHT)
                                .max_h(layout::COMPOSER_MAX_HEIGHT)
                                .w_full()
                                .min_w_0()
                                .pl(layout::composer_input_padding()
                                    + layout::COMPOSER_WRAP_RESERVE / 2.)
                                .pr((layout::composer_input_padding()
                                    - layout::COMPOSER_WRAP_RESERVE / 2.)
                                    .max(px(0.)))
                                .appearance(false)
                                .bordered(false)
                                .on_paste({
                                    let weak = events;
                                    move |item, _, cx| {
                                        weak.update(cx, |panel, cx| panel.paste_images(item, cx))
                                            .unwrap_or(false)
                                    }
                                })
                                .aria_label(locale.text(MessageId::SessionMessagePi)),
                        ),
                )
                .child(
                    div()
                        .h_flex()
                        .items_center()
                        .justify_between()
                        .flex_wrap()
                        .gap(theme::spacing::SM)
                        .px(layout::composer_toolbar_padding())
                        .pb(theme::spacing::SM)
                        .child(
                            div()
                                .h_flex()
                                .flex_1()
                                .min_w_0()
                                .flex_wrap()
                                .gap(theme::spacing::SM)
                                .child(
                                    icon_action(
                                        "session-attach-images",
                                        gpui_kit::assets::IconName::Paperclip,
                                        locale.text(MessageId::SessionAttachImages),
                                    )
                                    .small()
                                    .on_click(cx.listener(
                                        |panel, _, window, cx| {
                                            panel.composer_event(ComposerEvent::Attach, window, cx)
                                        },
                                    )),
                                )
                                .child(model)
                                .child(thinking)
                                .child(context),
                        )
                        .child(
                            div()
                                .h_flex()
                                .flex_shrink_0()
                                .gap(theme::spacing::SM)
                                .when(active_generation, |this| {
                                    this.child(
                                        Button::new("session-stop")
                                            .danger()
                                            .outline()
                                            .small()
                                            .icon(IconName::Close)
                                            .tooltip(locale.text(MessageId::SessionStop))
                                            .accessibility_label(
                                                locale.text(MessageId::SessionStopAccessibility),
                                            )
                                            .on_click(cx.listener(|panel, _, window, cx| {
                                                panel.composer_event(
                                                    ComposerEvent::Stop,
                                                    window,
                                                    cx,
                                                )
                                            })),
                                    )
                                })
                                .when(has_draft || !active_generation, |actions| {
                                    actions.child(
                                        Button::new("session-composer-send")
                                            .primary()
                                            .outline()
                                            .small()
                                            .icon(IconName::ArrowUp)
                                            .tooltip(locale.text(if active_generation {
                                                MessageId::SessionQueueAddHint
                                            } else {
                                                MessageId::SessionSendHint
                                            }))
                                            .accessibility_label(locale.text(
                                                if active_generation {
                                                    MessageId::SessionQueueAdd
                                                } else {
                                                    MessageId::SessionSendAccessibility
                                                },
                                            ))
                                            .disabled(!send_enabled || queue_busy)
                                            .on_click(cx.listener(|panel, _, window, cx| {
                                                panel.composer_event(
                                                    ComposerEvent::Submit,
                                                    window,
                                                    cx,
                                                )
                                            })),
                                    )
                                }),
                        ),
                ),
        )
}

/// User intents from the composer surface. Admission and draft mutation remain
/// with the retained panel rather than the borrowed render input.
enum ComposerEvent {
    Submit,
    Stop,
    Attach,
}

impl SessionPanel {
    fn composer_event(
        &mut self,
        event: ComposerEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        match event {
            ComposerEvent::Submit => self.submit_draft(window, cx),
            ComposerEvent::Stop => self.request_stop(cx),
            ComposerEvent::Attach => self.select_images(cx),
        }
    }
}
