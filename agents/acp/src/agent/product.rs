//! Product identity behind one ACP registration.
//!
//! ACP is product-neutral: the same client drives every server that speaks it.
//! A product owns only the native facts the neutral port does not carry — the
//! namespace of its opaque session locators, the store that process authority
//! is captured against, and the provenance stamped on discovered models and
//! commands. Launch defaults, display names and capabilities stay with the
//! registration that composes this descriptor.

/// One ACP-backed product as seen by discovery, storage and provenance.
#[derive(Clone, Copy, Debug)]
pub struct Product {
    key: &'static str,
    /// Product store below `$HOME`, e.g. `.codex`.
    home: &'static str,
    /// Documented variable that relocates `home`, when the product has one.
    home_variable: Option<&'static str>,
    /// Ambient variables whose values are part of captured process authority.
    /// Must name the executable search path, `HOME`, and any relocation
    /// variable so a later environment change cannot silently select another
    /// product store. The search path contributes its *resolved* command, not
    /// its own value: reinstalling a toolchain must not orphan stored locators.
    authority_environment: &'static [&'static str],
}

impl Product {
    pub const fn new(
        key: &'static str,
        home: &'static str,
        home_variable: Option<&'static str>,
        authority_environment: &'static [&'static str],
    ) -> Self {
        Self {
            key,
            home,
            home_variable,
            authority_environment,
        }
    }

    /// Native namespace and provenance identity. Registration must use the
    /// same value as its agent key.
    pub const fn key(&self) -> &'static str {
        self.key
    }

    pub(super) const fn home(&self) -> &'static str {
        self.home
    }

    pub(super) const fn home_variable(&self) -> Option<&'static str> {
        self.home_variable
    }

    pub(super) const fn authority_environment(&self) -> &'static [&'static str] {
        self.authority_environment
    }
}
