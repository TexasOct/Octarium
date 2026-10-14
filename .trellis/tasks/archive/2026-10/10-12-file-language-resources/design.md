# Language and highlight-resource design

Ready for final planning review. Shared design: [parent](../../../10-12-file-preview-git/design.md).

## Boundaries

UI owns an application-global validated resource registry and the GPUI `InputHighlighter` adapter. Keep public editor/theme helpers narrow; parser states, dependency linking, import paths and scope mappings are private. Neutral preferences contain light/dark theme IDs and canonical per-file language overrides.

Use researched Syntect 5.3.0 APIs; confirm actual selected grammar compatibility and licenses before pinning dependencies. Keep GPUI Kit/Base at the existing registry boundary. Imported resources are definition/theme files, not arbitrary application plugins.

## Reload contract

Build a complete candidate syntax set and independent theme registry off the render path. Verify included grammars and references before atomic adoption. Assign syntax/theme revisions; failed candidates leave old accepted state intact. Detect file changes with a coalesced local resource scan and provide explicit Reload for recovery.

Resource replacement refreshes retained editor adapters without `set_value` or entity reconstruction. Maintain line parser checkpoints and scope ranges independent of selected theme. Byte offsets are aligned with the exact UTF-8 rope source. Adopt asynchronous results only for the same canonical file, edit revision and resource generation.

## Presentation and persistence

Settings exposes installed languages/themes, import/reload and resource errors. First-language detection preserves existing editing behavior; manual overrides reselect the retained adapter. Light/dark theme selections use the shared preference writer without overwriting workspace snapshots. Current Material UI colors remain owned by application appearance; syntax styles use selected theme data.

## Verification boundary

Use actual external-format fixtures and retained GPUI editor controls. Test comments/strings, multiline constructs, Unicode, embedded code where definitions support it, rule dependency failures, hot reload, theme change, undo and focus. Metadata names or adapter construction alone do not establish painted highlighter acceptance.
