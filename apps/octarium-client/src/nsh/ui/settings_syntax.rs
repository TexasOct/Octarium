//! Client composition for the shared syntax worker, Settings catalog and real
//! theme previews. Preferences remain owned by Settings' existing writer.
use std::{
    cell::RefCell,
    rc::Rc,
    sync::atomic::{AtomicU64, Ordering},
    time::Duration,
};

use nsh_core::{Color, prelude::*};
use octarium_i18n::{I18n, message::MessageId};
use octarium_ui_settings::view::{
    panel::SettingsPanel,
    syntax::{
        SyntaxActions, SyntaxCatalogView, SyntaxOperation, SyntaxOperationKind,
        SyntaxOperationState, SyntaxOwner, SyntaxRequest, SyntaxThemeOption,
    },
};
use octarium_ui_syntax::{
    highlight::Rgba,
    preview::{self, Preview, PreviewPaint},
    service::{CatalogRead, CatalogSnapshot, ResourceOutcome, SyntaxAppearance, SyntaxService},
};
use octarium_ui_theme::style::{
    self, ColorRole, ModernStyled, dimension, shape, space, typography,
};

use crate::nsh::window::ViewState;

static NEXT_OWNER: AtomicU64 = AtomicU64::new(1);

type Pending = Rc<RefCell<Vec<(SyntaxRequest, SyntaxOperationKind)>>>;

/// One worker per mounted client root, shared with every retained Files host.
pub(super) fn inject(
    panel: SettingsPanel,
    state: &ViewState,
    copy: ReadSignal<Rc<RefCell<I18n>>>,
) -> Option<SyntaxService> {
    let service =
        match SyntaxService::start(crate::preferences::client_directory().join("syntax-resources"))
        {
            Ok(service) => service,
            Err(error) => {
                panel.set_syntax_resource_error(Some(error.clone()));
                state.model.update(|model| model.error = Some(error));
                return None;
            }
        };
    attach(panel, service.clone(), copy);
    Some(service)
}

fn attach(panel: SettingsPanel, service: SyntaxService, copy: ReadSignal<Rc<RefCell<I18n>>>) {
    let owner = SyntaxOwner(NEXT_OWNER.fetch_add(1, Ordering::Relaxed));
    let pending: Pending = Rc::default();
    let reload_service = service.clone();
    let reload_pending = pending.clone();
    let reload_panel = panel.clone();
    let import_service = service.clone();
    let import_pending = pending.clone();
    let import_panel = panel.clone();
    let actions = SyntaxActions {
        reload: Rc::new(move || {
            admit(
                &reload_panel,
                &reload_pending,
                owner,
                SyntaxOperationKind::Reload,
                reload_service.reload(),
            )
        }),
        import: Some(Rc::new(move || {
            let service = import_service.clone();
            let pending = import_pending.clone();
            let panel = import_panel.clone();
            Box::pin(async move {
                let label =
                    copy.with(|copy| copy.borrow_mut().tr(MessageId::SettingsSyntaxImport, &[]));
                let paths = nsh_core::element::pick_paths(
                    nsh_core::file_dialog::OpenDialog::files()
                        .filter(nsh_core::file_dialog::FileFilter::new(
                            label.clone(),
                            ["tmTheme", "sublime-syntax"],
                        ))
                        .button_label(label),
                )
                .await?;
                let Some(path) = paths.and_then(|paths| paths.into_iter().next()) else {
                    return Ok(None);
                };
                admit(
                    &panel,
                    &pending,
                    owner,
                    SyntaxOperationKind::Import,
                    service.import(path),
                )
                .map(Some)
            })
        })),
    };
    let paints = signal([PreviewPaint::default(), PreviewPaint::default()]);
    let family = panel.font_family(octarium_domain::settings::fonts::FontTarget::File);
    panel.set_syntax_preview(Rc::new(move |dark| {
        let selected = computed(move || paints.get()[usize::from(dark)].clone());
        view()
            .test_id(if dark {
                "syntax-preview-dark"
            } else {
                "syntax-preview-light"
            })
            .flex_col()
            .min_w(px(0.0))
            .rounded(px(shape::CONTROL))
            .border(px(dimension::BORDER))
            .border_color(style::color(ColorRole::Border))
            .p(px(space::MD))
            .bg(move || {
                selected.get().background.map_or_else(
                    || AdaptiveColor::from(style::color(ColorRole::Inset)),
                    |color| color_value(color).into(),
                )
            })
            .child(dynamic(move || {
                let paint = selected.get();
                text(if paint.runs.is_empty() {
                    preview::SOURCE
                } else {
                    ""
                })
                .font_family(move || family.get())
                .modern_type(typography::CODE)
                .children(paint.runs.into_iter().map(|run| {
                    let fragment = text(run.text)
                        .text_color(color_value(run.style.color))
                        .font_weight(if run.style.bold {
                            FontWeight::BOLD
                        } else {
                            FontWeight::NORMAL
                        });
                    let fragment = if run.style.italic {
                        fragment.italic()
                    } else {
                        fragment
                    };
                    if run.style.underline {
                        fragment.underline()
                    } else {
                        fragment
                    }
                }))
            }))
            .child(
                text(move || {
                    let paint = selected.get();
                    paint.diagnostic.unwrap_or_else(|| {
                        if paint.runs.is_empty() {
                            copy.with(|copy| copy.borrow_mut().tr(MessageId::SyntaxLoading, &[]))
                        } else {
                            String::new()
                        }
                    })
                })
                .modern_secondary()
                .text_color(style::color(ColorRole::Muted)),
            )
            .into_element()
    }));
    let themes = panel.syntax_themes();
    let following = service.clone();
    let preview = RefCell::new(None::<Preview>);
    let active = panel.syntax_preview_active();
    let last_catalog = RefCell::new(None);
    set_interval(Duration::from_millis(50), move || {
        let visible = active.get_untracked();
        if !visible && preview.borrow_mut().take().is_some() {
            paints.set(Default::default());
        }
        match following.catalog_state() {
            CatalogRead::Ready(catalog) => {
                panel.set_syntax_resource_error((!following.worker_alive()).then(|| {
                    copy.with(|copy| copy.borrow_mut().tr(MessageId::CoreUnavailable, &[]))
                }));
                let next = catalog_view(owner, &catalog);
                if last_catalog.borrow().as_ref() != Some(&next) {
                    panel.attach_syntax_resources(next.clone(), actions.clone());
                    *last_catalog.borrow_mut() = Some(next);
                }
                if visible {
                    let choices = themes.get_untracked();
                    paints.set(
                        preview
                            .borrow_mut()
                            .get_or_insert_with(|| Preview::new(following.clone()))
                            .paint(
                                &catalog,
                                &[
                                    SyntaxAppearance {
                                        dark: false,
                                        theme: choices.light,
                                    },
                                    SyntaxAppearance {
                                        dark: true,
                                        theme: choices.dark,
                                    },
                                ],
                            ),
                    );
                }
            }
            CatalogRead::Unavailable => {
                let error = following.bootstrap_error().unwrap_or_else(|| {
                    copy.with(|copy| copy.borrow_mut().tr(MessageId::CoreUnavailable, &[]))
                });
                panel.set_syntax_resource_error(Some(error.clone()));
                paints.set(std::array::from_fn(|_| PreviewPaint {
                    diagnostic: Some(error.clone()),
                    ..Default::default()
                }));
            }
            CatalogRead::Pending => {}
        }
        pending.borrow_mut().retain(|(request, kind)| {
            let Some(outcome) = following.claim(request.0) else {
                return true;
            };
            panel.publish_syntax_operation(SyntaxOperation {
                owner,
                request: *request,
                kind: *kind,
                state: operation_state(outcome),
            });
            false
        });
    });
}

fn color_value(color: Rgba) -> Color {
    Color::rgba(color.r, color.g, color.b, color.a)
}

fn catalog_view(owner: SyntaxOwner, catalog: &CatalogSnapshot) -> SyntaxCatalogView {
    let status = catalog.status();
    SyntaxCatalogView {
        owner,
        themes: catalog
            .themes()
            .iter()
            .map(|theme| SyntaxThemeOption {
                id: theme.id.clone(),
                name: theme.name.clone(),
            })
            .collect(),
        syntax_revision: status.syntax_revision,
        theme_revision: status.theme_revision,
        diagnostics: status
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.message.clone())
            .collect(),
    }
}

fn admit(
    panel: &SettingsPanel,
    pending: &Pending,
    owner: SyntaxOwner,
    kind: SyntaxOperationKind,
    outcome: Result<u64, octarium_ui_syntax::service::SyntaxAdmissionError>,
) -> Result<SyntaxRequest, String> {
    let request = SyntaxRequest(outcome.map_err(|error| error.to_string())?);
    pending.borrow_mut().push((request, kind));
    panel.publish_syntax_operation(SyntaxOperation {
        owner,
        request,
        kind,
        state: SyntaxOperationState::Pending,
    });
    Ok(request)
}

fn operation_state(outcome: ResourceOutcome) -> SyntaxOperationState {
    match outcome {
        ResourceOutcome::Completed { status, .. } => SyntaxOperationState::Completed {
            diagnostics: status
                .diagnostics
                .into_iter()
                .map(|diagnostic| diagnostic.message)
                .collect(),
        },
        ResourceOutcome::Rejected { error, .. } => SyntaxOperationState::Rejected { error },
        ResourceOutcome::Unknown { .. } => SyntaxOperationState::Unconfirmed,
    }
}

#[cfg(test)]
mod tests;
