//! Bounded P0 observations. Projection byte counts are UTF-8 estimates, not
//! live native views, allocator residency, owner counts, or memory attribution.
use std::{
    io::{self, Write},
    time::Instant,
};

use octarium_ui_message::rows::TranscriptRow;
use serde::Serialize;

use super::fixture::FixtureStats;

const LIMITATIONS: &str = "S1 only; source/projected bytes are UTF-8 estimates, not live native counts or allocated memory; process memory includes framework/allocator caches; post-request matching events are observations, not command-application ACKs or frame/render completion";

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize)]
pub(super) struct ProjectedCounts {
    pub rows: usize,
    pub sections: usize,
    pub text_bytes_estimate: usize,
}

/// Includes child rows and section text/labels/formatted/context strings;
/// excludes images, allocation capacities, shared-owner identity and native views.
pub(super) fn projected_counts(rows: &[TranscriptRow]) -> ProjectedCounts {
    fn count(rows: &[TranscriptRow], counts: &mut ProjectedCounts) {
        for row in rows {
            counts.rows += 1;
            counts.sections += row.sections.len();
            counts.text_bytes_estimate += row.title.len()
                + row.status.len()
                + row.activity_status.len()
                + row.summary.len()
                + row.accessibility_label.len();
            for section in &row.sections {
                counts.text_bytes_estimate += section.label.len()
                    + section.text.len()
                    + section.formatted.as_ref().map_or(0, |text| text.len())
                    + section
                        .markdown_context
                        .as_ref()
                        .map_or(0, |text| text.len());
            }
            count(&row.children, counts);
        }
    }
    let mut counts = ProjectedCounts::default();
    count(rows, &mut counts);
    counts
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Phase {
    Startup,
    Warmup,
    Measured,
    Finished,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub(super) enum MemorySample {
    Available {
        current_physical_footprint_bytes: u64,
        current_resident_bytes: u64,
    },
    Unavailable {
        reason: MemoryUnavailable,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub(super) enum MemoryUnavailable {
    #[cfg(any(not(target_os = "macos"), test))]
    UnsupportedPlatform,
    OsError {
        code: Option<i32>,
    },
}

/// Current process values, not getrusage's lifetime peak. libproc v0 fields
/// and ABI are from locked libc 0.2.189 and the installed macOS SDK resource.h.
pub(super) fn sample_memory() -> MemorySample {
    #[cfg(target_os = "macos")]
    {
        let mut usage = std::mem::MaybeUninit::<libc::rusage_info_v0>::zeroed();
        // SAFETY: RUSAGE_INFO_V0 writes one rusage_info_v0 into the supplied
        // suitably aligned buffer. libproc's rusage_info_t* is an opaque buffer
        // parameter (not a pointer to an allocated pointer). Only read on success.
        let result = unsafe {
            libc::proc_pid_rusage(
                libc::getpid(),
                libc::RUSAGE_INFO_V0,
                usage.as_mut_ptr().cast::<libc::rusage_info_t>(),
            )
        };
        if result == 0 {
            // SAFETY: successful libproc call initialized the requested v0 struct.
            let usage = unsafe { usage.assume_init() };
            MemorySample::Available {
                current_physical_footprint_bytes: usage.ri_phys_footprint,
                current_resident_bytes: usage.ri_resident_size,
            }
        } else {
            MemorySample::Unavailable {
                reason: MemoryUnavailable::OsError {
                    code: io::Error::last_os_error().raw_os_error(),
                },
            }
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        MemorySample::Unavailable {
            reason: MemoryUnavailable::UnsupportedPlatform,
        }
    }
}

/// Constant-size counters/aggregates only; each record is immediately streamed.
/// No bodies, paths, identifiers, or retained per-cycle samples enter this owner.
pub(super) struct Metrics {
    started: Instant,
    fixture: FixtureStats,
    projected: ProjectedCounts,
    native_scroll_commands: u64,
    matched_scroll_observations: u64,
    samples: u64,
    available_memory_samples: u64,
    min_current_physical_footprint_bytes: Option<u64>,
    max_current_physical_footprint_bytes: Option<u64>,
}

#[derive(Serialize)]
struct Record {
    schema: &'static str,
    event: &'static str,
    elapsed_micros: u128,
    phase: Phase,
    cycle: usize,
    fixture: FixtureStats,
    projected: ProjectedCounts,
    native_scroll_commands: u64,
    matched_scroll_observations: u64,
    samples: u64,
    available_memory_samples: u64,
    memory: MemorySample,
    min_current_physical_footprint_bytes: Option<u64>,
    max_current_physical_footprint_bytes: Option<u64>,
    limitations: &'static str,
}

impl Metrics {
    pub(super) fn new(fixture: FixtureStats, projected: ProjectedCounts, started: Instant) -> Self {
        Self {
            started,
            fixture,
            projected,
            native_scroll_commands: 0,
            matched_scroll_observations: 0,
            samples: 0,
            available_memory_samples: 0,
            min_current_physical_footprint_bytes: None,
            max_current_physical_footprint_bytes: None,
        }
    }

    pub(super) fn command(&mut self) {
        self.native_scroll_commands = self.native_scroll_commands.saturating_add(1);
    }

    pub(super) fn matched_observation(&mut self) {
        self.matched_scroll_observations = self.matched_scroll_observations.saturating_add(1);
    }

    pub(super) fn sample(&mut self, phase: Phase, cycle: usize) -> io::Result<()> {
        self.write_sample(
            &mut io::stdout().lock(),
            "sample",
            phase,
            cycle,
            sample_memory(),
        )
    }

    /// Final observation plus constant-space extrema/counters, not a slope,
    /// leak diagnosis, measured-only statistic or frame-time distribution.
    pub(super) fn summary(&mut self) -> io::Result<()> {
        self.write_sample(
            &mut io::stdout().lock(),
            "summary",
            Phase::Finished,
            0,
            sample_memory(),
        )
    }

    fn write_sample(
        &mut self,
        writer: &mut impl Write,
        event: &'static str,
        phase: Phase,
        cycle: usize,
        memory: MemorySample,
    ) -> io::Result<()> {
        self.samples = self.samples.saturating_add(1);
        if let MemorySample::Available {
            current_physical_footprint_bytes: bytes,
            ..
        } = memory
        {
            self.available_memory_samples = self.available_memory_samples.saturating_add(1);
            self.min_current_physical_footprint_bytes = Some(
                self.min_current_physical_footprint_bytes
                    .map_or(bytes, |old| old.min(bytes)),
            );
            self.max_current_physical_footprint_bytes = Some(
                self.max_current_physical_footprint_bytes
                    .map_or(bytes, |old| old.max(bytes)),
            );
        }
        let record = Record {
            schema: "octarium-scroll-memory-s1-v1",
            event,
            elapsed_micros: self.started.elapsed().as_micros(),
            phase,
            cycle,
            fixture: self.fixture,
            projected: self.projected,
            native_scroll_commands: self.native_scroll_commands,
            matched_scroll_observations: self.matched_scroll_observations,
            samples: self.samples,
            available_memory_samples: self.available_memory_samples,
            memory,
            min_current_physical_footprint_bytes: self.min_current_physical_footprint_bytes,
            max_current_physical_footprint_bytes: self.max_current_physical_footprint_bytes,
            limitations: LIMITATIONS,
        };
        serde_json::to_writer(&mut *writer, &record).map_err(io::Error::other)?;
        writer.write_all(b"\n")?;
        writer.flush()
    }
}

#[cfg(test)]
mod tests;
