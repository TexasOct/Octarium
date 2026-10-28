//! Retained compatibility wrapper over GPUI's public virtual ListState.
use std::{
    cell::{Cell, RefCell},
    ops::Range,
    rc::Rc,
};

use gpui_kit::{
    AnyElement, App, Axis, Bounds, Context, Entity, FollowMode, InteractiveElement as _,
    IntoElement, ListAlignment, ListOffset, ListState, ParentElement as _, Pixels, Point, Role,
    SharedString, Size, StatefulInteractiveElement as _, Styled as _, TestSupportExt as _, Window,
    component::{
        ActiveTheme as _, Disableable as _, IconName, Sizable as _,
        button::ButtonVariants as _,
        scroll::{ScrollableElement as _, ScrollableMask, ScrollbarHandle},
    },
    div, list,
    prelude::FluentBuilder as _,
    px,
};

use super::layout;

type RowRenderer = Rc<RefCell<Box<dyn FnMut(usize, &mut Window, &mut App) -> AnyElement>>>;

#[cfg(test)]
mod tests;

#[derive(Clone)]
#[non_exhaustive]
pub struct TranscriptScrollbarHandle<H = ListState> {
    list: H,
    navigation: Rc<Cell<u64>>,
    observer_pending: Rc<Cell<bool>>,
    wheel_recorded: Rc<Cell<bool>>,
}

impl<H: ScrollbarHandle + Clone> TranscriptScrollbarHandle<H> {
    pub(crate) fn for_handle<T: ScrollbarHandle + Clone>(
        &self,
        handle: T,
    ) -> TranscriptScrollbarHandle<T> {
        TranscriptScrollbarHandle {
            list: handle,
            navigation: self.navigation.clone(),
            observer_pending: self.observer_pending.clone(),
            wheel_recorded: self.wheel_recorded.clone(),
        }
    }

    pub fn handle(&self) -> &H {
        &self.list
    }

    pub fn detached(handle: H) -> Self {
        Self {
            list: handle,
            navigation: Rc::default(),
            observer_pending: Rc::default(),
            wheel_recorded: Rc::default(),
        }
    }
}

impl<H: ScrollbarHandle + Clone> ScrollbarHandle for TranscriptScrollbarHandle<H> {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        ScrollbarHandle::viewport_bounds(&self.list)
    }

    fn offset(&self) -> Point<Pixels> {
        ScrollbarHandle::offset(&self.list)
    }

    fn set_offset(&self, offset: Point<Pixels>) {
        // The transcript's capture listener can already have fenced this
        // wheel before an inner mask consumes it. Scrollbar input has no such
        // capture and must advance the shared epoch here.
        if !self.wheel_recorded.replace(false) {
            self.navigation.set(self.navigation.get() + 1);
        }
        self.observer_pending.set(true);
        ScrollbarHandle::set_offset(&self.list, offset);
    }

    fn content_size(&self) -> Size<Pixels> {
        ScrollbarHandle::content_size(&self.list)
    }

    fn start_drag(&self) {
        ScrollbarHandle::start_drag(&self.list);
    }

    fn end_drag(&self) {
        ScrollbarHandle::end_drag(&self.list);
    }
}

#[non_exhaustive]
pub struct TranscriptScrollerState {
    pub(crate) list: ListState,
    scrollbar: TranscriptScrollbarHandle,
    callback_pending: bool,
    renderer: Option<RowRenderer>,
    pub(crate) tool_timers: std::collections::HashMap<
        super::presentation::DisplayKey,
        Entity<super::tool_time::ToolTimer>,
    >,
    jump_label: SharedString,
    /// Last viewport size the retained list was laid out against. A change
    /// means the actual pane/viewport geometry moved, so a paused reader is
    /// clamped to its surviving source row on the next frame.
    last_viewport: Option<Size<Pixels>>,
    /// Surviving paused anchor (source row and pixel offset) plus the
    /// navigation epoch it belongs to, kept while the viewport is stable.
    last_anchor: Option<(ListOffset, u64)>,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) scroll_notifications: usize,
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) viewport_changes: usize,
    #[cfg(test)]
    pub(crate) remeasure_notifications: usize,
}
impl TranscriptScrollerState {
    pub(crate) fn scrollbar_handle(&self) -> TranscriptScrollbarHandle {
        self.scrollbar.clone()
    }
    pub fn new(count: usize, cx: &mut Context<Self>) -> Self {
        let list = ListState::new(count, ListAlignment::Top, px(400.));
        list.set_follow_mode(FollowMode::Tail);
        let weak = cx.weak_entity();
        list.set_scroll_handler(move |_, _, cx| {
            // ListState already invalidates its drawing view. Coalesce the
            // observer work shared with the mask's capture-phase listener.
            let _ = weak.update(cx, |state, cx| state.schedule_scroll_notification(cx));
        });
        let scrollbar = TranscriptScrollbarHandle {
            list: list.clone(),
            navigation: Rc::new(Cell::new(0)),
            observer_pending: Rc::new(Cell::new(false)),
            wheel_recorded: Rc::new(Cell::new(false)),
        };
        Self {
            list,
            scrollbar,
            callback_pending: false,
            renderer: None,
            tool_timers: Default::default(),
            jump_label: SharedString::default(),
            last_viewport: None,
            last_anchor: None,
            #[cfg(any(test, feature = "test-support"))]
            scroll_notifications: 0,
            #[cfg(any(test, feature = "test-support"))]
            viewport_changes: 0,
            #[cfg(test)]
            remeasure_notifications: 0,
        }
    }

    pub fn navigation(&self) -> u64 {
        self.scrollbar.navigation.get()
    }

    pub fn record_navigation(&self) {
        self.scrollbar.navigation.set(self.navigation() + 1);
    }

    fn schedule_scroll_notification(&mut self, cx: &mut Context<Self>) {
        if self.callback_pending {
            return;
        }
        self.callback_pending = true;
        let weak = cx.weak_entity();
        cx.defer(move |cx| {
            let _ = weak.update(cx, |state, cx| {
                state.callback_pending = false;
                #[cfg(any(test, feature = "test-support"))]
                {
                    state.scroll_notifications += 1;
                }
                cx.notify();
            });
        });
    }

    pub fn item_count(&self) -> usize {
        self.list.item_count()
    }

    pub fn is_following_tail(&self) -> bool {
        self.list.is_following_tail()
    }

    pub(crate) fn is_scrolled_up(&self) -> bool {
        self.list.max_offset_for_scrollbar().y > px(0.)
            && !self.list.is_following_tail()
            && !self.list.is_scrolled_to_end().unwrap_or(false)
    }

    pub fn logical_scroll_top(&self) -> ListOffset {
        self.list.logical_scroll_top()
    }

    pub fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.list.viewport_bounds()
    }

    /// Actual pane/viewport size the retained list was last laid out against.
    ///
    /// Consumers resolve the shared reading column from this value outside
    /// `ListState`'s row-render mutable borrow, so a row callback never reads
    /// list geometry while the list is mid-layout.
    pub fn viewport_size(&self) -> Size<Pixels> {
        self.list.viewport_bounds().size
    }

    /// The shared reading column resolved against the actual pane viewport.
    pub(crate) fn reading_column(&self) -> layout::ReadingColumn {
        layout::ReadingColumn::for_pane(self.viewport_size().width)
    }

    /// Detects an actual pane/viewport geometry change and clamps a paused
    /// reader to its surviving source row.
    ///
    /// The list is re-laid out when its element bounds change, so this runs
    /// from the scroller's own render without reading list geometry inside a
    /// row callback. It reads the previous frame's viewport: by the time the
    /// size change is observed, the list has already re-laid out at the new
    /// geometry, so the clamp sees freshly committed item bounds. A collapsed
    /// (zero) viewport is not a change to act on, and the very first layout
    /// only records the initial size.
    fn note_viewport_change(&mut self) {
        let size = self.viewport_size();
        if size.width <= px(0.) || size.height <= px(0.) {
            return;
        }
        match self.last_viewport {
            None => {
                self.last_viewport = Some(size);
                self.remember_anchor();
            }
            Some(previous) if previous == size => self.remember_anchor(),
            Some(_) => {
                self.last_viewport = Some(size);
                #[cfg(any(test, feature = "test-support"))]
                {
                    self.viewport_changes += 1;
                }
                self.settle_paused_viewport();
            }
        }
    }

    /// Remembers the paused reader's source row and pixel offset so a geometry
    /// change can restore it. Tail mode has no anchor to keep.
    fn remember_anchor(&mut self) {
        self.last_anchor = if self.list.is_following_tail() {
            None
        } else {
            Some((self.list.logical_scroll_top(), self.navigation()))
        };
    }

    /// Clamps a paused reader to its surviving source row after a geometry
    /// change.
    ///
    /// The list keeps the item index across relayout, so the anchor row
    /// survives; only the pixel offset is clamped to the row's re-measured
    /// height. Tail mode keeps following the end, a vanished row is left to the
    /// source-anchor path instead of being papered over with an offset, and a
    /// user scroll or Jump that advanced the navigation epoch cancels the
    /// queued restore. Returns whether the anchor actually moved.
    fn settle_paused_viewport(&mut self) -> bool {
        let Some((anchor, navigation)) = self.last_anchor else {
            return false;
        };
        if self.navigation() != navigation || self.list.is_following_tail() {
            return false;
        }
        if anchor.item_ix >= self.item_count() {
            return false;
        }
        let Some(bounds) = self.list.bounds_for_item(anchor.item_ix) else {
            return false;
        };
        let clamped = anchor.offset_in_item.min(bounds.size.height);
        let current = self.list.logical_scroll_top();
        if current.item_ix == anchor.item_ix && current.offset_in_item == clamped {
            return false;
        }
        self.list.scroll_to(ListOffset {
            item_ix: anchor.item_ix,
            offset_in_item: clamped,
        });
        true
    }

    pub fn bounds_for_item(&self, index: usize) -> Option<Bounds<Pixels>> {
        self.list.bounds_for_item(index)
    }

    pub(crate) fn splice(
        &mut self,
        range: Range<usize>,
        count: usize,
        cx: &mut Context<Self>,
    ) -> bool {
        if range.start > range.end || range.end > self.item_count() {
            return false;
        }
        let predecessor = range.start.checked_sub(1);
        self.list.splice(range, count);
        if let Some(last) = self.item_count().checked_sub(1) {
            self.list.remeasure_items(last..last + 1);
            if let Some(previous) = predecessor.filter(|p| *p < self.item_count() && *p != last) {
                self.list.remeasure_items(previous..previous + 1);
            }
        }
        cx.notify();
        true
    }

    pub fn remeasure_items(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> bool {
        if range.start > range.end || range.end > self.item_count() {
            return false;
        }
        self.list.remeasure_items(range);
        #[cfg(test)]
        {
            self.remeasure_notifications += 1;
        }
        cx.notify();
        true
    }

    /// Remeasures valid row indexes, ignoring indexes outside the current list.
    /// Returns whether any row was accepted, notifying once for the whole batch.
    pub fn remeasure_many(&mut self, indexes: &[usize], cx: &mut Context<Self>) -> bool {
        let count = self.item_count();
        let mut accepted = false;
        for &index in indexes {
            if index < count {
                self.list.remeasure_items(index..index + 1);
                accepted = true;
            }
        }
        if accepted {
            #[cfg(test)]
            {
                self.remeasure_notifications += 1;
            }
            cx.notify();
        }
        accepted
    }

    pub fn scroll_to(&mut self, mut offset: ListOffset, cx: &mut Context<Self>) -> bool {
        if offset.item_ix >= self.item_count() {
            return false;
        }
        let value = f32::from(offset.offset_in_item);
        offset.offset_in_item = px(if value.is_finite() { value.max(0.) } else { 0. });
        self.list.scroll_to(offset);
        cx.notify();
        true
    }

    #[cfg(any(test, feature = "test-support"))]
    pub fn scroll_to_item(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        self.record_navigation();
        self.scroll_to(
            ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            },
            cx,
        )
    }

    pub fn scroll_to_end(&mut self, cx: &mut Context<Self>) {
        self.record_navigation();
        self.list.set_follow_mode(FollowMode::Tail);
        self.list.scroll_to_end();
        cx.notify();
    }
}

pub fn render(
    state: Entity<TranscriptScrollerState>,
    jump_label: SharedString,
    renderer: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static,
    _window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    state.update(cx, |state, _| {
        state.jump_label = jump_label;
        state.renderer = Some(Rc::new(RefCell::new(Box::new(renderer))));
    });
    state
}

impl gpui_kit::Render for TranscriptScrollerState {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        if self.scrollbar.observer_pending.replace(false) {
            self.schedule_scroll_notification(cx);
        }
        self.note_viewport_change();
        let renderer = self
            .renderer
            .clone()
            .expect("mounted scroller has a renderer");
        render_view(
            cx.entity(),
            self.scrollbar.clone(),
            self.is_scrolled_up(),
            self.jump_label.clone(),
            move |index, window, cx| renderer.borrow_mut()(index, window, cx),
            window,
            cx,
        )
    }
}

fn render_view(
    state: Entity<TranscriptScrollerState>,
    scrollbar: TranscriptScrollbarHandle,
    scrolled_up: bool,
    jump_label: SharedString,
    mut renderer: impl FnMut(usize, &mut Window, &mut App) -> AnyElement + 'static,
    window: &mut Window,
    cx: &mut App,
) -> impl IntoElement {
    let list_state = scrollbar.list.clone();
    let count = list_state.item_count();
    let visibility = gpui_kit::base::motion::transition(
        ("session-conversation-list", "jump-button-visibility"),
        if scrolled_up { 1. } else { 0. },
        gpui_kit::base::motion::Transition::new(std::time::Duration::from_millis(200)),
        window,
        cx,
    );
    let tokens = cx.theme().semantic_tokens();
    let wheel_state = state.clone();
    div()
        .id("session-conversation-list-viewport")
        .role(Role::Log)
        .relative()
        .size_full()
        .min_h_0()
        .min_w_0()
        .overflow_hidden()
        .child(
            gpui_kit::canvas(
                |bounds, window, _| window.insert_hitbox(bounds, gpui_kit::HitboxBehavior::Normal),
                move |_, hitbox, window, _| {
                    let wheel_state = wheel_state.clone();
                    window.on_mouse_event(
                        move |event: &gpui_kit::ScrollWheelEvent, phase, window, cx| {
                            if phase.capture()
                                && hitbox.should_handle_scroll(window)
                                && event.delta.pixel_delta(window.line_height()).y != px(0.)
                            {
                                wheel_state.update(cx, |state, cx| {
                                    state.record_navigation();
                                    let recorded = state.scrollbar.wheel_recorded.clone();
                                    recorded.set(true);
                                    cx.defer(move |_| recorded.set(false));
                                    // The retained mask consumes ordinary wheel input before
                                    // ListState's listener, so navigation is recorded here.
                                    state.schedule_scroll_notification(cx);
                                });
                            }
                        },
                    );
                },
            )
            .absolute()
            .size_full(),
        )
        .child(
            list(list_state.clone(), move |index, window, cx| {
                div()
                    .w_full()
                    .min_w_0()
                    // The region's one outer gutter owner; the reading column is
                    // centred and capped inside it.
                    .px(layout::GUTTER)
                    .when(index + 1 < count, |row| row.pb(crate::theme::spacing::XS))
                    .child(renderer(index, window, cx))
                    .into_any_element()
            })
            .size_full()
            .min_h_0()
            .py_2(),
        )
        .vertical_scrollbar(&scrollbar)
        .child(ScrollableMask::new(Axis::Vertical, &list_state).id("session-conversation-list"))
        .when(scrolled_up || visibility > 0., |root| {
            root.child(
                div()
                    .id("session-conversation-navigation")
                    .test_support()
                    .absolute()
                    .right(crate::theme::spacing::LG)
                    .bottom(crate::theme::spacing::SM)
                    .opacity(visibility)
                    .child(
                        minipi_component::controls::button((
                            gpui_kit::ElementId::from("session-conversation-list"),
                            "jump-to-latest",
                        ))
                        .secondary()
                        .with_size(px(32.))
                        .icon(IconName::ArrowDown)
                        .tooltip(jump_label.clone())
                        .accessibility_label(jump_label)
                        .rounded(cx.theme().radius_full())
                        .border_1()
                        .border_color(tokens.colors.border)
                        .bg(tokens.colors.background)
                        .text_color(tokens.colors.foreground)
                        .disabled(!scrolled_up)
                        .on_click(move |_, _, cx| {
                            state.update(cx, |state, cx| state.scroll_to_end(cx));
                        }),
                    ),
            )
        })
}

impl TranscriptScrollerState {
    pub fn list(&self) -> &ListState {
        &self.list
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn scroll_notifications(&self) -> usize {
        self.scroll_notifications
    }
    #[cfg(any(test, feature = "test-support"))]
    pub fn viewport_changes(&self) -> usize {
        self.viewport_changes
    }
}
