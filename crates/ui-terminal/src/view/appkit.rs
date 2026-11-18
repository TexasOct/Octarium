//! Retained fixed-cell AppKit surface. No runtime, parser or engine signal lives
//! here: the view renders one bounded frame and reports input commands.
use std::{
    cell::{Cell as Value, RefCell},
    rc::Rc,
    sync::Arc,
};

use alacritty_terminal::term::{TermMode, cell::Flags};
use nsh_platform_macos::{NativeComponent, objc2, objc2_app_kit, objc2_foundation};
use objc2::{
    AnyThread, DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, Sel},
};
use objc2_app_kit::{
    NSBezierPath, NSColor, NSCursor, NSEvent, NSEventModifierFlags, NSFont, NSFontAttributeName,
    NSForegroundColorAttributeName, NSGraphicsContext, NSPasteboard, NSPasteboardTypeString,
    NSResponder, NSTextInputClient, NSTrackingArea, NSTrackingAreaOptions, NSView,
};
use objc2_foundation::{
    NSArray, NSAttributedString, NSAttributedStringKey, NSDictionary, NSNotFound, NSObject,
    NSObjectProtocol, NSPoint, NSRange, NSRangePointer, NSRect, NSSize, NSString,
};

use self::text::{composition_selection, named_key, native_string};
use super::{
    EVENT, FRAME_PROP, paint,
    protocol::{self, Button, Command, Event, Frame, MouseKind, Shape},
};

mod draw;
mod input;
mod text;

#[cfg(test)]
mod tests;

type Emit = dyn Fn(&str, serde_json::Value);

struct Events(Box<Emit>);

impl Events {
    fn emit(&self, name: &str, value: serde_json::Value) {
        (self.0)(name, value);
    }
}

/// Input/ACK/IME coordinates outlive reconstructible display storage. No cells,
/// palette, text or Arc is retained here.
#[derive(Clone)]
struct FrameFacts {
    mount: u64,
    sequence: u64,
    generation: u64,
    rows: u16,
    columns: u16,
    offset: usize,
    mode: u32,
    cursor: protocol::Cursor,
}

impl FrameFacts {
    fn of(frame: &Frame) -> Self {
        Self {
            mount: frame.mount,
            sequence: frame.sequence,
            generation: frame.generation,
            rows: frame.rows,
            columns: frame.columns,
            offset: frame.offset,
            mode: frame.mode,
            cursor: frame.cursor.clone(),
        }
    }
    fn mode(&self) -> TermMode {
        TermMode::from_bits_retain(self.mode)
    }
}

struct State {
    context: Events,
    frame: RefCell<Option<Arc<Frame>>>,
    facts: RefCell<Option<FrameFacts>>,
    display_active: Value<bool>,
    focus_blocked: Value<bool>,
    notice: Value<Option<super::mailbox::Notice>>,
    memory: Option<Arc<std::sync::Mutex<crate::memory::DisplayMemory>>>,
    sequence: Value<u64>,
    generation: Value<u64>,
    retired: Value<bool>,
    marked: RefCell<String>,
    selected: Value<NSRange>,
    /// Last emitted/confirmed geometry; pending identity blocks dedup changes until ACK.
    emitted_size: Value<Option<(u16, u16, u16, u16)>>,
    geometry_pending: Value<Option<(u64, u64, u64)>>,
    geometry_revision: Value<u64>,
    stroke_revision: Value<u64>,
    stroke_reset: RefCell<Option<protocol::StrokeReset>>,
    anchor: Value<Option<(i64, u16)>>,
    /// The button whose press this view reported; its motion/release belong to it.
    pressed: Value<Option<Button>>,
    file_press: RefCell<Option<super::links::Click>>,
    file_stroke: Value<bool>,
    file_navigation: Value<bool>,
    link_cursor: Value<bool>,
    tracking: RefCell<Option<Retained<NSTrackingArea>>>,
    /// Resolved terminal font injected by the leaf; `None` keeps measured default.
    font: RefCell<Option<protocol::Font>>,
    theme: Value<super::presentation::Theme>,
}

impl State {
    fn publish_composition(&self) {
        self.context.emit(
            super::COMPOSITION_EVENT,
            serde_json::Value::Bool(!self.marked.borrow().is_empty()),
        );
    }

    fn emit(&self, command: Command) -> Option<u64> {
        if self.retired.get() {
            return None;
        }
        let Some(sequence) = self.sequence.get().checked_add(1) else {
            self.retired.set(true);
            return None;
        };
        let frame = self.facts.borrow();
        let frame = frame.as_ref()?;
        self.sequence.set(sequence);
        self.context.emit(
            EVENT,
            serde_json::to_value(Event {
                mount: frame.mount,
                sequence,
                generation: frame.generation,
                stroke_revision: self.stroke_revision.get(),
                command,
            })
            .expect("terminal event"),
        );
        Some(sequence)
    }
}

define_class!(
    #[unsafe(super(NSView, NSResponder, NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<State>]
    #[name = "OctariumTerminalGrid"]
    struct Grid;
    unsafe impl NSObjectProtocol for Grid {}
    unsafe impl NSTextInputClient for Grid {
        #[unsafe(method(insertText:replacementRange:))]
        fn insert_text(&self, value: &AnyObject, _replacement: NSRange) {
            let Some(text) = native_string(value) else {
                return;
            };
            self.ivars().marked.borrow_mut().clear();
            self.ivars().selected.set(NSRange::new(0, 0));
            self.ivars().publish_composition();
            // Committed text is written verbatim; it never passes through key encoding.
            if text.len() > protocol::MAX_TEXT {
                // Refuse only this oversized edit, never pause unrelated PTY input.
                objc2_app_kit::NSBeep();
            } else if !text.is_empty() {
                self.ivars().emit(Command::Text(text));
            }
            self.setNeedsDisplay(true);
        }
        #[unsafe(method(doCommandBySelector:))]
        fn command(&self, _selector: Sel) {}
        #[unsafe(method(setMarkedText:selectedRange:replacementRange:))]
        fn set_marked(&self, value: &AnyObject, selected: NSRange, _replacement: NSRange) {
            let Some(text) = native_string(value) else {
                return;
            };
            let Some(selected) = composition_selection(&text, selected) else {
                // Do not leave stale composition disabling recovery/close controls.
                self.ivars().marked.borrow_mut().clear();
                self.ivars().selected.set(NSRange::new(0, 0));
                self.ivars().publish_composition();
                self.setNeedsDisplay(true);
                objc2_app_kit::NSBeep();
                return;
            };
            *self.ivars().marked.borrow_mut() = text;
            self.ivars().selected.set(selected);
            self.ivars().publish_composition();
            self.setNeedsDisplay(true);
        }
        #[unsafe(method(unmarkText))]
        fn unmark(&self) {
            self.ivars().marked.borrow_mut().clear();
            self.ivars().selected.set(NSRange::new(0, 0));
            self.ivars().publish_composition();
            self.setNeedsDisplay(true);
        }
        #[unsafe(method(selectedRange))]
        fn selected_range(&self) -> NSRange {
            self.ivars().selected.get()
        }
        #[unsafe(method(markedRange))]
        fn marked_range(&self) -> NSRange {
            let length = self.ivars().marked.borrow().encode_utf16().count();
            NSRange::new(if length == 0 { NSNotFound as usize } else { 0 }, length)
        }
        #[unsafe(method(hasMarkedText))]
        fn has_marked(&self) -> bool {
            !self.ivars().marked.borrow().is_empty()
        }
        #[unsafe(method_id(attributedSubstringForProposedRange:actualRange:))]
        fn substring(
            &self,
            _range: NSRange,
            _actual: NSRangePointer,
        ) -> Option<Retained<NSAttributedString>> {
            None
        }
        #[unsafe(method_id(validAttributesForMarkedText))]
        fn marked_attributes(&self) -> Retained<NSArray<NSAttributedStringKey>> {
            NSArray::new()
        }
        #[unsafe(method(firstRectForCharacterRange:actualRange:))]
        fn first_rect(&self, range: NSRange, actual: NSRangePointer) -> NSRect {
            if !actual.is_null() {
                unsafe { *actual = range };
            }
            let rect = self.cursor_rect();
            self.window().map_or(NSRect::ZERO, |window| {
                window.convertRectToScreen(self.convertRect_toView(rect, None))
            })
        }
        #[unsafe(method(characterIndexForPoint:))]
        fn character_index(&self, _point: NSPoint) -> usize {
            NSNotFound as usize
        }
    }
    impl Grid {
        #[unsafe(method(isFlipped))]
        fn flipped(&self) -> bool {
            true
        }
        #[unsafe(method(acceptsFirstResponder))]
        fn accepts_focus(&self) -> bool {
            !self.ivars().retired.get()
                && self.ivars().display_active.get()

        }
        #[unsafe(method(updateTrackingAreas))]
        fn update_tracking(&self) {
            unsafe { let _: () = msg_send![super(self), updateTrackingAreas]; }
            self.remove_tracking();
            if self.ivars().retired.get() { return; }
            // Local to this view, follows the visible rect; no global monitor.
            let area = unsafe {
                NSTrackingArea::initWithRect_options_owner_userInfo(
                    NSTrackingArea::alloc(), NSRect::ZERO,
                    NSTrackingAreaOptions::MouseMoved
                        | NSTrackingAreaOptions::MouseEnteredAndExited
                        | NSTrackingAreaOptions::CursorUpdate
                        | NSTrackingAreaOptions::ActiveInKeyWindow
                        | NSTrackingAreaOptions::InVisibleRect,
                    Some(self.as_ref()), None,
                )
            };
            self.addTrackingArea(&area);
            *self.ivars().tracking.borrow_mut() = Some(area);
        }
        #[unsafe(method(cursorUpdate:))]
        fn cursor_update(&self, event: &NSEvent) {
            if !self.update_link_cursor(event.locationInWindow(), event.modifierFlags()) {
                unsafe { let _: () = msg_send![super(self), cursorUpdate: event]; }
            }
        }
        #[unsafe(method(mouseEntered:))]
        fn mouse_entered(&self, event: &NSEvent) {
            self.update_link_cursor(event.locationInWindow(), event.modifierFlags());
        }
        #[unsafe(method(mouseExited:))]
        fn mouse_exited(&self, _event: &NSEvent) {
            self.clear_link_cursor();
        }
        #[unsafe(method(flagsChanged:))]
        fn flags_changed(&self, event: &NSEvent) {
            self.refresh_link_cursor(event.modifierFlags());
            unsafe { let _: () = msg_send![super(self), flagsChanged: event]; }
        }
        #[unsafe(method(mouseMoved:))]
        fn mouse_moved(&self, event: &NSEvent) {
            self.update_link_cursor(event.locationInWindow(), event.modifierFlags());
            self.pointer(event, MouseKind::Motion, None);
        }
        #[unsafe(method(rightMouseDragged:))]
        fn right_mouse_dragged(&self, event: &NSEvent) {
            self.pointer(event, MouseKind::Motion, Some(Button::Right));
        }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            self.focus();
            self.ivars().file_stroke.set(false);
            self.take_file_press();
            if let Some(click) = self.file_click(event) {
                self.ivars().file_stroke.set(true);
                self.ivars().file_press.replace(Some(click));
                self.setNeedsDisplay(true);
                return;
            }
            self.pointer(event, MouseKind::Press, Some(Button::Left));
        }
        #[unsafe(method(mouseDragged:))]
        fn mouse_dragged(&self, event: &NSEvent) {
            if self.ivars().file_stroke.get() {
                self.take_file_press();
                self.clear_link_cursor();
                return;
            }
            self.pointer(event, MouseKind::Motion, Some(Button::Left));
        }
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, event: &NSEvent) {
            if self.ivars().file_stroke.replace(false) {
                let pressed = self.take_file_press();
                self.update_link_cursor(event.locationInWindow(), event.modifierFlags());
                if let Some(pressed) = pressed
                    && let Some(click) = self.file_click(event)
                    && pressed.notice.same_generation(click.notice)
                    && pressed.original == click.original
                    && pressed.row == click.row && pressed.column == click.column
                {
                    self.ivars().context.emit(super::FILE_OPEN_EVENT, serde_json::to_value(click).expect("file click"));
                }
                return;
            }
            self.pointer(event, MouseKind::Release, Some(Button::Left));
        }
        #[unsafe(method(rightMouseDown:))]
        fn right_mouse_down(&self, event: &NSEvent) {
            self.focus();
            self.pointer(event, MouseKind::Press, Some(Button::Right));
        }
        #[unsafe(method(rightMouseUp:))]
        fn right_mouse_up(&self, event: &NSEvent) {
            self.pointer(event, MouseKind::Release, Some(Button::Right));
        }
        #[unsafe(method(otherMouseDown:))]
        fn other_mouse_down(&self, event: &NSEvent) {
            self.focus();
            self.pointer(event, MouseKind::Press, Some(Button::Middle));
        }
        #[unsafe(method(otherMouseUp:))]
        fn other_mouse_up(&self, event: &NSEvent) {
            self.pointer(event, MouseKind::Release, Some(Button::Middle));
        }
        #[unsafe(method(otherMouseDragged:))]
        fn other_mouse_dragged(&self, event: &NSEvent) {
            self.pointer(event, MouseKind::Motion, Some(Button::Middle));
        }
        #[unsafe(method(scrollWheel:))]
        fn wheel(&self, event: &NSEvent) {
            self.scroll_event(event);
        }
        #[unsafe(method(keyDown:))]
        fn key_down(&self, event: &NSEvent) {
            let flags = event.modifierFlags();
            if flags.contains(NSEventModifierFlags::Command) {
                if event
                    .charactersIgnoringModifiers()
                    .is_some_and(|text| text.to_string() == "v")
                {
                    self.paste();
                    return;
                }
                // Every other application shortcut keeps its native behavior.
                unsafe {
                    let _: () = msg_send![super(self), keyDown: event];
                }
                return;
            }
            let character = event.characters().map(|text| text.to_string());
            let logical = event
                .charactersIgnoringModifiers()
                .map(|text| text.to_string())
                .unwrap_or_default();
            let key = named_key(event.keyCode());
            // The input manager gets every composition key, including arrows and
            // Return. Only actual commits submit text, so a key is never sent twice.
            if self.ivars().marked.borrow().is_empty()
                && (key.is_some()
                    || flags.intersects(NSEventModifierFlags::Control | NSEventModifierFlags::Option))
            {
                self.ivars().emit(Command::Key {
                    key: key.unwrap_or(&logical).to_owned(),
                    shift: flags.contains(NSEventModifierFlags::Shift),
                    alt: flags.contains(NSEventModifierFlags::Option),
                    control: flags.contains(NSEventModifierFlags::Control),
                    platform: false,
                    character,
                });
            } else {
                let events = NSArray::from_slice(&[event]);
                self.interpretKeyEvents(&events);
            }
        }
        #[unsafe(method(setFrameSize:))]
        fn frame_size(&self, size: NSSize) {
            unsafe {
                let _: () = msg_send![super(self), setFrameSize: size];
            }
            self.resize_grid();
        }
        #[unsafe(method(viewDidChangeEffectiveAppearance))]
        fn appearance(&self) {
            unsafe {
                let _: () = msg_send![super(self), viewDidChangeEffectiveAppearance];
            }
            self.setNeedsDisplay(true);
        }
        #[unsafe(method(viewDidChangeBackingProperties))]
        fn backing(&self) {
            unsafe {
                let _: () = msg_send![super(self), viewDidChangeBackingProperties];
            }
            self.resize_grid();
            self.setNeedsDisplay(true);
        }
        #[unsafe(method(drawRect:))]
        fn draw(&self, dirty: NSRect) {
            self.paint(dirty);
        }
    }
);

impl Grid {
    fn remove_tracking(&self) {
        if let Some(area) = self.ivars().tracking.borrow_mut().take() {
            self.removeTrackingArea(&area);
        }
    }

    fn focus(&self) {
        if self.ivars().retired.get() || !self.ivars().display_active.get() {
            return;
        }
        if let Some(window) = self.window() {
            window.makeFirstResponder(Some(self));
        }
    }

    fn fail(&self, error: &str) {
        let mut end = error.len().min(protocol::MAX_ERROR);
        while !error.is_char_boundary(end) {
            end -= 1;
        }
        // The body owns actionable diagnostics; never paint them over PTY output.
        self.ivars().emit(Command::Error(error[..end].to_owned()));
    }

    /// Native measured monospace metrics, not product spacing constants.
    fn metrics(&self) -> (Retained<NSFont>, f64, f64) {
        let injected = self.ivars().font.borrow().clone();
        let size = injected
            .as_ref()
            .and_then(|font| font.size)
            .unwrap_or(octarium_ui_theme::design::typography::CODE.size as f64);
        let font = injected
            .as_ref()
            .and_then(|font| font.family.as_deref())
            .into_iter()
            .flat_map(super::presentation::families)
            .find_map(|family| {
                if matches!(
                    family.to_ascii_lowercase().as_str(),
                    "monospace" | "ui-monospace" | "system-ui"
                ) {
                    Some(NSFont::monospacedSystemFontOfSize_weight(size, 0.0))
                } else {
                    NSFont::fontWithName_size(&NSString::from_str(&family), size)
                }
            })
            .unwrap_or_else(|| NSFont::monospacedSystemFontOfSize_weight(size, 0.0));
        let attributes: Retained<NSDictionary<NSAttributedStringKey, AnyObject>> =
            NSDictionary::from_slices(&[unsafe { NSFontAttributeName }], &[font.as_ref()]);
        let size: NSSize =
            unsafe { msg_send![&*NSString::from_str("M"), sizeWithAttributes: &*attributes] };
        let scale = self
            .window()
            .map_or(1.0, |window| window.backingScaleFactor())
            .max(1.0);
        let width = (size.width * scale).ceil() / scale;
        let height = ((font.ascender() - font.descender() + font.leading()) * scale).ceil() / scale;
        (font, width.max(1.0), height.max(1.0))
    }

    fn content(&self) -> super::presentation::Geometry {
        let bounds = self.bounds();
        super::presentation::Geometry::new(
            bounds.origin.x,
            bounds.origin.y,
            bounds.size.width,
            bounds.size.height,
        )
    }

    fn cursor_rect(&self) -> NSRect {
        let (_, width, height) = self.metrics();
        let content = self.content();
        self.ivars()
            .facts
            .borrow()
            .as_ref()
            .map_or(NSRect::ZERO, |frame| {
                NSRect::new(
                    NSPoint::new(
                        content.x + f64::from(frame.cursor.column) * width,
                        content.y
                            + (i64::from(frame.cursor.line) + frame.offset as i64) as f64 * height,
                    ),
                    NSSize::new(width, height),
                )
            })
    }

    /// Viewport cell under a window point; `None` outside the grid.
    fn cell_at(&self, point: NSPoint) -> Option<(i64, u16)> {
        let (_, width, height) = self.metrics();
        let frame = self.ivars().facts.borrow();
        let frame = frame.as_ref()?;
        self.content().cell(
            (point.x, point.y),
            (width, height),
            (frame.rows, frame.columns),
            false,
        )
    }

    fn resize_grid(&self) {
        if self.ivars().facts.borrow().is_none() || self.ivars().geometry_pending.get().is_some() {
            return;
        }
        let (_, width, height) = self.metrics();
        let (rows, columns) = self.content().size(width, height);
        let size = (rows, columns, width.ceil() as u16, height.ceil() as u16);
        if protocol::valid_size(size.0, size.1, size.2, size.3)
            && self.ivars().emitted_size.get() != Some(size)
        {
            let emitted = self.ivars().emit(Command::Resize {
                rows: size.0,
                columns: size.1,
                width: size.2,
                height: size.3,
            });
            if let Some(sequence) = emitted {
                let frame = self.ivars().facts.borrow();
                if let Some(frame) = frame.as_ref() {
                    self.ivars().geometry_pending.set(Some((
                        frame.mount,
                        frame.generation,
                        sequence,
                    )));
                    self.ivars().emitted_size.set(Some(size));
                }
            }
        }
    }

    fn reconcile_stroke(&self) {
        let reset = self.ivars().stroke_reset.borrow().clone();
        let Some(reset) = reset else {
            return;
        };
        let source_matches = self.ivars().facts.borrow().as_ref().is_some_and(|frame| {
            frame.mount == reset.mount && frame.generation == reset.generation
        });
        if source_matches && reset.revision >= self.ivars().stroke_revision.get() {
            if reset.revision > self.ivars().stroke_revision.get() {
                self.take_file_press();
                self.clear_link_cursor();
                self.ivars().pressed.set(None);
                self.ivars().anchor.set(None);
                self.ivars().stroke_revision.set(reset.revision);
            }
            self.ivars().emit(Command::StrokeAck {
                revision: reset.revision,
            });
        }
    }

    fn geometry_ack(&self, ack: protocol::Geometry) {
        if self.ivars().geometry_pending.get() != Some((ack.mount, ack.generation, ack.sequence))
            || ack.revision <= self.ivars().geometry_revision.get()
            || !self
                .ivars()
                .facts
                .borrow()
                .as_ref()
                .is_some_and(|frame| frame.mount == ack.mount && frame.generation == ack.generation)
        {
            return;
        }
        self.ivars().geometry_revision.set(ack.revision);
        match ack.state {
            protocol::GeometryState::Confirmed => {
                self.ivars().emitted_size.set(Some(ack.size));
                self.ivars().geometry_pending.set(None);
                self.resize_grid(); // A newer bounds change may have coalesced while waiting.
            }
            protocol::GeometryState::NotAdmitted if ack.retry => {
                self.ivars().geometry_pending.set(None);
                self.ivars().emitted_size.set(None);
                self.resize_grid(); // Fresh current geometry, never replay the rejected payload.
            }
            protocol::GeometryState::InFlight
            | protocol::GeometryState::Unknown
            | protocol::GeometryState::NotAdmitted => {}
        }
    }
}

pub(super) struct Terminal {
    grid: Retained<Grid>,
    reported_focus: bool,
}

impl Terminal {
    fn new(context: Events, mtm: MainThreadMarker) -> Self {
        let allocated = Grid::alloc(mtm).set_ivars(Rc::new(State {
            context,
            frame: RefCell::new(None),
            facts: RefCell::new(None),
            display_active: Value::new(true),
            focus_blocked: Value::new(false),
            notice: Value::new(None),
            memory: crate::memory::register_display(true),
            sequence: Value::new(0),
            generation: Value::new(0),
            retired: Value::new(false),
            marked: RefCell::new(String::new()),
            selected: Value::new(NSRange::new(0, 0)),
            emitted_size: Value::new(None),
            geometry_pending: Value::new(None),
            geometry_revision: Value::new(0),
            stroke_revision: Value::new(0),
            stroke_reset: RefCell::new(None),
            anchor: Value::new(None),
            pressed: Value::new(None),
            file_press: RefCell::new(None),
            file_stroke: Value::new(false),
            file_navigation: Value::new(false),
            link_cursor: Value::new(false),
            tracking: RefCell::new(None),
            font: RefCell::new(None),
            theme: Value::new(super::presentation::Theme::new(false)),
        }));
        let grid = unsafe { msg_send![super(allocated), initWithFrame: NSRect::ZERO] };
        Self {
            grid,
            reported_focus: false,
        }
    }
}

impl NativeComponent for Terminal {
    fn command(&mut self, name: &str, _args: &serde_json::Value) {
        if !matches!(name, "restoreFocus" | "observeFocus") {
            return;
        }
        if name == "restoreFocus" {
            if self.grid.ivars().focus_blocked.get() {
                return;
            }
            self.grid.focus();
        }
        let focused = self
            .grid
            .window()
            .and_then(|w| w.firstResponder())
            .is_some_and(|r| std::ptr::eq(&*r, &*self.grid as &objc2_app_kit::NSResponder));
        if focused && (!self.reported_focus || name == "restoreFocus") {
            self.grid
                .ivars()
                .context
                .emit("focused", serde_json::Value::Null);
        }
        self.reported_focus = focused;
    }
    fn view(&self) -> Retained<NSView> {
        Retained::from(&*self.grid as &NSView)
    }

    fn set_prop(&mut self, name: &str, value: Option<&serde_json::Value>) {
        if name == "focusBlocked" {
            self.grid
                .ivars()
                .focus_blocked
                .set(value.and_then(serde_json::Value::as_bool).unwrap_or(false));
            // Native composition owns pointer coverage. Keep uncovered cells
            // interactive; only stale programmatic focus is inhibited.
            return;
        }
        if name == "fileNavigation" {
            let enabled = value.and_then(serde_json::Value::as_bool).unwrap_or(false);
            self.grid.ivars().file_navigation.set(enabled);
            if !enabled {
                self.grid.take_file_press();
                self.grid.clear_link_cursor();
            }
            return;
        }
        if name == "displayActive" {
            let active = value.and_then(serde_json::Value::as_bool).unwrap_or(true);
            self.grid.ivars().display_active.set(active);
            self.grid.setHidden(!active);
            if let Some(memory) = &self.grid.ivars().memory {
                let mut stats = octarium_sync::PoisonExt::lock_or_recover(&**memory);
                stats.active = active;
                if !active {
                    stats.frame = false;
                    stats.vec_capacity_bytes = 0;
                    stats.text_capacity_bytes = 0;
                    stats.sampled_at = None;
                }
            }
            if !active {
                // Only the display payload is disposable. Facts, original geometry,
                // sequence, stroke ACK and marked text remain in custody.
                self.grid.ivars().frame.borrow_mut().take();
                self.grid.take_file_press();
                self.grid.clear_link_cursor();
                self.grid.setNeedsDisplay(true);
            } else if let Some(notice) = self.grid.ivars().notice.get() {
                // NSH may deliver frame and visibility props in either order.
                self.set_prop(
                    FRAME_PROP,
                    Some(&serde_json::to_value(notice).expect("notice")),
                );
            }
            return;
        }
        if name == "theme" {
            if let Some(theme) = value.and_then(|value| serde_json::from_value(value.clone()).ok())
            {
                self.grid.ivars().theme.set(theme);
                self.grid.setNeedsDisplay(true);
            }
            return;
        }
        if name == "stroke" {
            if let Some(reset) = value.and_then(|value| {
                serde_json::from_value::<protocol::StrokeReset>(value.clone()).ok()
            }) {
                let stale = self
                    .grid
                    .ivars()
                    .stroke_reset
                    .borrow()
                    .as_ref()
                    .is_some_and(|old| {
                        old.mount == reset.mount
                            && old.generation == reset.generation
                            && old.revision > reset.revision
                    });
                let current_source =
                    self.grid
                        .ivars()
                        .facts
                        .borrow()
                        .as_ref()
                        .is_none_or(|frame| {
                            frame.mount == reset.mount && frame.generation == reset.generation
                        });
                if !stale && current_source {
                    *self.grid.ivars().stroke_reset.borrow_mut() = Some(reset);
                    self.grid.reconcile_stroke();
                }
            }
            return;
        }
        if name == "geometry" {
            if let Some(ack) = value
                .and_then(|value| serde_json::from_value::<protocol::Geometry>(value.clone()).ok())
            {
                self.grid.geometry_ack(ack);
            }
            return;
        }
        if name == "font" {
            // A resolved Terminal font change recomputes cell geometry; marked text
            // and selection stay untouched so composition stays continuous.
            let font = value
                .and_then(|value| serde_json::from_value::<protocol::Font>(value.clone()).ok())
                .unwrap_or_default();
            *self.grid.ivars().font.borrow_mut() = Some(font);
            self.grid.resize_grid();
            self.grid.setNeedsDisplay(true);
            return;
        }
        if name != FRAME_PROP || value.is_none_or(serde_json::Value::is_null) {
            return;
        }
        let result = value
            .cloned()
            .ok_or("Missing terminal frame notification".to_string())
            .and_then(|value| {
                serde_json::from_value::<super::mailbox::Notice>(value)
                    .map_err(|error| error.to_string())
            })
            .map(|notice| {
                self.grid.ivars().notice.set(Some(notice));
                if self.grid.ivars().display_active.get() {
                    super::mailbox::resolve(notice)
                } else {
                    None
                }
            });
        // A notification from a retired mount has no authority to resurrect it.
        let result = match result {
            Ok(Some(frame)) => Ok(frame),
            Ok(None) => return,
            Err(error) => Err(error),
        };
        match result {
            Ok(frame) => {
                let stale = self
                    .grid
                    .ivars()
                    .facts
                    .borrow()
                    .as_ref()
                    .is_some_and(|old| {
                        old.mount != frame.mount
                            || old.sequence > frame.sequence
                            || old.generation > frame.generation
                    });
                if stale {
                    // A delayed notification is harmless; keep the newer grid.
                    return;
                }
                // Coalesced notifications can resolve to the same latest frame.
                if self.grid.ivars().frame.borrow().is_some()
                    && self
                        .grid
                        .ivars()
                        .facts
                        .borrow()
                        .as_ref()
                        .is_some_and(|old| {
                            old.mount == frame.mount
                                && old.sequence == frame.sequence
                                && old.generation == frame.generation
                        })
                {
                    return;
                }
                if self.grid.ivars().generation.get() != frame.generation {
                    self.grid.ivars().geometry_pending.set(None);
                    self.grid.ivars().emitted_size.set(None);
                    self.grid.ivars().geometry_revision.set(0);
                    self.grid.ivars().stroke_revision.set(0);
                    self.grid.ivars().pressed.set(None);
                    self.grid.ivars().anchor.set(None);
                }
                self.grid.ivars().generation.set(frame.generation);
                if let Some(memory) = &self.grid.ivars().memory {
                    frame.measure(&mut octarium_sync::PoisonExt::lock_or_recover(&**memory));
                }
                *self.grid.ivars().facts.borrow_mut() = Some(FrameFacts::of(&frame));
                *self.grid.ivars().frame.borrow_mut() = Some(frame);
                self.grid.reconcile_stroke();
                self.grid.resize_grid();
                if self.grid.ivars().link_cursor.get() {
                    self.grid
                        .refresh_link_cursor(NSEvent::modifierFlags_class());
                }
                self.grid.setNeedsDisplay(true);
            }
            Err(error) => self.grid.fail(&error),
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.grid.ivars().emit(Command::Dispose);
        self.grid.ivars().retired.set(true);
        self.grid.clear_link_cursor();
        self.grid.remove_tracking();
        self.grid.ivars().frame.borrow_mut().take();
        self.grid.ivars().facts.borrow_mut().take();
        self.grid.ivars().marked.borrow_mut().clear();
    }
}

pub(super) fn native_host(
    emit: impl Fn(&str, serde_json::Value) + 'static,
) -> Box<dyn NativeComponent> {
    Box::new(Terminal::new(
        Events(Box::new(emit)),
        MainThreadMarker::new().expect("native component on the main thread"),
    ))
}

pub(super) fn register(components: &nsh_platform_macos::Components) {
    components.register(
        super::COMPONENT,
        Rc::new(|context| native_host(move |name, value| context.emit(name, value))),
    );
}
