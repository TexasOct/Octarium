//! Shared header geometry and section placement for informational content.
use std::{cell::RefCell, collections::HashMap, rc::Rc, sync::Arc};

use gpui_kit::{
    App, Bounds, InteractiveElement as _, IntoElement, ParentElement as _, Pixels,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    assets::IconName,
    canvas,
    component::{
        Disableable as _, Icon, Sizable as _, StyledExt as _,
        scroll::{ScrollableElement as _, ScrollableMask},
        spinner::Spinner,
    },
    div,
    prelude::FluentBuilder as _,
    px,
};

use super::{
    content::ContentKind,
    layout,
    locale::SessionLocale,
    presentation::{
        DisplayBody, DisplayKey, DisplayRow, InformationKind, InformationModel, SectionKind,
        SourceKey,
    },
};
use crate::{
    i18n::message::{MessageId, UiValue},
    theme::{self, MaterialTokens},
};

pub const HEADER_HEIGHT: Pixels = px(26.);
pub const DISCLOSURE_HEADER_HEIGHT: Pixels = px(36.);
pub const CHAIN_MAX_HEIGHT: Pixels = px(616.);
pub const DETAIL_MAX_HEIGHT: Pixels = px(504.);

/// Approved larger reading windows, bounded by the current native viewport.
/// Group identity, disclosure and scroll ownership are intentionally unchanged.
pub(crate) fn reading_limits(window_height: Pixels) -> (Pixels, Pixels) {
    (
        CHAIN_MAX_HEIGHT.min(window_height * 0.70),
        DETAIL_MAX_HEIGHT.min(window_height * 0.60),
    )
}
pub const SEMANTIC_ICON_SLOT: Pixels = px(20.);
pub const SEMANTIC_ICON_SIZE: Pixels = px(16.);
pub const STATUS_SLOT: Pixels = px(24.);
pub(crate) const STATUS_ICON_SIZE: Pixels = px(14.);
pub(crate) const TOOL_TEXT: theme::TypeToken = theme::TypeToken {
    size: px(12.),
    line_height: px(20.),
};
pub(crate) const TOOL_PLAIN_LINE_HEIGHT: Pixels = px(20.);
/// The preview's 8 px body inset starts inside the shared text boundary.
pub const BODY_INSET: Pixels = px(24.);

/// Horizontal slot an expanded payload reserves for its copy control: the square
/// control plus `spacing::XS` of right inset. The control is absolutely
/// positioned, so the slot never reserves a row of its own.
pub const PAYLOAD_COPY_SLOT: Pixels = px(28.);

/// Side of the square copy control on an expanded payload. A square keeps the
/// glyph evenly padded on all four sides, and every copy control in the app is
/// square: this one and the dialog's icon button.
pub const PAYLOAD_COPY_CONTROL: Pixels = px(24.);

/// Direct information shares a first-line frame with its copy control. Wrapped
/// text keeps this line height while the leading icon stays on the first line.
pub const DIRECT_LINE_HEIGHT: Pixels = PAYLOAD_COPY_CONTROL;

/// Bounded tile for an inline image payload. The box is fixed so a mounted row
/// keeps its measured height while GPUI's decoded frame is still loading, and
/// `ObjectFit::Cover` crops the picture into it; the viewer opens the whole
/// frame. The accepted preview draws this payload at 120 x 84 with the
/// picture's format beside it.
pub const IMAGE_THUMBNAIL_WIDTH: Pixels = px(120.);
pub const IMAGE_THUMBNAIL_HEIGHT: Pixels = px(84.);

/// Opens one prepared payload image in the panel's full-size viewer.
pub type ImageOpenSink =
    Rc<dyn Fn(&Arc<gpui_kit::Image>, &gpui_kit::SharedString, &mut gpui_kit::App)>;

mod sections;

/// Panel command path invoked by a diagnostic retry.
pub(crate) type DiagnosticRetryAction = Rc<dyn Fn(&mut Window, &mut App)>;

/// Retry affordance offered on a diagnostic row whose origin supports it.
///
/// The origin chooses whether the control exists at all; this value only
/// carries the panel command path and its current eligibility.
#[non_exhaustive]
pub(crate) struct DiagnosticRetry {
    pub enabled: bool,
    pub action: DiagnosticRetryAction,
}

#[non_exhaustive]
pub struct InformationStyle<'a> {
    pub tokens: &'a MaterialTokens,
    pub mono: gpui_kit::SharedString,
    pub selection_focus: &'a gpui_kit::FocusHandle,
    /// `None` in the test-only direct renders; the mounted panel always
    /// supplies the viewer sink.
    pub open_image: Option<ImageOpenSink>,
    pub(crate) detail_height: Pixels,
    pub(crate) resized: Option<super::stream_render::PayloadResized>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub struct FrameStamp {
    pub revision: u64,
    pub navigation: u64,
    pub mount: u64,
}
#[derive(Clone, Debug)]
#[non_exhaustive]
pub struct RowGeometry {
    pub stamp: FrameStamp,
    pub expanded: bool,
    pub bounds: Bounds<Pixels>,
    pub sections: HashMap<SourceKey, Bounds<Pixels>>,
}
pub type Geometry = Rc<RefCell<HashMap<DisplayKey, RowGeometry>>>;

pub(crate) fn row_probe(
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
    let (icon, color, label) = semantic_kind(info, tokens, locale);
    if info.error && !info.kind.is_tool() {
        (
            IconName::CircleX,
            tokens.error,
            format!("{}: {label}", locale.text(MessageId::SessionMessageError)),
        )
    } else {
        (icon, color, label)
    }
}

/// The latest action's label is independent of a group-wide failure. Ordinary
/// child rows add their own error treatment through `semantic` above.
fn semantic_kind(
    info: &InformationModel,
    tokens: &MaterialTokens,
    locale: &SessionLocale,
) -> (IconName, gpui_kit::Hsla, String) {
    let (icon, color, label) = match &info.kind {
        InformationKind::ExecutionCode | InformationKind::CodePreview => (
            IconName::Code,
            tokens.on_surface_variant,
            locale.text(MessageId::SessionPayloadCode),
        ),
        InformationKind::Tool => (
            match info.summary.category {
                octarium_domain::session::tool::ToolCategory::Edit
                | octarium_domain::session::tool::ToolCategory::Write => IconName::Code,
                _ if info.summary.target.is_some() => IconName::FileText,
                _ => IconName::Settings2,
            },
            tokens.on_surface_variant,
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
            tokens.on_surface_variant,
            locale.text(MessageId::SessionRoleBash),
        ),
        InformationKind::Hook { state, live } => (
            match state {
                octarium_domain::session::hook::HookState::Running => IconName::Clock,
                octarium_domain::session::hook::HookState::Completed => IconName::Check,
                octarium_domain::session::hook::HookState::Failed => IconName::CircleX,
                octarium_domain::session::hook::HookState::Blocked => IconName::TriangleAlert,
                octarium_domain::session::hook::HookState::Stopped => IconName::CircleMinus,
            },
            match state {
                octarium_domain::session::hook::HookState::Failed => tokens.error,
                octarium_domain::session::hook::HookState::Blocked => tokens.warning,
                _ => tokens.on_surface_variant,
            },
            format!(
                "{} · {}",
                locale.text(MessageId::SessionHook),
                locale.text(super::locale::hook_state(*state, *live))
            ),
        ),
        InformationKind::HookRetention { omitted } => (
            IconName::Info,
            tokens.on_surface_variant,
            locale.tr(
                MessageId::SessionHookRetention,
                &[("count", UiValue::Text(omitted.to_string()))],
            ),
        ),
        InformationKind::Compaction => (
            IconName::Info,
            tokens.on_surface_variant,
            locale.text(if info.state == Some(super::ActivityState::Running) {
                MessageId::SessionCompactionRunning
            } else {
                MessageId::SessionCompactionTitle
            }),
        ),
        // Keep the record kind verbatim; only the group's activity summary is localized.
        InformationKind::Thinking => (
            IconName::Brain,
            tokens.on_surface_variant,
            "Thinking".to_owned(),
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
        InformationKind::Diagnostic(_) => (
            IconName::CircleX,
            tokens.error,
            locale.text(MessageId::SessionDiagnostic),
        ),
        InformationKind::MessageError => (
            IconName::CircleX,
            tokens.error,
            locale.text(MessageId::SessionMessageError),
        ),
        InformationKind::Marker(kind) => (
            super::rows::marker_icon(*kind).into(),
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
    let color = if info.kind.is_tool() {
        match info.state {
            Some(super::ActivityState::Failed) => tokens.error,
            Some(super::ActivityState::Running) => tokens.primary,
            Some(super::ActivityState::WaitingForInput | super::ActivityState::Interrupted) => {
                tokens.warning
            }
            _ => color,
        }
    } else {
        info.state
            .map(|state| state_color(state, tokens))
            .unwrap_or(color)
    };
    (icon, color, label)
}

/// Semantic color for an activity state. The leading icon and the trailing
/// state label share it so one state reads the same in both places.
fn state_color(state: super::ActivityState, tokens: &MaterialTokens) -> gpui_kit::Hsla {
    match state {
        super::ActivityState::Succeeded => tokens.success,
        super::ActivityState::Failed => tokens.error,
        super::ActivityState::Queued
        | super::ActivityState::Running
        | super::ActivityState::WaitingForInput => tokens.warning,
        super::ActivityState::Cancelled | super::ActivityState::Interrupted => {
            tokens.on_surface_variant
        }
    }
}

/// Tool and Thinking labels use the secondary foreground. Other records keep
/// their normal or error foreground; activity colors belong to the glyphs.
fn label_color(info: &InformationModel, tokens: &MaterialTokens) -> gpui_kit::Hsla {
    if info.error && !info.kind.is_tool() {
        tokens.error
    } else if info.kind.is_tool()
        || matches!(
            info.kind,
            InformationKind::Thinking
                | InformationKind::ExecutionCode
                | InformationKind::CodePreview
        )
    {
        tokens.on_surface_variant
    } else {
        tokens.on_surface
    }
}

fn tool_status(
    state: super::ActivityState,
    text: String,
    tokens: &MaterialTokens,
) -> gpui_kit::AnyElement {
    let (icon, color) = match state {
        super::ActivityState::Succeeded => (IconName::Check, tokens.success),
        super::ActivityState::Failed => (IconName::CircleX, tokens.error),
        super::ActivityState::Running => (IconName::LoaderCircle, tokens.primary),
        super::ActivityState::Queued => (IconName::Clock, tokens.on_surface_variant),
        super::ActivityState::WaitingForInput => (IconName::Clock, tokens.warning),
        super::ActivityState::Cancelled => (IconName::CircleMinus, tokens.on_surface_variant),
        super::ActivityState::Interrupted => (IconName::TriangleAlert, tokens.warning),
    };
    let glyph = if state == super::ActivityState::Running {
        Spinner::new()
            .icon(icon)
            .with_size(STATUS_ICON_SIZE)
            .color(color)
            .into_any_element()
    } else {
        Icon::new(icon).size(STATUS_ICON_SIZE).into_any_element()
    };
    div()
        .id("session-detail-state")
        .test_support()
        .aria_label(text.clone())
        .size(SEMANTIC_ICON_SIZE)
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .text_color(color)
        .tooltip(move |window, cx| {
            octarium_component::overlay::tooltip(text.clone()).build(window, cx)
        })
        .child(glyph)
        .into_any_element()
}

/// Secondary disclosure: a quiet, single-line latest action. Its children use
/// the ordinary information renderer and keep their own payload disclosures.
pub(crate) fn render_group(
    row: &DisplayRow,
    group: &super::groups::Group,
    expanded: bool,
    tokens: &MaterialTokens,
    locale: &SessionLocale,
    toggle: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui_kit::AnyElement {
    let DisplayBody::Information(info) = &row.body else {
        unreachable!()
    };
    let (_, _, semantic) = semantic_kind(info, tokens, locale);
    let action = if matches!(info.kind, InformationKind::Thinking) {
        ""
    } else {
        info.label
            .as_deref()
            .filter(|s| !s.is_empty())
            .unwrap_or(&semantic)
    };
    let detail = [
        action,
        info.summary.target.as_deref().unwrap_or_default(),
        &info.summary.preview,
    ]
    .into_iter()
    .filter(|s| !s.is_empty())
    .collect::<Vec<_>>()
    .join(" · ");
    let show_detail = group.summary.is_active() && !detail.is_empty();
    let code = group.children.iter().find_map(|row| match &row.body {
        DisplayBody::Information(info) if info.kind.is_code() => Some(info),
        _ => None,
    });
    let summary = code
        .map(|info| {
            format!(
                "{} · {}",
                locale.text(MessageId::SessionPayloadCode),
                info.summary.preview
            )
        })
        .unwrap_or_else(|| group.summary.text(locale));
    let latest = if show_detail {
        format!("{summary} · {detail}")
    } else {
        summary.clone()
    };
    let disclosure = locale.text(if expanded {
        MessageId::SessionCollapseActions
    } else {
        MessageId::SessionExpandActions
    });
    // These are canonical displayed records: paired calls/results already own
    // one child. Do not count raw envelopes, output lines, or example tests.
    let count = locale.tr(
        MessageId::SessionOperationsCount,
        &[("count", UiValue::Unsigned(group.children.len() as u64))],
    );
    let label = format!("{disclosure}: {latest} · {count}");
    div()
        .id("session-activity-group")
        .test_support()
        .aria_label(label.clone())
        .aria_expanded(expanded)
        .w_full()
        .min_w_0()
        .child(
            octarium_component::controls::content_button(format!("{}-header", row.key.disclosure()))
                .accessibility_label(label)
                .w_full()
                .min_w_0()
                .justify_start()
                .cursor_pointer()
                .rounded(theme::shape::ROW)
                .hover(move |s| s.bg(tokens.hover))
                .tooltip(move |window, cx| {
                    octarium_component::overlay::tooltip(disclosure.clone()).build(window, cx)
                })
                .on_click(toggle)
                .child(
                    div()
                        .h_flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .h(DISCLOSURE_HEADER_HEIGHT)
                        .pl(layout::TEXT_INSET)
                        .pr(layout::TEXT_INSET)
                        .gap(theme::spacing::SM)
                        .text_size(TOOL_TEXT.size)
                        .line_height(TOOL_TEXT.line_height)
                        .text_color(tokens.on_surface_variant)
                        .child(
                            div()
                                .size(SEMANTIC_ICON_SLOT)
                                .flex_shrink_0()
                                .flex()
                                .items_center()
                                .justify_center()
                                .child(
                                    Icon::new(if expanded {
                                        IconName::ChevronDown
                                    } else {
                                        IconName::ChevronRight
                                    })
                                    .size(SEMANTIC_ICON_SIZE),
                                ),
                        )
                        .child(
                            div()
                                .id("session-activity-latest")
                                .test_support()
                                .aria_label(latest.clone())
                                .flex_1()
                                .min_w_0()
                                .h_flex()
                                .items_center()
                                .gap(theme::spacing::SM)
                                .overflow_hidden()
                                .child(
                                    div()
                                        .id("session-activity-summary")
                                        .test_support()
                                        .aria_label(summary.clone())
                                        .min_w_0()
                                        .when(show_detail, |s| {
                                            s.max_w(gpui_kit::relative(0.65)).flex_shrink_0()
                                        })
                                        .when(!show_detail, |s| s.flex_1())
                                        .truncate()
                                        .child(summary),
                                )
                                .when(show_detail, |s| {
                                    s.child(
                                        div()
                                            .id("session-activity-target")
                                            .test_support()
                                            .aria_label(detail.clone())
                                            .flex_1()
                                            .min_w_0()
                                            .truncate()
                                            .child(detail),
                                    )
                                }),
                        )
                        .child(
                            div()
                                .id("session-activity-count")
                                .test_support()
                                .aria_label(count.clone())
                                .flex_shrink_0()
                                .child(count),
                        ),
                ),
        )
        .into_any_element()
}

#[cfg(any(test, feature = "test-support"))]
pub fn render(
    row: &DisplayRow,
    expanded: bool,
    style: InformationStyle<'_>,
    locale: &SessionLocale,
    geometry: Geometry,
    stamp: FrameStamp,
    toggle: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui_kit::Div {
    render_with_file_host(
        row, expanded, style, locale, geometry, stamp, None, None, None, None, toggle,
    )
}

#[allow(clippy::too_many_arguments)]
pub(crate) fn render_with_file_host(
    row: &DisplayRow,
    expanded: bool,
    style: InformationStyle<'_>,
    locale: &SessionLocale,
    geometry: Geometry,
    stamp: FrameStamp,
    file_host: Option<super::FileOpenHost>,
    diagnostic_retry: Option<DiagnosticRetry>,
    detail_scroll: Option<super::scroller::TranscriptScrollbarHandle<gpui_kit::ScrollHandle>>,
    tool_timer: Option<gpui_kit::AnyElement>,
    toggle: impl Fn(&gpui_kit::ClickEvent, &mut Window, &mut App) + 'static,
) -> gpui_kit::Div {
    let tokens = style.tokens;
    let DisplayBody::Information(info) = &row.body else {
        unreachable!()
    };
    if !info.kind.supports_disclosure() {
        return render_full(
            row,
            info,
            style,
            locale,
            geometry,
            stamp,
            file_host,
            diagnostic_retry,
        );
    }
    let (icon, color, semantic) = semantic(info, tokens, locale);
    let label = gpui_kit::SharedString::from(match info.label.as_deref() {
        Some(label) => label,
        None => match info.kind {
            InformationKind::Thinking
            | InformationKind::Compaction
            | InformationKind::HookRetention { .. }
            | InformationKind::Raw
            | InformationKind::ExecutionCode
            | InformationKind::CodePreview
            | InformationKind::Message(
                crate::domain::session::message::MessageRole::CompactionSummary,
            ) => semantic.as_str(),
            _ => "",
        },
    });
    let preview = if matches!(info.kind, InformationKind::Thinking) {
        gpui_kit::SharedString::from(super::tool_summary::bounded(
            info.sections
                .iter()
                .flat_map(|section| &section.contents)
                .map(|content| content.text.as_ref())
                .find(|text| !text.trim().is_empty())
                .unwrap_or_default(),
        ))
    } else {
        gpui_kit::SharedString::from(info.summary.preview.as_str())
    };
    // The state is no longer folded into the preview. Prefixing it spent part of
    // the preview's 60-character budget on every row and put the state text in
    // competition with the summary it was annotating.
    let state_text = info
        .state
        .map(|state| locale.text(super::locale::activity_state(state)));
    let accessible = if matches!(info.kind, InformationKind::Thinking) {
        format!("{semantic} · {preview}")
    } else {
        format!(
            "{semantic}: {label} {} {preview} {}",
            info.summary.target.as_deref().unwrap_or_default(),
            state_text.as_deref().unwrap_or_default()
        )
    };
    let accessible = gpui_kit::SharedString::from(accessible);
    let disclosure = gpui_kit::SharedString::from(locale.text(if expanded {
        MessageId::SessionCollapseRecord
    } else {
        MessageId::SessionExpandRecord
    }));
    let tool_disclosure = info.expandable;
    // A real activity outcome must remain visible even while the row is hovered.
    let swap_semantic = tool_disclosure && !(info.kind.is_tool() && info.state.is_some());
    let hover_group =
        gpui_kit::SharedString::from(format!("{}-disclosure-hover", row.key.disclosure()));
    let label_tone = label_color(info, tokens);
    let mono = style.mono.clone();
    let line = div()
        .id("session-detail-summary")
        .test_support()
        .aria_label(accessible.clone())
        .h_flex()
        .items_center()
        .w_full()
        .min_w_0()
        .h(DISCLOSURE_HEADER_HEIGHT)
        .pl(layout::TEXT_INSET)
        .pr(BODY_INSET)
        .rounded(theme::shape::ROW)
        .text_size(TOOL_TEXT.size)
        .line_height(TOOL_TEXT.line_height)
        .gap(theme::spacing::SM)
        .child(
            div()
                .size(SEMANTIC_ICON_SLOT)
                .flex_shrink_0()
                .relative()
                .flex()
                .items_center()
                .justify_center()
                .child(
                    div()
                        .id("session-row-leading-icon")
                        .test_support()
                        .size(SEMANTIC_ICON_SLOT)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_color(color)
                        .when(swap_semantic, |icon| {
                            icon.group_hover(hover_group.clone(), |style| style.invisible())
                        })
                        .child(
                            div()
                                .id("session-row-semantic-glyph")
                                .test_support()
                                .size(SEMANTIC_ICON_SIZE)
                                .child(
                                    if info.kind.is_tool()
                                        || info.kind == InformationKind::Compaction
                                    {
                                        if let Some((state, text)) =
                                            info.state.zip(state_text.clone())
                                        {
                                            tool_status(state, text, tokens)
                                        } else {
                                            Icon::new(icon)
                                                .size(SEMANTIC_ICON_SIZE)
                                                .into_any_element()
                                        }
                                    } else {
                                        Icon::new(icon).size(SEMANTIC_ICON_SIZE).into_any_element()
                                    },
                                ),
                        ),
                )
                .when(tool_disclosure, |slot| {
                    slot.child(
                        div()
                            .id("session-detail-expand-affordance")
                            .test_support()
                            .absolute()
                            .inset_0()
                            .aria_label(disclosure.clone())
                            .text_color(tokens.on_surface_variant)
                            .invisible()
                            .when(swap_semantic, |chevron| {
                                chevron.group_hover(hover_group.clone(), |style| style.visible())
                            })
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .id("session-detail-leading-chevron")
                                    .test_support()
                                    .size(SEMANTIC_ICON_SIZE)
                                    .child(
                                        Icon::new(if expanded {
                                            IconName::ChevronDown
                                        } else {
                                            IconName::ChevronRight
                                        })
                                        .size(SEMANTIC_ICON_SIZE),
                                    ),
                            ),
                    )
                }),
        )
        .child(
            div()
                .id("session-detail-text-column")
                .test_support()
                .h_flex()
                .items_baseline()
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
                            .text_size(TOOL_TEXT.size)
                            .when(info.kind.is_tool(), |label| label.font_family(mono.clone()))
                            .text_color(label_tone)
                            .child(label),
                    )
                })
                .when_some(info.summary.target.as_deref(), |d, target| {
                    let full_target = target.to_owned();
                    d.child(
                        div()
                            .id("session-detail-target-label")
                            .test_support()
                            .aria_label(target)
                            .min_w_0()
                            .flex_shrink(1.)
                            .when(!preview.is_empty(), |target| {
                                target.max_w(gpui_kit::relative(0.4))
                            })
                            .when(preview.is_empty(), |target| target.flex_1())
                            .truncate()
                            .font_family(mono.clone())
                            .text_color(tokens.on_surface_variant)
                            .tooltip(move |window, cx| {
                                octarium_component::overlay::tooltip(full_target.clone())
                                    .build(window, cx)
                            })
                            .child(target.to_owned()),
                    )
                })
                .child(
                    div()
                        .id("session-detail-preview")
                        .test_support()
                        .aria_label(preview.clone())
                        .when(!preview.is_empty(), |preview| preview.flex_1())
                        .when(preview.is_empty(), |preview| {
                            preview.w(px(0.)).flex_shrink_0()
                        })
                        .min_w_0()
                        .truncate()
                        .font_family(mono)
                        .text_color(tokens.on_surface_variant)
                        .child(preview),
                ),
        )
        .when_some(tool_timer, |line, timer| {
            let tooltip = locale.text(MessageId::SessionToolObservedDuration);
            line.child(
                div()
                    .id("session-tool-time-lane")
                    .test_support()
                    .flex_shrink_0()
                    .tooltip(move |window, cx| {
                        octarium_component::overlay::tooltip(tooltip.clone()).build(window, cx)
                    })
                    .child(timer),
            )
        })
        .when(matches!(info.kind, InformationKind::Hook { .. }), |line| {
            let InformationKind::Hook { state, live } = info.kind else {
                unreachable!()
            };
            let text = locale.text(super::locale::hook_state(state, live));
            line.child(
                div()
                    .id("session-hook-state")
                    .test_support()
                    .aria_label(text.clone())
                    .flex_shrink_0()
                    .text_size(theme::typography::LABEL_SMALL.size)
                    .text_color(label_tone)
                    .child(text),
            )
        })
        .when(!info.kind.is_tool(), |line| {
            line.when_some(info.state.zip(state_text), |line, (state, text)| {
                if info.kind == InformationKind::Compaction {
                    line.child(
                        div()
                            .id("session-compaction-state")
                            .test_support()
                            .aria_label(text.clone())
                            .text_size(theme::typography::LABEL_SMALL.size)
                            .text_color(tokens.on_surface_variant)
                            .child(text),
                    )
                } else {
                    line.child(tool_status(state, text, tokens))
                }
            })
        });
    let mut body = div()
        .v_flex()
        .w_full()
        .min_w_0()
        .relative()
        .group(hover_group)
        .text_size(theme::typography::BODY_SMALL.size)
        .line_height(theme::typography::BODY_SMALL.line_height)
        .when(matches!(info.kind, InformationKind::Thinking), |body| {
            body.line_height(TOOL_TEXT.line_height)
        })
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
                octarium_component::controls::content_button(format!(
                    "{}-header",
                    row.key.disclosure()
                ))
                .accessibility_label(format!("{disclosure}: {accessible}"))
                .w_full()
                .min_w_0()
                .cursor_pointer()
                .rounded(theme::shape::ROW)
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
            inset: BODY_INSET,
            right_inset: BODY_INSET,
            labels: true,
            file_host: file_host.clone(),
        };
        let mut expanded_body = div()
            .v_flex()
            .w_full()
            .min_w_0()
            .pb(theme::spacing::SM)
            .gap(theme::spacing::SM);
        let mut ordered_sections = info.sections.iter().enumerate().collect::<Vec<_>>();
        if matches!(
            info.state,
            Some(
                crate::domain::ActivityState::Succeeded
                    | crate::domain::ActivityState::Failed
                    | crate::domain::ActivityState::Cancelled
                    | crate::domain::ActivityState::Interrupted
            )
        ) && info
            .sections
            .iter()
            .any(|section| section.kind == SectionKind::Output)
        {
            // Keep original section indexes/source identities; only settled
            // reading order changes, not call/result pairing or canonical rows.
            ordered_sections.sort_by_key(|(_, section)| match section.kind {
                SectionKind::Output => 0,
                SectionKind::Detail | SectionKind::TerminalMetadata => 1,
                SectionKind::Input => 2,
                SectionKind::Source => 3,
            });
        }
        for (section_index, section) in ordered_sections {
            expanded_body = expanded_body.child(sections::render(
                row,
                section,
                section_index,
                &section_style,
            ));
        }
        let scrollbar = detail_scroll.unwrap_or_else(|| {
            super::scroller::TranscriptScrollbarHandle::detached(gpui_kit::ScrollHandle::default())
        });
        let scroll = scrollbar.handle();
        body = body.child(
            div()
                .id(format!("{}-detail-viewport", row.key.disclosure()))
                .test_support()
                .w_full()
                .min_w_0()
                .max_h(style.detail_height)
                .relative()
                .overflow_hidden()
                .child(
                    div()
                        .id(format!("{}-detail-scroll-area", row.key.disclosure()))
                        .w_full()
                        .min_w_0()
                        .max_h(style.detail_height)
                        .overflow_hidden()
                        .track_scroll(scroll)
                        .child(expanded_body.flex_shrink_0()),
                )
                .vertical_scrollbar(&scrollbar)
                .child(
                    ScrollableMask::new(gpui_kit::Axis::Vertical, &scrollbar)
                        .id(format!("{}-detail-mask", row.key.disclosure())),
                ),
        );
    }
    body
}

fn observed_kind(kind: &InformationKind) -> &'static str {
    match kind {
        InformationKind::ExecutionCode | InformationKind::CodePreview => {
            "session-code-detail-content"
        }
        InformationKind::Thinking => "session-thinking-detail-content",
        InformationKind::Compaction => "session-compaction-content",
        InformationKind::Raw => "session-raw-detail-content",
        InformationKind::Tool | InformationKind::Terminal => "session-tool-detail-content",
        InformationKind::Notice(_) => "session-notification-content",
        InformationKind::Diagnostic(_) => "session-diagnostic-content",
        InformationKind::MessageError => "session-message-error-content",
        InformationKind::Marker(_) => "session-marker-content",
        _ => "session-detail-content",
    }
}

#[allow(clippy::too_many_arguments)]
fn render_full(
    row: &DisplayRow,
    info: &InformationModel,
    style: InformationStyle<'_>,
    locale: &SessionLocale,
    geometry: Geometry,
    stamp: FrameStamp,
    file_host: Option<super::FileOpenHost>,
    diagnostic_retry: Option<DiagnosticRetry>,
) -> gpui_kit::Div {
    let tokens = style.tokens;
    let (icon, color, semantic) = semantic(info, tokens, locale);
    let state = info
        .state
        .map(|state| locale.text(super::locale::activity_state(state)));
    let state_tone = info.state.map(|state| state_color(state, tokens));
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
    let label = info
        .label
        .as_deref()
        .filter(|label| !label.is_empty())
        .or_else(|| {
            (info.kind == InformationKind::MessageError
                && info
                    .sections
                    .iter()
                    .all(|section| section.contents.is_empty()))
            .then_some(semantic.as_str())
        });
    if let Some(label) = label {
        let label = gpui_kit::SharedString::from(label);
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
                            .text_color(state_tone.unwrap_or(tokens.on_surface_variant))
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
        // Direct information uses the shared semantic text column, so its
        // payloads keep aligning with the label above them.
        // Only the disclosure path indents its body away from that column.
        inset: px(0.),
        // The direct-information body already carries the shared right inset.
        right_inset: px(0.),
        labels: false,
        file_host,
    };
    for (index, section) in info.sections.iter().enumerate() {
        contents = contents.child(sections::render(row, section, index, &section_style));
    }
    // A failure whose typed origin can be re-run gets exactly one retry
    // control, on the diagnostic's own row. The payload above reserves its
    // copy slot, so this control sits on the line below the message and never
    // competes with the copy affordance. Non-retryable origins render none.
    if let InformationKind::Diagnostic(origin) = &info.kind
        && origin.is_retryable()
        && let Some(retry) = diagnostic_retry
    {
        let label = locale.text(MessageId::SessionDiagnosticRetry);
        contents = contents.child(
            div().h_flex().items_center().gap(theme::spacing::SM).child(
                octarium_component::controls::button(format!(
                    "{}-diagnostic-retry",
                    row.key.disclosure()
                ))
                .outline()
                .compact()
                .label(label.clone())
                .accessibility_label(label)
                .disabled(!retry.enabled)
                .on_click(move |_, window, cx| (retry.action)(window, cx)),
            ),
        );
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
        .px(layout::TEXT_INSET)
        .gap(theme::spacing::SM)
        .text_size(theme::typography::BODY_SMALL.size)
        .line_height(DIRECT_LINE_HEIGHT)
        .child(row_probe(row.key, stamp, false, geometry))
        .child(
            div()
                .id("session-row-leading-icon")
                .test_support()
                .w(SEMANTIC_ICON_SLOT)
                .h(if label.is_some() {
                    HEADER_HEIGHT
                } else {
                    DIRECT_LINE_HEIGHT
                })
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_center()
                .text_color(color)
                .child(
                    div()
                        .id("session-row-semantic-glyph")
                        .test_support()
                        .size(SEMANTIC_ICON_SIZE)
                        .child(Icon::new(icon).size(SEMANTIC_ICON_SIZE)),
                ),
        )
        .child(contents);
    div().w_full().min_w_0().child(body)
}

impl<'a> InformationStyle<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        tokens: &'a MaterialTokens,
        mono: gpui_kit::SharedString,
        selection_focus: &'a gpui_kit::FocusHandle,
        open_image: Option<ImageOpenSink>,
    ) -> Self {
        Self {
            tokens,
            mono,
            selection_focus,
            open_image,
            detail_height: DETAIL_MAX_HEIGHT,
            resized: None,
        }
    }
}

impl FrameStamp {
    #[allow(clippy::too_many_arguments)]
    pub fn new(revision: u64, navigation: u64, mount: u64) -> Self {
        Self {
            revision,
            navigation,
            mount,
        }
    }
}
