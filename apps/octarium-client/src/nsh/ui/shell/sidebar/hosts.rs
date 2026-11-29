//! Window-local editor for secondary daemon registrations.
use std::sync::mpsc::{Receiver, TryRecvError};

use super::*;
use crate::{
    daemon::{ProfileCatalog, ProfileDraft, ProfileEndpoint, ProfileRecord},
    runtime::ProfileChange,
};
use nsh_core::keymap::When;
use octarium_ui_surface::dialog::{self, Action};
use octarium_ui_theme::style::space;

type Reply = Receiver<Result<ProfileCatalog, String>>;
type Locale = ReadSignal<Rc<RefCell<octarium_i18n::I18n>>>;

#[derive(Clone, PartialEq)]
enum Page {
    List,
    Add,
    Edit(ProfileRecord),
    Remove(ProfileRecord),
}

#[derive(Clone, Copy)]
pub(crate) struct HostManager {
    open: Signal<bool>,
    page: Signal<Page>,
    catalog: Signal<Option<ProfileCatalog>>,
    name: Signal<String>,
    address: Signal<String>,
    busy: Signal<bool>,
    error: Signal<Option<String>>,
    reply: Stored<RefCell<Option<Reply>>>,
}

impl HostManager {
    pub(crate) fn new() -> Self {
        Self {
            open: signal(false),
            page: signal(Page::List),
            catalog: signal(None),
            name: signal(String::new()),
            address: signal(String::new()),
            busy: signal(false),
            error: signal(None),
            reply: stored(RefCell::new(None)),
        }
    }

    pub(super) fn open(self) {
        self.open.set(true);
    }

    fn show(self, page: Page) {
        self.error.set(None);
        if let Page::Edit(record) = &page {
            self.name.set(record.configuration.label.clone());
            self.address
                .set(endpoint_text(&record.configuration.endpoint));
        } else {
            self.name.set(String::new());
            self.address.set(String::new());
        }
        self.page.set(page);
    }

    fn enqueue(self, request: Result<Reply, String>) {
        match request {
            Ok(reply) => {
                self.reply.with(|slot| *slot.borrow_mut() = Some(reply));
                self.busy.set(true);
                self.error.set(None);
            }
            Err(error) => self.error.set(Some(error)),
        }
    }

    fn reload(self, connection: &crate::runtime::Connection) {
        self.show(Page::List);
        self.catalog.set(None);
        self.enqueue(connection.load_daemon_profiles());
    }

    fn submit(self, connection: &crate::runtime::Connection, revision: u64, page: &Page) {
        if self.busy.get_untracked() {
            return;
        }
        let name = self.name.get_untracked();
        let address = self.address.get_untracked();
        let change = match page {
            Page::List => return,
            Page::Add => {
                ProfileDraft::from_url(name.trim(), address.trim()).map(ProfileChange::Add)
            }
            Page::Edit(record) => {
                let endpoint = &record.configuration.endpoint;
                if address_locked(record) || address.trim() == endpoint_text(endpoint) {
                    Ok(ProfileChange::Update(
                        record.id.clone(),
                        ProfileDraft {
                            label: name.trim().to_owned(),
                            endpoint: endpoint.clone(),
                        },
                    ))
                } else {
                    ProfileDraft::from_url(name.trim(), address.trim())
                        .map(|draft| ProfileChange::Update(record.id.clone(), draft))
                }
            }
            Page::Remove(record) => Ok(ProfileChange::Remove(record.id.clone())),
        };
        match change {
            Ok(change) => self.enqueue(connection.edit_daemon_profiles(revision, change)),
            Err(error) => self.error.set(Some(error.to_string())),
        }
    }

    fn poll(self, disconnected: impl FnOnce() -> String) {
        let result = self.reply.with(|slot| {
            let mut slot = slot.borrow_mut();
            let result = slot.as_ref()?.try_recv();
            if matches!(result, Err(TryRecvError::Empty)) {
                return None;
            }
            slot.take();
            Some(result)
        });
        if let Some(result) = result {
            self.busy.set(false);
            match result.unwrap_or_else(|_| Err(disconnected())) {
                Ok(catalog) => {
                    self.show(Page::List);
                    self.catalog.set(Some(catalog));
                }
                Err(error) => self.error.set(Some(error)),
            }
        }
    }
}

fn address_locked(record: &ProfileRecord) -> bool {
    record.expected_backend.is_some() || record.configuration.endpoint.is_unsupported()
}

fn endpoint_text(endpoint: &ProfileEndpoint) -> String {
    match endpoint {
        ProfileEndpoint::Unix { socket } => format!("unix://{}", socket.display()),
        ProfileEndpoint::Url { url } => url.clone(),
        ProfileEndpoint::Remote { host, port, .. }
            if host.contains(':') && !host.starts_with('[') =>
        {
            format!("tcp://[{host}]:{port}")
        }
        ProfileEndpoint::Remote { host, port, .. } => format!("tcp://{host}:{port}"),
    }
}

pub(crate) fn modal(state: ViewState, manager: HostManager, copy: Locale) -> impl IntoElement {
    let editor_blocked = state.composition_blocked();
    let name_composing = signal(false);
    let address_composing = signal(false);
    let composing = move || editor_blocked.get() || name_composing.get() || address_composing.get();
    let connection = state.connection.clone();
    let tr = move |id| copy.with(|i| i.borrow_mut().tr(id, &[]));
    if connection.is_some() {
        set_interval(std::time::Duration::from_millis(100), move || {
            manager.poll(|| tr(MessageId::NavigatorHostProfilesUnavailable));
        });
    }
    let scrim = octarium_ui_theme::occlusion::region(move || manager.open.get());
    let card = octarium_ui_theme::occlusion::region(move || manager.open.get());
    when(
        move || manager.open.get(),
        move || {
            let Some(connection) = connection.clone() else {
                return view().into_element();
            };
            name_composing.set(false);
            address_composing.set(false);
            manager.reload(&connection);
            let dismiss = move || {
                if !composing() && !manager.busy.get_untracked() {
                    manager.open.set(false);
                }
            };
            on_key_with(
                "escape",
                KeyOptions {
                    when: When::Always,
                    repeat: false,
                    pass_through: false,
                    ..Default::default()
                },
                move |_| dismiss(),
            );
            let close = element_ref();
            let focused = stored(std::cell::Cell::new(false));
            let reload = connection.clone();
            let page_title = move || {
                tr(match manager.page.get() {
                    Page::List => MessageId::NavigatorHostManage,
                    Page::Add => MessageId::NavigatorHostAdd,
                    Page::Edit(_) => MessageId::NavigatorHostEdit,
                    Page::Remove(_) => MessageId::NavigatorHostDelete,
                })
            };
            dialog::overlay(50)
            .test_id("host-manager")
            .label(move || SharedString::from(page_title()))
            .child(when(|| true, octarium_ui_theme::occlusion::modal))
            .child(dialog::backdrop().element_ref(&scrim).on_press(dismiss))
            .child(dialog::card(480.0).element_ref(&card)
                .on_layout(move |_: &Bounds<Points>| {
                    if !focused.with(|f| f.replace(true)) { close.focus(); }
                })
                .child(view().flex_row().flex_none().items_center().gap(px(space::SM))
                    .p(px(space::LG)).border_b(px(dimension::BORDER)).border_color(style::surface_border())
                    .child(dialog::heading("server", page_title).flex_1())
                    .child(dialog::close_button().element_ref(&close)
                        .accessibility_label(move || Some(tr(MessageId::NavigatorHostManagerClose).into()))
                        .disabled(move || manager.busy.get() || composing())
                        .on_press(dismiss)))
                .child(style::quiet_scroll().flex_shrink(1.0).min_h(px(0.0)).child(
                    view().flex_col().flex_none().p(px(space::LG)).gap(px(space::MD))
                    .child(when(move || manager.busy.get(), move || {
                        dialog::notice("loader-circle", move || tr(MessageId::NavigatorHostProfilesPending), ColorRole::Muted)
                    }))
                    .child(when(move || manager.error.get().is_some(), move || {
                        view().flex_col().gap(px(space::SM))
                            .child(dialog::notice("alert-circle", move || manager.error.get().unwrap_or_default(), ColorRole::Danger))
                            .child(dialog::actions().child(action(copy, MessageId::NavigatorHostProfilesReload, move || manager.busy.get() || composing(), {
                                let reload = reload.clone(); move || manager.reload(&reload)
                            })))
                    }))
                    .child(dynamic(move || {
                        let page = manager.page.get();
                        let body = view().flex_col().gap(px(space::MD)).w_full();
                        let Some(catalog) = manager.catalog.get() else { return body; };
                        let blocked = move || manager.busy.get() || composing();
                        match page {
                            Page::List => profile_list(body, &catalog, manager, copy, blocked),
                            Page::Add | Page::Edit(_) | Page::Remove(_) => {
                                let connection = connection.clone();
                                let revision = catalog.revision;
                                let (body, confirm) = match &page {
                                    Page::Remove(record) => (
                                        body.child(text(record.configuration.label.clone()).modern_type(typography::HEADING))
                                            .child(dialog::notice("alert-circle", move || tr(MessageId::NavigatorHostRemoveHint), ColorRole::Danger)),
                                        MessageId::NavigatorHostDelete,
                                    ),
                                    _ => {
                                        let locked = matches!(&page, Page::Edit(record) if address_locked(record));
                                        (body.child(field(copy, MessageId::NavigatorHostName, manager.name, name_composing, move || manager.busy.get()))
                                            .child(field(copy, MessageId::NavigatorHostAddress, manager.address, address_composing, move || locked || manager.busy.get()))
                                            .child(text(move || tr(if locked { MessageId::NavigatorHostAddressLocked } else { MessageId::NavigatorHostAddressHint }))
                                                .modern_secondary()), MessageId::SettingsSave)
                                    }
                                };
                                body.child(dialog::actions()
                                    .child(action(copy, MessageId::NavigatorCancel, blocked, move || manager.show(Page::List)))
                                    .child(action(copy, confirm, move || blocked() || (confirm == MessageId::SettingsSave && (manager.name.get().trim().is_empty() || manager.address.get().trim().is_empty())),
                                        move || manager.submit(&connection, revision, &page))))
                            }
                        }
                    })))))
            .into_element()
        },
    )
}

fn profile_list(
    body: View,
    catalog: &ProfileCatalog,
    manager: HostManager,
    copy: Locale,
    blocked: impl Fn() -> bool + Copy + 'static,
) -> View {
    body.child(if catalog.profiles.is_empty() {
        dialog::notice(
            "server",
            move || {
                copy.with(|i| {
                    i.borrow_mut()
                        .tr(MessageId::NavigatorHostProfilesEmpty, &[])
                })
            },
            ColorRole::Muted,
        )
        .into_element()
    } else {
        view()
            .flex_col()
            .gap(px(space::XS))
            .children(
                catalog
                    .profiles
                    .iter()
                    .map(|record| {
                        let edit = record.clone();
                        let remove = record.clone();
                        view()
                            .flex_col()
                            .gap(px(space::SM))
                            .p(px(space::MD))
                            .rounded(px(shape::CARD))
                            .bg(style::surface_tint())
                            .border(px(dimension::BORDER))
                            .border_color(style::surface_border())
                            .child(
                                view()
                                    .flex_col()
                                    .flex_1()
                                    .min_w(px(0.0))
                                    .child(
                                        text(record.configuration.label.clone())
                                            .modern_type(typography::PROJECT)
                                            .truncate(),
                                    )
                                    .child(
                                        text(endpoint_text(&record.configuration.endpoint))
                                            .modern_secondary()
                                            .truncate(),
                                    ),
                            )
                            .child(
                                dialog::actions()
                                    .child(action(
                                        copy,
                                        MessageId::NavigatorHostEdit,
                                        blocked,
                                        move || manager.show(Page::Edit(edit.clone())),
                                    ))
                                    .child(action(
                                        copy,
                                        MessageId::NavigatorHostDelete,
                                        blocked,
                                        move || manager.show(Page::Remove(remove.clone())),
                                    )),
                            )
                    })
                    .collect::<Vec<_>>(),
            )
            .into_element()
    })
    .child(dialog::actions().child(action(
        copy,
        MessageId::NavigatorHostAdd,
        blocked,
        move || manager.show(Page::Add),
    )))
}

fn field(
    copy: Locale,
    label: MessageId,
    value: Signal<String>,
    composing: Signal<bool>,
    disabled: impl Fn() -> bool + 'static,
) -> impl IntoElement {
    let title = move || copy.with(|i| i.borrow_mut().tr(label, &[]));
    view()
        .flex_col()
        .gap(px(space::XS))
        .child(text(title).modern_secondary())
        .child(
            dialog::field()
                .label(title)
                .value(move || value.get())
                .disabled(disabled)
                .on_composition_change(move |event: &Composition| composing.set(event.composing))
                .on_blur(move || composing.set(false))
                .on_change(move |s: &str| value.set(s.to_owned())),
        )
}

fn action(
    copy: Locale,
    label: MessageId,
    disabled: impl Fn() -> bool + 'static,
    press: impl Fn() + 'static,
) -> impl IntoElement {
    let title = move || copy.with(|i| i.borrow_mut().tr(label, &[]));
    let (icon, tone) = match label {
        MessageId::NavigatorHostAdd => ("plus", Action::Primary),
        MessageId::SettingsSave => ("check", Action::Primary),
        MessageId::NavigatorHostDelete => ("trash", Action::Danger),
        MessageId::NavigatorHostEdit => ("pencil", Action::Neutral),
        MessageId::NavigatorHostProfilesReload => ("refresh-cw", Action::Neutral),
        _ => ("close", Action::Neutral),
    };
    dialog::action(icon, tone)
        .accessibility_label(move || Some(title().into()))
        .disabled(disabled)
        .on_press(press)
        .child(text(title))
}
