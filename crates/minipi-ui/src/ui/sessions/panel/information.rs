//! Shared header geometry and section placement for informational content.
use super::content::ContentKind;
use super::locale::SessionLocale;
use super::presentation::{
    DisplayBody, DisplayKey, DisplayRow, InformationKind, InformationModel, SectionKind, SourceKey,
};
use crate::i18n::message::{MessageId, UiValue};
use crate::theme::{self, MaterialTokens};
use gpui_kit::component::{Icon, IconName, StyledExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, Bounds, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, canvas, div, px,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub(super) const HEADER_HEIGHT: Pixels = px(26.);
pub(super) const TEXT_INSET: Pixels = px(48.);

mod sections;

pub(super) struct InformationStyle<'a> {
    pub(super) tokens: &'a MaterialTokens,
    pub(super) mono: gpui_kit::SharedString,
    pub(super) selection_focus: &'a gpui_kit::FocusHandle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct FrameStamp {
    pub(super) revision: u64,
    pub(super) navigation: u64,
    pub(super) mount: u64,
}
#[derive(Clone, Debug)]
pub(super) struct RowGeometry {
    pub(super) stamp: FrameStamp,
    pub(super) expanded: bool,
    pub(super) bounds: Bounds<Pixels>,
    pub(super) sections: HashMap<SourceKey, Bounds<Pixels>>,
}
pub(super) type Geometry = Rc<RefCell<HashMap<DisplayKey, RowGeometry>>>;

pub(super) fn row_probe(
    key: DisplayKey,
    stamp: FrameStamp,
    expanded: bool,
    geometry: Geometry,
) -> impl IntoElement {
    canvas(
        move |bounds, _, _| {
            let mut geometry = geometry.borrow_mut();
            let entry = geometry.entry(key).or_insert_with(|| RowGeometry {
                stamp,
                expanded,
                bounds,
                sections: HashMap::new(),
            });
            // Scrolling bumps `stamp.navigation` on every offset change, and clearing
            // the measured section geometry on that alone made every visible row
            // re-measure per wheel tick. Invalidate on what actually changes the
            // layout instead, and add the width check the old rule was missing: a
            // width change with the same revision and mount used to keep stale
            // section bounds. The full stamp is still stored, because the anchor
            // restore path compares `stamp.navigation` against the current offset.
            if entry.stamp.revision != stamp.revision
                || entry.stamp.mount != stamp.mount
                || entry.expanded != expanded
                || entry.bounds.size.width != bounds.size.width
            {
                entry.sections.clear();
            }
            entry.stamp = stamp;
            entry.expanded = expanded;
            entry.bounds = bounds;
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}

fn section_probe(
    key: DisplayKey,
    sources: Vec<SourceKey>,
    stamp: FrameStamp,
    expanded: bool,
    geometry: Geometry,
) -> impl IntoElement {
    canvas(
        move |bounds, _, _| {
            let mut geometry = geometry.borrow_mut();
            if let Some(row) = geometry
                .get_mut(&key)
                .filter(|r| r.stamp == stamp && r.expanded == expanded)
            {
                for source in sources {
                    row.sections
                        .entry(source)
                        .and_modify(|existing| {
                            let left = existing.left().min(bounds.left());
                            let top = existing.top().min(bounds.top());
                            let right = existing.right().max(bounds.right());
                            let bottom = existing.bottom().max(bounds.bottom());
                            *existing = Bounds {
                                origin: gpui_kit::point(left, top),
                                size: gpui_kit::size(right - left, bottom - top),
                            };
                        })
                        .or_insert(bounds);
                }
            }
        },
        |_, (), _, _| {},
    )
    .absolute()
    .size_full()
}

fn semantic(
    info: &InformationModel,
    tokens: &MaterialTokens,
    locale: &SessionLocale,
) -> (IconName, gpui_kit::Hsla, String) {
    let (icon, color, label) = match &info.kind {
        InformationKind::Tool => (
            if info.summary.target.is_some() {
                IconName::FileText
            } else {
                IconName::Settings2
            },
            tokens.secondary,
            locale.text(
                if info
                    .sections
                    .iter()
                    .any(|section| section.kind == SectionKind::Input)
                {
                    MessageId::SessionKindTool
                } else {
                    MessageId::SessionRoleToolResult
                },
            ),
        ),
        InformationKind::Terminal => (
            IconName::SquareTerminal,
            tokens.secondary,
            locale.text(MessageId::SessionRoleBash),
        ),
        InformationKind::Thinking => (
            IconName::Info,
            tokens.on_surface_variant,
            locale.text(MessageId::SessionThinking),
        ),
        InformationKind::Notice(level) => match level {
            super::ExtensionNotificationLevel::Info => (
                IconName::Info,
                tokens.tertiary,
                locale.text(MessageId::SessionNotificationInfo),
            ),
            super::ExtensionNotificationLevel::Warning => (
                IconName::TriangleAlert,
                tokens.warning,
                locale.text(MessageId::SessionNotificationWarning),
            ),
            super::ExtensionNotificationLevel::Error => (
                IconName::CircleX,
                tokens.error,
                locale.text(MessageId::SessionNotificationError),
            ),
            super::ExtensionNotificationLevel::Unknown(level) => (
                IconName::Info,
                tokens.on_surface_variant,
                locale.tr(
                    MessageId::SessionNotificationUnknown,
                    &[("level", UiValue::Text(level.clone()))],
                ),
            ),
        },
        InformationKind::Diagnostic => (
            IconName::CircleX,
            tokens.error,
            locale.text(MessageId::SessionDiagnostic),
        ),
        InformationKind::Marker(kind) => (
            super::rows::marker_icon(*kind),
            tokens.on_surface_variant,
            info.label.clone().unwrap_or_default(),
        ),
        InformationKind::Image => (
            IconName::FileText,
            tokens.on_surface_variant,
            locale.text(MessageId::SessionImageUnknownType),
        ),
        InformationKind::Raw => (
            IconName::TriangleAlert,
            tokens.warning,
            locale.text(MessageId::SessionRawRecord),
        ),
        InformationKind::Message(role) => (
            IconName::Info,
            tokens.on_surface_variant,
            super::locale::role(role)
                .map(|id| locale.text(id))
                .unwrap_or_else(|| role.label().to_owned()),
        ),
    };
    let color = info
        .state
        .map(|state| match state {
            super::ActivityState::Succeeded => tokens.success,
            super::ActivityState::Failed => tokens.error,
            super::ActivityState::Queued
            | super::ActivityState::Running
            | super::ActivityState::WaitingForInput => tokens.warning,
            super::ActivityState::Cancelled | super::ActivityState::Interrupted => {
                tokens.on_surface_variant
            }
        })
        .unwrap_or(color);
    if info.error {
        (
            IconName::CircleX,
            tokens.error,
            format!("{}: {label}", locale.text(MessageId::SessionMessageError)),
        )
    } else {
        (icon, color, label)
    }
}

#[cfg(test)]
pub(super) fn render(
    row: &DisplayRow,
    expanded: bool,
    style: InformationStyle<'_>,
    locale: &SessionLocale,
    geometry: Geometry,
    stamp: FrameStamp,
    toggle: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui_kit::Div {
    render_with_file_host(row, expanded, style, locale, geometry, stamp, None, toggle)
}

#[allow(clippy::too_many_arguments)]
pub(super) fn render_with_file_host(
    row: &DisplayRow,
    expanded: bool,
    style: InformationStyle<'_>,
    locale: &SessionLocale,
    geometry: Geometry,
    stamp: FrameStamp,
    file_host: Option<super::FileOpenHost>,
    toggle: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui_kit::Div {
    let tokens = style.tokens;
    let DisplayBody::Information(info) = &row.body else {
        unreachable!()
    };
    if !info.kind.supports_disclosure() {
        return render_full(row, info, style, locale, geometry, stamp, file_host);
    }
    let (icon, color, semantic) = semantic(info, tokens, locale);
    let label = gpui_kit::SharedString::from(match info.label.as_deref() {
        Some(label) => label,
        None => match info.kind {
            InformationKind::Thinking | InformationKind::Raw => semantic.as_str(),
            _ => "",
        },
    });
    let preview = if matches!(info.kind, InformationKind::Thinking) {
        gpui_kit::SharedString::default()
    } else {
        gpui_kit::SharedString::from(info.summary.preview.as_str())
    };
    let preview = if let Some(state) = info.state {
        gpui_kit::SharedString::from(super::tool_summary::bounded(&format!(
            "{} · {}",
            locale.text(super::locale::activity_state(state)),
            preview
        )))
    } else {
        preview
    };
    let accessible = if matches!(info.kind, InformationKind::Thinking) {
        semantic
    } else {
        format!(
            "{semantic}: {label} {} {preview}",
            info.summary.target.as_deref().unwrap_or_default()
        )
    };
    let accessible = gpui_kit::SharedString::from(accessible);
    let disclosure = gpui_kit::SharedString::from(locale.text(if expanded {
        MessageId::SessionCollapseRecord
    } else {
        MessageId::SessionExpandRecord
    }));
    let tool_disclosure = info.expandable;
    let line = div()
        .id("session-detail-summary")
        .test_support()
        .aria_label(accessible.clone())
        .h_flex()
        .items_center()
        .w_full()
        .min_w_0()
        .h(HEADER_HEIGHT)
        .px(theme::spacing::XS)
        .gap(theme::spacing::SM)
        .child(
            div()
                .h_flex()
                .items_center()
                .flex_shrink_0()
                .gap(theme::spacing::XS)
                .child(
                    div()
                        .id("session-detail-expand-affordance")
                        .test_support()
                        .w(px(16.))
                        .h(px(16.))
                        .flex_shrink_0()
                        .when(tool_disclosure, |d| {
                            d.aria_label(disclosure.clone()).child(
                                div()
                                    .id("session-detail-leading-chevron")
                                    .test_support()
                                    .child(
                                        Icon::new(if expanded {
                                            gpui_kit::assets::IconName::ChevronDown
                                        } else {
                                            gpui_kit::assets::IconName::ChevronRight
                                        })
                                        .size_4(),
                                    ),
                            )
                        }),
                )
                .child(
                    div()
                        .id("session-row-leading-icon")
                        .test_support()
                        .w(px(16.))
                        .h(px(16.))
                        .flex_shrink_0()
                        .text_color(color)
                        .child(Icon::new(icon).size_4()),
                ),
        )
        .child(
            div()
                .id("session-detail-text-column")
                .test_support()
                .h_flex()
                .items_center()
                .min_w_0()
                .flex_1()
                .gap(theme::spacing::SM)
                .when(!label.is_empty(), |d| {
                    d.child(
                        div()
                            .id("session-detail-action-label")
                            .test_support()
                            .aria_label(label.clone())
                            .min_w_0()
                            .flex_shrink_0()
                            .max_w(gpui_kit::relative(0.35))
                            .truncate()
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .text_color(color)
                            .child(label),
                    )
                })
                .when_some(info.summary.target.as_deref(), |d, target| {
                    d.child(
                        div()
                            .id("session-detail-target-label")
                            .test_support()
                            .aria_label(target)
                            .min_w_0()
                            .flex_shrink(1.)
                            .max_w(gpui_kit::relative(0.4))
                            .truncate()
                            .text_color(tokens.on_surface_variant)
                            .child(
                                target
                                    .rsplit(['/', '\\'])
                                    .find(|part| !part.is_empty())
                                    .unwrap_or(target)
                                    .to_owned(),
                            ),
                    )
                })
                .child(
                    div()
                        .id("session-detail-preview")
                        .test_support()
                        .aria_label(preview.clone())
                        .flex_1()
                        .min_w_0()
                        .truncate()
                        .text_color(tokens.on_surface_variant)
                        .child(preview),
                ),
        );
    let mut body = div()
        .v_flex()
        .w_full()
        .min_w_0()
        .relative()
        .text_size(theme::typography::BODY_SMALL.size)
        .line_height(theme::typography::BODY_SMALL.line_height)
        .child(row_probe(row.key, stamp, expanded, geometry.clone()));
    let header = div()
        .id(observed_kind(&info.kind))
        .test_support()
        .aria_label(accessible.clone())
        .aria_expanded(expanded)
        .w_full()
        .min_w_0();
    if info.expandable {
        body = body.child(
            header.child(
                gpui_kit::base::Button::new(format!("{}-header", row.key.disclosure()))
                    .accessibility_label(format!("{disclosure}: {accessible}"))
                    .w_full()
                    .min_w_0()
                    .cursor_pointer()
                    .hover(move |s| s.bg(tokens.hover))
                    .on_click(toggle)
                    .child(line),
            ),
        );
    } else {
        body = body.child(header.child(line));
    }
    if expanded && info.expandable {
        let section_style = sections::SectionStyle {
            information: &style,
            locale,
            geometry,
            stamp,
            expanded,
            inset: TEXT_INSET,
            labels: true,
            file_host: file_host.clone(),
        };
        for (section_index, section) in info.sections.iter().enumerate() {
            body = body.child(sections::render(
                row,
                section,
                section_index,
                &section_style,
            ));
        }
    }
    body
}

fn observed_kind(kind: &InformationKind) -> &'static str {
    match kind {
        InformationKind::Thinking => "session-thinking-detail-content",
        InformationKind::Raw => "session-raw-detail-content",
        InformationKind::Tool | InformationKind::Terminal => "session-tool-detail-content",
        InformationKind::Notice(_) => "session-notification-content",
        InformationKind::Diagnostic => "session-diagnostic-content",
        InformationKind::Marker(_) => "session-marker-content",
        _ => "session-detail-content",
    }
}

fn render_full(
    row: &DisplayRow,
    info: &InformationModel,
    style: InformationStyle<'_>,
    locale: &SessionLocale,
    geometry: Geometry,
    stamp: FrameStamp,
    file_host: Option<super::FileOpenHost>,
) -> gpui_kit::Div {
    let tokens = style.tokens;
    let (icon, color, semantic) = semantic(info, tokens, locale);
    let state = info
        .state
        .map(|state| locale.text(super::locale::activity_state(state)));
    let has_plain_detail = info
        .sections
        .iter()
        .flat_map(|section| &section.contents)
        .any(|content| content.kind == ContentKind::Text);
    let accessible = format!(
        "{semantic}: {} {} {}",
        info.label.as_deref().unwrap_or_default(),
        info.summary.preview,
        state.as_deref().unwrap_or_default()
    );
    let mut contents = div()
        .id("session-detail-text-column")
        .test_support()
        .v_flex()
        .flex_1()
        .min_w_0()
        .gap(theme::spacing::XS);
    if let Some(label) = info.label.as_ref().filter(|label| !label.is_empty()) {
        let label = gpui_kit::SharedString::from(label.as_str());
        contents = contents.child(
            div()
                .id("session-detail-summary")
                .test_support()
                .h_flex()
                .items_center()
                .min_w_0()
                .h(HEADER_HEIGHT)
                .gap(theme::spacing::SM)
                .child(
                    div()
                        .id("session-detail-action-label")
                        .test_support()
                        .aria_label(label.clone())
                        .min_w_0()
                        .truncate()
                        .text_size(theme::typography::LABEL_SMALL.size)
                        .text_color(color)
                        .child(label),
                )
                .when(
                    !has_plain_detail && !info.summary.preview.is_empty(),
                    |header| {
                        let preview = gpui_kit::SharedString::from(info.summary.preview.as_str());
                        header.child(
                            div()
                                .id("session-detail-preview")
                                .test_support()
                                .aria_label(preview.clone())
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .text_color(tokens.on_surface_variant)
                                .child(preview),
                        )
                    },
                )
                .when_some(state, |header, state| {
                    let state = gpui_kit::SharedString::from(state);
                    header.child(
                        div()
                            .id("session-detail-state")
                            .test_support()
                            .aria_label(state.clone())
                            .flex_shrink_0()
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .text_color(tokens.on_surface_variant)
                            .child(state),
                    )
                }),
        );
    }
    let section_style = sections::SectionStyle {
        information: &style,
        locale,
        geometry: geometry.clone(),
        stamp,
        expanded: false,
        inset: px(0.),
        labels: false,
        file_host,
    };
    for (index, section) in info.sections.iter().enumerate() {
        contents = contents.child(sections::render(row, section, index, &section_style));
    }
    let body = div()
        .id(observed_kind(&info.kind))
        .test_support()
        .aria_label(accessible)
        .relative()
        .h_flex()
        .items_start()
        .w_full()
        .min_w_0()
        .px(theme::spacing::XS)
        .gap(theme::spacing::SM)
        .text_size(theme::typography::BODY_SMALL.size)
        .line_height(theme::typography::BODY_SMALL.line_height)
        .child(row_probe(row.key, stamp, false, geometry))
        .child(
            div()
                .id("session-row-leading-icon")
                .test_support()
                .w(px(16.))
                .h(px(16.))
                .mt(theme::spacing::XS)
                .flex_shrink_0()
                .text_color(color)
                .child(Icon::new(icon).size_4()),
        )
        .child(contents);
    div().w_full().min_w_0().child(body)
}
