//! Window-scoped rename contract: the feature crate owns the field copy, the
//! validation rules and the commit; the host owns the dialog and its custody.
use octarium_i18n::message::UiText;

/// Why a candidate name is refused. The host renders the reason; the crate
/// decides which rule applies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenameError {
    Empty,
    TooLong,
    Invalid,
    Duplicate,
    Unavailable,
}

/// Field and confirm copy supplied by the feature crate.
#[derive(Clone, Debug, PartialEq)]
pub struct RenameLabel {
    pub field: UiText,
    pub confirm: UiText,
}

/// One renamable window resource.
///
/// Object safe on purpose: the host erases it once into [`RenameTarget`] and
/// never writes `Box<dyn Renamable>` outside this module.
pub trait Renamable {
    fn label(&self) -> RenameLabel;
    fn validate(&self, candidate: &str) -> Result<(), RenameError>;
    /// Issues the crate's own runtime or wire request; no host state is read.
    fn commit(&self, candidate: &str) -> Result<(), UiText>;
}

/// The single erasure point for a rename. Borrows whatever facts the crate
/// needed to build the renamable value; it must not outlive one dialog.
pub struct RenameTarget<'a>(Box<dyn Renamable + 'a>);

impl<'a> RenameTarget<'a> {
    pub fn new(target: impl Renamable + 'a) -> Self {
        Self(Box::new(target))
    }

    pub fn label(&self) -> RenameLabel {
        self.0.label()
    }

    pub fn validate(&self, candidate: &str) -> Result<(), RenameError> {
        self.0.validate(candidate)
    }

    pub fn commit(&self, candidate: &str) -> Result<(), UiText> {
        self.0.commit(candidate)
    }
}

// The contract stays object safe; a generic method added later would break the
// erasure point above instead of silently widening it.
const _: () = {
    #[allow(dead_code, reason = "compile-time object-safety assertion")]
    fn assert_object_safe(_: &dyn Renamable) {}
};
