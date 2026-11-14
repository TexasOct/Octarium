# NSH 目标 UI 架构与组件复用

日期：2026-11-06。状态：**提案**。保留目标设计与配图，不是当前模块注册表或验收结果。

2026-11-11 边界修订：crate 去留、worker／view 归属与单一 owner 以
[Client 与 UI crates 最简边界设计](client-ui-ownership-boundary.md) 为新的目标。
下文分层／复用图保留为职责视图，不用于恢复浅层 framework crate 或多 renderer host；
新边界尚未实施，不表示下文功能已验收。

本文为 [执行计划](../implement.md) 提供结构视图，不增加功能范围、权限或发布承诺。
图中的英文名称是职责标签，不表示已经存在的 Rust 类型、crate 或 NSH API；
实际模块边界以源码所有者和 P1 原型结果为准，不按图中每个方框新建一个包。

设计依据：[响应式与视觉规则](../design.md)、[C01–C70 组件清单](component-reuse.md)、
[T01–T10 行为复用](behavior-reuse.md)。GPUI 已退出默认生产入口；当前实现与门禁以
[计划入口](../README.md) 和 [执行计划](../implement.md) 为准，不能从本图推断功能完成。

## 批次与颜色图例

**完整范围建议分 7 批：B0–B6 对应原执行计划 P0–P6。** B0 为准备、B6 为发布，
中间 B1–B5 是开发批次；B5 是条件性 Git 批次，无批准范围则跳过。
这是依赖排程建议，不是工期、人员数量或任务已完成的声明，也不启动开发。

| 标记／颜色 | 对应阶段 | 同批工作包 |
| --- | --- | --- |
| B0 灰 | P0 基线与范围 | 基线／预算、所有权／依赖核对 2 包 |
| B1 黄 | P1 高风险原型 | 会话输入、布局关闭、文件保存、终端、平台连接 5 包 |
| B2 蓝 | P2 中立基础 | 会话策略、导航关闭、文件策略、设置与 tokens、能力接口 5 包 |
| B3 绿 | P3 首个会话切片 | Shell、Transcript、Composer、平台／远程集成 4 包 |
| B4 紫 | P4 功能扩展 | 文件、子代理、设置、工作区恢复、终端 5 包 |
| B5 橙 | P5 条件性 Git | 先范围／授权审计，再范围内实现；不是两条无条件并行线 |
| B6 青 | P6 分端发布 | 按批准范围最多 6 个平台包并行，发布／回滚统一协调 |
| E 灰虚线 | 既有模块 | 核对后接入，不表示重新开发 |

原三图的颜色表示**最早承担该职责的批次**；`B1 → B3` 表示先原型后集成，
不是一次完成。B2 的策略／接口冻结只冻结本切片协作边界，后续变更仍需所有者协调。
架构／包含／复用箭头维持原含义，**只有第 5 节次序分层图的箭头表示施工先后**。

## PNG 渲染图

以下图片由本文四段 Mermaid 源码生成，使用 Mermaid CLI 12.2.0、2× 缩放、白底；
长图查看原始 PNG 可保留文字清晰度，颜色与节点内的批次文字同时编码。

| 图 | PNG |
| --- | --- |
| 并发开发次序分层（先看） | [04-parallel-batches.png](diagrams/04-parallel-batches.png) |
| 目标 UI 分层架构（批次标记） | [01-ui-architecture.png](diagrams/01-ui-architecture.png) |
| 组件嵌套（批次标记） | [02-component-nesting.png](diagrams/02-component-nesting.png) |
| 行为与组件复用（批次标记） | [03-component-reuse.png](diagrams/03-component-reuse.png) |

## 1. 目标 UI 分层架构图

实线表示调用／依赖，虚线表示受控状态、事实或结果回流。UI 在客户端；
开发机拥有运行时、代理、PTY、Git 和项目文件。桌面本地模式可以同进程组合，
但不因此混合视图与运行时职责。

```mermaid
flowchart TB
    subgraph CLIENT[客户端：桌面／平板／手机／浏览器目标]
        ENTRY[NSH 平台入口与生命周期<br/>B1 原型 → B3 切片 → B6 发布]
        SHELL[WindowRoot 与 Shell<br/>B3 导航／布局／每窗口浮层栈]
        VIEWS[功能视图<br/>B3 会话／B4 扩展／B5 条件 Git]
        RECIPES[共享 UI 配方<br/>B2 规范 → B3 首组 → B4 扩展]
        TOKENS[B2 语义 Tokens 与 i18n<br/>颜色／排版／密度／交互状态]
        OWNERS[B2 按功能分治的状态与命令所有者<br/>导航／草稿／阅读锚点／文件缓冲／设置]
        PORTS[B2 中立接口边界<br/>api::Backend ＋ 文件接口 ＋ 终端接口]
        LOCAL[本地能力适配<br/>B2 边界 → B3 会话／B4 扩展接入]
        REMOTE[远程能力适配：已有 RemoteBackend<br/>B2 契约 → B3 会话／B4 文件与 PTY 按范围]
        NET[远程安全传输与恢复<br/>B1 受控试验 → B2 契约 → B3／B4 集成]
        PLATFORM[NSH 焦点／IME／附件／无障碍<br/>B1 验证 → B3 基础 → B4 扩展 → B6 验收]
    end

    subgraph HOST[开发机：运行与数据权威]
        HOSTAPI[E 既有 Host／Service 与授权边界]
        RUNTIME[E 既有 Sessions／Agents／执行与工具]
        RESOURCES[E 既有 Store／项目文件／PTY／授权能力]
        HOSTAPI --> RUNTIME
        HOSTAPI --> RESOURCES
    end

    ENTRY --> SHELL
    SHELL --> VIEWS
    SHELL --> RECIPES
    VIEWS --> RECIPES
    SHELL --> OWNERS
    VIEWS --> OWNERS
    RECIPES --> TOKENS
    VIEWS --> TOKENS
    OWNERS --> PORTS
    PORTS --> LOCAL
    PORTS --> REMOTE
    LOCAL --> HOSTAPI
    REMOTE --> NET
    NET --> HOSTAPI
    ENTRY --> PLATFORM
    VIEWS --> PLATFORM
    RECIPES --> PLATFORM
    HOSTAPI -.快照／事件／结果.-> PORTS
    PORTS -.带身份与版本的事实.-> OWNERS
    OWNERS -.受控投影.-> VIEWS

    classDef b1 fill:#fff4cc,stroke:#9a6700,color:#17212f;
    classDef b2 fill:#e0efff,stroke:#2463a6,color:#17212f;
    classDef b3 fill:#e0f5eb,stroke:#23744b,color:#17212f;
    classDef existing fill:#f3f4f6,stroke:#6b7280,color:#374151,stroke-dasharray:5 3;
    class ENTRY,NET,PLATFORM b1;
    class RECIPES,TOKENS,OWNERS,PORTS,LOCAL,REMOTE b2;
    class SHELL,VIEWS b3;
    class HOSTAPI,RUNTIME,RESOURCES existing;
```

### 边界与单一所有者

| 层 | 拥有 | 不应拥有 |
| --- | --- | --- |
| 平台入口 | 每窗口根、生命周期、平台能力注入 | 会话发送、文件保存等业务规则 |
| Shell | 当前导航位置、区域组合、桌面／移动布局投影 | 全应用巨型状态对象；功能内部草稿或文件副本 |
| 功能状态与命令 | 各自的保留状态、异步任务、身份和版本校验 | NSH／GPUI 元素、像素、窗口焦点句柄 |
| 功能视图 | 渲染、局部交互、测量及工具包适配 | 第二份 Backend 队列、文件缓冲或子代理事实 |
| 共享 UI 配方 | 重复出现的语义结构与产品样式 | 对 Shell 的反向依赖、网络请求、运行时管理 |
| 中立接口与适配 | Backend 调用，以及明确的文件／终端能力 | 将所有能力虚构成现有 `api::Backend` 的方法 |
| Host／Service／运行时 | 会话、执行、权限、持久事实与开发机资源 | 客户端导航、输入框焦点或响应式断点 |

补充约束：

- `apps/octarium-client/src/backend.rs` 中已有 `RemoteBackend`，不是本次重新设计一个同名后端。
  已有实现不等于安全公网传输、浏览器连接或移动后台恢复已经交付。
- 文件／编辑器与终端必须有明确能力边界；不能只给 `Backend` 一条箭头就视为全部覆盖。
  当前桌面的本地文件／PTY 注入与目标远程接口需要分别核对。
- 终端视图依赖终端状态／渲染适配及明确的 PTY 能力，不是把 ANSI 输出当成消息列表。
  远程 PTY 的流、resize、权限、背压和断连语义独立验收。
- 依赖方向向下：共享配方不能导入 Shell；功能通过公开状态／命令边界协作，不能互相读取视图内部。
  中立策略优先放回既有所有者，不建收纳全部逻辑的 `common`／`shared` 大包。

## 2. 组件嵌套图

下图表示**包含关系**，不表示模块依赖。桌面和移动是同一个 Shell 的布局选择，
不是同时存在的两套业务状态。功能视图的保留状态在布局分支之外。

```mermaid
flowchart TB
    ROOT[WindowRoot：每窗口一个<br/>B1 原型 → B3 完整切片]
    SHELL[B3 Shell]
    OVERLAYS[B3 OverlayHost<br/>菜单／Picker／Sheet／Dialog／Toast]
    CHROME[B3 平台顶栏与位置导航<br/>C01–C03]
    STATUS[连接与恢复状态<br/>B3 会话 → B4 扩展／C13、C56]
    DESKTOP[B3 桌面多区域布局<br/>B4 Dock 恢复与等价]
    MOBILE[B3 手机／窄屏单主区域<br/>与桌面同时验收]
    NAV[B3 Navigation<br/>项目／工作区 C04–C06]
    WORK[B3 WorkspaceSurface<br/>B4 完整 Dock／restore／close]
    DETAIL[B3 当前主页面<br/>B4 功能详情全屏页]
    FEATURES[功能视图集合<br/>B3 会话 → B4 扩展 → B5 条件 Git]
    SESSION[B3 SessionView]
    FILES[B4 FilesView]
    AGENTS[B4 SubagentsView]
    SETTINGS[B4 SettingsView<br/>消费 B2 设置策略与 tokens]
    TERMINAL[B1 终端原型 → B4 TerminalView<br/>独立平台门禁]
    TRANSCRIPT[B3 TranscriptView<br/>B4 子代理复用]
    COMPOSER[B3 ComposerView<br/>B4 按精确子代理目标复用]
    AGENTDETAIL[B4 SubagentDetail]
    GIT[B5 GitInspector<br/>C59–C70／范围与授权先审计]

    ROOT --> SHELL
    ROOT --> OVERLAYS
    SHELL --> CHROME
    SHELL --> STATUS
    SHELL --> DESKTOP
    SHELL --> MOBILE
    DESKTOP --> NAV
    DESKTOP --> WORK
    MOBILE --> DETAIL
    WORK --> FEATURES
    DETAIL --> FEATURES
    FEATURES --> SESSION
    FEATURES --> FILES
    FEATURES --> AGENTS
    FEATURES --> SETTINGS
    FEATURES --> TERMINAL
    FEATURES --> GIT
    SESSION --> TRANSCRIPT
    SESSION --> COMPOSER
    AGENTS --> AGENTDETAIL
    AGENTDETAIL --> TRANSCRIPT
    AGENTDETAIL --> COMPOSER

    classDef b1 fill:#fff4cc,stroke:#9a6700,color:#17212f;
    classDef b3 fill:#e0f5eb,stroke:#23744b,color:#17212f;
    classDef b4 fill:#ede7ff,stroke:#7251a6,color:#17212f;
    classDef b5 fill:#ffe6d5,stroke:#a85420,color:#17212f;
    class ROOT,TERMINAL b1;
    class SHELL,OVERLAYS,CHROME,STATUS,DESKTOP,MOBILE,NAV,WORK,DETAIL,FEATURES,SESSION,TRANSCRIPT,COMPOSER b3;
    class FILES,AGENTS,SETTINGS,AGENTDETAIL b4;
    class GIT b5;
```

图中功能集合是可挂载内容，不是新增五个固定导航入口；设置可按平台采用窗口或页面。
`ComposerView` 的共享只共享结构／行为策略，主会话发送与子代理 steer 仍分别绑定正确命令和草稿槽。

### 2.1 展开到可实现的组件树

`Cxx` 沿用原清单；节点为职责划分，非组件 API 承诺。
共享节点可有多个实例，但必须用所属会话、代理、文件或面板身份区分。

```text
WindowRoot
├─ Shell
│  ├─ PlatformChrome / LocationHeader                    C01–C03
│  ├─ ConnectionStatus / RecoveryState                   C13、C56
│  └─ LayoutProjection                                  桌面／移动二选一
│     ├─ NavigationSurface                              C04–C06
│     │  └─ ProjectGroup → WorkspaceRow
│     └─ WorkspaceSurface                               C07–C12
│        ├─ PanelHeader / Tabs / AuxiliaryPlacement
│        └─ 按当前位置挂载功能内容
│           ├─ SessionView
│           │  ├─ TranscriptViewport                    C14
│           │  │  └─ MessageRow（稳定消息／块身份）
│           │  │     ├─ UserMessage / Attachments        C15–C16
│           │  │     └─ AssistantContent
│           │  │        ├─ ActivityDisclosure           C17
│           │  │        ├─ ToolInvocation               C18
│           │  │        └─ RichContent / Code / Diff    C20
│           │  ├─ WorkingStatus                         C19，D 类／条件性
│           │  ├─ QueuePresentation                     C25／C58 同一队列
│           │  └─ ComposerView                          C21
│           │     ├─ AttachmentTray                     C26
│           │     ├─ DraftInput / InputActions          C22
│           │     └─ Model / Thinking / Usage           C23–C24
│           ├─ FilesView                                C34–C37
│           │  ├─ FileTree
│           │  └─ FileDocument
│           │     ├─ FileHeader / SourcePreviewSwitch
│           │     └─ SourceEditor 或 Preview
│           │        （同一资源的规范缓冲与保存版本）
│           ├─ SubagentsView                            C38
│           │  ├─ AgentList → AgentRow
│           │  └─ SubagentDetail
│           │     ├─ Header / Facts / Steps             C39–C41
│           │     ├─ TranscriptViewport                 复用 C14–C20
│           │     └─ ComposerView                       独立 steer 草稿与命令
│           ├─ SettingsView                             C42–C52
│           │  ├─ CategoryNavigation / Search / Header
│           │  └─ CategoryDetail → SettingRow
│           │     └─ Appearance / Fonts / Syntax /
│           │        Resources / Shortcuts / Reset
│           ├─ TerminalView                             清单外的独立硬门禁
│           │  └─ TerminalViewport / Selection / IME
│           └─ 按现有范围与能力启用的内容
│              ├─ CreateWorkspace / Results / Tasks     C54–C55、C57
│              └─ GitInspector                          C59–C70，条件性
└─ OverlayHost（每窗口一个栈；页面只发起打开意图）
   ├─ PickerSurface                                     C27
   │  └─ ModelSearch / FileMention / CommandMenu         C28–C30
   ├─ ContextMenu / Dialog / Sheet                       C31
   └─ Toast                                             C33
```

- C10 分段控件、C11 空状态、C12 面板头等是可组合配方，不要求每个页面都套一层。
  空白／加载／错误状态由各功能决定，不能统一吞掉错误或身份信息。
- C19 Working 状态条为 D 类条件项，不是现有工具行 C18 的组成部分；
  只能由真实 pending／running 事实驱动，不重复展示同一运行状态，也不虚构进度。
- C32 场景演示、C53 Dock 演示仅用于开发／验证，不进入生产功能导航。
- C59–C70 是条件性 Git 范围，不因组件清单或图中有位置就获得新写权限。
- 菜单、Picker、Sheet 和 Dialog 由同一每窗口浮层栈协调。Esc／Back 处理栈顶，
  关闭后恢复仍有效的焦点；Toast 不替代持久错误／恢复入口，也不抢占输入焦点。
- 不保留两份可交互布局树来“保持状态”。改布局时卸载／重挂视图可以，
  不能因此丢失功能状态、重复订阅或重启执行。

### 2.2 桌面与移动的嵌套差异

| 区域 | Expanded／Wide 桌面 | Compact／Medium 手机与窄屏 |
| --- | --- | --- |
| 项目／工作区导航 | 侧栏或按预算折叠 | 导航页／临时抽屉，选择后返回主任务 |
| 会话 | 主区域 Transcript ＋ Composer | 单主区域；键盘／安全区由单一 inset 所有者协调 |
| 文件／子代理详情 | 辅助区域／Dock 面板 | 全屏详情与返回路径；不套桌面拖拽框架 |
| 设置 | 按平台约定的设置窗口／区域 | 分类页 → 详情页 |
| 桌面 Dock | 保留领域布局与关闭准入 | 只投影可访问位置，不写坏桌面持久布局树 |
| 终端 | 原生渲染与输入通过门禁后提供 | 按平台范围与能力决定，不默认承诺完整桌面终端 |

断点、最小面板预算、触控密度与安全区以 [design.md](../design.md#3-响应式判定模型) 为准。
屏幕变窄只改变可见结构，不改变目标身份、权限、草稿或运行状态。

## 3. 组件与行为复用图

### 3.1 先复用行为，再复用 NSH 组件

`A`：候选中立事实／算法／资源，核对依赖后复用；`B`：从混合代码提取单一策略所有者；
`C`：保留产品语义与测试意图，重写工具包视图／输入；`D`：条件性或提案范围。
一个功能常常同时包含 A＋B＋C，不能把“整个旧组件”标成可原样搬运。

```mermaid
flowchart LR
    subgraph TODAY[当前 GPUI 实现]
        FACTS[E 既有；复用类 A<br/>领域事实／身份／算法／资源]
        MIXED[E 既有；复用类 B<br/>与 GPUI 混合的交互策略]
        OLDVIEW[E 既有；复用类 C<br/>GPUI 视图／焦点／输入／测量]
    end

    subgraph SHARED[迁移期的共享基础]
        NEUTRAL[B2 既有中立模块接入<br/>依赖核对后复用]
        POLICY[B2 单一行为所有者<br/>草稿／关闭／投影／保存／设置／恢复]
        CONTRACT[B1 验证语义 → B2 固化回归<br/>B3／B4 集成继续验证]
    end

    subgraph ADAPTERS[不同工具包的薄适配]
        GPUI[B2 GPUI 适配共享策略<br/>保留现有入口]
        NSH[NSH 新视图／输入／平台适配<br/>B3 会话 → B4 扩展 → B5 条件能力]
        RECIPES[NSH 共享 UI 配方<br/>B2 规范 → B3 首组 → B4 复用]
        DESK[B3 桌面布局投影]
        TOUCH[B3 手机／平板布局投影<br/>不延期至 B4 补做]
    end

    FACTS --> NEUTRAL
    MIXED --> POLICY
    OLDVIEW -.提炼而非复制实现.-> CONTRACT
    GPUI --> NEUTRAL
    GPUI --> POLICY
    NSH --> NEUTRAL
    NSH --> POLICY
    CONTRACT -.分别验证.-> GPUI
    CONTRACT -.分别验证.-> NSH
    DESK --> NSH
    TOUCH --> NSH
    NSH --> RECIPES

    classDef b1 fill:#fff4cc,stroke:#9a6700,color:#17212f;
    classDef b2 fill:#e0efff,stroke:#2463a6,color:#17212f;
    classDef b3 fill:#e0f5eb,stroke:#23744b,color:#17212f;
    classDef existing fill:#f3f4f6,stroke:#6b7280,color:#374151,stroke-dasharray:5 3;
    class FACTS,MIXED,OLDVIEW existing;
    class NEUTRAL,POLICY,GPUI,RECIPES b2;
    class CONTRACT b1;
    class NSH,DESK,TOUCH b3;
```

此图描述替换代码的演进关系，不表示两套应用可以同时写一个 store。
迁移验证仍须隔离配置／单写者；每项提取完成后由 GPUI 和 NSH 适配同一策略，不能长期双维护副本。

### 3.2 复用边界与调用方

| 复用单元 | 调用方 | 共享内容 | 必须独立／重写的内容 |
| --- | --- | --- | --- |
| Transcript 投影与内容配方 | 主会话、子代理详情 | 消息／块身份、工具关联、内容块、展开规则、渲染配方 | 每个来源的订阅与锚点；NSH 测量／选择；主／子来源适配 |
| Composer 策略与配方 | 主会话输入、子代理 steer | 输入结构、附件展示、提交状态、版本保护原则 | 草稿槽与目标身份、命令适配、能力差异；NSH IME／焦点 |
| QueuePresentation | 会话下方队列、任务／辅助位置的队列投影 | 同一 Backend 权威队列及条目身份 | 展示位置；禁止由 C25／C58 形成两套队列状态 |
| PanelHeader／Tabs／CloseIntent | 会话、文件、子代理、终端等面板 | 标题动作结构、稳定 PanelKey、关闭准入协议 | 各功能能否关闭／是否需保存；原生拖拽与焦点实现 |
| FileDocument 所有者 | 源码、预览、全屏文件详情 | 规范缓冲、dirty、保存版本、资源身份 | 源码／预览视图和端口适配；不复制编辑缓冲 |
| SettingsState 与 SettingRow 配方 | 桌面设置、移动分类与详情 | typed intent、hydration／revision、状态呈现 | 平台布局；客户端设置与远程设置的作用域 |
| Picker／Menu／Dialog／Sheet | 模型、文件提及、命令、确认等 | 同类控件的焦点／键盘／无障碍与视觉配方 | 功能选项、权限、选中值与业务意图由调用者控制 |
| 语义 Tokens 与内容资源 | 所有 NSH 视图和布局 | 色彩角色、排版、间距、密度、图标／文案语义 | GPUI／NSH 类型适配；平台字体／材质能力 |
| 连接与恢复策略 | 全局连接状态、各远程功能 | 身份、revision／cursor、失联／恢复／未知结果语义 | 各接口的订阅恢复和平台生命周期；不是统一自动重试器 |
| Terminal 模型／运行语义 | 通过门禁的平台终端视图 | 已验证的解析／终端状态与运行语义 | NSH 网格字形、IME／选择／剪贴板、远程 PTY 协议与传输 |

共享 UI 配方建立在 NSH 已验证的语义控件之上，承接产品样式与真实复用职责；
不为每个框架控件添加一层同名转发封装，也不以点击容器模拟 Button／Input 的完整行为。

## 4. 不随组件嵌套变化的状态所有权

| 状态 | 权威所有者／键 | 跨布局保持的规则 |
| --- | --- | --- |
| 当前目标与位置 | 导航所有者；完整 host／workspace／session 身份 | 视图显示／隐藏不等于关闭运行时；旧目标的迟到结果不能覆盖当前目标 |
| 草稿、附件与提交 | 功能草稿槽；目标身份＋草稿版本 | 只清理已接纳的匹配版本；拒绝不覆盖新编辑；未知提交结果不自动重放 |
| 已提交队列 | Backend 权威事实 | 视图只发命令／展示结果；“已接纳”不宣称“已完成执行” |
| Transcript 阅读位置 | 按来源保留的阅读状态；消息／块身份＋偏移 | 宽度改变重测量，阅读锚点不改成行号／当前列表索引 |
| 文件内容与保存 | FileDocument；资源身份＋请求 generation／保存 revision | 保存期间的新编辑仍 dirty；预览／全屏共用规范缓冲 |
| 桌面面板与布局 | 领域布局／关闭策略；PanelKey＋实例身份 | 接纳关闭才移除；移动导航不是桌面布局的新序列化格式 |
| 子代理详情与 steer | 完整 AgentIdentity／精确目标 | 独立草稿；历史／live 数据带证据与版本，不能串目标 |
| 设置 | 按作用域分治的 SettingsState | 控件受控；调度持久化不等于已落盘；远程与客户端配置不混写 |
| 浮层、焦点与滚动句柄 | 每窗口／每视图的 NSH 适配 | 工具包对象不泄漏进中立策略；保持意图与可恢复身份而非复用旧句柄 |

## 5. 并发开发次序分层图

**从上到下是批次顺序，同一横层是可并行工作包，白底粗边节点是集成／退出门禁。**
每批先由接口所有者准备最小公共骨架和本批协作契约，再让各包并发；
只有通过退出门禁才进入下一层正式集成。原型可以推翻假设，不能绕过门禁。

```mermaid
flowchart TB
    START[B0–B6：7 批依赖排程<br/>同层并行／跨层过门禁／非工期承诺]

    subgraph B0[第 1 批 · B0／P0 · 基线与范围]
        A0[基线／范围／性能预算]
        A1[状态所有权／依赖图<br/>能力与注册状态核对]
    end
    G0([G0 过门禁<br/>范围／所有者／预算明确])

    subgraph B1[第 2 批 · B1／P1 · 隔离入口就绪后并行原型]
        R0[真实会话／IME<br/>流式列表与输入]
        R1[响应式／浮层<br/>Dock 关闭准入]
        R2[真实文件保存<br/>冲突与编辑版本]
        R3[原生终端<br/>grid／IME／resize]
        R4[平台生命周期／连接<br/>手机受控恢复／材质]
    end
    G1([G1 过门禁<br/>硬风险有证据或批准缩小范围])

    subgraph B2[第 3 批 · B2／P2 · 共享契约先定、按所有者并行提取]
        F0[会话策略<br/>T01／T04／T06]
        F1[导航／面板关闭<br/>T02／T03]
        F2[文件缓冲／保存<br/>T05]
        F3[设置策略与 tokens<br/>T07／样式边界]
        F4[终端／远程能力契约<br/>T09／T10]
    end
    G2([G2 过门禁<br/>T08 命令同源／共享策略回归通过])

    subgraph B3[第 4 批 · B3／P3 · 首个完整会话切片]
        S0[Shell／导航／面板<br/>窗口与关闭集成]
        S1[Transcript<br/>流式内容／锚点／选择]
        S2[Composer／Picker<br/>草稿／附件／队列／浮层]
        S3[桌面与手机平台集成<br/>安全区／键盘／远程恢复]
    end
    G3([G3 过门禁<br/>桌面原生＋iOS／Android 真机会话任务])

    subgraph B4[第 5 批 · B4／P4 · 消费同一基础并行扩展]
        X0[文件树／编辑／预览<br/>规范缓冲与保存验收]
        X1[子代理列表／详情<br/>复用 Transcript／Composer]
        X2[设置界面与持久化<br/>消费 B2 策略／验证 fan-out]
        X3[Dock／工作区恢复<br/>按范围接入 C54–C58]
        X4[终端 renderer 集成<br/>远程 PTY 按范围启用]
    end
    G4([G4 过门禁<br/>桌面功能对照／移动子集与缺口明确])

    subgraph B5[第 6 批 · B5／P5 · 条件性 Git，不默认开放]
        Q0[先审计合入／范围／权限]
        Q1[已批准才迁移 Git 视图<br/>C59–C70／按能力拆包]
        Q0 -->|仅批准范围| Q1
    end
    G5([G5 过门禁<br/>范围内验收／无批准范围则显式跳过])

    subgraph B6[第 7 批 · B6／P6 · 按批准范围分平台并行签收]
        Z0[macOS<br/>构建／签名／安装更新]
        Z1[Windows<br/>原生依赖／进程／安装]
        Z2[Linux<br/>依赖／IME／安装]
        Z3[iOS<br/>真机恢复／签名／分发]
        Z4[Android<br/>生命周期／release／分发]
        Z5[Web<br/>浏览器／认证／部署缓存]
    end
    G6([G6 过门禁<br/>逐端签收＋统一发布／回滚审查])
    DONE[目标桌面完整替代通过并获批准后移除 GPUI UI 依赖<br/>NSH 默认入口已提前接管，不代表门禁通过]

    START --> A0 & A1
    A0 & A1 --> G0
    G0 --> R0 & R1 & R2 & R3 & R4
    R0 & R1 & R2 & R3 & R4 --> G1
    G1 --> F0 & F1 & F2 & F3 & F4
    F0 & F1 & F2 & F3 & F4 --> G2
    G2 --> S0 & S1 & S2 & S3
    S0 & S1 & S2 & S3 --> G3
    G3 --> X0 & X1 & X2 & X3 & X4
    X0 & X1 & X2 & X3 & X4 --> G4
    G4 --> Q0
    Q1 --> G5
    Q0 -.无批准范围：跳过.-> G5
    G5 --> Z0 & Z1 & Z2 & Z3 & Z4 & Z5
    Z0 & Z1 & Z2 & Z3 & Z4 & Z5 --> G6
    G6 --> DONE

    classDef b0 fill:#f1f5f9,stroke:#64748b,color:#17212f;
    classDef b1 fill:#fff4cc,stroke:#9a6700,color:#17212f;
    classDef b2 fill:#e0efff,stroke:#2463a6,color:#17212f;
    classDef b3 fill:#e0f5eb,stroke:#23744b,color:#17212f;
    classDef b4 fill:#ede7ff,stroke:#7251a6,color:#17212f;
    classDef b5 fill:#ffe6d5,stroke:#a85420,color:#17212f;
    classDef b6 fill:#dff4fb,stroke:#24748b,color:#17212f;
    classDef gate fill:#ffffff,stroke:#334155,color:#17212f,stroke-width:2px;
    class START,A0,A1 b0;
    class R0,R1,R2,R3,R4 b1;
    class F0,F1,F2,F3,F4 b2;
    class S0,S1,S2,S3 b3;
    class X0,X1,X2,X3,X4 b4;
    class Q0,Q1 b5;
    class Z0,Z1,Z2,Z3,Z4,Z5,DONE b6;
    class G0,G1,G2,G3,G4,G5,G6 gate;
```

### 5.1 并发边界与集成纪律

- 图中的包数是建议拆分，不是人员上限；一个包内部仍可能有依赖。
  本图不给日期／人天，不按组件数量估算进度。
- B1 的早期隔离入口已迁回现有 client，默认 `octarium-ui` 已切换 NSH；该入口接管不等于 G1–G6 通过。
  GPUI 回退 executable 已移除；剩余 GPUI 模块仅作为待迁移行为输入，最终应删除依赖。
  历史原型和测试配置不作为第二产品继续扩张。
  B2 的 T08 命令／焦点意图契约由指定所有者统一协调，
  由各包接入，不让五个包各自产生一套命令体系。焦点句柄仍归工具包适配。
- B2 的设置状态、hydration／revision 与 tokens 是基础；B4 才迁移设置界面并证明 live fan-out／flush。
  类似地，B2 文件／终端接口、B3 共享 Transcript／Composer 是 B4 功能包的输入，不重新复制实现。
- **同批可并行不等于同文件多人写**：按模块／资源所有权分包，独立 worktree 工作；
  共享契约、Cargo 清单和核心所有者集中合并，公共模块改动先协商。
- 每批保留一个集成／门禁负责人，不计入独立功能包；该角色不拥有第二份功能状态。
  GPUI／NSH 验证隔离配置，不能同时写同一个 store。
- 原计划声明 P0–P6 是依赖顺序，故默认保持 B4、B5 分批。不能因为文件和 Git 看似分属两屏就默认并行。
  真要合批，需先重核 Git 授权与合入、文件／Dock／设置等实际依赖、所有者和接口稳定性，另行更新排程。
- 此图是**完整范围的默认路径**。P5 不阻塞首个手机会话版本；若只发已批准的会话子集，
  可在 B3 任务验收后走该子集对应的 P6 门禁，不借此宣称 B4／B5 或其他平台已交付。
- B6 最多六个平台包仅在各端进入范围时成立；未选端保持未执行。
  G6 是逐端签收协调点，不要求全部六端同时发布，也不让一端通过替其他端背书。
  安全网络／文件保存／终端等未通过会阻断受影响的范围，不能用原型替代正式验收。

这些图不构成编译、原生窗口、真机、无障碍或发布验收证据。
