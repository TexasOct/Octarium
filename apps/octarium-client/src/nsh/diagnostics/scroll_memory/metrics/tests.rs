use super::*;
use crate::nsh::diagnostics::scroll_memory::fixture;

#[test]
fn samples_share_the_pre_fixture_start_clock() {
    let started = Instant::now() - std::time::Duration::from_millis(50);
    let mut metrics = Metrics::new(
        fixture::build(1).unwrap().stats,
        ProjectedCounts::default(),
        started,
    );
    let mut output = Vec::new();
    metrics
        .write_sample(
            &mut output,
            "sample",
            Phase::Startup,
            0,
            MemorySample::Unavailable {
                reason: MemoryUnavailable::UnsupportedPlatform,
            },
        )
        .unwrap();
    let record: serde_json::Value = serde_json::from_slice(&output).unwrap();
    assert!(record["elapsed_micros"].as_u64().unwrap() >= 50_000);
    assert_eq!(metrics.started, started);
}

#[test]
fn projection_counts_only_estimates_and_includes_children() {
    let fixture = fixture::build(4).unwrap();
    let rows = octarium_ui_message::transcripts::Transcripts::default()
        .project(&fixture.service, &fixture.snapshot);
    let counts = projected_counts(&rows);
    let groups = rows.iter().filter(|row| row.group).collect::<Vec<_>>();
    assert_eq!(
        rows.len() - groups.len() + groups.iter().map(|row| row.children.len()).sum::<usize>(),
        4,
        "group headers are additional to the four source messages"
    );
    assert_eq!(counts.rows, 4 + groups.len());
    assert!(counts.sections >= 4);
    assert!(counts.text_bytes_estimate >= fixture.stats.source_text_bytes);

    // Native records are immutable. Exercise recursive accounting with a real
    // projected action chain, rather than editing a published row behind its Arc.
    use octarium_domain::{
        ActivityState, TimelineItem,
        session::message::{ContentBlock, MessageRole, NormalizedMessage},
    };
    use octarium_ui_message::{
        groups::ActivityGroups, input::TranscriptRead, locale::SessionLocale,
        presentation::Presentation, rows,
    };
    let mut source = fixture::build(1).unwrap();
    source.snapshot.conversation.timeline = (1..=2)
        .map(|key| {
            let mut result = NormalizedMessage::new(
                MessageRole::ToolResult,
                vec![ContentBlock::Text(format!("exact child output {key}"))],
                serde_json::json!({}),
            );
            result.tool_call_id = Some(format!("synthetic-tool-{key}"));
            result.tool_name = Some("read".into());
            result.state = Some(ActivityState::Succeeded);
            TimelineItem::Message(result)
        })
        .collect();
    source.snapshot.conversation.timeline_sequences = vec![Some(1), Some(2)];
    let mut presentation = Presentation::default();
    presentation.update_read(TranscriptRead::from_snapshot(&source.snapshot), |_, _| true);
    let canonical = &presentation.rows;
    let locale = SessionLocale::new(Default::default());
    let mut flat = ActivityGroups::default();
    flat.rows = canonical.clone();
    let flat = rows::project(1, &flat, &locale, None);
    let mut grouped = ActivityGroups::default();
    grouped.rebuild(canonical, |_| false);
    let nested = rows::project(1, &grouped, &locale, None);
    assert_eq!(nested.len(), 1);
    let header = &nested[0];
    assert!(header.group);
    assert_eq!(header.children.len(), 2);
    assert!(header.sections.is_empty());
    assert_eq!(
        header.children, flat,
        "grouping preserves exact child IDs/text"
    );
    let mut expected = projected_counts(&flat);
    assert_eq!(expected.rows, 2);
    assert_eq!(expected.sections, 2);
    assert!(expected.text_bytes_estimate >= "exact child output 1exact child output 2".len());
    expected.rows += 1;
    expected.text_bytes_estimate += header.title.len()
        + header.status.len()
        + header.activity_status.len()
        + header.summary.len()
        + header.accessibility_label.len();
    assert_eq!(projected_counts(&nested), expected);
}

struct CountingWriter {
    bytes: usize,
    newlines: usize,
}
impl Write for CountingWriter {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.bytes += bytes.len();
        self.newlines += bytes.iter().filter(|byte| **byte == b'\n').count();
        Ok(bytes.len())
    }
    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn metrics_stream_without_retaining_trace_or_content() {
    let fixture = fixture::build(1).unwrap();
    let mut metrics = Metrics::new(fixture.stats, ProjectedCounts::default(), Instant::now());
    let owner_size = std::mem::size_of_val(&metrics);
    let mut writer = CountingWriter {
        bytes: 0,
        newlines: 0,
    };
    let memory = MemorySample::Unavailable {
        reason: MemoryUnavailable::UnsupportedPlatform,
    };
    for cycle in 0..10_000 {
        metrics.command();
        metrics.matched_observation();
        metrics
            .write_sample(&mut writer, "sample", Phase::Measured, cycle, memory)
            .unwrap();
    }
    assert_eq!(std::mem::size_of_val(&metrics), owner_size);
    assert!(owner_size < 512);
    assert_eq!(metrics.samples, 10_000);
    assert_eq!(metrics.native_scroll_commands, 10_000);
    assert_eq!(metrics.matched_scroll_observations, 10_000);
    assert_eq!(metrics.available_memory_samples, 0);
    assert_eq!(writer.newlines, 10_000);
    assert!(writer.bytes < 20_000_000);
    let mut line = Vec::new();
    metrics
        .write_sample(&mut line, "summary", Phase::Finished, 0, memory)
        .unwrap();
    let serialized = std::str::from_utf8(&line).unwrap();
    assert!(!serialized.contains("Synthetic user message"));
    assert!(!serialized.contains("scroll-memory-s1-entry"));
    assert!(!serialized.contains("workspace_root"));
    assert!(!serialized.contains("source_entry_id\""));
    let record: serde_json::Value = serde_json::from_slice(&line).unwrap();
    assert_eq!(record["event"], "summary");
    assert_eq!(record["memory"]["status"], "unavailable");
    assert!(record["min_current_physical_footprint_bytes"].is_null());
    assert!(
        record["limitations"]
            .as_str()
            .unwrap()
            .contains("not live native counts")
    );
}

#[test]
fn memory_extrema_ignore_unavailable_and_report_current_not_peak() {
    let mut metrics = Metrics::new(
        fixture::build(1).unwrap().stats,
        ProjectedCounts::default(),
        Instant::now(),
    );
    let mut output = io::sink();
    for bytes in [30, 10, 20] {
        metrics
            .write_sample(
                &mut output,
                "sample",
                Phase::Warmup,
                0,
                MemorySample::Available {
                    current_physical_footprint_bytes: bytes,
                    current_resident_bytes: bytes + 5,
                },
            )
            .unwrap();
    }
    let unavailable = MemorySample::Unavailable {
        reason: MemoryUnavailable::OsError { code: Some(1) },
    };
    let mut line = Vec::new();
    metrics
        .write_sample(&mut line, "sample", Phase::Startup, 0, unavailable)
        .unwrap();
    assert_eq!(metrics.available_memory_samples, 3);
    assert_eq!(metrics.min_current_physical_footprint_bytes, Some(10));
    assert_eq!(metrics.max_current_physical_footprint_bytes, Some(30));
    let record: serde_json::Value = serde_json::from_slice(&line).unwrap();
    assert_eq!(record["memory"]["reason"]["kind"], "os_error");
    assert_eq!(record["memory"]["reason"]["code"], 1);
    assert!(!std::str::from_utf8(&line).unwrap().contains("peak"));
}

#[test]
fn memory_sample_is_current_or_explicitly_unavailable() {
    match sample_memory() {
        MemorySample::Available {
            current_physical_footprint_bytes,
            current_resident_bytes,
        } => {
            assert!(std::env::consts::OS == "macos");
            assert!(current_physical_footprint_bytes > 0);
            assert!(current_resident_bytes > 0);
        }
        MemorySample::Unavailable {
            reason: MemoryUnavailable::OsError { code },
        } => {
            assert!(std::env::consts::OS == "macos");
            assert!(code.is_some_and(|code| code != 0));
        }
        MemorySample::Unavailable {
            reason: MemoryUnavailable::UnsupportedPlatform,
        } => {
            assert!(std::env::consts::OS != "macos");
        }
    }
}

#[test]
fn output_failures_are_not_silenced() {
    struct FailingWriter;
    impl Write for FailingWriter {
        fn write(&mut self, _: &[u8]) -> io::Result<usize> {
            Err(io::Error::new(
                io::ErrorKind::BrokenPipe,
                "test pipe closed",
            ))
        }
        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }
    let mut metrics = Metrics::new(
        fixture::build(1).unwrap().stats,
        ProjectedCounts::default(),
        Instant::now(),
    );
    assert!(
        metrics
            .write_sample(
                &mut FailingWriter,
                "sample",
                Phase::Startup,
                0,
                sample_memory()
            )
            .is_err()
    );
}
