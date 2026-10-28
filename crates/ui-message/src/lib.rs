//! Stream rendering, synchronization and viewport restoration; no session host access.
pub use input as transcript_input;
use minipi_domain as domain;
use minipi_i18n as i18n;
use minipi_ui_theme as theme;
pub mod content;
mod document;
pub mod groups;
pub mod image_memory;
mod image_tile;
pub mod image_viewer;
pub mod information;
pub mod input;
pub mod layout;
pub mod locale;
#[path = "projection.rs"]
pub mod presentation;
pub mod rows;
pub mod scroller;
mod skill;
#[path = "owner.rs"]
pub mod stream_owner;
#[path = "render.rs"]
pub mod stream_render;
#[cfg(test)]
mod tests;
mod tool_summary;
mod tool_time;
pub mod work_time;
use gpui_kit::{
    InteractiveElement as _, IntoElement, ListOffset, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, StyledExt as _,
        scroll::{ScrollableElement as _, ScrollableMask},
    },
    div,
    prelude::FluentBuilder as _,
    px,
};
use minipi_domain::session::message::ExtensionNotificationLevel;
use minipi_ui_text::markdown::{FileOpenHost, FileOpenSink};

use self::{
    information::FrameStamp,
    presentation::{DisplayBody, DisplayRow, SourceKey},
    stream_render::{DisclosureRead, TranscriptEvent, TranscriptEvents},
};
use crate::{domain::ActivityState, i18n::message::MessageId, theme::MaterialTokens};

#[non_exhaustive]
pub struct RestoreRequest {
    key: presentation::DisplayKey,
    revision: u64,
    navigation: u64,
    width: gpui_kit::Pixels,
    expanded: bool,
    geometry_retries: u8,
}

#[cfg(any(test, feature = "test-support"))]
impl RestoreRequest {
    pub fn source_layout(&self) -> (presentation::DisplayKey, gpui_kit::Pixels) {
        (self.key, self.width)
    }
}

#[non_exhaustive]
pub struct ConversationRender<'a> {
    pub state: stream_render::TranscriptInput<'a>,
    pub locale: &'a locale::SessionLocale,
    pub focus: &'a gpui_kit::FocusHandle,
    pub file_open: Option<&'a FileOpenSink>,
    pub file_images: Option<&'a minipi_ui_text::image::ImageLoader>,
    pub events: TranscriptEvents,
    pub expanded: DisclosureRead,
    pub retry_enabled: bool,
    pub mounts: bool,
    pub refresh_renderer: bool,
    pub tokens: &'a MaterialTokens,
    #[cfg(any(test, feature = "test-support"))]
    pub performance: PerformanceObserver,
}

pub fn render_conversation(
    render: ConversationRender<'_>,
    window: &mut Window,
    cx: &mut gpui_kit::App,
) -> gpui_kit::Div {
    let ConversationRender {
        state,
        locale,
        focus,
        file_open,
        file_images,
        events,
        expanded: disclosure_read,
        retry_enabled,
        mounts,
        refresh_renderer,
        tokens,
        #[cfg(any(test, feature = "test-support"))]
        performance,
    } = render;
    if !mounts {
        return div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .v_flex()
            .items_center()
            .justify_center()
            .text_color(tokens.on_surface_variant)
            .child(locale.text(MessageId::SessionSuspended));
    }
    let limits = information::reading_limits(window.viewport_size().height);
    let reading_changed = state
        .reading_geometry
        .is_some_and(|geometry| geometry.reading_limits.replace(Some(limits)) != Some(limits));
    if reading_changed {
        for group in state.activity_groups.borrow().headers.values() {
            group.scroll.remeasure_items(0..group.children.len());
        }
        state.scroller.update(cx, |scroller, cx| {
            scroller.remeasure_items(0..scroller.item_count(), cx);
        });
    }
    if !refresh_renderer && !reading_changed {
        return div().flex_1().min_h_0().min_w_0().v_flex().child(
            div()
                .id("session-conversation")
                .test_support()
                .aria_label(locale.text(MessageId::SessionConversation))
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(state.scroller.clone()),
        );
    }
    let projection = state.activity_groups.clone();
    let work_timer = state.work_timer.clone();
    let rows = disclosure_read.clone();
    let file_host = file_open.map(|open| FileOpenHost {
        anchor: None,
        images: file_images.cloned(),
        label: locale.text(MessageId::FileOpenFile).into(),
        open: open.clone(),
    });
    let locale = locale.clone();
    let geometry = state.geometry.clone();
    // One sink per composition; each visible image payload clones the `Rc`
    // instead of rebuilding the event closure on every row render.
    let open_image: Option<information::ImageOpenSink> = {
        let events = events.clone();
        Some(std::rc::Rc::new(
            move |image: &std::sync::Arc<gpui_kit::Image>,
                  text: &gpui_kit::SharedString,
                  cx: &mut gpui_kit::App| {
                events(TranscriptEvent::OpenImage(image.clone(), text.clone()), cx);
            },
        ))
    };
    let selection_focus = focus.clone();
    let scroller = state.scroller.downgrade();
    let stamp = FrameStamp {
        revision: projection.borrow().revision,
        navigation: state.scroller.read(cx).navigation(),
        mount: state.mount_revision,
    };
    let navigation = state.scroller.read(cx).scrollbar_handle();
    // ListState mutably borrows its geometry while building visible rows. Read
    // the committed viewport here, before entering that callback, as the shared
    // scroller/reading-column contract requires.
    let reading_width = state.scroller.read(cx).reading_column().text_width();
    let (chain_height, detail_height) = limits;
    let information_rows = std::rc::Rc::new(stream_render::InformationRows {
        expanded: disclosure_read,
        events: events.clone(),
        locale: locale.clone(),
        geometry: geometry.clone(),
        focus: selection_focus.clone(),
        open_image: open_image.clone(),
        file_host: file_host.clone(),
        retry_enabled,
        scrolls: state.detail_scrolls.clone(),
        navigation: navigation.clone(),
        tool_timers: state.scroller.read(cx).tool_timers.clone(),
        detail_height,
    });
    let row_render_observer = state.row_render_observer.clone();
    #[cfg(any(test, feature = "test-support"))]
    let rendered_rows = state.rendered_rows.clone();
    #[cfg(any(test, feature = "test-support"))]
    let row_performance = performance.clone();
    div().flex_1().min_h_0().min_w_0().v_flex().child(
        div()
            .id("session-conversation")
            .test_support()
            .aria_label(locale.text(MessageId::SessionConversation))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(scroller::render(
                state.scroller.clone(),
                locale.text(MessageId::SessionJumpLatest).into(),
                move |index, _window, cx| {
                    // Hold one shared projection borrow for the whole row build.
                    // The row used to copy its `DisplayBody` and section vectors
                    // on every visible repaint.
                    let shared_projection = projection.clone();
                    let projection = projection.borrow();
                    let stamp = FrameStamp {
                        navigation: scroller
                            .upgrade()
                            .map(|state| state.read(cx).navigation())
                            .unwrap_or(stamp.navigation),
                        revision: projection.revision,
                        ..stamp
                    };
                    #[cfg(any(test, feature = "test-support"))]
                    let started = std::time::Instant::now();
                    #[cfg(any(test, feature = "test-support"))]
                    {
                        rendered_rows.borrow_mut().push(index);
                        row_performance(PerformanceEvent::RowProjection);
                    }
                    let observer = row_render_observer.borrow().clone();
                    if let Some(observer) = observer {
                        observer(index);
                    }
                    // No ListState borrow or payload formatting inside paint.
                    let row = &projection.rows[index];
                    // Retained callbacks can outlive the composition snapshot on
                    // pane resize. The existing row probe records column bounds
                    // without borrowing ListState; prefer its committed width.
                    let reading_width = geometry
                        .borrow()
                        .get(&row.key)
                        .map(|row| {
                            (row.bounds.size.width - layout::TEXT_INSET * 2.).max(px(0.))
                        })
                        .unwrap_or(reading_width);
                    // Shared across the aria label, probe scope and element id.
                    let disclosure = gpui_kit::SharedString::from(row.key.disclosure());
                    let expanded = rows(row.key, cx);
                    let tokens = MaterialTokens::current(cx);
                    let body = if let Some(group) = projection.headers.get(&row.key) {
                        let header_events = events.clone();
                        let key = row.key;
                        let header = information::render_group(
                            row,
                            group,
                            expanded,
                            &tokens,
                            &locale,
                            move |_, _, cx| {
                                header_events(TranscriptEvent::ToggleGroup(key), cx);
                            },
                        );
                        let mut chain = div().v_flex().w_full().min_w_0().child(header);
                        if expanded {
                            let nested_scrollbar = navigation.for_handle(group.scroll.clone());
                            let height =
                                groups::viewport_height(&group.scroll, group.children.len(), chain_height);
                            let measured_scroll = group.scroll.clone();
                            let child_count = group.children.len();
                            let measured_events = events.clone();
                            let nested_projection = shared_projection;
                            let renderer = information_rows.clone();
                            let inner =
                                gpui_kit::list(group.scroll.clone(), move |index, _, cx| {
                                    let projection = nested_projection.borrow();
                                    let Some(group) = projection.headers.get(&key) else {
                                        return div().into_any_element();
                                    };
                                    let row = &group.children[index];
                                    let expanded = (renderer.expanded)(row.key, cx);
                                    let compatibility_id = row
                                        .sources
                                        .first()
                                        .and_then(|source| source.timeline_index)
                                        .filter(|_| {
                                            row.sources
                                                .first()
                                                .is_some_and(|source| source.block_index == 0)
                                        })
                                        .map(rows::row_key)
                                        .unwrap_or_else(|| {
                                            format!("session-display-row-{}", row.key.0)
                                        });
                                    div()
                                        .id(compatibility_id)
                                        .test_support()
                                        .w_full()
                                        .min_w_0()
                                        .when(index > 0, |row| {
                                            row.border_t_1().border_color(tokens.outline_variant)
                                        })
                                        .child(
                                            div()
                                                .id(row.key.disclosure())
                                                .test_support()
                                                .aria_expanded(expanded)
                                                .w_full()
                                                .min_w_0()
                                                .child(renderer.render(
                                                    row,
                                                    FrameStamp {
                                                        revision: projection.revision,
                                                        ..stamp
                                                    },
                                                    cx,
                                                )),
                                        )
                                        .into_any_element()
                                })
                                .size_full()
                                .min_w_0()
                                .min_h_0();
                            chain = chain.child(
                                div()
                                    .w_full()
                                    .min_w_0()
                                    .px(layout::TEXT_INSET)
                                    .pb(crate::theme::spacing::SM)
                                    .child(
                                        div()
                                            .id(format!("{}-chain-viewport", key.disclosure()))
                                            .test_support()
                                            .relative()
                                            .w_full()
                                            .min_w_0()
                                            .h(height)
                                            .rounded(crate::theme::shape::CONTROL)
                                            .bg(tokens.surface_container_high)
                                            .overflow_hidden()
                                            .child(inner)
                                            .child(
                                                gpui_kit::canvas(
                                                    move |_, _, cx| {
                                                        // This sibling runs after the nested list releases its
                                                        // layout borrow; never read it from a child row probe.
                                                        if groups::viewport_height(
                                                            &measured_scroll,
                                                            child_count,
                                                            chain_height,
                                                        ) != height
                                                        {
                                                            let events = measured_events.clone();
                                                            cx.defer(move |cx| {
                                                                events(
                                                                    TranscriptEvent::RemeasureGroup(
                                                                        key,
                                                                    ),
                                                                    cx,
                                                                );
                                                            });
                                                        }
                                                    },
                                                    |_, _, _, _| {},
                                                )
                                                .absolute()
                                                .size_full(),
                                            )
                                            .vertical_scrollbar(&nested_scrollbar)
                                            .child(
                                                ScrollableMask::new(
                                                    gpui_kit::Axis::Vertical,
                                                    &nested_scrollbar,
                                                )
                                                .id(format!("{}-chain-mask", key.disclosure())),
                                            ),
                                    ),
                            );
                        }
                        chain.into_any_element()
                    } else {
                        match &row.body {
                            DisplayBody::LiveWorkTimer => work_timer
                                .as_ref()
                                .map(|timer| timer.clone().into_any_element())
                                .unwrap_or_else(|| div().into_any_element()),
                            DisplayBody::WorkDuration(elapsed) => {
                                work_time::completed_row(*elapsed, &tokens, &locale)
                                    .into_any_element()
                            }
                            DisplayBody::Information(_) => information_rows.render(row, stamp, cx),
                            DisplayBody::Prose { role, blocks } => rows::prose_row_with_images(
                                role,
                                blocks,
                                &tokens,
                                &locale,
                                cx.theme().mono_font_family.clone(),
                                file_host.clone(),
                                open_image.clone(),
                                Some(reading_width),
                            )
                            .1
                            .into_any_element(),
                            DisplayBody::Placeholder => {
                                rows::working_placeholder_row(&tokens, &locale)
                                    .1
                                    .into_any_element()
                            }
                        }
                    };
                    let compatibility_id = (!projection.headers.contains_key(&row.key))
                        .then(|| {
                            row.sources
                                .first()
                                .and_then(|s| s.timeline_index)
                                .filter(|_| row.sources.first().is_some_and(|s| s.block_index == 0))
                                .map(rows::row_key)
                        })
                        .flatten()
                        .unwrap_or_else(|| format!("session-display-row-{}", row.key.0));
                    let mut observed = div()
                        .id(compatibility_id)
                        .test_support()
                        .aria_label(disclosure.clone())
                        .w_full()
                        .min_w_0();
                    if matches!(&row.body, DisplayBody::Information(info) if info.expandable) {
                        observed = observed.aria_expanded(expanded);
                    }
                    if projection.headers.contains_key(&row.key)
                        || !matches!(row.body, DisplayBody::Information(_))
                    {
                        observed = observed.relative().child(information::row_probe(
                            row.key,
                            stamp,
                            expanded,
                            geometry.clone(),
                        ));
                    }
                    // One content box, one builder: the reading column and the
                    // composer's frame both resolve through
                    // `session_content_box`, so the Markdown containing block is
                    // the input frame's box rather than a second, independently
                    // centred one.
                    // A tier crossing needs one more frame after row_probe
                    // commits the new column width. Defer notification until the
                    // list has released its layout borrow; no scrolling changes.
                    if matches!(&row.body, DisplayBody::Prose { role, .. } if *role == domain::session::message::MessageRole::User) {
                        let scroller = scroller.clone();
                        observed = observed.child(
                            gpui_kit::canvas(
                                move |bounds, _, cx| {
                                    let current_width =
                                        (bounds.size.width - layout::TEXT_INSET * 2.).max(px(0.));
                                    if (current_width <= px(640.)) != (reading_width <= px(640.)) {
                                        let scroller = scroller.clone();
                                        cx.defer(move |cx| {
                                            if let Some(scroller) = scroller.upgrade() {
                                                scroller.update(cx, |_, cx| cx.notify());
                                            }
                                        });
                                    }
                                },
                                |_, (), _, _| {},
                            )
                            .absolute()
                            .size_full(),
                        );
                    }
                    let row_element = layout::column()
                        .id(format!("session-reading-column-{index}"))
                        .test_support()
                        .child(
                            observed.child(
                                div()
                                    .id(disclosure)
                                    .test_support()
                                    .w_full()
                                    .min_w_0()
                                    .child(body),
                            ),
                        );
                    #[cfg(any(test, feature = "test-support"))]
                    row_performance(PerformanceEvent::RowDuration(started.elapsed()));
                    row_element.into_any_element()
                },
                window,
                cx,
            )),
    )
}

fn primary(row: &DisplayRow) -> Option<SourceKey> {
    row.sources.first().map(|s| s.key)
}

/// A surviving display keeps its absolute row offset. A moved section or
/// removed source gets a source/header or next/previous surviving fallback.
pub(crate) fn restored_anchor(
    old: &[DisplayRow],
    new: &[DisplayRow],
    offset: ListOffset,
    intended: Option<SourceKey>,
) -> Option<ListOffset> {
    let row = old.get(offset.item_ix)?;
    if let Some(index) = new.iter().position(|r| {
        r.key == row.key
            && (groups::ActivityGroups::is_header(row.key)
                || (r.sources.len() == row.sources.len()
                    && r.sources
                        .iter()
                        .zip(&row.sources)
                        .all(|(a, b)| a.key == b.key && a.block_index == b.block_index)))
    }) {
        return Some(ListOffset {
            item_ix: index,
            offset_in_item: offset.offset_in_item,
        });
    }
    let intended = intended.or_else(|| primary(row));
    if let Some(index) = intended.and_then(|source| {
        new.iter()
            .rposition(|r| r.sources.iter().any(|s| s.key == source))
    }) {
        return Some(ListOffset {
            item_ix: index,
            offset_in_item: px(0.),
        });
    }
    for neighbor in old
        .iter()
        .skip(offset.item_ix + 1)
        .chain(old[..offset.item_ix].iter().rev())
    {
        if let Some(index) = new.iter().rposition(|r| {
            r.sources
                .iter()
                .any(|s| neighbor.sources.iter().any(|old| old.key == s.key))
        }) {
            return Some(ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            });
        }
    }
    None
}

/// A synchronization borrow of the retained view and its real observation and
/// disclosure owners. No session entity or command authority enters the algorithm.
#[non_exhaustive]
pub struct TranscriptSync<'a> {
    pub transcript: &'a mut stream_owner::TranscriptState,
    pub read: crate::transcript_input::TranscriptRead<'a>,
    pub expanded: &'a mut std::collections::HashSet<String>,
    pub active: bool,
    #[cfg(any(test, feature = "test-support"))]
    pub performance: PerformanceObserver,
}

impl TranscriptSync<'_> {
    pub fn sync_rows_with_geometry(&mut self, after_layout: bool, cx: &mut gpui_kit::App) {
        let read = self.read;
        let (sources, stream, phase) = (
            read.sources,
            read.stream,
            (
                read.phase.clone(),
                read.streaming_hidden,
                read.work_started_at,
            ),
        );
        if self.transcript.migrated_legacy
            && self
                .transcript
                .synchronized_sources
                .as_ref()
                .is_some_and(|stored| sources.matches(stored))
            && self
                .transcript
                .synchronized_stream
                .as_ref()
                .is_some_and(|stored| stream.matches(stored))
            && self.transcript.synchronized_phase.as_ref() == Some(&phase)
            && self.transcript.synchronized_timer_active == Some(self.active)
            && !self.transcript.pairing_needs_sync(cx)
            && !self
                .transcript
                .presentation
                .borrow()
                .tool_states_changed(read)
        {
            return;
        }
        let (offset, following, navigation, viewport) = {
            let state = self.transcript.scroller.read(cx);
            (
                state.logical_scroll_top(),
                state.is_following_tail(),
                state.navigation(),
                state.viewport_bounds(),
            )
        };
        let old_revision = self.transcript.activity_groups.borrow().revision;
        let anchor = self
            .transcript
            .activity_groups
            .borrow()
            .rows
            .get(offset.item_ix)
            .cloned();
        let mut intended = self
            .transcript
            .navigation_source
            .filter(|(_, epoch)| *epoch == navigation)
            .map(|(source, _)| source)
            .filter(|s| {
                anchor
                    .as_ref()
                    .is_some_and(|r| r.sources.iter().any(|r| r.key == *s))
            });
        let stamp = FrameStamp {
            revision: old_revision,
            navigation,
            mount: self.transcript.mount_revision,
        };
        let measurements = self.transcript.geometry.borrow().clone();
        let valid_geometry =
            self.active && viewport.size.width > px(0.) && viewport.size.height > px(0.);
        let column_width = self.transcript.scroller.read(cx).reading_column().width();
        if intended.is_none()
            && valid_geometry
            && let Some(row) = anchor.as_ref()
            && let Some(measured) = measurements.get(&row.key).filter(|g| {
                g.stamp == stamp
                    && (g.bounds.size.width - column_width).abs() < px(1.)
                    && g.expanded == self.expanded.contains(&row.key.disclosure())
            })
        {
            intended = measured
                .sections
                .iter()
                .filter(|(_, bounds)| {
                    bounds.origin.y <= viewport.origin.y
                        && bounds.origin.y + bounds.size.height > viewport.origin.y
                })
                // Section probes may overlap (for example call metadata and
                // output). Anchor the last section that began above the top,
                // independent of HashMap iteration order.
                .max_by(|(_, a), (_, b)| {
                    a.origin
                        .y
                        .partial_cmp(&b.origin.y)
                        .unwrap_or(std::cmp::Ordering::Equal)
                })
                .map(|(key, _)| *key);
        }
        // A tool's own detail scroll can move Output past the visible reading
        // boundary even while its group header remains at the same outer row.
        if valid_geometry {
            for group in self
                .transcript
                .activity_groups
                .borrow_mut()
                .headers
                .values_mut()
            {
                let offset = group.scroll.logical_scroll_top();
                group.anchor_source = group.children.get(offset.item_ix).and_then(|row| {
                    self.transcript
                        .navigation_source
                        .filter(|(_, epoch)| *epoch == navigation)
                        .map(|(source, _)| source)
                        .filter(|source| row.sources.iter().any(|s| s.key == *source))
                        .or_else(|| {
                            let measured = measurements
                                .get(&row.key)
                                .filter(|g| g.stamp == stamp && g.expanded)?;
                            let boundary = self
                                .transcript
                                .detail_scrolls
                                .borrow()
                                .get(&row.key)
                                .map(|scroll| scroll.bounds().top())
                                .unwrap_or(group.scroll.viewport_bounds().top())
                                .max(group.scroll.viewport_bounds().top())
                                .max(viewport.top());
                            measured
                                .sections
                                .iter()
                                .filter(|(_, bounds)| {
                                    bounds.top() <= boundary && bounds.bottom() > boundary
                                })
                                .max_by(|(_, a), (_, b)| {
                                    a.top()
                                        .partial_cmp(&b.top())
                                        .unwrap_or(std::cmp::Ordering::Equal)
                                })
                                .map(|(source, _)| *source)
                        })
                });
            }
        }
        let offscreen_rows: std::collections::HashSet<_> = if after_layout && valid_geometry {
            let state = self.transcript.scroller.read(cx);
            let groups = self.transcript.activity_groups.borrow();
            let mut offscreen = std::collections::HashSet::new();
            for (index, row) in groups.rows.iter().enumerate() {
                let outside = index < offset.item_ix
                    || state
                        .bounds_for_item(index)
                        .is_some_and(|bounds| bounds.top() >= viewport.bottom());
                if outside {
                    offscreen.insert(row.key);
                }
                if let Some(group) = groups.headers.get(&row.key) {
                    let inner = group.scroll.viewport_bounds();
                    let top = inner.top().max(viewport.top());
                    let bottom = inner.bottom().min(viewport.bottom());
                    let inner_offset = group.scroll.logical_scroll_top();
                    for (child, row) in group.children.iter().enumerate() {
                        if outside
                            || (inner.size.height > px(0.)
                                && (child < inner_offset.item_ix
                                    || group.scroll.bounds_for_item(child).is_some_and(|bounds| {
                                        bounds.bottom() <= top || bounds.top() >= bottom
                                    })))
                        {
                            offscreen.insert(row.key);
                        }
                    }
                }
            }
            offscreen
        } else {
            Default::default()
        };
        let changed = {
            // A hidden child has no visible subsection to protect. Pairing it
            // can update the group header without absorbing a visible Output.
            let groups = self.transcript.activity_groups.borrow();
            self.transcript
                .presentation
                .borrow_mut()
                .update_read(read, |call, result| {
                    if following {
                        return true;
                    }
                    if !after_layout || !valid_geometry {
                        return false;
                    }
                    // Missing probes include uncached/offscreen rows. Conservatively
                    // wait for a mounted frame instead of guessing their heights.
                    [call, result].iter().all(|row| {
                        if groups.hidden.contains(&row.key) {
                            return true;
                        }
                        // ListState's current logical top proves preceding rows
                        // have left the viewport, even when their probes predate
                        // the navigation epoch. Measured list bounds prove the
                        // same for rows below the viewport after layout.
                        if offscreen_rows.contains(&row.key) {
                            return true;
                        }
                        measurements.get(&row.key).is_some_and(|g| {
                            g.stamp == stamp
                                && (g.bounds.size.width - column_width).abs() < px(1.)
                                && g.expanded == self.expanded.contains(&row.key.disclosure())
                                && (g.bounds.origin.y + g.bounds.size.height <= viewport.origin.y
                                    || g.bounds.origin.y
                                        >= viewport.origin.y + viewport.size.height)
                        })
                    })
                })
        };
        {
            let presentation = self.transcript.presentation.borrow();
            self.transcript.scroller.update(cx, |scroller, cx| {
                sync_tool_timers(
                    &mut scroller.tool_timers,
                    &presentation.rows,
                    self.active,
                    cx,
                );
            });
        }
        self.transcript.synchronized_sources = Some(sources.retain());
        self.transcript.synchronized_stream = Some(stream.retain());
        self.transcript.synchronized_phase = Some(phase);
        self.transcript.synchronized_timer_active = Some(self.active);
        self.transcript.checked_pairing_layout = Some(self.transcript.pairing_layout(cx));
        self.transcript.pairing_layout_pending =
            self.transcript.presentation.borrow().pending && !after_layout;
        if !changed && self.transcript.migrated_legacy {
            return;
        }
        let changed_rows = self
            .transcript
            .presentation
            .borrow_mut()
            .changed_rows
            .take();
        if self.transcript.migrated_legacy
            && let Some(changed_rows) = changed_rows
        {
            let changed_rows = self
                .transcript
                .activity_groups
                .borrow_mut()
                .refresh(&self.transcript.presentation.borrow().rows, &changed_rows);
            self.transcript.scroller.update(cx, |scroller, cx| {
                scroller.remeasure_many(&changed_rows, cx);
            });
            self.transcript.verified_anchor = None;
            self.transcript.restore_request = if following {
                None
            } else {
                anchor.map(|row| RestoreRequest {
                    key: row.key,
                    revision: self.transcript.activity_groups.borrow().revision,
                    navigation,
                    width: viewport.size.width,
                    expanded: self.expanded.contains(&row.key.disclosure()),
                    geometry_retries: 2,
                })
            };
            self.transcript.geometry.borrow_mut().clear();
            self.transcript.invalidate_pairing_layout();
            #[cfg(any(test, feature = "test-support"))]
            {
                let performance = &self.performance;
                performance(PerformanceEvent::ScrollerUpdate);
            }
            return;
        }
        let old = self
            .transcript
            .presentation
            .borrow_mut()
            .previous_rows
            .take()
            .unwrap_or_default();
        let new = self.transcript.presentation.borrow().rows.clone();
        let old_expanded: Vec<_> = old
            .iter()
            .filter(|r| self.expanded.contains(&r.key.disclosure()))
            .collect();
        let mut retained = std::collections::HashSet::new();
        {
            for row in &new {
                if !matches!(&row.body, DisplayBody::Information(info) if info.expandable) {
                    continue;
                }
                let key = row.key.disclosure();
                let inherited = old_expanded.iter().any(|old| {
                    old.sources
                        .iter()
                        .any(|a| row.sources.iter().any(|b| a.key == b.key))
                });
                let legacy = !self.transcript.migrated_legacy
                    && row
                        .sources
                        .iter()
                        .filter_map(|s| {
                            s.timeline_index.or_else(|| {
                                (read.streaming.is_some() && !read.streaming_hidden)
                                    .then_some(read.timeline.len())
                            })
                        })
                        .any(|index| self.expanded.contains(&rows::row_key(index)))
                    && (old.is_empty()
                        || old.iter().any(|old| {
                            old.sources
                                .iter()
                                .any(|a| row.sources.iter().any(|b| a.key == b.key))
                        }));
                if inherited || legacy {
                    self.expanded.insert(key.clone());
                }
                retained.insert(key);
            }
            for obsolete in self.transcript.tracked_disclosures.difference(&retained) {
                self.expanded.remove(obsolete);
            }
            if !self.transcript.migrated_legacy {
                let timeline_len = read.timeline.len();
                for i in 0..timeline_len + 1 {
                    self.expanded.remove(&rows::row_key(i));
                }
            }
        }
        self.transcript
            .detail_scrolls
            .borrow_mut()
            .retain(|key, _| retained.contains(&key.disclosure()));
        self.transcript.tracked_disclosures = retained;
        self.transcript.migrated_legacy = true;
        if !changed {
            return;
        }
        let old = self.transcript.activity_groups.borrow().rows.clone();
        let inherited = self
            .transcript
            .activity_groups
            .borrow_mut()
            .rebuild(&new, |key| self.expanded.contains(&key.disclosure()));
        {
            for key in inherited {
                self.expanded.insert(key.disclosure());
            }
            let groups = self.transcript.activity_groups.borrow();
            for row in &old {
                if groups::ActivityGroups::is_header(row.key)
                    && !groups.headers.contains_key(&row.key)
                {
                    self.expanded.remove(&row.key.disclosure());
                }
            }
        }
        self.apply_visible_rows(old, offset, following, navigation, viewport, intended, cx);
    }

    pub fn toggle_activity_group(
        &mut self,
        key: presentation::DisplayKey,
        cx: &mut gpui_kit::App,
    ) -> bool {
        if !self
            .transcript
            .activity_groups
            .borrow()
            .headers
            .contains_key(&key)
        {
            return false;
        }
        let state = self.transcript.scroller.read(cx);
        let (offset, navigation, viewport) = (
            state.logical_scroll_top(),
            state.navigation(),
            state.viewport_bounds(),
        );
        let old = self.transcript.activity_groups.borrow().rows.clone();
        let disclosure = key.disclosure();
        if !self.expanded.remove(&disclosure) {
            self.expanded.insert(disclosure);
        }
        self.transcript
            .activity_groups
            .borrow_mut()
            .rebuild(&self.transcript.presentation.borrow().rows, |key| {
                self.expanded.contains(&key.disclosure())
            });
        // An explicit disclosure keeps the clicked header in place, even when
        // it used to be the live edge of a long chain.
        self.apply_visible_rows(old, offset, false, navigation, viewport, None, cx);
        true
    }

    #[allow(clippy::too_many_arguments)]
    fn apply_visible_rows(
        &mut self,
        old: Vec<DisplayRow>,
        offset: ListOffset,
        following: bool,
        navigation: u64,
        viewport: gpui_kit::Bounds<gpui_kit::Pixels>,
        intended: Option<SourceKey>,
        cx: &mut gpui_kit::App,
    ) {
        self.transcript.invalidate_pairing_layout();
        let new = &self.transcript.activity_groups.borrow().rows;
        let mut prefix = 0;
        while prefix < old.len().min(new.len()) && old[prefix].key == new[prefix].key {
            prefix += 1;
        }
        let mut suffix = 0;
        while suffix < old.len().min(new.len()) - prefix
            && old[old.len() - 1 - suffix].key == new[new.len() - 1 - suffix].key
        {
            suffix += 1;
        }
        let restore = restored_anchor(&old, new, offset, intended);
        let old_by_key: std::collections::HashMap<_, _> =
            old.iter().map(|row| (row.key, row)).collect();
        let changed_rows = new
            .iter()
            .enumerate()
            .filter_map(|(index, row)| {
                old_by_key
                    .get(&row.key)
                    .is_some_and(|old| *old != row)
                    .then_some(index)
            })
            .collect::<Vec<_>>();
        self.transcript.scroller.update(cx, |state, cx| {
            if prefix != old.len() || prefix != new.len() {
                state.splice(prefix..old.len() - suffix, new.len() - prefix - suffix, cx);
            }
            state.remeasure_many(&changed_rows, cx);
            if following {
                state.list.scroll_to_end();
            } else if let Some(restore) = restore {
                state.scroll_to(restore, cx);
            } else {
                state.list.pause_following_tail();
            }
        });
        self.transcript.verified_anchor = None;
        self.transcript.restore_request = if following {
            None
        } else {
            restore
                .and_then(|offset| new.get(offset.item_ix))
                .map(|row| RestoreRequest {
                    key: row.key,
                    revision: self.transcript.activity_groups.borrow().revision,
                    navigation,
                    width: viewport.size.width,
                    expanded: self.expanded.contains(&row.key.disclosure()),
                    geometry_retries: 2,
                })
        };
        self.transcript.geometry.borrow_mut().clear();
        #[cfg(any(test, feature = "test-support"))]
        {
            let performance = &self.performance;
            performance(PerformanceEvent::ScrollerUpdate);
        }
    }
}

impl stream_owner::TranscriptState {
    pub fn remeasure_information(&mut self, key: presentation::DisplayKey, cx: &mut gpui_kit::App) {
        let groups = self.activity_groups.borrow();
        let parent = groups.headers.iter().find_map(|(parent, group)| {
            let index = group.children.iter().position(|row| row.key == key)?;
            group.scroll.remeasure_items(index..index + 1);
            Some(*parent)
        });
        let outer = groups
            .rows
            .iter()
            .position(|row| Some(row.key) == parent || row.key == key);
        if let Some(index) = outer {
            self.scroller.update(cx, |state, cx| {
                state.remeasure_items(index..index + 1, cx);
            });
        }
        self.geometry.borrow_mut().remove(&key);
        if let Some(parent) = parent {
            self.geometry.borrow_mut().remove(&parent);
        }
        drop(groups);
        self.invalidate_pairing_layout();
    }

    pub fn remeasure_group(&mut self, key: presentation::DisplayKey, cx: &mut gpui_kit::App) {
        self.invalidate_pairing_layout();
        let index = self
            .activity_groups
            .borrow()
            .rows
            .iter()
            .position(|row| row.key == key);
        if let Some(index) = index {
            self.scroller.update(cx, |state, cx| {
                state.remeasure_items(index..index + 1, cx);
            });
        }
    }

    /// Reject obsolete callbacks, retaining a request only when it still belongs
    /// to the current projection and reader navigation.
    pub fn accept_frame(
        &mut self,
        active: bool,
        revision: u64,
        navigation: u64,
        cx: &gpui_kit::App,
    ) -> bool {
        self.frame_pending = false;
        let current_revision = self.activity_groups.borrow().revision;
        let current_navigation = self.scroller.read(cx).navigation();
        if active && current_revision == revision && current_navigation == navigation {
            return true;
        }
        if self.restore_request.as_ref().is_some_and(|request| {
            !active
                || request.revision != current_revision
                || request.navigation != current_navigation
        }) {
            self.restore_request = None;
        }
        false
    }

    /// Verify measured layout against the retained request. A true result asks
    /// the host for one repaint; scheduling and entity lifetime stay with it.
    pub fn validate_frame_restore(
        &mut self,
        revision: u64,
        navigation: u64,
        expanded: &DisclosureRead,
        cx: &mut gpui_kit::App,
    ) -> bool {
        let mount = self.mount_revision;
        // Pane resizing can change the viewport while the window stays fixed.
        if let Some(request) = self.restore_request.as_mut() {
            let viewport = self.scroller.read(cx).viewport_bounds();
            if viewport.size.width > px(0.) && request.width != viewport.size.width {
                request.width = viewport.size.width;
                self.geometry.borrow_mut().clear();
            }
        }
        let Some(request) = self.restore_request.as_ref() else {
            return false;
        };
        let scroller = self.scroller.read(cx);
        let viewport = scroller.viewport_bounds();
        let actual = scroller.logical_scroll_top();
        let valid = request.revision == revision
            && request.navigation == navigation
            && (viewport.size.width == px(0.) || viewport.size.width == request.width)
            && self
                .activity_groups
                .borrow()
                .rows
                .get(actual.item_ix)
                .is_some_and(|row| row.key == request.key)
            && expanded(request.key, cx) == request.expanded;
        let column_width = scroller.reading_column().width();
        let mounted = viewport.size.width > px(0.)
            && viewport.size.height > px(0.)
            && self.geometry.borrow().get(&request.key).is_some_and(|g| {
                g.stamp
                    == FrameStamp {
                        revision,
                        navigation,
                        mount,
                    }
                    && g.expanded == request.expanded
                    && g.bounds.size.height > px(0.)
                    && (g.bounds.size.width - column_width).abs() < px(1.)
            });
        if !valid {
            self.restore_request = None;
        } else if mounted {
            let clamped = ListOffset {
                offset_in_item: actual.offset_in_item.min(
                    scroller
                        .bounds_for_item(actual.item_ix)
                        .map_or(actual.offset_in_item, |bounds| bounds.size.height),
                ),
                ..actual
            };
            let key = request.key;
            if clamped.offset_in_item != actual.offset_in_item {
                self.scroller
                    .update(cx, |state, cx| state.scroll_to(clamped, cx));
            }
            self.verified_anchor = Some((key, clamped));
            self.restore_request = None;
        } else if let Some(request) = self.restore_request.as_mut()
            && request.geometry_retries > 0
        {
            // After two repaint retries, keep the request for an ordinary render.
            request.geometry_retries -= 1;
            return true;
        }
        false
    }
}

#[cfg(any(test, feature = "test-support"))]
pub enum PerformanceEvent {
    RowProjection,
    RowDuration(std::time::Duration),
    ScrollerUpdate,
}
#[cfg(any(test, feature = "test-support"))]
pub type PerformanceObserver = std::rc::Rc<dyn Fn(PerformanceEvent)>;

impl<'a> ConversationRender<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        state: stream_render::TranscriptInput<'a>,
        locale: &'a locale::SessionLocale,
        focus: &'a gpui_kit::FocusHandle,
        file_open: Option<&'a FileOpenSink>,
        events: TranscriptEvents,
        expanded: DisclosureRead,
        retry_enabled: bool,
        mounts: bool,
        refresh_renderer: bool,
        tokens: &'a MaterialTokens,
    ) -> Self {
        Self {
            state,
            locale,
            focus,
            file_open,
            file_images: None,
            events,
            expanded,
            retry_enabled,
            mounts,
            refresh_renderer,
            tokens,
            #[cfg(any(test, feature = "test-support"))]
            performance: std::rc::Rc::new(|_| {}),
        }
    }
}

impl<'a> TranscriptSync<'a> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        transcript: &'a mut stream_owner::TranscriptState,
        read: crate::transcript_input::TranscriptRead<'a>,
        expanded: &'a mut std::collections::HashSet<String>,
        active: bool,
    ) -> Self {
        Self {
            transcript,
            read,
            expanded,
            active,
            #[cfg(any(test, feature = "test-support"))]
            performance: std::rc::Rc::new(|_| {}),
        }
    }
}

#[cfg(test)]
thread_local! {
    // Sync passes, row visits and retained timer visits. Test-local work evidence,
    // not a production timing or notification counter.
    static TOOL_TIMER_SYNC_WORK: std::cell::Cell<(usize, usize, usize)> = const {
        std::cell::Cell::new((0, 0, 0))
    };
}

fn sync_tool_timers(
    timers: &mut std::collections::HashMap<
        presentation::DisplayKey,
        gpui_kit::Entity<tool_time::ToolTimer>,
    >,
    rows: &[DisplayRow],
    active: bool,
    cx: &mut gpui_kit::App,
) {
    use gpui_kit::AppContext as _;
    #[cfg(test)]
    TOOL_TIMER_SYNC_WORK.with(|work| {
        let (passes, rows, timers) = work.get();
        work.set((passes + 1, rows, timers));
    });
    let mut retained = std::collections::HashSet::with_capacity(timers.len());
    for row in rows {
        #[cfg(test)]
        TOOL_TIMER_SYNC_WORK.with(|work| {
            let (passes, rows, timers) = work.get();
            work.set((passes, rows + 1, timers));
        });
        if let DisplayBody::Information(info) = &row.body
            && let Some(timing) = info.timing
        {
            retained.insert(row.key);
            let timer = timers
                .entry(row.key)
                .or_insert_with(|| cx.new(|_| tool_time::ToolTimer::new()));
            timer.update(cx, |timer, cx| timer.sync(active.then_some(timing), cx));
        }
    }
    timers.retain(|key, _| {
        #[cfg(test)]
        TOOL_TIMER_SYNC_WORK.with(|work| {
            let (passes, rows, timers) = work.get();
            work.set((passes, rows, timers + 1));
        });
        retained.contains(key)
    });
}
