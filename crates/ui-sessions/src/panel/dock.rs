//! Dock identity, activation and title/menu presentation for one session tab.
use gpui_kit::{
    App, Context, EventEmitter, FocusHandle, Focusable, InteractiveElement as _, IntoElement,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window,
    component::{
        Sizable as _, StyledExt as _,
        button::ButtonVariants as _,
        dock::{BasePanel, Panel, PanelEvent, PanelState},
    },
    div,
    prelude::FluentBuilder as _,
};
use octarium_ui_framework::encode_panel_state;

use super::SessionPanel;
use crate::{
    domain::workspace::{SESSION_PANEL_NAME, WorkspacePanelPayload},
    i18n::message::{MessageId, UiText},
    theme::{self, MaterialTokens},
};

/// A dock adapter for one open session; the resource owns the model.
pub(super) struct FallbackTitle {
    source: std::sync::Arc<str>,
    plain: SharedString,
    marked: SharedString,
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
            self.pending_settings = None;
            self.model_picker
                .update(cx, |picker, cx| picker.close(window, cx));
            self.thinking_picker
                .update(cx, |picker, cx| picker.close(window, cx));
            self.options_picker
                .update(cx, |picker, cx| picker.close(window, cx));
        }
        self.transcript.mount_revision += 1;
        self.transcript.geometry.borrow_mut().clear();
        self.resource.update(cx, |resource, cx| {
            resource.set_active(active);
            cx.notify();
        });
        if active {
            self.load_draft(window, cx);
            // Drop any pending reclaim: reactivation keeps the warm caches.
            self.cold_reclaim = None;
            // A cold panel rebuilds from the retained snapshot, then restores the
            // position captured before its caches were released.
            self.sync_rows(cx);
            self.transcript.restore_cold_anchor(cx);
        } else {
            self.schedule_cold_reclaim(cx);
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

    pub(super) fn open_rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        use gpui_kit::{
            AppContext as _,
            component::{WindowExt as _, input::InputState},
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
                            panel.set_notice(
                                Some(super::notices::SessionNotice::error(UiText::message(
                                    MessageId::SessionCommandRefused,
                                ))),
                                cx,
                            );
                        }
                        accepted
                    })
                    .unwrap_or(false)
            });
            let keyboard_save = save.clone();
            let keyboard_focus = save_focus.clone();
            let confirm_save = save.clone();
            octarium_component::dialog::surface(dialog, cx)
                .w(window.rem_size() * 27.5)
                .title(title)
                // Default confirmation uses the same validation as the input
                // and Save button, including refusal by the command owner.
                .on_ok(move |_, window, cx| confirm_save(window, cx))
                .on_close(move |_, window, cx| focus.focus(window, cx))
                .child(
                    div()
                        .v_flex()
                        .min_w_0()
                        .gap_2()
                        .capture_action(move |action: &gpui_kit::base::input::Enter, window, cx| {
                            if !action.shift {
                                if keyboard_save(window, cx) {
                                    window.close_dialog(cx);
                                    keyboard_focus.focus(window, cx);
                                }
                                cx.stop_propagation();
                            }
                        })
                        .child(
                            div()
                                .text_size(theme::typography::INTERFACE_PRIMARY.size)
                                .line_height(theme::typography::INTERFACE_PRIMARY.line_height)
                                .font_medium()
                                .child(label.clone()),
                        )
                        .child(
                            octarium_component::input::input(&input_for_dialog)
                                .id("session-rename-input")
                                .accessibility_id("session-rename-input")
                                .aria_label(label)
                                .large()
                                .border_color(tokens.outline_variant)
                                .bg(tokens.surface_container),
                        )
                        .child(
                            div()
                                .text_size(theme::typography::INTERFACE_SECONDARY.size)
                                .line_height(theme::typography::INTERFACE_SECONDARY.line_height)
                                .text_color(tokens.on_surface_variant)
                                .child(hint),
                        ),
                )
                .footer(
                    octarium_component::dialog::actions()
                        .items_center()
                        .w_full()
                        .child(
                            octarium_component::controls::button("cancel-session-rename")
                                .ghost()
                                .label(cancel_label)
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    cancel_focus.focus(window, cx);
                                }),
                        )
                        .child(
                            octarium_component::controls::button("save-session-rename")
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
                        octarium_component::overlay::tooltip(text.clone()).build(window, cx)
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
