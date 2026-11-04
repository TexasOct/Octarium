use std::collections::{HashMap, VecDeque};

use alacritty_terminal::{
    grid::Indexed,
    selection::SelectionRange,
    term::{
        RenderableCursor,
        cell::{Cell, Flags},
        color::Colors,
    },
    vte::ansi::{Color, CursorShape, NamedColor, Rgb},
};
use gpui_kit::{
    Bounds, ElementInputHandler, Font, FontStyle, FontWeight, Hsla, Pixels, ShapedLine, TextAlign,
    TextRun, canvas, fill, point, rgb, size,
};

use super::*;

mod glyph;

// Per-panel, content-addressed cache: position is deliberately absent so a
// glyph can move during scrolling. Every shaping/decoration input is in the
// key. Both entry count and individual retained text are bounded.
const GLYPH_CACHE_CAPACITY: usize = 2048;
const MAX_CACHED_TEXT_BYTES: usize = 1024;

#[derive(Clone, PartialEq, Eq, Hash)]
struct GlyphKey {
    text: SharedString,
    font: Font,
    font_size: u32,
    color: Hsla,
}

#[derive(Default)]
pub(super) struct PaintState {
    glyphs: HashMap<GlyphKey, ShapedLine>,
    order: VecDeque<GlyphKey>,
    #[cfg(test)]
    pub(super) shapes: usize,
}

impl PaintState {
    fn shape(&mut self, key: GlyphKey, window: &Window) -> ShapedLine {
        if let Some(line) = self.glyphs.get(&key) {
            return line.clone();
        }
        #[cfg(test)]
        {
            self.shapes += 1;
        }
        let line = window.text_system().shape_line(
            key.text.clone(),
            px(f32::from_bits(key.font_size)),
            &[TextRun {
                len: key.text.len(),
                font: key.font.clone(),
                color: key.color,
                underline: None,
                strikethrough: None,
                background_color: None,
            }],
            None,
        );
        if key.text.len() <= MAX_CACHED_TEXT_BYTES {
            if self.glyphs.len() == GLYPH_CACHE_CAPACITY
                && let Some(oldest) = self.order.pop_front()
            {
                self.glyphs.remove(&oldest);
            }
            self.order.push_back(key.clone());
            self.glyphs.insert(key, line.clone());
        }
        line
    }
}

// Only copying the visible grid holds the PTY parser's mutex. Font resolution,
// shaping, selection colors and painting must never happen inside that lock.
struct Snapshot {
    cells: Vec<Indexed<Cell>>,
    cursor: RenderableCursor,
    selection: Option<SelectionRange>,
    display_offset: usize,
    colors: Colors,
}

struct Glyph {
    origin: gpui_kit::Point<Pixels>,
    line: ShapedLine,
    // Grid cells already have independent positioning and decorations. IME
    // composition retains the full line-paint path.
    color: Option<Hsla>,
}

impl Glyph {
    fn paint(&self, line_height: Pixels, window: &mut Window, cx: &mut App) {
        let Some(color) = self.color else {
            let _ = self
                .line
                .paint(self.origin, line_height, TextAlign::Left, None, window, cx);
            return;
        };
        glyph::paint_cell(&self.line, self.origin, line_height, color, window);
    }
}
struct Frame {
    backgrounds: Vec<(Bounds<Pixels>, Hsla)>,
    glyphs: Vec<Glyph>,
    cursor: Option<(Bounds<Pixels>, Hsla)>,
    line_height: Pixels,
}

pub(super) fn viewport<R: TerminalRuntime>(cx: &mut Context<TerminalPanel<R>>) -> impl IntoElement {
    let view = cx.entity();
    let paint_view = view.clone();
    canvas(
        move |bounds, window, cx| {
            view.update(cx, |panel, cx| {
                let tokens = theme::MaterialTokens::current(cx);
                let style = window.text_style();
                let font = style.font();
                let font_size = px(13.);
                let font_id = window.text_system().resolve_font(&font);
                panel.cell_width = window
                    .text_system()
                    .advance(font_id, font_size, 'M')
                    .map(|advance| advance.width)
                    .unwrap_or(px(8.));
                panel.cell_height = px(18.);
                panel.bounds = bounds;
                let terminal_size = TerminalSize {
                    rows: (bounds.size.height / panel.cell_height)
                        .floor()
                        .clamp(2., 1000.) as u16,
                    columns: (bounds.size.width / panel.cell_width)
                        .floor()
                        .clamp(2., 1000.) as u16,
                    cell_width: panel.cell_width.as_f32().round() as u16,
                    cell_height: panel.cell_height.as_f32().round() as u16,
                };
                if terminal_size != panel.size
                    && let Some(runtime) = &panel.runtime
                {
                    match runtime.resize(terminal_size) {
                        Ok(()) => panel.size = terminal_size,
                        Err(error) => panel.error = Some(error),
                    }
                }
                let mut frame = Frame {
                    backgrounds: Vec::new(),
                    glyphs: Vec::new(),
                    cursor: None,
                    line_height: panel.cell_height,
                };
                let Some(runtime) = &panel.runtime else {
                    return frame;
                };
                let foreground = hsla_rgb(tokens.on_surface);
                let background = hsla_rgb(tokens.surface);
                runtime.set_default_colors(foreground, background);
                let content = runtime.with_term(|term| {
                    let content = term.renderable_content();
                    Snapshot {
                        cursor: content.cursor,
                        selection: content.selection,
                        display_offset: content.display_offset,
                        colors: *content.colors,
                        cells: content
                            .display_iter
                            .map(|indexed| Indexed {
                                point: indexed.point,
                                cell: indexed.cell.clone(),
                            })
                            .collect(),
                    }
                });
                {
                    let cursor = &content.cursor;
                    let row = cursor.point.line.0 + content.display_offset as i32;
                    let cursor_origin = bounds.origin
                        + point(
                            panel.cell_width * cursor.point.column.0 as f32,
                            panel.cell_height * row as f32,
                        );
                    panel.cursor_bounds =
                        Bounds::new(cursor_origin, size(panel.cell_width, panel.cell_height));
                    if cursor.shape != CursorShape::Hidden
                        && row >= 0
                        && row < panel.size.rows as i32
                    {
                        let focused = panel.focus.is_focused(window);
                        let cursor_bounds = match cursor.shape {
                            CursorShape::Underline => Bounds::new(
                                cursor_origin + point(px(0.), panel.cell_height - px(2.)),
                                size(panel.cell_width, px(2.)),
                            ),
                            CursorShape::Beam => {
                                Bounds::new(cursor_origin, size(px(2.), panel.cell_height))
                            }
                            _ => panel.cursor_bounds,
                        };
                        frame.cursor = Some((
                            cursor_bounds,
                            tokens.primary.alpha(if focused { 0.45 } else { 0.2 }),
                        ));
                    }
                    for indexed in content.cells {
                        let row = indexed.point.line.0 + content.display_offset as i32;
                        if row < 0
                            || row >= panel.size.rows as i32
                            || indexed.point.column.0 >= panel.size.columns as usize
                        {
                            continue;
                        }
                        let cell = indexed.cell;
                        if cell
                            .flags
                            .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                        {
                            continue;
                        }
                        let origin = bounds.origin
                            + point(
                                panel.cell_width * indexed.point.column.0 as f32,
                                panel.cell_height * row as f32,
                            );
                        let cell_bounds = Bounds::new(
                            origin,
                            size(
                                panel.cell_width
                                    * if cell.flags.contains(Flags::WIDE_CHAR) {
                                        2.
                                    } else {
                                        1.
                                    },
                                panel.cell_height,
                            ),
                        );
                        let resolve = |color| match color {
                            Color::Named(
                                NamedColor::Foreground
                                | NamedColor::BrightForeground
                                | NamedColor::DimForeground,
                            ) => content.colors[NamedColor::Foreground as usize]
                                .map(rgb_color)
                                .unwrap_or(tokens.on_surface),
                            Color::Named(NamedColor::Background) => content.colors
                                [NamedColor::Background as usize]
                                .map(rgb_color)
                                .unwrap_or(tokens.surface),
                            Color::Spec(color) => rgb_color(color),
                            Color::Named(named) => content.colors[named as usize]
                                .map(rgb_color)
                                .unwrap_or_else(|| {
                                    rgb_color(R::default_color(
                                        named as usize,
                                        [foreground, background],
                                    ))
                                }),
                            Color::Indexed(index) => content.colors[index as usize]
                                .map(rgb_color)
                                .unwrap_or_else(|| {
                                    rgb_color(R::default_color(
                                        index as usize,
                                        [foreground, background],
                                    ))
                                }),
                        };
                        let mut foreground = resolve(cell.fg);
                        let mut background = resolve(cell.bg);
                        if cell.flags.contains(Flags::INVERSE) {
                            std::mem::swap(&mut foreground, &mut background);
                        }
                        if cell.flags.contains(Flags::DIM) {
                            foreground = foreground.alpha(0.6);
                        }
                        if content
                            .selection
                            .as_ref()
                            .is_some_and(|selection| selection.contains(indexed.point))
                        {
                            background = tokens.primary_container;
                            foreground = tokens.on_primary_container;
                        }
                        if background != tokens.surface {
                            frame.backgrounds.push((cell_bounds, background));
                        }
                        if cell.flags.contains(Flags::HIDDEN)
                            || cell.c == ' ' && cell.zerowidth().is_none()
                        {
                            continue;
                        }
                        if cell.flags.intersects(Flags::ALL_UNDERLINES) {
                            frame.backgrounds.push((
                                Bounds::new(
                                    origin + point(px(0.), panel.cell_height - px(2.)),
                                    size(cell_bounds.size.width, px(1.)),
                                ),
                                foreground,
                            ));
                        }
                        if cell.flags.contains(Flags::STRIKEOUT) {
                            frame.backgrounds.push((
                                Bounds::new(
                                    origin + point(px(0.), panel.cell_height * 0.55),
                                    size(cell_bounds.size.width, px(1.)),
                                ),
                                foreground,
                            ));
                        }
                        let mut text = cell.c.to_string();
                        if let Some(zero_width) = cell.zerowidth() {
                            text.extend(zero_width);
                        }
                        let mut cell_font = font.clone();
                        if cell.flags.contains(Flags::BOLD) {
                            cell_font.weight = FontWeight::BOLD;
                        }
                        if cell.flags.contains(Flags::ITALIC) {
                            cell_font.style = FontStyle::Italic;
                        }
                        frame.glyphs.push(Glyph {
                            origin,
                            color: Some(foreground),
                            line: panel.paint.shape(
                                GlyphKey {
                                    text: text.into(),
                                    font: cell_font,
                                    font_size: font_size.as_f32().to_bits(),
                                    color: foreground,
                                },
                                window,
                            ),
                        });
                    }
                }
                if !panel.composing.is_empty() {
                    let run = TextRun {
                        len: panel.composing.len(),
                        font,
                        color: tokens.on_surface,
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    let line = window.text_system().shape_line(
                        panel.composing.clone().into(),
                        font_size,
                        &[run],
                        None,
                    );
                    frame.backgrounds.push((
                        Bounds::new(
                            panel.cursor_bounds.origin + point(px(0.), panel.cell_height - px(2.)),
                            size(line.width(), px(1.)),
                        ),
                        tokens.on_surface,
                    ));
                    frame.glyphs.push(Glyph {
                        origin: panel.cursor_bounds.origin,
                        line,
                        color: None,
                    });
                }
                frame
            })
        },
        move |bounds, frame, window, cx| {
            let panel = paint_view.read(cx);
            window.handle_input(
                &panel.focus,
                ElementInputHandler::new(bounds, paint_view.clone()),
                cx,
            );
            for (bounds, color) in frame.backgrounds {
                window.paint_quad(fill(bounds, color));
            }
            if let Some((bounds, color)) = frame.cursor {
                window.paint_quad(fill(bounds, color));
            }
            for glyph in frame.glyphs {
                glyph.paint(frame.line_height, window, cx);
            }
        },
    )
    .size_full()
}

fn rgb_color(color: Rgb) -> Hsla {
    rgb((color.r as u32) << 16 | (color.g as u32) << 8 | color.b as u32).into()
}
#[cfg(test)]
mod tests;

fn hsla_rgb(color: Hsla) -> Rgb {
    let color: gpui_kit::Rgba = color.into();
    Rgb {
        r: (color.r * 255.).round() as u8,
        g: (color.g * 255.).round() as u8,
        b: (color.b * 255.).round() as u8,
    }
}
