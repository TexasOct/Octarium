# Native Mermaid candidate

Date: 2026-10-12. Status: primary-source research; native compatibility and the five-family set approved during requirements discovery. No package installed and no rendering acceptance.

## Sources

- Repository: <https://github.com/1jehuang/mermaid-rs-renderer>
- Version-specific library documentation: <https://docs.rs/mermaid-rs-renderer/0.3.1/mermaid_rs_renderer/>
- Official Mermaid integration, for comparison: <https://mermaid.js.org/config/usage.html>

The guessed raw `main/README.md` URL returned 404. The repository page and fixed-version docs were read successfully. Do not treat the failed raw fetch as source evidence.

## Existing implementation

`mermaid-rs-renderer` describes a native Rust parser / renderer that generates SVG without a browser or Node.js. The version-specific example exposes `render` and `render_with_options`, returning a result that can be used for SVG output. The docs describe custom themes and layout configuration.

The inspected 0.3.1 docs list flowcharts, sequence, class, state, ER, pie, XY, quadrant, gantt, timeline, journey, mindmap and Git graph. The repository page lists additional families, but those must not be claimed for a pinned library version without selected-version evidence.

## Material compatibility limit

The repository warns that it is under active early development and output quality may not match `mermaid-cli` in all cases. This candidate cannot establish official Mermaid syntax / layout parity from its diagram-family count or benchmark claims.

The user approved using a native renderer with explicit supported diagrams and diagnostic fallback. Official Mermaid complete parity is outside the accepted first release.

## Recommended first acceptance set

Flowchart, sequence, class, state and ER diagrams, as standalone files and Markdown fences, in both appearances. Include Unicode labels, long labels, node / edge formatting and current-draft errors. Unsupported inputs must expose the original source and diagnostic rather than silently show an incomplete diagram.

The user approved this first acceptance set. Additional families are exposed after their selected-version behavior is verified.

## Integration still to verify

- SVG consumption through an existing GPUI image / raster path with actual text and label fidelity.
- Current-source errors, theme configuration and sizing from the selected version.
- Background render cost, cancellation / stale-result rejection and cache invalidation.
- Compatibility of the chosen renderer dependency with the locked Cargo workspace and target platforms.
- Resource/font packaging and offline behavior.

The exact version's re-export resolves PNG output to `render::write_output_png`: <https://docs.rs/mermaid-rs-renderer/0.3.1/mermaid_rs_renderer/render/fn.write_output_png.html>. The guessed root-level function URL returned 404 before following this real link. Strict parsing entry: <https://docs.rs/mermaid-rs-renderer/0.3.1/mermaid_rs_renderer/fn.render_strict.html>.

No claimed upstream benchmark is used as a Octarium performance receipt.
