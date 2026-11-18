# Session history: bounded recent windows and older-page reads

日期：2026-11-16；实施状态更新于 2026-11-17。**部分实施**：通用分页端口、Pi saved
reader、service 异步分页、client 有界缓存、近期窗口订阅，以及主消息流上翻分页和虚拟列表已接入，见
[当前实现与验证](windowed-history.md)。daemon 权威 conversation 的可恢复淘汰、客户端
跨进程磁盘内容缓存／事件 resume log、其他 adapter 分页仍未实施。以下保留总体设计和
阶段开始时的事实，不把后续目标写成已完成。

来源：用户要求 daemon/client 都只在内存保留近期记录，向上无限滚动时从 session 的
agent 拉取旧记录，具有 loading 和有限时间／数量的缓存。不是在收到全量 snapshot 后
裁掉 UI rows。

[入口](README.md) · [后台同步方案](../11-15-client-connections/background-sync.md)
· [当前二进制 Chunk 实现](binary-chunks.md)

## 1. 目标与事实

业务 session、消息历史、UI rows、原生输入宿主分开管理：**历史完整保留在可信持久来源，
进程内只保留有界工作集**。淘汰是缓存回收，不是删除会话／记录、停止 agent 或关闭 PTY。

提案开始时，daemon/client 的 `SessionSnapshot.conversation` 均保留累计内容，再进入
presentation/rows。当前 desktop 已改为显式近期窗口，但 daemon 的权威库存仍未淘汰。
原有 `SessionUpdated` 已按 delivered baseline 省略未变化
字段，但变动的 conversation/transcript 字段仍整字段替换。desktop 的 Windowed 模式
现在在 bootstrap/resync、更新和 delivered baseline 之前投影近期窗口；Full 模式仍保留
原语义。字段级增量本身不是历史分页或内存预算。
共享 Arc 不能限制全文总大小。`History { since }` 是从已保留历史向后读，不是
`before + limit`，也不保证 byte-bounded。该并行增量实现不在本提案的验证范围内。

已确认的 provider 差异：

| Adapter | 当前读取 | 分页缺口 |
| --- | --- | --- |
| Pi | `ReadHistory` → `GetEntries { since }`；saved reader 先解析全文再选 ancestry | 无向前 `before/limit`；不能每拉一页就全量解析文件 |
| ACP | native `session/load` 激活会话并重放；adapter 临时 SQLite 保留已接收历史 | session discovery 的分页不是消息分页；冷读不得隐式启动／load；临时 store 不是独立持久权威 |
| Codex | native turns/items 有 cursor；当前 adapter 连续读取，最多 100 页 × 100 records 后报错 | 要暴露原生 continuation，取消“普通打开必须先全量 hydrate”的前提；现有上限既非任意历史完整保证，也非 byte bound |

`BackendStateV1` 当前只持久化注册／成员／agent binding 等，不是完整 conversation
archive。部分 diagnostics、timing、通知类工具观察没有可证明等价的 native 历史。
因此，不能先截断现有 conversation，再假设以后一定能从 agent 找回。

## 2. 先建立可恢复性，再淘汰

把 agent-native 持久记录视为首选来源，分页由 adapter 解释它自己的 ID／分支／存储。
不把 agent 私有文件格式搬进 service/UI，不用 session discovery 分页冒充记录分页。

每个可淘汰记录需要明确的恢复证据：

- `NativeReadable`：有精确来源和可复读记录／范围；
- `DurablyJournaled`：native 无法复现的必要观察已写入可验证的补充持久存储；
- `PinnedVolatile`：尚未落盘或仍参与 live replacement／业务结算，不可淘汰；
- 明确的产品省略策略只适用于已批准的非权威临时展示事实，不把丢失包装成完整历史。

补充存储若需要新增，应有独立版本／权限／磁盘配额和写入失败语义：落盘完成前不得回收
唯一副本。磁盘读失败返回错误／缺口，不成功返回静默截断历史。不能把内存预算问题转移成
无界磁盘副本；达到磁盘／volatile 保护容量时背压或拒绝新 admission，不能丢已接受操作。

## 3. 接口与一致性

以下是待冻结的语义名，不是已存在的 Rust API。

### 3.1 小快照 + 独立内容

- `SessionSummary`：状态、运行轮次、待处理事实、权限／队列摘要、latest content version、
  coverage，不包含累计全文。现有关键业务事实不能被摘要替代为不安全的授权。
- `ReadTail(session, source, limits)`：默认近期窗口；
- `ReadOlder(session, continuation, limits)`：读取一个连续的旧页；
- live 更新只发布有界 append／精确 replace／revision 或 gap/reset，不重发全量 history。
  大 replacement 同样走受限引用／范围读取，不能绕过单 entry 上限。

必须同时修改 bootstrap、SessionChanged、resync、显式 history 查询、adapter 和 client
retention；任一旧全量副本继续驻留，不能声称内存已被窗口化。新 capability／wire schema
需要独立版本决策，不能借 protocol-5 Chunk 格式更新偷偷改变业务 snapshot 含义。

### 3.2 Page envelope

请求、continuation、响应至少绑定：完整 SessionKey、service/epoch、打开 incarnation、
native source/branch identity、history snapshot generation、方向和精确边界。
客户端另保留 request/demand generation，以拒绝已切走／重开／被 supersede 的结果。
`EventCursor` 只作观察序列，不能直接当历史页游标。

响应带：有序稳定 native EntryId/parent、起止位置、source version、coverage、
`next_older` 或明确 `exhausted`；可显式返回 `reset/gap/unavailable/oversized`。
未知总数允许不返回总数；无旧页、未加载和读取失败不能都编码成空 Vec。

使用冻结的旧历史前沿，最新流式更新另有 version，不要求运行中的 session 永远停在同一个
revision。精确旧 entry replacement、切分支／compact／源替换需显式失效受影响页。
旧页不得改变 live append cursor、真实 leaf、accepted receipt 或 mutation 权限。
父 entry 未在窗口中不是不存在；保留 branch／祖先摘要，不用局部页面重算并破坏全局语义。

读已存历史不触发 OpenSession、prompt、resume 或权限领取。provider 只有 attached 才能
读取时，返回 needs-explicit-open/unavailable；不能为了预取后台冷会话自动激活它。

### 3.3 同步触发与 focus 无关

启动时可能没有选中正在运行的会话。**focus／选中状态不是处理 daemon 事件的条件**。
所有已订阅会话的状态、权限、队列、receipt 和内容版本观察都继续推进；焦点只影响
展示需求和调度优先级，不决定是否接收或采纳更新。

正文同步只由以下原因触发，不新增按时钟轮询正文：

- **daemon 事件**：有可应用的有界 append／精确 replace 时，验证来源与基线后更新本地
  已覆盖范围；只有版本／失效通知、缺少基线或更新落在未缓存范围时，记录 gap／stale。
  不为后台会话自动补齐全部历史。确有当前阅读需求时，可合并为一次有界尾页／范围请求。
- **用户操作**：进入／切换会话、回到最新、向上滚动或明确重试时，先展示可用缓存，
  再按缺失范围发起有界读取。已有新鲜覆盖则不重复拉取；用户仍可显式重试失败请求。
- **启动／重连的同步握手**：提交服务／来源标识及本地同步位置，接收当前元数据和
  可续接的增量。无法续接时显式 reset／gap，而不是回退到所有会话的全量正文下载。
  恢复传输和权限事实不等于恢复原连接的授权，也不重放未决 mutation。

客户端分别记录：最新观察到的内容版本、各缓存范围所覆盖的版本／边界、缺失范围、
以及正在请求的 generation。订阅 `EventCursor` 用来验证事件序列，不直接当内容页版本；
普通 metadata revision 变化也不能自动宣称正文过期或完整。

“没有新消息”和“缓存未覆盖／已淘汰／错过增量”是不同状态。未选中会话同样保留这些
区别；迟到页不能覆盖较新事件，也不能因为收到一条 metadata 更新就把缺口标为已补齐。
没有事件、没有用户操作且没有已触发请求待完成时，不应出现正文读取请求。

## 4. 真正的有界读取

每次读取同时受 `max_entries`、`max_payload_bytes`、并发和扫描／时间预算约束。
长度相加使用 checked arithmetic；先验证声明再分配。单条超大工具输出／图片返回明确
partial/oversize descriptor 和带来源校验的内容引用，展示／Copy 可按受限范围读取，
不把截断文本当原文，也不能为了拿 descriptor 先在 RAM 解码整条巨型记录。

Pi 需要 adapter-owned 的可更新 native 索引／seek 或等价的磁盘查询路径；初次建索引也要
流式、可取消并限资源。索引绑定 source identity，文件旋转／截断／分支变动失效重建。
ACP 从现有 backing 按键／顺序有界查询；startup replay 能否有界另作验收，不用 query
分页掩盖 replay 全量分配。Codex 直接保留 source cursor，不先耗尽后切 Vec。

上线顺序由“哪个 adapter 能证明保存完整、读路径有界”决定；未支持的 adapter 明确标能力
不足，不伪造成功分页，也不全局启用截断。当前没有 adapter 已通过该验收。

## 5. Client 无限滚动与状态

- 首次进入：`LoadingInitial`；有旧缓存则立即显示并标 `CachedRefreshing`。
- 接近顶部且有 continuation：单页 `LoadingOlder`，防止重复请求，旧内容仍可操作。
- 返回成功：原子合并去重，稳定 ID，保留逻辑 anchor + entry 内偏移；不得突然跳到顶部／底部。
- `OlderFailed`：列表顶部内联重试，保留内容；没有旧页时明确 `Exhausted`。
- source 变化：`ResetRequired`／重新定位，不把新 source 拼到旧窗口。
- 页面被缓存淘汰：留下范围／gap 元数据，滚回时重取；不能暗示历史被删除。

prepend、图片测量、工具折叠、字体／宽度变化都要修复同一逻辑锚点。用户在加载期间手动
滚动后的新意图优先，迟到结果不恢复旧 offset。follow-latest 与几何 anchor 分开；“回到
最新”切换到有界尾页，不累计保留一路读过的所有页面。小窗口可依次向前无限访问，不是
把无限历史最终全塞进 DOM／内存。

使用已验证的 virtual-list 能力只是起点；生产 anchor、selection、Copy、AX、IME 必须
另验收。上下文分组／reply/footer 和精确 Copy 不能因页边界错误改变。

## 6. 两端缓存预算与淘汰

以下为实验起点，不是已实现默认值，也不是低于 500 MB 的保证：

| 项目 | 建议初值 |
| --- | --- |
| 单次页面 | 最多 128 entries 且最多 256 KiB payload，先到者为准 |
| 活跃可见 session 的可淘汰内容 | 最多 4 MiB／8 pages，两项同时约束；页数只是附加上限 |
| 未选中 warm session 尾部 | 最多 256 KiB，不构建隐藏全文布局 |
| client 历史内容 + 可重建投影全局 | 64 MiB，原文／parsed／rows 分账并纳入总账 |
| daemon 可恢复历史缓存 | 64 MiB/backend，并有每 session 上限；实际进程有多 backend 时另加进程总上限 |
| inactive TTL | 最后真实使用后 120 s；不会因后台 revision 通知反复续命 |
| 分页并发 | 每 session 1、每 backend 2、全局 4；foreground 有保留额度 |

数据字节和 resident allocation 不等价：除 payload 长度外，要统计 Vec/String capacity、
解析模型／索引／row 缓存估值、共享 allocation 唯一归属、排队／在途／正在 parse 的峰值。
byte、count、TTL、全局 LRU 任一触顶都可淘汰，不能只依赖 TTL。响应缓存和 retained query
outcomes 也要纳入，否则 query 层会留住已淘汰页面。全局超预算时先停止预取，再淘汰
未 pin 的旧页／冷 session，必要时降到 revision-only。

当前 interim 显示窗口实现按每 window 64 MiB encoded 记账，不执行本表的“全局 64 MiB”
行；32 个有内容窗口的数量上限仍保留。全局回收和 500 MB 常驻验收仍开放，见
[当前实现与验证](windowed-history.md)。

独立保护并记账：可见 anchor 邻页、selection／AX／Copy 已读取的页、活跃 streaming
replacement、未落盘数据、原始 request/receipt/Unknown、permission/recovery、draft、
IME/native input。保护不意味着无限 pin；大范围选择／Copy 用流式导出或有界 admission，
不能任意 pin 全历史。custody 不通过 LRU 丢弃，也不能隐藏在“cache”预算里不计成本。

daemon 历史 reducer／runtime adapter、wire DTO、client backend/workspace snapshots、
projector 和 mounted rows 各持有的全文副本必须逐一消除。只改 wire tail 不改 daemon
reducer，或者只改 UI，都不是这一目标的完成。

## 7. 交付顺序和验收

1. 冻结 provider 恢复能力与记录分类；选一个真实 adapter 验证 bounded tail/older、源变化、
   巨型单条与落盘失败。引入分页模型和预算测试，不先 truncate 生产数据。
2. 实现 adapter/page store 与 service 查询，形成真实有界返回；旧完整 History 作为显式
   export 路径单独管控，不混入普通 bootstrap。清理 query outcome 隐藏持有。
3. 小 bootstrap + metadata/live delta／gap 协议，版本／capability 和 stale fences；去掉
   常规全量 publish。控制状态仍继续观察。
4. client page cache + 明确 loading/retry/exhausted + logical anchor + 有界 mounted window。
   稳定后接入 TTL/LRU；先证明每种数据可恢复，再启用真正淘汰。
5. adapter-by-adapter 推进，两个 NSH host 分别验收，记录不支持的能力，不一刀切降质。

自动化至少覆盖：百万历史但 tail/older 的返回和峰值有界；上翻再下翻重复访问；
TTL/byte/count 三触发；多 session 公平；迟到页／重开／epoch／分支变化；巨型 entry；
实时 append/replace 与旧页交错；启动未选中活跃会话时仍采纳推送；无推送／无操作时
正文请求数为零；metadata-only 不伪造正文覆盖；缓存缺口与无新消息不同；重连不能续接时
仅有界 reset、不全量回退；断网重试；写失败后不可淘汰；selection/Copy/AX 和 IME
custody；未加载范围不等同删除；持续运行后 cache/outcome/queue 没有额外全文根。

真实 native A/B 固定 session 数、历史长度、更新速率和窗口；分别测 daemon、UI 的
peak/settled footprint、page fault、队列 bytes/age、首次尾页／旧页加载和输入→paint p95。
验收目标仍是 UI 常驻低于 500 MB（476.84 MiB），不是只证明页缓存低于 64 MiB。
