# Syntax resource provenance

The engine uses Syntect **5.3.0** with its supported Oniguruma backend. Grammar
rules below are upstream resources, without application-authored parsing rules.
The adapter's `source.jsx` manual ID is a presentation alias for the existing
TypeScriptReact (`source.tsx`) parser, so JSX remains a distinct menu choice.

| Resource | Exact upstream revision/source | License |
| --- | --- | --- |
| C/C++, C#, Clojure, Diff, Go, Graphviz (DOT), Haskell, HTML/CSS, Java/JavaDoc/Properties, JavaScript/JSON, Lua, Makefile, Markdown, Objective-C/C++, Perl, PHP, Python, R, Ruby, Rust, Scala, Bash, SQL, XML, YAML and regular-expression dependencies under `grammars/packages/` | `sublimehq/Packages` at `fa6b8629c95041bf262d4c1dab95c456a0530122`, the ST3 package revision pinned by Syntect v5.3.0 | `licenses/Sublime-Packages.txt`; Rust's additional notice in `licenses/Rust.txt` |
| TypeScript and TypeScriptReact | `microsoft/TypeScript-Sublime-Plugin` at `ba45efd058df5111837e30fb9598cfc8cbd51095`; existing converted files from `sharkdp/bat` tree `d9559c69f541873f8c47ac8ad81d985f4441edf6`, blobs `68c9b4a942f2e11b2b50b8240a4e9d44d2431bfb` and `1b57bb140dd5423d89d884b2f1a3c2e489a54b64` (`TypsecriptReact.sublime-syntax` upstream spelling) | Apache-2.0, `licenses/TypeScript.txt`; bat MIT/Apache notices retained |
| Dockerfile | `asbjornenge/Docker.tmbundle` at `0f6b7bc87acf684f7b0790fd480731ffb4615b87`, `Syntaxes/Dockerfile.sublime-syntax` | MIT, `licenses/Docker.txt` |
| Kotlin | `guille/sublime-kotlin` at `c353694169c047bd746c93c214289fc52d152cae` | Unlicense, `licenses/Kotlin.txt` |
| Swift | `quiqueg/Swift-Sublime-Package` at `fef17119ceef28a3c4b8cf72268d6192b595365d`; converted file from the bat tree above, blob `9194cc37e52869104cef22ca57690d1107e6a4c6` | MIT, `licenses/Swift.txt`; bat notices retained |
| TOML | `jasonwilliams/sublime_toml_highlighting` at `f5a57e8bff694a4e6c52a491dae579aabc7427cf` | MIT, `licenses/TOML.txt` |
| Mermaid | `hlfcoding/sublime-mermaid` at `45f877b4119c093bf4930aefcff7f186e46b5b18`, before the later license change | MIT, `licenses/Mermaid.txt` |
| InspiredGitHub (light) | `sethlopezme/InspiredGitHub.tmtheme` at `18ddb271179e118cfc2dd83abf88b915b7328a25` | MIT, `licenses/InspiredGitHub.txt` |
| base16-ocean.dark (dark) | `kkga/spacegray` at `2703e93f559e212ef3895edd10d861a4383ce93d` | MIT, `licenses/Spacegray.txt` |
| Catppuccin Latte, Frappé, Macchiato, Mocha | `catppuccin/bat` at `6810349b28055dce54076712fc05fc68da4b8ec0`, `themes/*.tmTheme` | MIT, `licenses/Catppuccin.txt` |
| Dracula | `dracula/sublime` at `d490b57c08f3d110ff61a07ec6edcc1ed9e24a63` | MIT, `licenses/Dracula.txt` |
| Nord | `crabique/Nord-plist` at `bf92a9e4457dc2f97efebc59bbeac95933ec6515`, unmodified plist mirror of `nordtheme/sublime-text` at `0f1657daa79797ad9cd1e3caa92e2cb277571b0b` | MIT, `licenses/Nord.txt` |
| One Half Light / Dark | `sonph/onehalf` at `141c775ace6b71992305f144a8ab68e9a8ca4a25`, `sublimetext/*.tmTheme` | MIT, `licenses/OneHalf.txt` |
| GraphQL (invalid external-resource test fixture only; never adopted as a built-in) | `dncrews/GraphQL-SublimeText3` at bat-pinned `9b6f6d0a86d7e7ef1d44490b107472af7fb4ffaf` | WTFPL v2, `licenses/GraphQL.txt` |

Syntect's MIT notice is in `licenses/Syntect.txt`. Upstream grammar/theme bytes
are unchanged. One Half's dark resource incorrectly names itself OneHalfLight;
`bundled.rs` corrects its display label without altering the asset.

## Automatic bundle registration

`build.rs` recursively discovers every `.sublime-syntax` under `grammars/` and
`.tmTheme` under `themes/`, in deterministic path order. It writes a manifest to
Cargo's `OUT_DIR`; `bundled.rs` consumes that generated `include_str!` list.
Adding, editing or deleting an asset triggers a rebuild, including nested
directories. No source list or Cargo dependency change is needed. Resources are
embedded in the shipped binary: startup never reads this source directory and
requires no network. Symlinks are rejected rather than followed outside the tree.

To add a language, place its upstream grammar and complete dependency closure in
`grammars/`. To add a palette, place its `.tmTheme` in `themes/`. Record pinned
provenance here and retain the upstream license in `licenses/`, then run the
crate's checks. Runtime registration still validates the complete grammar closure
before adoption; automatic discovery does not weaken validation.

Language IDs remain the grammar's scope. Theme IDs are `builtin:<filename stem>`;
renaming a theme changes its persistent ID, so keep filenames stable. Duplicate
theme stems anywhere in the tree fail the build. Theme labels normally come from
the resource metadata. The light default is `builtin:Catppuccin Latte` and the
dark default is `builtin:Catppuccin Mocha`. Retain `Catppuccin Latte.tmTheme` and
`Catppuccin Mocha.tmTheme` or update the default constants as part of an intentional
migration. Explicit saved selections (including GitHub and Base16 Ocean Dark)
remain unchanged. Missing defaults and invalid
bundled palettes return registration errors rather than panicking at selection.
For ambiguous `.h` headers, C++ is the bundled default; exact `.c`/`.C` and `.m`/`.M` extensions stay
distinct, and external resources retain precedence.

`fixtures/` and `licenses/` are not scanned. GraphQL lives in `fixtures/` only:
its upstream `include: ''` is intentionally preserved to demonstrate rejection
of a broken external definition and preservation of the accepted registry. Diff
is now a production grammar and also exercises external resource overrides.
Unresolved MATLAB/Babel dependencies are not bundled; compatibility validation
has not been relaxed.

Compatibility is Syntect's supported Sublime format, not all current Sublime or
VS Code extensions. The Mermaid resource highlights its upstream graph/sequence
source vocabulary; this engine does not render diagrams or claim complete modern
Mermaid keyword coverage. Markdown has actual HTML/JavaScript embedding through
its upstream HTML definition; generic fenced-code bodies remain governed by the
selected upstream grammar's capabilities. Readonly Markdown code blocks resolve
fence aliases through the shared registry; `php` selects `source.php` so snippets
without an opening `<?php` tag are highlighted too.

Runtime resource paths are application-global, supplied by the composition owner.
Discovery accepts `.sublime-syntax` and `.tmTheme`, at most 1024 entries, eight
directory levels, 2 MiB per definition and 32 MiB total. Symlink entries are
skipped. Imports copy a definition/theme into that directory using a synced
staging file and rename. A complete candidate is validated before publication;
failed candidates leave the prior accepted resource kind and expose diagnostics.
