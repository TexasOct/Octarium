# 生产 UI 组件清单与提炼记录（已退役）

> **2026-11-09 退役**：本清单统计的 `octarium-component` 控件包已随 GPUI 渲染器移除而删除
> （快捷径策略迁到 `octarium-domain::settings::shortcuts`，其余控件无替代所有者）。
> 下方内容保留为当时的使用点记录；`scripts/ui-component-inventory.mjs` 采集器对当前源码
> 不再有输入，重新启用前不要把它当作现行清单。

本清单统计当前生产源码中的静态使用点，并据此决定样式归属。
它不统计运行时实例、屏幕上同时出现的控件数量或渲染频率。
完整位置和校验信息见[生成快照](ui-component-inventory.json)，
采集器见 [ui-component-inventory.mjs](../../scripts/ui-component-inventory.mjs)。

当前共享视觉目标已转为 [Quiet](../../docs/spec/ui/ui-style-system.md)，`MaterialTokens` 仅保留兼容 API
名称。主题已更新，共享配方分阶段采用；本清单的既有静态使用量与历史验证不证明
全部业务覆盖已迁移。下列 JSON 是既有采集快照，Quiet 源码修改后的 hash 校验需由
后续采集确认；本次文档同步不重生成快照，也不把 preview 检查称为原生验收。

## 统计口径

- 扫描 `apps/*/src` 与 `crates/ui-*/src` 的生产模块树，当前覆盖
  **15 个包、16 个 lib/main 入口、208 个 Rust 文件、212 个模块**。
- 分别遍历库与可执行入口；不因为同包先访问了 `lib.rs` 就跳过 `main.rs`。
- 排除 `cfg(test)`、test-support 专用子树及测试函数。平台条件保留为源码候选，
  因此跨平台分支不是某一平台的运行时控件数量。
- 按文件和 AST 源码位置去重。同一文件经多个入口或 `#[path]` 模块访问，
  不重复计入；同一行的不同构造表达式仍是不同静态使用点。
- `octarium-component` 内部实现和视图自身构造另列，业务使用量不加上这些记录。
  同名模块指向不同条件文件或同一源码位置出现分类冲突时，工具失败并要求复核。
- 状态对象、样式配置和绘制原语分层统计，不把 `EditorState`、`ListState`、
  `ButtonCustomVariant`、`div()` 等混成一个“组件总数”。
- `.icon()`、`.tooltip()` 等是独立的方法/插槽声明。它们与显式子控件构造可能
  重叠，不与构造数直接相加。菜单同名方法还可能是面板命令提供者的转发，
  不能把所有 `.dropdown_menu()` 当成新建菜单。

下面的“使用点”取快照的 `businessUsage`：包含功能、Framework 和共享消息/文字
渲染层，排除基础配方实现与已识别的自身构造。各族之间也不相加为实例总数，
因为父组件本来就可能渲染清单中的子组件。

## 高频控件之外的实际使用

| 组件族 | 生产使用点 | 文件 / 包 | 当前归属与提炼结论 |
| --- | ---: | ---: | --- |
| Icon，显式构造 | 28 | 16 / 8 | 使用 Lucide 家族；导航、正文、状态、附件等角色不同，保持各自槽位与语义颜色 |
| Select | 5 | 5 / 3 | 4 处共享配方调用、1 处 Files 紧凑实现；状态和命令仍由使用方保留 |
| Dock Tab | 2 | 2 / 2 | 本轮统一到 `pane_tabs::dock_tab` |
| Dock Tabs | 2 | 2 / 2 | 本轮统一到 `pane_tabs::dock_tabs` |
| Editor | 2 | 2 / 2 | Files 编辑器与 Settings 语法预览用途不同，不统一缓冲区、行高或 readonly 策略 |
| List | 1 | 1 / 1 | 会话模型目录，使用 Kit List 与功能 delegate |
| ListItem | 2 | 2 / 2 | 文件树行与模型列表行，保留各自列与选择语义 |
| Tree | 1 | 1 / 1 | Files 导航树；子代理树是领域自定义视图，不是第二个 Kit Tree |
| Spinner | 3 | 3 / 3 | 导航/预览加载与工具状态的密度、颜色不同，保留 Kit 默认及功能状态样式 |
| ProgressCircle | 1 | 1 / 1 | 会话上下文用量，不作为通用 loading spinner |
| SelectableText | 4 | 3 / 2 | 保留原始文本、选择与 Copy 契约，避免包装成普通 Label |
| TextView | 4 | 1 / 1 | 由 ui-text 管理 Markdown 与纯文本渲染 |
| ImageTile | 2 | 2 / 1 | ui-message 的缩略图/画廊组合；解码、缓存及查看器保持原所有者 |

字体页的循环会生成多个字段，语法主题循环会生成两个字段；表内仍各计一个
静态使用点。上表没有将循环次数或某个状态下的行数当成新增组件。

| 基础设施或绘制入口 | 静态使用点 | 归属 |
| --- | ---: | --- |
| DockArea / DockSkin | 各 2 | Framework 与 Workspace；保留布局引擎、注册与生命周期 |
| Root | 1 | Framework window，保持窗口级设施所有权 |
| `h_resizable` / `resizable_panel` | 1 / 3 | Shell 分栏与尺寸偏好 |
| 基础虚拟列表 `list()` | 2 | ui-message 的会话滚动与兼容路径 |
| `img()` | 4 | 真实图片绘制；不再与 ImageTile 使用点相加为图片总数 |
| `canvas()` | 8 | 终端、文本与消息等自定义绘制/测量，不统一成无语义 Canvas 包装 |

代表源码：
[Files 导航](../../crates/ui-files/src/navigator.rs)、
[Files 编辑器](../../../crates/ui-files/src/editor.rs)、
[模型目录](../../../crates/ui-sessions/src/panel/settings/model.rs)、
[会话状态](../../../crates/ui-message/src/information.rs)、
[Markdown](../../crates/ui-text/src/markdown.rs)、
[终端绘制](../../../crates/ui-terminal/src/panel/paint.rs)。
逐项位置以 JSON 快照为准。

## 已落实的提炼

### Dock 标签与标签条

[Framework renderer](../../../crates/ui-framework/src/dock/skin.rs) 与
[Workspace renderer](../../../crates/ui-workspace/src/dock/material.rs) 的标签样式链相同。
现在共同使用 [pane_tabs](../../../crates/ui-component/src/pane_tabs.rs) 中的
`dock_tab` / `dock_tabs`，集中定义几何、排版、选中及 hover 表现。
Quiet 要求 Dock 使用中性 raised 选中填充、on-surface 文字和独立 hover；
共享配方采用不代表 renderer 内的全部表面覆盖或布局已经迁移。

`DOCK_TAB_HEIGHT`、`DOCK_TAB_MAX_WIDTH` 由
[主题尺寸层](../../crates/ui-theme/src/lib.rs)定义。
调用方每帧解析一次 `MaterialTokens` 并传给标签配方，保持原来的主题快照复用。
激活、可见位置映射、滚动、拖放、关闭目标和工具栏仍由原 renderer 管理。

### 决策操作行

确认表面与会话重命名共同使用
[`dialog::actions`](../../../crates/ui-component/src/dialog.rs)：末端对齐与相关按钮间距
集中定义。确认表面保留换行，重命名保留整行宽度和垂直居中；标签、验证、命令、
焦点恢复及模态关闭都留在原所有者。

### 命令按钮的实际样式采用

资源 Import/Reload 原来只是调用了共享 `button()`，随后又套回页面自己的
`outline` 与 `action_label`：固定高度、局部变体和自绘图文行仍覆盖公共表现。
这些 helper 已删除，两个命令现在使用共享 `action` 和标准 `icon` / `label`。

| 配方 | 生产调用点 | 当前采用 |
| --- | ---: | --- |
| `controls::action` | 2 | Settings 资源导入、重载 |
| `controls::quiet_action` | 5 | Files 大小写/替换操作、子代理刷新/复制工具栏 |
| `controls::selection_tile` | 2 | Appearance 模式预览、主题色板 |

这 9 处仍属于 Button 族，不能在 Button 总使用量之外再加一次。
选择卡片保留预览尺寸与切换语义，密集大小写控件保留 xsmall；普通资源命令
不再自行定义控件高度、颜色或内部排版。领域行、放置控件和 Model/Thinking
触发器的差异保留在明确的 owner 文件，并接受人工评审。

## 定义、间接使用与已采用必须分开

- `overlay::hover_card` 已有基础入口，但当前未发现生产调用，不能记作已经迁移。
- `pane_header`、`pane_tabs`、`pane_tab`、`pane_tab_icon` 的侧栏配方目前没有生产调用。
  本轮实际接入的是新提炼的 **Dock** 配方，不能用它们证明侧栏已经迁移。
- `menu::menu` 没有业务层直接调用，但有共享层内部调用，是菜单 adapter 的内部
  策略，不能把它误列成“生产未使用”。快照区分 `business`、`shared-internal`
  与 `definition-only`。
- Quiet 首波只统一主题与共享配方，不改 Shell、布局、会话结构、Composer、文件或
  子代理页面。字段动态 inset 底色、Kit 内部阴影/tooltip/动画的已知限制统一见
  [样式指南](../../docs/spec/ui/ui-style-system.md)，不计为已完成采用。
- Files 的 `LanguageChooser` 复用共享 `Choice` 数据，但仍有自己的 delegate、
  查询保持和紧凑 Select 样式。它没有使用 `selector::select` 的公共外框；
  相关历史采用描述已按当前源码纠正。

## 重复计数的处理结果

本次快照标记 **71 条**基础实现/自身构造候选记录，它们保留在分层证据中，
不计入对应族的业务使用量；这不是“71 个重复 UI 实例”。
另识别出 **7 组** tooltip 插槽内的显式 Tooltip 构造，二者不相加。
当前语料没有重复源码遍历记录；双入口和共享 `#[path]` 文件的去重行为由回归
夹具验证，而不是虚构已删除的重复数量。

工具同时验证：库和可执行入口都被访问、同文件多模块只计一次、基础构造不冒充
业务采用、未分类/已分类冲突均被报告、不同解析身份不被静默合并。
本地定义的身份包含文件及定义位置，同文件中的不同 `Widget` 定义不会被合并。
AST 位置单位通过含中文的探针确认，兼容转换按相同单位保留位置，并有中文回归。

## inline 与 macro

当前 **23 个**短小、纯表现的配方使用 `#[inline]`，保留普通 Rust 函数和
标准控件 builder。没有新增状态实体或另一套主题缓存，也没有给整页 render、
选择器同步和异步操作套用 `inline(always)`。

`#[inline]` 是编译器提示，不保证实际内联或变快；泛型配方还会通过单态化参与
编译。宏适合需要编译期声明展开的重复语法，不能把“宏展开”当作运行时性能证明。
已有主题 schema 宏属于这种声明用途。以后是否增加样式宏，应以代码可读性、
实际代码体积、构建时间和 release 模式的测量决定。
若引入控件/样式宏，还需增加相应调用点的采集规则，区分宏定义、调用和展开，
不能把三者混成新增控件数量。

本轮未测量帧时间、二进制体积或编译耗时增益，因此不声称获得了性能提升。
依据：[Rust inline 规范](https://doc.rust-lang.org/reference/attributes/codegen.html#the-inline-attribute)、
[macro_rules 规范](https://doc.rust-lang.org/reference/macros-by-example.html)。

## 刷新与验证

采集器是开发工具，需要已安装的 `@ast-grep/napi` 和 Rust grammar；
它不增加 Cargo 生产依赖，不自动安装包。可用外部开发工具目录，或通过
`--rust-library` 指定已有的 tree-sitter-rust 动态库。
当前验证使用 napi 0.51.0 与 lang-rust 0.0.7。

```bash
octarium_ast_args=(--module-root "$OCTARIUM_AST_MODULE_ROOT" --rust-library "$OCTARIUM_RUST_AST_LIBRARY")
node scripts/ui-component-inventory.mjs "${octarium_ast_args[@]}" --self-test
node scripts/ui-component-inventory.mjs "${octarium_ast_args[@]}" --json docs/spec/ui/ui-component-inventory.json --quiet
node scripts/ui-component-inventory.mjs "${octarium_ast_args[@]}" --check docs/spec/ui/ui-component-inventory.json --quiet
```

标准安装能直接解析两个包时可以省略外部路径参数。快照包含生产源码和采集器的
hash；`--check` 不改文件，源码或采集规则变化会使快照过期。

该工具不是 Rust 编译器：不展开宏，不推算依赖库内部生成的控件，不进行完整的
接收者类型/数据流推导。它记录若干经过夹具验证的语法兼容转换，保留源码位置；
本次模块缺失、AST 恢复和分类冲突均为零。其他不支持的语法或歧义会导致失败，
不能直接把失败运行的输出作为正式统计。样式改动还需相应 Cargo 检查和真实界面
交互验证；统计本身不构成视觉或性能验收。

### 统计与 inline 提炼阶段的验证范围

相关包的编译检查、严格 Clippy 和格式检查通过。执行的 Rust 回归为
Component 8、Theme 9、Workspace 14、Framework 57、会话重命名 1、App 66，
合计 **155 项通过**。会话只执行重命名用例，App 使用 `app::tests` 过滤器；
这不是完整 workspace 测试或既有会话全量失败的修复声明。
采集器回归夹具、快照 `--check`、清单与 JSON 的使用量核对也通过。
原生窗口视觉、系统可访问性和 release 性能基准未在本轮执行。

### 按钮样式续迁移的验证范围

相关包的严格 Clippy 与格式检查通过。执行 Component 8、Settings 26、Files 49、
Subagents 54、UI architecture 17，共 **154 项通过**。
新增测试将真实资源按钮与共享标准动作对照，覆盖中英文、浅深色、窄窗口与
较大字号，验证按钮高度、可访问名称/角色和内容区域边界；已有资源 worker、
选择卡片、搜索及子代理测试验证原有行为。该比较不代替颜色/字形的原生截图验收。
