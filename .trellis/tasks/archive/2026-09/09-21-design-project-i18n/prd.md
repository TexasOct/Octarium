# Design project internationalization

## Goal

Produce an implementation-ready internationalization design for the current GPUI desktop application. The design must specify how a future implementation will give users a consistent localized interface without changing Pi-owned conversation data, extension content, or workspace files.

## User value

- Use the application chrome, controls, status labels, and recovery messages in a supported language.
- Let locale-sensitive values such as relative time, counts, byte sizes, and dates read naturally in the selected locale.
- Change the interface language without interrupting active Pi sessions or losing GUI state.

## In scope

- Define the locale model, startup resolution, user-facing selector behavior, persistence contract, resource structure, fallback, interpolation, and formatting rules.
- Inventory every current application-owned text surface and identify intentionally verbatim external data.
- Define the live-switching state transition, tests, migration order, risks, and rollback boundaries.
- Produce `design.md`, supporting research, and a follow-up implementation plan.
- Review the completed design package before closing this task.

## Confirmed facts

- The project is a Rust 2024 single-crate native application built with `gpui-kit = "0.6"`.
- Application-owned UI copy is concentrated in `src/app.rs`, while some display labels and errors currently originate in `src/domain.rs`, `src/persistence.rs`, and `src/pi/`.
- Current locale-sensitive output includes relative time, queued-message counts, byte sizes, timeout seconds, runtime states, conversation phases, and activity states.
- Pi messages, tool output, extension-provided text, session names, file names, file contents, and unknown protocol payloads are external data rather than application chrome.
- GUI preferences already use versioned, atomic JSON metadata that is separate from Pi session files.
- Changing presentation state can rerender GPUI views without restarting a Pi RPC process or rebuilding conversation history.
- No application-level i18n API, locale resources, locale preference, or i18n tests exist today.
- The source-snapshot inventory contains 166 string surfaces: 117 application-owned or mixed surfaces and 49 external, protocol, internal, or test-only surfaces. It covers the original modules plus the current Material UI, theme, and Pi activity/history additions.

## Product decisions

- The first release supports `en-US` and `zh-CN`.
- On first launch, the application follows the operating-system locale when it matches a supported locale.
- An explicit user selection overrides the operating-system locale and persists across launches.
- Unsupported or unavailable locales fall back to `en-US`.
- An always-visible compact top toolbar contains a globe-icon language menu.
- The language menu offers `System default`, `English (United States)`, and `简体中文` directly and marks the current selection.
- Choosing `System default` clears the explicit override and immediately resolves the current operating-system locale again.
- Relative time uses seconds, minutes, hours, and days, then switches to an absolute date at seven days.
- Absolute timestamps use month/day/year with a 12-hour clock in `en-US` and year/month/day with a 24-hour clock in `zh-CN`.
- File sizes use binary `B`, `KiB`, `MiB`, and `GiB` units with at most one decimal place.
- Timeout countdowns remain integer seconds so localization does not reduce countdown precision.
- Locale switching preserves the conversation pane's pixel scroll offset, subject to normal clamping when translated content becomes shorter. Preserving the same message as a semantic viewport anchor is out of scope.

## Requirements

### R1. Translation boundary

- Localize all application-owned visible text, including headings, buttons, menu actions, placeholders, tooltips, accessibility labels, empty states, status labels, validation feedback, and recovery messages.
- Keep Pi messages, user and assistant content, tool names and output, extension-provided strings, session names, paths, file content, and raw fallback payloads verbatim.
- Keep protocol and domain state locale-neutral so a language change only affects presentation.
- Preserve dynamic values such as paths, command names, operating-system errors, and Pi error details when they are interpolated into localized application messages.

### R2. Locale behavior

- Support `en-US` and `zh-CN` in the first release, with `en-US` as the stable fallback locale.
- Resolve the startup locale in this order: persisted user choice, compatible operating-system locale, then `en-US`.
- Let the user change the interface locale from the application UI.
- Keep the language menu reachable when either side panel is hidden.
- Let the user restore operating-system locale following after making an explicit choice.
- Apply a locale change to the full open window without restarting active Pi work or discarding drafts, selection, scroll position, or panel state.
- Define scroll-position preservation as reusing the same GPUI pixel offset; do not require semantic message anchoring after translated text reflows.
- Persist an explicit user choice separately from Pi session data.

### R3. Locale-aware formatting

- Format relative time, absolute timestamps, counts, plural forms, byte sizes, and timeout durations according to the selected locale.
- Treat values less than ten seconds old as "just now"; use relative seconds, minutes, hours, and days below seven days; use an absolute local date at seven days or later.
- Use 1024-based byte units, round to the nearest tenth above bytes, and remove a trailing `.0`.
- Keep timeout countdowns in whole seconds and use localized plural forms.
- Avoid building translatable sentences by concatenating translated fragments.
- Support interpolation without treating external values as translation keys.

### R4. Resource quality and resilience

- Use stable semantic message identifiers rather than English source text as identifiers.
- Keep locale resources reviewable and allow missing or invalid translations to fall back without crashing the application.
- Make missing-key behavior observable in development and test builds.
- Ensure longer translations can wrap or truncate according to the existing control's purpose without overlapping adjacent UI.

### R5. Verification and migration

- Cover locale selection, fallback, interpolation, pluralization, formatting, and live switching with focused tests.
- Provide a migration inventory for current application-owned strings and locale-sensitive formatters.
- Treat `research/string-inventory.md` plus `research/string-inventory-addendum.md` as the row-by-row migration baseline for `research/source-snapshot.md`, and re-scan source before follow-up implementation begins if any recorded hash changes.
- Verify that translating the UI does not mutate Pi session JSONL, external content, or workspace preview data.
- Keep the existing quality commands passing: `cargo fmt --check`, `cargo check`, `cargo test`, and `cargo clippy --all-targets -- -D warnings`.

## Out of scope

- Modifying product code, Cargo dependencies, locale resources, or runtime behavior in this design task.
- Delivering a working language selector or translated interface. That work requires a separate implementation task after this design is approved.
- Translating historical or streamed Pi conversation content.
- Translating extension-owned titles, prompts, choices, notifications, or widget content.
- Translating file names, paths, source files, tool output, or raw unknown payloads.
- Machine translation, remote translation delivery, or an in-app translation editor.
- Right-to-left layout support unless the first-release locale decision requires it.
- Semantic message anchoring or independent per-session scroll restoration.

## Acceptance Criteria

- [ ] The first-release locale set, fallback locale, startup resolution order, and language-switching behavior are explicit.
- [ ] The selector location, options, selected state, and `System default` reset behavior are explicit.
- [ ] Every current application-owned text surface is assigned to the translation boundary or documented as intentionally verbatim external data.
- [ ] Locale-sensitive time, count, plural, byte-size, and duration formatting has exact designed behavior and planned test coverage.
- [ ] The design explains how switching locale rerenders the open UI without restarting Pi runtimes or losing transient GUI state.
- [ ] The scroll contract names the GPUI state object, pixel-offset semantics, legal clamping behavior, and automated verification path.
- [ ] The persistence design stores an explicit locale choice in GUI-owned metadata without modifying Pi session files.
- [ ] The resource design makes missing or malformed locale data fall back predictably without crashing the application.
- [ ] The design defines resource ownership, message identifiers, interpolation, formatting, fallback, persistence, and migration boundaries.
- [ ] The implementation plan names the affected modules, ordered migration steps, tests, validation commands, and rollback points.
- [ ] No product source file or dependency is modified as part of this design task.
- [ ] The user reviews the completed planning summary before implementation starts.

## Notes

- This is a complex task. Planning requires `design.md` and `implement.md` before implementation can start.
- `implement.md` is a handoff artifact for a separate follow-up implementation task. It does not authorize product-code changes in this task.
