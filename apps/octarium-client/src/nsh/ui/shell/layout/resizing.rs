//! Drawer gesture state is presentation only: live widths never replace a
//! retained preference merely because the window becomes smaller.
use nsh_base::{HandleEdge, resize_handle};
use nsh_core::{AccessibilityActionDef, AccessibilityValue, prelude::*};
use octarium_i18n::message::MessageId;
use octarium_ui_theme::style::{self, dimension};

use crate::nsh::{ui::shell::layout::Layout, window::ViewState};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Drawer {
    Navigation,
    Inspector,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Resize {
    desired: Option<f32>,
    origin: Option<f32>,
    live: Option<f32>,
}

impl Resize {
    pub(super) fn wanted(&self) -> Option<f32> {
        self.live.or(self.desired)
    }

    fn begin(&mut self, current: f32) {
        if current.is_finite() {
            self.origin = Some(current);
            self.live = Some(current);
        }
    }

    fn moved(&mut self, offset: f32, drawer: Drawer) {
        if let Some(origin) = self.origin.filter(|_| offset.is_finite()) {
            let (min, max) = drawer.range();
            self.live = Some((origin + offset * drawer.direction()).clamp(min, max));
        }
    }

    fn finish(&mut self, offset: f32, drawer: Drawer, allowed: bool) {
        if allowed {
            self.moved(offset, drawer);
        }
        if self.origin.take().is_some() {
            self.desired = self.live.take();
        }
    }

    pub(super) fn step(&mut self, current: f32, delta: f32, drawer: Drawer) {
        if self.origin.is_none() && current.is_finite() {
            let (min, max) = drawer.range();
            self.desired = Some((current + delta).clamp(min, max));
        }
    }
}

impl Drawer {
    fn range(self) -> (f32, f32) {
        match self {
            Self::Navigation => (dimension::NAVIGATION_MIN, dimension::NAVIGATION_MAX),
            Self::Inspector => (dimension::INSPECTOR_MIN, dimension::INSPECTOR_MAX),
        }
    }
    fn direction(self) -> f32 {
        match self {
            Self::Navigation => 1.0,
            Self::Inspector => -1.0,
        }
    }
}

impl Layout {
    pub(crate) fn drawer_handle(
        &self,
        drawer: Drawer,
        state: ViewState,
        copy: ReadSignal<std::rc::Rc<std::cell::RefCell<octarium_i18n::I18n>>>,
    ) -> impl IntoElement + use<> {
        let (resize, width, edge, label) = match drawer {
            Drawer::Navigation => (
                self.navigation_resize,
                self.navigation_width,
                HandleEdge::Trailing,
                MessageId::ShellResizeNavigation,
            ),
            Drawer::Inspector => (
                self.inspector_resize,
                self.inspector_width,
                HandleEdge::Leading,
                MessageId::ShellResizeInspector,
            ),
        };
        let disabled = computed(move || state.navigation_blocked());
        let (min, max) = drawer.range();
        style::resize_grip()
            .absolute()
            .top(px(0.0))
            .bottom(px(0.0))
            .z_index(4)
            .map(move |view| match drawer {
                Drawer::Navigation => view.right(px(0.0)),
                Drawer::Inspector => view.left(px(0.0)),
            })
            .disabled(move || disabled.get())
            .optional_label(move || Some(copy.with(|i18n| i18n.borrow_mut().tr(label, &[])).into()))
            .accessibility_value(move || {
                Some(AccessibilityValue {
                    min: Some(min),
                    max: Some(max),
                    now: Some(width.get()),
                    ..Default::default()
                })
            })
            .accessibility_actions(vec![
                AccessibilityActionDef {
                    name: "increment".into(),
                    label: None,
                },
                AccessibilityActionDef {
                    name: "decrement".into(),
                    label: None,
                },
            ])
            .on_accessibility_action(move |action: &str| {
                if disabled.get_untracked() {
                    return;
                }
                let delta = match action {
                    "increment" => dimension::RESIZE_STEP,
                    "decrement" => -dimension::RESIZE_STEP,
                    _ => return,
                };
                resize.update(|resize| resize.step(width.get_untracked(), delta, drawer));
            })
            .child(
                view()
                    .w_full()
                    .h_full()
                    .accessibility_elements_hidden(true)
                    .child(
                        resize_handle()
                            .edge(edge)
                            .disabled(move || disabled.get())
                            .on_drag_start(move || {
                                if !disabled.get_untracked() {
                                    resize.update(|resize| resize.begin(width.get_untracked()));
                                }
                            })
                            .on_drag_move(move |offset: &Points| {
                                if !disabled.get_untracked() {
                                    resize.update(|resize| resize.moved(offset.0, drawer));
                                }
                            })
                            .on_drag_end(move |offset: &Points| {
                                let allowed = !disabled.get_untracked();
                                resize.update(|resize| resize.finish(offset.0, drawer, allowed));
                            }),
                    ),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn live_drag_is_relative_to_press_and_commits_only_on_end() {
        let mut resize = Resize::default();
        resize.begin(240.0);
        resize.moved(20.0, Drawer::Navigation);
        resize.moved(30.0, Drawer::Navigation);
        assert_eq!(resize.wanted(), Some(270.0));
        assert_eq!(resize.desired, None);
        resize.finish(30.0, Drawer::Navigation, true);
        assert_eq!(resize.desired, Some(270.0));
        assert_eq!(resize.origin, None);
        assert_eq!(resize.live, None);
    }
    #[test]
    fn composition_starting_mid_drag_freezes_the_last_admitted_width() {
        for drawer in [Drawer::Navigation, Drawer::Inspector] {
            let mut resize = Resize::default();
            resize.begin(260.0);
            resize.moved(20.0, drawer);
            let before = resize.wanted();
            resize.finish(120.0, drawer, false);
            assert_eq!(resize.wanted(), before);
            assert_eq!(resize.desired, before);
            assert_eq!(resize.origin, None);
        }
    }

    #[test]
    fn right_drawer_reverses_offset_and_rejects_invalid_geometry() {
        let mut resize = Resize::default();
        resize.begin(285.0);
        resize.moved(-40.0, Drawer::Inspector);
        assert_eq!(resize.wanted(), Some(325.0));
        resize.moved(f32::NAN, Drawer::Inspector);
        assert_eq!(resize.wanted(), Some(325.0));
        resize.finish(-1000.0, Drawer::Inspector, true);
        assert_eq!(resize.desired, Some(dimension::INSPECTOR_MAX));
        resize.step(210.0, -10.0, Drawer::Inspector);
        assert_eq!(resize.desired, Some(dimension::INSPECTOR_MIN));
    }
}
