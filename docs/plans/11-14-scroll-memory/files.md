# 预计修改文件清单

**状态：P0 实施前的源码依赖估算；不是已修改文件清单。**
P0 诊断入口现已实现，实际文件与验证见 [实施进度](progress.md)；
P1 已落地子代理复用、宿主窄模型、immutable row／文本准备与 lazy Copy；
composer tracked narrow reads 和 terminal 保守 run／有界 draw-local 复用也已实现，
P1 尚未整体完成。实际三路交付与验证见 [integration.md](integration.md)。新增宿主窄模型
`apps/octarium-client/src/nsh/window/session/hosts/model.rs` 及其 `model/tests.rs`
不在原统计内；下面 52 个主线文件仍是历史方案估算。
后续新增的 [双宿主与通用化要求](generalization.md) 尚未计入这次历史统计：
GPUI 诊断接入已修改 `apps/octarium-client/src/nsh/gpui.rs`，新增
`apps/octarium-client/src/nsh/scroll_memory/host.rs`；最终拟提取的
`crates/ui-scroll/` 及第二个消费者须在实现前重新统计，不能仍用 52 代表总量。

本清单对应 [技术设计](design.md) 与 [实施门禁](implement.md)，以统计时的
NSH 工作树为准。行号是定位线索，不是固定补丁位置。

## 1. 统计口径与结论

采用下面的具体拆分作为估算基准：

- 消息行使用显式的共享不可变句柄；主会话和子代理继续共用同一种行 DTO。
- 阅读需求使用独立、合并最新状态的 UI→worker 通道，不塞进草稿／业务命令队列。
  按消费者汇总需求，带来源与代际约束；释放阅读需求不代表关闭会话或撤销操作。
- 最初估算把可变高度索引放在 `ui-message`，现在只作为首个消费者的临时落点；
  最终必须按 [通用化方案](generalization.md) 提取到 `ui-scroll` 并有第二个非消息
  消费者。原生滚动、来源跟随及恢复由各自阅读器负责，不增加子代理嵌套滚动。
- 图片共享准备与字节准入放在现有 native image owner 下。
- P0 合成诊断默认编译，运行须显式传入 `--scroll-memory`；在生产配置／后端
  初始化之前分支，不增加默认启动行为，不连接用户 daemon、草稿或 provider。

| 主线类别 | 去重文件数 |
| --- | ---: |
| 修改现有生产／配置文件 | 24 |
| 修改现有测试文件 | 13 |
| 新增生产／诊断模块 | 8 |
| 新增测试模块 | 7 |
| **P0–P4 主线预计合计** | **52** |

涉及五个现有包，按现有文件与新增文件合计：

| 包／目录 | 主线文件数 |
| --- | ---: |
| `octarium-client` — `apps/octarium-client/` | 18 |
| `octarium-ui-sessions` — `crates/ui/ui-sessions/` | 3 |
| `octarium-ui-message` — `crates/ui/ui-message/` | 19 |
| `octarium-ui-subagents` — `crates/ui/ui-subagents/` | 6 |
| `octarium-ui-text` — `crates/ui/ui-text/` | 6 |
| **合计** | **52** |

另有 **16 个条件性生产文件候选**，见第 5 节，不计入主线 52 个。
条件工作若触发，其测试改动须另行补齐，不把候选数当作最终总量。

这是对当前技术方案的文件级估算，不是要求一次修改 52 个文件：
P0 基线先行，后续每个阶段单独验证。新增路径、辅助模块是否合并，以及局部函数
能否维持原签名，仍可能改变最终数量。相同文件跨多个阶段只计一次。

## 2. 现有生产／配置文件：24 个

“主线”表示采用上述方案时的预期改动，不表示跳过 P0 就可以实施。

| ID | 文件 | 阶段／具体职责 |
| --- | --- | --- |
| A01 | `apps/octarium-client/Cargo.toml` | P0：默认编译合成诊断入口的 feature，运行仍须显式传入 `--scroll-memory`；复用现有二进制，不预设新依赖 |
| A02 | `apps/octarium-client/src/nsh.rs:33` | P0：诊断入口注册和启动分支；在生产 profile／backend 初始化之前拒绝或进入诊断模式 |
| A03 | `apps/octarium-client/src/nsh/ui/conversation.rs:37,55,350,367,455` | P1–P3：共享行消费；拆出可释放阅读树；逻辑锚点、follow、视口接入及阅读需求生产 |
| A04 | `apps/octarium-client/src/nsh/ui/app.rs:408–466` | P2：汇总实际 pane 可见性与阅读需求；不把 IME 保持 host 可见误当成整棵阅读树必须常驻 |
| A05 | `apps/octarium-client/src/nsh/window/session/hosts.rs:31,227,264–284,474–495` | P1–P2：先筛 session 再投影 host；保留 composer／回执 custody，单独保留轻量阅读状态与交互 pins |
| A06 | `apps/octarium-client/src/nsh/runtime.rs:77,137,164` | P2：独立阅读需求槽、worker 状态及新模块注册；不改业务命令语义 |
| A07 | `apps/octarium-client/src/nsh/runtime/lifecycle.rs:16–102,131` | P2：需求槽初始化、轮询及生命周期接线；保持现有 latest-model 发布行为 |
| A08 | `apps/octarium-client/src/nsh/runtime/projection.rs:18,55,88–105` | P1–P2：读取增量／共享投影；把权威观察与昂贵阅读派生分开，按需求投影 |
| A09 | `apps/octarium-client/src/nsh/runtime/workspace.rs:197–199` | P2：初始化／切换工作区时采用同样的阅读需求规则，避免 bootstrap 绕过按需投影 |
| A10 | `crates/ui/ui-sessions/src/row.rs:25,43` | P1：`SessionRow.transcript` 及 `from_snapshot` 接收共享行集合；这是跨 crate 类型传播点 |
| A11 | `crates/ui/ui-message/src/rows.rs:56,112,147,443,469,479` | P1：共享行／递归 children 类型、增量 DTO 投影、精确 Copy 与 disclosure 查询；注册 row-store 模块 |
| A12 | `crates/ui/ui-message/src/transcripts.rs:19,44,92–126` | P1–P2：使用 changed rows 刷新分组和行存储；保留来源身份骨架，计量／淘汰可重建派生数据 |
| A13 | `crates/ui/ui-message/src/view.rs:47,73,170,287,408` | P1–P3：共享 signal／memo 类型；不变请求复用、按需 Copy；章节挂载和共享高度索引接入 |
| A14 | `crates/ui/ui-message/src/view/header.rs:19–26,78` | P1–P3：共享行类型、当前树 disclosure 重验证；不随未挂载项丢失独立折叠状态 |
| A15 | `crates/ui/ui-message/src/view/header/activity.rs:57` | P1：`ReadSignal<TranscriptRow>` 向共享句柄消费的签名适配，不改样式 |
| A16 | `crates/ui/ui-message/src/view/media.rs:6,48–90` | P1／P4：共享行类型适配；将发生位置／动作身份与准备缓存身份分离，接入阅读作用域 |
| A17 | `crates/ui/ui-message/src/view/reply.rs:18–63` | P1：延迟构造 Copy 汇总，保留分段边界、不可变源捕获及激活时重验证 |
| A18 | `crates/ui/ui-message/src/view/reading.rs:99` | P1／P3：复用 Modern 文档准备结果；为块级展示保留全量定义上下文与源映射 |
| A19 | `crates/ui/ui-subagents/src/reading.rs:46,92,178` | P1：`ChildReading.rows` 与投影结果使用共享行；复用公共增量路径，保留 child canonical／live 身份 |
| A20 | `crates/ui/ui-subagents/src/view/reading.rs:25–48,83–87` | P1：子代理阅读器的共享集合／递归 disclosure 收集适配；不新增嵌套滚动 |
| A21 | `crates/ui/ui-text/src/image/native.rs:14,44,291,338` | P4：共享准备、编码／处理中字节准入和最后持有者释放；注册 preparation 模块 |
| A22 | `crates/ui/ui-sessions/src/controller/inspections.rs` | P2：保留 child evidence／receipt／Unknown 推进，只按需求采用和重投影昂贵 reader；恢复需求时即使 snapshot revision 未变也补齐 |
| A23 | `crates/ui/ui-subagents/src/view/panel.rs` | P2：从 caller 接入 pane 可见性、选中来源和需求回报，向 details 传递；这是 child 按需派生的必经路径 |
| A24 | `crates/ui/ui-subagents/src/view/details.rs` | P2：结合 Transcript tab／选中 target 产生和撤销 reading demand；隐藏阅读树不撤销原 inspection 请求 |

说明：只在 app 层把 `Vec<TranscriptRow>` 包成 `Arc` 无法完成行级共享。
当前 `SessionRow`、`ChildReading`、渲染 signal／memo 及递归子行均需要一起适配；
否则会留下第二条全量复制路径。

## 3. 现有测试文件：13 个

这些测试随行类型迁移或资源生命周期变化而更新，不删除原有行为断言。

| ID | 文件 | 更新重点 |
| --- | --- | --- |
| T01 | `apps/octarium-client/src/nsh/window/session/hosts/tests.rs` | host 发布与 parking；composer 原生父节点、IME、选择／草稿／ACK／Unknown custody 连续性 |
| T02 | `crates/ui/ui-message/src/rows/tests.rs` | 共享行 fixture、locale／来源／group state、查找与增量等价性 |
| T03 | `crates/ui/ui-message/src/view/tests.rs` | 共享 signal／memo fixture；disclosure、精确 Copy、源失效 |
| T04 | `crates/ui/ui-message/src/view/reply/tests.rs` | 共享行 fixture；延迟 Copy、文本分段与相邻 footer 边界 |
| T05 | `crates/ui/ui-message/src/view/tests/media.rs` | 原地修改 fixture 的替换方式；图片发生位置与源身份不能因共享准备混淆 |
| T06 | `crates/ui/ui-message/src/view/tests/mounted.rs` | 共享行 fixture；挂载／释放、几何、stale Copy、选择与恢复 |
| T07 | `crates/ui/ui-message/src/view/tests/tool_states.rs` | 子行／section fixture；工具状态和折叠层级不因共享或卸载而改变 |
| T08 | `crates/ui/ui-subagents/src/reading/tests.rs` | 共享快照指针复用、canonical／live、稳定 key、locale 替换 |
| T09 | `crates/ui/ui-text/src/image/native/tests.rs` | 现有 PNG 上限、permit／reservation 断言；新增编码预算与共享结果持有关系 |
| T10 | `crates/ui/ui-text/src/image/native/tests/mounted.rs` | 同源多处挂载、等待取消、modal 关闭、最后 listener 释放与预算恢复 |
| T11 | `crates/ui/ui-text/src/image/native/tests/mounted/viewer.rs` | modal 再打开／共享准备后仍保持 zoom、pan、focus 及资源生命周期 |
| T12 | `crates/ui/ui-sessions/src/controller/inspections/tests.rs` | 隐藏时证据／回执仍推进，显示时补齐，locale 延迟，retired／stale target 不采用；保留原请求生命周期断言 |
| T13 | `crates/ui/ui-subagents/src/view/panel/tests.rs` | panel 入口签名适配；pane／tab／target 切换的需求发布、撤销与来源拒绝 |

mounted 单测仍不等于真实 AppKit／GPUI 窗口滚动验收；P0 诊断入口用于补这一层。

## 4. 建议新增：15 个文件

以下是 **P0 实施前** 的建议路径；N01–N04 现已存在，其余为后续估算。
名称和拆分不是已经确定的公共 Interface；N12–N13 的算法最终归属由通用化方案取代。
新生产模块按正常 `mod foo;` 注册在拥有它的父模块中，不使用生产 `#[path]`。
测试模块使用对应父模块的 `#[cfg(test)] mod tests;`。

| ID | 类别 | 建议路径 | 职责／注册关系 |
| --- | --- | --- | --- |
| N01 | 诊断模块 | `apps/octarium-client/src/nsh/scroll_memory.rs` | P0：原生合成阅读场景入口；由 `apps/octarium-client/src/nsh.rs` 注册 |
| N02 | 诊断模块 | `apps/octarium-client/src/nsh/scroll_memory/fixture.rs` | P0：固定消息／尾部更新／重复图片／会话切换输入；由 N01 注册 |
| N03 | 诊断模块 | `apps/octarium-client/src/nsh/scroll_memory/metrics.rs` | P0：有界计数与分阶段输出；不记录正文／草稿，不做无界采样列表；由 N01 注册 |
| N04 | 测试模块 | `apps/octarium-client/src/nsh/scroll_memory/tests.rs` | P0：fixture 确定性、诊断隔离与统计有界性；由 N01 注册 |
| N05 | 生产模块 | `apps/octarium-client/src/nsh/ui/conversation/reading.rs` | P2–P3：轻量 reading state、交互 pins、逻辑锚点及可释放树的挂载策略；由 A03 注册 |
| N06 | 测试模块 | `apps/octarium-client/src/nsh/ui/conversation/reading/tests.rs` | P2–P3：park／restore、暂停跟随、来源替换、pin 释放；由 N05 注册 |
| N07 | 生产模块 | `apps/octarium-client/src/nsh/runtime/reading.rs` | P2：按消费者合并最新需求、来源校验和 worker 按需派生；由 A06 注册 |
| N08 | 测试模块 | `apps/octarium-client/src/nsh/runtime/reading/tests.rs` | P2：多 pane 需求、旧代际拒绝、需求撤销不等于操作关闭；由 N07 注册 |
| N09 | 生产模块 | `crates/ui/ui-message/src/rows/store.rs` | P1：不可变共享行集合、按 RowId 更新与旧快照有效性；由 A11 注册 |
| N10 | 测试模块 | `crates/ui/ui-message/src/rows/store/tests.rs` | P1：未变化行共享、变化行替换、递归 children、旧快照不被修改；由 N09 注册 |
| N11 | 测试模块 | `crates/ui/ui-message/src/transcripts/tests.rs` | P1–P2：增量／完整投影等价、跳版本恢复、locale／拓扑／context 失效、冷缓存重建；由 A12 注册 |
| N12 | 生产模块 | `crates/ui/ui-message/src/view/viewport.rs` | P3：首个消费者的视口适配与临时纯算法；最终高度索引／窗口算法必须提取到 `ui-scroll`；不拥有 app 操作状态；由 A13 注册 |
| N13 | 测试模块 | `crates/ui/ui-message/src/view/viewport/tests.rs` | P3：前缀高度查询、插入／更新、超长块、宽度失效及锚点计算；由 N12 注册 |
| N14 | 生产模块 | `crates/ui/ui-text/src/image/native/preparation.rs` | P4：owner-scoped single-flight、共享完成、字节租约和等待／取消；由 A21 注册 |
| N15 | 测试模块 | `crates/ui/ui-text/src/image/native/preparation/tests.rs` | P4：同源合并、策略隔离、预算拒绝、并发取消、编码失败、最后持有者释放；由 N14 注册 |

因此无需仅为这些子模块改动 `crates/ui/ui-message/src/lib.rs` 或
`crates/ui/ui-text/src/lib.rs`：现有父模块已经注册。也不需要新建独立诊断 crate。

阅读需求通道不是一次性事件日志：每个消费者必须有可撤销、带代际的最新需求，
不能只维护一个全局 selected-session，也不能在快速切换时积压历史需求。
具体容量与超限策略在 P2 冻结，不能为了限额丢弃 composer／操作 custody。

## 5. 条件性生产文件候选：16 个，不计入主线

只有满足对应触发条件才纳入补丁。以下不是“顺便都改”的清单。

| ID | 文件 | 触发条件 |
| --- | --- | --- |
| C01 | `apps/octarium-client/src/nsh/model.rs` | host 窄投影无法在现有 Model 形状内完成，必须引入专用 host read model；仅因 SessionRow 内部变化不必改 |
| C02 | `crates/ui/ui-message/src/groups.rs` | 现有 `refresh` 返回的信息不足以更新受影响 header／拓扑，或需要扩展逻辑锚点 |
| C03 | `crates/ui/ui-message/src/presentation.rs` | changed rows／上下文依赖失效信息不足，或证明冷缓存无法从保留身份安全重建 |
| C04 | `crates/ui/ui-text/src/document.rs` | 现有 Rc／OnceCell 请求共享不足以承载复用；优先修调用方，不默认重写 TextDocument |
| C05 | `crates/ui/ui-text/src/native.rs` | 块级挂载或跨视口原生选择确实要求调整文本渲染 Interface；需先通过原型验证 |
| C06 | `crates/ui/ui-text/src/image.rs` | 新编码／in-flight 准入必须与现有解码租约共同管理，或实测支持解码阶段降采样；保留原安全限额 |
| C07 | `crates/ui/ui-text/src/image/native/viewer.rs` | 需要显式注入准备缓存作用域；如果现有 load seam 足够，则不用改 modal 几何／交互 |
| C08 | `crates/service/src/lib.rs` | P5 停止输出实验把大额 live 分配定位到 session snapshot 构建 |
| C09 | `crates/service/src/session.rs` | P5 定位到不可变 snapshot 装饰／发布和同时存活版本，而非 allocator 空页 |
| C10 | `apps/octarium-daemon/src/ipc/connection.rs` | P5 定位到全量事件转换、编码缓冲、分块／writer queue，需要有界计量或优化 |
| C11 | `crates/wire/src/session.rs` | P5 分配归因确认实际 DTO 转换是主要成本 |
| C12 | `crates/ui/ui-terminal/src/controller/runtime.rs` | P5／S7 需要导出真实 history／cell-storage 计数；不默认改变历史行数 |
| C13 | `crates/ui/ui-terminal/src/controller.rs` | 需要将上述计数纳入只读观察；不得让隐藏等于停止 parser 或 PTY |
| C14 | `apps/octarium-client/src/nsh/runtime/terminal.rs` | 需要汇总 retained terminal 数量／字节；现有 `runtime.rs`、`runtime/workspace.rs` 已在 A06、A09，不重复计数 |
| C15 | `crates/ui/ui-files/src/navigator/projection.rs` | S7 确认 expanded tree 足够大，需要为树视口提供索引／高度信息 |
| C16 | `crates/ui/ui-files/src/view/files.rs` | 同 C15，给已展开的扁平投影增加视口挂载；不重写文件系统／后端 |

A23、A24 已因 child reading demand 计入主线；子代理的外层视口接入可在同一文件中
继续实施，但不能只完成需求传递就宣称子代理已虚拟化。

`SessionHandle::poll_inspections` 和 `set_reading_locale` 就定义在 A22 中，现有
runtime lifecycle／projection caller 已计入 A07／A08；不需要为了转发再修改
`crates/ui/ui-sessions/src/controller.rs`、`crates/ui/ui-sessions/src/controller/custody.rs`
或 `apps/octarium-client/src/nsh/runtime/session.rs`。

daemon 的 codec、subscriber queues、duplicate ledger、executor queues 属于不同
owner；没有分配证据前，不扩大到这些文件，更不直接更换 allocator。

若触发相应条件，补充检查现有测试所有者：

- snapshot：`crates/service/src/tests/snapshot_projection.rs`。
- terminal：`crates/ui/ui-terminal/src/controller/runtime/tests.rs`。
- files tree：`crates/ui/ui-files/src/navigator/model/tests.rs`、
  `crates/ui/ui-files/src/view/files/modern_tests.rs`、
  `crates/ui/ui-files/src/view/files/tests.rs`。
- 子代理外层视口：`crates/ui/ui-subagents/src/view/panel/tests/scope_callbacks.rs`。

## 6. 需要回归，但不预先判定要修改的文件

- `crates/ui/ui-message/src/presentation/tests/groups.rs`：分组语义回归。
- `crates/ui/ui-text/src/image/tests.rs`：解码／方向／安全限额／permits／像素池。
- `crates/ui/ui-text/src/image/native/viewer/geometry/tests.rs`：zoom／pan／resize。
- `apps/octarium-client/src/nsh/ui/dock/pane/tests.rs`：跨 pane／workspace 放置与保留。
- `crates/ui/ui-terminal/src/frame/tests.rs`：可见网格，而非整个历史。

原生文件编辑器已经窗口化；`crates/ui/ui-files/src/view/editor.rs` 不列为本轮必改。
`crates/ui/ui-terminal/src/frame.rs` 也不列为重写目标。

## 7. 文档与第一批实施范围

本清单最初编写时只改了计划文档。随后 P0 已修改诊断启动和阅读器观测钩子，
并新增纯协议 driver 与 launch/fixture/metrics 的独立测试模块，实际拆分与上述
预计路径并不完全相同，见 [实施进度](progress.md)。主线 52 个的历史估算不包含
计划文档，不能当作当前 diff 数量或已经完成的变更。

第一批只进入 P0：诊断启动分支、固定合成输入、有界观测和原生滚动基线。
深层 owner 的计数钩子随测量缺口补入，不为了做统一 metrics 改造整个工作区。
随后按 A／T／N 中的阶段标签做小补丁；每个阶段重新核对文件清单。

保持现有行为的性能实现不自动要求修改 UI／协议规范。若最后必须改变跨视口选择、
无障碍、终端历史或交付语义，应先作产品／契约决策，再单独扩展清单。
