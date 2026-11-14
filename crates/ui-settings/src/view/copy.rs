//! Reactive presentation adapter to the application's MessageId catalog.
use std::{cell::RefCell, rc::Rc};

use nsh_core::prelude::*;
use octarium_domain::settings::locale::SupportedLocale;
pub use octarium_i18n::message::MessageId;
use octarium_i18n::{I18n, message::UiValue};

/// The callback reads the window's resolved locale reactively. Arguments are
/// backend diagnostics or values; MessageId remains the only copy authority.
pub type SettingsCopy = Rc<dyn Fn(MessageId, &[(&'static str, String)]) -> String>;

#[derive(Clone, Copy)]
pub(super) struct Copy(pub(super) Signal<SettingsCopy>);
impl Copy {
    pub(super) fn new() -> Self {
        let catalog = RefCell::new(I18n::new(SupportedLocale::EnUs));
        Self(signal_with(
            Rc::new(move |id, args: &[(&'static str, String)]| {
                let args = args
                    .iter()
                    .map(|(key, value)| (*key, UiValue::Text(value.clone())))
                    .collect::<Vec<_>>();
                catalog.borrow_mut().tr(id, &args)
            }) as SettingsCopy,
            SignalEquals::Never,
        ))
    }

    pub(super) fn text(self, id: MessageId) -> String {
        self.format(id, &[])
    }

    pub(super) fn format(self, id: MessageId, args: &[(&'static str, String)]) -> String {
        self.0.get()(id, args)
    }
}
