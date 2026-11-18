# Session message stream：状态、交接与阅读窗口

[入口与范围](README.md) · [接收与增量传输](conversation-streaming.md) · [实施及测试门禁](implement.md) · [证据](records.md)

**以下是目标设计，不是现有 API。** 本页仅讨论消息流的身份、canonical/live
所有权、增量展示与阅读连续性。每个会话仍只有一条消息阅读流和一个 composer；
历史范围、导航和资源预算仅服务于这条消息流，不扩展为通用窗口管理产品。
当前范围以[入口](README.md#当前范围2026-11-17)为准。

## 1. 当前实现的问题与应保留的能力

| 当前事实 | 后果 | 新设计 |
| --- | --- | --- |
| runtime 保留历史／custody，Transcripts 再拼上全部 canonical/live 后缀 | 虚拟化限制挂载，却不限制输入数据；读旧消息时 token 仍推动阅读投影 | 独立 canonical 索引、live store、选定窗口与增量 row 投影 |
| 请求只有 Tail／Older，缓存滚动可淘汰靠近尾端的页 | 走远再向下，不能保证恢复被淘汰的新消息 | Before／After／Around／Latest，双边可恢复 |
| Pi reader 以文件 stamp 冻结；append 也使旧游标失效 | 活跃会话不断写入，旧历史 reader 容易 ResetRequired | 初期显式重建＋按消息定位；后续引入有证明的稳定读取视图 |
| 每窗口 64 MiB／4,096 entries，最多 32 窗口，custody 与投影又持有内容 | 编码预算理论上约 2 GiB；不等于堆／图片／布局预算 | 单 owner 内容存储、全局 admission 与分项计量 |
| Follow、anchor、pins、JumpLatest 分散在 UI/runtime | 同一个“在底部”布尔值混合了位置与跟随意图 | 明确阅读模式和一次性 navigation transaction |
| stream、completion、canonical 来源不同时到达 | 关闭 stream 不代表已落盘，缓存不能替代交接证明 | producer 身份和 canonical ID 分开，交接阶段显式建模 |

必须保留：精确 ID／parent 接缝、冲突候选不破坏现有阅读、独立 source/stream
revision、原始 Copy、工具关联、稀疏 block slot、折叠及子项身份、显式缺口、
操作权限与显示缓存隔离。不能改成文本相等去重，也不能“加载失败就清空重来”。

## 2. 从 Telegram 借什么，不借什么

Telegram Desktop 的 `MessagesQuery` 用 around position 加 before/after limits；
`MessagesSliceBuilder` 将 slice 裁剪到窗口，缺哪个方向才请求哪个方向。
`skippedBefore`／`skippedAfter` 是 optional：未知不能当成 0。其 `MessagesList`
只在包含 anchor 的已知连续 slice 中查询，不能把相隔的区域当成已连接。
滚动接口另存 FullMsgId、top/height 与 atEnd，而不是只存 scrollTop。

采用这些分层：**位置查询、连续性证据、双向范围、几何锚点、尾端跟随分开。**
不采用：数值 ID 大小代表全序、固定页数等于视口、消息结束等于 canonical commit。
Pi 文件包含分支和非展示 entry；按文件 append 顺序读到不代表都属于当前分支。
Telegram 引用及其可证实范围见[证据](records.md#telegram)。

## 3. 数据平面与所有权

```text
Pi native file / runtime events
  → Pi adapter: raw source + producer facts + bounded positioned history reads
  → domain/service: canonical ancestry, live custody, authoritative revision
  → API/wire: scoped query/result + observation invalidation
  → client MessageWindow: desired range, navigation, request admission
  → ui-message: selected entities → stable rows / patch / contributor map
  → NSH reader: geometry, input intents, native accessibility
```

### 3.1 身份分层

下列是语义结构，具体 Rust 类型在第一阶段冻结：

- `ConversationScope`：service identity + logical session key + native source identity。
  暂缺 native file 不重置；已知替换／权威删除才进入新 scope。
- `BranchView`：当前分支／leaf 证明及 revision；不是 runtime opening。叶子继续
  append 不生成全新阅读 namespace；真正切换分支必须做显式 rebase。
- `MessageKey`：scope + native entry ID。时间戳、文本、数组位置、文件 offset
  都不是消息身份。没有 native ID 的记录只有独立 opaque source identity，
  未证明前不能参加 ancestry join。
- `LiveKey`：scope + runtime generation + producer/stream epoch + role/tool identity；
  允许 message_start 时 producer ID 未出现，稍后仅在同一 stream 内补全。
- `DisplayKey`：与 row 的生命周期一致；精确 handoff 可把 LiveKey 映射到
  MessageKey 而不换显示键。block slot／工具 child key 不随数组重排变化。
- `HistoryViewId`：reader 的读取视图身份，只约束游标。失效不销毁 MessageKey
  和阅读 namespace。

这不是当前已有的身份通路：Pi 的 `responseId` 目前保留在 raw message 中，
未赋给 `producer_message_id`。实施时须验证 provider ID 的作用域／唯一性后才提升，
并保留原值与 provenance；缺失或重用 ID 时不能跨 epoch 猜测。native entry ID
仍来自 canonical history，不得用 responseId 替代。

**三个 fence 分开**：scope fence 防串会话；request fence 防陈旧异步结果；
layout/navigation fence 防旧测量覆盖新位置。SEND/opening 变化不等于更换显示身份。

### 3.2 三个有界 owner

1. **CanonicalStore**：唯一的解码 entry body，按 MessageKey 存储，索引 parent、
   branch membership、source location 与内容 revision。相同 ID 内容冲突是 typed
   conflict，不静默覆盖。页缓存只持共享引用，不再复制解码 body。
2. **LiveStore**：执行侧持有未提交／正在交接的 payload；客户端只保留已观察到的
   当前 producer 状态与必要 reconciliation 引用。窗口离开尾端不取消观察，不能
   用 UI unmount 释放唯一一份未提交内容。无法证明可恢复时，只能 backpressure／
   报告受限，不能声明 durable 后淘汰。
3. **MessageWindow**：为当前 pane 持有一个阅读范围、少量缓冲邻域、live 状态提示与
   导航位置。不持有“全部旧消息 + 永远附加的最新尾巴”。inactive session 只留
   有界 bookmark、disclosure metadata 和可重取位置；后台权限／队列／完成回执照常。

先基于现有 crates 的 owner 实现，不新增万能 repository/event-bus 或平行执行层。
`ui-message` 不做 I/O，service 不管 pixel，Pi adapter 不决定用户滚动策略。

## 4. 查询协议：真正的 positioned history

目标请求：`Latest { budget }`、`Before { position, budget }`、
`After { position, budget }`、`Around { position, before, after, budget }`。
这里的 position 是 scope/branch 下的 opaque stable locator，调用方不能构造 offset。

响应必须包含：request identity、scope、view identity、选定 branch revision、
entries、两侧 continuation、两侧 boundary knowledge、连续性证据、计量数据。

- 两侧边界分别为 Unknown／More／Exhausted／Gap，不共用 has_earlier。
- `Exhausted` 只指所查询 branch/view 的该方向；尾端 Exhausted 随新 canonical
  append 转为 More。root 需要 parent=None 证明，不从空数组猜。
- 分页单位可包含隐藏 entry；展示数量不等于 entry 数。物理扫描预算和结果预算
  分开，返回 progress continuation 或 typed ScanLimit，不能把扫描耗尽报成终点。
- `Gap` 包含已知两端、原因与可用恢复动作。断链、冲突、压缩后 unavailable
  必须可见，不能拿距离／时间／文本推断邻接。
- cursor 绑定 view、direction 与 scope；超期返回 ResetRequired。恢复从稳定
  MessageKey/locator 重定位，不把旧 continuation 送给新 reader。
- 每个 window/direction/desired-range 最多一个等价 in-flight；全局请求有硬上限。
  只合并相同查询，不把 Before 和 After 当重复请求。释放原请求由原 receipt 确认，
  取消 UI 兴趣不提前释放实际后台执行的 admission。
- 新目标／scope 淘汰旧请求结果；相同 scope 内旧页可进入缓存，但不得覆盖新窗口
  或新 anchor。失败保留可读内容，显式重试；layout、page arrival 不递归拉页。

### 4.1 Pi adapter：不能假装已有 After/Around

现有 `SavedHistoryPages` 只支持 tail + older，append 会使 stamp 校验失败。
因此双向 UI 上线前，必须实现真实定位能力，而不是给现有返回向量改名。

建议分两步实现：

1. **可交付的保守定位**：后台按有界块建立 source-owned 的 entry locator/parent
   index，记录完整 JSONL 边界；每次任务的扫描、内存、时间都受限，可续作并取消。
   Around/After 仅在能验证 branch 的已知索引段返回；未完成索引显示 Loading/Gap，
   不能在 UI 线程同步扫整个文件。索引本身有全局预算，较大索引用 fixture-owned
   临时磁盘或可回收块；eviction 后允许重新定位而不永久保存所有 ID 的 RAM 表。
2. **append-tolerant view**：只有 native writer 的 generation/append-only 契约或
   独立不可变 snapshot 能证明 `[0, committed_end)` 未被重写，才允许读取旧 prefix。
   仅 dev/inode 相同、长度增长、header 相同、mtime 变化不够；文件可能原地改写。
   不具备证明时仍返回 ResetRequired，重开 view 并按 anchor 重定位；保留旧显示。
   snapshot 复制也须 worker 化、有磁盘/时间预算，前后校验，不把硬链接当 snapshot。

物理 append scan 和逻辑 branch walk 是两个步骤；必须以 parent ancestry 过滤，
不能把 abandoned branch 接入阅读链。删除／compact／原地替换使相应 locator 失效；
找到 anchor 后也需重新验证连续性。非 Pi 适配器不支持定位时公开能力不足，不能伪造。

## 5. 窗口与导航状态机

```text
FollowingLatest     当前窗口覆盖已知尾端，跟随新输出
Reading(anchor)    用户正在旧位置阅读，窗口只围绕 anchor
Navigating(target) 新目标请求中；旧窗口继续可读
Parked(bookmark)   不在前台；可回收 payload，保留恢复描述
```

Loading／Failed／Gap／Backpressure 是每侧的独立状态，不替换阅读模式。

| 输入 | 状态与行为 |
| --- | --- |
| 初次打开 | Latest；已保存 bookmark 则 Around(bookmark)，失败仍可显式跳最新 |
| 向上真实输入 | 退出 following；先 capture anchor，再 Before 需求 |
| 向下真实输入 | 缺 newer 邻域时 After；只在已证明尾端且有用户意图时恢复 following |
| 仅 resize／图片变高／token／page 到达 | 保持模式，不凭几何接近底部自动恢复 following |
| JumpLatest | 分配 nav generation；加载/复用尾端，提交后清旧 pins；失败保留旧窗口 |
| JumpToMessage | Around target；精确命中才提交，找不到显示 Unavailable，不跳到相似文本 |
| canonical append／stream delta | 更新 canonical/live；Reading 不重建远处窗口，只更新尾端生成／变化提示 |
| SEND | 只走现有异步操作；不乐观插入／清草稿。成功不默认抢走旧阅读位置 |
| 从旧位置主动“发送并查看最新” | 独立记录查看意图，仅原成功回执＋当前 scope/nav fence 才提交 JumpLatest |
| 会话切换／退出 | capture bookmark；停止 UI 投影而非停止执行观察；回来按 anchor 恢复 |
| reader reset／缓存过期 | 旧窗口有效，丢游标不丢阅读位置；重新 Around anchor |

消息阅读区可区分尾端有更新、正在生成与读取缺口，但不在本计划增加持久已读
状态或未读计数。读到最后一个已提交消息但新 stream 尚未完结，仍可
FollowingLatest；不能要求先 settlement 才允许跟随。

## 6. stream → ended → committed，而不是一个 pending bool

每个 live message：`Streaming → EndedAwaitingCanonical → Committed`；异常为
`Interrupted/Unknown`，可以后续精确恢复。tool execution 的 running/completed/failed
另行管理：tool end 不等于 tool-result message 已入 canonical。

真实 Pi 观察已证明：普通消息可能完全不发 `entry_appended`；message_end 回调时
SessionManager 还没有该 entry，随后 microtask 才出现。`agent_end`／`agent_settled`
均不是 canonical ID 的来源。完整数字与顺序见[证据](records.md#真实-pi-观察)。

当前 domain 的普通消息 catch-up 仍允许 raw message 相等即替换 live；部分
custom／summary 另有 normalized-content fallback。真实回放测试验证的是这条既有
行为，不证明下述精确交接已经完成。新实现必须先补 producer/source/handoff 证据，
再迁移去重规则；不能先删除 fallback、造成永久双份，也不能把正文相等包装成身份。

目标交接规则：

1. start 可先没有 producer ID；同一 runtime/stream 的首次 producer 事实补全 LiveKey。
2. delta 按原始 slot/version 更新，不能从 content 数组长度推断 block ID；跨 slot 的
   tool/text/thinking 保持生产者次序，工具并行完成不能改变首次出现位置。
3. message_end 进入 awaiting；结束 payload 持续可读，等待既有 canonical catch-up。
   catch-up 在 service 原有串行、合并、fenced 的历史同步里进行，不让每个窗口轮询，
   不对每个 delta 发 get_entries，也不因 UI 读历史启动 runtime。
4. canonical 的 native ID/parent 是最终事实；只用精确 producer、已验证 handoff 或
   source ID/range 完成交接。正文相同不构成证明；冲突和歧义不合并，保留原始来源
   并显示诊断／待核对状态，不能靠隐去一方冒充完成。
5. handoff 原子发布：canonical body + alias + contributor map 一起变化；匹配的 row、
   selection、disclosure、anchor 沿用 DisplayKey。一个 live payload 只能交接一次。
6. abort／disconnect／crash 不直接删 ended payload；标记状态，后续 canonical 可收敛。
   但内存不能无限增长：未持久化内容由执行侧 custody 管理，必要时需要 durable journal
   才能做硬预算淘汰。journal 未实现前不得承诺后台任意 stream 永远可恢复。

Reading 远离尾端时不渲染第二个 stream 区域，不附带整个 tail；只保留轻量活动提示。
当窗口覆盖 live 位置或 JumpLatest 成功，再用最新 live revision 构建对应少量 rows。

## 7. 投影与滚动事务

### 7.1 选范围再投影

现有 `project_message_window` 的 prefix+all-canonical 拼接必须拆掉。新投影只接收
`SelectedRange` 的共享 entities、相关 live entities、边界状态和 contributor map。
输出 row patch／共享行序列，而非每个 token 重新读旧 prefix。合并组只在边界邻域
重算；一个折叠工具组包含多个 entry，pins 必须覆盖可见 child 的真实 contributors。

正确性缓存键包含 content revision、source revision、locale/style/layout revision
和 group boundary；保留 unchanged Arc 不等于已经避免全量投影，需要计数器证明。
旧历史视口的 stream-only 更新应满足：selected row projection 次数=0、history reads=0、
anchor unchanged。FollowingLatest 时只更新受影响 live row／必要 group 邻域。

### 7.2 锚点

bookmark 分逻辑消息位置与 UI 几何，不以 RowId 单独承担跨重建恢复：

- message locator + display/block/section key + intra-item pixel + 邻近 fallback；
- scope、branch、nav generation、input generation；
- layout revision（width/font/locale/disclosure/image metrics）。

在 prepend/trim/handoff/reflow 前捕获第一条可见稳定子项；数据提交、layout 完成后，
在所有 fence 仍一致时校正到同一子项。裁剪另一侧不得移除 visible/pinned contributors。
用户在等待期间滚动，旧 correction 失效。`scrollTop=0`、空列表、不能溢出的列表都走
同一个协议，不靠“减去 prepend 高度”特例承担所有正确性。

anchor 被删除／分支切走时优先可证明的相邻存活消息，再显式给出位置不可恢复状态；
不能选文本相同的另一条。超过 pin/entry/单条 body 预算时不提交假 anchor，给出
Backpressure／large-item 独立有界加载动作。巨型单消息内部也要惰性 text/section
资源；top-level List 虚拟化不能当作单消息的内存上限。

## 8. 预算、调度和可观测性

初始建议配置（待 P0 基线修订，**不是已实现的内存保证**）：

| 项目 | 默认目标／硬界限 |
| --- | --- |
| decoded canonical reading payload | 全局 64 MiB 计量预算，active window 软上限 16 MiB；visible pins 优先 |
| encoded transport pages | 沿用 8 MiB 全局及 2 MiB/page 硬界限，避免同时改太多变量 |
| projected window | 初始最多 1,024 contributors，按可见屏数动态缩小；边界/oversize 显式处理 |
| active prefetch | 每侧 2 屏，滞回阈值 0.75 屏；只是启发式，不证明连续性或 exhaustion |
| history jobs | 全局最多 4 个原始未完成任务；foreground navigation > refill > warmup |
| bookmarks/disclosures | 独立有界 metadata LRU；不保留隐藏会话全部 row/body |

计量至少区分 encoded bytes、estimated decoded bytes、projected text、layout/image
资源、live custody、index 与 in-flight。64 MiB 是 admission 计量，不是 process RSS。
全局 owner 先回收不可见的可恢复内容，再缩小远端邻域；pins 与唯一未提交 payload
不可被普通 LRU 释放。无法满足硬界限则拒绝 admission，不悄悄破坏阅读。

结构化观测默认不记正文／auth：scope/request/view/nav 摘要、selected range、边界、
pin count、resident bytes、projection calls、late drops、handoff state、reset reason。
测试可显式启用 fixture trace；真实 provider 原始事件留私有临时目录，不入仓库。
测试、真实链路、原生表现和性能分别出证据，互不替代。
