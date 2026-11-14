//! Pure desktop BSP. Projection never rewrites topology or resource ownership.
//! `retire` is structural only: callers must first resolve every resource close.
#![allow(
    dead_code,
    reason = "preference helpers kept for the restored client shell"
)]

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) struct LeafId(pub(crate) usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct SplitId(pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Axis {
    Horizontal,
    Vertical,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Left,
    Right,
    Top,
    Bottom,
}

impl Edge {
    pub(crate) fn axis(self) -> Axis {
        match self {
            Self::Left | Self::Right => Axis::Horizontal,
            Self::Top | Self::Bottom => Axis::Vertical,
        }
    }

    fn before(self) -> bool {
        matches!(self, Self::Left | Self::Top)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Rect {
    pub(crate) x: f32,
    pub(crate) y: f32,
    pub(crate) width: f32,
    pub(crate) height: f32,
}

#[derive(Clone, Debug, PartialEq)]
enum Node {
    Leaf(LeafId),
    Split {
        id: SplitId,
        axis: Axis,
        ratio: f32,
        first: Box<Node>,
        second: Box<Node>,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Tiling {
    root: Node,
    pub(crate) active: LeafId,
    next_leaf: usize,
    next_split: u64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Boundary {
    pub(crate) id: SplitId,
    pub(crate) axis: Axis,
    pub(crate) rect: Rect,
    pub(crate) parent: Rect,
    pub(crate) ratio: f32,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Projection {
    pub(crate) leaves: Vec<(LeafId, Rect)>,
    pub(crate) boundaries: Vec<Boundary>,
}

impl Default for Tiling {
    fn default() -> Self {
        Self {
            root: Node::Leaf(LeafId(0)),
            active: LeafId(0),
            next_leaf: 1,
            next_split: 0,
        }
    }
}

impl Tiling {
    /// Capture topology only. The caller supplies stable resource tabs separately.
    pub(crate) fn snapshot(&self) -> octarium_store::workspaces::layout::DesktopLayout {
        use octarium_store::workspaces::layout::{DesktopLayout, LayoutAxis, LayoutNode};
        fn encode(node: &Node) -> LayoutNode {
            match node {
                Node::Leaf(id) => LayoutNode::Leaf {
                    id: id.0 as u32,
                    tabs: Vec::new(),
                    selected: None,
                },
                Node::Split {
                    axis,
                    ratio,
                    first,
                    second,
                    ..
                } => LayoutNode::Split {
                    axis: match axis {
                        Axis::Horizontal => LayoutAxis::Horizontal,
                        Axis::Vertical => LayoutAxis::Vertical,
                    },
                    ratio: *ratio,
                    first: Box::new(encode(first)),
                    second: Box::new(encode(second)),
                },
            }
        }
        DesktopLayout {
            version: DesktopLayout::VERSION,
            root: encode(&self.root),
            active_leaf: self.active.0 as u32,
            focus: None,
            closed_session_tab_ids: Vec::new(),
        }
    }

    /// Allocate fresh split identities; runtime counters never come from disk.
    pub(crate) fn restore(
        layout: &octarium_store::workspaces::layout::DesktopLayout,
    ) -> Result<Self, String> {
        use octarium_store::workspaces::layout::{LayoutAxis, LayoutNode};
        layout.validate()?;
        // Live leaves index a bounded registry. Reject sparse, untrusted indices
        // rather than allocating a vector sized by an on-disk integer.
        fn decode(
            node: &LayoutNode,
            next_leaf: &mut usize,
            next_split: &mut u64,
        ) -> Result<Node, String> {
            Ok(match node {
                LayoutNode::Leaf { id, .. } => {
                    let id = usize::try_from(*id).map_err(|_| "desktop leaf id overflow")?;
                    if id >= octarium_domain::workspace::MAX_LAYOUT_NODES {
                        return Err("desktop leaf id exceeds native registry limit".into());
                    }
                    *next_leaf = (*next_leaf).max(id + 1);
                    Node::Leaf(LeafId(id))
                }
                LayoutNode::Split {
                    axis,
                    ratio,
                    first,
                    second,
                } => {
                    let id = SplitId(*next_split);
                    *next_split += 1;
                    Node::Split {
                        id,
                        axis: match axis {
                            LayoutAxis::Horizontal => Axis::Horizontal,
                            LayoutAxis::Vertical => Axis::Vertical,
                        },
                        ratio: *ratio,
                        first: Box::new(decode(first, next_leaf, next_split)?),
                        second: Box::new(decode(second, next_leaf, next_split)?),
                    }
                }
            })
        }
        let mut next_leaf = 0;
        let mut next_split = 0;
        let root = decode(&layout.root, &mut next_leaf, &mut next_split)?;
        Ok(Self {
            root,
            active: LeafId(layout.active_leaf as usize),
            next_leaf,
            next_split,
        })
    }

    pub(crate) fn leaves(&self) -> Vec<LeafId> {
        let mut leaves = Vec::new();
        self.root.collect(&mut leaves);
        leaves
    }

    pub(crate) fn contains(&self, id: LeafId) -> bool {
        self.leaves().contains(&id)
    }

    pub(crate) fn focus(&mut self, id: LeafId) {
        if self.contains(id) {
            self.active = id;
        }
    }

    pub(crate) fn split(&mut self, leaf: LeafId, axis: Axis) -> Option<LeafId> {
        self.split_at(
            leaf,
            match axis {
                Axis::Horizontal => Edge::Right,
                Axis::Vertical => Edge::Bottom,
            },
        )
    }

    /// Retained native-host registries never reuse a leaf index after restore.
    pub(crate) fn reserve_leaf_ids(&mut self, count: usize) {
        self.next_leaf = self.next_leaf.max(count);
    }

    pub(crate) fn split_at(&mut self, leaf: LeafId, edge: Edge) -> Option<LeafId> {
        if !self.contains(leaf) || self.next_leaf >= octarium_domain::workspace::MAX_LAYOUT_NODES {
            return None;
        }
        let next = LeafId(self.next_leaf);
        let next_leaf = self.next_leaf.checked_add(1)?;
        let next_split = self.next_split.checked_add(1)?;
        let mut root = self.root.clone();
        root.insert(leaf, next, SplitId(self.next_split), edge);
        self.root = root;
        self.next_leaf = next_leaf;
        self.next_split = next_split;
        self.active = next;
        Some(next)
    }

    /// Move an existing pane, never its native hosts or just its selected tab.
    pub(crate) fn relocate(&mut self, source: LeafId, target: LeafId, edge: Edge) -> bool {
        if source == target || !self.contains(source) || !self.contains(target) {
            return false;
        }
        let Some(next_split) = self.next_split.checked_add(1) else {
            return false;
        };
        let mut root = self.root.clone();
        root.remove(source, &mut None);
        root.insert(target, source, SplitId(self.next_split), edge);
        self.root = root;
        self.next_split = next_split;
        self.active = source;
        true
    }

    /// No backend action. The custody owner calls this only after successful close.
    pub(crate) fn retire(&mut self, leaf: LeafId) -> Option<LeafId> {
        if !self.contains(leaf) {
            return None;
        }
        let leaves = self.leaves();
        if leaves.len() == 1 {
            let next = LeafId(self.next_leaf);
            self.next_leaf = self.next_leaf.checked_add(1)?;
            self.root = Node::Leaf(next);
            self.active = next;
            return Some(next);
        }
        let mut neighbor = None;
        self.root.remove(leaf, &mut neighbor);
        if self.active == leaf {
            self.active = neighbor.expect("removed leaf has sibling");
        }
        Some(self.active)
    }

    pub(crate) fn project(&self, width: f32, height: f32, gap: f32, minimum: f32) -> Projection {
        let width = finite_extent(width);
        let height = finite_extent(height);
        let mut out = Projection::default();
        self.root.project(
            Rect {
                x: 0.0,
                y: 0.0,
                width,
                height,
            },
            finite_extent(gap),
            finite_extent(minimum),
            &mut out,
        );
        out
    }

    /// Compact projection is reversible and does not mutate the desktop tree.
    pub(crate) fn display(&self, width: f32, height: f32, gap: f32, minimum: f32) -> Projection {
        let (required_w, required_h) = self.root.minimum(minimum, gap);
        if width < required_w || height < required_h {
            Projection {
                leaves: vec![(
                    self.active,
                    Rect {
                        width: finite_extent(width),
                        height: finite_extent(height),
                        ..Rect::default()
                    },
                )],
                boundaries: Vec::new(),
            }
        } else {
            self.project(width, height, gap, minimum)
        }
    }

    pub(crate) fn resize(&mut self, id: SplitId, ratio: f32) {
        if ratio.is_finite() {
            self.root.resize(id, ratio.clamp(0.0, 1.0));
        }
    }
}

fn finite_extent(value: f32) -> f32 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

impl Node {
    fn insert(&mut self, target: LeafId, source: LeafId, split: SplitId, edge: Edge) {
        let (first, second) = if edge.before() {
            (source, target)
        } else {
            (target, source)
        };
        self.replace(
            target,
            Node::Split {
                id: split,
                axis: edge.axis(),
                ratio: 0.5,
                first: Box::new(Node::Leaf(first)),
                second: Box::new(Node::Leaf(second)),
            },
        );
    }

    fn collect(&self, out: &mut Vec<LeafId>) {
        match self {
            Self::Leaf(id) => out.push(*id),
            Self::Split { first, second, .. } => {
                first.collect(out);
                second.collect(out);
            }
        }
    }
    fn first(&self) -> LeafId {
        match self {
            Self::Leaf(id) => *id,
            Self::Split { first, .. } => first.first(),
        }
    }
    fn replace(&mut self, leaf: LeafId, node: Node) {
        match self {
            Self::Leaf(id) if *id == leaf => *self = node,
            Self::Split { first, second, .. } => {
                let mut ids = Vec::new();
                first.collect(&mut ids);
                if ids.contains(&leaf) {
                    first.replace(leaf, node);
                } else {
                    second.replace(leaf, node);
                }
            }
            _ => {}
        }
    }
    fn remove(&mut self, leaf: LeafId, neighbor: &mut Option<LeafId>) {
        if let Self::Split { first, second, .. } = self {
            if **first == Self::Leaf(leaf) {
                *neighbor = Some(second.first());
                *self = *second.clone();
            } else if **second == Self::Leaf(leaf) {
                *neighbor = Some(first.first());
                *self = *first.clone();
            } else {
                first.remove(leaf, neighbor);
                if neighbor.is_none() {
                    second.remove(leaf, neighbor);
                }
            }
        }
    }

    fn minimum(&self, min: f32, gap: f32) -> (f32, f32) {
        match self {
            Self::Leaf(_) => (min, min),
            Self::Split {
                axis,
                first,
                second,
                ..
            } => {
                let (aw, ah) = first.minimum(min, gap);
                let (bw, bh) = second.minimum(min, gap);
                match axis {
                    Axis::Horizontal => (aw + bw + gap, ah.max(bh)),
                    Axis::Vertical => (aw.max(bw), ah + bh + gap),
                }
            }
        }
    }

    fn project(&self, rect: Rect, gap: f32, min: f32, out: &mut Projection) {
        match self {
            Self::Leaf(id) => out.leaves.push((*id, rect)),
            Self::Split {
                id,
                axis,
                ratio,
                first,
                second,
            } => {
                let horizontal = *axis == Axis::Horizontal;
                let extent = if horizontal { rect.width } else { rect.height };
                let gap = gap.min(extent);
                let available = extent - gap;
                let (aw, ah) = first.minimum(min, gap);
                let (bw, bh) = second.minimum(min, gap);
                let (a, b) = if horizontal { (aw, bw) } else { (ah, bh) };
                let offset = if available >= a + b {
                    (available * ratio).clamp(a, available - b)
                } else {
                    available * ratio
                };
                let mut first_rect = rect;
                let mut second_rect = rect;
                let mut boundary = rect;
                if horizontal {
                    first_rect.width = offset;
                    second_rect.x += offset + gap;
                    second_rect.width = available - offset;
                    boundary.x += offset;
                    boundary.width = gap;
                } else {
                    first_rect.height = offset;
                    second_rect.y += offset + gap;
                    second_rect.height = available - offset;
                    boundary.y += offset;
                    boundary.height = gap;
                }
                out.boundaries.push(Boundary {
                    id: *id,
                    axis: *axis,
                    rect: boundary,
                    parent: rect,
                    ratio: if available > 0.0 {
                        offset / available
                    } else {
                        *ratio
                    },
                });
                first.project(first_rect, gap, min, out);
                second.project(second_rect, gap, min, out);
            }
        }
    }
    fn resize(&mut self, target: SplitId, value: f32) {
        if let Self::Split {
            id,
            ratio,
            first,
            second,
            ..
        } = self
        {
            if *id == target {
                *ratio = value;
            } else {
                first.resize(target, value);
                second.resize(target, value);
            }
        }
    }
}

/// Offset is native total movement from press, never accumulated per move.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Gesture {
    origin: Option<(f32, f32)>,
    pub(crate) admitted: Option<f32>,
}

impl Gesture {
    pub(crate) fn begin(&mut self, boundary: Boundary, gap: f32) {
        let extent = if boundary.axis == Axis::Horizontal {
            boundary.parent.width
        } else {
            boundary.parent.height
        };
        let available = extent - gap;
        if available.is_finite() && available > 0.0 {
            self.origin = Some((boundary.ratio, available));
            self.admitted = Some(boundary.ratio);
        }
    }
    pub(crate) fn moved(&mut self, offset: f32, allowed: bool) -> Option<f32> {
        // Once marked text interrupts this drag, later unmarking must not resume
        // a stale native gesture with its original offset.
        if !allowed {
            self.origin = None;
        }
        if allowed
            && offset.is_finite()
            && let Some((ratio, extent)) = self.origin
        {
            self.admitted = Some((ratio + offset / extent).clamp(0.0, 1.0));
        }
        self.admitted
    }
    pub(crate) fn finish(&mut self, offset: f32, allowed: bool) -> Option<f32> {
        let value = self.moved(offset, allowed);
        self.origin = None;
        self.admitted = None;
        value
    }
}

#[cfg(test)]
mod tests;
