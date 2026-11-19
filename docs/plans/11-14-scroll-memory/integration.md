# 三路优化交付与集成 — 2026-11-15

本次交付来自 Composer、terminal、reading-scroll 三个隔离工作树；每路超时预算为
6 小时，按实际完成时间交接，而不是强行运行满时限。三路先独立评审，再合入同一
隔离候选树验证。没有启动或重启用户 UI、操作用户会话／PTY、读取聊天正文或构建
覆盖正在运行的 release binary／dSYM。

**已实现三组生产优化；没有完成 demand disposal、通用滚动几何／窗口／锚点核心、
第二个非消息消费者或 `octarium-ui-scroll` 提取。没有原生内存／CPU A/B 结果，
不能把下面的确定性工作计数换算成进程内存下降。**

历史进程采样仍见 [latest-evaluation.md](latest-evaluation.md)；那是优化前后的
受控对照之外的观测，不回写为本次收益。总计划和开放目标见
[progress.md](progress.md) 与 [generalization.md](generalization.md)。

## 1. Composer：窄字段谓词不再复制整个 SessionRow

`crates/ui/ui-sessions/src/composer/state.rs` 的 8 处 owned row 读取改为 tracked
borrowing。覆盖 settings、desired source、permission source、queue、stop、
attachment remove 与 sendable 等检查。只复制需要保留的 source key／scalar，
不为读取一个 bool 复制 settings、queue、attachments 和其他行载荷。

- 原 NSH 0.5.1 `get()` 本就是 `with(T::clone)`；改用 `with` 保留订阅、短路顺序和
  当前 memo 的失效粒度，没有新增 enabled cache 或 untracked 旁路。
- source／slot／binding／restoration、native adoption、IME、watermark、ACK 和
  Unknown custody 条件不改。需要 owned capture 的发送／编辑路径保留。
- 在真实 Composer、128 个 setting choices 的 fixture 中，9 个谓词各执行 32 次，
  两种独立字符串 allocation sentinel 的计数各由 **736 → 0**；32 次
  `remove_attachment` 成员检查各由 **256 → 0**。已校准 owned read 会产生计数，
  borrowed read 不产生。这不是全应用 allocation、耗时或 RSS 测量。

### 附带测试修复

旧 mounted `run()` 会让测试闭包中的 panic 被 Core 捕获后表现为 harness PASS。
现在保存逃逸到闭包边界的 panic，并在 Core 外原样重新抛出；新增精确 payload 回归。
这**不是**全局 reactive／effect／cleanup／task panic 收集器。

修复后旧 retention fixture 真实 RED：`assertion failed: !p.request.editable`。
原因是 fixture 没有 admission 两次真实 Adopted 产生的 Bound proof。现在分别验证
ACK pending、source key 和 editable 状态，admit 后才期待 revocation／settlement。
没有为通过测试放松生产 custody。修复与 terminal 两包复跑 **184／184**，仅有
源码对应的预期 catch-unwind panic。

## 2. Terminal：保守背景合并与 draw-local 有界资源

`crates/ui/ui-terminal/src/view/paint.rs` 按原绘制顺序生成矩形，仅合并同一行、resolved
RGB 相同、恰好相接的背景。生产只在无旋转、有限且 backing origin／cell metrics
为整数时启用；其他情况回退原矩形。wide／spacer 的重叠与 selection overlay 次序
保留。无 decoration 不再设置 decoration ink；隐藏 cursor 不再无条件取颜色。

`PaintResources` 在一次 draw 内用两个各 **64 slots** 的 direct-mapped cache
复用颜色与同 font 的属性字典。冲突先核对 exact RGB 再替换；draw 结束释放。
没有跨 frame／正文 key 的 glyph、raster、文本 cache，也没有修改 invalidation。

固定 24×80、无 selection／inverse／decoration、隐藏 cursor 的合成 frame：

| 工作 | 原始 | 改后 |
| --- | ---: | ---: |
| cell-background fill／setFill | 1,920 | 24 |
| 无效 decoration setFill | 1,920 | 0 |
| 背景颜色 factory 调用 | 1,920 | 1 |
| glyph 属性字典构造 | 1,920 | 1 |
| glyph／NSString 构造 | 1,920 | 1,920 |

独立旧语义 oracle 与 **216 组离屏背景 bitmap byte-exact 比较**通过；其中
72 组为 aligned 合并路径，144 组覆盖 fractional fallback。更宽松的重叠合并曾在
半像素 clip 边缘真实失败，已撤回，未通过放宽断言绕过。

仍 O(N) 全 frame 扫描，没有 dirty／visible cell culling。64 entries 不是 NSColor
总对象数、AppKit autorelease 或进程内存上限。离屏 bitmap 不验证实际跨屏 CTM、
glyph／cursor／IME 最终外观、GPUI outer clipping 或 live focus。两个宿主共用
retained AppKit Grid，但原生交互仍须分别验收。

## 3. Reading：不可变行与 owner-local 文本请求

`TranscriptRow(Arc<RowRecord>)` 提供只读共享 handle；单 row／child clone 为
O(1)，给 keyed `each` 的顶层 Vec 仍 O(N)。`project_reusing` 先执行完整原始投影，
再按 exact RowId、完整值相等，自底向上借回旧 record。父会话和 child 均接入。
保留 metadata、tool timing／state／output、locale、Markdown context 和 image
allocation／occurrence identity；没有启用不等价的 `ActivityGroups::refresh`。

- 固定 1000 行仅尾行变化，**999／1000 records** 与上次共享，结果与 fresh
  Presentation → groups → project 完全相等。
- 含 child 的 row／list clone 不再递归增加后代 text Arc owners，红测 **4 → 6**
  改为保持 **4**。
- 按 display source 与完整 Markdown context 分解 memo，metadata 改变不替换
  TextDocument；mounted request 数为初次 **1**、metadata **1**、context **2**、
  source **3**。ANSI reading route／render 共用 positive／negative cache。
- 精确 Source Copy 的 join／文档请求在点击且当前 key／raw source 校验通过后创建；
  不复制格式化显示文本，不截断大消息。完整 context、>1MB Unicode／CRLF fence、
  尾部 reference definition、同字节新 image allocation 等有回归覆盖。

**成本限制：**完整投影、旧 RowId index、新临时 Arc 与完整 payload comparison
仍存在，甚至可能增加 changed-update CPU／瞬时峰值；不能称 O(delta) pipeline。
已有 frame style 分支仍独立扫描 raw ANSI，不声称全路径只扫描一次。尚无 row-owner
window、字节 budget、hidden disposal 或 native view 数量上限。

`TranscriptRow` 从可变值 struct 收窄为不可变共享 handle；只读字段访问保留，
外部 struct literal／字段移出／生产赋值不再兼容。仓库调用方与 synthetic fixture
已适配，但不承诺未知外部下游的源码兼容。

## 4. 独立评审与整合验证

冻结输入快照：`6ffe53c2f1e4fc58b8e2942b017e6ecadc26a900`。
候选工作树：
`/Users/texas/Workspace/worktrees/minipi-ui/scroll-optimization-integration-20261115`。

Composer 与 reading safe subset 评审 PASS。Terminal 初审唯一必须整改项是两个新增
inline tests 不符合外部测试模块规则；已原样移至 `paint/reuse/tests.rs`，生产未变。
测试 wrapper／两次 ACK fixture 和 terminal 测试迁移另经独立复核 PASS。

全部构建使用已安装的同一 nightly，显式固定 RUSTC／RUSTDOC 和隔离 target，
不写主仓 target，也不安装／升级依赖：

- cargo `1.100.0-nightly (495c385d0 2026-09-16)`。
- rustc `1.100.0-nightly (bba531001 2026-09-20)`。
- target：`/Users/texas/Workspace/worktrees/minipi-ui/scroll-optimization-deliverables-20261114-231511/target-integration`。
- 并发构建 jobs：2。

| 候选树实际命令／检查 | 结果与限制 |
| --- | --- |
| 六个受影响包 `check --tests --locked --offline` | PASS |
| wrapper + 六包 nextest `--lib --no-capture --no-fail-fast` | harness 701／701；下面 10 个既有 client fixture 的异常仍需单列 |
| AppKit 默认与 GPUI `check --tests` | PASS |
| GPUI 合并后 launch／scroll-memory nextest | 37／37 PASS，238 skipped（明确 scoped） |
| composer／terminal all-targets／all-features strict no-deps Clippy | PASS |
| `cargo fmt --all -- --check` | PASS |
| `cargo check --workspace --all-targets --locked --offline` | PASS |
| wrapper + `cargo test --workspace --all-targets --locked --offline -- --test-threads=1` | 命令 exit 0；58 个 test binaries，共 2,903 passed、0 failed、11 ignored；不是原生验收或所有 shielded assertions 的证明 |
| `cargo clippy --workspace --all-targets --all-features --locked --offline -- -D warnings` | FAIL：基线未改的 `ui-message/src/presentation.rs:266/267` 和 `view/header.rs:52` 共 3 个 collapsible_if；未禁用 lint 或改无关代码 |

仍有 `nix 0.28.0` future-incompatibility 提示。GPUI 链接曾有 `__eh_frame` 大于 16MB
的 warning，但链接完成；不能写零警告。

### Client fixture 的 false-green 限制与基线对照

701 项 no-capture 日志中发现 10 个 client fixtures 的 panic 被 Core shield：
3 个 native_stale、4 个 retained-host、2 个 publication 和 1 个 layout source-guard
测试。错误包括 `a signal always holds a value`、pane index out of bounds，以及
已经从 `state` 重命名为 `guarded` 的精确源码字符串检查。

在完全未改的冻结 seed 上单独执行这 **10 个相同测试**，错误位置、内容与每项次数
均与候选相同。该对照未显示本次新回归，但也不能据此宣称这些 fixtures 的后续断言
全部执行、原生 custody 已获验收或所有框架内部 panic 已解决。本次只修 Composer
直接闭包传播，不扩大修改 client 生命周期／layout tests。精确 10 个测试名、每项
位置／消息／次数及候选与基线的比较保存在 `client-panic-baseline-comparison.json`，
不是只凭两次 runner 的 PASS 总数判断。

### 主工作区回写回执

回写前逐文件核对候选修改路径与冻结快照，并验证其余快照文件和 manifests／lock
均未漂移。补丁只回写 **37 个文件**；主工作区全部快照文件与已验证候选相同，
Git 暂存区未变，无 commit／push。回写后六个受影响包 `check --tests` 与 GPUI
`check --tests` 再次通过，`git diff --check` 通过。没有重建或重启当前用户 UI。

应用回执为 `reports/integration-main-apply.json`，补丁为
`reports/integration-final.patch`（SHA-256
`4c6acb2b3bed1711363baa32f01bf361135e1235a37bcea798889be427013295`）。
该 hash 对应源码与初版交付文档回写；本节是回写后的文档补记，不改变生产代码。
后检查日志为 `reports/main-post-apply-check.log` 和
`reports/main-post-apply-gpui-check.log`。

## 5. 可复核产物

持久日志与独立报告根目录：
`/Users/texas/Workspace/worktrees/minipi-ui/scroll-optimization-deliverables-20261114-231511/`。

- `reports/{composer,terminal,reading-scroll}.md`：各路完整交付、RED／GREEN、边界。
- `reports/{composer-review,terminal-review,reading-scroll-review,integration-fixes-review}.md`。
- `reports/integration-retention-real-red.log` 与 `integration-review-fixes-tests.log`。
- `reports/integration-all-lanes-tests.log`、`baseline-client-ten-tests.log`、
  `client-panic-baseline-comparison.json`。
- `reports/integration-final-workspace-{fmt,check,clippy,tests}.log` 与
  `integration-final-gpui-reading-tests.log`。
- `reports/main-drift-check.json`、`full-source-drift-check.json`：回写前主仓与快照逐文件
  核对；不把 main HEAD 相同误当 dirty source 相同。

Lane 报告的“无 staged”是作者结束时状态；harness 捕获后部分 managed worktree 已
staged。实际补丁另经 hash／diff 核对，不将这一区别伪装成产品变化。

## 6. 尚未完成的最终目标

1. 同配置、冻结源码／binary、三次 AppKit／GPUI 原生 A/B：尾部更新、inspection、
   首次投影 CPU／峰值、terminal 固定画面／输出／隐藏切换、native live owners。
2. atomic Pending／Ready／Unavailable + 完整 source／request／epoch／incarnation／
   demand／preparation generation fences，再做 demand-scoped derived resource 释放。
   业务 evidence、draft、ACK／Unknown 不因隐藏停止或退休。
3. 同一纯 key／height-prefix／window／overscan／anchor core 接入会话和真正的第二个
   **非消息**消费者，再提取 `octarium-ui-scroll`。parent＋child 不是非消息消费者。
4. 独立验证 selection／AX／IME／focus／anchor／follow、宽度／字体／content 代际拒绝、
   大消息 block/context 和 native 几何。现有 headless／bitmap 不能替代这些门禁。

当前阶段交付是三组已评审的生产优化，不是“通用滚动优化全部完成”。
