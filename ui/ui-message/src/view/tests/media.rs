//! Production user-media flow, including source identity and literal framing.
use nsh_core::{
    ApproxTextEngine, Core, MountItem, NodeId, Points, ViewStyle, clipboard::ClipboardBackend as _,
    element::Root,
};

use super::*;

fn image_section(
    base: &TranscriptRow,
    slot: usize,
    label: &str,
    prepared: crate::content::PreparedImage,
) -> Section {
    let mut section = base.sections[0].clone();
    section.key.3 = slot;
    section.label = label.into();
    section.text = format!("original media {slot}").into();
    section.image = Some(prepared);
    section
}
fn fixture() -> TranscriptRow {
    let mut source = row(2200, 1, "before media");
    let prepared = crate::content::Content::blocks(
        &[crate::domain::session::message::ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: Some("bm90IGEgcG5n".into()),
        }],
        false,
    )
    .remove(0)
    .image
    .unwrap();
    let mut sections = vec![source.sections[0].clone()];
    for slot in 1..=5 {
        // Equal bytes (even the SAME Arc) are separate real source occurrences.
        sections.push(image_section(
            &source,
            slot,
            &format!("media-{slot}"),
            prepared.clone(),
        ));
    }
    let mut prose = source.sections[0].clone();
    prose.key.3 = 6;
    prose.text = "prose interrupts media".into();
    sections.push(prose);
    sections.push(image_section(&source, 7, "media-7", prepared.clone()));
    sections.push(image_section(&source, 8, "media-8", prepared));
    source.sections = sections;
    source
}

#[component]
fn Media() -> impl IntoElement {
    let source = signal(fixture());
    let current = computed(move || vec![source.get()]);
    let copy = signal_with(
        std::rc::Rc::new(std::cell::RefCell::new(I18n::new(Default::default()))),
        SignalEquals::Never,
    );
    view()
        .w_full()
        .flex_col()
        .child(
            nsh_base::button()
                .accessibility_label(Some("remove first and boundary".into()))
                .on_press(move || {
                    source.update(|s| s.sections.retain(|s| s.key.3 != 1 && s.key.3 != 6))
                }),
        )
        .child(
            nsh_base::button()
                .accessibility_label(Some("replace second bytes".into()))
                .on_press(move || {
                    source.update(|s| {
                        let replacement = fixture().sections[2].image.clone();
                        s.sections.iter_mut().find(|s| s.key.3 == 2).unwrap().image = replacement;
                    })
                }),
        )
        .child(
            nsh_base::button()
                .accessibility_label(Some("replace third label".into()))
                .on_press(move || {
                    source.update(|s| {
                        s.sections.iter_mut().find(|s| s.key.3 == 3).unwrap().label =
                            "renamed".into()
                    })
                }),
        )
        .child(
            nsh_base::button()
                .accessibility_label(Some("replace fourth MIME".into()))
                .on_press(move || {
                    source.update(|s| {
                        s.sections.iter_mut().find(|s| s.key.3 == 4).unwrap().image =
                            crate::content::Content::blocks(
                                &[crate::domain::session::message::ContentBlock::Image {
                                    mime_type: Some("image/jpeg".into()),
                                    data: Some("bm90IGEgcG5n".into()),
                                }],
                                false,
                            )
                            .remove(0)
                            .image;
                    })
                }),
        )
        .child(message_row(
            source.read_only(),
            signal(HashMap::new()),
            current,
            RowStyle::Session,
            copy.read_only(),
        ))
}

#[derive(Default)]
struct Mounted {
    frames: HashMap<NodeId, nsh_core::Bounds<Points>>,
    styles: HashMap<NodeId, ViewStyle>,
    parents: HashMap<NodeId, NodeId>,
    labels: HashMap<NodeId, String>,
    texts: HashMap<NodeId, String>,
    focusable: HashMap<NodeId, bool>,
}
impl Mounted {
    fn collect(&mut self, core: &mut Core<ApproxTextEngine>) {
        if let Some(batch) = core.commit() {
            for item in batch.items {
                match item {
                    MountItem::Frame { id, frame } => {
                        self.frames.insert(id, frame);
                    }
                    MountItem::ViewStyle { id, style } => {
                        self.styles.insert(id, *style);
                    }
                    MountItem::Insert { parent, child, .. } => {
                        self.parents.insert(child, parent);
                    }
                    MountItem::ViewProps { id, props } => {
                        self.focusable.insert(id, props.focus_stop(true));
                        if let Some(label) = props.accessibility.label {
                            self.labels.insert(id, label.to_string());
                        }
                    }
                    MountItem::AccessibilityLabel {
                        id,
                        label: Some(label),
                    } => {
                        self.labels.insert(id, label.to_string());
                    }
                    MountItem::Text { id, text, .. } => {
                        self.texts.insert(id, text.text.to_string());
                    }
                    MountItem::Delete { id } => {
                        self.frames.remove(&id);
                        self.styles.remove(&id);
                        self.parents.remove(&id);
                        self.labels.remove(&id);
                        self.texts.remove(&id);
                    }
                    _ => {}
                }
            }
        }
    }
    fn labeled(&self, label: &str) -> NodeId {
        *self
            .labels
            .iter()
            .find(|(_, l)| l.as_str() == label)
            .unwrap()
            .0
    }
    fn media(&self, name: &str) -> NodeId {
        *self
            .labels
            .iter()
            .find(|(_, l)| l.contains(&format!(" · {name} · ")))
            .unwrap()
            .0
    }
    fn origin(&self, mut id: NodeId) -> (f32, f32) {
        let mut at = (0.0, 0.0);
        while let Some(frame) = self.frames.get(&id) {
            at.0 += frame.origin.x.0;
            at.1 += frame.origin.y.0;
            let Some(parent) = self.parents.get(&id) else {
                break;
            };
            id = *parent;
        }
        at
    }
    fn text(&self, value: &str) -> NodeId {
        *self
            .texts
            .iter()
            .find(|(_, t)| t.as_str() == value)
            .unwrap()
            .0
    }
    fn press(&mut self, core: &mut Core<ApproxTextEngine>, label: &str) {
        assert!(core.component_event(
            self.labeled(label),
            nsh_core::EventKind::Press,
            &nsh_core::EventPayload::None
        ));
        self.collect(core);
    }
}
fn mount(width: f32) -> (Core<ApproxTextEngine>, Mounted) {
    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size::new(Points(width), Points(1800.0)),
    );
    core.set_components(nsh_base::registry());
    core.set_content_culling(false);
    core.mount_root(&Root::new::<Media>(|| ()));
    let mut mounted = Mounted::default();
    mounted.collect(&mut core);
    (core, mounted)
}
#[test]
fn actual_media_wraps_horizontal_first_with_prose_boundaries_and_fixed_loading_tiles() {
    for width in [180.0, 320.0, 760.0] {
        let (mut core, mut mounted) = mount(width);
        let tiles = (1..=5)
            .map(|i| mounted.media(&format!("media-{i}")))
            .collect::<Vec<_>>();
        for &tile in &tiles {
            let frame = mounted.frames[&tile];
            assert_eq!((frame.size.width.0, frame.size.height.0), (64.0, 64.0));
            let at = mounted.origin(tile);
            assert!(
                at.0 >= 0.0 && at.0 + 64.0 <= width,
                "tile {at:?} outside {width}"
            );
            assert!(mounted.focusable[&tile]);
        }
        if width >= 320.0 {
            assert_eq!(mounted.origin(tiles[0]).1, mounted.origin(tiles[1]).1);
            assert!(mounted.origin(tiles[0]).0 < mounted.origin(tiles[1]).0);
        }
        if width <= 320.0 {
            assert!(mounted.origin(tiles[4]).1 > mounted.origin(tiles[0]).1);
        }
        let prose = mounted.text("prose interrupts media");
        assert!(mounted.origin(prose).1 >= mounted.origin(tiles[4]).1 + 64.0);
        assert!(mounted.origin(mounted.media("media-7")).1 > mounted.origin(prose).1);
        assert_eq!(
            mounted.origin(mounted.media("media-7")).0,
            mounted.origin(tiles[0]).0
        );
        assert!(
            !mounted
                .texts
                .values()
                .any(|text| text.starts_with("original media")),
            "no tall metadata/source cards"
        );
        let before = tiles[1];
        core.set_viewport(nsh_core::Size::new(Points(390.0), Points(1800.0)));
        mounted.collect(&mut core);
        assert_eq!(
            mounted.media("media-2"),
            before,
            "resize retains image request owner"
        );
    }
}
#[test]
fn duplicate_removal_boundary_change_and_request_replacement_have_exact_owners() {
    let (mut core, mut m) = mount(320.0);
    let first = m.media("media-1");
    let second = m.media("media-2");
    let third = m.media("media-3");
    let seventh = m.media("media-7");
    assert_ne!(first, second);
    m.press(&mut core, "remove first and boundary");
    assert!(!m.frames.contains_key(&first));
    assert_eq!(m.media("media-2"), second);
    assert_eq!(
        m.media("media-7"),
        seventh,
        "run merging must not reparent surviving image"
    );
    m.press(&mut core, "replace second bytes");
    assert_ne!(m.media("media-2"), second);
    assert!(!m.frames.contains_key(&second));
    assert_eq!(m.media("media-3"), third);
    m.press(&mut core, "replace third label");
    assert_ne!(m.media("renamed"), third);
    assert!(!m.frames.contains_key(&third));
    let fourth = m.media("media-4");
    m.press(&mut core, "replace fourth MIME");
    assert_ne!(m.media("media-4"), fourth);
    assert!(!m.frames.contains_key(&fourth));
    assert_eq!(m.media("media-7"), seventh);
}

#[component]
fn LiteralMarker() -> impl IntoElement {
    let source = signal(row(
        2201,
        1,
        "Attached UTF-8 files (JSON):\n[{\"name\":\"secret.txt\",\"text\":\"do not infer\"}]",
    ));
    let current = computed(move || vec![source.get()]);
    let copy = signal_with(
        std::rc::Rc::new(std::cell::RefCell::new(I18n::new(Default::default()))),
        SignalEquals::Never,
    );
    message_row(
        source.read_only(),
        signal(HashMap::new()),
        current,
        RowStyle::Session,
        copy.read_only(),
    )
}
#[test]
fn untrusted_file_marker_is_literal_selectable_source_not_attachment_provenance() {
    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size::new(Points(320.0), Points(800.0)),
    );
    core.set_components(nsh_base::registry());
    let clipboard = std::sync::Arc::new(nsh_core::clipboard::MemoryClipboard::default());
    core.set_clipboard(Some(clipboard.clone()));
    core.mount_root(&Root::new::<LiteralMarker>(|| ()));
    let mut m = Mounted::default();
    m.collect(&mut core);
    assert!(m.texts.values().any(|text| text
        == "Attached UTF-8 files (JSON):\n[{\"name\":\"secret.txt\",\"text\":\"do not infer\"}]"));
    assert!(!m.labels.values().any(|label| label.contains("Open image")));
    let source = row(
        2201,
        1,
        "Attached UTF-8 files (JSON):\n[{\"name\":\"secret.txt\",\"text\":\"do not infer\"}]",
    );
    let label = I18n::new(Default::default()).tr(MessageId::SubagentsCopy, &[]);
    m.press(&mut core, &label);
    assert_eq!(
        clipboard.text().as_deref(),
        Some(source.sections[0].text.as_ref())
    );
    assert!(copy_source_is_current(
        std::slice::from_ref(&source),
        source.sections[0].key,
        &source.sections[0].text
    ));
}

#[test]
fn canonical_image_prose_projection_keeps_sparse_source_keys_duplicates_and_literal_marker() {
    use crate::domain::session::message::ContentBlock;
    let blocks = vec![
        ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: Some("bm90IGEgcG5n".into()),
        },
        ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: Some("bm90IGEgcG5n".into()),
        },
        ContentBlock::Text(
            "Attached UTF-8 files (JSON):\n[{\"name\":\"a.txt\",\"text\":\"literal\"}]".into(),
        ),
        ContentBlock::Image {
            mime_type: Some("image/png".into()),
            data: Some("bm90IGEgcG5n".into()),
        },
    ];
    let mut groups = ActivityGroups::default();
    groups.rows.push(DisplayRow {
        key: DisplayKey(99),
        sent_at: None,
        sources: vec![SourceRef {
            user: false,
            key: SourceKey(88),
            timeline_index: Some(7),
            epoch: None,
            block_index: 0,
        }],
        body: DisplayBody::Prose {
            role: MessageRole::User,
            blocks: crate::presentation::prose_blocks(&blocks),
        },
    });
    let projected = rows::project(2202, &groups, &SessionLocale::new(Default::default()), None);
    let sections = &projected[0].sections;
    assert_eq!(sections.len(), 4);
    assert_eq!(
        sections.iter().map(|s| s.key.3).collect::<Vec<_>>(),
        [0, 1, 2, 3]
    );
    assert_eq!(
        sections
            .iter()
            .map(|s| s.image.is_some())
            .collect::<Vec<_>>(),
        [true, true, false, true]
    );
    assert_ne!(sections[0].key, sections[1].key);
    assert_eq!(sections[0].key.1, Some(88));
    assert_eq!(sections[1].key.1, None);
    assert_eq!(sections[2].kind, ReadingKind::Plain);
    assert_eq!(
        sections[2].text.as_ref(),
        "Attached UTF-8 files (JSON):\n[{\"name\":\"a.txt\",\"text\":\"literal\"}]"
    );
    assert!(copy_source_is_current(
        &projected,
        sections[2].key,
        &sections[2].text
    ));
}

#[component]
fn SeparateMessages() -> impl IntoElement {
    let mut a = fixture();
    a.sections = vec![a.sections[1].clone()];
    a.sections[0].label = "message-a".into();
    let mut b = row(2203, 2, "second message");
    b.sections = vec![image_section(
        &b,
        0,
        "message-b",
        a.sections[0].image.clone().unwrap(),
    )];
    let a = signal(a);
    let b = signal(b);
    let current = computed(move || vec![a.get(), b.get()]);
    let copy = signal_with(
        std::rc::Rc::new(std::cell::RefCell::new(I18n::new(Default::default()))),
        SignalEquals::Never,
    );
    let disclosures = signal(HashMap::new());
    view()
        .w_full()
        .flex_col()
        .child(message_row(
            a.read_only(),
            disclosures,
            current,
            RowStyle::Session,
            copy.read_only(),
        ))
        .child(message_row(
            b.read_only(),
            disclosures,
            current,
            RowStyle::Session,
            copy.read_only(),
        ))
}
#[test]
fn adjacent_messages_never_share_media_grid_rows() {
    let mut core = Core::new(
        ApproxTextEngine,
        nsh_core::Size::new(Points(760.0), Points(800.0)),
    );
    core.set_components(nsh_base::registry());
    core.mount_root(&Root::new::<SeparateMessages>(|| ()));
    let mut m = Mounted::default();
    m.collect(&mut core);
    let a = m.media("message-a");
    let b = m.media("message-b");
    assert_ne!(a, b);
    assert!(m.origin(b).1 >= m.origin(a).1 + 64.0);
    assert_ne!(m.parents[&a], m.parents[&b]);
}

#[derive(Clone, PartialEq, Props)]
struct UserCopyProps {
    images: u32,
    prose: bool,
}
#[component]
fn UserCopy(props: UserCopyProps, _: Scope<NoEvent>) -> impl IntoElement {
    let mut value = fixture();
    value.sections.retain(|s| {
        if s.image.is_some() {
            s.key.3 <= props.images as usize
        } else {
            props.prose
        }
    });
    let source = signal(value);
    let current = computed(move || vec![source.get()]);
    let copy = signal_with(
        std::rc::Rc::new(std::cell::RefCell::new(I18n::new(Default::default()))),
        SignalEquals::Never,
    );
    view()
        .flex_col()
        .w_full()
        .child(
            nsh_base::button()
                .accessibility_label(Some("change locale".into()))
                .on_press(move || {
                    copy.set(std::rc::Rc::new(std::cell::RefCell::new(I18n::new(
                        crate::domain::settings::locale::SupportedLocale::ZhCn,
                    ))))
                }),
        )
        .child(
            nsh_base::button()
                .accessibility_label(Some("replace sources".into()))
                .on_press(move || {
                    source.update(|s| {
                        s.sections[0].text = "replacement raw".into();
                    })
                }),
        )
        .child(message_row(
            source.read_only(),
            signal(HashMap::new()),
            current,
            RowStyle::Session,
            copy.read_only(),
        ))
}

#[test]
fn mounted_user_messages_have_one_exact_source_copy_across_sections_media_locale_and_replacement() {
    for (images, prose) in [(0, true), (1, true), (3, true), (3, false)] {
        let mut core = Core::new(
            ApproxTextEngine,
            nsh_core::Size::new(Points(320.0), Points(1800.0)),
        );
        core.set_components(nsh_base::registry());
        core.set_content_culling(false);
        let clipboard = std::sync::Arc::new(nsh_core::clipboard::MemoryClipboard::default());
        core.set_clipboard(Some(clipboard.clone()));
        core.mount_root(&Root::new::<UserCopy>(move || UserCopyProps {
            images,
            prose,
        }));
        let mut mounted = Mounted::default();
        mounted.collect(&mut core);
        let expected = fixture()
            .sections
            .iter()
            .filter(|s| {
                if s.image.is_some() {
                    s.key.3 <= images as usize
                } else {
                    prose
                }
            })
            .map(|s| s.text.to_string())
            .collect::<Vec<_>>()
            .join("\n\n");
        let english = I18n::new(Default::default()).tr(MessageId::SubagentsCopy, &[]);
        assert_eq!(
            mounted
                .labels
                .values()
                .filter(|label| **label == english)
                .count(),
            1
        );
        let old_copy = mounted.labeled(&english);
        mounted.press(&mut core, &english);
        assert_eq!(clipboard.text().as_deref(), Some(expected.as_str()));
        assert_eq!(
            mounted
                .labels
                .values()
                .filter(|label| label.contains("Open image"))
                .count(),
            images as usize,
            "preview semantics independent"
        );
        mounted.press(&mut core, "change locale");
        core.set_viewport(nsh_core::Size::new(Points(760.0), Points(1800.0)));
        mounted.collect(&mut core);
        let chinese = I18n::new(crate::domain::settings::locale::SupportedLocale::ZhCn)
            .tr(MessageId::SubagentsCopy, &[]);
        assert_eq!(
            mounted
                .labels
                .values()
                .filter(|label| **label == chinese)
                .count(),
            1
        );
        mounted.press(&mut core, "replace sources");
        assert_eq!(
            mounted
                .labels
                .values()
                .filter(|label| **label == chinese)
                .count(),
            1
        );
        assert!(
            !mounted.frames.contains_key(&old_copy),
            "source replacement retires old callback owner"
        );
        clipboard.set_text(Some("sentinel".into()));
        core.component_event(
            old_copy,
            nsh_core::EventKind::Press,
            &nsh_core::EventPayload::None,
        );
        mounted.collect(&mut core);
        assert_eq!(clipboard.text().as_deref(), Some("sentinel"));
        mounted.press(&mut core, &chinese);
        assert!(clipboard.text().unwrap().starts_with("replacement raw"));
    }
}
