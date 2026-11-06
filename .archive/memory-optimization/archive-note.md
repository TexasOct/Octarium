# 内存优化归档说明

用户要求“归档内存优化和统一日志任务”。据此将 `docs/plans/memory-optimization/`
整目录移入本目录，并从活动实施队列移除。

**归档性质：按用户要求归档，不是完整性能验收通过。** 原 [计划](plan.md) 的
P0–P3、W0／W2–W4 及其未完成待办保留，不因归档补勾；再次实施前需重新明确范围。

## 已有交付与证据

- [W1 基线](baseline-w1.md)、`baseline-w1.json` 和 [独立合成探针](probe/README.md)：
  保留固定 fixture、测量方法、原始失败、来源指纹与代表性限制。
- [transcript 热点](transcript-hotpaths.md)、[工具输出观察](tool-output-observation.md)、
  [pending 收敛](pending-convergence.md)及 [主目录集成](integration.md)：
  timer 同步／线性 retain、批量 remeasure、观察范围缩减及有限排帧收敛。
- [快照／载荷共享、图片约束与后续回收](shared-snapshots-and-images.md)：
  Arc 快照发布、Domain COW、图片像素／解码约束及后续缓存／生命周期优化，
  保留各切片行为测试与合成分配证据、失败／阻塞及验证边界。
  `sharing-candidate-results.json` 保留其原始合成结果，不外推成整产品节省比例。

原计划末尾“A 尚无生产改动”属于早期状态，已由后续用户授权和共享实施记录取代；
本次修正入口及末尾说明，原始验收清单不改。候选 B/C/D 的早期描述也不是对后续
所有局部回收工作的否定，具体交付以各后续切片记录为准，不据此视作完整候选验收。

## 保留开放

原生进程 live／footprint／峰值、CPU／时延、完整固定负载及组合长期收敛验收仍未完成。
合成 requested-allocation 数字、虚拟 UI 测试、编译或 LSP 通过不能替代原生性能证据。
各历史检查点的失败、ignored、未执行项和并行工作树限制均保留；本次没有重新确认其当前状态。

## 归档操作与验证范围

- 保留原有 15 个版本管理文件，另增本说明；Rust 探针源码、锁文件和 JSON 字节不变。
- 修正移动导致的相对文档链接，以及 `probe/Cargo.toml` 中指向 API／Domain 的本地路径；
  这不是依赖升级，不重写锁文件或历史构建／测量身份。
- 更新归档索引、活动计划及 current status；原 worktree／分支名和外部回执路径保留历史含义，
  不清理 worktree，不复制用户会话、堆内容或大体积诊断日志。
- 本轮只核查文件保留、链接、探针 manifest 解析及归档差异；不修改业务代码，
  不执行 Cargo 编译／产品测试／原生采样，不重启或替换用户程序。
- 历史原始回执位于文档注明的仓库外 `/tmp/octarium-*`，可能失效；本次不声称已复核它们。
  归档前基线与核查脚本放在 `/tmp/octarium-memory-logging-archive/`，不作为永久产品验收凭据。
- 归档核查通过：15 个原文件无缺失；Rust／锁文件／JSON 字节不变、待办勾选不变；
  两项任务及相关导航共 28 个 Markdown 文档无新增路径／锚点失效，scoped `git diff --check` 通过。
  `cargo metadata --manifest-path .archive/memory-optimization/probe/Cargo.toml --no-deps --format-version 1 --locked --offline`
  退出 0，确认探针仍解析到当前 API／Domain；这不是编译或行为测试。
- 既有缺失的 requirements 总览及 Backend research 链接保留，不恢复、不算本轮新增失效。
  原探针被忽略的 `target/` 缓存随目录移动，未纳入版本管理／证据清单。
- 保留已有工作区和暂存区改动，核查暂存补丁指纹不变；不 stage、commit、reset、stash 或 revert。
