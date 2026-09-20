# String inventory summary

This summary is derived from the 132-row base inventory and 34-row addendum.
Their union is authoritative for the hashes in `source-snapshot.md`.

## Verbatim and token checklist

The following must not become catalog lookup keys derived from runtime values:

- [ ] User or Pi session names; only the absent-name fallback is localized.
- [ ] Message text, thinking text, tool arguments and results, tool names,
  custom role names, and unknown role names.
- [ ] Unknown event or content raw JSON and malformed-record source lines.
- [ ] Extension titles, messages, options, placeholders, prefills,
  notifications, status text, widget content, and editor text.
- [ ] Raw Pi stderr, serde errors, filesystem or OS errors, paths, MIME types,
  session IDs, command names, exit codes, and backup paths.
- [ ] Protocol names, JSON fields, queue values, CLI flags, persisted keys,
  control IDs, and theme registry identifiers.
- [ ] Product names `Pi` and `MiniPi` inside localized messages.

## Catalog family checklist

These are logical dotted names. `design.md` defines their PascalCase Rust and
kebab-case FTL mappings.

- [ ] `app.window.title` and `common.*` actions and fallbacks.
- [ ] `session.*`, `runtime.state.*`, `conversation.*`, and `activity.*`.
- [ ] `composer.*`, `queue.*`, and `relative_time.*`.
- [ ] `extension.*`, including request, response, notification, and error
  shells around verbatim extension values.
- [ ] `message.*`, `tool.unknown`, and `timeline.unknown_event`.
- [ ] `workspace.*`, `appearance.mode.*`, and `theme.preset.*`.
- [ ] `error.metadata.*`, `error.workspace.*`, `error.sessions.*`,
  `error.rpc.*`, `error.entries.*`, queue and Pi-command errors, payload errors,
  and RPC diagnostics.

## Coverage totals

| Classification | Rows |
| --- | ---: |
| Application-owned or mixed | 117 |
| External, protocol, internal, or test-only | 49 |
| Total | 166 |

Re-scan current source before the follow-up implementation because sibling
prototype tasks may add or change UI surfaces.
