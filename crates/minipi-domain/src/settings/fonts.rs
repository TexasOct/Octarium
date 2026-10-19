//! Client-global font families. Missing values inherit without storing a fallback.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontTarget {
    Unified,
    Ui,
    Terminal,
    File,
}

impl FontTarget {
    pub const ALL: [Self; 4] = [Self::Unified, Self::Ui, Self::Terminal, Self::File];
    pub const fn index(self) -> usize {
        match self {
            Self::Unified => 0,
            Self::Ui => 1,
            Self::Terminal => 2,
            Self::File => 3,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase", deny_unknown_fields)]
pub struct FontPreferences {
    pub unified: Option<String>,
    pub ui: Option<String>,
    pub terminal: Option<String>,
    pub file: Option<String>,
}

impl FontPreferences {
    pub fn get(&self, target: FontTarget) -> Option<&str> {
        match target {
            FontTarget::Unified => &self.unified,
            FontTarget::Ui => &self.ui,
            FontTarget::Terminal => &self.terminal,
            FontTarget::File => &self.file,
        }
        .as_deref()
    }

    pub fn set(&mut self, target: FontTarget, family: Option<String>) {
        let family = family
            .map(|name| name.trim().to_owned())
            .filter(|name| !name.is_empty());
        *match target {
            FontTarget::Unified => &mut self.unified,
            FontTarget::Ui => &mut self.ui,
            FontTarget::Terminal => &mut self.terminal,
            FontTarget::File => &mut self.file,
        } = family;
    }

    pub fn resolve(&self, target: FontTarget) -> Option<&str> {
        self.get(target).or(self.unified.as_deref())
    }

    pub fn is_valid(&self) -> bool {
        FontTarget::ALL.into_iter().all(|target| {
            self.get(target).is_none_or(|name| {
                !name.is_empty()
                    && name.len() <= 256
                    && name.trim() == name
                    && !name.chars().any(char::is_control)
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use super::{FontPreferences, FontTarget};

    #[test]
    fn each_override_inherits_independently_and_can_be_cleared() {
        let mut fonts = FontPreferences::default();
        for target in FontTarget::ALL {
            assert_eq!(fonts.resolve(target), None);
        }
        fonts.set(FontTarget::Unified, Some("Shared".into()));
        for target in [FontTarget::Ui, FontTarget::Terminal, FontTarget::File] {
            fonts.set(target, Some(format!("{target:?}")));
            assert_eq!(fonts.resolve(target), fonts.get(target));
            fonts.set(target, Some("  ".into()));
            assert_eq!(fonts.resolve(target), Some("Shared"));
        }
        fonts.set(FontTarget::File, Some("Code".into()));
        fonts.set(FontTarget::Unified, None);
        assert_eq!(fonts.resolve(FontTarget::File), Some("Code"));
        assert_eq!(fonts.resolve(FontTarget::Terminal), None);
        assert_eq!(fonts.resolve(FontTarget::Ui), None);
        assert!(fonts.is_valid());
    }

    #[test]
    fn partial_documents_default_and_invalid_names_are_rejected() {
        let fonts: FontPreferences = serde_json::from_str(r#"{"file":"Code"}"#).unwrap();
        assert_eq!(fonts.resolve(FontTarget::Ui), None);
        assert_eq!(fonts.resolve(FontTarget::File), Some("Code"));
        for name in [
            "".to_owned(),
            " x ".into(),
            "bad\nfont".into(),
            "x".repeat(257),
        ] {
            assert!(
                !FontPreferences {
                    unified: Some(name),
                    ..Default::default()
                }
                .is_valid()
            );
        }
    }
}
