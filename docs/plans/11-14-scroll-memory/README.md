# Scroll and retained-reader memory

**Status: proposal; analysis completed, optimization not implemented or accepted.**

Requested scope: analyze memory associated with current scrolling, disclosure,
streaming updates, images and retained navigation, then propose an optimization
sequence. No business source, dependencies or running application state was
changed for this analysis.

- [Analysis and optimization design](design.md)
- [Observed evidence and its limits](records.md)
- [Implementation and acceptance gates](implement.md)
- [Expected file changes and scope accounting](files.md)

The analysis targets the current NSH working tree, not the retired GPUI reader.
Live process measurements and source inspection are separate evidence: the
running release binaries are not proven to match the inspected working tree.
The proposal preserves source fidelity, explicit delivery, authority fences,
IME and retained-operation custody. Cache eviction must not become session close.
