//! Exact original-side line identities, aligned from Git's bounded unified
//! hunks. Placeholder cells never become source text or fake line numbers.
use std::ops::Range;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Kind {
    Context,
    Removed,
    Added,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Cell {
    pub line: usize,
    pub range: Range<usize>,
    pub kind: Kind,
}
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Row {
    pub before: Option<Cell>,
    pub after: Option<Cell>,
}
#[derive(Clone)]
pub(super) struct Aligned {
    pub before: gpui_kit::SharedString,
    pub after: gpui_kit::SharedString,
    pub rows: std::sync::Arc<Vec<Row>>,
    pub font: gpui_kit::SharedString,
    pub width_rem: f32,
}
impl Aligned {
    pub fn measure(
        &mut self,
        system: std::sync::Arc<gpui_kit::TextSystem>,
        font: gpui_kit::SharedString,
        rem: gpui_kit::Pixels,
    ) {
        let system = gpui_kit::WindowTextSystem::new(system);
        let mut width = gpui_kit::px(0.);
        for source in [&self.before, &self.after] {
            for line in source.lines() {
                let text: gpui_kit::SharedString =
                    line.trim_end_matches('\r').replace('\t', "    ").into();
                let runs = [gpui_kit::TextRun {
                    len: text.len(),
                    font: gpui_kit::font(font.clone()),
                    ..Default::default()
                }];
                width = width.max(
                    system
                        .layout_line(
                            &text,
                            octarium_ui_theme::typography::FILE_TREE_LABEL
                                .size
                                .to_pixels(rem),
                            &runs,
                            None,
                        )
                        .width,
                );
            }
        }
        self.font = font;
        self.width_rem = width / rem;
    }
}
fn lines(source: &str) -> Vec<Range<usize>> {
    let mut offset = 0;
    source
        .split_inclusive('\n')
        .map(|line| {
            let start = offset;
            offset += line.len();
            start..offset
        })
        .collect()
}
fn cell(index: usize, ranges: &[Range<usize>], kind: Kind) -> Result<Cell, String> {
    Ok(Cell {
        line: index + 1,
        range: ranges
            .get(index)
            .ok_or("diff hunk exceeds source lines")?
            .clone(),
        kind,
    })
}
fn start(value: &str) -> Result<usize, String> {
    let value = value.get(1..).ok_or("invalid hunk range")?;
    let (number, count) = value.split_once(',').unwrap_or((value, "1"));
    let number = number
        .parse::<usize>()
        .map_err(|_| "invalid hunk line number")?;
    Ok(if count == "0" {
        number
    } else {
        number.saturating_sub(1)
    })
}
pub(super) fn align(before: String, after: String, patch: &str) -> Result<Aligned, String> {
    let old = lines(&before);
    let new = lines(&after);
    let mut rows = Vec::new();
    let (mut a, mut b) = (0usize, 0usize);
    if old.len().max(new.len()) > 100_000 {
        return Err("Diff preview exceeds 100,000 aligned rows".into());
    }
    // Git represents a type change as deletion and creation patch sections.
    // Pair their actual sides as a whole replacement, not two fake documents.
    if patch
        .lines()
        .filter(|line| line.starts_with("diff --git "))
        .count()
        > 1
    {
        for ix in 0..old.len().max(new.len()) {
            rows.push(Row {
                before: if ix < old.len() {
                    Some(cell(ix, &old, Kind::Removed)?)
                } else {
                    None
                },
                after: if ix < new.len() {
                    Some(cell(ix, &new, Kind::Added)?)
                } else {
                    None
                },
            });
        }
        return Ok(Aligned {
            before: before.into(),
            after: after.into(),
            rows: std::sync::Arc::new(rows),
            font: Default::default(),
            width_rem: 0.,
        });
    }
    let mut changes = Vec::<u8>::new();
    let mut active = false;
    fn flush(
        changes: &mut Vec<u8>,
        rows: &mut Vec<Row>,
        a: &mut usize,
        b: &mut usize,
        old: &[Range<usize>],
        new: &[Range<usize>],
    ) -> Result<(), String> {
        let removed = changes.iter().filter(|kind| **kind == b'-').count();
        let added = changes.len() - removed;
        for ix in 0..removed.max(added) {
            rows.push(Row {
                before: if ix < removed {
                    Some(cell(*a + ix, old, Kind::Removed)?)
                } else {
                    None
                },
                after: if ix < added {
                    Some(cell(*b + ix, new, Kind::Added)?)
                } else {
                    None
                },
            });
        }
        *a += removed;
        *b += added;
        changes.clear();
        Ok(())
    }
    for line in patch.lines() {
        if line.starts_with("@@ ") {
            flush(&mut changes, &mut rows, &mut a, &mut b, &old, &new)?;
            let header = line.split_whitespace().collect::<Vec<_>>();
            if header.len() < 4 {
                return Err("invalid unified hunk header".into());
            }
            let next_a = start(header[1])?;
            let next_b = start(header[2])?;
            if next_a < a || next_b < b {
                return Err("overlapping unified hunks".into());
            }
            while a < next_a || b < next_b {
                if a >= next_a || b >= next_b {
                    return Err("unaligned omitted context".into());
                }
                rows.push(Row {
                    before: Some(cell(a, &old, Kind::Context)?),
                    after: Some(cell(b, &new, Kind::Context)?),
                });
                a += 1;
                b += 1;
            }
            active = true;
            continue;
        }
        if !active {
            continue;
        }
        match line.as_bytes().first() {
            Some(b'-' | b'+') => changes.push(line.as_bytes()[0]),
            Some(b' ') => {
                flush(&mut changes, &mut rows, &mut a, &mut b, &old, &new)?;
                rows.push(Row {
                    before: Some(cell(a, &old, Kind::Context)?),
                    after: Some(cell(b, &new, Kind::Context)?),
                });
                a += 1;
                b += 1;
            }
            Some(b'\\') => {}
            _ => return Err("unsupported unified patch record".into()),
        }
    }
    flush(&mut changes, &mut rows, &mut a, &mut b, &old, &new)?;
    while a < old.len() || b < new.len() {
        if a >= old.len() || b >= new.len() {
            return Err("patch does not describe all source lines".into());
        }
        rows.push(Row {
            before: Some(cell(a, &old, Kind::Context)?),
            after: Some(cell(b, &new, Kind::Context)?),
        });
        a += 1;
        b += 1;
    }
    if rows.len() > 100_000 {
        return Err("Diff preview exceeds 100,000 aligned rows".into());
    }
    Ok(Aligned {
        before: before.into(),
        after: after.into(),
        rows: std::sync::Arc::new(rows),
        font: Default::default(),
        width_rem: 0.,
    })
}
