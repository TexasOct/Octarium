# 文件预览本轮交付与验证归档 — 2026-10-23

## 归档决定与证据边界

用户完成本轮 Mermaid 渲染与样式测试后明确要求“ok，将任务放入归档”。这是用户反馈及归档授权，不是对全部 P1–P5 的逐项验收证明，也不代表官方 Mermaid 等价或所有平台通过。父计划和 Git 子任务继续活动；P1–P5 与父 AC1–AC17 保持未勾选。

本地图片、工作区相对链接 host、逐文件模式持久化与 native 桌面像素/字体/缩放验收仍开放。前轮 GPUI 虚拟窗口、CoreText 宽度 fixture 与离线 PNG 栅格证据各自有范围，不能互相替代。Markdown 基础切换的较早隔离 worktree 187 项证据见 [PRD](prd.md)；下列为后续 Mermaid 实现与字体轮的原报告快照，测试数属于各自源码版本，不能累加为本次通过数。

本次只做文档归档与链接检查，未重新执行 Cargo、像素脚本或 native 应用测试。样式交付包含 Material surface/主题适配，字体轮已修正旧默认字体误用 Times New Roman 的结论。样式报告中的旧图/新图、主题、scale 及目视检查均为前轮报告声明，用户归档反馈单独如上记录。

## 原报告持久化

以下完整收录归档时存在的 `/tmp/octarium-mermaid-implementation-report.md` 与 `/tmp/octarium-mermaid-style-report.md`，保留命令、结果、来源与局限，避免关键证据只存在于临时报告。原报告中的源码位置是当轮路径/行号（部分 controls 后来迁入 tests），临时日志、PNG/SVG 与探针路径仅作历史出处，未复制产物，不保证未来仍存在；不把它们作为可定位的归档附件。

---

# Mermaid implementation handoff — DONE

## Goal
Implement offline Mermaid previews for current unsaved Files drafts, standalone `.mmd`/`.mermaid` files and Markdown fences, using pinned native renderer 0.3.1.

## Constraints & Preferences
Used the current checkout. No branch, commit, reset or stash. Preserved existing staged/unstaged session-stream/message-ui and other concurrent changes. Scope: root manifest/lock, Files manifest/editor/worker/surface/controls, Text Markdown/result module, preview PRD progress. Applied repository GPUI Kit and Design Guides skills; read the preview PRD/design/implementation, coding/design guides, and GPUI testing guide. Tool environment did not expose context-mode; edit/write tools redirected to unavailable apply_patch, so source mutations used targeted Python or heredoc writes.

## Progress
- Done: pinned workspace `mermaid-rs-renderer = '=0.3.1'`; default PNG support enabled, downloaded dependencies and updated lock without replacing existing workspace edits.
- Done: `crates/files-ui/src/editor/preview.rs` owns request state, GFM AST extraction and background strict SVG→PNG→Arc<Image>. Named temporary output is read into bytes before disposal; image source is in-memory, never a temporary path. SVG raster dimensions follow display scale while UI uses logical image size. Diagram family gate permits flowchart/graph, sequenceDiagram, classDiagram, stateDiagram/stateDiagram-v2 and erDiagram.
- Done: `crates/files-ui/src/editor.rs` supports standalone extensions, current retained draft snapshots and prepared preview presentation. Install/edit clear prior output; stop retires generation and cancels task. Restore installation invalidates independently of restored revision. Stable frames reuse source/request/prepared images.
- Done: `crates/files-ui/src/surface.rs` passes canonical resource incarnation. Request owner includes the unique entity and canonical file label, alongside incarnation, independent generation, revision, exact source, full token appearance fingerprint, light/dark renderer theme and scale. Weak-entity completion updates only its matching current request; both late success and late failure are rejected. Invalidated output shows a spinner; current failure preserves diagnostic and selectable original code.
- Done: `crates/text-ui/src/markdown/preview.rs` publishes immutable prepared result values with exact-code lookup. `markdown.rs` has a Files-only explicit capability and independent AST interception before observed-only handling, including nested fences/list code. Conversational and other Markdown entry points pass no capability and retain existing behavior.
- Done: `crates/files-ui/src/surface/controls.rs` extends the real editor draft/selection/scroll/undo regression with an unsaved Mermaid fence and a Ready image assertion. Worker tests exercise real PNGs in both appearances at 2x scale, all five families, standalone/top-level/quoted fences, nested lists, repeated-code deduplication, unsupported type, invalid syntax, stale success/failure and retirement.
- Done: `docs/plans/10-12-file-preview-rendering/prd.md` records implementation and remaining acceptance boundaries.
- In Progress: none.
- Blocked: none for assigned implementation/check scope.

## Key Decisions
- Verified fixed-version source at `$CARGO_HOME/registry/src/.../mermaid-rs-renderer-0.3.1/src/lib.rs`: `render_strict(input, RenderOptions)` calls strict parse then applies supplied theme/layout; `render_with_options` also uses strict parse. Used `render_strict` for typed diagnostics.
- Verified `render.rs::write_output_png(svg, path, &RenderConfig, &Theme)`. Writer loads system fonts locally and uses SVG root dimensions. PNG bytes are validated for signature and nonzero raster size before constructing `Image::from_bytes(ImageFormat::Png, bytes)`.
- Extraction uses `markdown::to_mdast` with `ParseOptions::gfm()` and original `Code.value`, with recursive traversal. No regex/fence-line parsing. Exact repeated code is rasterized once per request.
- New immutable result seam lives in Text UI; mutable task ownership and raster dependency stay in Files UI. Added no session rendering dependency or runtime browser/network operation.
- The pinned strict parser accepts some malformed-looking node labels (for example `A[`); this is an upstream compatibility limitation. Initial negative test exposed that behavior. Replaced its fixture with an unclosed subgraph, which strict rejects. No custom Mermaid parser was added.

## Next Steps
- Native desktop pixel/font/CJK/zoom checks remain manual acceptance work; virtual-window tests and PNG production do not establish visual equivalence with official Mermaid.
- Per-file mode persistence remains a pre-existing follow-up outside this Mermaid implementation. Full P1–P5 checkboxes remain unchecked.
- Raw native parser diagnostics follow renderer wording. No new localized application copy was introduced.

## Critical Context
Final validation against the working checkout:

1. `cargo test -p octarium-files-ui -p octarium-text-ui -p octarium-i18n --lib --no-fail-fast --locked --offline -j1 -- --test-threads=1`: exit 0. Files 47 passed, i18n 17 passed, Text 139 passed; total 203. Authoritative clean log `/tmp/mermaid-verification.log`, exit `/tmp/mermaid-verification.exit`.
2. `cargo check -p octarium-files-ui -p octarium-text-ui -p octarium-i18n --all-targets --locked --offline -j1`: exit 0; `/tmp/mermaid-check-final.log`. Clippy below also compiled final owner-key/test changes.
3. `cargo clippy -p octarium-files-ui -p octarium-text-ui -p octarium-i18n --all-targets --all-features --locked --offline -j1 -- -D warnings`: exit 0; `/tmp/mermaid-clippy-final.log`. Initial unused-import warning was fixed before this run.
4. `cargo fmt --all -- --check`: exit 0; `/tmp/mermaid-fmt-final.log`.
5. `cargo test -p octarium-ui --test native_markdown_width --test ui_architecture --locked --offline -j1 -- --test-threads=1`: exit 0; `/tmp/mermaid-regression.log`. Native CoreText width fixture completed, architecture 14 passed.
6. `git diff --check`: exit 0.

Checks were scoped per README; no claim of full workspace test/clippy validation. Shared build/package locks caused waiting but did not block final execution. Dependencies emit existing future-incompatibility notices for `block` and `nix`; no current check failures.

Changed files: `Cargo.toml`, `Cargo.lock`, `crates/files-ui/Cargo.toml`, `crates/files-ui/src/editor.rs`, `crates/files-ui/src/editor/preview.rs`, `crates/files-ui/src/surface.rs`, `crates/files-ui/src/surface/controls.rs`, `crates/text-ui/src/markdown.rs`, `crates/text-ui/src/markdown/preview.rs`, `docs/plans/10-12-file-preview-rendering/prd.md`.

## Provenance
session=crew-team202610231828; PI_SESSION_FILE, PI_MODEL, PI_PROVIDER and PI_REASONING_LEVEL were not present in the process environment.


---

# Handoff — Mermaid sans 字体修复

## Goal
DONE — 修复 Files Mermaid 的默认虚拟 UI 字体导致拉丁文字误用衬线字体，保持用户字体优先、请求失效和前轮 Material 样式。

## Constraints & Preferences
唯一源码修改 `crates/files-ui/src/editor/preview.rs`；当前 checkout，无 commit/branch/reset/stash。未修改 registry、依赖、SVG 字符串、editor.rs、主题配置。所有原有工作树变更保留。本轮遵循 GPUI Kit 与 design guides，字体 fallback 小范围适配已由任务授权。

## Progress
### Done
- preview.rs:89 产品 `diagram_theme` 将空字体或 `.SystemUIFont` 映射为 `Arial, Helvetica, DejaVu Sans, Liberation Sans, sans-serif`；其他显式用户字体置于同一 fallback 链首位。因此用户显式选 serif 时仍尊重 serif 偏好。
- preview.rs:339 测试通过产品 adapter 构造字体 Theme，真实 PNG 对比覆盖显式偏好有效、系统虚拟字体和缺失字体 fallback。五类图均验证虚拟/缺失字体输出与 Arial 完全相同。
- preview.rs:310 从 `fonts::family(FontTarget::Ui, cx)` 记录真实 UI snapshot，四种主题均为 `.SystemUIFont`；所有 after 图片都由该 snapshot 生成，未用测试字体覆盖 snapshot。
- preview.rs:407 同时导出实际栅格路径对应 SVG，便于复核上游继承与字体解析。
- 原始 Request 仍保存 UI 字体名，字体变化后拒绝旧成功/失败的既有测试通过。
### In Progress
- 无。
### Blocked
- 无。本轮是实际 PNG 栅格验收，不包含 native 应用窗口或其他平台字体安装验收。

## Key Decisions
- 旧图目视 Alice/Bob/Review note/Done 确为 serif，已用 usvg/fontdb 解析记录证实是 **Times New Roman**，没有将它解释为预期 sans。
- 安装版本 renderer 0.3.1 `render.rs:2207` 的 normalize_font_family 去除引号；`render.rs:5822` 的 PNG options 仅取 primary_font，然后 `load_system_fonts()`；`:5978` 是 primary_font 实现。SVG 每个相关 text 都有 Theme font-family，问题不是上游时序文字未继承。
- 旧 SVG `.SystemUIFont,Inter,...,sans-serif,...` 被 usvg 解析成 `[Named(".SystemUIFont")]`，完整列表失效；默认 resolver 追加 Serif，最终 `/System/Library/Fonts/Supplemental/Times New Roman.ttf`。`.SystemUIFont`、Inter、ui-sans-serif、system-ui、-apple-system、Segoe UI、DejaVu Sans、Liberation Sans 在本机 fontdb 查询均为 None。点开头虚拟名字经上游去引号后破坏 CSS family list 是本次真实原因，单纯在末尾加 Arial 仍不能解决。
- 本机 Arial 实际为 `/System/Library/Fonts/Supplemental/Arial.ttf`，Helvetica 为 `/System/Library/Fonts/Helvetica.ttc`。修复后真实时序/流程 SVG 的 selector 收到完整 `[Arial, Helvetica, DejaVu Sans, Liberation Sans, SansSerif]` 并选 Arial；中文缺字 fallback 实际选 `/System/Library/Fonts/Supplemental/Arial Unicode.ttf`，family 为 Arial Unicode MS。
- 字体适配只改变 Theme 字体链；不全局 replace SVG，不改 registry。通用字体列表给其他系统保留 DejaVu/Liberation/generic sans；本机以外未作安装验证。
- 显式普通用户 family 始终在链首，包含空格的 Times New Roman 实测有效。其他含特殊 CSS 标点且被上游去引号的罕见字体名仍受 renderer 0.3.1 限制，未扩大本轮适配范围。

## Next Steps
- 无阻塞后续；可在 native 应用中检查用户自选字体和窄窗口。其他 OS 如需发行验收，检查系统 sans 安装。本次未新增字体打包。

## Critical Context
### Verification
- `OCTARIUM_MERMAID_ARTIFACTS=/tmp/octarium-mermaid-sans-images cargo test -p octarium-files-ui --all-targets --locked --offline -j1 -- --test-threads=1 --nocapture`：**48 passed; 0 failed**，`/tmp/octarium-mermaid-sans-tests.log`。包含 5 类 × 4 主题 × scale1/1.25/2 的实际 PNG 和字体/外观/旧请求回归。
- 最终 `cargo fmt -p octarium-files-ui -- --check`、`cargo check -p octarium-files-ui --all-targets --locked --offline -j1`、`cargo clippy -p octarium-files-ui --all-targets --all-features --locked --offline -j1 -- -D warnings` 均 passed。日志 `/tmp/octarium-mermaid-sans-{fmt,check,clippy}.log`。依赖 block/nix future incompatibility 提示仍存在，不是当前失败。
- 临时只读解析探针：`cargo run --manifest-path /tmp/octarium-mermaid-font-probe/Cargo.toml --offline`，通过与 renderer 相同 usvg0.47/fontdb 的默认 resolver 包装记录实际选字体，未更改其返回值。源与 SVG 位于 `/tmp/octarium-mermaid-font-probe/`；完整匹配日志 `/tmp/octarium-mermaid-font-probe.log`。
- 原解码脚本仅将 root 指向新产物执行：20 张 PNG 解压/unfilter 后四角像素全部匹配实际 Material surface，日志 `/tmp/octarium-mermaid-sans-pixels.log`。
- 已目视旧 `after-1-1.png` 和新 Light/Dark 时序、流程，英文无衬线，中文 sans；note/消息/actor 完整、连线和背景正常。旧/新时序均394×276，流程均126×127（scale1），几何未改变。
### Artifacts
- 旧 serif 时序 `/tmp/octarium-mermaid-style-images/after-1-1.png`。
- 新 sans 时序 `/tmp/octarium-mermaid-sans-images/after-1-1.png`（Dark）、`after-1-0.png`（Light）。
- 新 sans 流程 `/tmp/octarium-mermaid-sans-images/after-0-1.png`（Dark）、`after-0-0.png`（Light）。
- 同目录包含全部5类×4主题 after PNG及SVG、before PNG与surface快照。原先产物目录保持不变。
- 本轮开始源码备份 `/tmp/octarium-mermaid-preview-font-before.rs`；前轮报告 `/tmp/octarium-mermaid-style-report-before-font-fix.md`，其“字体fallback取决平台”结论由本报告实证修正。
### Changed/read files
Changed: `crates/files-ui/src/editor/preview.rs` only (plus requested /tmp report/artifacts).
Read: inherited AGENTS.md、README.md、GPUI Kit/design/coding guides相关章节、preview.rs、ui/theme/fonts.rs、renderer0.3.1 theme/render、usvg0.47 resolver、fontdb源码。没有其他 worker 冲突或范围外修复。

## Provenance
session=crew-team202610231915; PI_SESSION_FILE/PI_MODEL/PI_PROVIDER/PI_REASONING_LEVEL 未在当前 bash 环境设置，未推测。
