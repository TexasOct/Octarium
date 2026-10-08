//! Retained compatibility wrapper over GPUI's public virtual ListState.
use gpui_kit::TestSupportExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::{ScrollableElement as _, ScrollableMask, ScrollbarHandle};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, IconName, Sizable as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, Axis, Bounds, Context, Entity, FollowMode, IntoElement, ListAlignment,
    ListOffset, ListState, ParentElement as _, Pixels, Point, Role, SharedString, Size,
    Styled as _, Window, div, list, px,
};
use gpui_kit::{InteractiveElement as _, StatefulInteractiveElement as _};
use std::ops::Range;
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

type RowRenderer = Rc<RefCell<Box<dyn FnMut(usize, &mut Window, &mut App) -> AnyElement>>>;

#[derive(Clone)]
struct TranscriptScrollbarHandle {
    list: ListState,
    navigation: Rc<Cell<u64>>,
    observer_pending: Rc<Cell<bool>>,
}

impl ScrollbarHandle for TranscriptScrollbarHandle {
    fn viewport_bounds(&self) -> Bounds<Pixels> {
        ScrollbarHandle::viewport_bounds(&self.list)
    }
    fn offset(&self) -> Point<Pixels> {
        ScrollbarHandle::offset(&self.list)
    }
    fn set_offset(&self, offset: Point<Pixels>) {
        self.navigation.set(self.navigation.get() + 1);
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

pub(in crate::ui) struct TranscriptScrollerState {
    pub(super) list: ListState,
    scrollbar: TranscriptScrollbarHandle,
    callback_pending: bool,
    renderer: Option<RowRenderer>,
    jump_label: SharedString,
    #[cfg(test)]
    pub(super) scroll_notifications: usize,
}
impl TranscriptScrollerState {
    pub(super) fn new(count: usize, cx: &mut Context<Self>) -> Self {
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
        };
        Self {
            list,
            scrollbar,
            callback_pending: false,
            renderer: None,
            jump_label: SharedString::default(),
            #[cfg(test)]
            scroll_notifications: 0,
        }
    }
    pub(super) fn navigation(&self) -> u64 {
        self.scrollbar.navigation.get()
    }
    pub(super) fn record_navigation(&self) {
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
                #[cfg(test)]
                {
                    state.scroll_notifications += 1;
                }
                cx.notify();
            });
        });
    }
    pub(super) fn item_count(&self) -> usize {
        self.list.item_count()
    }
    pub(super) fn is_following_tail(&self) -> bool {
        self.list.is_following_tail()
    }
    pub(super) fn is_scrolled_up(&self) -> bool {
        self.list.max_offset_for_scrollbar().y > px(0.)
            && !self.list.is_following_tail()
            && !self.list.is_scrolled_to_end().unwrap_or(false)
    }
    pub(super) fn logical_scroll_top(&self) -> ListOffset {
        self.list.logical_scroll_top()
    }
    pub(super) fn viewport_bounds(&self) -> Bounds<Pixels> {
        self.list.viewport_bounds()
    }
    pub(super) fn bounds_for_item(&self, index: usize) -> Option<Bounds<Pixels>> {
        self.list.bounds_for_item(index)
    }
    pub(super) fn splice(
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
    pub(super) fn remeasure_items(&mut self, range: Range<usize>, cx: &mut Context<Self>) -> bool {
        if range.start > range.end || range.end > self.item_count() {
            return false;
        }
        self.list.remeasure_items(range);
        cx.notify();
        true
    }
    pub(super) fn scroll_to(&mut self, mut offset: ListOffset, cx: &mut Context<Self>) -> bool {
        if offset.item_ix >= self.item_count() {
            return false;
        }
        let value = f32::from(offset.offset_in_item);
        offset.offset_in_item = px(if value.is_finite() { value.max(0.) } else { 0. });
        self.list.scroll_to(offset);
        cx.notify();
        true
    }
    #[cfg(test)]
    pub(super) fn scroll_to_item(&mut self, index: usize, cx: &mut Context<Self>) -> bool {
        self.record_navigation();
        self.scroll_to(
            ListOffset {
                item_ix: index,
                offset_in_item: px(0.),
            },
            cx,
        )
    }
    pub(super) fn scroll_to_end(&mut self, cx: &mut Context<Self>) {
        self.record_navigation();
        self.list.set_follow_mode(FollowMode::Tail);
        self.list.scroll_to_end();
        cx.notify();
    }
}

pub(super) fn render(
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
                    .px(crate::theme::spacing::LG)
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
                        Button::new((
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
