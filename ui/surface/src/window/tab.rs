//! Dock tab presentation contract.
//!
//! The host places, selects, drags and closes a tab row. A tab owns how it is
//! labelled and decorated: nothing here describes a resource kind, a mark or a
//! theme token.
use nsh_core::prelude::AnyElement;

/// One tab's presentation, supplied by the crate that owns the resource.
pub trait Tab {
    fn title(&self) -> String;
    /// The label used by close menus and confirmations; may differ from
    /// [`Tab::title`] while a loading or unnamed resource has a fallback.
    fn close_title(&self) -> String;
    fn accessibility(&self) -> String;
    fn dirty(&self) -> bool;
    /// The tab's own leading decoration, drawn on demand: a file icon, a
    /// status light over an agent brand, a terminal glyph.
    fn decoration(&self) -> AnyElement;
}

/// A registered resource kind that can build its own tab.
///
/// Identity and host facts stay opaque to the surface: the kind downcasts both
/// to its own types, so the Dock never matches a resource enum.
pub trait TabKind {
    fn id(&self) -> &'static str;
    /// `identity` is the resource's exact id (e.g. a session key); `host` is
    /// the kind's own published facts. Both are the kind's own types.
    fn tab<'a>(
        &self,
        identity: &'a dyn std::any::Any,
        host: Option<Box<dyn std::any::Any>>,
    ) -> Option<Box<dyn Tab + 'a>>;

    /// Whether the dock stores this tab in the saved layout. Transient windows
    /// (a Git read pinned to one controller incarnation) answer `false`.
    fn persisted(&self) -> bool {
        true
    }

    /// Whether closing needs a backend job. A local tab owns no resource and
    /// settles immediately.
    fn requires_backend(&self) -> bool {
        true
    }

    /// The native body this kind grows into, by body id. `None` means the tab
    /// renders entirely inside the dock.
    fn native_body(&self) -> Option<&'static str> {
        None
    }

    /// Tabs of one kind with equal merge keys are the same window: opening a
    /// new one retargets the existing tab instead of duplicating it.
    fn merge_key(&self, _identity: &dyn std::any::Any) -> Option<String> {
        None
    }
}

/// The registered tab kinds, keyed by identity id.
#[derive(Default)]
pub struct TabKinds {
    kinds: Vec<(&'static str, &'static dyn TabKind)>,
}

impl TabKinds {
    pub fn register(&mut self, kind: &'static dyn TabKind) {
        self.kinds.push((kind.id(), kind));
    }

    pub fn tab<'a>(
        &self,
        id: &'static str,
        identity: &'a dyn std::any::Any,
        host: Option<Box<dyn std::any::Any>>,
    ) -> Option<Box<dyn Tab + 'a>> {
        self.kind(id).and_then(|kind| kind.tab(identity, host))
    }

    fn kind(&self, id: &str) -> Option<&'static dyn TabKind> {
        self.kinds
            .iter()
            .find(|(key, _)| *key == id)
            .map(|(_, kind)| *kind)
    }

    /// Unknown kinds keep the conservative behavior: persisted, backend-bound.
    pub fn persisted(&self, id: &str) -> bool {
        self.kind(id).is_none_or(|kind| kind.persisted())
    }

    pub fn requires_backend(&self, id: &str) -> bool {
        self.kind(id).is_none_or(|kind| kind.requires_backend())
    }

    pub fn native_body(&self, id: &str) -> Option<&'static str> {
        self.kind(id).and_then(|kind| kind.native_body())
    }

    pub fn merge_key(&self, id: &str, identity: &dyn std::any::Any) -> Option<String> {
        self.kind(id).and_then(|kind| kind.merge_key(identity))
    }
}

#[cfg(test)]
mod tests {
    use std::any::Any;

    use nsh_core::prelude::{AnyElement, IntoElement};

    use super::*;

    struct Identity(&'static str);
    struct Host(&'static str);
    struct Kind;
    struct DemoTab(&'static str);

    impl Tab for DemoTab {
        fn title(&self) -> String {
            self.0.to_owned()
        }
        fn close_title(&self) -> String {
            self.0.to_owned()
        }
        fn accessibility(&self) -> String {
            self.0.to_owned()
        }
        fn dirty(&self) -> bool {
            false
        }
        fn decoration(&self) -> AnyElement {
            nsh_core::element::view().into_element()
        }
    }

    impl TabKind for Kind {
        fn id(&self) -> &'static str {
            "demo"
        }

        fn tab<'a>(
            &self,
            identity: &'a dyn Any,
            host: Option<Box<dyn Any>>,
        ) -> Option<Box<dyn Tab + 'a>> {
            let identity = identity.downcast_ref::<Identity>()?;
            let host = *host?.downcast::<Host>().ok()?;
            assert_eq!(identity.0, "id");
            assert_eq!(host.0, "host");
            Some(Box::new(DemoTab("demo")))
        }
    }

    #[test]
    fn a_registered_kind_builds_from_its_own_identity_and_host() {
        let mut kinds = TabKinds::default();
        kinds.register(&Kind);
        let identity = Identity("id");
        let host = Host("host");
        let tab = kinds
            .tab("demo", &identity, Some(Box::new(host)))
            .expect("registered");
        assert_eq!(tab.title(), "demo");
        assert!(
            kinds
                .tab("missing", &identity, Some(Box::new(Host("host"))))
                .is_none()
        );
    }
}
