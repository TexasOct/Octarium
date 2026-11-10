//! Width/height projection only. No resource, draft or command ownership lives
//! here: the layout reads the window and the view state, and every pane is built
//! once with only its style changing as the mode changes.
//!
//! The optional inspector is UI-only. A measured width budget keeps one
//! principal destination usable; composition always wins over auxiliary pages.

#![allow(
    dead_code,
    reason = "mode/short/reading_width consumed by the slices being rebuilt"
)]
use nsh_core::prelude::*;

use super::{
    super::state::{Page, ViewState},
    style::{self, ColorRole, ModernStyled, breakpoint, dimension, space},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Compact,
    Medium,
    Expanded,
    Wide,
}

impl Mode {
    pub(crate) fn is_desktop(self) -> bool {
        matches!(self, Self::Expanded | Self::Wide)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum AuxiliaryPage {
    Files,
    Subagents,
    Git,
}

#[derive(Clone)]
pub(crate) struct Layout {
    pub(crate) mode: Memo<Mode>,
    pub(crate) desktop: Memo<bool>,
    pub(crate) short: Memo<bool>,
    pub(crate) navigation_visible: Memo<bool>,
    pub(crate) conversation_visible: Memo<bool>,
    pub(crate) editor_visible: Memo<bool>,
    pub(crate) files_visible: Memo<bool>,
    pub(crate) sessions_visible: Memo<bool>,
    pub(crate) subagents_visible: Memo<bool>,
    pub(crate) git_visible: Memo<bool>,
    /// Retained presentation choice only; never an observation or resource owner.
    pub(crate) auxiliary: Signal<Option<AuxiliaryPage>>,
    pub(crate) navigation_width: Memo<f32>,
    pub(crate) inset: Memo<f32>,
    pub(crate) gap: Memo<f32>,
    /// Measured surface, safe-area local.
    size: Signal<(f32, f32)>,
}

impl Layout {
    pub(crate) fn new(state: &ViewState) -> Self {
        let safe = safe_area();
        let window = window();
        let size = signal((
            (window.width.0 - safe.left.0 - safe.right.0).max(0.0),
            (window.height.0 - safe.top.0 - safe.bottom.0).max(0.0),
        ));
        let mode = computed(move || match size.get().0 {
            width if width < breakpoint::MEDIUM => Mode::Compact,
            width if width < breakpoint::EXPANDED => Mode::Medium,
            width if width < breakpoint::WIDE => Mode::Expanded,
            _ => Mode::Wide,
        });
        let desktop = computed(move || mode.get().is_desktop());
        let short = computed(move || size.get().1 < breakpoint::SHORT_HEIGHT);
        let page = state.page;
        let composing = state.composing;
        let file_composing = state.file_composing;
        let browser_open = state.file_browser_open;
        let auxiliary = signal(None::<AuxiliaryPage>);
        // Editor browser selection remains the existing file-open/back protocol.
        // Leaving Editor does not make that retained flag a second active pane.
        let active_auxiliary = computed(move || {
            if composing.get() || file_composing.get() {
                None
            } else if page.get() == Page::Editor && browser_open.get() {
                Some(AuxiliaryPage::Files)
            } else {
                auxiliary.get()
            }
        });
        let navigation_visible = computed(move || {
            if composing.get() || file_composing.get() {
                return false;
            }
            (desktop.get()
                && (active_auxiliary.get().is_none()
                    || size.get().0
                        >= dimension::NAVIGATION
                            + dimension::MAIN_MIN
                            + dimension::AUXILIARY_MIN
                            + space::PANE_GAP * 4.0))
                || (page.get() == Page::Workspaces && active_auxiliary.get().is_none())
        });
        // Account for the actual mounted navigation, inspector, gaps and padding.
        // Below this budget an explicit inspector is the sole destination.
        let auxiliary_beside = computed(move || {
            let navigation = if navigation_visible.get() {
                dimension::NAVIGATION
            } else {
                0.0
            };
            desktop.get()
                && size.get().0
                    >= navigation
                        + dimension::MAIN_MIN
                        + dimension::AUXILIARY_MIN
                        + space::PANE_GAP * 4.0
        });
        let principal_visible =
            computed(move || active_auxiliary.get().is_none() || auxiliary_beside.get());
        let editor_visible = computed(move || {
            file_composing.get()
                || (!composing.get() && page.get() == Page::Editor && principal_visible.get())
        });
        let conversation_visible = computed(move || {
            composing.get()
                || (!file_composing.get()
                    && page.get() == Page::Conversation
                    && principal_visible.get())
        });
        let sessions_visible = computed(move || {
            !composing.get()
                && !file_composing.get()
                && page.get() == Page::Sessions
                && principal_visible.get()
        });
        // File activation clears browser_open and changes to Editor. An auxiliary
        // Files request outside Editor must not cover that newly opened buffer.
        let previous_page = signal(page.get_untracked());
        effect(move || {
            let current = page.get();
            if previous_page.get_untracked() != current {
                previous_page.set(current);
                auxiliary.set(None);
            }
        });
        let files_visible = computed(move || active_auxiliary.get() == Some(AuxiliaryPage::Files));
        let subagents_visible =
            computed(move || active_auxiliary.get() == Some(AuxiliaryPage::Subagents));
        let git_visible = computed(move || active_auxiliary.get() == Some(AuxiliaryPage::Git));
        let navigation_width = computed(move || {
            if desktop.get() {
                dimension::NAVIGATION
            } else {
                let padding = if mode.get() == Mode::Compact {
                    space::XS
                } else {
                    space::PANE_GAP
                };
                (size.get().0 - padding * 2.0).max(0.0)
            }
        });
        let inset = computed(move || match mode.get() {
            Mode::Compact | Mode::Medium => dimension::COMPACT_INSET,
            Mode::Expanded | Mode::Wide => dimension::READING_INSET,
        });
        let gap = computed(move || match mode.get() {
            Mode::Compact => space::XS,
            Mode::Medium | Mode::Expanded | Mode::Wide => space::PANE_GAP,
        });
        Self {
            mode,
            desktop,
            short,
            navigation_visible,
            conversation_visible,
            editor_visible,
            files_visible,
            sessions_visible,
            subagents_visible,
            git_visible,
            auxiliary,
            navigation_width,
            inset,
            gap,
            size,
        }
    }

    /// The measured surface, safe-area local (`App` forwards its layout bounds).
    pub(crate) fn measured(&self, bounds: &Bounds<Points>) {
        self.size.set((bounds.size.width.0, bounds.size.height.0));
    }

    /// The available reading width, after the reading inset on both sides.
    pub(crate) fn reading_width(&self) -> impl Fn() -> f32 + 'static {
        let size = self.size;
        let inset = self.inset;
        move || (size.get().0 - inset.get() * 2.0).max(0.0)
    }
}

/// Header-only presentation controls. The existing file-browser flag continues
/// to own Editor's browse/back path; auxiliary selection owns no file resource.
pub(crate) fn auxiliary_controls(
    state: ViewState,
    layout: Layout,
    settings_open: Signal<bool>,
) -> impl IntoElement {
    let page = state.page;
    let browser = state.file_browser_open;
    let auxiliary = layout.auxiliary;
    let files_visible = layout.files_visible;
    let subagents_visible = layout.subagents_visible;
    let git_visible = layout.git_visible;
    let session_composing = state.composing;
    let file_composing = state.file_composing;
    let composing = computed(move || session_composing.get() || file_composing.get());
    view()
        .flex_row()
        .flex_none()
        .items_center()
        .gap(rems(0.15))
        .style_when(move || settings_open.get(), |s| s.hidden())
        .child(
            auxiliary_button("Files")
                .selected(move || files_visible.get())
                .disabled(move || composing.get())
                .accessibility_label("Toggle workspace files")
                .on_press(move || {
                    if composing.get() {
                        return;
                    }
                    if page.get() == Page::Editor {
                        auxiliary.set(None);
                        browser.update(|open| *open = !*open);
                    } else {
                        auxiliary.update(|current| {
                            *current = if *current == Some(AuxiliaryPage::Files) {
                                None
                            } else {
                                Some(AuxiliaryPage::Files)
                            };
                        });
                    }
                }),
        )
        .child(
            auxiliary_button("Subagents")
                .selected(move || subagents_visible.get())
                .disabled(move || composing.get())
                .accessibility_label("Toggle selected session subagents")
                .on_press(move || {
                    if composing.get() {
                        return;
                    }
                    browser.set(false);
                    auxiliary.update(|current| {
                        *current = if *current == Some(AuxiliaryPage::Subagents) {
                            None
                        } else {
                            Some(AuxiliaryPage::Subagents)
                        };
                    });
                }),
        )
        .child(
            auxiliary_button("Git")
                .selected(move || git_visible.get())
                .disabled(move || composing.get())
                .accessibility_label("Toggle read-only workspace Git")
                .on_press(move || {
                    if composing.get() {
                        return;
                    }
                    browser.set(false);
                    auxiliary.update(|current| {
                        *current = if *current == Some(AuxiliaryPage::Git) {
                            None
                        } else {
                            Some(AuxiliaryPage::Git)
                        };
                    });
                }),
        )
        .child(
            auxiliary_button("Back")
                .style_when(
                    move || !files_visible.get() && !subagents_visible.get() && !git_visible.get(),
                    |s| s.hidden(),
                )
                .disabled(move || composing.get())
                .accessibility_label("Back from auxiliary panel")
                .on_press(move || {
                    if !composing.get() {
                        auxiliary.set(None);
                        browser.set(false);
                    }
                }),
        )
}

fn auxiliary_button(label: &'static str) -> nsh_base::ButtonElement {
    nsh_base::button()
        .flex_none()
        .min_h(rems(2.0))
        .px(rems(0.55))
        .rounded(rems(0.4))
        .modern_type(super::style::typography::UI)
        .text_color(style::color(ColorRole::Muted))
        .hover(|s| s.bg(style::color(ColorRole::Hover)))
        .active(|s| s.bg(style::color(ColorRole::Raised)))
        .focus(|s| {
            s.border(px(dimension::BORDER))
                .border_color(style::color(ColorRole::Focus))
        })
        .selected_style(|s| {
            s.bg(style::color(ColorRole::Raised))
                .text_color(style::color(ColorRole::Text))
        })
        .child(text(label))
}
