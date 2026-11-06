# Octarium 移动端与 gpui-mobile 可行性分析

本文是源码可行性研究，不是实施授权、排期承诺或验收记录。不改变现有本地后端与远程规划的状态。

## 结论

**可以沿用 Rust / GPUI Kit 技术栈开发 Octarium 手机客户端，值得做有退出条件的验证原型；不能把当前桌面程序直接换一个平台依赖后发布。**

推荐产品形态是：**移动端保留会话阅读、输入和控制，Node/Pi、项目文件及 PTY 在电脑或服务器上的远程 host 执行。**

分三层判断：

| 目标 | 判断 | 尚缺的证据或工作 |
| --- | --- | --- |
| 在手机上渲染 Octarium 的 GPUI 内容 | 有实际技术基础 | GPUI 版本对齐、实际依赖闭包交叉编译、原生宿主和真机验证 |
| 做可用的会话型移动客户端 | 可行，但不是简单布局适配 | 手机导航、输入/手势/安全区、会话客户端边界、远程传输与恢复 |
| 完整桌面工作区及本地 Node/Pi/PTY 原样运行 | 不建议作为第一阶段目标 | 桌面可执行环境、任意目录、PTY 和窗口生命周期均不是移动后端提供的能力 |

## 证据范围

- Octarium：本次读取的**当前工作树**；调查时 HEAD 为 `9b7a7e4502f324aada999b0d51e69a00f43a1947`，存在大量已暂存/未提交改动，所以结论不代表该 commit 的独立快照。
- 上游：`itsbalamurali/gpui-mobile` 的 `main` 在调查时解析为 [`5fd54f4554263ae06753e90472c7f2e2ff5d7495`](https://github.com/itsbalamurali/gpui-mobile/tree/5fd54f4554263ae06753e90472c7f2e2ff5d7495)。
- GPUI Kit / core：本机 Cargo registry 的 `gpui-kit/base/component 0.7.0`、`gpui-pre 0.3.7` 源码与 manifest，以及当前项目 Cargo.lock。
- 仅静态读取源码、文档和上游 CI 元数据。**没有执行 Octarium 移动目标编译、模拟器、真机、provider 或 UI 验收。**

## 1. 上游不是另一套 UI 框架

[`gpui-mobile`](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/README.md) 是 `gpui::Platform` 的移动平台实现：

- iOS：wgpu / Metal，CoreText；README 声明设备和模拟器支持。
- Android：wgpu / Vulkan 或 GL，Android Activity / JNI / NDK；README 展示 Android 实机截图。
- 示例使用真实 GPUI Kit，不是将 Rust UI 套进 WebView。

[`example/Cargo.toml`](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/example/Cargo.toml) 使用 GPUI Kit Git revision `13c716b687b47f96a677aaf46c8fa341fa7208da`，关闭默认 feature 并启用 `component`。

[`example/src/lib.rs`](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/example/src/lib.rs) 显示：

- Android 以 `android_main` 启动，创建移动 Platform，通过 `Application::with_platform` 进入 GPUI。
- iOS 通过原生 app callback 和 FFI 启动。
- 两条路径都初始化 GPUI Kit，并用其 `Root` 承载界面。

真正的 AI chat 示例 [`ai_chat.rs`](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/example/src/screens/ai_chat.rs) 使用 `InputState`、`Input`、`Message`、`Bubble` 和 `TextView::markdown`。但回复是计时器添加的固定文本，**不是网络流式会话验收**。另一个 `chat.rs` 使用手写字符串输入，不能代表完整编辑器能力。

### 构建证据的边界

调查时上述 revision 的 [CI run](https://github.com/itsbalamurali/gpui-mobile/actions/runs/39948494172) 为 success，五项 job 均成功：host、Android aarch64、iOS device、iOS simulator、Android APK。

按 [`ci.yml`](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/.github/workflows/ci.yml) 的实际命令：

- host 有 `cargo test --lib`；Clippy 被设置为非阻断。
- iOS 两项实际执行 `cargo check`，**不是完整应用链接、签名或真机运行**。
- Android 除交叉检查外，实际构建共享库并由 Gradle 生成 debug APK。
- 没有配置移动设备 UI、IME、可访问性、后台恢复或性能验收。

因此可以说有构建基础，不能说 Octarium 或所有组件已经适合生产移动端。

## 2. 第一道门槛是 GPUI snapshot 对齐

当前 Octarium [根 Cargo.toml](../../../../Cargo.toml) 使用 `gpui-kit = "0.7.0"`；[Cargo.lock](../../../../Cargo.lock) 实际解析到 Kit/Base/Component 0.7.0、GPUI core 0.3.7。

安装源码的关键约束如下：

| 来源 | 实际 GPUI core 约束 |
| --- | --- |
| `gpui-kit 0.7.0` | `gpui-pre = "=0.3.7"` |
| `gpui-base / gpui-component 0.7.0` | core / macros / sum-tree 等 snapshot 包精确锁定 `=0.3.7` |
| 当前 [`gpui-mobile/Cargo.toml`](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/Cargo.toml) | core `=0.3.6`，移动 renderer `gpui-pre-wgpu = "=0.3.6"` |

`=0.3.6` 与 `=0.3.7` 没有共同版本；不能当成普通 caret patch 自动升级。更换 source 产生两套 GPUI 类型，也不能解决 `Platform` / `Application` 的类型一致性。

**优先验证：将受控的 gpui-mobile 分支及其 core/renderer 依赖迁至 Octarium 的 0.3.7 snapshot，核对 API 后交叉编译。** 这不是已经确认只改版本号就能完成，也不建议为了接入示例先降级整个桌面客户端。

有利条件是 Kit 0.7.0 已明确提供移动接入：

- `gpui-kit/src/lib.rs` 重导出 GPUI；在 iOS/Android 不导出默认 `application()` 和 `platform`。
- core 的公开签名是 `Application::with_platform(platform: Rc<dyn Platform>) -> Self`。
- Kit 的桌面 `gpui-pre-platform` 依赖在移动目标被 cfg 排除。
- Base 有 `is_mobile()`、移动端默认关闭 tooltip、tap hover-card 和 scroll bounce；Component 有触摸选择手柄。
- core 有 `WindowInsets` 的 safe-area/IME 表达，以及虚拟键盘和可视区域接口。

这些表明不是从零搭桥。但它们**不会自动增大所有按钮、为所有页面加安全区或使所有桌面视图变成手机视图**。

## 3. Octarium 已经具备的复用边界

当前 [crate 索引](../../../code-index/README.md) 和 [API README](../../../../crates/api/README.md) 明确区分 Domain、API、Backend、UI 和 Desktop composition。

### 可以优先复用

| 内容 | 复用判断 | 当前证据 |
| --- | --- | --- |
| Domain 会话投影、身份和偏好值 | 高 | `crates/domain` 不依赖 GPUI；不是桌面控件 |
| typed Backend API | 高，作为本地调用接口 | `crates/api/src/backend.rs:5–43` 的 `BackendHandle`、command/query、snapshot subscription、cancel |
| 消息投影和 GPUI 渲染 | 较高，仍需触摸验证 | `ui-message` 的 `TranscriptRead`、`TranscriptState`、`TranscriptSync` 和 `render_conversation` |
| 文本/Markdown、主题身份、i18n | 中高 | `ui-text`、`ui-theme`、`i18n`；字体、密度、选择和剪贴板仍需平台适配 |
| 现有完整会话面板 | 可用于验证原型 | Sessions 支持 Standalone mount，但仍构造同一个 `SessionPanel` |
| Shell、Dock、多栏、窗口 chrome | 低 | 当前是明确的桌面工作区结构 |

`ui-message` 的 retained state 不拥有会话模型，宿主通过事件保留命令权限。这是比复用整个 AppView 更合适的长期展示边界。

### Sessions 还不是完全独立的 client

[`SessionsHandle`](../../../../crates/ui-sessions/src/handle.rs) 可直接接收 `BackendHandle`，不要求先创建整个桌面 App；但 [`open_retained_initialized`](../../../../crates/ui-sessions/src/controller/opening.rs:16) 会同时创建 `SessionResource` 和 `SessionPanel`。

- `TypedSessionClient` 仍为内部类型。
- composer 位于 `SessionPanel`，内部拥有 `TextareaState`、草稿绑定、补全和附件；不是已经导出的独立组件。
- 某些完整 transcript/snapshot 读取接口为 crate 内可见。
- Standalone mount 只改变承载方式，不移除旧面板。

所以应区分：

1. 原型阶段可以先用完整 panel 验证实际输入、消息渲染和手势。
2. 如果手机需要不同 composer 和导航，再沿真实复用需求抽出 client/presentation seam；不能直接宣称这一步已由 B5 完成。

现有 [规划索引](../../../plans/README.md) 也记录了 client/composer 独立 crate 等待真实复用需求。

### 不直接复用整个 ui-app

[`SelectedFeatures`](../../../../crates/ui-app/src/hosting.rs:67) 必须包含 Sessions、FilesSurface、DockHost 和 navigator；构造时注册 session/terminal/file、文件宿主和新建终端命令。

因此手机第一版应从更低层组合新 root，而不是直接调用当前 AppView 后隐藏几个按钮。共享业务服务不代表共享全部宿主状态与关闭流程。

## 4. 手机壳层需要重新组织

[`ui-shell/src/view.rs`](../../../../crates/ui-shell/src/view.rs:537) 当前使用三栏 resizable layout，导航/中心/抽屉最低宽度分别为 280/480/180 逻辑像素。即使隐藏侧栏，中心最低宽度仍不是普通竖屏手机目标。

[`chrome.rs`](../../../../crates/ui-shell/src/chrome.rs) 包含原生窗口按钮、拖动和双击等桌面行为。[DESIGN.md](../../../../DESIGN.md) 也明确以原生桌面工作区为目标。

建议的移动端信息结构是提案，不是现行规范的静默修改：

- 主路径：连接/工作区 → 会话列表 → 当前会话。
- 会话占满主内容区；文件、子代理通过显式入口打开独立页面或适合手机的附属面。
- 保留主题身份、安静的内容层级与语义命令；密度、命中区和窗口行为采用移动策略。
- 不把 Dock 拖动、右键、hover、快捷键或桌面关闭按钮作为唯一操作入口。
- 键盘升降、系统栏、屏幕旋转、返回动作和前后台恢复要有明确 owner。
- 手机导航状态与桌面 Dock 布局分开保存；会话身份、草稿和运行状态可以共享业务语义。

不能用桌面 rem 整体缩小来代替以上交互适配。现有 HTML preview 的响应式表现也不是原生移动实现证明。

## 5. 最大的产品依赖是远程 host

当前 Desktop composition 明确注入本地能力：

- [`native.rs:122`](../../../../apps/octarium-desktop/src/native.rs:122) 给 Sessions 传入 BackendHandle；同一组合还独立注入文件与终端适配器。
- [`runtime_resolution.rs`](../../../../crates/pi/src/runtime_resolution.rs) 发现外部 Node/Pi 可执行文件和 SDK。
- [`backend/src/terminal.rs`](../../../../crates/backend/src/terminal.rs) 使用 portable-pty、shell、文件描述符和信号。
- [`terminal/environment.rs`](../../../../crates/backend/src/terminal/environment.rs) 读取桌面式用户账户、home 和登录 shell。
- 项目与文件服务使用本地 canonical path、文件系统和 watcher。

移动 UI 后端不会提供这些桌面运行环境。尤其不能假设普通手机应用天然具有同样的外部工具和目录访问方式；Android 本地执行方案也应被视为单独 runtime 项目，而不是 UI 移植的顺带结果。

推荐架构：

```text
Octarium 手机 App
  手机 root / 导航 / 输入
  共享消息展示、Domain、typed client 语义
  RemoteBackend + 本地偏好/草稿/安全凭证
             │ 认证、加密、请求与订阅恢复
             ▼
电脑 / 服务器上的 Octarium host
  LocalBackend / Pi / Node
  项目文件、持久化、PTY、子代理
```

但 [current-status](../../../plans/current-status.md:55) 明确记录：**本地 B1–B5 已验收，远程协议、TCP TLS、QUIC、SSH 仍为规划。** 不能将本机 Pi JSONL 子进程 RPC 当成生产远程后端。

`Backend` 是进程内 Rust trait，含请求句柄、Arc 和观察者语义；不是直接可发送的网络协议。远程实现仍需定义：认证、wire 类型、身份、请求重试/去重、结果未知、订阅游标、bootstrap/resync、断线恢复和能力协商。

还需分别处理 Files/Terminal/startup/persistence 等宿主端口；替换一个 session BackendHandle 不等于所有桌面适配器已经远程化。

核心生命周期规则应是：**关闭页面或手机断网不隐式停止远端 agent；停止与关闭运行资源仍是显式命令。** 手机重新进入前台应能够重建订阅并补齐状态，而不是要求手机持续保持活动。

## 6. 优先风险与上游缺口

1. **输入法和编辑。** 上游 Android 有 composing/commit/delete 到 GPUI input handler 的桥接；iOS 使用原生 UITextView composition buffer。方向正确，但 Octarium 的多行 Textarea、中文候选确认与发送键、emoji、选区替换、粘贴均没有本次运行证据。
2. **滚动与流式布局。** 长会话、Markdown、代码块、展开内容、触摸选区和新消息跟随要共同测试；基础聊天 demo 不证明这些场景。
3. **键盘/安全区。** core 与 mobile 都有相关接口；mobile 的通用 `safe_area_insets()` 在 Android 不返回实际值，必须使用正确的平台/窗口几何路径，不能机械照抄示例。
4. **原生生命周期。** 现有 Octarium 以 native window close 为资源收尾入口。手机后台/恢复不能套用同一含义；需要验证原生宿主回调与重连。
5. **安全存储。** 上游 iOS Platform 的 GPUI credential 方法明确返回 Keychain 未实现；另有插件 API 不代表该路径自动可用。远程令牌必须选定并验证安全存储适配。
6. **可访问性。** 上游 [`TODO.md`](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/TODO.md) 仍列出 screen reader / voice control 支持。若是公开发行要求，需要作为独立门槛。
7. **文件和分享。** 上游已有 picker 接入，但 iOS Platform 保存对话框等路径仍有限制。远端项目文件不应复用手机本地路径语义。
8. **网络安全。** 示例 HTTP client 设置了 `danger_accept_invalid_certs(true)`。这是 demo 的做法，**不得带入 Octarium 的远程连接实现**。

源码依据：[Android text_input](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/src/android/text_input.rs)、[iOS text_input](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/src/ios/text_input.rs)、[iOS Platform](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/src/ios/platform.rs)、[lib.rs](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/src/lib.rs)。

当前 manifest 提供 GPL/AGPL/Apache-2.0 多选许可，固定 revision 中也有 [LICENSE-APACHE](https://github.com/itsbalamurali/gpui-mobile/blob/5fd54f4554263ae06753e90472c7f2e2ff5d7495/LICENSE-APACHE)。不要只凭 GitHub 单一 license 标签或旧 crates.io 文档判断；发行前仍需审计实际使用 revision、依赖和资源许可。

## 7. 建议按门槛推进，不先做全量移植

### Gate A：实际技术栈可编译

- 固定 Octarium、Kit/core 与 mobile backend revision。
- 对齐 core/renderer snapshot，编译真实 Octarium 依赖子图，不只编译上游 demo。
- 新增独立的移动 app composition；不修改桌面启动默认目标。
- 目标若包括两平台，分别验证 iOS 和 Android；单平台成功不能代替另一平台。

退出条件：Kit/core/mobile 无法以可维护补丁保持类型和 API 一致时，暂停扩大迁移，重新评估工具链或客户端技术栈。

### Gate B：不依赖远程实现的真机 UI 原型

先用内存/测试 Backend 和固定数据，实际承载 Octarium 消息与输入控件。可以先复用 Standalone SessionPanel，再按问题决定是否抽取 client/composer。

必须完成：

- 中文多阶段输入、候选确认不误发、多行、emoji、删除和选区替换。
- 键盘显示/隐藏后输入框和最后消息始终可见。
- 触摸滚动、选择/复制、展开工具输出和代码块。
- 代表性长会话与连续增量更新的耗时、内存和发热测量。
- 返回/旋转/前后台切换不丢草稿、不误关会话。
- 所有重要命令不依赖 hover 或键盘快捷键。

原型通过才值得承诺完整产品路径；不以截图或 cargo check 代替。

### Gate C：接入真实远程会话闭环

沿既有远程规划实现最小安全传输：连接认证 → workspace/session catalog → 订阅/读取 → 发送 → 流式接收 → 停止 → 断线/恢复。

保持 Backend 的身份、执行与观察分离语义。模拟“发送被远端接受但回执丢失”，验证重试不重复执行。第一阶段不要求同时交付 SSH bootstrap、QUIC 和移动终端。

### Gate D：按需扩展

随后再加子代理观察/控制、远端文件只读预览、附件、通知、编辑和远端 PTY。不要以完整桌面 Dock、多分屏和手机本地 Node/Pi 为 MVP 前提。

若 GPUI 真机输入、可访问性或维护成本无法满足产品门槛，可以保留 Domain/API/remote host 的投入，改用另一套移动前端；只是那时共享 GPUI 视图的收益不再成立。

## 最终建议

**值得验证 gpui-mobile，但把它定位为渲染与平台接入方案，而不是整个移动化方案。**

最有价值的下一步是小范围、真机、实际 Octarium 内容的兼容性原型。验证通过后，以远程会话客户端为交付主线；手机壳层单独设计，共享消息、主题和业务语义，保留桌面工作区的现有体验与回归。
