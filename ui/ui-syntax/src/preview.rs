//! Fixed source, live accepted scopes and theme-only reprojection. No parsing
//! or resource IO runs on the UI thread.
use crate::{
    highlight::{Rgba, TextStyle},
    parsing::SourceText,
    service::{
        AcceptedUpdate, CatalogSnapshot, SourceKey, SyntaxAppearance, SyntaxBinding, SyntaxService,
    },
};

pub const SOURCE: &str = "// Syntax theme preview\nfn main() {\n    let message = \"Hello, Octarium\";\n    let count = 42;\n    println!(\"{message}: {count}\");\n}\n";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub text: String,
    pub style: TextStyle,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PreviewPaint {
    pub runs: Vec<Run>,
    pub background: Option<Rgba>,
    pub diagnostic: Option<String>,
}

pub struct Preview {
    service: SyntaxService,
    binding: Option<SyntaxBinding>,
    language: Option<String>,
}

impl Preview {
    pub fn new(service: SyntaxService) -> Self {
        Self {
            service,
            binding: None,
            language: None,
        }
    }

    pub fn paint(
        &mut self,
        catalog: &CatalogSnapshot,
        appearances: &[SyntaxAppearance; 2],
    ) -> [PreviewPaint; 2] {
        let language = catalog.detect(
            std::path::Path::new("preview.rs"),
            SOURCE.lines().next().unwrap_or_default(),
        );
        if self.language.as_ref() != Some(&language) {
            self.binding = None;
            self.language = None;
            match self
                .service
                .open(SourceKey::new("settings:syntax-preview"), language.clone())
            {
                Ok(mut binding) => match binding.submit(SourceText::from(SOURCE)) {
                    Ok(_) => {
                        self.language = Some(language);
                        self.binding = Some(binding);
                    }
                    Err(error) => return self.failure(error.to_string()),
                },
                Err(error) => return self.failure(error.to_string()),
            }
        }
        let Some(binding) = self.binding.as_ref() else {
            return Default::default();
        };
        let accepted = binding
            .poll_current(Some(catalog.generation()))
            .and_then(|update| binding.accept(update, Some(catalog)).ok());
        let scopes = match accepted {
            Some(AcceptedUpdate::Scopes(scopes)) => scopes,
            Some(AcceptedUpdate::Failed(failure)) => return self.failure(failure.error),
            Some(AcceptedUpdate::WorkerLost(_)) => {
                return self.failure("Syntax preview worker stopped".into());
            }
            None => return Default::default(),
        };
        std::array::from_fn(|side| {
            let appearance = &appearances[side];
            match binding.paint(&scopes, catalog, appearance, 0..SOURCE.len()) {
                Ok(highlight) => PreviewPaint {
                    background: catalog.theme_background(appearance),
                    runs: highlight
                        .spans
                        .into_iter()
                        .map(|span| Run {
                            text: SOURCE[span.range].to_owned(),
                            style: span.style,
                        })
                        .collect(),
                    diagnostic: highlight.diagnostic,
                },
                Err(error) => PreviewPaint {
                    diagnostic: Some(error.to_string()),
                    ..Default::default()
                },
            }
        })
    }

    fn failure(&self, error: String) -> [PreviewPaint; 2] {
        std::array::from_fn(|_| PreviewPaint {
            diagnostic: Some(error.clone()),
            ..Default::default()
        })
    }
}

#[cfg(test)]
mod tests;
