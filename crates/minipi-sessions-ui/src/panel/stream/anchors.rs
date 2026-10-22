use super::information::{self, FrameStamp};
use super::layout;
#[cfg(test)]
use super::presentation::SectionKind;
use super::presentation::{DisplayBody, DisplayRow, SourceKey};
use super::{MaterialTokens, RuntimeState, SessionNotice, SessionPanel, SessionResource};
use crate::i18n::message::{MessageId, UiText, UiValue};
use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::scroll::{ScrollableElement as _, ScrollableMask};
use gpui_kit::{
    Context, Entity, InteractiveElement as _, IntoElement, ListOffset, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window, div, px,
};

pub(super) struct RestoreRequest {
    key: super::presentation::DisplayKey,
    revision: u64,
    navigation: u64,
    width: gpui_kit::Pixels,
    expanded: bool,
    geometry_retries: u8,
}

#[cfg(test)]
impl RestoreRequest {
    pub(super) fn source_layout(&self) -> (super::presentation::DisplayKey, gpui_kit::Pixels) {
        (self.key, self.width)
    }
}

pub(super) struct ConversationRender<'a> {
    pub panel: &'a SessionPanel,
    pub resource: &'a Entity<SessionResource>,
    pub mounts: bool,
    pub refresh_renderer: bool,
    pub tokens: &'a MaterialTokens,
    #[cfg(test)]
    pub performance: &'a std::rc::Rc<crate::test_support::performance::PerformanceCounters>,
}

pub(super) fn render_conversation(
    render: ConversationRender<'_>,
    window: &mut Window,
    cx: &mut Context<SessionPanel>,
) -> gpui_kit::Div {
    let ConversationRender {
        panel,
        resource,
        mounts,
        refresh_renderer,
        tokens,
        #[cfg(test)]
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
            .child(panel.text(MessageId::SessionSuspended));
    }
    if !refresh_renderer {
        return div().flex_1().min_h_0().min_w_0().v_flex().child(
            div()
                .id("session-conversation")
                .test_support()
                .aria_label(panel.text(MessageId::SessionConversation))
                .flex_1()
                .min_h_0()
                .min_w_0()
                .child(panel.scroller.clone()),
        );
    }
    let projection = panel.activity_groups.clone();
    let rows = resource.clone();
    let file_host = panel
        .file_open_sink
        .as_ref()
        .map(|open| super::FileOpenHost {
            label: panel.text(MessageId::FileOpenFile).into(),
            open: open.clone(),
        });
    let locale = panel.locale.clone();
    let geometry = panel.geometry.clone();
    let weak_panel = cx.weak_entity();
    // One sink per composition; each visible image payload clones the `Rc`
    // instead of rebuilding the weak-panel closure on every row render.
    let open_image: Option<information::ImageOpenSink> = {
        let weak = weak_panel.clone();
        Some(std::rc::Rc::new(
            move |image: &std::sync::Arc<gpui_kit::Image>,
                  text: &gpui_kit::SharedString,
                  cx: &mut gpui_kit::App| {
                let _ = weak.update(cx, |panel, cx| {
                    panel.open_image_viewer(image.clone(), text.clone());
                    cx.notify();
                });
            },
        ))
    };
    let selection_focus = panel.focus_handle.clone();
    let scroller = panel.scroller.downgrade();
    let stamp = FrameStamp {
        revision: projection.borrow().revision,
        navigation: panel.scroller.read(cx).navigation(),
        mount: panel.mount_revision,
    };
    // A diagnostic retry only dispatches while no settings operation owns the
    // session; the controller re-checks this, so the button state is feedback
    // rather than the only guard.
    let diagnostic_retry_enabled = resource
        .read(cx)
        .settings()
        .is_some_and(|settings| settings.operation.is_none());
    let navigation = panel.scroller.read(cx).scrollbar_handle();
    let information_rows = std::rc::Rc::new(super::stream_render::InformationRows {
        resource: resource.clone(),
        panel: weak_panel.clone(),
        locale: locale.clone(),
        geometry: geometry.clone(),
        focus: selection_focus.clone(),
        open_image: open_image.clone(),
        file_host: file_host.clone(),
        retry_enabled: diagnostic_retry_enabled,
        scrolls: panel.detail_scrolls.clone(),
        navigation: navigation.clone(),
    });
    let row_render_observer = panel.row_render_observer.clone();
    #[cfg(test)]
    let rendered_rows = panel.rendered_rows.clone();
    #[cfg(test)]
    let row_performance = performance.clone();
    div().flex_1().min_h_0().min_w_0().v_flex().child(
        div()
            .id("session-conversation")
            .test_support()
            .aria_label(panel.text(MessageId::SessionConversation))
            .flex_1()
            .min_h_0()
            .min_w_0()
            .child(super::scroller::render(
                panel.scroller.clone(),
                panel.text(MessageId::SessionJumpLatest).into(),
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
                    #[cfg(test)]
                    let started = std::time::Instant::now();
                    #[cfg(test)]
                    {
                        rendered_rows.borrow_mut().push(index);
                        row_performance
                            .row_projections
                            .set(row_performance.row_projections.get() + 1);
                    }
                    let observer = row_render_observer.borrow().clone();
                    if let Some(observer) = observer {
                        observer(index);
                    }
                    // No ListState borrow or payload formatting inside paint.
                    let row = &projection.rows[index];
                    // Shared across the aria label, probe scope and element id.
                    let disclosure = gpui_kit::SharedString::from(row.key.disclosure());
                    let expanded = rows.read(cx).is_expanded(&disclosure);
                    let tokens = MaterialTokens::current(cx);
                    let body = if let Some(group) = projection.headers.get(&row.key) {
                        let weak = weak_panel.clone();
                        let key = row.key;
                        let header = information::render_group(
                            row,
                            group,
                            expanded,
                            &tokens,
                            &locale,
                            move |_, _, cx| {
                                let _ = weak.update(cx, |panel, cx| {
                                    panel.toggle_activity_group(key, cx);
                                });
                            },
                        );
                        let mut chain = div().v_flex().w_full().min_w_0().child(header);
                        if expanded {
                            let nested_scrollbar = navigation.for_handle(group.scroll.clone());
                            let height =
                                super::groups::viewport_height(&group.scroll, group.children.len());
                            let measured_scroll = group.scroll.clone();
                            let child_count = group.children.len();
                            let measured_panel = weak_panel.clone();
                            let nested_projection = shared_projection;
                            let renderer = information_rows.clone();
                            let inner =
                                gpui_kit::list(group.scroll.clone(), move |index, _, cx| {
                                    let projection = nested_projection.borrow();
                                    let Some(group) = projection.headers.get(&key) else {
                                        return div().into_any_element();
                                    };
                                    let row = &group.children[index];
                                    let expanded = renderer
                                        .resource
                                        .read(cx)
                                        .is_expanded(&row.key.disclosure());
                                    let compatibility_id = row
                                        .sources
                                        .first()
                                        .and_then(|source| source.timeline_index)
                                        .filter(|_| {
                                            row.sources
                                                .first()
                                                .is_some_and(|source| source.block_index == 0)
                                        })
                                        .map(super::rows::row_key)
                                        .unwrap_or_else(|| {
                                            format!("session-display-row-{}", row.key.0)
                                        });
                                    div()
                                        .id(compatibility_id)
                                        .test_support()
                                        .w_full()
                                        .min_w_0()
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
                                        .pb(crate::theme::spacing::XS)
                                        .into_any_element()
                                })
                                .size_full()
                                .min_w_0()
                                .min_h_0();
                            chain = chain.child(
                                div()
                                    .id(format!("{}-chain-viewport", key.disclosure()))
                                    .test_support()
                                    .relative()
                                    .w_full()
                                    .min_w_0()
                                    .h(height)
                                    .overflow_hidden()
                                    .child(inner)
                                    .child(
                                        gpui_kit::canvas(
                                            move |_, _, cx| {
                                                // This sibling runs after the nested list releases its
                                                // layout borrow; never read it from a child row probe.
                                                if super::groups::viewport_height(
                                                    &measured_scroll,
                                                    child_count,
                                                ) != height
                                                {
                                                    let panel = measured_panel.clone();
                                                    cx.defer(move |cx| {
                                                        let _ = panel.update(cx, |panel, cx| {
                                                            let index = panel
                                                                .activity_groups
                                                                .borrow()
                                                                .rows
                                                                .iter()
                                                                .position(|row| row.key == key);
                                                            if let Some(index) = index {
                                                                panel.scroller.update(
                                                                    cx,
                                                                    |state, cx| {
                                                                        state.remeasure_items(
                                                                            index..index + 1,
                                                                            cx,
                                                                        );
                                                                    },
                                                                );
                                                            }
                                                            cx.notify();
                                                        });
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
                            );
                        }
                        chain.into_any_element()
                    } else {
                        match &row.body {
                            DisplayBody::WorkDuration(elapsed) => {
                                super::work_time::completed_row(*elapsed, &tokens, &locale)
                                    .into_any_element()
                            }
                            DisplayBody::Information(_) => information_rows.render(row, stamp, cx),
                            DisplayBody::Prose { role, blocks } => {
                                super::rows::prose_row_with_images(
                                    role,
                                    blocks,
                                    &tokens,
                                    &locale,
                                    cx.theme().mono_font_family.clone(),
                                    file_host.clone(),
                                    open_image.clone(),
                                )
                                .1
                                .into_any_element()
                            }
                            DisplayBody::Placeholder => {
                                super::rows::working_placeholder_row(&tokens, &locale)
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
                                .map(super::rows::row_key)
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
                    #[cfg(test)]
                    row_performance
                        .row_durations
                        .borrow_mut()
                        .push(started.elapsed());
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
pub(super) fn restored_anchor(
    old: &[DisplayRow],
    new: &[DisplayRow],
    offset: ListOffset,
    intended: Option<SourceKey>,
) -> Option<ListOffset> {
    let row = old.get(offset.item_ix)?;
    if let Some(index) = new.iter().position(|r| {
        r.key == row.key
            && (super::groups::ActivityGroups::is_header(row.key)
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

impl SessionPanel {
    pub(super) fn remeasure_information(
        &mut self,
        key: super::presentation::DisplayKey,
        cx: &mut Context<Self>,
    ) {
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
        cx.notify();
    }
    /// Root's default Copy trims the selection; payload whitespace is source data.
    pub(super) fn copy_details(
        &mut self,
        _: &gpui_kit::base::input::Copy,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let text = gpui_kit::base::TextSelection::selected_text(window, cx);
        if !text.is_empty() {
            cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text));
            cx.stop_propagation();
        }
    }
    pub(super) fn sync_rows(&mut self, cx: &mut Context<Self>) {
        self.sync_rows_with_geometry(false, cx);
    }

    fn sync_rows_with_geometry(&mut self, after_layout: bool, cx: &mut Context<Self>) {
        let (sources, stream, phase) = {
            let resource = self.resource.read(cx);
            let Some(read) = resource.transcript_read() else {
                return;
            };
            (
                read.sources,
                read.stream,
                (
                    read.phase.clone(),
                    read.streaming_hidden,
                    read.work_started_at,
                ),
            )
        };
        if self.migrated_legacy
            && self
                .synchronized_sources
                .as_ref()
                .is_some_and(|stored| sources.matches(stored))
            && self
                .synchronized_stream
                .as_ref()
                .is_some_and(|stored| stream.matches(stored))
            && self.synchronized_phase.as_ref() == Some(&phase)
            && !self.presentation.borrow().pending
            && !self
                .resource
                .read(cx)
                .transcript_read()
                .is_some_and(|read| self.presentation.borrow().tool_states_changed(read))
        {
            return;
        }
        let (offset, following, navigation, viewport) = {
            let state = self.scroller.read(cx);
            (
                state.logical_scroll_top(),
                state.is_following_tail(),
                state.navigation(),
                state.viewport_bounds(),
            )
        };
        let old_revision = self.activity_groups.borrow().revision;
        let anchor = self
            .activity_groups
            .borrow()
            .rows
            .get(offset.item_ix)
            .cloned();
        let mut intended = self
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
            mount: self.mount_revision,
        };
        let measurements = self.geometry.borrow().clone();
        let valid_geometry =
            self.active && viewport.size.width > px(0.) && viewport.size.height > px(0.);
        let column_width = self.scroller.read(cx).reading_column().width();
        if intended.is_none()
            && valid_geometry
            && let Some(row) = anchor.as_ref()
            && let Some(measured) = measurements.get(&row.key).filter(|g| {
                g.stamp == stamp
                    && (g.bounds.size.width - column_width).abs() < px(1.)
                    && g.expanded == self.resource.read(cx).is_expanded(&row.key.disclosure())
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
            for group in self.activity_groups.borrow_mut().headers.values_mut() {
                let offset = group.scroll.logical_scroll_top();
                group.anchor_source = group.children.get(offset.item_ix).and_then(|row| {
                    self.navigation_source
                        .filter(|(_, epoch)| *epoch == navigation)
                        .map(|(source, _)| source)
                        .filter(|source| row.sources.iter().any(|s| s.key == *source))
                        .or_else(|| {
                            let measured = measurements
                                .get(&row.key)
                                .filter(|g| g.stamp == stamp && g.expanded)?;
                            let boundary = self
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
            let state = self.scroller.read(cx);
            let groups = self.activity_groups.borrow();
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
            let Some(read) = self.resource.read(cx).transcript_read() else {
                return;
            };
            // A hidden child has no visible subsection to protect. Pairing it
            // can update the group header without absorbing a visible Output.
            let groups = self.activity_groups.borrow();
            self.presentation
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
                                && g.expanded
                                    == self.resource.read(cx).is_expanded(&row.key.disclosure())
                                && (g.bounds.origin.y + g.bounds.size.height <= viewport.origin.y
                                    || g.bounds.origin.y
                                        >= viewport.origin.y + viewport.size.height)
                        })
                    })
                })
        };
        self.synchronized_sources = Some(sources.retain());
        self.synchronized_stream = Some(stream.retain());
        self.synchronized_phase = Some(phase);
        if !changed && self.migrated_legacy {
            return;
        }
        let changed_rows = self.presentation.borrow_mut().changed_rows.take();
        if self.migrated_legacy
            && let Some(changed_rows) = changed_rows
        {
            let changed_rows = self
                .activity_groups
                .borrow_mut()
                .refresh(&self.presentation.borrow().rows, &changed_rows);
            self.scroller.update(cx, |scroller, cx| {
                for index in changed_rows {
                    scroller.remeasure_items(index..index + 1, cx);
                }
            });
            self.verified_anchor = None;
            self.restore_request = if following {
                None
            } else {
                anchor.map(|row| RestoreRequest {
                    key: row.key,
                    revision: self.activity_groups.borrow().revision,
                    navigation,
                    width: viewport.size.width,
                    expanded: self.resource.read(cx).is_expanded(&row.key.disclosure()),
                    geometry_retries: 2,
                })
            };
            self.geometry.borrow_mut().clear();
            #[cfg(test)]
            {
                let performance = self.resource.read(cx).performance();
                performance
                    .scroller_updates
                    .set(performance.scroller_updates.get() + 1);
            }
            return;
        }
        let old = self
            .presentation
            .borrow_mut()
            .previous_rows
            .take()
            .unwrap_or_default();
        let new = self.presentation.borrow().rows.clone();
        let old_expanded: Vec<_> = old
            .iter()
            .filter(|r| self.resource.read(cx).is_expanded(&r.key.disclosure()))
            .collect();
        let mut retained = std::collections::HashSet::new();
        self.resource.update(cx, |resource, _| {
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
                let legacy = !self.migrated_legacy
                    && row
                        .sources
                        .iter()
                        .filter_map(|s| {
                            s.timeline_index.or_else(|| {
                                resource.conversation().and_then(|conversation| {
                                    (conversation.streaming.is_some()
                                        && !conversation.streaming_hidden)
                                        .then_some(conversation.timeline.len())
                                })
                            })
                        })
                        .any(|index| resource.is_expanded(&super::rows::row_key(index)))
                    && (old.is_empty()
                        || old.iter().any(|old| {
                            old.sources
                                .iter()
                                .any(|a| row.sources.iter().any(|b| a.key == b.key))
                        }));
                if inherited || legacy {
                    resource.set_expanded(key.clone(), true);
                }
                retained.insert(key);
            }
            for obsolete in self.tracked_disclosures.difference(&retained) {
                resource.set_expanded(obsolete.clone(), false);
            }
            if !self.migrated_legacy {
                let timeline_len = resource
                    .conversation()
                    .map_or(0, |conversation| conversation.timeline.len());
                for i in 0..timeline_len + 1 {
                    resource.set_expanded(super::rows::row_key(i), false);
                }
            }
        });
        self.detail_scrolls
            .borrow_mut()
            .retain(|key, _| retained.contains(&key.disclosure()));
        self.tracked_disclosures = retained;
        self.migrated_legacy = true;
        if !changed {
            return;
        }
        let old = self.activity_groups.borrow().rows.clone();
        let inherited = self.activity_groups.borrow_mut().rebuild(&new, |key| {
            self.resource.read(cx).is_expanded(&key.disclosure())
        });
        self.resource.update(cx, |resource, _| {
            for key in inherited {
                resource.set_expanded(key.disclosure(), true);
            }
            let groups = self.activity_groups.borrow();
            for row in &old {
                if super::groups::ActivityGroups::is_header(row.key)
                    && !groups.headers.contains_key(&row.key)
                {
                    resource.set_expanded(row.key.disclosure(), false);
                }
            }
        });
        self.apply_visible_rows(old, offset, following, navigation, viewport, intended, cx);
    }

    pub(super) fn toggle_activity_group(
        &mut self,
        key: super::presentation::DisplayKey,
        cx: &mut Context<Self>,
    ) {
        if !self.activity_groups.borrow().headers.contains_key(&key) {
            return;
        }
        let state = self.scroller.read(cx);
        let (offset, navigation, viewport) = (
            state.logical_scroll_top(),
            state.navigation(),
            state.viewport_bounds(),
        );
        let old = self.activity_groups.borrow().rows.clone();
        self.resource.update(cx, |resource, cx| {
            let next = !resource.is_expanded(&key.disclosure());
            resource.set_expanded(key.disclosure(), next);
            cx.notify();
        });
        self.activity_groups
            .borrow_mut()
            .rebuild(&self.presentation.borrow().rows, |key| {
                self.resource.read(cx).is_expanded(&key.disclosure())
            });
        // An explicit disclosure keeps the clicked header in place, even when
        // it used to be the live edge of a long chain.
        self.apply_visible_rows(old, offset, false, navigation, viewport, None, cx);
        cx.notify();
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
        cx: &mut Context<Self>,
    ) {
        let new = &self.activity_groups.borrow().rows;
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
        self.scroller.update(cx, |state, cx| {
            if prefix != old.len() || prefix != new.len() {
                state.splice(prefix..old.len() - suffix, new.len() - prefix - suffix, cx);
            }
            for (index, row) in new.iter().enumerate() {
                if old_by_key.get(&row.key).is_some_and(|old| *old != row) {
                    state.remeasure_items(index..index + 1, cx);
                }
            }
            if following {
                state.list.scroll_to_end();
            } else if let Some(restore) = restore {
                state.scroll_to(restore, cx);
            } else {
                state.list.pause_following_tail();
            }
        });
        self.verified_anchor = None;
        self.restore_request = if following {
            None
        } else {
            restore
                .and_then(|offset| new.get(offset.item_ix))
                .map(|row| RestoreRequest {
                    key: row.key,
                    revision: self.activity_groups.borrow().revision,
                    navigation,
                    width: viewport.size.width,
                    expanded: self.resource.read(cx).is_expanded(&row.key.disclosure()),
                    geometry_retries: 2,
                })
        };
        self.geometry.borrow_mut().clear();
        #[cfg(test)]
        {
            let performance = self.resource.read(cx).performance();
            performance
                .scroller_updates
                .set(performance.scroller_updates.get() + 1);
        }
    }

    pub(super) fn schedule_frame(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.active
            || self.frame_pending
            || (!self.presentation.borrow().pending && self.restore_request.is_none())
        {
            return;
        }
        self.frame_pending = true;
        let revision = self.activity_groups.borrow().revision;
        let navigation = self.scroller.read(cx).navigation();
        let window_size = window.viewport_size();
        cx.on_next_frame(window, move |panel, window, cx| {
            panel.frame_pending = false;
            if !panel.active
                || panel.activity_groups.borrow().revision != revision
                || panel.scroller.read(cx).navigation() != navigation
            {
                let current = panel.activity_groups.borrow().revision;
                let navigation = panel.scroller.read(cx).navigation();
                if panel.restore_request.as_ref().is_some_and(|request| {
                    !panel.active || request.revision != current || request.navigation != navigation
                }) {
                    panel.restore_request = None;
                }
                panel.schedule_frame(window, cx);
                return;
            }
            if window.viewport_size() != window_size {
                panel.restore_request = None;
                return;
            }
            let mount = panel.mount_revision;
            // A fixed-window pane resize changes the actual viewport width
            // without changing the window size. Keep the queued restore and
            // re-anchor it against the new measured layout instead of dropping
            // the surviving source row.
            if let Some(request) = panel.restore_request.as_mut() {
                let viewport = panel.scroller.read(cx).viewport_bounds();
                if viewport.size.width > px(0.) && request.width != viewport.size.width {
                    request.width = viewport.size.width;
                    panel.geometry.borrow_mut().clear();
                }
            }
            if let Some(request) = panel.restore_request.as_ref() {
                let scroller = panel.scroller.read(cx);
                let viewport = scroller.viewport_bounds();
                let actual = scroller.logical_scroll_top();
                let valid = request.revision == revision
                    && request.navigation == navigation
                    && (viewport.size.width == px(0.) || viewport.size.width == request.width)
                    && panel
                        .activity_groups
                        .borrow()
                        .rows
                        .get(actual.item_ix)
                        .is_some_and(|row| row.key == request.key)
                    && panel
                        .resource
                        .read(cx)
                        .is_expanded(&request.key.disclosure())
                        == request.expanded;
                let column_width = scroller.reading_column().width();
                let mounted = viewport.size.width > px(0.)
                    && viewport.size.height > px(0.)
                    && panel.geometry.borrow().get(&request.key).is_some_and(|g| {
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
                    panel.restore_request = None;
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
                        panel.scroller.update(cx, |state, cx| {
                            state.scroll_to(clamped, cx);
                        });
                    }
                    panel.verified_anchor = Some((key, clamped));
                    panel.restore_request = None;
                } else if let Some(request) = panel.restore_request.as_mut()
                    && request.geometry_retries > 0
                {
                    // Repaint cached layouts at most twice. A still-unmeasured
                    // request remains pending for the next ordinary render.
                    request.geometry_retries -= 1;
                    cx.notify();
                }
            }
            panel.sync_rows_with_geometry(true, cx);
        });
    }

    /// Navigation indexes remain source locations, even after result absorption.
    #[cfg(test)]
    pub(super) fn scroll_to_source(
        &mut self,
        timeline_index: usize,
        block_index: usize,
        cx: &mut Context<Self>,
    ) -> Option<SectionKind> {
        let (index, section) = self
            .presentation
            .borrow()
            .source_location(timeline_index, block_index)?;
        let parent = self.activity_groups.borrow().parent(index);
        if let Some(parent) = parent
            && !self.resource.read(cx).is_expanded(&parent.disclosure())
        {
            self.toggle_activity_group(parent, cx);
        }
        if let Some(parent) = parent {
            let groups = self.activity_groups.borrow();
            if let Some(group) = groups.headers.get(&parent) {
                group.scroll.scroll_to(ListOffset {
                    item_ix: index - group.range.start,
                    offset_in_item: px(0.),
                });
            }
        }
        let row = &self.presentation.borrow().rows[index];
        let index = self.activity_groups.borrow().location(index)?;
        self.navigation_source = row
            .sources
            .iter()
            .find(|s| s.timeline_index == Some(timeline_index) && s.block_index == block_index)
            .map(|s| (s.key, self.scroller.read(cx).navigation() + 1));
        let offset = self
            .geometry
            .borrow()
            .get(&row.key)
            .filter(|g| {
                g.stamp.revision == self.activity_groups.borrow().revision
                    && g.stamp.navigation == self.scroller.read(cx).navigation()
                    && g.stamp.mount == self.mount_revision
                    && g.expanded == self.resource.read(cx).is_expanded(&row.key.disclosure())
            })
            .and_then(|g| {
                self.navigation_source
                    .and_then(|(s, _)| g.sections.get(&s))
                    .map(|bounds| bounds.origin.y - g.bounds.origin.y)
            })
            .unwrap_or(px(0.));
        self.scroller.update(cx, |state, cx| {
            state.record_navigation();
            state.scroll_to(
                ListOffset {
                    item_ix: index,
                    offset_in_item: offset,
                },
                cx,
            );
        });
        section
    }

    pub(super) fn observed_resource_change(
        &mut self,
        _resource: &Entity<SessionResource>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let slot = Self::draft_slot(self.resource.read(cx));
        let composer_focus = self.composer.read(cx).presentation().focus_handle().clone();
        let synchronize = self.active
            && (composer_focus.is_focused(window)
                || self.focus_handle.is_focused(window)
                || slot != self.draft_binding.slot());
        let editor = self.composer.read(cx).value().to_string();
        let source = self.draft_binding.slot();
        let change = self.resource.update(cx, |resource, _| {
            self.draft_binding
                .resource_changed(slot, &editor, resource.drafts_mut(), synchronize)
        });
        if source != super::DraftSlot::Prompt
            && self.draft_binding.slot() == super::DraftSlot::Prompt
        {
            self.transfer_pending_images(source);
        }
        if change.preserved {
            cx.notify();
            return;
        }
        self.sync_extension_dialog(window, cx);
        if let Some(value) = change.replacement {
            self.set_composer_value(value, window, cx);
        }
        if let RuntimeState::Crashed { reason } = self.resource.read(cx).runtime_state().clone() {
            self.notice = Some(SessionNotice::error(
                UiText::message(MessageId::SessionRuntimeCrashNotice)
                    .with_arg("reason", UiValue::Text(reason)),
            ));
        }
        cx.notify();
    }
}
