# 保留样式的 GPUI crate 移除可行性

> 状态：**历史**调查。下文的版本、源码路径、结论和测试数量限于原核对日期；当前 API 与进展从 [迁移入口](../README.md) 复核。

核对日期：2026-11-09；工作树 HEAD `d303aac` + 217 项已 staged 的迁移改动。
本轮是源码／依赖图核对与三项受控实验，**没有实施删除，没有原生验收**。
数值为核对时的行数计数，不替代门禁证据。

## 1. 结论

技术上可行，且比"继续双栈"更省；但不能"删完再说样式"。
分三点：

1. **样式几乎全是数据，能先搬走**。Modern 契约已在
   [`ui-theme/src/design.rs`](../../../../crates/ui-theme/src/design.rs)（186 行，零 GPUI）；
   旧 Quiet 样式表也已基本是字面量：`palette.rs` 的 8 个预设 × 明暗 × 约 27 role 全是 hex，
   并且已有 `theme_set_wire()` 把它序列化成 JSON。几何／字号是 `Pixels` 常量。
   真正**不能当数据搬走**的只有 `octarium-component` 的控件配方（约 3.2k 生产行，18 个控件），
   它们在 NSH 里应被 `nsh` 组件等价替换，而不是移植。
2. **移除是产品现状的自然结论，不是新增风险**。默认二进制只有 NSH；旧 GPUI 应用已无
   executable、且当前根本无法编译（见 §3 实验 E1）。删掉 GPUI crate 不会让任何
   "现在能跑的东西"消失，只会让**行为参考源码**和 **约 94k 行 GPUI 测试**消失。
3. **真正的约束是顺序**：未迁移功能的行为只存在于这些 crate 里。删除必须跟着
   [implement.md](../implement.md) 的 P3→P5 逐 feature 走；`octarium-component` 与
   `ui-framework` 在最后一个 feature 落地前不能删。反过来，README 里那条
   `clippy --workspace --all-targets --all-features` 门禁在双栈共存下**永远不可能为绿**，
   这条门禁本身必须随移除一起改。

## 2. 现在还剩什么

仍依赖 `gpui-kit` 的 13 个 crate（`cargo metadata` 口径；`ui-text`／`ui-message` 已改为只服务 NSH）：

| crate | 生产行 | 测试行 | 其中纯视图 | 其中提及 GPUI 但无 `impl Render` | NSH 侧是否已有等价切片 |
| --- | --- | --- | --- | --- | --- |
| `ui-sessions` | 14,919 | 48,430 | 2,037 | 6,909 | 部分（transcript/composer/permissions/queue/Stop） |
| `ui-app` | 10,876 | 13,979 | 4,825 | 5,166 | 部分（窗口根、无菜单／快捷键／Dock） |
| `ui-files` | 10,171 | 8,165 | 5,422 | 3,355 | 无 |
| `ui-subagents` | 5,805 | 6,841 | 3,234 | 1,904 | 无 |
| `ui-framework` | 3,498 | 616 | 1,249 | 2,154 | 无（Dock／panel／window host） |
| `ui-component` | 3,252 | 1,624 | 2,113 | 1,121 | 无（应替换不应移植） |
| `ui-terminal` | 2,756 | 2,343 | 993 | 976 | 无（`input_protocol` 已中立化） |
| `ui-syntax` | 2,284 | 2,089 | 0 | 1,137 | 无（`parsing` 已中立化） |
| `ui-settings` | 2,346 | 2,597 | 2,186 | 0 | 无 |
| `ui-workspace` | 2,681 | 1,893 | 1,345 | 1,078 | 导航模型已中立化并被 NSH 消费 |
| `ui-theme` | 1,558 | 963 | 0 | 1,373 | `design.rs` 已中立（185 行），GPUI 部分仅旧视图使用 |
| `ui-shell` | 1,221 | 1,142 | 1,120 | 0 | 部分（`app.rs` 根组装） |
| `ui-composer` | 627 | 0 | 617 | 0 | 有（`nsh/ui/editor.rs` + `controller/composer.rs`） |

合计剩余 **约 62.0k 生产行 + 90.7k 测试行**；NSH 客户端自身为 11,288 生产行 + 4,797 测试行。
另有 `crates/test-support` 与 `crates/client-daemon-tests` 以 GPUI test-support 充当测试宿主。

## 3. 三项实验证据

### E1 框架共存：真正卡住 `--workspace` 的是一条 syntect feature

`cargo ck --workspace` 在 `nsh-base 0.4.0` 处失败：
`Vec<parsing::parser::StateLevel> cannot be sent between threads safely`。

把 `crates/ui-syntax/Cargo.toml` 的 `syntect` feature 由 `default-onig` 改成
`default-fancy` 后重跑 `cargo ck -p octarium-client --no-default-features --features ui`：

- `nsh-base` 编译通过，图谱越过该点（实验后已还原 `Cargo.toml`，工作树无 diff）；
- 随后只剩旧 crate 自身对新 `ui-text`／`ui-message` 的过时 API 调用，例如
  `ui_sessions::panel::image_viewer` 里 `octarium_ui_message::image_viewer`（已删）、
  `ui_files` 里 `octarium_ui_text::markdown::preview::*`（已删）；
- 并暴露一个真实隐患：`gpui_kit` 与 `nsh_core` 的 prelude 同时提供 `AnyElement`，
  `ui-files` 出现 `nsh_core::…::AnyElement: IntoElement not satisfied`。
  **同一 crate 里两套框架 glob 导入会互相遮蔽**，这是共存状态下持续的成本。
- 过时 API 调用**至少 16 处**（`ui-files` 8 处、`ui-sessions` 8 处）；`ui-app`／`ui-subagents`
  依赖这两者，尚未构建到，实际总数只会更多。
- 代价：`cargo nextest run -p octarium-ui-syntax --lib` 出现 1 项失败
  （`reply_gate::…after_actual_successful_parse`，10s 超时），即 fancy-regex 的解析吞吐
  明显低于 onig。换成 fancy 会牺牲语法高亮性能。

结论：共存**可能**，但需要 (a) 改 syntect pin 并接受高亮变慢／重测，(b) 修全部过时 API 调用，
(c) 长期承担 prelude 冲突。这三项成本换来的只是"一个已经不能运行的旧应用能编译"。

### E2 门禁语义：`--all-features` 在双栈下必然红

最小工作区验证（临时目录，已删除）确认 Cargo 语义：
被 `exclude` 的 path 依赖不进入 `--workspace` 选择，但只要某个被构建的 crate 启用它，
它照样被编译、照样能让构建失败。

因此"把 `ui-*` 从 workspace members 摘出去"只能让**默认 + 非 all-features** 的
`--workspace` 变绿，而且还要一并处理 `crates/client-daemon-tests`（成员，直接依赖
`ui-app`／`ui-files`／`ui-terminal` 与 GPUI test-support）；否则它会把整条旧链路拉回来。
README 现行的
`clippy --workspace --all-targets --all-features -- -D warnings`
必然会重新启用 client 的 `ui` feature 并拉回整条旧链路。**这条门禁与"保留两栈"互斥**，
与删不删 crate 无关。

### E3 样式归属：NSH 只用到 `design.rs`

`apps/octarium-client/src/nsh` 对 `octarium-ui-theme` 的引用只有
`ui/style.rs`、`ui/material.rs`、`ui/native_editor/platform.rs` 里的
`octarium_ui_theme::design::*`。`ui-theme` 的 `gpui` 默认 feature
（`apply`／`palette`／`preset`／`fonts`／`icons` + `lib.rs` 的 `MaterialTokens`／
`spacing`／`sizing`／`shape`／`typography`）只服务旧视图。
NSH 当前**完全没有图标**：`nsh/` 下没有任何 icon/SVG 引用。

## 4. "保留样式"的准确含义与清单

旧 Quiet 样式由五层组成，只有第 4 层无法数据化：

| 层 | 现在的位置 | 可否脱离 GPUI 保留 | 搬走成本 |
| --- | --- | --- | --- |
| 语义色／调色板预设 | `ui-theme/palette.rs`（593 行，8 预设 × 明暗 × 27 role，全 hex；`theme_set_wire()` 已可序列化） | 可以，纯数据 | 小：换成中性 RGB 表，沿用 `design.rs` 的 `ColorPair` 写法 |
| 语义 token 视图 | `ui-theme/lib.rs` `MaterialTokens`（30 个 `Hsla` 字段）＋ `shape`／`spacing`／`sizing`／`typography` | 可以，数值化（`Pixels` → `f32`） | 小到中 |
| 字体偏好 | `ui-theme/fonts.rs`（83 行）＋ `octarium-domain::settings::fonts`（已中立） | 可以，只剩 family 表 | 小 |
| 图标家族 | `ui-theme/icons.rs`（259 行）＋ `resources/icons/*.svg`（83 个） | 数据可留；**注册机制要重写** | 小到中（NSH 侧还需新建图标通道） |
| 控件配方 | `octarium-component` 13 个模块（约 3.2k 行、18 个 `impl Render`、约 95 处样式调用） | 不能；NSH 用自身组件重述 | 大：等于 P4 的一部分 |
| 功能内覆盖样式 | 各 `ui-*` 内约 800 处样式调用（`ui-sessions` 169、`ui-files` 167、`ui-settings` 151、`ui-subagents` 118…） | 随功能迁移 | 随 P3–P5 |

也就是说"保留样式"的真实工作是：**先把 1–4 层抽成中性数据（约 1.3k 行，机械转换），
第 5 层随 feature 迁移重述，第 6 层随功能删除**。第 3 层的用户可见能力（主题预设选择）
目前只有旧实现有，NSH 的 `design.rs` 是单一 Modern 配色；若不抽取，删 crate 时会静默丢掉改色功能。

## 5. 三种移除路径

| 路径 | 做法 | 代价 | 何时可用 |
| --- | --- | --- | --- |
| A. 序列删除（推荐） | 每迁移一个 feature，删对应 crate + 其 spec／README／code-index 条目；最后删 `octarium-component`／`ui-framework`，再摘 `ui-theme` 的 `gpui` feature 与 `gpui-kit`／`gpui` 依赖 | 与 P3–P5 同一份工作量，无额外返工；风险是"先删后迁"顺序错 | 现在开始，按 P3 顺序 |
| B. 隔离（quarantine） | 先把样式 1–4 层搬到中立模块；`members` 显式列出并把 `ui-*` 放 `exclude`，标注"冻结参考、不构建"；门禁改成默认+nsh | 立刻让主门禁变绿；但旧 crate 变成不可验证的死源码，且 `--all-features` 仍需删除或改写 | 现在，1–2 天 |
| C. 恢复旧 API | 修 16 处旧调用、恢复 `image_viewer`／`preview` 等被删模块、改 syntect pin、长期处理 prelude 冲突 | 最贵：相当于把刚删掉的 14.6k 行 painter 重建一遍，还要养双栈 | 不建议 |

A 与 B 可以叠加：B 是 A 的过渡态，用 1–2 天换回绿色主门禁与"样式先落盘"的安全感。

## 6. 建议顺序

执行进度只在 [records.md](../history/records.md) 的 P6 节记录，本节保留顺序本身。

1. **样式先落盘（不删任何东西）**：把 `palette.rs` 的预设色、`lib.rs` 的几何／字号／形状、
   `fonts.rs` 的 family 表转成中性常量（放进 `ui-theme` 的新模块或 `design` 的兄弟模块），
   用现有 `theme_set_wire()` 的快照做一次性对照，确保 hex 与 Pixels 值逐个相等。
   图标保持 SVG 资产原地不动，只记录 family 规则。
   **已落地的部分**：配色（`quiet.rs`，8 预设 + 两套 27 role）已中立化并有逐值等于序列化结果的断言；
   几何刻意不镜像（Modern 已拥有），字体 family 与图标仍待处理。
2. **改门禁**：`cargo clippy --workspace --all-targets --all-features` 改为默认特征 +
   独立的 `--no-default-features --features ui` 检查（或在其随 crate 删除时同步移除）。
   否则仓里会一直有一条"无论如何都红"的命令。
3. **按 P3→P5 删**：顺序即反向依赖——`ui-composer`／`ui-shell`（NSH 已有等价）→
   `ui-workspace`／`ui-syntax`／`ui-terminal`（中立 seam 已完成，剩视图）→
   `ui-files`／`ui-subagents`／`ui-settings` → `ui-sessions` → `ui-app` →
   `ui-framework`／`ui-component`。每删一个，同步改 README／spec／code-index 与
   `client` 的 `ui` feature 清单。
   逐 crate 核对入站引用后的修正：**整包删除都要先等对应 feature 进 NSH**。例如 `ui-composer`
   虽是纯皮肤（644 行、无状态），其主要消费者是 `ui-app/src/app/creation.rs` 的工作区创建草稿，
   而 NSH 目前明确「不注册项目」；先删文件会让那段行为只剩记录。
4. **收尾**：`ui-theme` 去掉 `gpui` 默认 feature，删 `apply`／`palette`／`preset`／`fonts`／`icons`
   的 GPUI 版本（图标注册迁到 NSH 通道），从 workspace 删除 `gpui-kit`／`gpui`，
   再跑一次完整门禁确认没有残留传递依赖。

## 7. 风险

- **行为参考丢失**：`ui-sessions`（14.9k 生产行）与 `ui-app`（10.9k）承载最多未迁移行为，
  且 `docs/spec` 覆盖并不完整；先删等于把这些行为降级为"重新设计"。删除必须逐项对照
  [behavior-reuse.md](../design/behavior-reuse.md) 与 [behavior-evidence-2026-11-08.md](behavior-evidence-2026-11-08.md)。
- **测试净损失**：旧栈 90.7k 测试行对 NSH 4.8k。这些测试大多绑定 GPUI 宿主，无法 1:1 迁移，
  但其中控制器／策略类断言（draft、queue、close、revision）是可迁移的，应优先搬到中立
  owner 再删宿主。
- **样式静默丢失**：不先抽第 1–4 层就删 `ui-theme`，会丢掉主题预设与图标家族，且没有任何测试会失败。
- **命令面**：`client-daemon-tests` 与 `test-support` 以 GPUI 作为集成测试宿主，删除后
  socket 级测试需要新的宿主或改为纯 headless。

## 8. 复现

```sh
# 现状红点
cargo ck --workspace --locked --offline                     # nsh-base 失败
cargo ck -p octarium-client --locked --offline               # 绿
cargo nextest run -p octarium-client --lib --locked          # 158 通过

# E1：改 syntect feature 后旧图能越过 nsh-base（实验后已还原）
# crates/ui-syntax/Cargo.toml: features = ["default-onig"] -> ["default-fancy"]
cargo ck -p octarium-client --no-default-features --features ui
cargo nextest run -p octarium-ui-syntax --lib                # 1 项超时失败

# 依赖面统计
cargo tree -e features -i syntect -p octarium-ui-app --offline
cargo tree -e features -i nsh-base --offline
```
