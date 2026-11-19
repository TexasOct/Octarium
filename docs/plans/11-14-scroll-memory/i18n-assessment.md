# I18n 实例、资源所有权与树状派发改造评估

日期：2026-11-15。状态：**本节保留实施前的源码观察与范围评估。后续已完成
共享解析资源、parent／child formatter 所有权与 locale 初始化适配，见
[共享资源交付](shared-resources.md)；根 UI context 与 worker 快照迁移仍未完成。**

下文“当前”、构造数量与行号均指本次评估时的基线，不应当作适配后的现状。

本次回应“很多 I18n 实例应统一为一个实例、沿树状路径派发”的要求。只读检查
当前源码与锁定依赖，没有附着进程统计实例、读取用户会话或重启应用；因此以下
数量是构造路径和保留关系的推导，不是当前运行 UI 的实测数量或内存收益。

## 结论

方向成立，但要分别统一三件事：

1. **昂贵的双语资源只解析一份并共享。** 当前存在真实重复，不只是很多 `Rc`
   句柄：每个 `I18n::new` 都构造一个 `Catalog`，解析中英文两份资源。
2. **UI 的 locale 权威放在根部，以响应式 context 沿 owner 树提供。** 多数主树
   已经共享根 I18n；把显式参数换成 context 本身不会消除 worker／Reader 的词表。
3. **worker 通过显式 locale／generation 快照同步。** UI `Rc<RefCell<_>>` 和 NSH
   context 不能直接跨线程。“一个业务本地化入口”不应被误解为所有线程争用一个
   可变 formatter，也不应让全局 locale 破坏窗口隔离或测试隔离。

建议先消除会话数量导致的资源倍增和新 Reader 的 locale 初始化缺口，再收敛
共享资源所有权，最后做 UI context 的接口迁移。AppKit 与 GPUI 使用同一个 NSH
App，方案共用；原生语言切换与 retained pane 验收仍须分别执行。

## 1. 当前真实构造与共享关系

### 1.1 每次构造的成本

- `crates/i18n/src/lib.rs:14–36`：`I18n` 持有 `locale` 和完整 `Catalog`；
  `I18n::new` 创建 catalog，`I18n::set_locale` 本身只修改 locale。
- `crates/i18n/src/catalog.rs:19–38`：每个 catalog 拥有英文、中文两个
  `FluentBundle<FluentResource>`，以及 diagnostics。
- `crates/i18n/src/catalog.rs:94–120`：加载使用
  `FluentResource::try_new(ftl.to_owned())`，每次重新分配源文并解析 AST。
- 当前 `crates/i18n/locales/en-US.ftl` 为 49,898 字节，
  `crates/i18n/locales/zh-CN.ftl` 为 48,385 字节，总计 **98,283 字节**。
  这只是每份 catalog 所复制的 FTL 源文规模，不是完整堆占用；还存在 AST、索引、
  memoizer、diagnostics 和分配器开销。二进制中的 `include_str!` 静态数据本身
  不会按实例复制，复制发生在加载路径。

正常生产代码有 **4 个直接构造位置**，另有 **1 个诊断构造位置**：

| 位置 | 当前意义 | 是否随会话数量放大 |
| --- | --- | --- |
| `apps/octarium-client/src/nsh/ui/app.rs:86` | UI 根 I18n | 通常每个 App／窗口一份 |
| `crates/ui/ui-message/src/locale.rs:19` | `SessionLocale` 工厂，供 parent projector 和 child Reader 使用 | **是，主要问题** |
| `crates/ui/ui-settings/src/view/copy.rs:17` | Settings 默认英文 callback，自带 catalog | 初始化备用值，随后由 app callback 替换 |
| `crates/ui/ui-sessions/src/composer/state.rs:109` | lazy thread-local fallback | 仅实际调用 fallback 的线程创建，不是每个 composer 一份 |
| `apps/octarium-client/src/nsh/scroll_memory.rs:457` | 隔离诊断根 | 仅显式运行诊断时创建 |

`crates/ui/ui-subagents/src/stream.rs` 中另外几处文本匹配位于注释，不计为构造点。

### 1.2 主树已经共享；传参多不等于实例多

`apps/octarium-client/src/nsh/ui/app.rs:85–114` 创建根
`Signal<Rc<RefCell<I18n>>>`，再把同一 handle 或 callback 交给各 feature。
消息、Files、Settings、shell、composer 等许多参数是在传同一个实例。

因此不应按 `I18n` 类型出现次数、`Rc::clone` 次数或函数参数数量估算实例。
只清理这些参数，可能改善接口，但不会解决下面的真实分配。

### 1.3 父会话：语言切换打散原本的共享

`crates/ui/ui-message/src/transcripts.rs:31–54`：新 projector 最初共享其
`Transcripts` 的 `SessionLocale`；`SessionLocale` 本身是
`Rc<RefCell<I18n>>`，clone 不解析资源。

但 `crates/ui/ui-message/src/transcripts.rs:69–77` 在真实 locale 变化时：

- 为 `Transcripts` 新建一个 `SessionLocale`；
- 为每个保留 projector 各自再新建一个；
- 标记需要重投影，保留已本地化字符串的正确失效行为。

若保留 P 个 projector，这一步可以从原来共享的一份变成 **1 + P 份 catalog**。
相同 locale 的重复设置有短路，并非每次 poll 都重新解析；旧实例替换后也可能
释放，不能据此直接判定无界泄漏。

### 1.4 子代理：实例跟随 retained Original，而非可见面板

- `crates/ui/ui-subagents/src/reading.rs:68–79`：每个 `Reader::default()` 都立即
  创建英文 `SessionLocale`，即便尚无 reading。
- `crates/ui/ui-sessions/src/controller/inspections.rs:34–50`：每个 retained
  `Original` 都拥有一个 Reader。
- `crates/ui/ui-sessions/src/controller/inspections.rs:187–201`：刷新同一目标时，
  `mem::take` 将旧 Reader 移给新请求，同时给旧 Original 留下一个**新建的默认
  Reader／catalog**。旧记录虽 `reading_retired`，仍保留该占位 Reader。
- `crates/ui/ui-sessions/src/controller/inspections.rs:65–69` 的 locale 更新仍遍历
  所有 Original；`reading_retired` 只让其跳过后续 evidence／reading adoption。
- Original 没有逐项剪枝；当前 admission 在每个 custody 的 **256 项**处拒绝新增。
  这是 receipts／Unknown custody 上限，不能为释放词表而删除未决操作。

一个 custody 中的 `Inspections` 覆盖所有 retained sessions；`SessionHandle`
是 weak handle，不会每次 clone 都复制一套。controller 换代会移交同一 custody，
不能简单按 controller 历史数量相乘。整个 custody／worker 销毁仍会释放资源。

**另一个应同时补测的正确性缺口：**
`apps/octarium-client/src/nsh/runtime/projection.rs:40–51` 在 locale 已应用时跳过
重复传播，`Inspections::set_locale` 只更新当时存在的 Reader；随后新建的 Reader
仍默认英文。源码显示“先切中文，再首次创建 child inspection”存在不继承当前
locale 的路径。需要回归测试确认和修复，不能只做共享而保留此初始化缺口。

### 1.5 可推导的数量，不冒充运行时实测

设 A 为 UI 根数量，B 为 worker `Transcripts` owner 数量，P 为 retained parent
projector 数量，D 为其中不再与 owner 共享的 catalog 数量，R 为 retained
Original 数量，F 为已初始化 composer fallback 的实际线程数量。

正常稳定结构的 catalog 数为：

```text
C = A + B + D + R + F       0 ≤ D ≤ P
```

通常 A = B = W（窗口／worker 成对）时：

```text
2W + R + F ≤ C ≤ 2W + P + R + F
```

当前单 custody 移交不复制的前提下，R ≤ 256W。Settings 初始化备用 catalog、
独立诊断实例和销毁／构造交接期须另计。举例 W=1、P=32、R=16、F=0，语言切换
打散全部 parent 共享后可以达到 50 份；这是说明结构的例子，**不是实测 50 份**。

## 2. 为什么不能只换成一个全局 Mutex 或 provide_context

### 2.1 formatter 的线程约束

锁定 `fluent-bundle 0.16.0` 的默认 bundle 使用非并发 memoizer：

- `fluent-bundle/src/lib.rs:123`：默认 `IntlLangMemoizer`；
- `intl-memoizer 0.5.3/src/lib.rs:179`：`RefCell<type_map::TypeMap>`；
- `type-map 0.5.1/src/lib.rs:108`：内部是 `Box<dyn Any>`，不具备 `Send`。

所以仅把**当前** Catalog 套进 `Arc<Mutex<_>>`，不会自动使其可跨线程。
依赖提供 `concurrent::FluentBundle::new_concurrent` 和并发 memoizer，但更换后
仍须编译验证完整 `Send + Sync` 边界，并测试锁竞争、嵌套格式化和诊断调用。
以上是锁定源码推断，本次没有运行 trait assertion 或并发基准。

依赖明确支持 `Arc<FluentResource>` 供多个 bundle 共用。因此更稳妥的首选是：

```text
共享的不可变双语资源 owner（解析一次）
  ├─ UI root：响应式 resolved locale + 轻量本地化 handle
  │    └─ feature facade → 子树 context／现有 callback
  └─ worker：显式 locale + generation
       └─ 有界 formatter owner → 多个 parent projector / child Reader
```

formatter 按执行线程／worker 有界，而不是按 session／Original 创建；资源 AST
只保留共享的一份。各 formatter 仍有自己的索引和 memoizer，不能称为所有内部
对象都只有一个。若要求连 formatter 也严格全局单实例，则需另选 concurrent
bundle 加同步的方案，承担串行化和 API 风险，不建议作为第一步。

### 2.2 context 必须响应式，并覆盖早建／保留 owner

NSH 0.5.1 的 `provide_context`／`use_context` 按 owner 继承和就近查找。
`create_root` **会继承创建时的 context**，只是生命周期不随父 owner 自动销毁；
不能笼统认为独立 root 天生丢失 context。

但继承的是当时的 context frame：

- `apps/octarium-client/src/nsh/ui/app.rs:28` 先建 `ViewState`，随后才创建根 I18n；
- `apps/octarium-client/src/nsh/window/lifecycle.rs:80` 提前建立 retained owner；
- session host 和动态 leaf 随后在这些 owner 下创建。

因此必须调整根初始化顺序，或给已建立的 retained root 显式 bridge；以后新建
窗口也须在正确 locale owner 下初始化。仅在 App 返回树前调用一次
`provide_context`，不能假设会追溯修改所有已有 root。

context 中应携带 `ReadSignal`／tracked accessor，而不是仅提供
`Rc<RefCell<I18n>>`：修改 RefCell 并不会自动让本地化文本重新计算。worker 不读
UI ambient context，而接收可测试的 locale／generation 快照。

### 2.3 diagnostics 与既有契约

`crates/i18n/src/diagnostics.rs:28–39` 在创建 diagnostics 时捕获 logger；现有
实例不随之后的 `install_logger` 更换 handle。去重目前也属于各实例。

共享后必须明确 logger 注入时机、去重范围、可测试的独立 owner，以及
`I18n::diagnostics(&self) -> &[Diagnostic]` 的语义。不能为了全局缓存而让早期
初始化永久捕获空 logger，或未经评估将借用 slice 改成 mutex 内引用／新 API。
建议优先共享不可变资源，保留明确定义的诊断 owner；有意改变去重或公开签名时
需更新 typed-i18n 契约与调用方，而不是夹带在内存优化中。

## 3. 改造范围：三层分别计数

以下为当前源码的**现有生产 Rust 文件**，去重后计数。不是一次性必须全改，也
不包括尚未选定的新 adapter 文件、Manifest、文档及全部测试。

### 阶段 A0：先修复资源放大与 locale 继承

最小候选 **3 个生产文件**，另加针对性测试：

- `crates/ui/ui-message/src/transcripts.rs`：同一个 owner 的 projector 保持共享，
  locale 变化仍将所有已本地化输出标脏。
- `crates/ui/ui-sessions/src/controller/inspections.rs`：保存当前 locale，保证新建
  和刷新后 Reader 的初始化正确；不删除 receipts／Unknown Original。
- `crates/ui/ui-subagents/src/reading.rs`：为 Reader 的初始 locale／资源注入提供
  明确入口，并避免 retired 占位状态再次承担完整 catalog。

实际是否还需修改 `SessionLocale` 的接口，以实施时验证为准。本阶段不等于
全应用只剩一份 catalog，也不关闭完整 context 迁移。

### 阶段 A：统一资源 owner 和 worker 注入，14 个现有生产文件

| owner | 文件 |
| --- | --- |
| 本地化核心（3） | `crates/i18n/src/lib.rs`、`crates/i18n/src/catalog.rs`、`crates/i18n/src/diagnostics.rs` |
| Parent／child（3） | `crates/ui/ui-message/src/locale.rs`、`crates/ui/ui-message/src/transcripts.rs`、`crates/ui/ui-subagents/src/reading.rs` |
| Session consumer（2） | `crates/ui/ui-sessions/src/controller/inspections.rs`、`crates/ui/ui-sessions/src/composer/state.rs` |
| Settings adapter（2） | `crates/ui/ui-settings/src/view/copy.rs`、`crates/ui/ui-settings/src/view/panel.rs` |
| App／worker（4） | `apps/octarium-client/src/nsh/runtime.rs`、`apps/octarium-client/src/nsh/runtime/lifecycle.rs`、`apps/octarium-client/src/nsh/runtime/projection.rs`、`apps/octarium-client/src/nsh/ui/app.rs` |

优先保持 UI feature 已有 callback 接口，不必为了词表共享立即改遍所有视图。

### 阶段 B：统一 UI context，42 个现有生产文件

其中 **7 个 owner／bridge 文件**：

- `apps/octarium-client/src/nsh/ui/app.rs`
- `apps/octarium-client/src/nsh/window.rs`
- `apps/octarium-client/src/nsh/window/lifecycle.rs`
- `apps/octarium-client/src/nsh/window/session/hosts.rs`
- `crates/ui/ui-settings/src/view/copy.rs`
- `crates/ui/ui-settings/src/view/panel.rs`
- `crates/ui/ui-sessions/src/composer/state.rs`

其余 **35 个 facade／视图签名迁移文件**：

| owner | 文件 |
| --- | --- |
| Client UI（12） | `apps/octarium-client/src/nsh/ui/conversation.rs`、`apps/octarium-client/src/nsh/ui/settings_syntax.rs`、`apps/octarium-client/src/nsh/ui/notifications.rs`、`apps/octarium-client/src/nsh/ui/dock/confirmation.rs`、`apps/octarium-client/src/nsh/ui/dock/projection.rs`、`apps/octarium-client/src/nsh/ui/dock/tabs.rs`、`apps/octarium-client/src/nsh/ui/hosts/file.rs`、`apps/octarium-client/src/nsh/ui/hosts/terminal.rs`、`apps/octarium-client/src/nsh/ui/shell/sidebar.rs`、`apps/octarium-client/src/nsh/ui/shell/titlebar.rs`、`apps/octarium-client/src/nsh/ui/shell/inspector.rs`、`apps/octarium-client/src/nsh/ui/shell/layout/resizing.rs` |
| Files（6） | `crates/ui/ui-files/src/view/files.rs`、`crates/ui/ui-files/src/view/editor.rs`、`crates/ui/ui-files/src/view/editor/body.rs`、`crates/ui/ui-files/src/view/editor/hosts.rs`、`crates/ui/ui-files/src/view/git.rs`、`crates/ui/ui-files/src/view/git/presentation.rs` |
| Message（4） | `crates/ui/ui-message/src/view.rs`、`crates/ui/ui-message/src/view/header.rs`、`crates/ui/ui-message/src/view/media.rs`、`crates/ui/ui-message/src/view/reply.rs` |
| Composer（8） | `crates/ui/ui-sessions/src/composer/view.rs`、`crates/ui/ui-sessions/src/composer/view/panel.rs`、`crates/ui/ui-sessions/src/composer/view/controls.rs`、`crates/ui/ui-sessions/src/composer/view/permissions.rs`、`crates/ui/ui-sessions/src/composer/view/queue.rs`、`crates/ui/ui-sessions/src/composer/view/attachments.rs`、`crates/ui/ui-sessions/src/composer/view/selectors.rs`、`crates/ui/ui-sessions/src/composer/view/selectors/search.rs` |
| Subagents（5） | `crates/ui/ui-subagents/src/view.rs`、`crates/ui/ui-subagents/src/view/copy.rs`、`crates/ui/ui-subagents/src/view/panel.rs`、`crates/ui/ui-subagents/src/view/details.rs`、`crates/ui/ui-subagents/src/view/reading.rs` |

A 与 B 重叠 4 个文件，故完整迁移现有生产文件并集为 **52 个**；再适配
`apps/octarium-client/src/nsh/scroll_memory.rs` 的独立诊断根，为 **53 个**。

已找到 **28 个**需检查显式 copy／locale 注入的测试文件。这不是全部测试改动
总数：catalog／diagnostics／parent／child 新回归、context bridge、新模块测试及
Manifest／README／契约变更应在选定接口后另列，不能把 53 当作最终工程总量。

`octarium-i18n` 应保持不依赖 NSH。响应式 adapter 可放到合适的共享 UI owner，
或独立的小型 `ui-i18n` 包；本次未选择，也未创建空包。若新建包，Manifest、锁
文件和 code index 属于额外范围。低层 `ui-text`／terminal 可以继续接收已解析
label／callback，避免让纯渲染层依赖 ambient app context。

## 4. 必须同时守住的失效与行为

共享不等于只改 locale 枚举：parent／child 投影中已生成的本地化字符串必须
重投影；相关 text request、时间显示及布局测量也必须按已有规则失效。

- 不以释放 catalog 为由删除会话、retained draft、Unknown receipt 或未决请求。
- 保持 namespace、来源／epoch／incarnation fences、精确 ACK 和 IME custody。
- 语言切换不丢编辑器文本、撤销、文件 buffer、焦点、disclosure、selection、
  follow 意图或滚动锚点；文字高度变化需要保持原有锚点补偿。
- 显示中文后新建 child inspection、反复刷新同一目标、退役旧请求、切工作区和
  reconnect 都须继承正确 locale，不靠再切一次语言“修复”。
- 不缓存带动态参数的最终字符串而遗漏参数／locale generation，也不跨窗口共享
  一个可随意修改的全局 locale。

## 5. 建议验收与先后顺序

1. **补可失败的构造测试**：增加受测试控制的 resource parse／catalog construct
   计数或身份断言。P=1／32／128，R=1／32／256；反复中英切换后，解析次数不
   随会话／Original／切换轮数增长。区分共享资源数量与轻量 formatter 数量。
2. **先做 A0，再做 A**：前者快速去掉明显放大；后者达到资源 owner 的统一。
   保留原有 typed key、变量类型、英文 fallback、时间／时区和脱敏 diagnostics。
3. **做 B 的 owner／bridge，再迁 feature facade**：验证初始 root、retained
   session root、动态 split leaf、独立窗口和隔离诊断根都能获得同一响应式入口。
   用带外 panic 传播的测试验证反应性，不能把 shielded harness PASS 当断言通过。
4. **worker 顺序与并发验证**：UI locale 更新与新 session／inspection 同时发生时
   不采用旧 generation 的派生文本；实际跨线程类型必须编译验证，格式化结果与
   现实现作 oracle。若选择全局锁方案，另测 contention／p95 延迟与重入。
5. **双 host 原生验收**：AppKit、GPUI 分别执行切换语言、后台页恢复、新建子
   代理、IME 输入、selection／Copy、滚动锚点和终端／文件页面；不把 headless
   context 测试当成原生输入／布局验收。
6. **同条件内存 A/B**：固定 source／binary、窗口／会话／Original 数与操作序列，
   记录构造次数、唯一资源数、当前 physical footprint、分配量和时间。当前约
   2 GiB 的 UI 观测不能直接归因 I18n，本次没有给出节省 MiB 或无泄漏结论。

推荐实施优先级：**A0 → A → B**。内存收益首先来自真实资源共享；树状派发
随后统一依赖来源、减少参数和漏接 locale 的风险，而不是用接口整理代替资源优化。
