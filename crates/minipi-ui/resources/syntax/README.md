# Syntax resource provenance

The engine uses Syntect **5.3.0** with its supported Oniguruma backend. Grammar
rules below are upstream resources, without application-authored parsing rules.
The adapter's `source.jsx` manual ID is a presentation alias for the existing
TypeScriptReact (`source.tsx`) parser, so JSX remains a distinct menu choice.

| Resource | Exact upstream revision/source | License |
| --- | --- | --- |
| Rust, JavaScript, JSON, Python, Go, YAML, Markdown, Bash and their HTML/CSS/SQL/regular-expression dependencies under `grammars/packages/` | `sublimehq/Packages` at `fa6b8629c95041bf262d4c1dab95c456a0530122`, the ST3 package revision pinned by Syntect v5.3.0 | `licenses/Sublime-Packages.txt`; Rust's additional notice in `licenses/Rust.txt` |
| TypeScript and TypeScriptReact | `microsoft/TypeScript-Sublime-Plugin` at `ba45efd058df5111837e30fb9598cfc8cbd51095`; existing converted files from `sharkdp/bat` tree `d9559c69f541873f8c47ac8ad81d985f4441edf6`, blobs `68c9b4a942f2e11b2b50b8240a4e9d44d2431bfb` and `1b57bb140dd5423d89d884b2f1a3c2e489a54b64` (`TypsecriptReact.sublime-syntax` upstream spelling) | Apache-2.0, `licenses/TypeScript.txt`; bat MIT/Apache notices retained |
| TOML | `jasonwilliams/sublime_toml_highlighting` at `f5a57e8bff694a4e6c52a491dae579aabc7427cf` | MIT, `licenses/TOML.txt` |
| Mermaid | `hlfcoding/sublime-mermaid` at `45f877b4119c093bf4930aefcff7f186e46b5b18`, before the later license change | MIT, `licenses/Mermaid.txt` |
| InspiredGitHub (light) | `sethlopezme/InspiredGitHub.tmtheme` at `18ddb271179e118cfc2dd83abf88b915b7328a25` | MIT, `licenses/InspiredGitHub.txt` |
| base16-ocean.dark (dark) | `kkga/spacegray` at `2703e93f559e212ef3895edd10d861a4383ce93d` | MIT, `licenses/Spacegray.txt` |
| Diff (runtime import test fixture only) | Same Sublime Packages revision above | Sublime Packages notice |
| GraphQL (invalid external-resource test fixture only; never adopted as a built-in) | `dncrews/GraphQL-SublimeText3` at bat-pinned `9b6f6d0a86d7e7ef1d44490b107472af7fb4ffaf` | WTFPL v2, `licenses/GraphQL.txt` |

Syntect's MIT notice is in `licenses/Syntect.txt`. Source bytes are embedded with
`include_str!`; production adoption is the explicit list in `bundled.rs`.
Diff and GraphQL are used only by test code. GraphQL's upstream `include: ''`
is intentionally preserved to demonstrate strict rejection of an actual broken
external definition and preservation of the accepted registry.

The initial broad package candidate was narrowed to the required language and
dependency closure after validation exposed an unrelated MATLAB reference error.
Babel was rejected because it required GraphQL and `source.js.css`; its pinned
Styled Components dependency was available only as `.tmLanguage`. No dependency
validation was relaxed, no substitute grammar was invented, and those failed
attempts remain in the task's engine evidence.

Compatibility is Syntect's supported Sublime format, not all current Sublime or
VS Code extensions. The Mermaid resource highlights its upstream graph/sequence
source vocabulary; this engine does not render diagrams or claim complete modern
Mermaid keyword coverage. Markdown has actual HTML/JavaScript embedding through
its upstream HTML definition; generic fenced-code bodies remain governed by the
selected upstream grammar's capabilities.

Runtime resource paths are application-global, supplied by the composition owner.
Discovery accepts `.sublime-syntax` and `.tmTheme`, at most 1024 entries, eight
directory levels, 2 MiB per definition and 32 MiB total. Symlink entries are
skipped. Imports copy a definition/theme into that directory using a synced
staging file and rename. A complete candidate is validated before publication;
failed candidates leave the prior accepted resource kind and expose diagnostics.
