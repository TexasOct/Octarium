# Core Continuation 04 — Migrate the Actual Registry and Live Restore

The supervisor request was answered: retain concrete `PanelKey` public host,
registry and close types, with data-only Workspace compatibility conversions.
The decision is recorded in `research/core-contract-decision.md` and parent/child
design. There is no unresolved decision, infrastructure hold or new user gate.

Continuation 03 added identity preparation and passed the recorded locked scoped
check. It did not deliver the retained host. Snapshot evidence remains accepted;
identity has no new behavioral tests yet. Previous reports remain immutable.

## Concrete Next Delivery

Complete this bounded connected slice within the unchanged core grant:

1. Move the actual retained instance map and recursive initial/live restoration
   from Workspace `registration.rs` into framework `registry.rs` and
   `dock/restore.rs`, using concrete scoped keys and injected codecs.
2. Make Workspace registration entry points delegate to that same implementation
   through legacy key/payload conversion. Keep one retained instance map and one
   restore implementation; do not create a second registry for future kinds.
3. Preserve the exact live-tree replacement, duplicate-preflight, retained-view,
   unknown-instance and active-index assertions. Move original tests with their
   actual implementation. Prove that a registered future kind and legacy keys
   can use that same registry, with canonical validation before factory use.
4. Run the relevant scoped post-change checks/Clippy/tests after this connected
   migration. Preserve source/test identity mapping and actual logs/exits.

Remaining presentation/close/skin/Dock facade work follows this actual engine
slice in the same core ownership. Temporary existing presentation adapters may
remain while used, without copying their implementation or adding a second live
registry. This is not permission to declare the full core handoff complete.
The next report should deliver migrated behavior, not another isolated API type.

## Identity Compatibility Rework

Parent inspected the new identity code and Domain
`workspace/identity.rs:121–145`: `WorkspaceFileId::new` does not impose a
512-byte path limit. The preparatory `PanelKey::new` currently bounds its entire
identity string to 512 bytes. Applying that directly to a valid legacy file's
full identity would tighten existing compatibility. Correct the opaque internal
identity representation/codec boundary as needed; preserve the existing future
payload **id field** limit of 512 bytes. Do not hash/truncate identities to fit.
Include a valid legacy relative path longer than 512 bytes in the relevant
compatibility proof and retain distinct identity/equality semantics.

Use existing complete reads and passing unchanged evidence; read only genuinely
new affected bodies and these decision additions. Keep the same native session,
model/tools, sole source/Cargo lease and checked + preserveStagedIndex. The
original core path exclusions remain. Bind a new report at
`research/core-delivery-registry.md`; it must distinguish this slice from full
C1 acceptance. No consumer runs start on an incomplete core.

Native resume accepted predecessor `8bc099de-f0d0-490e-9ec6-6bff12d32e7c`
and launched `c5ad53ec-719a-48a3-aa47-e4ab220f037a` with the same retained
session/model/tools and checked + preserveStagedIndex. Entry lock SHA256 remains
`40d8ac6f815b285bb515781b0e0c9e18b951998b2e70f9c45b9fe8332af0b95d`;
identity source SHA256 is
`811b72b4a71db1b699c02ffebbf05a7147d4999bee2936ecc7f577631db87e34`.
The staged binary patch still matches the original entry hash. These identify
continuation inputs and do not accept the preparatory API as migrated behavior.
