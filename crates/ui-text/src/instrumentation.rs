//! Explicit bootstrap injection, captured by Prepared before paint.
use octarium_logging::{EventSpec, FieldKind, FieldSpec, Level, LogContext, Logger};
pub struct TextDiagnostics(pub(crate) Option<Logger>);
impl gpui_kit::Global for TextDiagnostics {}
pub fn install_logger(logger: Option<Logger>, cx: &mut gpui_kit::App) {
    cx.set_global(TextDiagnostics(logger));
}
pub static PAINT_DEGRADED: EventSpec = EventSpec::new(
    "octarium::ui::performance",
    Level::Warn,
    "ui.text.paint_degraded",
    "Retained text painting degraded",
    &[
        FieldSpec::new("glyph_count", FieldKind::Unsigned),
        FieldSpec::new("emoji_count", FieldKind::Unsigned),
    ],
)
.with_advisory_limit();
pub static INVENTORY: &[&EventSpec] = &[&PAINT_DEGRADED];
pub(crate) fn paint_degraded(logger: Option<&Logger>, glyphs: u64, emoji: u64) {
    if glyphs + emoji > 0
        && let Some(logger) = logger
    {
        logger.emit(&PAINT_DEGRADED, &LogContext::new(), |f| {
            f.unsigned("glyph_count", glyphs);
            f.unsigned("emoji_count", emoji);
        });
    }
}
#[cfg(test)]
mod tests {
    #[test]
    fn inventory_valid() {
        octarium_logging::validate_inventory(super::INVENTORY).unwrap();
    }
}

#[cfg(test)]
mod capture_tests {
    #[test]
    fn absent_and_aggregate_paint_diagnostics() {
        super::paint_degraded(None, 1, 1);
        let root = tempfile::tempdir().unwrap();
        let guard = octarium_logging::start(
            octarium_logging::LoggingOptions::new()
                .with_directory(root.path())
                .unwrap()
                .with_stderr(false),
        )
        .unwrap();
        let logger = guard.logger();
        let directory = logger.directory().unwrap().to_path_buf();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);
        while logger.health().text().written() == 0 {
            assert!(std::time::Instant::now() < deadline);
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        super::paint_degraded(Some(&logger), 0, 0);
        for _ in 0..100 {
            super::paint_degraded(Some(&logger), 2, 1);
        }
        assert_eq!(logger.health().suppressed(), 99);
        assert_eq!(logger.health().invalid_fields(), 0);
        assert!(
            guard
                .shutdown(std::time::Duration::from_millis(500))
                .is_completed()
        );
        let mut count = 0;
        for entry in std::fs::read_dir(directory).unwrap().flatten() {
            let path = entry.path();
            if path.extension().is_some_and(|e| e == "jsonl") {
                let text = std::fs::read_to_string(path).unwrap();
                for line in text.lines() {
                    let value: serde_json::Value = serde_json::from_str(line).unwrap();
                    if value["event"] == "ui.text.paint_degraded" {
                        count += 1;
                        assert_eq!(value["fields"]["glyph_count"], 2);
                        assert_eq!(value["fields"]["emoji_count"], 1);
                    }
                }
            }
        }
        assert_eq!(count, 1);
    }
}
