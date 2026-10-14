# 动态语言与高亮主题资源

## Goal

让用户按文件语言阅读和编辑源码，运行中导入既有语言规则与主题并更新效果，同时保留原有编辑状态。

## Source Requirements

父任务 [PRD](../../../10-12-file-preview-git/prd.md) 的 R1 为共同需求来源；本子任务覆盖 AC1、AC2、AC7、AC12，并为父任务 AC17 提供语言 / 主题侧证据。

## Requirements

- 采用现成 Syntect 实现与兼容 `.sublime-syntax` / `.tmTheme` 资源。
- 首批覆盖 Rust、JS / TS（含 JSX / TSX）、Python、Go、JSON、TOML、YAML、Markdown、Shell 和 Mermaid 源码。
- 文件名 / 扩展名 / 内容线索自动识别，允许手动选择；未知语言按纯文本编辑。
- 内置基础资源、用户全局资源目录，以及设置页导入 / 重新加载。
- 不重编译、不重启即可新增未知语言或更新规则 / 主题，已打开文件随之刷新。
- 显示资源加载状态与错误，失败保留上一份可用资源。
- 默认跟随应用外观；用户可为浅色 / 深色分别选择主题，保存全局偏好。
- 高亮 / 外观变更保留原始文本、撤销、光标、选择、滚动和文件归属。
- 保持现有编辑文件准入限制，为文件预览及后续会话代码块提供可复用边界。

## Acceptance Criteria

- [x] L1 / AC1：首批真实语言样例显示语言对应的颜色，源码不被改写。
- [x] L2 / AC2：运行中导入此前未知语言，更新规则和主题后已打开文件刷新，无须重启 / 重编译。
- [x] L3 / AC7：规则依赖或主题加载失败时显示诊断并保留旧资源；修正后可重新加载。
- [x] L4 / AC12：浅色 / 深色独立主题选择与重启恢复生效，保留编辑器实体和编辑状态。
- [x] L5 / AC17 contribution：延迟高亮完成不能覆盖已修改 / 切换 / 关闭文件，Unicode 字节范围与编辑选择一致。

## Scope and Dependencies

- 本任务首先实施；预览子任务依赖它提供的已验收资源 / 配色边界。
- 完整 VS Code 扩展、自定义语言引擎、项目专属资源覆盖及 LSP 功能不属于本批。

## Scoped product evidence notes

All five child acceptance criteria were accepted on 2026-10-13 after the
independent review returned PASS with no blocking findings. Current-source
whole-workspace fmt/check/strict all-feature Clippy/all-target tests pass;
the matrix uses stock Root, isolated AppServices
before startup, actual FilePanel/settings controls and activated persistence.

| Criterion | Executable control in `ui/settings/syntax/tests.rs` | Evidence boundary |
| --- | --- | --- |
| L1 | `stock_root_first_languages_use_actual_scopes_colors_and_exact_file_bytes` | 13 actual language variants, scopes/colors, UTF-8 ranges and exact bytes; includes real latest-edit/close controls |
| L2 | `stock_root_files_import_reload_manual_and_appearance_keep_retained_buffers` | Actual picker/import/reload plus production automatic rule/palette scans |
| L3 | Same retained resource control | Malformed theme and missing dependency diagnostics; exact accepted allocations/revisions/catalogs/styles/source preserved; corrected recovery |
| L4 | Same resource control plus `canonical_alias_language_choices_stay_separate_across_real_workspace_reopening` | Distinct light/dark choices in fresh activated reads/cold Root; real search, selection, moved nonzero wheel scroll, undo/redo, focus and active/inactive/split entities through updates |
| L5 | `workspace_switch_rejects_exact_held_parser_reply_after_real_file_release` plus language/edit/close control | Actual successful-job hold, outgoing retirement, incoming painting and settled reply rejection; helper cleanup controls are narrower engine evidence |

The canonical alias control also addresses separate workspace language maps
and reopening through normal admission. The initial Files editor now enables
the existing locked Kit search panel with `searchable(true)`; refresh/reused
editor branches do not reset source/history/search state. See the
[executable contract](../../../../spec/backend/syntax-resource-binding-contract.md).
Receipt dispositions and fresh source/hash reconciliation are recorded in the
managed product-matrix stage handoff. Intermediate real failures remain
retained; statements reached before a failed case are not whole-case PASS.
Virtual controls and public dock split commands are not native OS pixels,
picker/provider or mouse-drag evidence.

Final integration receipts in `language-binding-gates/logs`:

| Gate | Receipt | Actual disposition |
| --- | --- | --- |
| Workspace formatting | `final-workspace-format` | exit0 |
| Workspace/all-target compile | `final-workspace-check` | exit0 |
| Workspace/all-target/all-feature strict Clippy | `final-workspace-clippy` | exit0 |
| Workspace/all-target serialized tests | `final-workspace-test` | Natural exit0,610.799s;1565 ordinary tests, UI805/0 and architecture12/0 |

The full test includes all five criterion controls above; nested settings5/5
and Files68/68 are not additional full-workspace totals. All438 launch/before/
after build inputs match current bytes, and the original raw index/699 staged
entries remain unchanged. The macOS-only native Markdown harness separately
executed24 CoreText width observations plus its overwide control through
TestWindow, with no desktop window; it is typography evidence and does not
establish native syntax pixels, OS picker/provider or mouse drag. Complete
commands, per-target counts, source/index binding and residual review limits
are in the managed integration report. Previous failed assertions/transport
failures remain preserved at their actual source revisions.

## Final child acceptance

The independent checker reviewed the composed task delta and freshly passed
engine13, settings5, Files68 and backend persistence71 tests, plus formatting
and strict UI Clippy. These157 scoped tests overlap the1565 full-workspace
passes and are not added to that total. The checker independently recomputed
all438 build inputs and preserved raw/index hashes against the four workspace
receipts. No review fixes were required.

The final handoffs are
[integration-final.md](/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/b595e9c6-ad29-493d-9544-09d9e7f4378a/handoffs/integration-final.md)
and [check.md](/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/b595e9c6-ad29-493d-9544-09d9e7f4378a/handoffs/check.md).
The parent accepts L1–L4 and the language-side L5 contribution under the
authorized Rust/virtual GUI method. Parent cross-feature AC17 and preview/Git
deliveries retain their own acceptance. Native syntax compositor pixels,
OS picker/provider execution and physical mouse drag remain outside this
evidence. Historical full baseline/remote-upstream comparison limitations
remain documented in the independent report.

Only the child checklist, implementation notes and `task.json` completion
state change at finalization. Build/resource bytes and the699-entry Git index
remain preserved. At implementation completion, this task was completed in
place without archive or commit. Subsequent user-authorized archival is
recorded in [archive-note.md](archive-note.md).
