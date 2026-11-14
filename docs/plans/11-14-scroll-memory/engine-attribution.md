# 5000 条首次挂载：引擎协调热点归因

**状态：一次受控失败的 CPU 归因；不是内存分配栈、复杂度证明或优化结果。**

该记录补充 [P0 进度](progress.md) 与 [实施门禁](implement.md)。没有修改
NSH registry 源码、升级依赖、改变产品渲染行为或放宽诊断的几何检查。

## 1. 实验与阶段时间

产物：[manifest](artifacts/2026-11-14-stages-5000-ramp/manifest.json)、
[运行 summary](artifacts/2026-11-14-stages-5000-ramp/run-1.summary.json)、
[协议记录](artifacts/2026-11-14-stages-5000-ramp/run-1.ndjson)、
[CPU sample](artifacts/2026-11-14-stages-5000-ramp/run-1.sample.txt)。

独立合成进程使用 5000 条固定 S1 文本，不连接用户 daemon、provider 或用户存储。
到外部 90 秒安全期限仍未开始滚动：

| 阶段 | 自 root 起点累计 | 与前阶段的间隔 |
| --- | ---: | ---: |
| `fixture_built` | 32,195 µs | 32,195 µs |
| `transcript_projected` | 89,146 µs | 56,951 µs |
| `row_scopes_constructed` | 103,507 µs | 14,361 µs |

`row_scopes_constructed` 只代表应用侧 Rust 行作用域构造完毕，不代表引擎
commit、native mount、文字实测、layout 或 paint 完成。这次较早版本的
startup sample 使用 Metrics 自身起点，不能把它的 `103 µs` 与上表混用。
后续版本已统一为 fixture 构造前的同一起点，并有专门测试。

外部总耗时 90.063023417 秒，退出码 `-15`，354/354 次当前内存观测可用；
观测到的最高 physical footprint 为 **1,011,582,800 字节（约 964.72 MiB）**。
没有测量周期、滚动命令或最终协议结果。状态为 **ABORTED / INCOMPLETE**，
不是 OOM、泄漏或峰值上界证明。实验未继续扩大规模或触碰正在运行的用户 UI。

## 2. 栈证据说明了什么

`run-1.sample.txt:90–182` 的 engine thread 有 1766 个采样，路径为：

```text
nsh_engine::Driver::start
  → State::commit → Core::commit → commit_round
  → render_components → drain_views → apply_patch
  → reconcile_region → forget_released
```

- `reconcile_region` 下该协调／清理分支覆盖 1689/1766 个 engine 样本，
  约 95.6%。
- 其中 `forget_released → HashMap::retain` 分支为 1537 个样本；
  `forget_released → Vec::retain` 分支为 145 个样本。
- 这些是短时间窗的嵌套 CPU 栈样本，不是对象数量、调用次数、分配字节或独立
  耗时项目；不能把包含关系相加，也不能据此证明 O(N²)。
- 该窗口内的主要工作不是 fixture 构造、投影或文字准备；AppKit 主线程在事件
  等待。证据优先指向首次引擎 commit 的 reconciliation/release bookkeeping。
  其他时段、工作负载或最终挂载的主要成本仍需另测。

## 3. 锁定源码对应的机制

本地已安装版本为 NSH 0.5.0。以下路径均位于
`/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/nsh-core-0.5.0/`：

- `src/core/views.rs:625–647`：
  `fn reconcile_region(&mut self, region: u32, elements: Vec<RegionElement>)`
  在 `match_children(...)` 后无条件调用
  `self.forget_released(host, &mut inst);`。
- `src/core/views.rs:760–773`：
  `fn forget_released(&self, host: NodeId, inst: &mut Instance)`
  对该 host 的 `handlers`、`event_handlers`、`responders` 和 `bound` 做 retain。
  存活判断为：

  ```rust
  *id == host
      || self.components.owners.contains_key(id)
      || self.components.slot_hosts.get(id) == Some(&host)
      || self.adopted_host(*id) == Some(host)
  ```

这里扫描的是 **host Instance 的集合**，不是全局所有对象。`owners` 是用于
判活的索引。单凭 5000 行或上述代码，不能推导 5000 次全局扫描或某个确定阶数；
还缺 region patch 次数、各 Instance 集合规模和实际释放次数。

## 4. 对优化顺序的影响

在重跑更大的首次挂载前，优先验证两个互相区分的方向：

1. **上游协调清理的工作量。** 在可维护的上游源码／独立工作树中统计每轮
   reconcile 次数、host 集合规模、实际 release 次数与耗时。如果清理在没有
   生命周期变化时反复扫描同一集合，可评估 release-generation 或精确移除。
   这只是待验证方案；slot/adoption 归属变化、卸载和 callback 失效也可能影响
   判活，不能仅以“本轮未释放 node”为由跳过清理。
2. **应用侧保留的行 owner 数量。** P3 可变高度窗口减少传给引擎的活跃 Rust
   行／section owners，与 P1 DTO 共享解决的内存层次不同。仍须先解决锚点、
   超长输出、跨视口选择、focus/accessibility 与完整源文本的正确性门禁。

任何上游候选都需要对新建、更新、移除、slot/adoption 和 handler/binding
回收做回归，再用相同固定 binary 的 1000/5000 场景 A/B。不得直接修改 Cargo
registry 缓存来形成不可复现的“修复”，也不通过升级猜测问题已消失。

## 5. Native culling 与内存结论的边界

锁定的 NSH 0.5.0 macOS host 已启用 native content culling。符合条件的离屏
子树可延迟文字实测并回收 native views，但 Rust owners、布局及测量缓存仍可
保留。源码中的 1 viewport overscan、3 viewport reclaim distance 和 200-node
子树资格上限，不是严格的 native-view 内存预算。

因此不能把 eager `each` 写成“全部历史 NSViews 都常驻”。当前可以确认的是
应用仍构造并保留全部顶层行作用域；原生对象数量、实际活跃字节、allocator
保留页和整个进程 footprint 必须分别计量。

1000 条的有界几何尾迹还确认：content-root layout 与 engine scroll extent
在同次布局中出现 28/56 点修正，native 反馈随后跟随。这排除了“所有尺寸变化
都只是旧 native 回调”这一解释，但尚未定位每个文字 leaf，也没有单独复现
较早第七测量轮的迟到修正原因。测量期冻结尺寸的失败条件保持不变。
