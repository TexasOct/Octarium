# Octarium

Project documentation starts at [docs/README.md](docs/README.md).
For work scoped to a crate, start with that crate's `README.md` beside its
`Cargo.toml` for module entrypoints, applicable contracts and scoped tests.
Use the [crate and module index](docs/code-index/README.md) to locate owners or
navigate changes spanning crates, then load only the relevant crate READMEs.
Read only the contract relevant to the code being changed; use the current source
and tests to verify documented behavior. Historical evidence and design previews
are reference material to open when the task needs them.

Use the check commands in [README.md](README.md), scoped to the affected packages.

## Module registration

A module's name equals its file name: production modules are declared as
`mod foo;` beside `foo.rs`, and `#[path]` is reserved for test-only modules.
Moving code moves the file. See
[directory structure](docs/spec/architecture/directory-structure.md).

## Build cadence

Inner loop, after each edit — check only the affected package, never the whole
workspace and never `--all-targets` (that links every integration-test binary):

```sh
cargo ck -p <crate>     # cargo check --message-format=short
cargo ckt -p <crate>    # only when the change touches that package's tests
```

Run the full workspace validation from README.md before hand-off or publishing,
not after every edit. In the inner loop do not run `cargo clean`,
`cargo build --release`, `cargo fmt --all`, `cargo clippy --workspace`, or
`cargo test --workspace`. Prefer targeted edits over rewriting a whole file, and
batch `Cargo.toml` changes: each change invalidates the dependency fingerprints.

Scoped tests run through nextest (`.config/nextest.toml`, 4 test processes by
default):

```sh
cargo nextest run -p <crate> --lib
cargo nextest run -p <crate> --lib -j num-cpus   # fast local pass
```

nextest does not run doctests; use `cargo test -p <crate> --doc` for those.

`cargo rel` builds a fast release binary (`lto = "thin"`); `cargo ship` builds
the size-oriented `dist` profile (fat LTO) used for distribution.
`python3 packaging/distribute.py` uses `dist` and produces the `.app`/`.dmg`.

For GPUI UI work, read the repository's [GPUI Kit skill](.agents/skills/gpui-kit/SKILL.md).
For layout, styling, interaction states, or UI review, also read the
[design guides skill](.agents/skills/gpui-kit-design-guides/SKILL.md).
See [skill provenance and project usage](.agents/skills/README.md) for versioning
and how these upstream guides relate to Octarium contracts.
