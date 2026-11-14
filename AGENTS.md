# Octarium

Project documentation starts at [docs/README.md](docs/README.md).
For work scoped to a crate, start with that crate's `README.md` beside its
`Cargo.toml` for module entrypoints, applicable contracts and scoped tests.
Use the [crate and module index](docs/code-index/README.md) to locate owners or
navigate changes spanning crates, then load only the relevant crate READMEs.
Read only the contract relevant to the code being changed, and verify behavior
against current source and tests.

## Module registration

A module's name equals its file name: production modules are declared as
`mod foo;` beside `foo.rs`, and `#[path]` is reserved for test-only modules.
Moving code moves the file. See
[directory structure](docs/spec/architecture/directory-structure.md).

## Inner loop

After each edit, check only the affected package:

```sh
cargo ck -p <crate>     # cargo check --message-format=short
cargo ckt -p <crate>    # only when the change touches that package's tests
```

Keep the inner loop cheap. Prefer targeted edits over rewriting a whole file, and
batch `Cargo.toml` changes: each change invalidates dependency fingerprints.

Scoped tests run through nextest (`.config/nextest.toml`, 4 test processes by
default); nextest does not run doctests, so use `cargo test -p <crate> --doc`
for those:

```sh
cargo nextest run -p <crate> --lib
cargo nextest run -p <crate> --lib -j num-cpus   # fast local pass
```

Run the full workspace validation from [README.md](README.md) before hand-off or
publishing, not after every edit. That page also owns release builds
(`cargo rel`, `cargo ship`, `python3 packaging/distribute.py`).

## UI work

UI work targets NSH in `apps/octarium-client/src/nsh/`; read the
[UI contracts](docs/spec/ui/README.md) and the
[NSH implementation boundary](apps/octarium-client/src/nsh/README.md).
For layout, styling, interaction states, or UI review, start with
[project design](DESIGN.md) and load the relevant layout, controls or style
contract from the UI index. Framework documentation and the locked NSH source
are routed from the NSH README; do not apply GPUI APIs to NSH.
The former repository-local GPUI skills and legacy `reference/` sources have
been removed. Restoring GPUI from Git history is explicit historical work, not
a prerequisite or fallback for current UI development.
