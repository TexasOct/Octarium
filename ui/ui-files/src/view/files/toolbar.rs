//! One horizontally scrollable row; every command captures the root incarnation.
use octarium_domain::settings::file_tree::{
    FileTreePreferenceChange as Change, FileTreeSortDirection as Direction,
    FileTreeSortField as Field,
};

use super::*;

/// A borderless tool; pointer feedback changes the foreground, not the surface.
fn tool() -> nsh_core::element::View {
    let clear = nsh_core::element::AdaptiveColor::TRANSPARENT;
    style::menu_trigger()
        .focusable(true)
        .role(AccessibilityRole::Button)
        .justify_center()
        .w(px(24.0))
        .h(px(24.0))
        .px(px(0.0))
        .bg(clear)
        .outline(px(0.0))
        .hover(|s| s.bg(clear).text_color(style::color(ColorRole::Text)))
        .active(|s| s.bg(clear).text_color(style::color(ColorRole::Accent)))
        .text_color(style::color(ColorRole::Muted))
}
fn small(name: &str) -> impl IntoElement {
    style::icon(name).w(px(14.0)).h(px(14.0))
}

type CopySignal = ReadSignal<Rc<std::cell::RefCell<octarium_i18n::I18n>>>;
fn label(copy: CopySignal, id: MessageId) -> String {
    copy.with(|i18n| i18n.borrow_mut().tr(id, &[]))
}
fn field_id(field: Field) -> MessageId {
    match field {
        Field::Name => MessageId::FileSortName,
        Field::Type => MessageId::FileSortType,
        Field::Modified => MessageId::FileSortModified,
    }
}

pub(super) fn toolbar<M: FilesModel>(
    model: Signal<M>,
    tree: Memo<Option<TreeSource>>,
    submit: Submit,
    create: Create,
    selected_target: Signal<Option<ResourceTarget>>,
    refused: impl Fn(Result<(), UiText>) + Copy + 'static,
    copy: CopySignal,
) -> impl IntoElement {
    style::quiet_scroll()
        .horizontal()
        .flex_none()
        .min_w(px(0.0))
        .child(each(
            move || {
                tree.with(|tree| {
                    tree.as_ref()
                        .map(|(scope, root)| (scope.clone(), shallow_item(root), 0, false))
                        .into_iter()
                        .collect::<Vec<_>>()
                })
            },
            |(scope, root, _, _)| (scope.clone(), root.key.clone()),
            move |row, _| {
                let create = stored(create.clone());
                let trigger = element_ref();
                let (scope, root, _, _) = row.get_untracked();
                let key = root.key;
                let available = {
                    let scope = scope.clone();
                    let key = key.clone();
                    computed(move || model.with(|model| refresh_available(model, &scope, &key)))
                };
                let submit = stored(submit.clone());
                let dispatch = move |action| {
                    if !available.get_untracked() {
                        return;
                    }
                    refused(submit.with(|submit| {
                        submit(FilesIntent {
                            scope: scope.clone(),
                            key: key.clone(),
                            action,
                        })
                    }));
                };
                let dispatch = stored(dispatch);
                let preferences = move || model.with(|model| model.files().preferences);
                let refresh_label = move || {
                    let root = row.get().1;
                    let path = match row_copy(&root).0 {
                        UiText::Verbatim(value) => value,
                        _ => root.name,
                    };
                    copy.with(|i18n| {
                        i18n.borrow_mut().render(
                            &UiText::message(MessageId::FileRefreshDirectory)
                                .with_arg("path", UiValue::Text(path)),
                        )
                    })
                };
                view()
                    .flex_row()
                    .flex_none()
                    .w_full()
                    .items_center()
                    .py(px(space::SM))
                    .gap(px(space::XXS))
                    .child(
                        octarium_ui_theme::occlusion::menu()
                            .popup_style(|s| s.modern_overlay_card().p(px(space::XS)))
                            .trigger(
                                tool()
                                    .flex_none()
                                    .w(auto())
                                    .px(px(space::XS))
                                    .label(move || {
                                        format!(
                                            "{}: {}",
                                            label(copy, MessageId::FileSortField),
                                            label(copy, field_id(preferences().field))
                                        )
                                    })
                                    .disabled(move || !available.get())
                                    .child(text(move || label(copy, field_id(preferences().field))))
                                    .child(small("chevron-down")),
                            )
                            .child(each(
                                || vec![Field::Name, Field::Type, Field::Modified],
                                |field| *field as u8,
                                move |field, _| {
                                    let field = field.get_untracked();
                                    style::picker_option()
                                        .role(Some(AccessibilityRole::MenuItemRadio))
                                        .checked(move || Some(preferences().field == field))
                                        .accessibility_label(move || {
                                            Some(label(copy, field_id(field)).into())
                                        })
                                        .disabled(move || !available.get())
                                        .indicator(style::icon("check").opacity(move || {
                                            if preferences().field == field {
                                                1.0_f32
                                            } else {
                                                0.0_f32
                                            }
                                        }))
                                        .on_select(move || {
                                            dispatch.with(|dispatch| {
                                                dispatch(FilesAction::SetPreferences(
                                                    Change::SortField(field),
                                                ))
                                            });
                                        })
                                        .child(
                                            view()
                                                .flex_row()
                                                .flex_1()
                                                .min_w(px(0.0))
                                                .items_center()
                                                .gap(px(space::SM))
                                                .child(style::icon(match field {
                                                    Field::Name => "file",
                                                    Field::Type => "folder",
                                                    Field::Modified => "clock",
                                                }))
                                                .child(text(move || label(copy, field_id(field)))),
                                        )
                                },
                            )),
                    )
                    .child(
                        tool()
                            .flex_none()
                            .label(move || {
                                label(
                                    copy,
                                    match preferences().direction {
                                        Direction::Ascending => MessageId::FileSortAscending,
                                        Direction::Descending => MessageId::FileSortDescending,
                                    },
                                )
                            })
                            .disabled(move || !available.get())
                            .on_press(move || {
                                dispatch.with(|dispatch| {
                                    dispatch(FilesAction::SetPreferences(Change::ToggleDirection))
                                });
                            })
                            .child(each(
                                move || vec![preferences().direction],
                                |direction| *direction as u8,
                                move |direction, _| {
                                    small(match direction.get_untracked() {
                                        Direction::Ascending => "arrow-up",
                                        Direction::Descending => "arrow-down",
                                    })
                                },
                            )),
                    )
                    .child(view().flex_1().min_w(px(0.0)))
                    .child(
                        tool()
                            .element_ref(&trigger)
                            .flex_none()
                            .label(move || label(copy, MessageId::FileNewFile))
                            .disabled(move || !available.get())
                            .on_press(move || {
                                if !available.get_untracked() {
                                    return;
                                }
                                let (scope, root, _, _) = row.get_untracked();
                                let target = selected_target
                                    .get_untracked()
                                    .unwrap_or_else(|| ResourceTarget::new(scope.clone(), &root));
                                let current = model.with_untracked(|m| {
                                    target.scope == scope
                                        && m.files().tree.as_ref().is_some_and(|root| {
                                            target.create_target().matches(root)
                                        })
                                });
                                if !current {
                                    refused(Err(UiText::message(
                                        MessageId::FileCreateSelectionStale,
                                    )));
                                    return;
                                }
                                refused(
                                    create.with(|create| create(target.create_target(), trigger)),
                                );
                            })
                            .child(small("file-plus")),
                    )
                    .child(unavailable(copy, MessageId::FileNewFolder, "folder-plus"))
                    .child(
                        tool()
                            .flex_none()
                            .label(move || label(copy, MessageId::FileShowHidden))
                            .accessibility_state(move || nsh_core::AccessibilityState {
                                selected: preferences().show_hidden,
                                ..Default::default()
                            })
                            .style_when(
                                move || preferences().show_hidden,
                                |s| s.text_color(style::color(ColorRole::Accent)),
                            )
                            .disabled(move || !available.get())
                            .on_press(move || {
                                dispatch.with(|dispatch| {
                                    dispatch(FilesAction::SetPreferences(Change::ToggleHidden))
                                });
                            })
                            .child(small("eye")),
                    )
                    .child(
                        tool()
                            .flex_none()
                            .label(refresh_label)
                            .disabled(move || !available.get())
                            .on_press(move || {
                                dispatch.with(|dispatch| dispatch(FilesAction::Refresh))
                            })
                            .child(small("refresh-cw")),
                    )
            },
        ))
}
fn unavailable(copy: CopySignal, id: MessageId, icon: &str) -> impl IntoElement {
    tool()
        .flex_none()
        .disabled(true)
        .label(move || {
            format!(
                "{} · {}",
                label(copy, id),
                if id == MessageId::FileNewFolder {
                    label(copy, MessageId::FileCreateDirectoryUnsupported)
                } else {
                    label(copy, MessageId::FileNotYetAvailable)
                }
            )
        })
        .child(small(icon))
}
