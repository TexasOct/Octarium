# UI module hierarchy refactor

## Goal
Refactor the UI module, whose current `ui.rs` exceeds 5,000 lines and whose `ui` implementation hierarchy is unclear, into a layered, maintainable module tree with reusable shared components. Provide a target tree diagram and conventions for future UI changes.

## Background
The project is a Rust application using GPUI. The user's requested outcome is a clear hierarchical decomposition, reusable shared UI components, and easier maintenance. Repository inspection is needed to map the existing module and identify coupling before deciding the final target structure.

## Requirements
- Inspect the current UI module, its callers, and existing UI conventions before finalizing module boundaries.
- Define a multi-level Rust module structure covering shell/app wiring, workspace, sessions, appearance settings, shared components, and test support, grounded in actual UI responsibilities.
- Include `src/ui.rs` (6,447 lines), `session_controller.rs` (~7,721 lines), and `session_panel.rs` (~3,559 lines) in the decomposition, splitting all large implementation files into cohesive submodules while preserving behavior.
- Establish conventions for module ownership, visibility, shared-component placement, dependency direction, and file sizing/cohesion. Keep `crate::ui::open_app(cx)` as the stable public entry point.
- Include the final target tree diagram in both the architecture/design material and the durable UI module guideline.

## Acceptance criteria
- The target tree in the design and `.trellis/spec/backend/ui-module-guidelines.md` matches the implemented module paths and explains each responsibility, including evidence-based child modules.
- The plan maps the large existing UI implementation and oversized child modules into proposed modules with repository evidence.
- Shared component reuse and dependency direction are specified, with components remaining private to `ui`; only controls with real consumers across multiple feature areas live in the shared components module.
- The migration plan includes behavior-preserving validation steps.
- Tests move alongside extracted modules where practical; integration-level shell tests remain at the shell boundary. User approves the final planning summary before implementation begins.

## Out of scope
- Changing UI behavior or visual design except where required to preserve behavior during structural extraction.
- Refactoring non-UI modules unless the UI boundary requires a documented interface adjustment.

## Decisions
- Scope includes decomposing `ui.rs` and oversized session implementation files, not only the root file.
- Shared components remain private to `ui` unless repository evidence shows a genuine consumer outside that boundary.
- Move tests alongside extracted modules where practical; retain shell-level integration tests at the shell boundary.
- Add a durable `.trellis/spec/backend/ui-module-guidelines.md` and index it from the backend spec index.
- Preserve `crate::ui::open_app(cx)` and existing UI behavior.

## Open questions
- None.
