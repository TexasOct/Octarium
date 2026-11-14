# 通用滚动优化：目标、模块与交付门禁

**状态：最终交付约束与设计，尚未实现通用虚拟化模块。**
本计划不再以“只优化会话页／AppKit”作为终点。最终需要可供不同列表复用的
滚动几何与资源窗口算法，并由 AppKit、GPUI 分别验证。当前已实现的是共享的
S1 测量路径与双宿主接入，以及 P1 的无变化子代理行复用／宿主窄模型、
immutable row handle／完整值结构共享、owner-local 文本请求复用与延迟 Copy。
这些共享路径通过两宿主 feature 编译和 headless fixture 回归，不是通用虚拟化、
第二个非消息消费者或双宿主原生交互验收已经完成。

## 1. 分成三个模块

```text
业务适配器：消息／子代理／文件列表
  稳定 item key、内容代际、展开后的顺序、估计高度、业务 pins／follow 意图
                     ↓
通用几何模块：布局代际、累计高度、可见窗口、锚点补偿
  不依赖 SessionKey、TranscriptRow、消息文本、权限、草稿或具体宿主
                     ↓
NSH 挂载适配器：测量、spacer／分段挂载、滚动命令与观测、资源释放
                     ↓
AppKit / GPUI：同一套 NSH 阅读器，不同平台实现与验收记录
```

缓存分两类，不做一个全局“万能滚动缓存”：通用模块只保留有界的几何元数据；
文本准备、Markdown 定义上下文、图片 raster 和业务投影缓存仍由各自 owner
负责。宿主／渲染环境发生变化时不能复用另一端的测量结果。

### 通用几何模块的 interface

以下是职责约束，不是已经存在的 Rust 导出承诺。实现时把操作收敛到少量批量入口，
不要把内部高度树、缓存和滚动状态分别暴露给调用方。

- **输入顺序与身份**：调用方提供不透明、稳定、唯一的 item key、内容代际及估计
  高度。不能把数组下标当持久身份，也不能强迫调用方构造消息 DTO。
- **输入布局代际与测量**：宽度、字体／字号／缩放、样式或宿主改变时生成新的布局
  代际；测量带 item key、内容代际与布局代际。旧回调必须被拒绝，不能污染新列表。
- **输入 viewport 与策略意图**：当前 offset、实际 viewport、overscan、显式 pins，
  以及保留当前位置或到指定 item／末尾的意图。业务层决定何时允许 follow；
  通用模块只执行几何计算，不读取会话活跃性或代替权限判断。
- **输出一个窗口计划**：可见及 overscan item 范围、必要的非连续 pinned 范围、
  间隔 extents、总估计高度及带代际的补偿目标。远处的一个 pin 不能迫使中间整段
  历史都挂载；如果首版适配器不支持分段窗口，应明确报告限制而非宣称 owner 有界。
- **锚点**：以 item key 加 item 内局部 offset 表示；插入、删除、重排或高度修正后
  保持该可见点。锚点被删除时采用确定性的邻居回退。超大单项由业务适配器分解为
  section／block key，通用模块不自行切割或重新解析 Markdown。
- **命令反馈**：测量与补偿都是带代际的输入／输出，不在算法内部调用平台 API。
  重复观测应幂等，迟到回调不能覆盖较新的用户滚动意图；抑制补偿反馈震荡。

内部采用可更新的累计高度索引，目标是高度更新与 offset 查询为 O(log N)，窗口
查询为 O(log N + K)，元数据为 O(N)；批量拓扑重建可以 O(N)。具体数据结构须经
规模测试选定，不因使用 Fenwick／segment tree 就宣称整个 UI 为 O(delta)。
高度必须有限、非负，明确处理零高度、空列表、重复 key、越界 offset、浮点精度、
巨量总高度和测量失效；错误输入不能成为 NaN 布局或越界访问。

### 必须留在适配器的行为

- 会话来源／service／incarnation／namespace fence、业务 ACK／Unknown custody。
- 草稿、composer、IME、undo、焦点、选择、无障碍和 modal 返回目标的保留策略。
  通用模块接收 pins，不决定这些资源何时可以销毁。
- 源快照与文本定义上下文、图片 admission／listener leases、语言和 Copy 身份。
- 展开树的扁平化与业务分组。子代理已处于 inspector 的滚动容器内，不能为了复用
  算法擅自嵌套另一个 scroll view。
- 具体 `ElementRef` 操作、平台反馈到达顺序和测量完成条件。当前匹配观测不等于
  命令 applied ACK，不能因提取模块而提高证据等级。

## 2. 落点与实施顺序

1. **当前 P0**：AppKit／GPUI 共用 fixture、driver、真实 transcript、metrics 和
   runner。只有宿主启动／退出是薄适配。配置记录实际宿主，产物分目录保存。
2. **P1／P2**：先修复共享数据与 owner 生命周期，仍留在原业务 owner；不要把
   `Transcripts` 或会话操作控制器改名成“通用滚动模块”。
3. **P3 首个消费者**：会话阅读器先证明可变高度、流式尾部、逻辑锚点与释放行为；
   把几何计算保持为纯模块，避免把业务类型写进 interface。
4. **第二消费者证明复用**：用文件树的固定高度列表或独立的非消息可变高度列表
   验证同一 interface。再验证子代理现有滚动 owner 能否接入，不以新建嵌套滚动
   来假装复用。editor 和 terminal 已有自己的窗口化与输入 custody，不强制迁移。
5. **最终提取**：两个消费者实际复用后，落入独立的 `octarium-ui-scroll` crate
   （拟定路径 `crates/ui-scroll/`），以纯 Rust 几何为核心，NSH 接入保持单独模块或
   feature。其依赖不能反向引用 `ui-message`、`ui-sessions`、client 或 daemon。
   保持 client headless feature 边界；注册 crate、README、code-index 和 scoped tests。
   不提前新增空 crate、插件注册系统或没有真实差异的多套 trait。

最终交付必须包括提取和第二消费者，不能停留在 conversation 私有实现。
“通用”暂指仓库内可复用及后续独立发布的干净依赖边界，不包含本轮发布公共包、
支持任意框架／操作系统或改造全部滚动面。

### P1 后最小 demand seam（设计，未实现）

2026-11-15 的共享增量不直接按 pane hidden 清空 transcript 或停止业务更新。
当前 `runtime/projection.rs::events` 给全部会话投影，`SessionRow` 与 composer 的
`current()` 没有独立 reading-ready publication；直接停投影会把旧阅读内容当成
当前可 Copy／选择／恢复锚点的内容。后续先建立 fenced publication，再讨论释放：

- **独立输入**：UI 汇总实际阅读 demand 为单调代际的集合（可见、选择／AX／modal
  等显式 reading pins），重复 host 合并；不把 composer／ACK／Unknown custody
  变成 reading demand 或因 hidden 退休业务 owner。通过 app-owned mailbox 的
  完整集合替换避免丢增删事件；旧 request／service 的 demand 无效。
- **来源与版本**：每项带 app request、完整 SessionKey、ServiceId epoch、opening
  incarnation、reading namespace／owner generation。另有 preparation generation，
  必须在 Presentation 的全部 typed 输入变化（history metadata、tool timing／输出／
  outcome、source/live、locale）时前进；stream revision 或文本相等不够。
- **原子 ready**：新增 app-owned `runtime/reading.rs`（当前不存在）和 model reading
  map；每个 envelope 原子携带 source fence、demand generation、preparation generation、
  `Pending | Ready(Arc<...>) | Unavailable`、rows 及目标 source cursor。Model 仍一次
  publication 更新，不能先发 ready flag 后换 rows。worker 只为 demand 准备派生行；
  authoritative observation／business evidence／draft controller 继续处理全部输入。
- **显示前盾牌**：`ui/conversation.rs` 对本 host 的完整 fence 与目标 generation 匹配
  才挂阅读树；show-before-ready 显示本源 preparing／unavailable，绝不短暂显示上一源。
  current composer 仍只提供 operation custody，不承担新 reading ready authority。
  若不能在 app 内做到上述分离，必须先请求 ui-sessions owner 的最小接口授权。
- **恢复规则**：旧 Copy callback 同时校验 ready fence、generation 和精确 RowId／
  SectionKey／raw；Pending 时禁用。reading selection／AX／打开图片是明确 pins，
  首版可保留其阅读 owner，不近似丢弃跨 viewport selection。逻辑 anchor 以 source
  fence + key + intra-item offset 保存；ready 且当前 width/font/content 代际测量有效后
  才恢复，迟到 ready／测量不能覆盖更新的用户 scroll intent。follow intent 独立保存；
  隐藏／ready 不自动把用户 pause 改为 follow，也不把 offset 观测升级为 applied ACK。
- **范围与回归**：需要 `runtime.rs` 注册、`runtime/{reading,lifecycle,projection,workspace}.rs`、
  `model.rs`、`ui/{app,conversation}.rs` 和对应 owner tests。新增文件/API 与 model.rs
  需下阶段明确授权；本轮未写这些生产文件。先测 request／epoch／incarnation 替换、
  迟到回复、无变化 cursor 后重新 demand、locale／same-revision typed metadata、空的
  Ready vs Pending、隐藏期间 live evidence、Copy stale、selection pin、anchor／follow
  和两个 host headless seam。原生焦点／选择／AX／尺寸恢复仍需分别 Gate A。

通过上述门禁后，才让未 demand 的派生 reading/projector 可丢弃。几何窗口另起
可对线性参考的纯模块，先以真实 conversation 与 file tree 接入验证，再提取
`octarium-ui-scroll`；不因本阶段已有父子消息消费者就跳过非消息消费者门禁。

## 3. 验收必须覆盖两条轴

| 轴 | 至少覆盖 | 必须证明 |
| --- | --- | --- |
| 消费者 | 消息可变高度 + 第二个非消息列表 | 不依赖消息 DTO；同一算法，无复制实现；业务 pins／follow 不泄漏到核心 |
| 宿主 | AppKit + GPUI | 同一 fixture／core；各自验证反馈、锚点、测量失效、释放和响应性 |
| 更新 | append／prepend／splice／reorder、流式内容、展开、图片晚到 | 稳定 key、正确代际、过期测量拒绝、锚点不跳动 |
| 尺寸 | 固定／可变／零高度、宽度／字体变化、超大单项 | 查询正确、无 NaN、块级窗口不破坏全文上下文 |
| 生命周期 | 反复滚动、隐藏／恢复、销毁、远处 pins | 行／订阅／任务释放；source、几何索引、active／pinned 字节分开统计 |

纯模块用确定性测试及随机序列对照简单线性参考实现，验证累计高度、窗口与锚点；
这些测试不替代双宿主实际窗口、选择／IME／无障碍或性能验收。
完整 Gate A 和三次重复 A/B 要按宿主分别完成；允许两端字体度量／实际 viewport
不同，但必须记录，不能把同名字体或相同外窗尺寸当成相同文本布局。

当前 GPUI S1 的实际 viewport 高度为 752 points，AppKit 短测为 780；配置中的
1180×780 是请求的外窗尺寸。已有短测不构成两端公平 A/B。历史 CPU 归因属于
当时锁定的 NSH 0.5.0／AppKit；当前 0.5.1 和 GPUI 需要重新验证，不能直接继承结论。
