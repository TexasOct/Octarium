# Modern 风格预览的 GPUI 原生可行性

调研日期：2026-11-04。状态：源码调查与建议，**未实施、未做原生窗口验收**。

本轮只核对当时安装依赖、Octarium 源码与版本对应的 API；没有修改 Rust、依赖、
正式视觉契约或浏览器预览，也没有启动原生实验。

2026-11-06 随旧样式计划合并搬入本目录，以下保留为 **GPUI 历史能力对照**，
不再维护独立 GPUI 换肤实施队列，不代表 NSH 材质能力或原生验收通过。
当前范围见[合并计划](../README.md)，NSH 的 WithinWindow／透明窗口差异见
[NSH 能力说明](../nsh-feasibility.md)。

## 结论

**当前 GPUI 栈具备实现主要视觉效果的能力，不必先升级框架或 fork 渲染器。**
适合的方案是：macOS 整窗原生背景模糊 + 局部带 alpha 的背景填充 +
高不透明度阅读区与实底输入／弹层。面板边框、窄间隙、圆角和紧凑标题栏都可
通过现有 Shell／Dock 呈现接口实现，不需要重建 Dock 或会话状态。

这不等于与 CSS 逐像素等价。当前安装版本没有公开的逐元素 backdrop-blur
或 Liquid Glass API；系统窗口材质没有暴露 CSS `blur(28px)` 一样的半径控制。
Windows／Linux 的实际效果与降级必须另行验收。

## 1. 实际依赖，而不是最新版本推测

- 根 `Cargo.toml:45` 声明 `gpui-kit = "0.8.1"`；这是兼容范围，不是等号锁定。
- `Cargo.lock:2392,2434,2806,2838` 分别确认 Base／Component／Kit 0.8.1、
  `gpui-pre` 0.3.10。Kit 将后者作为 `gpui` 依赖重新导出。
- 当前 Desktop 使用默认 Component／Assets；测试增加 test-support；没有选择
  可选 `gpui-fast`。锁文件含可选包不代表生产使用它。
- 以下能力判断来自安装的 **0.8.1／0.3.10**，不以最新主分支或未合并提案为依据。

依据：[根 manifest](../../../../Cargo.toml)、[锁文件](../../../../Cargo.lock)、
[Desktop manifest](../../../../apps/octarium-client/Cargo.toml)；安装源见 §7。

## 2. 对照当前 preview

| 预览效果 | 当前栈判断 | 原生实现边界 |
| --- | --- | --- |
| 暖石墨配色、低饱和强调、细边框、圆角 | 可实现 | 进入 Theme 语义角色，不在 feature 写原始颜色 |
| 42px 顶栏、约 39px 面板头 | 可实现 | 42px 原生带已存在；面板头按产品尺寸、缩放和文本约束校准 |
| 独立面板、约 6px 间隙、可拖动分栏 | 有现有呈现接口 | 改 Shell 与 Dock skin，保留布局身份、restore 与拖动命中区 |
| 外壳透出真实桌面／其他窗口 | macOS 源码支持 | `Transparent` 或 `Blurred`，并移除遮挡它的实底层 |
| 模糊桌面背景 | macOS 源码支持 | 系统 `NSVisualEffectView`，不是 CSS 的固定 28px 模糊 |
| 运行中通透开关 | API 支持 | `Window::set_background_appearance` 不要求重建窗口 |
| 50–95% 不透明度滑块 | 可用背景 alpha 实现 | 调整填充颜色的 alpha，不调整整窗／父节点 opacity；不是模糊半径 |
| 阅读区高不透明度，输入／菜单实底 | 可实现 | 分离阅读、chrome、composer、overlay 的材质角色 |
| 单个弹层模糊其下面的聊天内容 | 安装版无公开直接接口 | 不是当前实底弹层目标；不要将整窗 blur 误称为逐元素 blur |
| 原生 Liquid Glass 折射／透镜 | 安装版未提供 | 当前 Modern 方向不需要，不建议为此引入渲染器 fork |
| 三平台完全一致 | 未证明 | 不支持材质时退回完整的不透明主题 |

预览依据：[`modern.html`](../../../previews/modern.html) 的 token／material 部分
（约 16–95 行）与 `.application`／面板布局（约 125–175 行）。
浏览器的 SVG 是演示背景；原生方案不读取、复制或绘制用户壁纸。

## 3. 原生透明链路：一个开关不够

现有链路是 `ui-shell::app_window_options()` → `ui-app::launch` →
`ui-framework::WindowHost::open()` → Kit Root → Shell → Dock／feature。

必须协调三层：

1. **窗口 backing**：`WindowOptions::window_background` 当前默认 Opaque。
   透明标题栏只是标题栏配置，不代表整个窗口透明。macOS 0.3.10 后端会根据
   appearance 更新 renderer transparency、NSWindow opaque/background，并在
   Blurred 模式下把原生 effect view 插在内容下方。
2. **Kit Root**：Component 插件在 Root surface 上绘制
   `cx.theme().tokens.background`，现有它是不透明的。
   Base Root 实现 `Styled`，而且顺序是 plugin style → instance style → decorator；
   因此可在窗口 Root 上局部覆盖背景，保留正常 Root、焦点和 overlay 机制。
   不必为了透明而移除 Root，也不必把全局主题背景改透明。
3. **Shell／Dock**：Shell 的全尺寸 `.bg(tokens.outer_canvas)` 仍会遮挡窗口材质；
   Dock split frame／tab frame／content frame 也各自绘制背景。
   需要逐层指定哪些是透明通道、哪些是染色层、哪些必须实底。

推荐只在一个指定层负责外壳染色。多层重复绘制 72% 背景会叠加变得更不透明，
不能机械把同一个 alpha 赋给 Root 和 Shell。正文、文字、图标、光标不要随父层
一起变透明；弹层也不能复用带 alpha 的 chrome 角色。

生产定位：

- [`ui-shell/src/chrome.rs:121–140`](../../../../crates/ui-shell/reference/chrome.rs)：窗口 options。
- [`ui-framework/src/window.rs:35–49`](../../../../crates/ui-framework/reference/window.rs)：安装标准 Root。
- [`ui-shell/src/view.rs:772–781`](../../../../crates/ui-shell/reference/view.rs)：Shell 全尺寸画布。
- [`ui-framework/src/dock/skin.rs:235–337`](../../../../crates/ui-framework/reference/dock/skin.rs)：split、tab、content 呈现入口。
- [`ui-theme/src/lib.rs:273–284`](../../../../crates/ui-theme/src/lib.rs)：现有颜色角色映射。

## 4. macOS 材质限制

安装的后端使用 `NSVisualEffectMaterial::UnderWindowBackground`、
`NSVisualEffectBlendingMode::BehindWindow`、`NSVisualEffectState::Active`。
随后递归去掉背景 tint 与 saturation，保留模糊。因此我们的暖色调主要应由
GPUI 填充提供，不能假设系统材质替我们匹配预览颜色。

本机为 macOS 27.0。安装源已包含“旧 Selection 材质在 macOS 27 没有
CABackdropLayer”的针对性替换注释，不能把网上旧问题直接套用为本项目一定
无法模糊。反过来，源码存在该处理也不证明当前机器视觉已通过。

未发现该后端显式处理 Reduce Transparency；这是源码搜索结论，不证明系统
会或不会自动处理。后续必须实测减少透明度、增加对比度、失焦、全屏、Spaces
切换、窗口拖动／缩放及不同桌面背景，必要时增加产品侧不透明降级。

原生外窗圆角、阴影与 traffic lights 应优先由系统／现有 chrome 控制；不要把
HTML 外围的桌面留白、假 traffic lights、网页窗口阴影照搬进应用内容。

## 5. Octarium 需要的工程变更

这不是升级依赖的任务，主要是呈现角色和设置接线：

1. **先明确契约变更**：当前 `DESIGN.md` 与 UI style contract 要求不透明表面，
   palette 测试也检查不透明颜色。Modern 的通透仍是浏览器例外；不要直接
   取消全部不透明断言。可保留基础 palette，另增范围明确的窗口材质投影。
2. **Theme**：让 shell tint、pane surface、chrome、composer、overlay 各有清晰角色。
   目前 `surface_container_high` 兼作 chrome 和 popup；两者需要不同透明策略。
3. **Framework／Shell**：通过公开 Root 样式接缝和窗口 API 应用材质；Shell
   与 Dock skin 实现 inset frame。平台能力留在窗口边界，不进入会话业务。
4. **Settings／App／Domain／持久化 owner**：正式保存材质模式／不透明度需要
   新的中立偏好值、默认／重置／旧数据兼容、保存失败和启动恢复。
   当前 preview 的页面状态不等于已有这些能力。
5. **已有窗口同步**：目前 AppView 的设置处理是窗口本地队列；持久化回执不广播
   新偏好。若材质设置全局生效，需要明确向所有已打开窗口 fan-out。
   Theme 的全局刷新不会自动替每个 NSWindow 调用窗口材质 API。

对应入口：`crates/ui-app/src/app/native.rs:77–83,197–247`、
`crates/ui-settings/src/state.rs:9–24,61–75`、
`crates/ui-theme/src/apply.rs:19–53`、
`docs/spec/ui/ui-style-system.md:82–85`、
`crates/ui-theme/src/palette/tests.rs:112–118`。

已有迁移计划中“共享内容卡片／单卡片”的描述早于本轮 Modern 独立面板，正式实施
前应统一这部分目标，不能同时将两种结构当作验收要求。

## 6. 建议的下一步验证，不等于本轮已完成

先做**隔离的 macOS 原生材质 spike**，不接真实会话，不改 Dock 保存格式：

- 标准 Kit Root + 透明通道 + 一个染色 shell + 一个阅读 pane + 实底输入／菜单。
- 比较 Opaque／Transparent／Blurred 三态，运行中切换；调整背景 alpha，
  确认文字／光标不变淡、阅读内容不被桌面噪声影响。
- 记录浅／深主题与复杂桌面背景截图，验证拖动、缩放、全屏、系统辅助显示设置。
- 再把边框／gap 接入现有 Shell 与 Dock skin，检查拖动命中区、最小宽度、
  tab identity、草稿、焦点、IME、滚动与 restore 都不变。
- 分别测空闲、滚动长文、终端输出和多窗口的帧时间／GPU／能耗；不能仅凭
  原生 API 或“只模糊整窗”宣称免费或更快。
- Windows 11 可研究 Mica，Linux 按 compositor 能力单独验证；不具备能力时
  明确使用 Opaque。默认不承诺与 macOS 同材质或逐像素一致。

本轮没有运行构建、测试或上述 spike；源码核对不能替代 compositor 证据。

## 7. 版本固定的一手来源

安装源根目录为本机 Cargo registry；以下是实际检查的文件，不是 GitHub main：

- `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-kit-0.8.1/Cargo.toml:39–83,264–273,320–328`：默认／可选 feature、GPUI 与平台依赖。
- `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-0.3.10/src/platform.rs:2631,2861–2882`：窗口背景字段与五种 appearance。
- `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-0.3.10/src/window.rs:3075–3079`：`pub fn set_background_appearance(&self, background_appearance: WindowBackgroundAppearance)`。
- `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-macos-0.3.10/src/window.rs:1838–1880,3840–3917`：运行时 backing／effect view、原生材质和 layer 处理。
- `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-component-0.8.1/src/root.rs:718–736`：Root 默认背景与 border decorator。
- `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-base-0.8.1/src/root.rs:212–224,241–273`：Root::update、Styled 和样式优先级。
- `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-component-0.8.1/src/window_border.rs:145–154,188–190,279–297`：窗口边框没有额外全尺寸实底。
- `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-0.3.10/src/style.rs:180–323,354–378` 与 `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui-pre-0.3.10/src/scene.rs:222–231`：没有公开逐元素 backdrop 样式／primitive；BoxShadow 的 blur_radius 不是背景模糊。

可在线复核：[0.3.10 WindowBackgroundAppearance](https://docs.rs/gpui-pre/0.3.10/gpui/enum.WindowBackgroundAppearance.html)。
上游 [GPUI Kit backdrop materials 提案 #3598](https://github.com/longbridge/gpui-kit/issues/3598)
只是提案与作者外部分支说明，不作为已合并功能证据；其中旧 macOS 材质问题也须
与本机 0.3.10 实现区分。
