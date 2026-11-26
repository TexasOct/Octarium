//! NSH's own `Terminal` fed from the daemon PTY.
//!
//! The component (nsh-base) owns the hard parts: keyboard bindings, IME
//! composition, selection and copy, cursor drawing, resize settling and the
//! virtualized scrollback. This adapter only moves bytes: the controller's raw
//! journal into `TerminalApi::write_bytes`, and the component's `Data`/`Resize`
//! events back through the worker. A second alacritty parse in the controller
//! still owns status, title and OSC 52; none of that is duplicated here.
use std::{cell::Cell, rc::Rc, sync::Arc};

use alacritty_terminal::term::TermMode;
use nsh_base::{Terminal, TerminalApi, TerminalEmulatorFactory, TerminalEvent, TerminalProps};
use nsh_core::NodeId;
use nsh_core::{
    element::{ComponentRef, Prop, component_ref},
    prelude::*,
};

use super::{
    TerminalFocus, TerminalFont, mailbox,
    protocol::{self, Command, Frame},
};

/// Cell metrics the component's font gives the grid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Metrics {
    pub cell_width: f32,
    pub line_height: f32,
}

impl Default for Metrics {
    fn default() -> Self {
        Self {
            cell_width: 8.0,
            line_height: 19.0,
        }
    }
}

fn font_size(font: &TerminalFont) -> f32 {
    font.size
        .map(|size| size as f32)
        .unwrap_or(octarium_ui_theme::design::typography::CODE.size)
}

fn line_height(size: f32) -> f32 {
    let code = octarium_ui_theme::design::typography::CODE;
    (size * code.line_height / code.size).max(size)
}

fn css(font: &TerminalFont) -> String {
    let family = font.family.clone().unwrap_or_else(|| "monospace".into());
    let families = nsh_core::css_font_families(&family);
    format!(
        "{}px {}",
        font_size(font),
        if families.is_empty() {
            "monospace"
        } else {
            &families
        }
    )
}

fn metrics(font: &TerminalFont) -> Metrics {
    let width = nsh_core::element::measure_text(&css(font), "0000000000").0 / 10.0;
    let size = font_size(font);
    Metrics {
        cell_width: if width > 0.0 { width } else { 8.0 },
        line_height: line_height(size),
    }
}

fn debug_line(message: impl std::fmt::Display) {
    if std::env::var_os("OCTARIUM_TERMINAL_DEBUG").is_none() {
        return;
    }
    eprintln!("{message}");
    if let Some(path) = std::env::var_os("OCTARIUM_TERMINAL_DEBUG_LOG") {
        use std::io::Write as _;
        if let Ok(mut file) = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
        {
            let _ = writeln!(file, "{message}");
        }
    }
}

/// Everything one mounted terminal binds at construction.
pub(super) struct Inputs {
    pub notice: Signal<Option<mailbox::Notice>>,
    pub worker: Rc<super::observation::Worker>,
    pub font: Option<Rc<dyn Fn() -> TerminalFont>>,
    pub focus: Option<TerminalFocus>,
    pub clipboard: Signal<Option<(u64, String)>>,
    pub blocked: Rc<dyn Fn() -> bool>,
    pub active: Rc<dyn Fn() -> bool>,
}

pub(super) struct Grid {
    notice: Signal<Option<mailbox::Notice>>,
    worker: Rc<super::observation::Worker>,
    font: Option<Rc<dyn Fn() -> TerminalFont>>,
    focus: Option<TerminalFocus>,
    clipboard: Signal<Option<(u64, String)>>,
    blocked: Rc<dyn Fn() -> bool>,
    active: Rc<dyn Fn() -> bool>,
    terminal: ComponentRef<Terminal>,
    stream: Option<Arc<crate::termini::Stream>>,
    epoch: Cell<u64>,
    offset: Cell<usize>,
    clipboard_serial: Cell<u64>,
    focused_once: Cell<bool>,
    focus_attempts: Cell<u8>,
    setup: Cell<bool>,
    metrics: Cell<Metrics>,
    sent: Cell<Option<(u16, u16, u16, u16)>>,
    pending: Cell<Option<(u16, u16, u16, u16)>>,
    resize_epoch: Cell<u64>,
    sequence: Cell<u64>,
    /// A press reported to a mouse-tracking program; its motion follows.
    captured: Cell<bool>,
    /// The component instance the journal was replayed into; a remount (a
    /// workspace switch) starts a fresh emulator that needs the journal again.
    node: Cell<Option<NodeId>>,
    /// The pane's visibility at the last tick, for focus-on-return.
    was_active: Cell<bool>,
}

impl Grid {
    pub(super) fn new(inputs: Inputs) -> Rc<Self> {
        let initial = inputs
            .font
            .as_ref()
            .map(|font| metrics(&font()))
            .unwrap_or_default();
        let stream = mailbox::termini(inputs.worker.mount());
        Rc::new(Self {
            notice: inputs.notice,
            worker: inputs.worker,
            font: inputs.font,
            focus: inputs.focus,
            clipboard: inputs.clipboard,
            blocked: inputs.blocked,
            active: inputs.active,
            terminal: component_ref(),
            stream,
            epoch: Cell::new(0),
            offset: Cell::new(0),
            clipboard_serial: Cell::new(0),
            focused_once: Cell::new(false),
            focus_attempts: Cell::new(0),
            setup: Cell::new(false),
            metrics: Cell::new(initial),
            sent: Cell::new(None),
            pending: Cell::new(None),
            resize_epoch: Cell::new(0),
            sequence: Cell::new(0),
            captured: Cell::new(false),
            node: Cell::new(None),
            was_active: Cell::new(false),
        })
    }

    fn font(&self) -> TerminalFont {
        self.font.as_ref().map(|font| font()).unwrap_or_default()
    }

    fn frame(&self) -> Option<Arc<Frame>> {
        let notice = self.notice.get_untracked()?;
        mailbox::resolve(notice)
    }

    fn send(&self, command: Command) {
        let Some(frame) = self.frame() else { return };
        let sequence = self.sequence.get().wrapping_add(1).max(1);
        self.sequence.set(sequence);
        let event = protocol::Event {
            mount: frame.mount,
            sequence,
            generation: frame.generation,
            stroke_revision: 0,
            command,
        };
        if event.validate() {
            let _ = self.worker.submit(event);
        }
    }

    fn api(&self) -> Option<Rc<TerminalApi>> {
        self.terminal.api::<TerminalApi>()
    }

    /// Moves the journal's new bytes into the component, resetting its parser on
    /// a gap so no suffix is fed into stale modes.
    fn pump(&self) {
        let Some(api) = self.api() else { return };
        let Some(stream) = self.stream.as_ref() else {
            return;
        };
        // A remounted component owns a fresh emulator: replay the current
        // epoch from its start, or the pane comes back showing only the bytes
        // that arrived after the switch.
        let node = self.terminal.node();
        if node.is_some() && self.node.replace(node) != node {
            self.epoch.set(0);
            self.offset.set(0);
            self.sent.set(None);
            debug_line("nsh-terminal remount replay");
        }
        let read = stream.read(self.epoch.get(), self.offset.get());
        let epoch = read.epoch;
        if epoch != self.epoch.get() {
            self.epoch.set(epoch);
            self.offset.set(0);
            self.sent.set(None);
            debug_line(format_args!("nsh-terminal replay epoch {epoch}"));
            api.reset();
        }
        if !read.bytes.is_empty() {
            debug_line(format_args!(
                "nsh-terminal pump epoch={epoch} bytes={}",
                read.bytes.len()
            ));
            api.write_bytes(&read.bytes);
            self.offset.set(self.offset.get() + read.bytes.len());
        }
    }

    fn resize_from(&self, columns: u32, rows: u32) {
        let metrics = self.metrics.get();
        let cell_width = metrics.cell_width.ceil().clamp(1.0, 512.0) as u16;
        let cell_height = metrics.line_height.ceil().clamp(1.0, 512.0) as u16;
        let size = (
            rows.clamp(1, 65535) as u16,
            columns.clamp(1, 65535) as u16,
            cell_width,
            cell_height,
        );
        if !protocol::valid_size(size.0, size.1, size.2, size.3) {
            return;
        }
        if self.sent.get() == Some(size) || self.pending.get() == Some(size) {
            return;
        }
        self.pending.set(Some(size));
        let epoch = self.resize_epoch.get().wrapping_add(1);
        self.resize_epoch.set(epoch);
        if debug_line_enabled() {
            debug_line(format_args!("nsh-terminal resize -> {}x{}", size.1, size.0));
        }
        // The component settles its own emulator size; the program gets the
        // PTY resize right away (the daemon already accepted the last one).
        self.pending.set(None);
        self.sent.set(Some(size));
        self.send(Command::Resize {
            rows: size.0,
            columns: size.1,
            width: size.2,
            height: size.3,
        });
    }

    /// The cell under a pointer position, clamped to the reported grid.
    fn cell_in(&self, position: Point<Points>, columns: u16, rows: u16) -> (u16, u16) {
        cell_at_position(position, self.metrics.get(), columns, rows)
    }

    /// The program asked for the mouse (mode 1000/1002/1003); local selection
    /// and scrolling then belong to it.
    fn tracking(&self) -> Option<Arc<Frame>> {
        let frame = self.frame()?;
        TermMode::from_bits_retain(frame.mode)
            .intersects(TermMode::MOUSE_MODE)
            .then_some(frame)
    }

    fn mouse_press(&self, event: &PressEvent) {
        if (self.blocked)() {
            return;
        }
        if let Some(api) = self.api() {
            api.focus();
        }
        let Some(frame) = self.tracking() else { return };
        let (column, row) = self.cell_in(event.position, frame.columns, frame.rows);
        self.captured.set(true);
        self.send(Command::Mouse {
            column,
            row,
            kind: protocol::MouseKind::Press,
            button: Some(protocol::Button::Left),
            shift: event.modifiers.shift,
            alt: event.modifiers.alt,
            control: event.modifiers.ctrl,
        });
    }

    fn mouse_move(&self, event: &MouseEvent) {
        if !self.captured.get() {
            return;
        }
        let Some(frame) = self.tracking() else {
            return;
        };
        let (column, row) = self.cell_in(event.position, frame.columns, frame.rows);
        self.send(Command::Mouse {
            column,
            row,
            kind: protocol::MouseKind::Motion,
            button: Some(protocol::Button::Left),
            shift: event.modifiers.shift,
            alt: event.modifiers.alt,
            control: event.modifiers.ctrl,
        });
    }

    fn mouse_up(&self, event: &MouseEvent) {
        if !self.captured.replace(false) {
            return;
        }
        let Some(frame) = self.tracking() else {
            return;
        };
        let (column, row) = self.cell_in(event.position, frame.columns, frame.rows);
        self.send(Command::Mouse {
            column,
            row,
            kind: protocol::MouseKind::Release,
            button: Some(protocol::Button::Left),
            shift: event.modifiers.shift,
            alt: event.modifiers.alt,
            control: event.modifiers.ctrl,
        });
    }

    fn mouse_wheel(&self, event: &WheelEvent) {
        let Some(frame) = self.tracking() else {
            return;
        };
        let metrics = self.metrics.get();
        let (dx, dy) = match event.delta {
            WheelDelta::Points(point) => (
                point.x.0 / metrics.cell_width.max(1.0),
                point.y.0 / metrics.line_height.max(1.0),
            ),
            WheelDelta::Lines(point) => (point.x, point.y),
        };
        let (column, row) = self.cell_in(event.position, frame.columns, frame.rows);
        debug_line(format_args!(
            "nsh-terminal wheel at {column},{row} dx={dx} dy={dy}"
        ));
        self.send(Command::Wheel {
            column,
            row,
            dx: f64::from(dx),
            dy: f64::from(dy),
            shift: event.modifiers.shift,
            alt: event.modifiers.alt,
            control: event.modifiers.ctrl,
        });
    }

    fn setup(self: &Rc<Self>) {
        if self.setup.replace(true) {
            return;
        }
        {
            let grid = self.clone();
            set_interval(std::time::Duration::from_millis(16), move || {
                grid.pump();
                // Coming back from another workspace takes the keyboard again
                // (a deliberate blur inside this pane does not: the edge is
                // the activation, not the focus).
                let active = (grid.active)();
                if active != grid.was_active.replace(active) && active {
                    grid.focused_once.set(false);
                    grid.focus_attempts.set(0);
                }
                if !grid.focused_once.get()
                    && (grid.active)()
                    && !(grid.blocked)()
                    && let Some(api) = grid.api()
                {
                    let attempt = grid.focus_attempts.get();
                    if attempt < 20 {
                        debug_line(format_args!("nsh-terminal focus attempt {attempt}"));
                        api.focus();
                        grid.focus_attempts.set(attempt + 1);
                    } else {
                        grid.focused_once.set(true);
                    }
                }
            });
        }
        {
            let grid = self.clone();
            effect(move || {
                if let Some((serial, text)) = grid.clipboard.get()
                    && serial > grid.clipboard_serial.get()
                {
                    grid.clipboard_serial.set(serial);
                    drop(nsh_core::element::set_clipboard(text));
                }
            });
        }
        if let Some(focus) = self.focus.as_ref() {
            let grid = self.clone();
            (focus.register)(Rc::new(move || {
                if let Some(api) = grid.api() {
                    api.focus();
                }
            }));
        }
        // Enter with a modifier is the terminal's own key: agent input boxes
        // use Shift+Enter for a newline. The controller's encoder decides the
        // bytes from the program's modes (kitty CSI-u when negotiated, else
        // the legacy carriage return).
        for (binding, shift, alt) in [("shift+enter", true, false), ("alt+enter", false, true)] {
            let grid = self.clone();
            on_key_with(
                binding,
                nsh_core::element::KeyOptions {
                    when: nsh_core::keymap::When::Always,
                    repeat: true,
                    for_focus: true,
                    ..Default::default()
                },
                move |_| {
                    debug_line(format_args!("nsh-terminal binding {binding}"));
                    if (grid.blocked)() {
                        return;
                    }
                    grid.send(Command::Key {
                        key: "Enter".to_owned(),
                        shift,
                        alt,
                        control: false,
                        platform: false,
                        character: None,
                    });
                },
            );
        }
    }

    pub(super) fn view(self: &Rc<Self>) -> AnyElement {
        self.setup();
        provide_context(TerminalEmulatorFactory::new(|size, scrollback| {
            Box::new(super::emulator::AlacrittyEmulator::new(size, scrollback))
        }));
        let measured = self.clone();
        let metrics = computed(move || {
            let next = measured
                .font
                .as_ref()
                .map(|font| metrics(&font()))
                .unwrap_or_default();
            if measured.metrics.get() != next {
                measured.metrics.set(next);
            }
            next
        });
        let sized = self.clone();
        let size = computed(move || font_size(&sized.font()));
        let font = self.font.clone();
        let family = move || {
            font.as_ref()
                .and_then(|font| font().family)
                .unwrap_or_else(|| "monospace".to_owned())
        };
        let events = {
            let grid = self.clone();
            move |event: &TerminalEvent| match event {
                TerminalEvent::Data(data) => {
                    debug_line(format_args!("nsh-terminal data {:?}", data));
                    grid.send(Command::Text(data.to_string()));
                }
                TerminalEvent::Resize(columns, rows) => {
                    grid.resize_from(*columns, *rows);
                }
                TerminalEvent::TitleChange(_) | TerminalEvent::Bell => {}
            }
        };
        let line = move || px(metrics.get().line_height);
        let terminal = Terminal::element(TerminalProps {
            scrollback: Prop::new(5_000),
            font_family: Prop::new(Some(family().into())),
            font_size: Prop::new(px(size.get())),
            line_height: Prop::new(line()),
            accessibility_label: Prop::new(Some(SharedString::from("Terminal"))),
            // The component draws the cursor box with this class; without it
            // the block is transparent.
            cursor_class: Prop::new(Some(SharedString::from("bg-foreground/60"))),
            cursor_style: Prop::new(nsh_core::element::Style::default()),
        })
        .component_ref(&self.terminal)
        .on_event(events)
        .flex_1()
        .w_full()
        .min_h(px(0.0));
        // While the program tracks the mouse, a transparent layer reports
        // clicks, drags and the wheel; otherwise the component keeps local
        // selection and its own scrollback scrolling.
        let tracking = {
            let grid = self.clone();
            computed(move || grid.tracking().is_some())
        };
        let handler = self.clone();
        let overlay = dynamic(move || {
            if !tracking.get() {
                return view().into_element();
            }
            let press = {
                let grid = handler.clone();
                move |event: &PressEvent| grid.mouse_press(event)
            };
            let drag = {
                let grid = handler.clone();
                move |event: &MouseEvent| grid.mouse_move(event)
            };
            let up = {
                let grid = handler.clone();
                move |event: &MouseEvent| grid.mouse_up(event)
            };
            let wheel = {
                let grid = handler.clone();
                move |event: &WheelEvent| grid.mouse_wheel(event)
            };
            view()
                .absolute()
                .inset_0()
                .on_press_down(press)
                .on_mouse_move(drag)
                .on_mouse_up(up)
                .on_wheel(wheel)
                .into_element()
        });
        view()
            .relative()
            .flex_1()
            .w_full()
            .min_h(px(0.0))
            .child(terminal)
            .child(overlay)
            .into_element()
    }
}

/// Pointer-to-cell mapping for mouse reports: no scrollback offset, because a
/// program reads the mouse in screen coordinates.
fn cell_at_position(
    position: Point<Points>,
    metrics: Metrics,
    columns: u16,
    rows: u16,
) -> (u16, u16) {
    let column = if metrics.cell_width > 0.0 {
        (position.x.0 / metrics.cell_width).floor()
    } else {
        0.0
    };
    let row = if metrics.line_height > 0.0 {
        (position.y.0 / metrics.line_height).floor()
    } else {
        0.0
    };
    (
        column.clamp(0.0, f32::from(columns.saturating_sub(1))) as u16,
        row.clamp(0.0, f32::from(rows.saturating_sub(1))) as u16,
    )
}

fn debug_line_enabled() -> bool {
    std::env::var_os("OCTARIUM_TERMINAL_DEBUG").is_some()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pointer_maps_to_a_clamped_screen_cell() {
        let metrics = Metrics {
            cell_width: 10.0,
            line_height: 20.0,
        };
        let at = |x: f32, y: f32| cell_at_position(point(px(x), px(y)), metrics, 80, 24);
        assert_eq!(at(0.0, 0.0), (0, 0));
        assert_eq!(at(25.0, 45.0), (2, 2));
        // Past the edges the report stays inside the screen.
        assert_eq!(at(10_000.0, 10_000.0), (79, 23));
        assert_eq!(at(-5.0, -5.0), (0, 0));
        // A degenerate metrics report still yields a valid cell.
        let zero = Metrics {
            cell_width: 0.0,
            line_height: 0.0,
        };
        assert_eq!(
            cell_at_position(point(px(3.0), px(4.0)), zero, 80, 24),
            (0, 0)
        );
    }
}
