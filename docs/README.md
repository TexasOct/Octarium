# MiniPi documentation

Documentation is organized by topic and can be read as needed.

| Topic | Entry point |
| --- | --- |
| Architecture, coding conventions, and runtime/UI contracts | [Contract index](spec/backend/index.md) |
| Unfinished requirements, designs, and implementation plans | [Plans](plans/README.md) |
| Code reuse and changes spanning layers | [Engineering guides](spec/guides/index.md) |
| Unified workspace preview aligned with current native UI | [Workspace](previews/index.html) · [Preview guide](previews/README.md) |
| Adding a framework page | [Page development](../crates/minipi-ui-framework/docs/adding-a-page.md) |

The contracts retain documented behavior and the scope of earlier verification.
Historical test counts and acceptance statements describe their original source
versions; verify current behavior against source and tests when making changes.

For current session continuation, use the typed Backend contracts for
[prompt delivery](spec/backend/first-prompt-delivery-contract.md),
[composer restoration](spec/backend/session-composer-transitions-contract.md),
[extension replies](spec/backend/extension-reply-contract.md) and
[close/release ownership](spec/backend/retained-runtime-owner-contract.md).
The legacy continuation document preserves the former controller protocol and
its evidence; it does not impose automatic absence recovery, periodic dialog
expiry or empty-slot-only restoration on these current seams. Contract alignment
does not convert failed tests or missing controls into acceptance.
