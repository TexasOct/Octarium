//! Document-scoped heading destinations; offsets also identify virtualized chunks.
use std::sync::{Arc, Mutex};

use super::*;

#[derive(Clone)]
pub(super) struct Anchors {
    pub pending: Arc<Mutex<Option<usize>>>,
    pub scroll: gpui_kit::WeakEntity<gpui_kit::ScrollHandle>,
    pub offset: usize,
}

pub(super) fn decode_fragment(fragment: &str) -> Option<String> {
    let mut bytes = fragment.bytes();
    let mut decoded = Vec::with_capacity(fragment.len());
    while let Some(byte) = bytes.next() {
        decoded.push(if byte == b'%' {
            let high = (bytes.next()? as char).to_digit(16)?;
            let low = (bytes.next()? as char).to_digit(16)?;
            (high * 16 + low) as u8
        } else {
            byte
        });
    }
    let decoded = String::from_utf8(decoded).ok()?;
    (!decoded.chars().any(char::is_control)).then_some(decoded)
}

pub(super) fn destinations(source: &str) -> std::collections::HashMap<String, usize> {
    fn collect(node: &Node, out: &mut std::collections::HashMap<String, usize>) {
        if let Node::Heading(_) = node {
            let slug = inline_label(node)
                .to_lowercase()
                .chars()
                .filter_map(|c| {
                    if c.is_whitespace() {
                        Some('-')
                    } else if c.is_alphanumeric() || c == '-' || c == '_' {
                        Some(c)
                    } else {
                        None
                    }
                })
                .collect::<String>();
            let mut key = slug.clone();
            let mut suffix = 0;
            while out.contains_key(&key) {
                suffix += 1;
                key = format!("{slug}-{suffix}");
            }
            if let Some(position) = node.position() {
                out.insert(key, position.start.offset);
            }
        }
        // These containers preserve heading offsets in the maintained list renderer.
        if matches!(node, Node::Root(_) | Node::List(_) | Node::ListItem(_))
            && let Some(children) = node.children()
        {
            for child in children {
                collect(child, out);
            }
        }
    }
    let mut out = std::collections::HashMap::new();
    if let Ok(root) = ::markdown::to_mdast(source, &::markdown::ParseOptions::gfm()) {
        collect(&root, &mut out);
    }
    out
}

impl Anchors {
    pub fn prepaint(&self, index: usize, bounds: Bounds<gpui_kit::Pixels>, cx: &mut App) {
        let Some(scroll) = self.scroll.upgrade() else {
            return;
        };
        let mut pending = self.pending.lock().unwrap();
        if *pending == Some(self.offset + index) {
            let mut offset = scroll.read(cx).offset();
            offset.y += scroll.read(cx).bounds().origin.y - bounds.origin.y;
            scroll.read(cx).set_offset(offset);
            *pending = None;
            cx.refresh_windows();
        }
    }
}

#[cfg(test)]
mod tests;
