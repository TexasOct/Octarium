//! Reactive form state. Allocate once under the window, not under a popup.
use nsh_core::prelude::*;

#[derive(Clone, Copy)]
pub struct NameFields {
    pub value: Signal<String>,
    pub composing: Signal<bool>,
}

impl Default for NameFields {
    fn default() -> Self {
        Self {
            value: signal(String::new()),
            composing: signal(false),
        }
    }
}

impl NameFields {
    pub fn reset(self, value: String) {
        self.value.set(value);
        self.composing.set(false);
    }
}

#[derive(Clone, Copy)]
pub struct MutationFields {
    pub name: NameFields,
    pub pending: Signal<bool>,
    pub error: Signal<Option<String>>,
}

impl Default for MutationFields {
    fn default() -> Self {
        Self {
            name: NameFields::default(),
            pending: signal(false),
            error: signal(None),
        }
    }
}

impl MutationFields {
    pub fn reset(self, name: String) {
        self.name.reset(name);
        self.pending.set(false);
        self.error.set(None);
    }

    pub fn available(self) -> bool {
        !self.name.composing.get_untracked() && !self.pending.get_untracked()
    }

    pub fn begin(self) -> bool {
        if !self.available() {
            return false;
        }
        self.pending.set(true);
        self.error.set(None);
        true
    }
}
