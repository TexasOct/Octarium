//! A second disclosure level over canonical rows. Children keep their original
//! identities and document slots, and expanded chains remain virtual list items.
use std::{
    collections::{HashMap, HashSet},
    ops::Range,
};

use super::presentation::{DisplayBody, DisplayKey, DisplayRow};

mod summary;

#[derive(Default)]
#[non_exhaustive]
pub struct ActivityGroups {
    pub rows: Vec<DisplayRow>,
    pub revision: u64,
    pub headers: HashMap<DisplayKey, Group>,
    pub hidden: HashSet<DisplayKey>,
    locations: Vec<Vec<usize>>,
}

#[non_exhaustive]
pub struct Group {
    pub range: Range<usize>,
    pub(super) summary: summary::Summary,
    pub children: Vec<DisplayRow>,
    pub scroll: gpui_kit::ListState,
    pub anchor_source: Option<super::presentation::SourceKey>,
    errors: HashSet<usize>,
}

impl ActivityGroups {
    pub(crate) fn is_header(key: DisplayKey) -> bool {
        key.0 & (1 << 63) != 0
    }

    fn key(row: &DisplayRow) -> DisplayKey {
        // Canonical keys are allocated monotonically from zero. Reserve the
        // upper half for group headers, independently of child disclosures.
        debug_assert!(!Self::is_header(row.key));
        DisplayKey(row.key.0 | (1 << 63))
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn parent(&self, canonical: usize) -> Option<DisplayKey> {
        self.headers
            .iter()
            .find(|(_, group)| group.range.contains(&canonical))
            .map(|(key, _)| *key)
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn location(&self, canonical: usize) -> Option<usize> {
        self.locations.get(canonical)?.last().copied()
    }

    pub fn rebuild(
        &mut self,
        canonical: &[DisplayRow],
        expanded: impl Fn(DisplayKey) -> bool,
    ) -> Vec<DisplayKey> {
        // Inserting a notice before an open chain can change its first child.
        // Keep that chain open through surviving source ownership, so a paused
        // Output is not suddenly hidden by the new header identity.
        let open_sources = self
            .rows
            .iter()
            .filter(|row| Self::is_header(row.key) && expanded(row.key))
            .flat_map(|row| row.sources.iter().map(|source| source.key))
            .collect::<HashSet<_>>();
        let mut inherited = Vec::new();
        self.rows.clear();
        let mut old_groups = std::mem::take(&mut self.headers);
        let surviving_keys = canonical.iter().map(|row| row.key).collect::<HashSet<_>>();
        self.hidden.clear();
        self.locations = vec![Vec::new(); canonical.len()];
        // Observation order can differ from canonical completion order. A gap
        // is hidden only if its source is absent, not merely displayed later.
        let represented: std::collections::BTreeSet<_> = canonical
            .iter()
            .flat_map(|row| {
                row.sources
                    .iter()
                    .filter_map(|source| source.timeline_index)
            })
            .collect();
        let eligible = |row: &DisplayRow| {
            matches!(&row.body, DisplayBody::Information(info)
            if !matches!(info.kind, super::presentation::InformationKind::Compaction
                | super::presentation::InformationKind::Hook { .. }
                | super::presentation::InformationKind::HookRetention { .. }
                | super::presentation::InformationKind::Message(crate::domain::session::message::MessageRole::CompactionSummary)))
        };
        let mut index = 0;
        while index < canonical.len() {
            if !eligible(&canonical[index]) {
                self.locations[index].push(self.rows.len());
                self.rows.push(canonical[index].clone());
                index += 1;
                continue;
            }
            let start = index;
            let mut covered = source_span(&canonical[start]);
            index += 1;
            while index < canonical.len()
                && eligible(&canonical[index])
                && !hidden_boundary(covered, &canonical[index], &represented)
            {
                if let Some((first, last)) = source_span(&canonical[index]) {
                    covered = Some(match covered {
                        Some((start, end)) => (start.min(first), end.max(last)),
                        None => (first, last),
                    });
                }
                index += 1;
            }
            let key = Self::key(&canonical[start]);
            let mut summary = summary::Summary::default();
            for (child, row) in canonical.iter().enumerate().take(index).skip(start) {
                summary.update(child, row);
            }
            let errors = (start..index)
                .filter(|index| failed(&canonical[*index]))
                .collect::<HashSet<_>>();
            let mut header = canonical[index - 1].clone();
            header.key = key;
            header.sources = canonical[start..index]
                .iter()
                .flat_map(|row| row.sources.iter().cloned())
                .collect();
            if let DisplayBody::Information(info) = &mut header.body {
                info.error = !errors.is_empty();
                info.expandable = true;
            }
            let header_index = self.rows.len();
            let open =
                expanded(key) || header.sources.iter().any(|s| open_sources.contains(&s.key));
            if open && !expanded(key) {
                inherited.push(key);
            }
            self.rows.push(header);
            for (child, row) in canonical.iter().enumerate().take(index).skip(start) {
                self.locations[child].push(header_index);
                if !open {
                    self.hidden.insert(row.key);
                }
            }
            let children = canonical[start..index].to_vec();
            let child_keys = children.iter().map(|row| row.key).collect::<HashSet<_>>();
            // A split chain must not lend one mutable ListState to two new
            // viewports. Transfer it only to the chain containing its reader.
            let previous_key = old_groups
                .iter()
                .find_map(|(old_key, group)| {
                    let anchor = group
                        .children
                        .get(group.scroll.logical_scroll_top().item_ix);
                    anchor
                        .is_some_and(|row| child_keys.contains(&row.key))
                        .then_some(*old_key)
                })
                .or_else(|| {
                    old_groups
                        .get(&key)
                        .filter(|group| {
                            group
                                .children
                                .get(group.scroll.logical_scroll_top().item_ix)
                                .is_none_or(|row| !surviving_keys.contains(&row.key))
                        })
                        .map(|_| key)
                });
            let previous = previous_key.and_then(|key| old_groups.remove(&key));
            let scroll = previous
                .as_ref()
                .map(|group| group.scroll.clone())
                .unwrap_or_else(|| {
                    gpui_kit::ListState::new(
                        children.len(),
                        gpui_kit::ListAlignment::Top,
                        gpui_kit::px(160.),
                    )
                });
            if let Some(previous) = previous {
                let offset = scroll.logical_scroll_top();
                let restored = super::restored_anchor(
                    &previous.children,
                    &children,
                    offset,
                    previous.anchor_source,
                );
                let mut prefix = 0;
                while prefix < previous.children.len().min(children.len())
                    && previous.children[prefix].key == children[prefix].key
                {
                    prefix += 1;
                }
                let mut suffix = 0;
                while suffix < previous.children.len().min(children.len()) - prefix
                    && previous.children[previous.children.len() - 1 - suffix].key
                        == children[children.len() - 1 - suffix].key
                {
                    suffix += 1;
                }
                if prefix != previous.children.len() || prefix != children.len() {
                    scroll.splice(
                        prefix..previous.children.len() - suffix,
                        children.len() - prefix - suffix,
                    );
                }
                let old_rows = previous
                    .children
                    .iter()
                    .map(|row| (row.key, row))
                    .collect::<HashMap<_, _>>();
                for (child, row) in children.iter().enumerate() {
                    if old_rows.get(&row.key).is_some_and(|old| *old != row) {
                        scroll.remeasure_items(child..child + 1);
                    }
                }
                if let Some(restored) = restored {
                    scroll.scroll_to(restored);
                }
            }
            self.headers.insert(
                key,
                Group {
                    range: start..index,
                    summary,
                    children,
                    scroll,
                    anchor_source: None,
                    errors,
                },
            );
        }
        self.revision = self.revision.wrapping_add(1);
        inherited
    }

    /// Token/state updates touch only affected children and their header. No
    /// history traversal, regrouping, parsing or payload preparation here.
    pub fn refresh(&mut self, canonical: &[DisplayRow], changed: &[usize]) -> Vec<usize> {
        let mut dirty = HashSet::new();
        for &child in changed {
            for &visible in &self.locations[child] {
                let row = &mut self.rows[visible];
                if let Some(group) = self.headers.get_mut(&row.key) {
                    group.summary.update(child, &canonical[child]);
                    let nested = child - group.range.start;
                    group.children[nested] = canonical[child].clone();
                    group.scroll.remeasure_items(nested..nested + 1);
                    if failed(&canonical[child]) {
                        group.errors.insert(child);
                    } else {
                        group.errors.remove(&child);
                    }
                    row.body = canonical[group.range.end - 1].body.clone();
                    if let DisplayBody::Information(info) = &mut row.body {
                        info.error = !group.errors.is_empty();
                        info.expandable = true;
                    }
                } else {
                    *row = canonical[child].clone();
                }
                dirty.insert(visible);
            }
        }
        self.revision = self.revision.wrapping_add(1);
        dirty.into_iter().collect()
    }
}

fn failed(row: &DisplayRow) -> bool {
    matches!(&row.body, DisplayBody::Information(info)
        if info.error || info.state == Some(crate::domain::ActivityState::Failed))
}

pub(crate) fn viewport_height(
    scroll: &gpui_kit::ListState,
    count: usize,
    limit: gpui_kit::Pixels,
) -> gpui_kit::Pixels {
    let mut height = gpui_kit::px(0.);
    for index in 0..count {
        height += scroll
            .bounds_for_item(index)
            .map(|bounds| bounds.size.height)
            .unwrap_or(super::information::DISCLOSURE_HEADER_HEIGHT + crate::theme::spacing::XS);
        if height >= limit {
            return limit;
        }
    }
    height
}

fn source_span(row: &DisplayRow) -> Option<(usize, usize)> {
    let mut indices = row
        .sources
        .iter()
        .filter_map(|source| source.timeline_index);
    let first = indices.next()?;
    Some(indices.fold((first, first), |(start, end), index| {
        (start.min(index), end.max(index))
    }))
}

fn hidden_boundary(
    covered: Option<(usize, usize)>,
    next: &DisplayRow,
    represented: &std::collections::BTreeSet<usize>,
) -> bool {
    let (Some((start, end)), Some((first, last))) = (covered, source_span(next)) else {
        return false;
    };
    let (before, after) = if first > end {
        (end, first)
    } else if last < start {
        (last, start)
    } else {
        return false;
    };
    after > before.saturating_add(1)
        && represented.range(before.saturating_add(1)..after).count() != after - before - 1
}
