# r-settings：Modern 整窗设置第 4 波交接

> 状态：**历史**证据。以下交接状态与测试结果只按所记候选、时间和平台成立；最新进展见 [当前状态](../../current-status.md)。

**HANDOFF_READY：授权范围内的实现与 scoped 检查已经完成，可进入 R5 集成／独立 reviewer；不是最终浏览器／多模态／原生验收通过。**

本文件是本次 Output 指定的唯一交付报告。不另写仓库 `dispatch/reports/r-settings.md`；父级可在整合时发布。独立 reviewer gate 仍开放。

## 1. 所有权、实际输入与保全

- 工作目录 `/Users/texas/Workspace/minipi-ui`；实际 HEAD `d9a9b17f900eccc2cd8ffaf43122990a53a3f793`，保留最初 682 项脏输入及前序波次成果，不是以 clean HEAD 重做。
- 本 owner 开工时 status 为 707 项，完成时 708 项；新增项仅 `crates/ui-settings/src/view/navigation/tests.rs`。原有 630 个 staged 路径保持原样。没有执行 git 写操作、stage、reset、stash、restore、commit 或删除他人文件。
- `.git/index` 开始／结束 SHA256 均为 `fde8b15074b2e7406ed7bcc32a82f37be103b9a053853c9b8ca6ef88e56fcaa7`。报告的 `noStagedFiles: true` 表示本轮没有新增／改变 staging，不表示清空用户已有 staging。
- 只改授权的 view 文件、crate README 和三个 i18n 文件中 `dispatch:r-settings` 自己的 marker 内部。`preferences.rs`、`selection.rs`、`state.rs` 及 manifest／lock／theme 均未修改。
- 开工副本及证据：`/tmp/octarium-modern-waves-20261112/settings-before/`、`/tmp/octarium-modern-waves-20261112/r-settings-input-hashes.json`、`/tmp/octarium-modern-waves-20261112/r-settings-status-before.txt`、`/tmp/octarium-modern-waves-20261112/r-settings-tracked-before.patch`。
- 从开工 HEAD binary diff 独立重建并核对 659 个非本 owner 的 tracked 工作树路径，零不一致、零 binary skip；见 `/tmp/octarium-modern-waves-20261112/r-settings-preservation-final.json`。i18n marker 外逐字节不变，ui-settings 只读文件与开工副本一致。
- 最初全流程 untracked baseline 的 28 个文件中有 5 个前序 owner 路径不同，已明确标记比较时间点，不冒充本轮改变。开工旧 app settings 测试已不存在；git 对旧 app 测试与新 crate 测试的 rename 相似度因测试增加跨过阈值，不能据此误报本轮删除旧文件。
- 没有嵌套代理、没有替代 CLI、没有停止用户 UI／daemon／旧 cargo。所有构建使用同一 scratch target。

已读 execution、portable owner/protocol、项目与 crate 文档、相关 UI／布局／控件／偏好持久化契约、DESIGN、dispatch README/constraints/hierarchy/r-settings、完整实际历史 design guide 及 reference，以及已完成 foundation 和前序各交接。视觉以 `docs/previews/modern.html` 为权威；参考浏览器材料只是基准，不是新增业务能力许可。

## 2. 精确新增 API 与集成方式

位置 `crates/ui-settings/src/view/panel.rs:294-331`：

```rust
pub fn sidebar(&self) -> impl IntoElement + use<>
pub fn page(&self) -> impl IntoElement + use<>
pub fn title(&self) -> Memo<octarium_i18n::message::MessageId>
pub fn is_dark(&self) -> Memo<bool>
pub fn toggle_dark(&self)
```

- `sidebar()`：设置标题、原生输入搜索、Interface 组中的 Appearance／Fonts／Code highlighting、独立 Preferences 组中的 Language、底部 Return to workspace。搜索仅按当前语言分类名做 trim＋大小写不敏感匹配，不搜索业务内容，不自动跳页，不写偏好。无匹配时显示已有 typed 空状态。
- `page()`：单个 Modern card／单滚动区，内容上限 720pt；1250pt dense、560pt compact 使用现有响应式 token。四个分类及其 native inputs 在固定树槽中一次构造，只隐藏而不重建。Appearance 合并真实已有色板，不再单列第五个 Colors 导航。
- `title()` 返回当前分类的 **MessageId**，由 shell 按当前 locale 渲染面包屑，不返回过期的翻译字符串。
- `is_dark()` 为真实有效外观：显式 Light／Dark 或 System 下的 NSH ambient `dark()`；`toggle_dark()` 通过现有 `choose` 提交相反的显式 Light／Dark，沿用唯一 worker／custody，不是仅改变按钮图标。
- 原 `panel()`、`trigger()`、`guarded_trigger(...)`、`is_open()`、`set_copy(...)` 及既有投影保留。旧 `panel()` 用新页面组成兼容入口，直到 R5 才切换外壳；**不要同时挂载旧 panel 与新 sidebar/page**，否则会复制原生输入。
- R5 应在应用生命周期内各挂载一次新 sidebar/page，再按 settings visibility 切换，并保留 workspace 子树。新接口本身不会替 shell 安排 workspace 隐藏／焦点／Escape 优先级。

## 3. 功能、身份与 custody

### 分类与本页恢复默认

- Appearance：真实 Light／Dark／System 三模式、选中勾、原 mini-preview 与持久化状态；保留已有 Theme & colors presets。新增真实组标题 Theme，不加入材质／减少动态效果等 demo 项。
- Fonts：保留各 FontTarget 的原生输入、本地草稿、Apply／inherit；移除原字体页内重复 Reset，使用统一页脚 Reset this page。
- Code highlighting：保留真实目录、持久化 ID、资源操作的 admission／进度／错误与原 `theme.id` keyed options；只调整介绍／间距／行样式，没有伪造可安装资源。
- Language：保留 System／en-US／zh-CN。System 的 AX 名新增独立 typed key，避免与 Appearance 的 System 同名导致 retained 测试／辅助定位歧义，显示文案仍是 System。
- Reset this page：Appearance 只重置外观＋preset；Fonts 只走既有 `reset_fonts()`；Syntax 只对 light／dark 分别选择 None；Language 只选择 System。各次仍经已有分类 custody，未清理其他分类 dirty 状态，未新增物理写入者或改变 revision／Flush 协议。

### Retained／IME／不重放

- 分类节点、导航行、搜索输入和字体输入为固定身份；搜索只是 `.hidden()`，改变标题／locale／尺寸／开关设置不产生动态输入列表。真实 syntax 动态列表保留既有 ID 键。
- 新增独立 search marked-text 信号，与既有 font composing 一起形成 `interaction_blocked()`。两种 composition 期间阻止切分类、关闭、Reset、标题栏 toggle、原有选择／Apply／inherit／Retry／资源动作；互相禁用另一个输入，避免多输入 composition 覆盖。既有字体 composition 保护继续存在。
- 没有把 UI 状态当持久化状态，没有新 worker、重连、事件队列或 replay；close／reopen 保留输入草稿和已选择页。
- Headless 身份断言只证明本 crate fixture 内 mount/delete 与 NodeId 行为，不等同于集成窗口的 IME、焦点或 AX 验收。

## 4. hierarchy.md 逐项核对（限定 C42–C52）

| 项目 | 本轮结果 | 留给集成／验收 |
| --- | --- | --- |
| C42 设置侧栏 | 设置 heading 使用共享 38pt PANE_HEADER／sidebar heading 字型、inset、tracking；footer 返回工作区 | Shell 实际替换 Sidebar、外框宽度／窗口状态 |
| C43 搜索 | 原生输入，图标＋边框同一 wrapper，focus-within accent；仅过滤当前分类名，空状态 | 真实键盘焦点、输入法、窄窗长译文 |
| C44 分组导航 | Interface 三项＋Preferences/Language；稳定节点、selected 与完整 theme 交互配方 | 文本-only 导航 recipe 与精确 selected 几何的 theme 集成需求见下 |
| C45 页面卡片 | 一个 `.modern_card()`／一个 scroll；compact 去外框；≤720pt 居中和 normal/dense/compact inset | Shell 替换 WorkspaceArea＋Inspector，实际 scroll 与 safe area |
| C46 内容层级 | intro → 真实分组 → 行；无新增 row 横分隔线；页面内不重复 shell 分类标题 | 并排原生截图与长文本／字号测试 |
| C47 外观 | 三模式选中勾、真实 effective dark/toggle API、已有 presets 全保留 | 精确 mini-preview token、native System 外观与切换 |
| C48 字体 | 原生输入和 Apply／inherit 保留；一次 mount、草稿保留 | 实际字体 face／terminal 消费方，不声称仅源代码已验收 |
| C49/C50 代码高亮 | 目录／light-dark 选择／resources 行为不变，原 key 不变 | 未挂载资源 attachment 等既有 open seam 不在本轮补造 |
| C51 demo-only 项 | 不提供材质、字号、减少动态效果、阅读／快捷键页 | 无伪设置 |
| C52 本页默认 | 统一页脚、每页真实 custody 路径、测试跨分类隔离 | Native click／focus／持久化集成复核 |
| 工作区存活 | Headless sibling mount=1/delete=0，输入 NodeId／草稿保留 | R5 实际 workspace／composer／terminal retained 与无 replay |

## 5. constraints.md 逐节说明

1. **样式 §1.1–1.2**：新增颜色／字型／字重／间距／半径／断点均引用 `ui-theme::style` 或 design token（零值只表示消除 border／padding）。单卡片、无嵌套装饰卡；宽度720和页面 inset均为现有 token。没有写 theme。
2. **控件 §1.3**：按钮从既有 `label_action`／既有选择链创建，rest／hover／pressed／focus／disabled 来自 recipe；新分类导航保留 recipe 的 selected，而没有另造 selected skin。外观等原有 selected 样式未新建另一套。新搜索 focus-within 仅给真实 native field 容器。
3. **文案 §1.4**：所有新增可见文字与 AX 名都使用 MessageId；只在自己 marker 精确插入 6 个中英对应键，没有本地文案 enum 或 fallback 表。动态 font／theme／错误继续原样显示。
4. **产品诚实 §1.5**：不导入 preview-only 能力；没有假目录／假持久化／无后端按钮。已有 unavailable／pending／failed／Retry 信息保留。
5. **类型与代码 §2.1**：没有 unsafe、panic/todo/unimplemented、新依赖、宽泛格式化或新增 lint suppression；保留输入中既有 view.rs allow，没有扩散到新模块。
6. **响应式 §2.2**：`computed` 用于有值投影；输入、分类固定 retained；没有 render 中创建 worker／副作用，不重建宿主去切语言或窗口宽度。
7. **NSH API §2.3**：按执行记录已批准的直接源码途径核对当前 registry 的 `nsh-core-0.4.0`、`nsh-base-0.4.0`，包括 `computed`、ambient `dark()`／`window()`、composition event、focus-within／transparent color。没有调用已知故障辅助启动器或替代 agent。
8. **测试 §2.4**：实际组件事件、NodeId／草稿／locale／reset／composition 测试，而非只匹配源码；保留 worker／selection 既有测试。
9. **接口 §3.2**：五个 additive public 方法签名精确符合约定；旧 panel 保留。
10. **完成 §4**：本 scoped package 的 ck／ckt／clippy／nextest／fmt 全通过；i18n 已执行且保留无关失败。reviewer、完整 workspace、真实窗口和最终视觉 gate 未由本 owner 自证。

### 六个独占 i18n 键

`ModernSettingsSearchLabel`、`ModernSettingsInterface`、`ModernSettingsPreferences`、`ModernSettingsReturn`、`ModernSettingsLanguageSystem`、`ModernSettingsTheme`。对应 `modern-settings-*` 键在 en-US／zh-CN 均完整且无参数；原有 UI 文案键继续复用。shipping catalogs／registry exact match 与 matching variables 测试通过。

## 6. 实际变更与测试

12 个文件，相对本 owner 开工副本 **+657／-123 行**：

- `crates/ui-settings/README.md`
- `crates/ui-settings/src/view/navigation.rs`
- `crates/ui-settings/src/view/navigation/tests.rs`（新）
- `crates/ui-settings/src/view/panel.rs`
- `crates/ui-settings/src/view/panel/tests.rs`
- `crates/ui-settings/src/view/fonts.rs`
- `crates/ui-settings/src/view/locale.rs`
- `crates/ui-settings/src/view/preset.rs`
- `crates/ui-settings/src/view/syntax.rs`
- `crates/i18n/src/message.rs`（仅自己 marker）
- `crates/i18n/locales/en-US.ftl`（仅自己 marker）
- `crates/i18n/locales/zh-CN.ftl`（仅自己 marker）

新增／扩展的证据：

- `crates/ui-settings/src/view/navigation/tests.rs:4`：分类名 trim／大小写／中英文匹配，不跨语言假匹配。
- `crates/ui-settings/src/view/navigation/tests.rs:13`：只存在四个真实分类，分组次序及 typed title 精确匹配。
- `crates/ui-settings/src/view/panel/tests.rs:413`：真实 ChangeText／Press，搜索不提交偏好／不跳页；500→1600 resize、close/reopen 后字体及搜索 NodeId、草稿／query 保留，sibling mount=1/delete=0。
- `crates/ui-settings/src/view/panel/tests.rs:459`：每页恢复默认只触及本分类 custody，其他偏好不清空。
- `crates/ui-settings/src/view/panel/tests.rs:518`：CompositionChange 标记期间直接事件亦不能切页／关闭／Reset／Dark／Language／trigger／toggle；结束后真实 Dark→Light 提交和 is_dark 一致。
- `crates/ui-settings/src/view/panel/tests.rs:383`：扩展原 locale callback 测试，中文切换后的字体／搜索输入身份不变。

## 7. 验证结果与可复核绑定

统一环境：

```sh
export PATH=/Users/texas/.rustup/toolchains/nightly-aarch64-apple-darwin/bin:$PATH
export RUSTUP_TOOLCHAIN=nightly
export CARGO_TARGET_DIR=/tmp/octarium-modern-waves-20261112/target
```

使用真实 nightly cargo，未用忽略 target-dir 的外部 wrapper；没有改变全局工具链配置。耗时命令均由 `bg_run` 执行，原始失败日志未删除。

| 命令 | 最终结果 | 日志 |
| --- | --- | --- |
| `cargo ck -p octarium-ui-settings` | exit 0 | `logs/r-settings-ck-final6.log` |
| `cargo ckt -p octarium-ui-settings` | exit 0 | `logs/r-settings-ckt-final6.log` |
| `cargo clippy -p octarium-ui-settings --all-targets -- -D warnings` | exit 0 | `logs/r-settings-clippy-final6.log` |
| `cargo nextest run -p octarium-ui-settings --lib --no-fail-fast` | exit 0；34/34 passed，0 skipped，1.509s | `logs/r-settings-nextest-final6.log` |
| `cargo fmt -p octarium-ui-settings -- --check` | exit 0 | `logs/r-settings-fmt-final6.log` |
| `cargo nextest run -p octarium-i18n --lib --no-fail-fast` | exit 100；20/21 passed，1 known unrelated failure | `logs/r-settings-i18n-final3.log` |
| active LSP changed paths | 9 checked，0 diagnostics，0 unavailable/inconclusive | 本会话 active probe；摘要记入 preservation JSON |

日志相对根目录均为 `/tmp/octarium-modern-waves-20261112/`。最终 scoped 汇总 `logs/r-settings-final6-exits.log` 为 `ck=0 ckt=0 clippy=0 nextest=0 fmt=0`。

i18n 精确剩余失败：

```text
catalog::tests::contract::shipping_messages_format_without_fallback
crates/i18n/src/catalog/tests/contract.rs:319:45
Failure { locale: "en-US", key: "terminal-exited-code", detail: "fixture case 0: unknown fixture argument code" }
```

这与前序报告相同，为 R5 已记录的 integer fixture／terminal key 问题；不在本 marker allowlist，未越界修复。shipping_catalogs_exactly_match_registry、shipping_messages_have_matching_variables、registry_keys_are_unique_and_semantic 等均通过。

保留的早期失败／修复链：首次 import `icon`／`memo` 名称错误、后续 `nsh_base::icon` 不存在，已改为已核对的 `style::icon`／`computed`；首次 panel nextest 中 Appearance/System 与隐藏 Language/System AX 名冲突造成 Dark vs System，已用独立语言 System 名消歧并回归通过；search wrapper 曾调用不存在的 `transparent()`，已核对为 `transparent_black()` 并重跑全部 scoped 检查。日志包括 `r-settings-ck-initial.log`、`r-settings-ckt-initial.log`、`r-settings-nextest-final.log`、`r-settings-final3-exits.log`。这些是编译／测试缺陷，不是 agent/tool 启动失败；没有换 CLI 掩盖。

最终候选：

- `/tmp/octarium-modern-waves-20261112/r-settings-source-final.json`：12 文件 SHA256 manifest；自身 SHA256 `6b927afacb6aaa35c35ba230e49dcb4d56d9ba0238d54fa8f289ebc27d287b79`。
- `/tmp/octarium-modern-waves-20261112/r-settings-owned-final.patch`：相对本 owner 实际开工副本的完整 delta；SHA256 `e0ecf394fea3ee88f2ea4a1fa080dce80b6247d462ada66781d6b75ade0ab452`。
- `/tmp/octarium-modern-waves-20261112/r-settings-preservation-final.json`：索引、非 owned tracked 路径、marker 外、最终源码绑定摘要。最后检查源码 hash 全部一致。

## 8. R5 整合、theme 请求与仍开放的 gate

1. **集成**：shell 挂载 sidebar/page/title；真实 theme button 才接 is_dark/toggle_dark；工作区仅隐藏、不卸载。保留会话／composer／terminal／file 宿主身份，不重放命令；Escape／overlay／焦点恢复按 shell owner 的既有契约复核。不要同时挂载 legacy panel 和 split projections。
2. **主题 recipe 缺口，不越界写 theme**：preview 的分类导航是 text-only，现有公开 `label_action` 自带图标；本轮严格复用完整交互 recipe，不偷偷手写新的按钮皮肤。其 selected raised／text 与 preview hover 底＋550 不完全相同。需要 R5/theme owner 提供语义明确的 text-only settings-nav recipe，维持完整 hover／pressed／focus／disabled／selected。
3. **精确 token 缺口**：原 mini-preview 仍沿用既有 `CONTROL * 2 = 64pt`，preview 4.6rem≈69pt；原三卡 gap／card inset／check geometry 也未引入本地魔数。search 输入现在用 SETTINGS_NOTE 12pt，preview .82rem=12.3pt；需要专用 settings search／mode-miniature 几何与 typography token 后才能逐像素对齐。没有改 theme 或拿不相关业务 role 冒充新 token。
4. **全局已知失败**：R5 修复 i18n terminal integer fixture；完整 workspace 验证仍由父级做。本 owner 没有重跑／宣称全 workspace clean。
5. **真实原生验收仍开放**：light／dark、1600／500、所有真实设置分类、长中英文、键盘 Tab／focus ring、IME marked-text、滚动／safe area、System appearance、AX selected／名称与实际 preference persistence 都要 live native 和浏览器基准并排审查。父已有 reference-settings 的浏览器截图不是本 native candidate 的通过证明。
6. **review gate**：本轮自审无范围内 blocker；独立 reviewer 尚未运行／签收，本报告不代签。保留 scoped 已完成与最终视觉未完成的区别。

## 9. 结构化验收报告

```acceptance-report
{
  "criteriaSatisfied": [
    {"id":"criterion-1","status":"satisfied","evidence":"Only 12 allowlisted view/README/own-i18n-marker files changed; exact additive sidebar/page/title/is_dark/toggle_dark APIs implemented, worker/selection/theme/manifests untouched; final6 scoped checks all pass."},
    {"id":"criterion-2","status":"satisfied","evidence":"Hash-bound 12-file manifest, owner-start delta, preservation record, retained/composition/reset tests and actual logs supplied; independent review/native gates explicitly remain open."}
  ],
  "changedFiles": ["crates/ui-settings/README.md","crates/ui-settings/src/view/navigation.rs","crates/ui-settings/src/view/navigation/tests.rs","crates/ui-settings/src/view/panel.rs","crates/ui-settings/src/view/panel/tests.rs","crates/ui-settings/src/view/fonts.rs","crates/ui-settings/src/view/locale.rs","crates/ui-settings/src/view/preset.rs","crates/ui-settings/src/view/syntax.rs","crates/i18n/src/message.rs","crates/i18n/locales/en-US.ftl","crates/i18n/locales/zh-CN.ftl"],
  "testsAddedOrUpdated": ["crates/ui-settings/src/view/navigation/tests.rs","crates/ui-settings/src/view/panel/tests.rs"],
  "commandsRun": [
    {"command":"cargo ck -p octarium-ui-settings","result":"passed","summary":"final6 exit 0"},
    {"command":"cargo ckt -p octarium-ui-settings","result":"passed","summary":"final6 exit 0"},
    {"command":"cargo clippy -p octarium-ui-settings --all-targets -- -D warnings","result":"passed","summary":"final6 exit 0"},
    {"command":"cargo nextest run -p octarium-ui-settings --lib --no-fail-fast","result":"passed","summary":"34/34 passed, 0 skipped, final6 exit 0"},
    {"command":"cargo fmt -p octarium-ui-settings -- --check","result":"passed","summary":"final6 exit 0"},
    {"command":"cargo nextest run -p octarium-i18n --lib --no-fail-fast","result":"failed","summary":"20/21 pass; known terminal-exited-code unknown fixture argument code; unrelated to owned keys"}
  ],
  "validationOutput": ["final6 ck=0 ckt=0 clippy=0 nextest=0 fmt=0","9 changed Rust paths actively checked by LSP: 0 diagnostics","Final source manifest and delta SHA256 verified; all i18n outside own blocks unchanged; 659 unowned tracked paths preserved"],
  "residualRisks": ["Independent reviewer and final live-native/browser/multimodal acceptance remain open","R5 shell split-mount/workspace-retention integration not performed here","Theme text-only settings-navigation recipe and exact search/mode-miniature tokens require integration owner","Known unrelated i18n terminal integer fixture failure remains"],
  "noStagedFiles": true,
  "diffSummary":"Modern retained Settings sidebar/page/title with real appearance toggle and per-page reset, localized category search, composition guards, six scoped bilingual keys and tests.",
  "reviewFindings": ["No scoped implementation blocker found in self-review; independent reviewer pending","Known out-of-scope blocker: crates/i18n/src/catalog/tests/contract.rs:319 terminal-exited-code fixture"],
  "manualNotes":"HANDOFF_READY means local source handoff only. noStagedFiles means no NEW or changed staged paths; the 630 pre-existing staged paths and index bytes are preserved. Output path overrides repository report destination."
}
```
