# 运行中 UI 复核：P1 效果与后续路线 — 2026-11-14

**状态：只读现场观测与路线评估，不是优化前后 A/B，也不关闭 Gate A。**
本次没有重启 UI／daemon、操作会话、触发滚动、读取聊天正文或用户存储。
现场交互与后台更新没有被控制，不能把采样区间称为空闲，也不能从它计算收益率。

## 1. 进程与构建身份

- 目标为 PID `29355`，`target/release/octarium-ui`，启动于
  `2026-11-14 21:23:11.641 +0800`。另观测 release daemon PID `16236`；
  没有从连接信息证明它与目标 UI 的对应关系。debug daemon PID `74544`
  单独存在，不计入这里的 release daemon 统计。
- 两次 CPU sample 所见 UI 映像 UUID 均为
  `9A68892D-64B6-3BBC-811C-DA7FBB11F44E`，与磁盘二进制 UUID 相同。
  磁盘文件 mtime 为 `21:23:49 +0800`，晚于进程启动；不能仅用 mtime 判断
  运行的是旧版或新版。磁盘 SHA-256 为
  `7b58388ba92c0c37a0d6c15c04c5cf9db7a31387c05ba01b8883c8e4b1dbe24c`。
- 两个 P1 生产文件的修改时间都早于启动，但没有 source→build manifest，
  因此不能证明该运行映像精确包含当前未提交工作树。当前 Git HEAD 为
  `c715eb2eb7be81f0023c141cffec0cbc3b4bd7ea`，工作树有并行修改。
- 普通 `octarium-ui` 源码入口显式使用 AppKit；GPUI 为独立 binary 入口。
  现场栈出现 AppKit event loop／display link，与此一致。没有现场 GPUI 结果。

## 2. 现场内存

以下 vmmap 数值保留工具原单位，不把它们与 RSS、虚拟地址空间相加。

| 观测 | UI 21:29:41 | UI 21:37:28 | release daemon 21:29:42 | release daemon 21:37:29 |
| --- | ---: | ---: | ---: | ---: |
| physical footprint | 1.6G | 1.5G | 677.1M | 313.4M |
| lifetime footprint peak | 2.0G | 2.0G | 1.3G | 1.3G |
| malloc bytes allocated | 1.7G | 1.7G | 88.8M | 90.5M |
| malloc allocation count | 5,130,608 | 5,402,129 | 318,421 | 338,758 |
| reported dirty+swap fragmentation | 0K / 0% | 0K / 0% | 200.0M / 70% | 156.2M / 64% |

UI 后一次图形相关 resident：CoreAnimation `89.9M`、IOAccelerator (graphics)
`1456K`（另有普通 IOAccelerator `112K`）、
IOSurface `0K`、owned unmapped graphics `2976K`。普通 malloc 占据更大体量，
不能将当前主要问题简单归为显存。图像解码／PNG／URI 等也可使用普通 malloc，
所以这些数值不能排除图片路径。

UI 后一次空闲 malloc regions 的 virtual／resident／dirty 分别为：
Large `28.1M / 27.8M / 27.8M`，Small `58.1M / 53.1M / 8528K`。
相比之下，daemon 为 Large `338.0M / 185.5M / 185.5M`，Small
`260.0M / 223.0M / 16.5M`。daemon 的 allocator 留页／碎片值得独立分析，
不是 UI 行树优化能直接解决的问题。fragmentation 列是工具口径，不是完整碎片证明。

### 一分钟连续观测

`21:35:51–21:36:51 +0800` 每两秒读取当前 proc_pid_rusage，共 31 个内存样本、
30 个 CPU 差分区间；没有驱动产品交互。

| 指标 | UI | release daemon |
| --- | ---: | ---: |
| footprint first → last（字节） | 1,728,449,488 → 1,627,392,880 | 263,226,664 → 363,660,728 |
| footprint min–max（字节） | 1,597,377,368–1,730,546,640 | 239,076,624–363,660,728 |
| resident first → last（字节） | 2,208,399,360 → 2,133,737,472 | 798,801,920 → 899,137,536 |
| 差分 CPU 平均／中位数 | 46.31% / 43.75% | 4.19% / 1.95% |
| 差分 CPU min–max | 40.72%–66.22% | 1.82%–18.95% |

CPU 百分比以一个逻辑核为 100%。Apple Silicon 的 `ri_user_time`／
`ri_system_time` 是 Mach ticks，本机 `mach_timebase_info` 为 `125/3`；
表中已转换到纳秒。最初临时脚本把它们误标为纳秒并少算 CPU，原始 NDJSON 中
`cpu_total_nanoseconds`／`interval_cpu_percent` 两个字段由 corrected summary
取代；内存字节字段不受影响。转换依据包括
[osquery PR #7473](https://github.com/osquery/osquery/pull/7473)。

这一分钟 UI footprint 净减少 `101,056,608` 字节（约 96.38 MiB），未出现
持续单调上涨；这既不是 P1 收益，也不能证明无泄漏。更早至后一次 vmmap 的
allocation count 增加 271,521，而 footprint 减少，说明两个指标不能互相替代。

## 3. CPU 采样能说明什么

- `21:29:36` sample：每线程 637 个样本。主线程 552/637 为 Mach wait；
  display-link 分支 50/637 与 31/637。`nsh-engine` 476/637 为 semaphore wait，
  157/637 为应用执行分支，另有 yield/free 等少量分支。
- `21:40:05` sample：每线程 384 个样本。主线程 307/384 为 event-loop wait，
  69/384 经 display-link callback；`nsh-engine` 263/384 为 semaphore wait，
  121/384 为执行路径（包含一项单独展开的 memcmp）。
- 这些是线程栈采样占比，不是进程 CPU 百分比，更不能直接读成渲染耗时。
  release 应用帧大量为 `???`，`atos` 及磁盘二进制均无法恢复函数名，没有匹配
  dSYM。因此本轮不能把热点确诊为 `rows::project`、布局、文本准备或宿主更新，
  也不能把历史 NSH 0.5.0 的首次挂载归因直接迁移到当前版本。

## 4. 已落地 P1 的效果判断

**机制收益已由确定性测试证明；当前进程内存收益未被证明。**

1. 子代理初次读取后再接收 32 次相同快照，`rows::project` 由旧实现 33 次降至
   1 次；canonical/live String 临时复制也被移除。但它只命中无变化 inspection，
   内容／状态变化仍有完整重建，不改变已挂载历史树规模。
2. 每个 retained host 现在借用 app model、先筛选再复制匹配 SessionRow，
   不再先复制全 app model，也不保留 Files/Git／无关会话等负载。每个 host
   仍扫描 sessions、复制匹配行；host reconcile／collection 仍有 full-model
   `get_untracked()`。这不是整个发布链已变成 O(delta)。
3. 两者在 AppKit／GPUI 共享路径；但本次仅观测 AppKit、未读取 inspector
   活跃数量或每类 owner 字节。S1 固定滚动 fixture 不包含这两种关键工作负载，
   不能用 S1 的旧 footprint 充当它们的验收。
4. 现场没有稳定源码、同内容／同宿主／同视口的旧新 executable 对照；早先的
   1.2–1.3G 与本次 1.5–1.6G 也不能用于声称优化退化。

## 5. Roadmap 是否仍有效

**有效，但当前两个小补丁不是主内存问题的终点；应按 owner 缩减与工作量减少分别验收。**

| 后续工作 | 当前仍存在的机制 | 预期改善及边界 |
| --- | --- | --- |
| P1 共享不可变行，贯通 UI boundary | conversation 仍克隆 Vec／递归 DTO，changed projection 仍完整重建 | 降低每次更新的复制、临时峰值；不能单独限制全部历史 owners |
| P1 immutable text reuse／lazy Copy | eager section 构造及 Copy 文本拼接仍在 | 降低同源文本准备与重复 String；需测缓存命中／唯一源字节，不能破坏 Markdown 上下文 |
| P2 阅读需求与生命周期 | inactive projectors、隐藏 inspector／details 的派生阅读资源仍保留 | 降低多会话／停放树的常驻量；不能清除 composer、IME、undo、Unknown／ACK custody |
| P3 通用可变高度窗口 | 顶层 rows、section 与 children 仍 eager each；collapse 隐藏不等于销毁 | 让 Rust/reactive owners 跟 viewport／overscan／pins，而非整段历史；需要大单项分块、锚点、跨窗口选择和两宿主原生验收 |
| P4 图片共享与编码字节预算 | 普通堆中可能包含 raster／PNG／URI／重复准备 | 归因后单独验证，不用 graphics resident 小作为排除依据 |
| 条件分支：daemon allocator／队列 | release daemon live bytes 与 resident／dirty 间差距显著 | 单独测源 buffers、峰值、drain 与 allocator 留页，不混入 UI 虚拟化收益 |

### 建议调整近期顺序

1. **补最小可归因闭环，而非继续盲采 RSS。** 下一次受控构建保存 matched dSYM、
   UUID、source/build manifest；增加只含计数／字节的有界可选统计：活跃／停放
   reader 与 row/section owners、共享源字节、投影／文本准备次数、publication
   耗时、image 已准入／in-flight bytes。当前普通产品没有已确认的聚合读取端点。
   不需要为此日志化正文或在用户进程强开 malloc stack logging。
2. **继续 P1 共享行与文本复用，并逐项 A/B。** 对 S2 尾部更新、S3 多 host、
   相同 inspection 重放分别建立 workload；无变化、只有末行变化和 metadata-only
   变化分开。`ActivityGroups::refresh` 仍须先补元数据／拓扑守恒与回退条件，不能
   为了减少重建直接启用不等价快路径。
3. **P2 与 P3 的设计准备并行，但保留最小依赖。** 先固定稳定身份、来源代际、
   pins、选择与 custody 边界，再实现首个窗口消费者。不要要求完成所有跨会话
   cache eviction 才开始 P3，也不要为赶进度用卸载 composer 代替释放 reading。
4. **保留通用化与双宿主终点。** 核心只处理 key／height／window／anchor，
   先由消息消费者证明，再以非消息列表证明复用，最终提取 `octarium-ui-scroll`。
   AppKit 与 GPUI 分别跑当前版本基线；native-content culling 不等于 Rust owner
   窗口化，单加可见性判断或隐藏样式不能完成目标。

近期验收重点不是承诺下降百分比，而是：相同 replay 不再投影；末行变化不复制
全部未变 DTO；停放阅读 owner 在明确条件下归零；活动 owner 随 viewport/pins
而非 history 增长；在这四类计数解释成立后，比较三次同配置 footprint 与延迟。

## 后续实施：release 符号配置

现场采样后按追踪需求调整根 `Cargo.toml`：release 使用 `debug=1`、
`strip="none"` 和 `split-debuginfo="packed"`，保留原有 size 优化、thin LTO
和 16 codegen units；macOS 构建生成匹配 dSYM。dist 显式维持无调试信息及
`strip="symbols"`。这只改变后续构建，不使当前进程获得符号，不回写上面的
采样为已符号化。实际新 UI 二进制／dSYM 的生成与 UUID 核验仍需后续构建。

配置验证：用复制这两个 profile 的无依赖临时 Rust 小程序实际编译，release
生成 UUID 一致的 executable／dSYM，`nm` 可见函数符号，dSYM 含 `main.rs`
行表；dist 的 rustc 参数保持 `strip=symbols`、未生成 dSYM。它证明本机工具链
接受配置，不替代完整 UI 构建。client scoped check、workspace fmt／check 通过；
完整 clippy 被其他文件 `crates/ui/ui-theme/src/design/tests.rs` 两处
`assertions_on_constants` 阻塞；workspace 测试在 Codex app_server 两项
settings 测试遇到 `Codex handshake deadline exceeded`（26 passed、2 failed、
5 ignored）。未修改这些独立测试，也不宣称工作区全绿。

后续进程查询时 UI 已换为 PID `38926`、启动时间 `21:43:42 +0800`；本次
没有执行重启，不将新进程占用与 PID `29355` 的连续序列合并，也没有将符号
配置更改视为已作用于该进程。

## 6. 采样产物与限制

本机受限临时目录：`/tmp/octarium-live-ui-analysis.qpyvSu/`。

- `ui.sample.txt`、`ui-late.sample.txt`：两个短线程采样；无聊天正文读取。
- `ui.vmmap.txt`／`ui-after.vmmap.txt`、`daemon.vmmap.txt`／
  `daemon-after.vmmap.txt`：内存分类与 allocator summary，不是对象分配栈。
- `memory-timeseries.ndjson`：31 个数值样本；CPU 字段单位问题如上。
- `corrected-timeseries-summary.json`：采用本机 Mach timebase 的正确 CPU 汇总。

临时目录可能被系统清理，因此关键统计已保留在本页。不复制原始进程报告到仓库，
不上传用户数据，不将现场占用当作优化前后 benchmark。下一次重启、带符号构建
或受控交互需另行安排；本次没有执行这些行为。
