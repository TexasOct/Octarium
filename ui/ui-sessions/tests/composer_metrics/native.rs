use std::{cell::RefCell, ptr, rc::Rc};

use nsh_platform_macos::{
    NativeComponent,
    objc2::{MainThreadMarker, MainThreadOnly, msg_send, rc::Retained},
    objc2_app_kit::{
        NSApplication, NSBackingStoreType, NSFont, NSFontAttributeName, NSParagraphStyle,
        NSParagraphStyleAttributeName, NSScrollView, NSTextInputClient, NSTextView, NSWindow,
        NSWindowStyleMask,
    },
    objc2_foundation::{NSPoint, NSRange, NSRect, NSSize, NSString},
};
use octarium_domain::session::DraftMode;
use octarium_ui_sessions::composer::{
    binding::{Proposal, Source},
    macos,
    protocol::{EditorEvent, EditorMeasure, EditorRequest, EventKind, Selection},
};

#[path = "keyboard.rs"]
mod keyboard;

type Events = Rc<RefCell<Vec<(String, serde_json::Value)>>>;

struct Fixture {
    host: Box<dyn NativeComponent>,
    view: Retained<NSTextView>,
    events: Events,
    _window: Retained<NSWindow>,
}

impl Fixture {
    fn new(mtm: MainThreadMarker) -> Self {
        let events: Events = Rc::default();
        let sink = events.clone();
        let host = macos::native_host(move |name, value| {
            sink.borrow_mut().push((name.to_owned(), value));
        });
        let root = host.view();
        let scroll = root.downcast_ref::<NSScrollView>().unwrap();
        // SAFETY: this public native host's document is the retained NSTextView.
        let view: Retained<NSTextView> = unsafe { msg_send![scroll, documentView] };
        // Never ordered onscreen; attaching gives firstRect its real coordinate path.
        let window = unsafe {
            NSWindow::initWithContentRect_styleMask_backing_defer(
                NSWindow::alloc(mtm),
                NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 300.0)),
                NSWindowStyleMask::Borderless,
                NSBackingStoreType::Buffered,
                false,
            )
        };
        window.setContentView(Some(&root));
        Self {
            host,
            view,
            events,
            _window: window,
        }
    }

    fn family(&mut self, family: Option<&str>) {
        self.host
            .set_prop("fontFamily", family.map(serde_json::Value::from).as_ref());
    }

    fn width(&self, width: f64) {
        self.host.view().setFrameSize(NSSize::new(width, 200.0));
        self.view.setFrameSize(NSSize::new(width, 200.0));
    }

    fn text(&self, text: &str) {
        self.view.setString(&NSString::from_str(text));
        self.view.didChangeText();
    }

    fn measure(&self) -> EditorMeasure {
        self.events
            .borrow()
            .iter()
            .rev()
            .find_map(|(name, value)| {
                (name == "measure").then(|| serde_json::from_value(value.clone()).unwrap())
            })
            .expect("real native measurement event")
    }

    fn typing_font(&self) -> Retained<NSFont> {
        self.view
            .typingAttributes()
            .objectForKey(unsafe { NSFontAttributeName })
            .unwrap()
            .downcast::<NSFont>()
            .unwrap()
    }

    fn geometry(&self, label: &str) -> (f64, f64) {
        let view = &self.view;
        let layout = unsafe { view.layoutManager() }.unwrap();
        let container = unsafe { view.textContainer() }.unwrap();
        layout.ensureLayoutForTextContainer(&container);
        let used = layout.usedRectForTextContainer(&container);
        let extra = layout.extraLineFragmentRect();
        let font = self.typing_font();
        let natural = layout.defaultLineHeightForFont(&font);
        let length = view.string().length();
        let caret: NSRect = unsafe {
            msg_send![&**view, firstRectForCharacterRange: NSRange::new(length, 0), actualRange: ptr::null_mut::<NSRange>()]
        };
        let glyphs = layout.numberOfGlyphs();
        let bounds =
            layout.boundingRectForGlyphRange_inTextContainer(NSRange::new(0, glyphs), &container);
        let mut count = 0;
        let rects = unsafe {
            layout
                .rectArrayForCharacterRange_withinSelectedCharacterRange_inTextContainer_rectCount(
                    NSRange::new(0, length),
                    NSRange::new(0, length),
                    &container,
                    ptr::NonNull::from(&mut count),
                )
        };
        let selection = if count > 0 {
            unsafe { std::slice::from_raw_parts(rects, count) }.to_vec()
        } else {
            vec![]
        };
        let paragraph = view.defaultParagraphStyle().unwrap();
        let typing_paragraph = view
            .typingAttributes()
            .objectForKey(unsafe { NSParagraphStyleAttributeName })
            .unwrap()
            .downcast::<NSParagraphStyle>()
            .unwrap();
        assert_eq!(typing_paragraph.lineSpacing(), paragraph.lineSpacing());
        if length > 0 {
            let storage = unsafe { view.textStorage() }.unwrap();
            let stored = unsafe {
                storage.attribute_atIndex_effectiveRange(
                    NSParagraphStyleAttributeName,
                    0,
                    ptr::null_mut(),
                )
            }
            .unwrap()
            .downcast::<NSParagraphStyle>()
            .unwrap();
            assert_eq!(
                stored.lineSpacing(),
                paragraph.lineSpacing(),
                "existing text and typing paragraph agree"
            );
            assert_eq!(stored.maximumLineHeight(), 0.0);
        }
        let mut lines = vec![];
        let mut index = 0;
        while index < glyphs {
            let mut range = NSRange::new(0, 0);
            let line = unsafe {
                layout.lineFragmentUsedRectForGlyphAtIndex_effectiveRange(index, &mut range)
            };
            let baseline = layout.locationForGlyphAtIndex(index);
            lines.push((range, line, baseline));
            assert!(range.length > 0);
            index = range.location + range.length;
        }
        let measure = self.measure();
        println!(
            "METRIC {label} font={} family={:?} size={:.3} asc={:.3} desc={:.3} lead={:.3} natural={natural:.3} paragraph={:.3}/{:.3}/spacing={:.3} used={used:?} extra={extra:?} glyph={bounds:?} lines={lines:?} caret={caret:?} selection={selection:?} measure={measure:?}",
            font.fontName(),
            font.familyName(),
            font.pointSize(),
            font.ascender(),
            font.descender(),
            font.leading(),
            paragraph.minimumLineHeight(),
            paragraph.maximumLineHeight(),
            paragraph.lineSpacing()
        );
        let extent = (used.origin.y + used.size.height)
            .max(extra.origin.y + extra.size.height)
            .max(natural);
        let expected = (extent + view.textContainerInset().height * 2.0).ceil() as f32;
        assert_eq!(
            measure.height, expected,
            "{label}: native measurement follows real layout, no independent line floor"
        );
        assert!(
            measure.minimum_height
                >= (natural + view.textContainerInset().height * 2.0).ceil() as f32,
            "{label}: native minimum includes chosen font and fallback"
        );
        assert!(measure.minimum_height <= measure.height);
        for (range, _, _) in &lines {
            let line_caret: NSRect = unsafe {
                msg_send![&**view, firstRectForCharacterRange: NSRange::new(range.location, 0), actualRange: ptr::null_mut::<NSRange>()]
            };
            assert!(
                measure.minimum_height
                    >= (line_caret.size.height + view.textContainerInset().height * 2.0).ceil()
                        as f32,
                "{label}: minimum fits every real line caret, including non-final fallback runs"
            );
        }
        assert!(measure.valid());
        assert!(
            measure.minimum_height
                >= (caret.size.height + view.textContainerInset().height * 2.0).ceil() as f32,
            "{label}: minimum must fit the actual native caret/fallback, not just the typing font"
        );
        assert_eq!(
            paragraph.maximumLineHeight(),
            0.0,
            "fallback glyphs must not be clipped"
        );
        if !view.string().to_string().contains('\n') && lines.len() <= 1 {
            assert!(
                (caret.size.height - bounds.size.height).abs() < 1.0,
                "{label}: caret and glyph layout agree"
            );
            for rect in selection {
                assert!(
                    (rect.size.height - caret.size.height).abs() < 1.0,
                    "{label}: single-line selection follows native caret"
                );
            }
        }
        if label.ends_with("/x") || label.ends_with("/english") || label.ends_with("/empty") {
            assert!(
                caret.size.height <= natural.ceil() + 1.0,
                "{label}: caret {} exceeds actual font {natural}",
                caret.size.height
            );
        }
        if lines.len() > 1 {
            let advance = lines[1].1.origin.y - lines[0].1.origin.y;
            assert!(
                advance + 1.0 >= natural.max(22.32),
                "{label}: preserves reading leading, advance={advance}"
            );
        }
        (natural, caret.size.height)
    }

    fn propose(&mut self, id: u64, text: &str, selection: Selection) {
        let proposal = Proposal {
            request: EditorRequest {
                request_id: id,
                text: text.to_owned(),
                selection: Some(selection),
                editable: true,
                ..EditorRequest::default()
            },
            source: Source {
                key: None,
                slot: DraftMode::Prompt,
                binding: 7,
                restoration: 1,
            },
            authority_request: 9,
            observed_context: None,
            predecessor: None,
        };
        self.host
            .set_prop("proposal", Some(&serde_json::to_value(proposal).unwrap()));
    }
}

pub fn run() {
    let mtm = MainThreadMarker::new().expect("AppKit probe on main thread");
    let _app = NSApplication::sharedApplication(mtm);
    for family in [
        None,
        Some("Helvetica Neue"),
        Some("Menlo"),
        Some("PingFang SC"),
    ] {
        for (label, text, width) in [
            ("reported", "修复一个", 400.0),
            ("cjk", "修", 400.0),
            ("x", "x", 400.0),
            ("english", "Repair one thing", 400.0),
            ("empty", "", 400.0),
            ("trailing", "修复一个\n", 400.0),
            ("blank", "修复\n\n一个", 400.0),
            ("emoji", "中文😀👩‍💻", 400.0),
            (
                "wrapped",
                "修复一个 wrapped English paragraph 中文 emoji 😀 with a long line",
                120.0,
            ),
        ] {
            let mut f = Fixture::new(mtm);
            f.family(family);
            if let Some(family) = family {
                assert_eq!(
                    f.typing_font().familyName().unwrap().to_string(),
                    family,
                    "actual family resolves"
                );
            }
            f.width(width);
            f.text(text);
            f.geometry(&format!("{family:?}/{label}"));
        }
    }
    typing_survives_fallback_refresh(mtm);
    retained_resize_font_and_ime(mtm);
    keyboard::run(mtm);
    println!(
        "PASS: 36 native layout cases + retained width/font/grow/shrink/UTF16/marked-text/keyboard checks"
    );
}

fn typing_survives_fallback_refresh(mtm: MainThreadMarker) {
    let mut f = Fixture::new(mtm);
    for family in [None, Some("Menlo"), Some("Helvetica Neue")] {
        f.family(family);
        let chosen = f.typing_font().fontName();
        if f.view.string().length() == 0 {
            f.propose(1, "修复一个", Selection { anchor: 4, head: 4 });
        }
        f.host
            .set_prop("textColor", Some(&serde_json::json!(0x334455_u32)));
        assert_eq!(
            f.typing_font().fontName(),
            chosen,
            "adoption/color refresh must not promote first-glyph fallback to typing font"
        );
        assert_eq!(f.view.string().to_string(), "修复一个");
        assert_eq!(f.view.selectedRange(), NSRange::new(4, 0));
    }
}

fn retained_resize_font_and_ime(mtm: MainThreadMarker) {
    let mut f = Fixture::new(mtm);
    let identity = Retained::as_ptr(&f.view);
    f.propose(1, "中文😀👩‍💻", Selection { anchor: 2, head: 9 });
    assert_eq!(f.view.selectedRange(), NSRange::new(2, 7));
    let before = f.view.string();
    for family in [
        Some("Menlo"),
        Some("PingFang SC"),
        Some("Helvetica Neue"),
        None,
    ] {
        f.family(family);
        assert_eq!(Retained::as_ptr(&f.view), identity);
        assert_eq!(f.view.string(), before);
        assert_eq!(f.view.selectedRange(), NSRange::new(2, 7));
        f.geometry("retained-font");
    }
    f.text("existing 中文😀\nsecond line");
    for family in [Some("PingFang SC"), Some("Helvetica Neue"), None] {
        f.family(family);
        f.geometry("retained-multiline-font");
    }
    f.text(&"wrapped 中文😀 content ".repeat(12));
    f.width(180.0);
    let narrow = f.measure().height;
    f.width(600.0);
    let wide = f.measure().height;
    assert!(narrow > wide);
    f.text("修复一个\n");
    let trailing = f.measure().height;
    f.text("");
    let empty = f.measure();
    assert!(trailing > empty.height);
    assert_eq!(empty.height, empty.minimum_height);
    f.family(Some("PingFang SC"));
    assert!(
        f.measure().height > empty.height,
        "actual larger family grows minimum"
    );
    f.family(None);
    assert_eq!(
        f.measure().height,
        empty.height,
        "font shrink is reversible"
    );
    f.view.setEditable(true);
    unsafe {
        f.view.setMarkedText_selectedRange_replacementRange(
            &NSString::from_str("拼音😀"),
            NSRange::new(1, 0),
            NSRange::new(0, 0),
        );
    }
    f.view.didChangeText();
    assert!(f.view.hasMarkedText());
    let marked = f.view.string();
    let selection = f.view.selectedRange();
    let font = f.typing_font().fontName();
    f.family(Some("Menlo"));
    f.family(Some("PingFang SC"));
    assert_eq!(
        f.typing_font().fontName(),
        font,
        "font safely deferred while marked"
    );
    assert_eq!(f.view.string(), marked);
    assert_eq!(f.view.selectedRange(), selection);
    f.view.unmarkText();
    // AppKit itself moves the caret to the committed marked range's end.
    // Compare against that committed state, not the pre-commit IME caret.
    let committed_selection = f.view.selectedRange();
    f.view.didChangeText();
    assert_eq!(
        f.typing_font().familyName().unwrap().to_string(),
        "PingFang SC"
    );
    assert_eq!(f.view.string(), marked);
    assert_eq!(f.view.selectedRange(), committed_selection);
    assert_eq!(Retained::as_ptr(&f.view), identity);
    let events: Vec<EditorEvent> = f
        .events
        .borrow()
        .iter()
        .filter(|(name, _)| name == "editor")
        .map(|(_, value)| serde_json::from_value(value.clone()).unwrap())
        .collect();
    assert_eq!(
        events
            .iter()
            .filter(|e| e.kind == EventKind::Adopted)
            .count(),
        1,
        "presentation never grants adoption"
    );
    assert!(events.iter().any(|e| e.marked));
    assert!(!events.last().unwrap().marked);
}
