# octarium-ui-files

The Files feature: browser, navigator, retained editors, Git pane and file-view actions.

**Layer**: UI feature.

## Entry points

| Module | Owns |
| --- | --- |
| `navigator/` | directory tree model and lazy expansion |
| `browser/` | browse/preview surface |
| `editor/` | retained editors; canonical buffers and `FileResource`, drafts, save |
| `git/` | `port` (client-adapted Git lane), `reader` (latest read), `setup` (no-repo onboarding) |
| `copy.rs` | copy/move/reveal actions |
| `ports.rs` | the seams the client implements (source files, drafts, Git) |
| `view/` | NSH file and Git panes |

## Boundaries

- This crate never opens a socket: the client injects `SourceFiles`, draft persistence
  and the Git port.
- Transport and draft IO run off the UI thread; the actor owns the buffers.
- Saves carry the loaded generation and a fingerprint expectation; an external change
  fails the save instead of overwriting.
- Draft recovery is per workspace; an incomplete draft is ignored, not guessed.

Business view: [工作区与文件](../../docs/business/workspaces.md#文件与编辑器).

## Verify

```sh
cargo nextest run -p octarium-ui-files --lib
```
