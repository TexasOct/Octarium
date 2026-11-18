//! Native root composition. Feature state, navigation, editor and style have
//! distinct owners so existing ui-* renderers can replace these adapters in place.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_domain::settings::{
    fonts::FontTarget,
    locale::{LocalePreference, SupportedLocale},
};
use octarium_ui_settings::{preferences::Preferences, view::panel::SettingsPanel};
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space, typography};

use crate::nsh::{
    ui::{
        conversation::conversation,
        dock::pane::Pane,
        hosts::terminal as terminal_hosts,
        shell::{
            inspector,
            layout::{CompactPage, Layout},
            material, sidebar, titlebar,
        },
    },
    window::ViewState,
};

#[component]
pub fn App() -> impl IntoElement {
    // NSH's generated development host mounts the same component without the
    // executable's Root::tokens call. Keep both entry paths on the shared theme.
    nsh_core::element::set_tokens(style::tokens());
    let occlusion = octarium_ui_theme::occlusion::Occlusion::install();
    let local_ready = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
    let state = ViewState::new(local_ready.clone());
    provide_context(style::CompositionVisualPolicy(state.composition_blocked()));
    let pane = Pane::new(&state);
    let overlays = state.clone();
    let notifications = crate::nsh::ui::notifications::Notifications::new();
    provide_context(notifications);
    provide_context(octarium_ui_sessions::composer::view::ComposerFeedback(
        Rc::new(move |message, level| notifications.publish_at(message, level)),
    ));
    provide_context(octarium_ui_files::view::FilesFeedback(Rc::new(
        move |message, level| notifications.publish_at(message, level),
    )));
    provide_context(octarium_ui_settings::view::SettingsFeedback(Rc::new(
        move |message, level| {
            notifications.publish_at(octarium_i18n::message::UiText::verbatim(message), level)
        },
    )));
    provide_context(octarium_ui_subagents::view::SubagentsFeedback(Rc::new(
        move |message, level| {
            notifications.publish_at(octarium_i18n::message::UiText::verbatim(message), level)
        },
    )));
    provide_context(octarium_ui_terminal::view::TerminalFeedback(Rc::new(
        move |message, level| {
            notifications.publish_at(octarium_i18n::message::UiText::verbatim(message), level)
        },
    )));
    let errors = state.model;
    notifications.observe_error(move || errors.with(|m| m.error.clone()));
    // Retained browser failures belong to the one window-level notification
    // owner, not to a file pane that may remount or exist in multiple leaves.
    notifications.observe_error(move || errors.with(|m| m.files.error.clone()));
    let layout = Layout::new(&state, &pane);
    let layout_for_measure = layout.clone();
    let escape_layout = layout.clone();
    let escape_state = state.clone();
    effect(move || {
        if escape_layout.escape_enabled(&escape_state) {
            let layout = escape_layout.clone();
            let state = escape_state.clone();
            nsh_core::element::on_key_with(
                "escape",
                nsh_core::element::KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    repeat: false,
                    // This binding only exists for one dismissible overlay with
                    // clear IME/owner pins. Consume that Escape, as NSH 0.4 did;
                    // never let it also cancel a focused editor/terminal action.
                    pass_through: false,
                },
                move |_| layout.dismiss_overlay(&state),
            );
        }
    });
    // Settings owns selection and scheduling; the client only says how the one
    // preference store is reached.
    let directory = crate::preferences::client_directory();
    let local_directory = directory.clone();
    let preferences = Preferences::start_with_local(
        move || crate::preferences::load_local_preferences(&local_directory),
        crate::preferences::open_profile_preferences(crate::nsh::profile(), directory),
    );
    if let Ok(preferences) = &preferences {
        crate::nsh::retain_preference_shutdown(preferences.shutdown_handle());
        state.install_local_topology(preferences.local_state());
    } else {
        let tabs = state.clone();
        set_interval(std::time::Duration::from_millis(100), move || {
            tabs.reconcile_dock_tabs();
        });
    }
    let settings = SettingsPanel::new(preferences);
    style::install_preset(settings.theme_preset());
    crate::nsh::ui::fonts::inject(settings.clone());
    let preference = settings.locale_preference();
    let locale_connection = state.connection.clone();
    let i18n = signal_with(
        Rc::new(RefCell::new(octarium_i18n::I18n::new(
            SupportedLocale::default(),
        ))),
        SignalEquals::Never,
    );
    effect(move || {
        let locale = match preference.get() {
            Some(LocalePreference::Explicit(locale)) => locale,
            Some(LocalePreference::System) => {
                let languages =
                    nsh_platform_macos::objc2_foundation::NSLocale::preferredLanguages();
                let locale = languages
                    .iter()
                    .find_map(|language| SupportedLocale::from_candidate(&language.to_string()));
                locale.unwrap_or_default()
            }
            None => SupportedLocale::default(),
        };
        i18n.update(|i18n| i18n.borrow_mut().set_locale(locale));
        // Transcript rows retain projected strings, so the worker that owns
        // them reprojects after this switch instead of waiting for a cursor.
        if let Some(connection) = locale_connection.as_ref() {
            connection.set_locale(locale);
        }
    });
    let copy = i18n.read_only();
    state.attach_copy(copy);
    let syntax = crate::nsh::ui::settings_syntax::inject(settings.clone(), &state, copy);
    settings.set_copy(Rc::new(move |id, args| {
        let args = args
            .iter()
            .map(|(key, value)| (*key, octarium_i18n::message::UiValue::Text(value.clone())))
            .collect::<Vec<_>>();
        copy.with(|i18n| i18n.borrow_mut().tr(id, &args))
    }));
    let ready = settings.local_ready();
    let activate = settings.clone();
    effect(move || {
        if ready.get() {
            let activate = activate.clone();
            let local_ready = local_ready.clone();
            // Wait for the next answer commit, not just a timer/mailbox turn:
            // local effects and queued theme tokens must reach the surface first.
            nsh_core::element::after_answer(move || {
                activate.activate_preferences();
                local_ready.store(true, std::sync::atomic::Ordering::Release);
            });
        }
    });
    let settings_open = settings.is_open();
    bind_settings_navigation(&settings, &layout);
    let settings_lease = octarium_ui_theme::occlusion::Lease::new();
    effect(move || settings_lease.set(settings_open.get()));
    let focus_state = state.clone();
    let focus_layout = layout.clone();
    effect(move || {
        let blocked = occlusion.blocked()
            || settings_open.get()
            || focus_layout.focus_overlay_open()
            || focus_state
                .closes
                .with(|q| q.unavailable || !q.requests.is_empty())
            || focus_state
                .terminal_projection
                .with(|p| p.values().any(|p| p.actions.confirmation_open.get()));
        focus_state.terminal_focus_blocked.set(blocked);
        if blocked {
            focus_state.terminal_focus_request.set(None);
        }
    });
    let close_state = state.clone();
    effect(move || {
        if !settings_open.get()
            && !close_state.navigation_blocked()
            && close_state
                .closes
                .with(|q| q.requests.is_empty() && !q.unavailable)
        {
            let state = close_state.clone();
            nsh_core::element::on_key_with(
                "mod+w",
                nsh_core::element::KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    repeat: false,
                    pass_through: false,
                },
                move |_| {
                    let pane = Pane::new(&state.active());
                    if let Some(item) = pane.selected().get_untracked() {
                        pane.close(&item);
                    } else {
                        pane.close_leaf();
                    }
                },
            );
        }
    });
    let ui_family = settings.font_family(FontTarget::Ui);
    let native_ui_family = settings.resolved_ui_font_family();
    let file_family = settings.font_family(FontTarget::File);
    let terminal_family = settings.font_family(FontTarget::Terminal);
    let gap = layout.gap;
    view()
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .bg(nsh_core::element::AdaptiveColor::TRANSPARENT)
        .text_color(style::color(ColorRole::Text))
        .modern_type(typography::UI)
        .font_family(move || ui_family.get())
        .p_safe_area()
        .child(material::mount(settings.material_preferences()))
        .child(
            view()
                .flex_1()
                .min_w(px(0.0))
                .min_h(px(0.0))
                .on_layout(move |bounds: &Bounds<Points>| layout_for_measure.measured(bounds))
                .child(titlebar::titlebar(
                    state.clone(),
                    layout.clone(),
                    settings.clone(),
                    copy,
                ))
                .child({
                    let panel_layout = layout.clone();
                    let panel_state = state;
                    let compact = panel_layout.compact;
                    let navigation_visible = panel_layout.navigation_visible;
                    let navigation_width = panel_layout.navigation_width;
                    // Sidebar and WorkspaceArea are siblings. WorkspaceArea owns
                    // the shared workspace frame; overlays restyle the same nodes.
                    view()
                        .relative()
                        .flex_row()
                        .flex_1()
                        .min_w(px(0.0))
                        .min_h(px(0.0))
                        .child(
                            view()
                                .relative()
                                .flex_col()
                                .flex_none()
                                .w(move || px(navigation_width.get()))
                                .h_full()
                                .min_h(px(0.0))
                                .style_when(
                                    move || compact.get(),
                                    |s| {
                                        s.absolute()
                                            .top(px(0.0))
                                            .bottom(px(0.0))
                                            .left(px(0.0))
                                            .z_index(3)
                                            .bg(style::color(ColorRole::Inset))
                                            .border_r(px(dimension::BORDER))
                                            .border_color(style::color(ColorRole::InputBorder))
                                    },
                                )
                                .style_when(
                                    move || !settings_open.get() || !navigation_visible.get(),
                                    |s| s.hidden(),
                                )
                                .child(settings.sidebar())
                                .child(panel_layout.drawer_handle(
                                    crate::nsh::ui::shell::layout::Drawer::Navigation,
                                    panel_state.clone(),
                                    copy,
                                )),
                        )
                        .child(
                            view()
                                .flex_1()
                                .min_w(px(0.0))
                                .min_h(px(0.0))
                                .p(move || px(gap.get()))
                                .style_when(move || !settings_open.get(), |s| s.hidden())
                                .child(settings.page()),
                        )
                        .child(
                            view()
                                .flex_col()
                                .flex_none()
                                .h_full()
                                .style_when(move || settings_open.get(), |s| s.hidden())
                                .child(sidebar::navigation(
                                    panel_state.clone(),
                                    layout.clone(),
                                    settings_open,
                                    copy,
                                )),
                        )
                        .child(workspace_landing(
                            panel_state.clone(),
                            panel_layout.clone(),
                            settings_open,
                            copy,
                        ))
                        // Sessions list intentionally unmounted: no column or
                        // list-data projection is part of the message window.
                        .child(
                            workspace_area(&panel_state, &panel_layout, settings_open).child({
                                let syntax = syntax.clone();
                                workspace_frame_scoped(compact, move || {
                                    let state = panel_state.clone();
                                    let layout = panel_layout.clone();
                                    let syntax = syntax.clone();
                                    when(
                                        || true,
                                        move || {
                                            vec![
                                                workspace_tiles(
                                                    state.clone(),
                                                    layout.clone(),
                                                    native_ui_family,
                                                    file_family,
                                                    terminal_family,
                                                    copy,
                                                    syntax.clone(),
                                                )
                                                .into_element(),
                                                workspace_inspector(
                                                    state.clone(),
                                                    layout.clone(),
                                                    copy,
                                                )
                                                .child(files(state.clone(), layout.clone(), copy))
                                                .child(subagents(
                                                    state.clone(),
                                                    layout.clone(),
                                                    copy,
                                                ))
                                                .child(git(state.clone(), layout.clone(), copy))
                                                .into_element(),
                                            ]
                                        },
                                    )
                                    .into_element()
                                })
                            }),
                        )
                }),
        )
        .child(crate::nsh::ui::dock::confirmation::close(overlays, copy))
        .child(notifications.host(copy))
}

/// Explicit directory activation dismisses the compact drawer, including a
/// repeated activation. Scrollspy and resizing do not issue this request.
fn bind_settings_navigation(settings: &SettingsPanel, layout: &Layout) {
    let requests = settings.navigation_requests();
    let compact = layout.compact;
    let overlay = layout.navigation_overlay_open;
    let previous = std::cell::Cell::new(requests.get_untracked());
    effect(move || {
        let revision = requests.get();
        if revision != previous.replace(revision) && compact.get_untracked() {
            overlay.set(false);
        }
    });
}

fn workspace_landing(
    state: ViewState,
    layout: Layout,
    settings_open: Signal<bool>,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    use octarium_i18n::message::MessageId;
    let model = state.model;
    let add = state.clone();
    let select = state.clone();
    let tr = move |id| copy.with(|i18n| i18n.borrow_mut().tr(id, &[]));
    view()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .flex_col()
        .items_center()
        .justify_center()
        .p(px(space::XL))
        .style_when(
            move || settings_open.get() || model.with(|m| m.selected.is_some()),
            |s| s.hidden(),
        )
        .child(
            view()
                .flex_col()
                .w_full()
                .max_w(px(dimension::READING_MAX))
                .gap(px(space::MD))
                .child(text(move || tr(MessageId::ShellNoWorkspace)).modern_type(typography::UI))
                .child(text(move || tr(MessageId::ShellNoWorkspaceDetail)).modern_secondary())
                .child(each(
                    move || model.with(|m| m.workspaces.clone()),
                    |row| row.key.clone(),
                    move |row, _| {
                        let select = select.clone();
                        let workspace_layout = layout.clone();
                        style::label_action("folder")
                            .on_press(move || {
                                select.select_workspace(row.get_untracked().key);
                                workspace_layout.open_session(&select);
                            })
                            .child(text(move || row.get().title))
                    },
                ))
                .child(
                    style::label_action("plus")
                        .on_press(move || {
                            add.add_project(
                                tr(MessageId::NavigatorAddProjectFolder),
                                tr(MessageId::NavigatorAddProject),
                            )
                        })
                        .child(text(move || tr(MessageId::NavigatorAddProject))),
                ),
        )
}

/// Equality-filter the shell visibility facts before they reach native ancestor
/// styles. A draft edit publishes the model, not a new workspace appearance.
fn workspace_area(state: &ViewState, layout: &Layout, settings_open: Signal<bool>) -> View {
    let model = state.model;
    let no_workspace = computed(move || model.with(|m| m.selected.is_none()));
    let gap = layout.gap;
    view()
        .relative()
        .flex_row()
        .style_when(
            move || settings_open.get() || no_workspace.get(),
            |s| s.hidden(),
        )
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .px(move || px(gap.get()))
        .py(move || px(gap.get()))
}

fn workspace_inspector(
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> View {
    let model = state.model;
    let opening = computed(move || {
        model.with(|m| matches!(m.status, crate::nsh::model::Status::OpeningWorkspace))
    });
    inspector::inspector(state, layout, copy).style_when(move || opening.get(), |s| s.hidden())
}

/// One border and unchanged outer radius for the tiles and docked inspector.
/// All retained native bodies are descendants, so this clips their outer corners too.
fn workspace_frame(compact: Memo<bool>) -> View {
    view()
        .relative()
        .flex_row()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .modern_card()
        .style_when(
            move || compact.get(),
            |s| s.rounded(px(0.0)).border(px(0.0)),
        )
}

fn workspace_frame_scoped(compact: Memo<bool>, child: impl Fn() -> AnyElement + 'static) -> View {
    let frame = element_ref();
    workspace_frame(compact)
        .element_ref(&frame)
        .child(octarium_ui_theme::native::clip_scope(
            frame,
            move || {
                if compact.get() {
                    0.0
                } else {
                    style::shape::CARD
                }
            },
            child,
        ))
}

/// One permanent relative parent; splitting never reparents a native editor.
fn workspace_tiles(
    state: ViewState,
    layout: Layout,
    ui_family: Memo<Option<String>>,
    file_family: Memo<String>,
    terminal_family: Memo<String>,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
    syntax: Option<octarium_ui_syntax::service::SyntaxService>,
) -> impl IntoElement {
    use crate::nsh::ui::dock::projection as tiles;
    let size = signal((0.0, 0.0));
    // Internal seams reserve only the divider stroke, not the shell's outer inset.
    let gap = computed(|| dimension::BORDER);
    let projection = tiles::projection(state.clone(), size, gap, dimension::SPLIT_PANE_MIN);
    let card_layout = layout.clone();
    let drag_root = element_ref();
    let mut root = view()
        .element_ref(&drag_root)
        .relative()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .on_layout(move |bounds: &Bounds<Points>| {
            size.set((bounds.size.width.0, bounds.size.height.0))
        })
        .child(tiles::retained(state.clone(), projection, move |leaf| {
            let pane = Pane::new(&leaf);
            pane_card(leaf, card_layout.clone(), pane, ui_family, copy).into_element()
        }));
    root = root.child(crate::nsh::ui::hosts::file::retained(
        state.clone(),
        projection,
        file_family,
        copy,
        syntax,
    ));
    root = root.child(terminal_hosts::retained(
        state.clone(),
        projection,
        terminal_family,
        copy,
    ));
    let host_state = state.clone();
    let host_layout = layout.clone();
    let retained = state.clone();
    root = root.child(crate::nsh::ui::hosts::session::readings(
        retained,
        move |hosts| {
            let placement_state = host_state.clone();
            let leaf = computed(move || {
                hosts.with(|hosts| {
                    hosts
                        .iter()
                        .find_map(|host| placement_state.host_leaf(&host.id))
                })
            });
            let rect = computed(move || {
                let leaf = leaf.get()?;
                projection.with(|p| {
                    p.leaves
                        .iter()
                        .find(|(known, _)| *known == leaf)
                        .map(|(_, rect)| *rect)
                })
            });
            let reading_state = host_state.clone();
            let reading_visible = computed(move || {
                let Some(leaf) = leaf.get() else {
                    return false;
                };
                let owner = reading_state.for_leaf(leaf.0);
                rect.get().is_some()
                    && owner.session_surface.get()
                    && owner.selected_host().is_some_and(|selected| {
                        hosts.with(|hosts| hosts.iter().any(|host| host.id == selected.id))
                    })
            });
            let visible = computed(move || {
                rect.get().is_some()
                    && (reading_visible.get()
                        || hosts
                            .with(|hosts| hosts.iter().any(|host| host.composer.composing().get())))
            });
            let mut layout = host_layout.clone();
            layout.conversation_visible = visible;
            let focus = element_ref();
            let focus_state = host_state.clone();
            focus.on_focus_in(move || {
                if let Some(host) = hosts.with_untracked(|hosts| {
                    hosts
                        .iter()
                        .find(|host| focus_state.can_focus_host(host))
                        .cloned()
                }) {
                    focus_state.focus_host(&host);
                }
            });
            let clip_state = host_state.clone();
            view()
                .element_ref(&focus)
                .absolute()
                .z_index(1)
                .min_w(px(0.0))
                .min_h(px(0.0))
                .overflow_hidden()
                .left(move || px(rect.get().unwrap_or_default().x))
                .top(move || px(rect.get().unwrap_or_default().y + dimension::PANE_HEADER))
                .w(move || px(rect.get().unwrap_or_default().width))
                .h(move || {
                    px((rect.get().unwrap_or_default().height - dimension::PANE_HEADER).max(0.0))
                })
                .style_when(move || !visible.get(), |s| s.hidden())
                .child(octarium_ui_theme::native::clip_scope(
                    focus,
                    || 0.0,
                    move || {
                        crate::nsh::ui::conversation::conversation_reading(
                            clip_state.clone(),
                            layout.clone(),
                            reading_visible,
                            hosts,
                            true,
                            ui_family,
                            copy,
                        )
                        .into_element()
                    },
                ))
                .into_element()
        },
    ));
    root.child(tiles::handles(state.clone(), projection, gap, copy))
        .child(crate::nsh::window::drag::overlay(
            state,
            drag_root,
            projection,
            gap,
            size.read_only(),
        ))
}

/// Leaf-local headers and honest empty states; native bodies are flat siblings.
fn pane_card(
    state: ViewState,
    layout: Layout,
    pane: Pane,
    ui_family: Memo<Option<String>>,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    let focus = element_ref();
    let activate = state.clone();
    state.leaf_focus.update(|refs| {
        refs.insert(state.leaf_id(), focus);
    });
    focus.on_focus_in(move || activate.activate());
    let layout = layout.for_pane(&state, &pane);
    let back_layout = layout.clone();
    let back_state = state.clone();
    let back_copy = copy.clone();
    view()
        .focusable(true)
        .element_ref(&focus)
        .flex_col()
        .flex_1()
        .min_w(px(0.0))
        .min_h(px(0.0))
        .h_full()
        .bg(style::color(ColorRole::Pane))
        .overflow_hidden()
        .child(
            view()
                .flex_row()
                .items_center()
                .w_full()
                .flex_none()
                .child(when(
                    move || {
                        back_layout.compact.get()
                            && back_layout.compact_page.get() == CompactPage::Session
                    },
                    move || {
                        let state = back_state.clone();
                        let disabled = state.clone();
                        let layout = back_layout.clone();
                        style::icon_action("chevron-left")
                            .accessibility_label(move || {
                                Some(
                                    back_copy
                                        .with(|i18n| {
                                            i18n.borrow_mut().tr(
                                                octarium_i18n::message::MessageId::ShellBack,
                                                &[],
                                            )
                                        })
                                        .into(),
                                )
                            })
                            .disabled(move || disabled.navigation_blocked())
                            .on_press(move || layout.back(&state))
                    },
                ))
                .child(
                    view()
                        .flex_1()
                        .min_w(px(0.0))
                        .child(crate::nsh::ui::dock::tabs::tabs(
                            state.clone(),
                            layout.clone(),
                            pane,
                            copy,
                        )),
                ),
        )
        .child({
            let selected = state.clone();
            view()
                .flex_1()
                .min_h(px(0.0))
                .style_when(move || selected.selected_host().is_some(), |s| s.hidden())
                .child(conversation(
                    state,
                    layout,
                    computed(|| false),
                    None,
                    ui_family,
                    copy,
                ))
        })
}

/// Mount the Subagents pane with the selected session's exact scope. The
/// pane reads observed facts only; Inspect goes to the worker's request owner.
fn subagents(
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    use octarium_ui_subagents::view::{Inspect, Scope, Source, subagents_panel_localized};

    let model = state.model;
    let selected = state.active_session();
    let source = computed(move || {
        let selected = selected.get();
        model.with(|model| {
            let row = model
                .sessions
                .iter()
                .find(|row| Some(&row.key) == selected.as_ref())?;
            Some(Source {
                scope: Scope {
                    request: model.request,
                    runtime: row.generation,
                    service: model.service.clone(),
                    session: row.key.clone(),
                    incarnation: row.incarnation,
                },
                view: row.subagents.clone(),
                connected: model.connected,
            })
        })
    });
    let composing = state.composition_blocked();
    let connection = state.connection.clone();
    let inspect: Inspect = Rc::new(move |request, intent| {
        connection
            .as_ref()
            .ok_or_else(|| "Connection unavailable; no inspection queued.".to_owned())
            .and_then(|connection| connection.sessions().inspect_child(request, intent))
    });
    subagents_panel_localized(source, layout.subagents_visible, composing, inspect, copy)
}

/// Mount the Files tree. Opening a file is App navigation: it refuses during
/// composition, hands the file to the selected workspace's editor and shows
/// the retained file destination.
fn files(
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    use octarium_i18n::message::{MessageId, UiText};
    use octarium_ui_files::view::files::{Open, Submit, files_panel};

    let connection = state.connection.clone();
    let submit: Submit = Rc::new(move |intent| {
        connection
            .as_ref()
            .ok_or_else(|| UiText::message(MessageId::ShellFilesUnavailable))?
            .files(intent)
            .map_err(UiText::verbatim)
    });
    let open: Open = state.files_open_callback();
    files_panel(state.model, submit, open, layout.files_visible, copy)
}

/// Mount the read-only Git pane; reads are refused while any retained editor
/// or composer holds a composition.
fn git(
    state: ViewState,
    layout: Layout,
    copy: ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>,
) -> impl IntoElement {
    use octarium_ui_files::view::git::{Submit, git_panel_localized};

    let connection = state.connection.clone();
    let admit: Submit = Rc::new(move |intent| {
        connection
            .as_ref()
            .ok_or_else(|| "Git connection unavailable".to_owned())
            .and_then(|connection| connection.git_intent(intent))
    });
    let blocked = state.composition_blocked();
    git_panel_localized(state.model, admit, blocked, layout.git_visible, copy)
}

#[cfg(test)]
mod tests;
