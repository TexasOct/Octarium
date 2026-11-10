//! One retained AppKit editor behind NSH 0.4's public native component seam.
//! A single serialized Proposal prop is atomic; callbacks carry that same owner.
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

use nsh_platform_macos::{
    ComponentContext, Components, NativeComponent,
    objc2::{
        DefinedClass, MainThreadMarker, MainThreadOnly, define_class, msg_send,
        rc::Retained,
        runtime::{ProtocolObject, Sel},
        sel,
    },
    objc2_app_kit::{
        NSAutoresizingMaskOptions, NSColor, NSFont, NSScrollView, NSTextDelegate,
        NSTextInputClient, NSTextView, NSTextViewDelegate, NSView,
    },
    objc2_foundation::{
        NSNotification, NSObject, NSObjectProtocol, NSPoint, NSRange, NSRect, NSSize, NSString,
    },
};

use super::{
    super::binding::Proposal, CompletionEvent, CompletionKey, CompletionPolicy, EditorEvent,
    EditorSnapshot, EventKind, Selection,
};

pub(crate) const NAME: &str = "octarium/session-composer";

struct State {
    view: Retained<NSTextView>,
    context: ComponentContext,
    adopted: RefCell<Option<Proposal>>,
    confirmed: RefCell<Option<EditorSnapshot>>,
    quarantine: RefCell<Option<String>>,
    pending: RefCell<Option<Proposal>>,
    pending_family: RefCell<Option<Option<String>>>,
    completion: RefCell<Option<CompletionPolicy>>,
    applying: Cell<bool>,
    marked: Cell<bool>,
}

impl State {
    /// Public AppKit command delegate: fall through unless this exact menu owns it.
    fn completion_command(&self, selector: Sel) -> bool {
        let key = if selector == sel!(moveUp:) {
            CompletionKey::Up
        } else if selector == sel!(moveDown:) {
            CompletionKey::Down
        } else if selector == sel!(insertNewline:) {
            CompletionKey::Accept
        } else if selector == sel!(cancelOperation:) {
            CompletionKey::Dismiss
        } else {
            return false;
        };
        if self.applying.get()
            || self.view.hasMarkedText()
            || self.pending.borrow().is_some()
            || self.quarantine.borrow().is_some()
        {
            return false;
        }
        let Some(policy) = self.completion.borrow().clone() else {
            return false;
        };
        let valid = self.adopted.borrow().as_ref().is_some_and(|proposal| {
            proposal.request.request_id == policy.request && proposal.source == policy.source
        }) && self.snapshot() == policy.snapshot
            && policy.snapshot.editable;
        if !valid {
            return false;
        }
        let Ok(data) = serde_json::to_value(CompletionEvent { key, policy }) else {
            return false;
        };
        // One in-flight key per policy. A fresh mounted claim re-enables commands.
        self.completion.borrow_mut().take();
        self.context.emit("completion", data);
        true
    }

    fn snapshot(&self) -> EditorSnapshot {
        let selection = self.view.selectedRange();
        EditorSnapshot {
            text: self.view.string().to_string(),
            selection: Selection {
                anchor: selection.location,
                head: selection.location + selection.length,
            },
            editable: self.view.isEditable(),
        }
    }

    fn emit(&self, kind: EventKind, proposal: &Proposal, marked: bool) {
        let event = EditorEvent {
            kind,
            request_id: Some(proposal.request.request_id),
            source: Some(proposal.source.clone()),
            authority_request: Some(proposal.authority_request),
            current: self.snapshot(),
            marked,
        };
        if let Ok(data) = serde_json::to_value(event) {
            self.context.emit("editor", data);
        }
    }

    fn changed(&self) {
        if self.applying.get() || self.quarantine.borrow().is_some() {
            return;
        }
        let marked = self.view.hasMarkedText();
        let was_marked = self.marked.replace(marked);
        if let Some(proposal) = self.adopted.borrow().as_ref() {
            *self.confirmed.borrow_mut() = Some(self.snapshot());
            self.emit(EventKind::Changed, proposal, marked);
        }
        if was_marked && !marked {
            let family = self.pending_family.borrow_mut().take();
            if let Some(family) = family {
                self.set_font_family(family);
            }
            let pending = self.pending.borrow_mut().take();
            // A deferred request predates the committed IME bytes. Return it to
            // the coordinator after the old-source edit, never overwrite those
            // bytes before their original worker acknowledges them.
            if let Some(proposal) = pending {
                self.emit(EventKind::Rejected, &proposal, false);
            }
        }
    }

    /// Optional native-only handoff; absent/unsupported family uses system.
    /// The font owner must explicitly pass a resolved family, not infer NSH inheritance.
    fn set_font_family(&self, family: Option<String>) {
        if self.quarantine.borrow().is_some() {
            return;
        }
        if self.view.hasMarkedText() {
            *self.pending_family.borrow_mut() = Some(family);
            return;
        }
        let system = NSFont::systemFontOfSize(14.0);
        let font = family
            .as_ref()
            .and_then(|family| {
                let descriptor = system
                    .fontDescriptor()
                    .fontDescriptorWithFamily(&NSString::from_str(family));
                NSFont::fontWithDescriptor_size(&descriptor, 14.0)
            })
            .unwrap_or(system);
        self.view.setFont(Some(&font));
    }

    fn apply(&self, proposal: Proposal) {
        if self.quarantine.borrow().is_some() {
            return;
        }
        if self.adopted.borrow().as_ref() == Some(&proposal) {
            return;
        }
        if self.view.hasMarkedText() {
            // The IME may have marked text before its selection notification.
            // Publish that real native observation before deferring the request.
            self.changed();
            *self.pending.borrow_mut() = Some(proposal);
            return;
        }
        let current = self.snapshot();
        let predecessor_matches = match (self.adopted.borrow().as_ref(), &proposal.predecessor) {
            (None, None) => true,
            (Some(previous), Some((id, snapshot))) => {
                previous.request.request_id == *id && &current == snapshot
            }
            _ => false,
        };
        if !predecessor_matches {
            // Publish and retain the actual old-owner observation before the
            // recoverable rejection, including selection-only races.
            self.changed();
            self.emit(EventKind::Rejected, &proposal, false);
            return;
        }
        self.applying.set(true);
        if self.view.string().to_string() != proposal.request.text {
            self.view
                .setString(&NSString::from_str(&proposal.request.text));
        }
        self.view.setEditable(proposal.request.editable);
        // SAFETY: NSTextView implements AppKit's setAccessibilityLabel:; the
        // generated accessibility protocol is not enabled by the pinned adapter.
        let label = NSString::from_str(proposal.request.accessibility_label.as_ref());
        unsafe {
            let _: () = msg_send![&*self.view, setAccessibilityLabel: &*label];
        }
        self.view.setSelectable(true);
        if let Some(selection) = proposal.request.selection {
            let len = self.view.string().length();
            if selection.anchor <= len && selection.head <= len {
                let start = selection.anchor.min(selection.head);
                self.view.setSelectedRange(NSRange::new(
                    start,
                    selection.anchor.max(selection.head) - start,
                ));
            }
        }
        // Keep callbacks suppressed through readback and any quarantine.
        // Read back the actual native state, never acknowledge a reactive write.
        let snapshot = self.snapshot();
        let exact = snapshot.text == proposal.request.text
            && snapshot.editable == proposal.request.editable
            && proposal
                .request
                .selection
                .is_none_or(|selection| selection == snapshot.selection);
        if exact {
            *self.adopted.borrow_mut() = Some(proposal.clone());
            *self.confirmed.borrow_mut() = Some(snapshot);
            self.emit(EventKind::Adopted, &proposal, false);
        } else {
            // Terminal mount failure differs from a pre-setter stale request.
            // Do not expose candidate bytes as a Changed event or predecessor.
            *self.quarantine.borrow_mut() =
                Some("Native composer readback failed; input disabled for this mount".into());
            self.view.setEditable(false);
            self.pending.borrow_mut().take();
            self.pending_family.borrow_mut().take();
            let event = EditorEvent {
                kind: EventKind::Quarantined,
                request_id: Some(proposal.request.request_id),
                source: Some(proposal.source.clone()),
                authority_request: Some(proposal.authority_request),
                current: self.confirmed.borrow().clone().unwrap_or_default(),
                marked: false,
            };
            if let Ok(data) = serde_json::to_value(event) {
                self.context.emit("editor", data);
            }
        }
        self.applying.set(false);
    }
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = Rc<State>]
    #[name = "OctariumSessionComposerDelegate"]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl NSTextDelegate for Delegate {
        #[unsafe(method(textDidChange:))]
        fn text_changed(&self, _notification: &NSNotification) { self.ivars().changed(); }
    }
    unsafe impl NSTextViewDelegate for Delegate {
        #[unsafe(method(textView:doCommandBySelector:))]
        unsafe fn completion_command(&self, _view: &NSTextView, selector: Sel) -> bool {
            self.ivars().completion_command(selector)
        }
        // Also refuse native edits at admission, even if the failing setter
        // was editability itself. Candidate bytes never enter draft custody.
        #[unsafe(method(textView:shouldChangeTextInRange:replacementString:))]
        fn should_change(&self, _view: &NSTextView, _range: NSRange, _replacement: Option<&NSString>) -> bool {
            self.ivars().quarantine.borrow().is_none()
        }

        #[unsafe(method(textViewDidChangeSelection:))]
        fn selection_changed(&self, _notification: &NSNotification) { self.ivars().changed(); }
    }
);

struct Host {
    scroller: Retained<NSScrollView>,
    state: Rc<State>,
    _delegate: Retained<Delegate>,
}

impl Host {
    fn new(context: ComponentContext, mtm: MainThreadMarker) -> Self {
        let frame = NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(400.0, 96.0));
        let scroller = NSScrollView::initWithFrame(NSScrollView::alloc(mtm), frame);
        let view = NSTextView::initWithFrame(NSTextView::alloc(mtm), frame);
        view.setEditable(false);
        view.setRichText(false);
        view.setImportsGraphics(false);
        view.setDrawsBackground(false);
        view.setTextColor(Some(&NSColor::textColor()));
        view.setInsertionPointColor(Some(&NSColor::textColor()));
        view.setFont(Some(&NSFont::systemFontOfSize(14.0)));
        view.setTextContainerInset(NSSize::new(8.0, 8.0));
        view.setVerticallyResizable(true);
        view.setHorizontallyResizable(false);
        view.setAutoresizingMask(NSAutoresizingMaskOptions::ViewWidthSizable);
        view.setMinSize(NSSize::new(0.0, 0.0));
        view.setMaxSize(NSSize::new(f64::MAX, f64::MAX));
        // Undo across source replacement must never resurrect another draft.
        view.setAllowsUndo(false);
        // SAFETY: the main-thread text view owns its text container.
        if let Some(container) = unsafe { view.textContainer() } {
            container.setWidthTracksTextView(true);
            container.setContainerSize(NSSize::new(400.0, f64::MAX));
        }
        scroller.setHasVerticalScroller(true);
        scroller.setHasHorizontalScroller(false);
        scroller.setAutohidesScrollers(true);
        scroller.setDrawsBackground(false);
        scroller.setDocumentView(Some(&view));
        let state = Rc::new(State {
            view,
            context,
            adopted: RefCell::new(None),
            confirmed: RefCell::new(None),
            quarantine: RefCell::new(None),
            pending: RefCell::new(None),
            pending_family: RefCell::new(None),
            completion: RefCell::new(None),
            applying: Cell::new(false),
            marked: Cell::new(false),
        });
        let delegate = Delegate::alloc(mtm).set_ivars(state.clone());
        let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
        state
            .view
            .setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
        Self {
            scroller,
            state,
            _delegate: delegate,
        }
    }
}

impl NativeComponent for Host {
    fn view(&self) -> Retained<NSView> {
        Retained::from(&*self.scroller as &NSView)
    }
    fn set_prop(&mut self, name: &str, value: Option<&serde_json::Value>) {
        if name == "completion" {
            *self.state.completion.borrow_mut() = value
                .cloned()
                .and_then(|value| serde_json::from_value::<CompletionPolicy>(value).ok());
        }
        if name == "fontFamily" {
            self.state
                .set_font_family(value.and_then(|value| value.as_str()).map(str::to_owned));
        }
        if name == "proposal"
            && let Some(proposal) = value
                .cloned()
                .and_then(|value| serde_json::from_value::<Proposal>(value).ok())
        {
            self.state.apply(proposal);
        }
    }
}

pub(super) fn register(components: &Components) {
    components.register(
        NAME,
        Rc::new(|context| {
            Box::new(Host::new(
                context,
                MainThreadMarker::new().expect("native component on main thread"),
            ))
        }),
    );
}
