//! Native terminal pointer routing. Mouse reports outrank alternate-scroll keys;
//! Shift deliberately keeps selection and scrollback in the terminal emulator.
use gpui_kit::{MouseDownEvent, MouseMoveEvent, MouseUpEvent, ScrollDelta, ScrollEvent};

use super::{input::modifiers, *};
use crate::input_protocol::{self, Button, Cell, Key, MouseReport};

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
        Cell::new(
            (((position.x - self.bounds.origin.x) / self.cell_width).floor() as i32)
                .clamp(0, i32::from(self.size.columns.saturating_sub(1))) as u16,
            (((position.y - self.bounds.origin.y) / self.cell_height).floor() as i32)
                .clamp(0, i32::from(self.size.rows.saturating_sub(1))) as u16,
        )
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
            if let Some(button) = button(event.button) {
                self.selecting = false;
                self.mouse.pressed = Some(event.button);
                self.mouse.last_motion = Some((cell, Some(event.button)));
                if let Some(bytes) = input_protocol::encode_mouse(
                    mode,
                    cell,
                    MouseReport::Press(button),
                    modifiers(event.modifiers),
                ) {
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
        let report = MouseReport::Motion(pressed.and_then(button));
        if let Some(bytes) =
            input_protocol::encode_mouse(mode, cell, report, modifiers(event.modifiers))
        {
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
            if let Some(bytes) = button(event.button).and_then(|button| {
                input_protocol::encode_mouse(
                    mode,
                    cell,
                    MouseReport::Release(button),
                    modifiers(event.modifiers),
                )
            }) {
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
            let batch =
                input_protocol::encode_mouse_wheel(mode, cell, steps, modifiers(event.modifiers));
            if !batch.is_empty() {
                self.write_mouse(batch, cx);
            }
        } else if mode.contains(TermMode::ALT_SCREEN | TermMode::ALTERNATE_SCROLL)
            && !event.modifiers.shift
        {
            if steps[1] != 0 {
                let key = if steps[1] > 0 { Key::Up } else { Key::Down };
                if let Some(bytes) = input_protocol::encode_key(mode, key, Default::default(), None)
                {
                    self.write_mouse(bytes.repeat(steps[1].unsigned_abs() as usize), cx);
                }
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

fn button(button: MouseButton) -> Option<Button> {
    match button {
        MouseButton::Left => Some(Button::Left),
        MouseButton::Middle => Some(Button::Middle),
        MouseButton::Right => Some(Button::Right),
        MouseButton::Navigate(_) => None,
    }
}
