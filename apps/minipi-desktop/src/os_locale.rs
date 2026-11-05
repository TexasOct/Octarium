//! OS-only locale discovery. Inject an ordered source in tests and at UI boundaries.

pub trait OsLocaleSource {
    fn preferred_locales(&self) -> Vec<String>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SystemLocales;

impl OsLocaleSource for SystemLocales {
    fn preferred_locales(&self) -> Vec<String> {
        sys_locale::get_locales().collect()
    }
}
