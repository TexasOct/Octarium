# Component foundations before production migration

The current UI repeats pane tabs, icon-button configuration, image preview frames, and setting-trigger focus plumbing. Extension and composer bindings also retain cohesive state across several SessionPanel methods. The delivery introduces those contracts while preserving the existing production paths for subsequent comparison.

## Ownership

| Foundation | Owner | Existing evidence | Preserved policy |
| --- | --- | --- | --- |
| Pane tabs / header | `ui/components/pane_tabs.rs` | FilesSurface and Subagents sidebar | Feature activation, visible count, IDs, Dock drag/drop remain with callers |
| Icon action | Additive helper in `ui/components/controls.rs` | Shell, Workspace, Files, Subagents | Return the existing Kit Button; callers retain size overrides, disabled state, callbacks |
| Image tile | `sessions/panel/image_tile.rs` | User gallery and information thumbnail | Existing decoded image identities, distinct geometry and ObjectFit, viewer callback |
| Setting trigger | `sessions/panel/setting_trigger.rs` | Model and Thinking controls | List/menu content, cancellation and close policy, availability remain with callers |
| Extension binding | `sessions/panel/extension_binding.rs` | Request-scoped Input/Editor drafts and answer correlation | Backend admission and expiry remain authoritative |
| Draft binding | `sessions/panel/draft_binding.rs` | Prompt/Steer/FollowUp editor synchronization | Domain owns draft payloads; submission/images/refusal orchestration remains with the panel |

Public crate entry points, Cargo dependencies, locales, domain wire data, backend requests, and existing SessionPanel fields remain unchanged. New panel modules are siblings of the current renderers; the shared component root and panel root are edited only by the parent integrator.

## Staged registration

The user authorized foundations before consumer migration. Registered private implementations may therefore have narrowly scoped, documented `allow(dead_code)` attributes until the migration gate. Do not suppress other warnings, add fake production consumers, relax architecture guards, or expose nested UI paths as public crate interfaces.

Match the existing GPUI Kit 0.7.0 source and theme tokens. Avoid a configuration bag that makes callers understand as much as the original implementation. Prefer explicit thumbnail/gallery modes and caller-owned popover cancellation over implicit behavior switches.

## Preservation and isolation

This is a multi-seam implementation: each foundation has an independent contract and test surface. Each writer receives a detached worktree populated from a frozen copy of the current working source, including existing dirty inputs. No worker may edit the primary checkout, commit, stage, reset, or spawn more agents.

The parent captures the primary index, staged and unstaged patches, and target-file before-images outside the repository. Integration imports only the leased delivery files, after comparing their baselines with live source. Registration and review follow complete durable handoffs.

## Validation limits

Writers format their owned files and provide test definitions and handoffs. Combined compilation and execution run serially after registration, with one Cargo target owner. Virtual component fixtures establish their own rendering and input contracts; they do not establish migration parity in production call sites or native compositor output.

## Production adoption after confirmation

The user has authorized replacement. Remove repeated presentation recipes from
Files/Subagents headers, matching icon controls, image thumbnails/galleries and
Model/Thinking trigger wrappers. Feature callers keep IDs, labels, activation,
surface treatment, menu cancellation and focus restoration.

Replace the six raw SessionPanel binding fields with ExtensionBinding and
DraftBinding. The panel retains the input entities, resource observer and sinks.
Attachments obtain their slot from DraftBinding. Domain replace_if_matches and
restore_payload still govern text/image payloads; binding acceptance only decides
whether the matching visible editor may clear. Extension Input/Editor drafts
restore independently as already accepted by the foundation contract.

Six isolated migration writers have exclusive leases. Pane ownership includes
workspace/subagents.rs icon controls to avoid overlap with the icon lane. The
parent alone changes SessionPanel's fields/constructor and integrates deliveries.
Original tests retain their behavior assertions, adapting field observations to
the new owner without exposing internals only for tests. Remove staging allowances
as real consumers adopt the modules. Snapshot the current HEAD and index anew;
the earlier preservation packet is not the migration baseline.
