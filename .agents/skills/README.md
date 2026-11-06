# GPUI Kit skills for Octarium

This repository vendors the two official [GPUI Kit skills](https://github.com/longbridge/gpui-kit/tree/v0.7.0/skills)
from Longbridge, matching Octarium's locked `gpui-kit` version:

| Skill | Use when |
| --- | --- |
| [gpui-kit](gpui-kit/SKILL.md) | Choosing components, managing entities/state/focus, wiring actions and overlays, or writing UI integration tests. |
| [gpui-kit-design-guides](gpui-kit-design-guides/SKILL.md) | Designing or reviewing desktop layout, theme tokens, interaction states, overlays, and interface copy. |

## Provenance

- Upstream: <https://github.com/longbridge/gpui-kit>
- Tag: `v0.7.0`
- Commit: `0c830f4d257e69fdd17200650533ab4ca9a40cc0`
- Copied directories: `skills/gpui-kit/` and `skills/gpui-kit-design-guides/`, including all references.
- Local modifications: five Markdown link targets in `references/coding-guides.md`,
  `references/usage.md`, and the design skill's `references/design-guides.md` are
  adjusted for standalone use. Cross-skill references point to the bundled sibling
  skill; Getting Started and the bootstrap example point to the pinned upstream
  commit. All other upstream content is unchanged.
- Upstream license notices: [Apache-2.0](LICENSE-APACHE) and the additional
  [documentation license notice](LICENSE-DOCS.md), retained unchanged. The latter
  describes the scope of the upstream CC BY 4.0 offer; it does not relicense all files.

When updating GPUI Kit, review and update both skill directories from the same
upstream revision, preserve the license notices, and record the new tag and commit
here. Verify examples against the resolved dependency source and current Octarium
code before applying them.

## Project usage

Pi discovers project `.agents/skills/` directories by default. The local
`.pi/pi-lean` launcher disables automatic skill discovery, so it also explicitly
loads these two repository paths. That launcher remains an ignored local file;
its configuration is not distributed by Git. Other launchers using `--no-skills`
must explicitly pass both `SKILL.md` paths with `--skill`.

In Pi, run `/reload` after adding the skills, or start a new session. To request a
skill explicitly, use `/skill:gpui-kit` or `/skill:gpui-kit-design-guides`.

Use the official skills for toolkit behavior and desktop design guidance. Use
Octarium's [documentation entry point](../../docs/README.md) for the relevant
application contract, and inspect current source for component ownership and
lifecycle behavior. Existing Octarium boundaries and user requirements govern
application changes; importing these guides does not request an architecture
migration or a visual redesign.

Reuse Octarium's shared controls and retained state patterns before adding another
implementation. Follow the relevant package checks in the [README](../../README.md).
Headless UI integration tests provide state, focus, and layout evidence; native
window interactions still need native verification when affected.
