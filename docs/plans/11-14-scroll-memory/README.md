# Scroll and retained-reader memory

**Status: P0 isolated measurement tooling implemented; full baseline acceptance
remains open. P1 now includes unchanged-child projection reuse and a narrow
retained-host model, immutable row/text-request sharing and lazy Copy. Composer
tracked narrow reads and conservative terminal run/draw-local reuse are also
implemented. P1 as a whole, P2–P4 and native A/B acceptance remain open.**

Requested scope: analyze memory associated with current scrolling, disclosure,
streaming updates, images and retained navigation, then propose an optimization
sequence. The original analysis was read-only. The subsequent P0 implementation
adds a provider-free synthetic reader diagnostic, compiled by default but only
activated by `--scroll-memory`; normal application startup is unchanged.

- [Windowed subscriptions and main IM-style history: implementation and limits](windowed-history.md)
- [Service history pages: asynchronous query, transport, bounds and verification](service-history-pages.md)
- [Agent-neutral paging port, Pi adapter and native file validation](pi-history-pages.md)
- [Session history: bounded recent windows, older-page loading and cache eviction proposal](session-history-window.md)
- [Protocol-5 binary Chunk implementation, production-codec benchmark and validation](binary-chunks.md)
- [Chunk numeric-array encoding cost evaluation and protocol migration gates](chunk-cost-evaluation.md)
- [Cold reading admission, native placement and independent P0 observation](cold-reading-surfaces.md)
- [Long-run response degradation: current CPU hotspots, scaling and transport amplification](long-run-latency.md)
- [Main-memory modification plan: accounting, demand, disposal, windowing and budgets](main-memory-plan.md)
- [Reading update amplification fix and fresh live-memory snapshot](reading-updates.md)
- [Terminal memory first tranche, capacity limits and isolated measurement gates](terminal-memory.md)
- [Terminal input queue pressure, capacity experiment and repair priorities](terminal-queue-pressure.md)
- [Terminal renderer alternatives and menu hit-testing research](research/terminal-renderer-alternatives.md)
- [Terminal protocol research: Paseo relay and bounded input lanes](research/terminal-protocol-paseo.md)
- [Shared-resource inventory and first four adaptations](shared-resources.md)
- [I18n resource ownership, tree dispatch and migration scope](i18n-assessment.md)
- [Three-lane implementation, independent reviews and integration results](integration.md)
- [P0/P1 implementation, commands, results and remaining blockers](progress.md)
- [Analysis and optimization design](design.md)
- [Generic scroll module and dual-host delivery](generalization.md)
- [First-mount engine CPU attribution](engine-attribution.md)
- [Latest symbolicated UI evaluation and three hot paths](latest-evaluation.md)
- [Earlier running UI evaluation and roadmap priorities](live-evaluation.md)
- [Observed evidence and its limits](records.md)
- [Implementation and acceptance gates](implement.md)
- [Expected file changes and scope accounting](files.md)

Final optimization must be reusable beyond messages and support both current
NSH hosts (AppKit and GPUI). They share the reader and diagnostic algorithm;
platform startup/quit are adapted and acceptance stays separate. The generic
geometry module and second consumer remain future implementation gates.

The analysis targets the current NSH working tree, not the retired GPUI reader.
Live process measurements and source inspection are separate evidence: the
running release binaries are not proven to match the inspected working tree.
The proposal preserves source fidelity, explicit delivery, authority fences,
IME and retained-operation custody. Cache eviction must not become session close.
