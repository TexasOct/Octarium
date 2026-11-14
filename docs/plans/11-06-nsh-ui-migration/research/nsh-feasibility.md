# NSH 能力、风险与平台证据

> 状态：**历史**调查。下文的版本、源码路径、结论和测试数量限于原核对日期；当前 API 与进展从 [迁移入口](../README.md) 复核。

核对日期：2026-11-06；NSH 0.4.0。本轮是文档／源码可行性分析，**没有构建 NSH 原型，
没有手机、原生材质或新发布产物验收**。官方能力与 Octarium 已交付能力分开记录。

## 1. 总结

Modern 的色彩、文字、细边框、6pt 间隙、独立面板、12pt 圆角、用户气泡、工具行、
composer、文件／设置布局均可用 NSH 的 Rust UI 与组件组合表达。
响应式也有尺寸、布局与安全区基础，不需要为了手机再写一套完全不同的产品模型。

可行不代表直接移植。GPUI Kit 与 NSH 虽同属 Longbridge、风格接近，
但 `Entity`／`Render`／`Context` 与 NSH build-once component／Signal／Props 不是同一状态模型。
builder 链、布局词汇、组件概念和布局代数可以帮助迁移；不能把语法相似当成 API 兼容或工期承诺。

## 2. 能力与必须验证的差距

| 设计／行为 | 已有框架依据 | Octarium 验证／适配 |
| --- | --- | --- |
| flex／grid、间距、边框、圆角、颜色 | Rust typed styles，Taffy 布局 | token 映射、clip、显示缩放与一致边界 |
| 响应式 | Rust `window()`、`.on_layout(..)`、条件样式 | 集中布局快照、断点预算、大字／短屏；不能每个 feature 独立猜断点 |
| 安全区 | `.p_safe_area()`／`safe_area()` | 标题／导航已有 inset 时避免重复；软键盘合成实测 |
| 可变高长列表 | virtual list、stable keys、estimated size、follow end | streamed Markdown 行重测、prepend、暂停阅读、字体与宽度变化 |
| Markdown／代码 | TextView／Markdown、Editor、DiffView | 本项目 Markdown／ANSI／Mermaid／source copy／链接授权不由通用能力包办 |
| 编辑器 | 高亮、多光标、折叠、diagnostics／completion hooks | Kit buffer／undo／selection 迁移、保存 revision、语言资源；不宣称已有 LSP 接入 |
| Tree／数据视图 | Tree、DataTable 等组件 | exact resource identity、虚拟化、选择／键盘与长路径 |
| 面板／分割 | Dock、Resizable，布局概念接近 GPUI Base | domain schema 映射、未知 leaf、异步 close 前置准入；默认回调不能代替协议 |
| 覆盖层 | modal／popover／导航基础 | Tab 约束、topmost Back／Esc、锚点失效、恢复焦点与辅助技术；尚未验收 |
| 原生窗口 | titlebar、drag region、原生菜单／系统按钮 | 平台边界、每窗关闭事务；不移植预览假窗框 |
| 终端 | TUI 后端、terminal 风格控件、Canvas | **没有据此获得 PTY 终端模拟器**；独立 renderer 与协议门禁 |
| 移动运行 | Rust root 可运行 iOS／Android | 手机导航、键盘、输入、后台恢复、远程后端仍需 Octarium 实现 |
| Web | Rust → wasm + HTML/CSS | 浏览器传输、文件／剪贴板权限、线程／持久化限制与认证 |

NSH 列表文档支持 variable-height、stable `.keys(...)`、prepend 视口保持和
`.follow_end(px(40.0))` 一类跟随末尾能力；未测量行默认估值为 50pt。
这说明有合适基础，不证明 Octarium 的跨行选择、流更新和长 Markdown 已达性能目标。

## 3. 材质必须区分三件事

1. **半透明填色**：在窗内已有背景上混合 alpha。普通样式即可表达。
2. **窗内 backdrop blur**：模糊同一渲染／合成上下文中的后方内容。
3. **原生窗口穿透到真实桌面**：还需要非实底原生窗口、正确 blending 与系统合成。

NSH 的 `backdrop_blur` 不等于第 3 项已经可用。

| 后端 | 已核对的背景能力 | 本计划策略 |
| --- | --- | --- |
| macOS | NSVisualEffectView；普通 blur 核对为 WithinWindow／Popover | 窗内背景可试；真实桌面穿透需自有 host／原生试验，不承诺 CLI runner 已支持 |
| iOS | UIVisualEffectView；部分 glass 能力有更高 OS 要求 | 手机初版实底，若增加材质单独测可读性／耗电 |
| Android | backdrop blur API 31+；框架整体最低 API 28 | API 28–30 实底；31+ 也不默认开启高成本模糊 |
| Windows | Direct2D readback／Gaussian blur | 窗内效果与系统透明窗分开验；窗口透明模式会影响原生框架／阴影 |
| Linux | 无对应 backdrop filter 绘制支持 | 实底，不用透明填色伪装模糊 |
| GPUI 后端 | 不绘制对应 backdrop filter | 仅行为／布局试验，不作为材质验收宿主 |
| Web | CSS backdrop-filter | 浏览器支持／性能／背景范围不同；不等于系统桌面穿透 |

核对源码（本地 NSH HEAD `f8cfd1a6`）：
`/Users/texas/Workspace/nsh/crates/nsh-platform-macos/src/visual.rs:678-690`
设置 `NSVisualEffectBlendingMode::WithinWindow` 与 `NSVisualEffectMaterial::Popover`；
`/Users/texas/Workspace/nsh/crates/nsh-platform-macos/src/app.rs:708-743`
的普通 NSWindow 创建路径未提供本轮所需的透明配置。
不能沿用 GPUI 的 BehindWindow 调查结果，反过来认证 NSH。

`glassEffect` 的系统 glass 路径只适用于 iOS 26+／macOS 26+，不是全端通用材质。
本设计也不要求 Liquid Glass 折射。保留所选偏好和有效降级的模型见 [design.md](../design.md)。

## 4. 手机与 Web 的运行模型

官方文档确认纯 Rust root 能运行于 iOS、Android、桌面和 Web，不必携带 QuickJS。
Android 整 app 的 Rust runner 与 Android Java／Kotlin 嵌入 SDK 是不同路径；
SDK 示例以 TSX 为主，不据此推导任意 Rust root 的 Java 嵌入 API。

- iOS 原生嵌入可用 `AppView::run(Root)`；打包需要 macOS／Xcode／签名与 provisioning。
- Android Rust app 经 `libnsh.so` 与活动宿主运行；需要 SDK／JDK 等工具链。
  `adjustResize`／框架键盘避让与手工 padding 不能重复；configuration change 与进程重启分开处理。
- Web 使用 wasm；原生 background／blocking threading 不天然可用。
  手机／Web 不支持的桌面文件对话框、open／reveal／trash 路径需平台替代或明确不支持。
- Octarium 本地 Pi／Node、PTY、watch、Git、插件不能搬到浏览器／普通手机沙箱里继续运行。
  首发手机与 Web 面向远程开发机，不能把“离线仍能看 draft”写成“离线能继续执行代理”。

## 5. 平台与发布边界

| 端 | NSH 文档运行基线 | 官方打包能力 | Octarium 额外门禁 |
| --- | --- | --- | --- |
| macOS | 14+ | `.app`，默认 ad hoc | Developer ID、notarization、安装／更新及本地 runtime 前提 |
| Windows | 10 1809+／11 | 目录／`.zip` | 本地进程／PTY／文件适配、签名／安装器／更新、系统依赖 |
| Linux | GTK 4.14+ | 目录／`.tar.gz` | 发行版／glibc／图形依赖矩阵、现有 deb／AppImage 流程适配 |
| iOS | 15+ | simulator `.app`／签名 `.ipa` | 真机、凭据、后台恢复、TestFlight／商店审核与权限文案 |
| Android | 9／API 28+ | 签名 `.apk` | 真机、权限、release keystore、目标 SDK、Play 所需 AAB 产线 |
| Web | 现代桌面／手机浏览器 | 静态站点 | 浏览器 transport、认证／origin 安全、部署／缓存兼容与 Safari 实测 |

能生成 APK 不是已经有 Play 发布流程；签出 IPA 不是已经通过 App Store 审核。
桌面产物通常需要对应 OS 的构建机；Linux 预编译运行时的 glibc 基线等细节按锁定版本核对。
开发工具／远程代码执行／插件或动态更新涉及平台政策，发布前按实际产品形态复核，
不因选择纯 Rust 就宣称自动合规，也不预设一定被拒。

本计划不替代既有[桌面发行规划](../../../../packaging/macos-release.md)。
端的范围必须明确：手机可先提供会话／文件阅读子集，但不能用子集完成代表桌面所有功能已替代。

## 6. 来源与证据时效

以下在本轮检索／读取，描述框架能力而非本项目通过结果：

- [NSH Rust 模式](https://nsh.dev/docs/rust.md)、[平台矩阵](https://nsh.dev/docs/platforms.md)
- [布局／尺寸](https://nsh.dev/docs/layout.md)、[列表](https://nsh.dev/docs/lists.md)、[滚动](https://nsh.dev/docs/scrolling.md)
- [iOS](https://nsh.dev/docs/ios.md)、[Android](https://nsh.dev/docs/android.md)、[Web](https://nsh.dev/docs/web.md)
- [GPUI 嵌入](https://nsh.dev/docs/gpui.md)、[Native components](https://nsh.dev/docs/native-components.md)
- [Editor](https://nsh.dev/elements/editor.md)、[DiffView](https://nsh.dev/elements/diff-view.md)、[Dock](https://nsh.dev/elements/dock.md)
- [NSH 0.4.0 发布说明](https://github.com/longbridge/nsh/releases/tag/v0.4.0)
- NSH 源码仓库（不是 Octarium）中的 `docs/dev/styles.md` 平台过滤器矩阵，
  以及 `crates/nsh-base/src/terminal.rs:1-25` 的 terminal 风格控件边界；
  本次本地核对根目录为 `/Users/texas/Workspace/nsh`，版本和提交见本计划入口。

更新 NSH 版本、切换后端或修改 native host 后，重新核对 API／最低系统／打包／键盘与焦点行为。
具体试验、失败时退路和证据模板见 [implement.md](../implement.md)。
