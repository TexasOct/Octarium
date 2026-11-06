# Session UI 拆分

归档状态：按用户要求归档，stream crate 提取已完成。归档保留三个既有回归
失败和原生 IME／系统剪贴板未验收的限制，不代表完整回归已通过。
client/composer 独立 crate 仍待真实复用需求；本记录保留后续工作和历史证据。

目标是保留 `sessions-ui` 作为会话集成层，提取消息流展示到
`octarium-message-ui`。composer 先在当前 crate 内整理状态归属；client
与 composer 的独立 crate 等真实复用需求出现后再评估。

## 当前进度

| 步骤 | 状态 | 验收边界 |
| --- | --- | --- |
| 1. 整理状态归属 | 已实现 | `TranscriptState`、`ComposerState` 持有原有 retained 状态，实体和订阅生命周期保持原样 |
| 2. 借用输入与事件接口 | 边界已实现 | 渲染、同步、帧恢复验证及测量归入 stream；owner/input 独立，宿主适配器已分离 |
| 3. 提取 stream crate | 已实现；保留既有回归失败 | 展示实现及输入归属 `octarium-message-ui`，backend fixture 场景留在宿主；依赖方向为 sessions-ui → message-ui |
| 4. 评估 client/composer 提取 | 待实际复用 | 本轮不创建这两个 crate |

## 归档后改名与目录铺平

按用户要求，crate 改名为 `octarium-message-ui`，目录改为 `crates/message-ui`。
原 `src/stream/` 的模块和子目录整体移到 `src/`，由 crate 根直接声明；
groups、information 等自身的子模块层级继续保留。workspace、宿主依赖、
feature 转发、Rust 导入和本地 lockfile 接线同步更新。

22 个搬移的实现及测试文件逐字节保持一致，crate 根只调整模块路径。
外部依赖记录保持不变。本次验证通过：受影响包 fmt、全 workspace
all-targets check、受影响包严格 all-targets/all-features Clippy；message-ui
测试 **22 passed**，宿主投影测试 **43 passed**，启用 `test-support` 的
retained 集成测试 **3 passed**。

日志位于 `/tmp/message-ui-rename-{check,clippy,tests,projection,retained}.log`。
此次未重跑宿主完整 library suite；此前三个既有失败和原生交互验收限制
继续保留。下方首次提取及更早的历史记录沿用当时的包名和路径。

## 首次 stream crate 提取结果（历史记录）

以 `5df4f0d` 为基线，原 `panel/stream.rs` 与完整 `panel/stream/` 实现
迁入 `crates/session-stream-ui/src/`，包名为 `octarium-session-stream-ui`。
宿主通过私有模块别名连接该依赖；输入及 revision 类型仍只有一个定义。
新 crate 的普通依赖不包含 sessions-ui、backend、Pi 或 test-support。
Cargo.lock 仅调整本地包接线，903 个外部依赖记录逐项保持不变。

`SessionPanel`、资源、命令准入、通知、帧调度和精确 Copy 的宿主适配仍在
sessions-ui。跨 crate 的共享记录提供构造器并标记 `non_exhaustive`，私有
投影缓存及分组 summary 实现没有对外公开；`TranscriptState` 仍借用和持有
原有 retained 实体，未增加另一份会话模型。

宿主的 legacy 测试适配改为本地扩展 trait，避免为外部类型定义 inherent
impl。22 个内部 stream 测试随实现迁移，43 个 backend fixture 投影测试
仍在宿主。观测探针通过 `test-support` feature 暴露并由宿主转发；宿主的
行渲染采集在 `cfg(test)` 和 feature 消费者中连接同一个 owner。性能计数
改为中立事件回调，宿主测试接回原有计数器，生产依赖不引入测试库。

验证结果：

- 两个受影响包的 fmt、严格 all-targets/all-features Clippy 通过。
- 全 workspace、all-targets 的 locked/offline check 通过。
- 新 crate all-targets/all-features 测试：**22 passed**。
- 宿主完整 library 测试：**490 passed、3 failed、28 ignored**（270.30 秒）。
  加上迁出的 22 项，总数仍为 543，合计为迁移前的 512/3/28。
- 宿主 `typed_read`：**10 passed**；`stream_projection`：**43 passed**。
- 宿主 retained session 集成测试：**3 passed**；补验启用 `test-support`
  的 normal-library 集成目标也为 **3 passed**。

三个失败仍是下文记录的两个 Thinking 标题断言和一个 full-selection reflow
断言；没有降低断言、删除测试或新增忽略。实施代理超时取消后，已从完整
日志核实宿主测试最终结果，并重新执行 fmt、workspace check、严格 Clippy、
新 crate 测试和启用 feature 的 retained 集成测试，均有明确命令时限。

迁移差异的只读复核未发现渲染、缓存、source identity、文件回调、帧验证
或布局算法变化；构造器与原宿主初始化字段核对一致。正常库集成测试覆盖
了 feature 配置的编译和挂载，但尚无直接断言 `opening_painted_rows` 的下游
用例。虚拟 GPUI 测试不代表原生 IME 或系统剪贴板已经验收。

本轮日志：`/tmp/stream-crate-final-{check,clippy,tests,retained}.log`，宿主完整
结果为 `/tmp/host-full-tests.log`，针对性测试为
`/tmp/host-{typed,projection,retained}-tests.log`。未执行 commit 或 push。

后续工作是排查既有三个失败并按需补齐原生交互验收；client/composer 的独立
crate 仍等实际复用需求。以下保留提取前的内部收口与历史验证记录；其中
`panel/stream*` 指迁移前路径，当前实现位于新 crate。

## 已实现的渲染边界

`panel/stream/render.rs` 定义 `TranscriptInput<'a>`，借用原有 scroller、
activity groups、geometry、detail scrolls 和渲染观察器。mount revision
保留实际 owner 的值。输入不复制会话内容，不携带草稿或命令权限。

`panel/stream.rs` 的 `ConversationRender` 接收该输入、locale、focus、文件打开回调、展开状态读取
回调及 `TranscriptEvents`。`render_conversation` 只要求 `App`，无需
`Context<SessionPanel>`。`InformationRows` 不再引用 `SessionResource` 或
`SessionPanel`。

事件覆盖图片打开、模型发现重试、信息行展开、分组展开、分组重新测量。
`panel/transcript.rs` 中的 `SessionPanel::transcript_events` 是当前宿主适配点；它保留弱实体生命周期和
原有 resource 通知、controller 准入及测量顺序。展开读取回调在绘制时查询
retained owner 的当前值，避免缓存行捕获旧值。嵌套列表测量仍由 sibling
canvas 延迟执行，等列表释放布局借用后才更新 scroller。

## 已实现的同步边界

`TranscriptSync<'a>` 借用 `TranscriptState`、真实的 `TranscriptRead<'a>` 和
resource 中原有的展开状态集合。`ClientPresentation::transcript_parts_mut`
从互不重叠的 observation 与 disclosure 字段提供这组借用，saved preview
优先级与不可用输入行为保持原样。同步不创建会话副本或另一份展开状态。

投影更新、disclosure 迁移与继承、分组重建、可见行更新和恢复请求生成已在
该边界内执行，不再访问 `SessionPanel` 或 `SessionResource`。
`SessionPanel` 的同步和分组展开入口只负责进入 resource 更新作用域、提供
借用及保留通知。首次 legacy 迁移使用借用输入中的实际 timeline/stream
信息，source/revision/epoch/completion provenance 没有替换。

独立源码复核未发现此次同步抽取的语义回归。

## 已实现的帧验证与状态归属

`TranscriptState::accept_frame` 处理旧帧拒绝及过期恢复请求失效；
`validate_frame_restore` 处理 pane 宽度变化、当前 mount/展开状态与 probe
校验、offset clamp、verified anchor 和有界重试。宿主保留弱实体生命周期、
下一帧注册、窗口尺寸变化处理、重调度、通知及 after-layout 同步调用。
独立复核逐项对比了本轮修改前源码快照，未发现上述判断或通知顺序变化。

信息行和分组行的重新测量归入 `TranscriptState`；信息行的 resource 展开
修改仍由宿主执行，保留 resource 通知在测量之前、panel 通知在测量之后的
顺序。嵌套分组测量仍由 sibling canvas 延迟触发。

`panel/stream/owner.rs` 现在定义 `TranscriptState`、`PaneGeometry` 与
`RowRenderObserver`；原有对外 observer 导出保留。`panel/stream/input.rs`
持有完整的 `TranscriptRead`/revision/origin 类型族，生产代码不再从 resource
模块获取这些类型。resource 为现有测试保留兼容重导出，输入的 legacy
构造器也仍是测试适配。此次迁移不增加 crate 或改变实体创建与持有方式。

## 独立模块提取

原 `panel/stream/anchors.rs` 已拆分：

- `panel/stream.rs` 定义 `panel::stream`，持有渲染、同步、锚点恢复及测量算法，
  不引用 `SessionPanel`、`SessionResource` 或 `crate::resource`。
- `panel/transcript.rs` 只保留宿主适配：弱事件目标、展开状态读写、resource
  借用、通知、精确 Copy、帧调度、测试导航和 composer/resource 观察协调。
- groups 和 owner 的锚点及恢复请求类型引用改为 `stream`；对宿主适配开放的
  结构和方法限定在 panel 内，未增加外部 API。

展示依赖已统一到 `panel/stream/`：owner、render、groups、scroller、projection、
rows、content、document、information/sections、image tile、tool summary、skill、
layout、locale 和 work-time 均由 `panel::stream` 声明。panel 只为现有宿主
调用保留私有兼容别名；共享 layout/locale 没有复制 owner。搬入的顶层
`pub(super)` 使用 `pub(in crate::panel)` 保持原作用域，嵌套实现保持私有。

`SessionPanel::text` 与 `sync_work_timer` 已移入 `panel/transcript.rs`；stream
仅保留 locale 映射与计时展示实体。文件打开类型和 Markdown 检测直接来自
text-ui，不再经宿主别名获取。输入模块也已由 stream 声明，crate 根和 panel
只保留同一模块的别名，没有重复定义 revision 类型。

`panel/tests/stream_adapters.rs` 持有 test-only legacy read/update 适配器。
43 个使用 backend fixture 的投影场景迁入 `panel/tests/stream_projection.rs`，
原有断言保留；私有缓存重新折叠测试留在 stream，改用借用的领域输入，
仍直接验证旧 atom 遇到 sibling 歧义后的缓存失效。宿主测试所需的 stream
rows、placeholder、committed source/visibility 观测通过三个 `cfg(test)`
probe 提供，没有公开 Atom、CachedItem 或 fold_execution。

独立源码复核确认 stream 生产代码和内部测试均无 SessionPanel、SessionResource、
backend 或 Pi 依赖，43 个宿主场景与一个私有缓存测试均保持注册。测试总数
仍为 543。这是同 crate 的边界收口，尚未提取 `octarium-session-stream-ui`。

## 提取前记录的剩余工作

1. 先解决或明确归属当前验证失败，再冻结跨 crate 的最小接口。
2. crate 提取放在内部收口之后，届时同时处理 panel 限定可见性、共享 layout/
   locale 接口和宿主测试 probe 的跨 crate 替代，不移动资源修改或会话命令权限。
3. client/composer 的独立 crate 仍等真实复用需求。

## 展示依赖收口后的最新验证

fmt、全 targets check 和严格 all-features Clippy 均通过。完整 library 测试
为 **512 passed、3 failed、28 ignored**（269.23 秒），总计仍为 543；随后
单独执行 retained session 集成测试，**3 passed**。没有删除或忽略测试。

两项失败仍是历史 Thinking 标题断言。本轮另出现
`desktop_full_selection_survives_outer_scroll_and_reflow_then_returns_to_range_copy`：
Output 宽度由 712 变为 400，高度均为 3900，未满足高度增加的断言。单独
执行可复现；临时仅把展示模块恢复为 panel sibling、保留同一份实现与 fixture
的对照执行也得到完全相同的失败。对照后两个接线文件已逐字恢复，并非回退
工作区。该对照不能确定布局根因，也不能代替完整历史基线；此项仍待独立排查。
没有修改该断言或布局实现来绕过失败。

恢复最终模块接线后，再次通过 fmt 与严格 Clippy；`--lib panel::stream`
为 **22 passed**，`--lib panel::tests::stream_projection` 为 **43 passed**，
`git diff --check` 通过。上述完整回归的三个失败仍如实保留。

验证日志在 `/tmp/stream-closure-{fmt,clippy,test,retained}.log`；单项复现及
拓扑对照分别为 `/tmp/stream-closure-reflow.log` 与
`/tmp/stream-closure-flat-topology.log`。以下保留此前阶段的历史执行记录。

## 验证

按根 README 使用 package-scoped fmt、check、严格 Clippy 和全部 targets
测试。迁移后同时检查新 crate 与集成 crate。

重点回归：真实 disclosure 点击、wheel pause、滚动锚点、locale/theme 与
inactive/active 切换、精确 Copy、Markdown 缓存、source identity 以及
composer/scroller 实体不重建。现有 `typed_read`、`transcript`、布局与
retained session 测试继续保留，不为满足拆分修改行为断言。

前一轮记录为 512 passed、2 failed、28 ignored；两项 Thinking 标题断言曾在
前一轮修改前源码复现。这是历史基线，不能当作当前版本的测试结果。
虚拟 GPUI 测试也不代表原生窗口、系统剪贴板或 IME 候选窗已经验收。

渲染边界修改后的实际结果（同步边界的后续验证另记）：

- `cargo fmt -p octarium-sessions-ui -- --check`：通过。
- `cargo check -p octarium-sessions-ui --all-targets --locked --offline -j1`：通过。
- `cargo clippy -p octarium-sessions-ui --all-targets --all-features --locked --offline -j1 -- -D warnings`：通过。
- `cargo test -p octarium-sessions-ui --all-targets --locked --offline -j1 -- --test-threads=1`：library target 为 512 passed、2 failed、28 ignored；失败后 Cargo 停止，不能视作其他 targets 已执行。
- 随后单独运行 `cargo test -p octarium-sessions-ui --test retained_sessions --locked --offline -j1 -- --test-threads=1`：3 passed。

该轮失败项为 `empty_history_thinking_has_no_controls_rows_or_extra_gaps` 和
`thinking_stream_updates_completion_and_remount_preserve_disclosure`，与历史基线
同名。此次没有修改相关标题行为或断言，也没有重复回退源码做基线测试。
独立源码复核未发现事件回调回归；现有测试对分组延迟重新测量有布局覆盖，
但未单独证明每次高度差异触发事件，locale 切换后已展开内容的可见性也仍有
针对性验收空间。

随后抽取 `TranscriptSync` 并增加真实 owner 的 split-borrow accessor 后，
再次执行相同的 package-scoped 检查：fmt、全 targets check、严格 Clippy
均通过；全包测试的 library target 为 512 passed、2 failed、28 ignored
（270.85 秒），失败项仍为上述两项。随后单独运行 retained session 集成
测试，3 passed。此次没有新增失败项，也没有修改测试断言。同步边界已通过
现有实际分组展开、内部滚轮、deferred pairing 和 inactive 行为用例。

帧恢复与重新测量抽取后，全包测试的 library target 再次得到 512 passed、
2 failed、28 ignored（264.55 秒），仍为上述 Thinking 断言失败。owner/input
类型迁移后补跑 `--lib panel::tests::typed_read`：10 passed；单独的
`--test retained_sessions`：3 passed。最终 package-scoped fmt、全 targets
check 和严格 Clippy 均通过；没有改动拆分相关测试断言。

验证期间，工作区新增 completion 测试一度因元素 ID 索引推断为 `i32` 阻止
library test 编译。补上了 `usize` 测试索引，保留原有断言；该文件还有并行
修改，最终只对当前内容执行了 package 格式化及编译/Clippy 检查。上面的
512/2/28 是帧抽取那一版完整 library 执行记录，不代表随后新增的 completion
测试也已完整运行。

本轮独立模块提取后的验证：package-scoped fmt、全 targets check、严格
Clippy 均通过；全包测试的 library target 为 **513 passed、2 failed、
28 ignored**（268.90 秒）。新增 completion 多行元数据测试此次已通过，
两项失败仍为上述 Thinking 标题断言。Cargo 在 library 失败后停止，因此
另行执行 `--test retained_sessions`，**3 passed**。独立源码复核未发现迁移
引入的行为回归；stream 算法模块没有宿主/resource 类型引用。没有修改测试
断言、依赖版本或外部 API。
