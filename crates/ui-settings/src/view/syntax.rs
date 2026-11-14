//! Syntax light/dark theme category. The persisted IDs use the neutral syntax
//! preference and the existing coalesced writer; the available catalog, resource
//! status and the admitted resource operations are injected by the syntax resource
//! owner. Without that injection this view shows only the stored IDs, never a
//! fabricated list of selectable resources.
use std::{future::Future, pin::Pin, rc::Rc};

use nsh_core::prelude::*;
use octarium_domain::settings::syntax::SyntaxThemePreferences;
use octarium_ui_theme::style::{self, ColorRole, ModernStyled, dimension, space};

use super::{
    copy::{Copy, MessageId as T},
    panel::{self, Feedback, SettingsPanel},
};

/// One accepted theme, mirrored from the resource owner's catalog entry.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyntaxThemeOption {
    pub id: String,
    pub name: String,
}

/// The resource owner's accepted catalog and revisions. Diagnostics are shown
/// verbatim: a failed candidate is never presented as an available resource.
/// A catalog is always produced by an owner, so it has no default: an empty
/// catalog would otherwise look like a real publication.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyntaxCatalogView {
    /// The resource owner that produced this catalog. Ordinary refreshes keep the
    /// same token; a different token is a new owner and cannot confirm the previous
    /// owner's pending request.
    pub owner: SyntaxOwner,
    pub themes: Vec<SyntaxThemeOption>,
    pub syntax_revision: u64,
    pub theme_revision: u64,
    pub diagnostics: Vec<String>,
}

/// Identity of one resource operation the owner admitted. It is the owner's own
/// request id carried as an opaque token, so Settings never depends on a worker
/// type and the owner can correlate its service request with this view.
/// Identity of the resource owner instance. It is an explicit token, not a
/// counter: re-attaching a refreshed catalog from the same owner keeps it, so an
/// ordinary refresh never resets in-flight state.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyntaxOwner(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct SyntaxRequest(pub u64);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum SyntaxOperationKind {
    Reload,
    Import,
}

impl SyntaxOperationKind {
    fn label(self, copy: Copy) -> String {
        copy.text(match self {
            Self::Reload => T::SettingsSyntaxReload,
            Self::Import => T::SettingsSyntaxImport,
        })
    }
}

/// Owner-published lifecycle of one admitted request. `Pending` must only be
/// published for a request that was actually admitted; a refused or never-started
/// operation is reported through [`SyntaxActions`] returning `Err`.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum SyntaxOperationState {
    Pending,
    Completed {
        diagnostics: Vec<String>,
    },
    Rejected {
        error: String,
    },
    /// The owner stopped without a receipt. The mutation may have happened;
    /// neither success nor rejection is known, and it must not be replayed.
    Unconfirmed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SyntaxOperation {
    pub owner: SyntaxOwner,
    pub request: SyntaxRequest,
    pub kind: SyntaxOperationKind,
    pub state: SyntaxOperationState,
}

/// Import picking can finish without admitting an operation: `Ok(None)` is
/// cancellation, not success or failure. The client owns picking and worker IO.
pub type SyntaxImport =
    Rc<dyn Fn() -> Pin<Box<dyn Future<Output = Result<Option<SyntaxRequest>, String>>>>>;

/// Non-blocking admission on the resource owner's side. Every admitted request
/// must receive an exact terminal publication; a refusal never invents one.
#[derive(Clone)]
pub struct SyntaxActions {
    pub reload: Rc<dyn Fn() -> Result<SyntaxRequest, String>>,
    pub import: Option<SyntaxImport>,
}

/// Client-owned renderer. The component supplies the light/dark side, not a
/// fabricated syntax catalog or a second parser.
pub type SyntaxPreview = Rc<dyn Fn(bool) -> AnyElement>;

/// One resource operation this view admitted, kept until its own terminal state.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
enum LocalOperation {
    #[default]
    Idle,
    /// The owner refused before anything started, or no owner is attached.
    NotStarted {
        kind: SyntaxOperationKind,
        error: String,
    },
    /// Admitted by the owner. `running` records that the owner reported this
    /// request as in progress; a terminal publication has not matched yet.
    Admitted {
        owner: SyntaxOwner,
        kind: SyntaxOperationKind,
        request: SyntaxRequest,
        running: bool,
    },
    /// The owner's terminal state, kept here so a later foreign publication cannot
    /// rewind it.
    Completed {
        owner: SyntaxOwner,
        kind: SyntaxOperationKind,
        request: SyntaxRequest,
        diagnostics: Vec<String>,
    },
    Rejected {
        owner: SyntaxOwner,
        kind: SyntaxOperationKind,
        request: SyntaxRequest,
        error: String,
    },
    Unconfirmed {
        owner: SyntaxOwner,
        kind: SyntaxOperationKind,
        request: SyntaxRequest,
    },
    /// The owner was replaced before this request reached a terminal state.
    Unavailable { kind: SyntaxOperationKind },
}

/// Fixed-size resource-operation state: one slot for this view's own admission and
/// its terminal result, one slot for the latest publication that is not ours. No
/// unbounded request table, and no single slot that lets an external operation
/// overwrite a finished local one.
#[derive(Clone, Debug, Default, Eq, PartialEq)]
pub(crate) struct SyntaxResourceState {
    owner: Option<SyntaxOwner>,
    /// Highest request id accepted from the current owner. Request ids increase
    /// strictly within one owner and are never reused, so they are the publication
    /// order; this is not reset by clearing the external slot or by a same-owner
    /// catalog refresh.
    order: Option<SyntaxRequest>,
    local: LocalOperation,
    external: Option<SyntaxOperation>,
}

impl SyntaxResourceState {
    /// A catalog refresh from the same owner changes nothing here. A different
    /// owner token cannot confirm the previous owner's pending request, so that
    /// request becomes an unconfirmed outcome rather than success.
    pub(crate) fn attached(&mut self, owner: SyntaxOwner) {
        if self.owner == Some(owner) {
            return;
        }
        if let LocalOperation::Admitted {
            owner: previous,
            kind,
            ..
        } = self.local
        {
            // Report the previous owner's in-flight request as unconfirmed instead of
            // keeping it matchable by the new owner's numeric ids.
            let _ = previous;
            self.local = LocalOperation::Unavailable { kind };
        }
        self.owner = Some(owner);
        // A new owner has its own monotonically increasing request space.
        self.order = None;
        self.external = None;
    }

    /// Record this view's own admission attempt.
    pub(crate) fn admitted(
        &mut self,
        kind: SyntaxOperationKind,
        outcome: Result<SyntaxRequest, String>,
    ) {
        let Some(owner) = self.owner else {
            self.local = LocalOperation::NotStarted {
                kind,
                error: "no resource owner is attached, so nothing was started".to_owned(),
            };
            return;
        };
        match outcome {
            Ok(request) => {
                self.local = LocalOperation::Admitted {
                    owner,
                    kind,
                    request,
                    running: false,
                };
                // Admitted work belongs to the same age domain as accepted
                // publications: it raises the order (pruning anything older) before a
                // terminal-before-return publication can be adopted.
                self.raise_order(request);
                // A synchronous owner may publish the terminal state before its
                // callback returns; adopt it instead of waiting for a second one.
                self.adopt(owner, kind, request);
            }
            Err(error) => self.local = LocalOperation::NotStarted { kind, error },
        }
    }

    fn adopt(&mut self, owner: SyntaxOwner, kind: SyntaxOperationKind, request: SyntaxRequest) {
        let Some(operation) = self.external.clone() else {
            return;
        };
        if operation.owner != owner || operation.request != request || operation.kind != kind {
            return;
        }
        match operation.state {
            SyntaxOperationState::Pending => {
                self.local = LocalOperation::Admitted {
                    owner,
                    kind,
                    request,
                    running: true,
                };
            }
            _ => self.apply_terminal(operation),
        }
        self.raise_order(request);
        self.external = None;
    }

    /// The single age invariant for this owner: `order` is the highest request id the
    /// view has admitted or accepted, and the external slot may never survive below
    /// it. An older external operation is pruned here, once, for every path that
    /// admits or accepts work; an entry at the current order is kept so a
    /// terminal-before-return publication can still be adopted.
    fn raise_order(&mut self, request: SyntaxRequest) {
        let order = match self.order {
            Some(order) if order.0 >= request.0 => order,
            _ => {
                self.order = Some(request);
                request
            }
        };
        if self
            .external
            .as_ref()
            .is_some_and(|external| external.request.0 < order.0)
        {
            self.external = None;
        }
    }

    /// One owner publication. Only a matching request and kind can advance this
    /// view's own operation; everything else stays in the external slot.
    pub(crate) fn published(&mut self, operation: SyntaxOperation) {
        if self.owner != Some(operation.owner) {
            // Stale owner token: never applied to current state.
            return;
        }
        if matches!(&self.local, LocalOperation::Admitted { owner, kind, request, .. }
            if *owner == operation.owner
                && *kind == operation.kind
                && *request == operation.request)
        {
            // The identity stays available after `apply_terminal` consumes the
            // operation.
            let owner = operation.owner;
            let kind = operation.kind;
            let request = operation.request;
            match operation.state {
                SyntaxOperationState::Pending => {
                    self.local = LocalOperation::Admitted {
                        owner,
                        kind,
                        request,
                        running: true,
                    };
                }
                _ => self.apply_terminal(operation),
            }
            self.raise_order(request);
            // This publication confirms the local request; it says nothing about a
            // different, newer external operation. Clear the slot only when it holds
            // exactly this request, so a later B keeps its state and terminal fence.
            if self.external.as_ref().is_some_and(|external| {
                external.owner == owner && external.kind == kind && external.request == request
            }) {
                self.external = None;
            }
            return;
        }
        // External slot: the owner's current operation only. An older request can
        // neither clear a newer operation's busy state nor re-lock a finished one,
        // and an accepted terminal is never rewound by a late `Pending`.
        match self.order {
            Some(order) if operation.request.0 < order.0 => {}
            Some(order) if operation.request.0 == order.0 => {
                let Some(current) = self.external.as_ref() else {
                    // The slot was cleared; a same-id publication cannot revive it.
                    return;
                };
                if current.request != operation.request || current.kind != operation.kind {
                    // Inconsistent same-id publication: keep the accepted one.
                    return;
                }
                if matches!(
                    current.state,
                    SyntaxOperationState::Completed { .. }
                        | SyntaxOperationState::Rejected { .. }
                        | SyntaxOperationState::Unconfirmed
                ) {
                    // Terminal already accepted for this request.
                    return;
                }
                if matches!(operation.state, SyntaxOperationState::Pending) {
                    // Duplicate `Pending` adds nothing.
                    return;
                }
                self.external = Some(operation);
            }
            _ => {
                self.raise_order(operation.request);
                self.external = Some(operation);
            }
        }
    }

    fn apply_terminal(&mut self, operation: SyntaxOperation) {
        self.local = match operation.state {
            SyntaxOperationState::Pending => return,
            SyntaxOperationState::Completed { diagnostics } => LocalOperation::Completed {
                owner: operation.owner,
                kind: operation.kind,
                request: operation.request,
                diagnostics,
            },
            SyntaxOperationState::Rejected { error } => LocalOperation::Rejected {
                owner: operation.owner,
                kind: operation.kind,
                request: operation.request,
                error,
            },
            SyntaxOperationState::Unconfirmed => LocalOperation::Unconfirmed {
                owner: operation.owner,
                kind: operation.kind,
                request: operation.request,
            },
        };
    }

    /// Full identity of the last local operation, including the owner that issued
    /// it, so a numeric id reused by another owner can never be mistaken for it.
    fn local_request(&self) -> Option<(SyntaxOwner, SyntaxOperationKind, SyntaxRequest)> {
        match &self.local {
            LocalOperation::Admitted {
                owner,
                kind,
                request,
                ..
            }
            | LocalOperation::Completed {
                owner,
                kind,
                request,
                ..
            }
            | LocalOperation::Rejected {
                owner,
                kind,
                request,
                ..
            }
            | LocalOperation::Unconfirmed {
                owner,
                kind,
                request,
            } => Some((*owner, *kind, *request)),
            LocalOperation::Idle
            | LocalOperation::NotStarted { .. }
            | LocalOperation::Unavailable { .. } => None,
        }
    }

    /// This view's own line: its admission, its terminal state, or "unconfirmed".
    fn local_line(&self, copy: Copy) -> String {
        let mut args = Vec::new();
        let id = match &self.local {
            LocalOperation::Idle => return String::new(),
            LocalOperation::NotStarted { kind, error } => {
                args.extend([
                    ("kind", kind.label(copy)),
                    (
                        "reason",
                        if self.owner.is_none() {
                            copy.text(T::SettingsSyntaxResourcesNone)
                        } else {
                            error.clone()
                        },
                    ),
                ]);
                T::SettingsOperationNotStarted
            }
            LocalOperation::Admitted {
                owner,
                kind,
                request,
                running,
            } => {
                args.extend([("kind", kind.label(copy)), ("id", request.0.to_string())]);
                if self.owner != Some(*owner) {
                    T::SettingsOperationUnconfirmed
                } else if *running {
                    T::SettingsOperationRunning
                } else {
                    T::SettingsOperationAdmitted
                }
            }
            LocalOperation::Completed {
                owner,
                kind,
                request,
                diagnostics,
            } => {
                args.extend([
                    ("kind", kind.label(copy)),
                    ("id", request.0.to_string()),
                    ("reason", diagnostics.first().cloned().unwrap_or_default()),
                    (
                        "summary",
                        if self.owner != Some(*owner) {
                            copy.text(T::SettingsPreviousOwner)
                        } else {
                            String::new()
                        },
                    ),
                ]);
                T::SettingsOperationCompleted
            }
            LocalOperation::Rejected {
                owner,
                kind,
                request,
                error,
            } => {
                args.extend([
                    ("kind", kind.label(copy)),
                    ("id", request.0.to_string()),
                    ("reason", error.clone()),
                    (
                        "summary",
                        if self.owner != Some(*owner) {
                            copy.text(T::SettingsPreviousOwner)
                        } else {
                            String::new()
                        },
                    ),
                ]);
                T::SettingsOperationFailed
            }
            LocalOperation::Unconfirmed { kind, request, .. } => {
                args.extend([("kind", kind.label(copy)), ("id", request.0.to_string())]);
                T::SettingsOperationUnconfirmed
            }
            LocalOperation::Unavailable { kind } => {
                args.extend([("kind", kind.label(copy)), ("id", String::new())]);
                T::SettingsOperationUnconfirmed
            }
        };
        copy.format(id, &args)
    }

    /// The owner's current foreign operation, reported separately from this view's
    /// own result. Its own request (or a stale duplicate of it) is never repeated
    /// here.
    fn external_line(&self, copy: Copy) -> Option<String> {
        let operation = self.external.as_ref()?;
        if self.local_request() == Some((operation.owner, operation.kind, operation.request)) {
            return None;
        }
        let (id, reason) = match &operation.state {
            SyntaxOperationState::Pending => (T::SettingsExternalRunning, String::new()),
            SyntaxOperationState::Completed { .. } => (T::SettingsExternalCompleted, String::new()),
            SyntaxOperationState::Rejected { error } => (T::SettingsExternalFailed, error.clone()),
            SyntaxOperationState::Unconfirmed => (T::SettingsOperationUnconfirmed, String::new()),
        };
        Some(copy.format(
            id,
            &[
                ("id", operation.request.0.to_string()),
                ("reason", reason),
                ("kind", operation.kind.label(copy)),
            ],
        ))
    }

    /// True while this view's request is admitted without a terminal state, or while
    /// the owner reports another operation in progress. A stale publication for a
    /// request this view already finished cannot block the controls again.
    fn is_busy(&self) -> bool {
        matches!(self.local, LocalOperation::Admitted { .. })
            || self.external.as_ref().is_some_and(|operation| {
                matches!(operation.state, SyntaxOperationState::Pending)
                    && self.local_request()
                        != Some((operation.owner, operation.kind, operation.request))
            })
    }
}

pub(super) fn category(panel: SettingsPanel) -> impl IntoElement {
    let catalog = panel.catalog;
    let actions = panel.actions;
    let copy = panel.copy;
    view()
        .flex_col()
        .child(
            text(move || copy.text(T::SettingsSyntaxHint))
                .modern_type(style::typography::SETTINGS_INTRO)
                .text_color(style::color(ColorRole::Muted))
                .mb(px(dimension::SETTINGS_PARAGRAPH_GAP)),
        )
        .child(row(panel.clone(), false))
        .child(panel::footer(
            panel.clone(),
            |feedback| feedback.syntax_light.clone(),
            T::SyntaxLightTheme,
        ))
        .child(row(panel.clone(), true))
        .child(panel::footer(
            panel.clone(),
            |feedback| feedback.syntax_dark.clone(),
            T::SyntaxDarkTheme,
        ))
        .child(resources(panel, catalog, actions))
}

fn row(panel: SettingsPanel, dark: bool) -> impl IntoElement {
    let feedback = panel.feedback;
    let catalog = panel.catalog;
    let copy = panel.copy;
    let preview = panel.syntax_preview;
    let title = if dark {
        T::SyntaxDarkTheme
    } else {
        T::SyntaxLightTheme
    };
    view()
        .flex_col()
        .modern_type(style::typography::SETTINGS_ROW)
        .py(px(dimension::SETTINGS_ROW_INSET_Y))
        .child(text(move || copy.text(title)))
        .child(
            text(move || stored_text(copy, &feedback.get(), catalog.get().as_ref(), dark))
                .modern_secondary()
                .mt(px(space::XS)),
        )
        .child(options(panel, dark))
        .child(dynamic(move || {
            preview.get().map_or_else(
                || view().into_element(),
                |render| {
                    view()
                        .flex_col()
                        .gap(px(space::SM))
                        .mt(px(space::MD))
                        .child(text(move || copy.text(T::SettingsSyntaxPreview)).modern_secondary())
                        .child(render(dark))
                        .into_element()
                },
            )
        }))
}

fn options(panel: SettingsPanel, dark: bool) -> impl IntoElement {
    let default = panel.clone();
    let catalog = panel.catalog;
    let copy = panel.copy;
    let listed = panel;
    view()
        .flex_row()
        .flex_wrap()
        .gap(px(space::SM))
        .mt(px(space::SM))
        .child(option(default, dark, None, move || {
            copy.text(T::SyntaxDefault)
        }))
        .child(each(
            move || catalog.get().map(|view| view.themes).unwrap_or_default(),
            |theme| theme.id.clone(),
            move |theme, _| {
                // The row is keyed by the stable ID but reads its name through the
                // item signal, so a renamed resource repaints in place.
                let caption = theme;
                let id = theme.get().id;
                option(listed.clone(), dark, Some(id), move || caption.get().name)
            },
        ))
}

fn option(
    panel: SettingsPanel,
    dark: bool,
    id: Option<String>,
    caption: impl Fn() -> String + 'static,
) -> impl IntoElement {
    let feedback = panel.feedback;
    let checked_id = id.clone();
    let pressed_id = id.clone();
    let caption_id = id;
    let copy = panel.copy;
    let composing = panel.interaction_blocked();
    let appearance = if dark {
        T::SyntaxDarkTheme
    } else {
        T::SyntaxLightTheme
    };
    let label: Rc<dyn Fn() -> String> = Rc::new(caption);
    let accessible = label.clone();
    let visible = label;
    style::label_action("code")
        .disabled(move || composing.get())
        // Wrap from the full caption width, not flex:1's zero basis. A bounded
        // flexible caption can still wrap within a narrow reading column.
        .flex_auto()
        .min_w(px(0.0))
        .max_w(percentage(1.0))
        .py(px(space::XS))
        .border(px(dimension::BORDER))
        .border_color(style::color(ColorRole::Border))
        .text_color(style::color(ColorRole::Muted))
        .selected(move || {
            stored_id(&feedback.get().preferences.syntax, dark).as_deref() == checked_id.as_deref()
        })
        .selected_style(|s| {
            s.bg(style::color(ColorRole::Selection))
                .text_color(style::color(ColorRole::Accent))
                .border_color(style::color(ColorRole::SelectionBorder))
        })
        .accessibility_label(move || {
            Some(
                copy.format(
                    T::SettingsSyntaxOption,
                    &[("name", accessible()), ("state", copy.text(appearance))],
                )
                .into(),
            )
        })
        .on_press(move || {
            if !composing.get() {
                panel.choose_syntax_theme(dark, pressed_id.clone());
            }
        })
        .child(
            text(move || {
                format!(
                    "{}{}",
                    visible(),
                    if stored_id(&feedback.get().preferences.syntax, dark).as_deref()
                        == caption_id.as_deref()
                    {
                        " ✓"
                    } else {
                        ""
                    }
                )
            })
            .flex_auto()
            .min_w(px(0.0)),
        )
}

fn resources(
    panel: SettingsPanel,
    catalog: Signal<Option<SyntaxCatalogView>>,
    actions: Signal<Option<SyntaxActions>>,
) -> impl IntoElement {
    let state = panel.syntax;
    let error = panel.syntax_resource_error;
    let copy = panel.copy;
    view()
        .flex_col()
        .mt(px(dimension::SETTINGS_GROUP_GAP))
        .child(
            text(move || match catalog.get() {
                None => copy.text(T::SettingsSyntaxResourcesNone),
                Some(view) => copy.format(
                    T::SettingsSyntaxResourcesCount,
                    &[
                        ("count", view.themes.len().to_string()),
                        ("used", view.syntax_revision.to_string()),
                        ("window", view.theme_revision.to_string()),
                    ],
                ),
            })
            .modern_secondary()
            .text_color(style::color(ColorRole::Muted)),
        )
        .child(
            text(move || {
                catalog.get().map_or_else(String::new, |view| {
                    view.diagnostics
                        .first()
                        .map(|first| {
                            copy.format(
                                T::SettingsResourceDiagnostics,
                                &[("reason", first.clone())],
                            )
                        })
                        .unwrap_or_default()
                })
            })
            .modern_secondary()
            .text_color(style::color(ColorRole::Danger)),
        )
        .child(
            text(move || state.get().local_line(copy))
                .modern_secondary()
                .text_color(move || {
                    style::color(match state.get().local {
                        LocalOperation::Rejected { .. }
                        | LocalOperation::NotStarted { .. }
                        | LocalOperation::Unavailable { .. }
                        | LocalOperation::Unconfirmed { .. } => ColorRole::Danger,
                        _ => ColorRole::Muted,
                    })
                }),
        )
        .child(
            text(move || state.get().external_line(copy).unwrap_or_default())
                .modern_secondary()
                .text_color(style::color(ColorRole::Muted)),
        )
        .child(
            text(move || error.get().unwrap_or_default())
                .modern_secondary()
                .text_color(style::color(ColorRole::Danger)),
        )
        .child(when(
            move || actions.get().is_some(),
            move || action_buttons(panel.clone(), actions),
        ))
}

/// The native picker future can be cancelled with its mounted branch. Always
/// release the retained panel's navigation pin, including on scope disposal.
struct ImportPin(Signal<bool>);

impl Drop for ImportPin {
    fn drop(&mut self) {
        self.0.try_set(false);
    }
}

fn action_buttons(
    panel: SettingsPanel,
    actions: Signal<Option<SyntaxActions>>,
) -> impl IntoElement {
    let state = panel.syntax;
    let reload = actions;
    let reload_busy = state;
    let import = actions;
    let import_busy = state;
    let reload_panel = panel.clone();
    let copy = panel.copy;
    let composing = panel.interaction_blocked();
    let picking = panel.syntax_picker_open;
    let import_panel = panel;
    view()
        .flex_row()
        .flex_wrap()
        .gap(px(space::SM))
        .mt(px(space::SM))
        .child(
            style::label_action("refresh-cw")
                .accessibility_label(move || Some(copy.text(T::SettingsSyntaxReload).into()))
                .disabled(move || composing.get() || reload_busy.get().is_busy())
                .on_press(move || {
                    if composing.get() || reload_busy.get().is_busy() {
                        return;
                    }
                    if let Some(actions) = reload.get() {
                        reload_panel.record_syntax_admission(
                            SyntaxOperationKind::Reload,
                            (actions.reload)(),
                        );
                    }
                })
                .text_color(style::color(ColorRole::Muted))
                .disabled_style(|s| s.opacity(0.4))
                .child(text(move || copy.text(T::SettingsSyntaxReload))),
        )
        .child(when(
            move || {
                actions
                    .get()
                    .is_some_and(|actions| actions.import.is_some())
            },
            move || {
                let import_panel = import_panel.clone();
                style::label_action("import")
                    .accessibility_label(move || Some(copy.text(T::SettingsSyntaxImport).into()))
                    .disabled(move || composing.get() || import_busy.get().is_busy())
                    .on_press(move || {
                        if composing.get() || import_busy.get().is_busy() {
                            return;
                        }
                        let Some(actions) = import.get() else {
                            return;
                        };
                        let Some(import) = &actions.import else {
                            return;
                        };
                        let owner = import_panel
                            .catalog
                            .get_untracked()
                            .map(|catalog| catalog.owner);
                        picking.set(true);
                        let pin = ImportPin(picking);
                        let future = import();
                        let panel = import_panel.clone();
                        spawn(async move {
                            let outcome = future.await;
                            drop(pin);
                            // A replaced owner has its own request space. Its old
                            // callback cannot admit work on behalf of the new owner.
                            if panel.catalog.get_untracked().map(|catalog| catalog.owner) != owner {
                                return;
                            }
                            match outcome {
                                Ok(Some(request)) => panel.record_syntax_admission(
                                    SyntaxOperationKind::Import,
                                    Ok(request),
                                ),
                                Ok(None) => {}
                                Err(error) => panel.record_syntax_admission(
                                    SyntaxOperationKind::Import,
                                    Err(error),
                                ),
                            }
                        });
                    })
                    .text_color(style::color(ColorRole::Muted))
                    .disabled_style(|s| s.opacity(0.4))
                    .child(text(move || copy.text(T::SettingsSyntaxImport)))
            },
        ))
}

/// Current choice, pending write and persisted evidence are separate statements:
/// "Persisted" requires a loaded snapshot with no pending or failed write.
fn stored_text(
    copy: Copy,
    feedback: &Feedback,
    catalog: Option<&SyntaxCatalogView>,
    dark: bool,
) -> String {
    let Some(id) = stored_id(&feedback.preferences.syntax, dark) else {
        return copy.format(
            T::SettingsSyntaxStored,
            &[("name", copy.text(T::SyntaxDefault))],
        );
    };
    let detail = match catalog {
        None => Some(T::SettingsSyntaxResourcesNone),
        Some(view) if view.themes.iter().any(|theme| theme.id == id) => None,
        Some(_) => Some(T::SyntaxMissingTheme),
    };
    if let Some(detail) = detail {
        copy.format(
            T::SettingsSyntaxStoredDetail,
            &[("name", id), ("reason", copy.text(detail))],
        )
    } else {
        copy.format(T::SettingsSyntaxStored, &[("name", id)])
    }
}

fn stored_id(syntax: &SyntaxThemePreferences, dark: bool) -> Option<String> {
    if dark {
        syntax.dark.clone()
    } else {
        syntax.light.clone()
    }
}

#[cfg(test)]
mod tests;
