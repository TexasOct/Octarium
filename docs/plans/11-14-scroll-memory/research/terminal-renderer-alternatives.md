# 终端遮挡交互与渲染路径调研

调研日期：2026-11-15。范围为当前工作树、锁定的 NSH 0.5.1 源码及官方文档。
本轮只调研，不修改终端、菜单或宿主实现，不切换渲染器。

## 结论

1. **已经确认绘制可见性和输入命中不是同一个开关。** 当前默认 AppKit 路径在菜单遮挡时降低终端显示需求，但终端原生组件处理 `displayActive=false` 的方式是释放显示帧并重绘，而不是隐藏整个 NSView；其鼠标事件入口仍存在。
2. **尚不能据此认定原生终端抢走了菜单点击。** NSH 的 AppKit 根视图先执行自己的拾取；标准菜单通过 overlay 挂载，正常情况下应优先于终端命中。需要真实窗口中的拾取结果和事件接收者，才能解释“菜单可见但不可交互”。
3. **更换渲染器不是已经得到证据支持的交互修复。** 当前 GPUI 宿主也只是嵌入同一个 AppKit 终端视图，并未把终端变成 GPU 字形渲染器。NSH Canvas 在 GPUI 后端主要走 CPU 栅格化与纹理上传，同样不能直接等同于更高效的 GPU 终端。
4. **性能研究优先考虑保留输入宿主、优化绘制。** 跨帧字形／行缓存及 damage 绘制可以作为独立实验，不必先重做 IME、选择、输入回执和终端生命周期。是否值得实施仍需当前版本的原生 A/B 数据。

未复现并定位原始交互故障，未进行原生点击、IME 或性能验收。以下区分源码事实、候选原因与后续验证。

## 1. 当前路径：显示需求与命中

### 1.1 菜单如何影响终端

- `crates/ui/ui-theme/src/occlusion.rs:70–88`：窗口内的遮挡 lease 计数。菜单内容的 guard 持有 lease；关闭后的退场期间也需要正确保留和释放。
- `apps/octarium-client/src/nsh/ui/hosts/terminal.rs:174`：显示需求使用 `visible && !occlusion.blocked()`。同文件 `:227` 的外层隐藏条件只针对 pane 自身的 `visible`，不是遮挡 lease。
- `crates/ui/ui-terminal/src/view/body.rs:690–717`：向原生宿主发送 `occluded` 和 `displayActive`；后者保留 composition pin，IME 合成中不能简单视为“遮挡即清屏”。
- `crates/ui/ui-terminal/src/view/platform.rs:1099–1125`：AppKit 组件处理 `displayActive`，非活动时释放显示帧并请求重绘；没有用该属性调用 `setHidden`。当前该组件没有对应的 `occluded` 处理分支。
- `crates/ui/ui-terminal/src/view/platform.rs:280`、`:659`：原生鼠标与滚轮处理入口独立于上述显示开关。

因此，**终端画面消失不构成它已经退出原生命中的证据**。同时也不能反向推导它一定会覆盖标准菜单的命中。

### 1.2 为什么还不能确认“点击穿透到终端”

锁定依赖源码位于本机 Cargo registry，以下路径省略 registry 根目录：

| 源码位置 | 可确认的行为 |
| --- | --- |
| `nsh-platform-macos-0.5.1/src/view.rs:1218–1252` | 根视图 `root_hit` 查询 NSH 的 `native_at`；未命中原生组件时返回根视图，交由 NSH 处理。 |
| `nsh-platform-macos-0.5.1/src/input.rs:3090–3112` | `native_at` 先执行 NSH `pick`，只有拾取结果属于 native 节点才返回其原生视图；还检查原生视图未隐藏和边界。 |
| `nsh-platform-macos-0.5.1/src/input.rs:1311–1398` | 拾取遍历和 `can_target` 共同决定目标，不能仅依据终端 NSView 是否存在判断。 |
| `nsh-platform-macos-0.5.1/src/view.rs:2215–2223` | `can_target` 排除隐藏、`PointerEvents::None` 和退场中的视图等。 |
| `nsh-core-0.5.1/src/core/overlay.rs:440–500` | popup 挂到 surface／最近 modal 的 overlay 根。 |
| `nsh-core-0.5.1/src/core/mod.rs:6411–6463` | 普通节点重排时保持在 overlay 之下。 |
| `nsh-base-0.5.1/src/menu.rs:1266–1295` | 标准桌面菜单使用 `overlay()`，并注册菜单角色、定位、取消和外部点击处理。 |

原生组件在同一包装视图内部有自己的子视图顺序，但这不足以证明它高于挂在 overlay 根的标准菜单。还需确认故障中的具体菜单是否确实走这条标准路径。

### 1.3 GPUI 路径的区别与证据边界

`apps/octarium-client/src/nsh/gpui/native.rs:50–86` 创建 native composition surface，并把原 AppKit 组件的 NSView 加入其中。
同文件 `:145–157` 接收 `occluded`，调用 `set_visible(placed && !occluded)`；`:169` 拒绝遮挡或未放置时的迟到 `restoreFocus` 请求。

这与 AppKit 组件仅清空显示帧的行为确实不同。但本次未完成 GPUI 底层 `set_visible(false)` 到平台鼠标命中的追踪：一次只读追踪超时，不能将“隐藏必然同步移出命中”写成已验证结论。

官方 GPUI 文档对 native web view 的叠放限制也不能直接推广到本项目自定义终端 surface。

## 2. 交互故障的候选原因与证伪方法

| 候选 | 现有证据 | 需要观察什么才能确认／排除 |
| --- | --- | --- |
| 终端清空画面但原生输入仍接收菜单区域事件 | 显示开关不隐藏 NSView；鼠标入口仍在 | 菜单稳定展开后，重叠坐标的 NSH `pick`、`native_at`、AppKit `hitTest` 和实际事件接收者。若菜单先命中，该解释不足。 |
| 特定菜单的 portal、层级或交互状态不正确 | 标准 overlay 设计应当在上；尚未核对故障菜单的运行时挂载 | 同一菜单在终端区域内外分别点击；核对真实 overlay 父节点、边界、pointer-events、退场状态。 |
| 遮挡 lease 或菜单开关时序使可见与可交互状态错位 | 有 lease 与退场保留机制，但没有故障现场事件序列 | 对齐 menu open/close、lease 计数、popup mounted/dying、终端 `occluded/displayActive` 时间线；区别稳定展开与退场动画。 |
| AppKit 与 GPUI native surface 的事件路由差异 | 两个宿主处理遮挡的方式不同 | 先确认实际运行宿主，再分别复现；不能用另一宿主的 headless 结果代替。 |

现有 headless 菜单测试、遮挡 lease 测试及终端显示帧保留测试没有共同覆盖“真实原生终端与 popup 重叠后的鼠标接收者”。测试通过不能关闭这项原生验证。

建议的最小复现记录：

1. 宿主类型、客户端构建版本；菜单种类、触发入口和展开后的截图。
2. 空终端、持续输出终端、普通非终端 pane 各一次；不先更换渲染器。
3. 菜单与终端重叠／不重叠的菜单项，分别记录 hover、点击、滚轮，以及键盘方向键和 Enter。
4. 稳定展开、关闭退场、再次展开分别记录，避免将关闭动画当成常态失效。
5. 对齐 popup 命中、native 命中、lease、显示属性、first responder 和实际处理事件的对象。

这些是后续验证计划，本轮没有添加诊断代码或执行原生自动化。

## 3. 当前终端绘制与已知成本

`crates/ui/ui-terminal/src/view/platform.rs:382–384` 的 `drawRect` 不使用传入 dirty rect；`:795–995` 绘制当前有界 frame 的背景、字形、装饰、光标和 IME。
当前有 draw-local 的小缓存与背景 run 合并，但没有跨帧字形／行／raster 缓存或基于 dirty rect 的局部绘制。

显示轮询约为 16 ms，但不能说“每 16 ms 无条件重绘”：
`crates/ui/ui-terminal/src/view/platform.rs:1222–1257` 会跳过未变化的通知。
传输也不是逐格 JSON：当前使用 typed shared-Arc latest-only mailbox，JSON 只携带 mount／sequence／generation 引用信息，详见 `crates/ui/ui-terminal/README.md:74–88`。
不能将旧逐格编码的假设作为重写理由。

已有测量仅能支持较窄的结论：

- `docs/plans/11-14-scroll-memory/integration.md:55–74` 的 24×80 合成场景中，背景 fill/setFill 从 1,920 降至 24，无效 decoration setFill 从 1,920 降至 0，字形属性字典从 1,920 降至 1；glyph／NSString 构造仍为 1,920。
- 同处记录 216 组离屏背景 bitmap byte-exact 比较。这证明相应绘制语义，不证明当前真实窗口 CPU、输入延迟或 GPU 性能提升。
- `docs/plans/11-14-scroll-memory/terminal-memory.md:202–212` 的 22×66 记录包含 capture Vec capacity 58,080 bytes、protocol Vec 引用容量合计 198,760 bytes、String 引用容量合计 2,904 bytes。这些不是全进程唯一堆占用，不能直接相加作为 renderer 内存。

## 4. 渲染方案比较

| 方案 | 可能收益 | 主要成本／风险 | 本轮判断 |
| --- | --- | --- | --- |
| 保留 AppKit 输入宿主，优化当前绘制 | 跨帧字形／行缓存、背景批处理、damage 绘制；不必重做输入协议 | 缓存失效必须覆盖字体、缩放、主题、选择、宽字符、光标和 IME；要测 CPU 与缓存增长 | 优先作为可隔离、可回退的性能实验；不宣称自动修复菜单命中。 |
| 用 NSH Canvas 承接绘制，输入另行保留／适配 | 画面可参与 NSH 场景组合；可拆静态与动态部分 | 每次 drawing 变化需要重新记录；AppKit 与 GPUI Canvas 后端成本不同；IME 和鼠标仍需宿主协作 | 不是现成 terminal 组件，也不是已证明更快的替换。 |
| 专用 GPUI 场景／glyph-atlas 终端 renderer | 可设计批量字形、damage、统一 scene 层级 | 新的字体 fallback、宽字符、emoji、裁切、输入法定位、选择及生命周期验收面；还要保留 AppKit 路径或明确迁移范围 | 改动最大。没有原生 A/B 数据前不建议因本次点击问题直接启动。 |

### Canvas 不是自动 GPU 字形渲染

官方 Canvas 文档说明：Rust 记录一次 drawing，以一个操作传给平台；drawing 改变时重录，建议拆分静态与动态层。它没有提供终端模拟器、终端输入协议或终端性能保证。

锁定源码进一步区分后端：

- `nsh-platform-macos-0.5.1/src/canvas.rs:1–32`：Core Graphics 向 content layer 回放，可缓存静态前缀为 CGLayer；频繁绘制时有异步策略，但同样有图形内存和 Metal 合成成本。
- `nsh-platform-gpui-0.5.1/src/canvas.rs:1–62`：主要以 tiny-skia 在 CPU 栅格化为 pixmap，再以 tile 上传纹理；部分不能取得轮廓的字形有 GPUI 绘制 fallback。这里不是把所有 Canvas 文本直接映射为 GPU 字形 atlas。

因此应实测 recording、shaping、raster、upload 和 present 成本，不能只依据 API 名称选择。

### 任何替换都必须保留的边界

- 终端 parser／历史／PTY 生命周期仍由原 owner 负责；隐藏或缓存淘汰不是关闭会话。
- mount、generation、sequence 隔离，以及输入字节、几何／stroke 回执和无重放规则。
- `NSTextInputClient` 的 UTF-16 marked range、合成定位、提交与取消；遮挡不能破坏正在进行的 IME custody。
- 选择、拖动与释放、鼠标模式、滚轮、剪贴板、焦点恢复和辅助功能。

## 5. 推荐顺序（尚未实施）

1. **先定位交互**：在当前宿主中确定可见菜单区域真正命中了谁。若是命中／时序问题，做局部修复与原生回归，不把它包装成 renderer 性能改造。
2. **再建立绘制基线**：同一构建、相同终端尺寸／字体／scale，覆盖静止、快速输出、TUI 局部刷新、滚动、选中、IME、菜单遮挡及反复切 tab。记录 frame/draw 次数、主线程 CPU、分配、footprint、绘制及输入延迟；GPU 数据单列。
3. **先比较 paint-only 优化**：逐项尝试缓存或 damage，限定缓存预算与失效规则，同时验证两种宿主。收益不达标再考虑 Canvas 或专用 renderer 的小型原型。

## 一手资料

- [NSH native components](https://nsh.dev/docs/native-components.md)：容器、原生视图与输入的公开契约。
- [NSH Canvas](https://nsh.dev/docs/canvas.md)：recording、文字与性能建议。
- [NSH GPUI backend](https://nsh.dev/docs/gpui/)：scene 输入及 native web view 的限制；不扩展成对所有自定义 surface 的保证。
- 项目内及 Cargo registry 的锁定源码位置见各节。线上文档用于公开契约，实际实现判断以本轮读取的 0.5.1 源码为准。
