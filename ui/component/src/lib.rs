//! Shared, themed NSH UI component primitives for Octarium.
//!
//! Built directly on `octarium-ui-theme` tokens and `nsh-base`/`nsh-core` elements
//! without business state or localization dependencies.

pub mod badge;
pub mod button;
pub mod control;
pub mod dialog;
pub mod input;
pub mod menu;
pub mod row;
pub mod surface;

pub use octarium_ui_theme::style;

#[cfg(test)]
mod tests {
    use super::{
        button::{ButtonSize, ButtonTone},
        dialog::DialogAction,
    };

    #[test]
    fn button_sizes_are_strictly_ordered() {
        assert!(ButtonSize::Compact.height() < ButtonSize::Dense.height());
        assert!(ButtonSize::Dense.height() < ButtonSize::Medium.height());
        assert!(ButtonSize::Medium.height() < ButtonSize::Default.height());
        assert!(ButtonSize::Default.height() < ButtonSize::Touch.height());
    }

    #[test]
    fn dialog_actions_map_to_expected_button_tones() {
        assert_eq!(
            ButtonTone::from(DialogAction::Neutral),
            ButtonTone::Secondary
        );
        assert_eq!(ButtonTone::from(DialogAction::Primary), ButtonTone::Primary);
        assert_eq!(
            ButtonTone::from(DialogAction::Danger),
            ButtonTone::DangerSoft
        );
    }
}
