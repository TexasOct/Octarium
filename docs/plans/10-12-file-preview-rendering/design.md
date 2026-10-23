# Retained file-preview design

Implementation has started with the retained Markdown source / preview path; the renderer, resource policy and persistence work below remains planned. Current evidence and remaining acceptance are tracked in [PRD](prd.md). Shared design: [parent](../10-12-file-preview-git/design.md).

## Draft and document ownership

`FileEditorResource` remains the only editable draft owner. View mode is presentation state, not a second buffer. Capture exact source and edit revision for each job; retain editor identity when rendering Preview. Mode restoration uses neutral workspace/file preferences separate from draft content writes.

Extract an application UI document adapter from current session-private Markdown with an explicit policy for each owner. Files permits contained local images and Mermaid; sessions keeps current literal/source/selection contracts. Preserve maintained AST/chunk/identity code rather than creating a parallel handwritten Markdown parser.

## Renderer boundary

Use `mermaid-rs-renderer`, researched at 0.3.1, with strict diagnostics. First accepted families are flowchart, sequence, class, state and ER. Render offline on background workers; SVG output can pass through the documented PNG/resvg feature into application-owned cache data and existing GPUI image presentation. Verify exact writer, scale and fonts before mounting all previews; do not assume direct GPUI SVG support or newer Scene APIs.

Markdown fence source uses the original AST/source span. Local images resolve through contained workspace file APIs off the UI thread. Relative links share the existing validated file host; preview never reads arbitrary disk paths during paint.

## Result and cache contract

Key results by canonical file, source revision, render/policy generation, theme, display scale and local-resource versions. Cancel/coalesce repeated work and reject late completions after edits, file/workspace changes or resource replacement. Stable frames reuse parsed/layout/raster caches. A current error leaves source editable; any retained successful image is explicitly stale.

## Restoration

Source is the absent-field/first-open default. Persist each file's chosen mode through existing neutral preference/snapshot ownership; tolerate missing files and unavailable preview support with a Source fallback. Never call `set_value` merely to switch/restore a mode.

## Verification

Render actual fixtures with CJK/Unicode and long labels in both appearances. Verify contained images, link activation, old-job rejection and mode persistence. Run existing Markdown/Copy/chunk/stream-file-opening controls unchanged; source-only diagnostic output does not pass Mermaid acceptance.
