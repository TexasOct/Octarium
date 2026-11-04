//! Native terminal pointer routing. Mouse reports outrank alternate-scroll keys;
//! Shift deliberately keeps selection and scrollback in the terminal emulator.
use gpui_kit::{Modifiers, MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollEvent};

use super::*;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Cell {
    column: u16,
    row: u16,
}

#[derive(Default)]
pub(super) struct MouseState {
    pressed: Option<MouseButton>,
    last_motion: Option<(Cell, Option<MouseButton>)>,
    scroll_mode: Option<(TermMode, bool)>,
    remainder: [f32; 2],
}

impl<R: TerminalRuntime> TerminalPanel<R> {
    fn mouse_mode(&self) -> TermMode {
        self.runtime.as_ref().map_or(TermMode::empty(), |runtime| {
            runtime.with_term(|term| *term.mode())
        })
    }

    fn mouse_cell(&self, position: gpui_kit::Point<gpui_kit::Pixels>) -> Option<Cell> {
        (position.x >= self.bounds.left()
            && position.x < self.bounds.right()
            && position.y >= self.bounds.top()
            && position.y < self.bounds.bottom())
        .then(|| self.clamped_mouse_cell(position))
    }

    // Wire coordinates are viewport-relative, never adjusted by scrollback.
    fn clamped_mouse_cell(&self, position: gpui_kit::Point<gpui_kit::Pixels>) -> Cell {
        Cell {
            column: (((position.x - self.bounds.origin.x) / self.cell_width).floor() as i32)
                .clamp(0, i32::from(self.size.columns.saturating_sub(1)))
                as u16,
            row: (((position.y - self.bounds.origin.y) / self.cell_height).floor() as i32)
                .clamp(0, i32::from(self.size.rows.saturating_sub(1))) as u16,
        }
    }

    // Unlike typed text, pointer reports must not clear selection or jump the
    // emulator to its bottom. Native TUIs receive the same byte transport.
    fn write_mouse(&mut self, bytes: Vec<u8>, cx: &mut Context<Self>) {
        if let Some(runtime) = &self.runtime
            && let Err(error) = runtime.write(bytes)
        {
            self.error = Some(error);
            cx.notify();
        }
    }

    pub(super) fn mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(cell) = self.mouse_cell(event.position) else {
            return;
        };
        self.focus_panel(window, cx);
        let mode = self.mouse_mode();
        if mode.intersects(TermMode::MOUSE_MODE) && !event.modifiers.shift {
            if let Some(button) = button_code(event.button) {
                self.selecting = false;
                self.mouse.pressed = Some(event.button);
                self.mouse.last_motion = Some((cell, Some(event.button)));
                if let Some(bytes) = report(mode, cell, button, false, event.modifiers) {
                    self.write_mouse(bytes, cx);
                }
                cx.stop_propagation();
            }
        } else if event.button == MouseButton::Left {
            let point = self.term_point(event.position);
            if let Some(runtime) = &self.runtime {
                runtime.with_term(|term| {
                    let kind = match event.click_count {
                        2 => SelectionType::Semantic,
                        3.. => SelectionType::Lines,
                        _ => SelectionType::Simple,
                    };
                    term.selection = Some(Selection::new(kind, point, Side::Left));
                });
            }
            self.selecting = true;
            cx.stop_propagation();
            cx.notify();
        }
    }

    pub(super) fn mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.selecting && event.pressed_button == Some(MouseButton::Left) {
            let point = self.term_point(event.position);
            if let Some(runtime) = &self.runtime {
                runtime.with_term(|term| {
                    if let Some(selection) = &mut term.selection {
                        selection.update(point, Side::Right);
                    }
                });
            }
            cx.stop_propagation();
            cx.notify();
            return;
        }
        let Some(cell) = self.mouse_cell(event.position) else {
            return;
        };
        let mode = self.mouse_mode();
        let pressed = self
            .mouse
            .pressed
            .filter(|button| Some(*button) == event.pressed_button);
        if event.modifiers.shift
            || !(mode.contains(TermMode::MOUSE_MOTION)
                || mode.contains(TermMode::MOUSE_DRAG) && pressed.is_some())
            || self.mouse.last_motion == Some((cell, pressed))
        {
            return;
        }
        self.mouse.last_motion = Some((cell, pressed));
        let button = pressed.and_then(button_code).unwrap_or(3) + 32;
        if let Some(bytes) = report(mode, cell, button, false, event.modifiers) {
            self.write_mouse(bytes, cx);
        }
        cx.stop_propagation();
    }

    pub(super) fn mouse_up(
        &mut self,
        event: &MouseUpEvent,
        _: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if event.button == MouseButton::Left && self.selecting {
            self.selecting = false;
            cx.stop_propagation();
        }
        if self.mouse.pressed != Some(event.button) {
            return;
        }
        self.mouse.pressed = None;
        self.mouse.last_motion = None;
        let mode = self.mouse_mode();
        if mode.intersects(TermMode::MOUSE_MODE) {
            let cell = self.clamped_mouse_cell(event.position);
            if let Some(bytes) = button_code(event.button)
                .and_then(|button| report(mode, cell, button, true, event.modifiers))
            {
                self.write_mouse(bytes, cx);
            }
        }
        cx.stop_propagation();
    }

    pub(super) fn scroll(&mut self, event: &ScrollEvent, _: &mut Window, cx: &mut Context<Self>) {
        let Some(cell) = self.mouse_cell(event.position) else {
            self.mouse.remainder = [0.; 2];
            return;
        };
        let mode = self.mouse_mode();
        let route = (mode, event.modifiers.shift);
        if self.mouse.scroll_mode != Some(route)
            || event.touch_phase == gpui_kit::TouchPhase::Started
        {
            self.mouse.remainder = [0.; 2];
            self.mouse.scroll_mode = Some(route);
        }
        let delta = match event.delta {
            ScrollDelta::Lines(delta) => [delta.x, delta.y],
            ScrollDelta::Pixels(delta) => [delta.x / self.cell_width, delta.y / self.cell_height],
        };
        let mut steps = [0_i32; 2];
        for axis in 0..2 {
            let value = delta[axis];
            if !value.is_finite() {
                continue;
            }
            if value * self.mouse.remainder[axis] < 0. {
                self.mouse.remainder[axis] = 0.;
            }
            self.mouse.remainder[axis] += value;
            let whole = self.mouse.remainder[axis].trunc();
            self.mouse.remainder[axis] -= whole;
            steps[axis] = whole.clamp(-20., 20.) as i32;
        }
        // Consume fractional input too, but only work when it reaches a cell.
        // Native input changes the screen only after PTY output is parsed; its
        // dirty flag owns that redraw, not this event.
        cx.stop_propagation();
        if steps == [0, 0] {
            return;
        }
        if mode.intersects(TermMode::MOUSE_MODE) && !event.modifiers.shift {
            let mut batch = Vec::new();
            for (steps, positive, negative) in [(steps[1], 64, 65), (steps[0], 66, 67)] {
                let button = if steps > 0 { positive } else { negative };
                if let Some(bytes) = report(mode, cell, button, false, event.modifiers) {
                    for _ in 0..steps.unsigned_abs() {
                        batch.extend_from_slice(&bytes);
                    }
                }
            }
            if !batch.is_empty() {
                self.write_mouse(batch, cx);
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL)
            && !event.modifiers.shift
        {
            let key = match (mode.contains(TermMode::APP_CURSOR), steps[1] > 0) {
                (true, true) => b"\x1bOA",
                (true, false) => b"\x1bOB",
                (false, true) => b"\x1b[A",
                (false, false) => b"\x1b[B",
            };
            if steps[1] != 0 {
                self.write_mouse(key.repeat(steps[1].unsigned_abs() as usize), cx);
            }
        } else if steps[1] != 0
            && let Some(runtime) = &self.runtime
        {
            let changed = runtime.with_term(|term| {
                let previous = term.grid().display_offset();
                term.scroll_display(Scroll::Delta(steps[1]));
                previous != term.grid().display_offset()
            });
            if changed {
                cx.notify();
            }
        }
    }
}

fn button_code(button: MouseButton) -> Option<u8> {
    match button {
        MouseButton::Left => Some(0),
        MouseButton::Middle => Some(1),
        MouseButton::Right => Some(2),
        MouseButton::Navigate(_) => None,
    }
}

fn report(
    mode: TermMode,
    cell: Cell,
    button: u8,
    release: bool,
    modifiers: Modifiers,
) -> Option<Vec<u8>> {
    let modifiers = 4 * u8::from(modifiers.shift)
        + 8 * u8::from(modifiers.alt)
        + 16 * u8::from(modifiers.control);
    let column = u32::from(cell.column) + 1;
    let row = u32::from(cell.row) + 1;
    if mode.contains(TermMode::SGR_MOUSE) {
        let suffix = if release { 'm' } else { 'M' };
        return Some(format!("\x1b[<{};{column};{row}{suffix}", button + modifiers).into_bytes());
    }
    let button = if release { 3 } else { button } + modifiers;
    if mode.contains(TermMode::UTF8_MOUSE) {
        if column > 2015 || row > 2015 {
            return None;
        }
        let mut bytes = b"\x1b[M".to_vec();
        for value in [u32::from(button) + 32, column + 32, row + 32] {
            let mut buffer = [0; 4];
            bytes.extend_from_slice(char::from_u32(value)?.encode_utf8(&mut buffer).as_bytes());
        }
        Some(bytes)
    } else if column <= 223 && row <= 223 {
        Some(vec![
            27,
            b'[',
            b'M',
            button + 32,
            column as u8 + 32,
            row as u8 + 32,
        ])
    } else {
        None
    }
}

#[cfg(test)]
mod tests;
