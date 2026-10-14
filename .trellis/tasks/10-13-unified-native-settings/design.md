# Unified native settings dialog

## Boundary

The gap is presentation: native settings are three unrelated popovers while the
accepted preview uses one dialog with three pages and large live samples.
Keep existing appearance/locale/syntax setters, registry validation and activated
client preference ownership. No Pi command or persisted schema changes are needed.

The native settings shell, its live content, selectors, typed i18n copy and their
production-control tests are one coupled UI seam. Splitting those render owners
would create overlapping AppView/i18n ownership. A single isolated native writer
owns this seam, followed by a fresh review. The parent owns the independent HTML
selector refinement in the live preview and later integration.

## UI and lifecycle

Use the pinned Kit Dialog/WindowExt and current shared controls. Render three
category tabs, a scrollable content area and footer with scoped Reset / Done.
Keep controls reachable when the navigator collapses. Retain dialog state and
selector state; changing theme, locale or syntax resources must refresh the open
content without re-opening or resetting a selection. Resolve strings through
typed MessageId keys. All window-bearing callbacks use the supplied Window and
WeakEntity::update, following the existing callback contract.

Use stock Kit selection behavior with an explicit, small trailing chevron and
reserved trailing padding; popup rows reserve a check-marker column. Size labels
to available width and preserve their full accessible name. Reuse existing
MaterialTokens, type/spacing/shape/sizing owners and gpui-kit-assets icons.

Appearance samples use current effective theme tokens; highlighting samples use
the accepted SyntaxResources/theme selection rather than an invented tokenizer.
Settings writes call existing setters, while actual import/reload calls the
existing resource pipeline. Errors remain visible and do not replace accepted
resources. A preview must never call set_value on a retained file editor to recolor.

## Preservation and integration

The live checkout contains extensive existing work. Create an isolated linked
worktree at the same HEAD, copy the current working source (including untracked
resource files and ignored Trellis context), retain source fingerprints and the
exact live index bytes. The writer produces only a delta against that copied
baseline, with no commit, stage, ref changes or broad formatter pass.

Copy reviewed changes back only where live bytes still match the baseline.
For concurrent drift, apply only owned hunks and revalidate the integrated source.
Native screenshots and tests bind to the source actually run; HTML acceptance
does not establish native visual acceptance.
