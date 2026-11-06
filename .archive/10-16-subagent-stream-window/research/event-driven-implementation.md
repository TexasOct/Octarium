# Subagent 事件驱动监控：实现与验证

实现已合回 `/Users/texas/Workspace/octarium-ui` 主工作区，未暂存、提交或执行分支合并。隔离候选的 26 个增量文件通过逐文件校验和文档三方合并进入主工作区；原有组件迁移、标题栏按钮改动及文档目录迁移保留。完整功能涉及的 37 个非文档文件与最终候选哈希一致。

## 实现结果

- 后台使用 notify 7.0.0 原生文件通知，替代每秒完整历史重读。先注册再读取，读取期间保留 dirty 状态，处理追加、半写和原子替换。失败时保留上次成功批次并显示错误，不静默退回轮询。
- producer 捕获前台及 detached 后台子会话的文本、工具和终态事件。后台使用明确注册、带运行身份与序列的有界快照，以及原生目录通知。事件启动的短时合并不是定时查询。
- 桥接层取消每秒 observe/status/discovery sampler，沿现有 Pi widget、Rust decoder、backend resource、UI resource 通道发布更新。
- UI 取消两秒详情轮询，按快照版本、连接状态和显式操作触发精确目标读取；请求期间的变化合并后补读，不因自身详情或历史通知形成循环。
- 完整 legacy inventory 仍为树的主要来源，保留工作流、宿主、历史和嵌套节点；捕获事件通过 producer 提供的精确身份链接接入，不能用显示名称猜测关联。
- 临时流内容与已提交历史按真实记录 ID 对账，避免重复。刷新及读取失败保留完整成功历史和 Copy 原文；关闭视图撤销对应 reader/watch，拒绝迟到结果，不取消子代理执行。
- 断连后的显式 Refresh 使用原有运行 lease 和注册桥接命令重新发现能力。子窗口保留相关请求的 receipt，显示忙碌、阻止重复点击，并显示拒绝或超时。快照先到与回执先到均有覆盖；没有空闲重试循环。

生产契约见[子代理观察契约](../../../docs/spec/sessions/subagent-observation-contract.md)，该文件沿用了并行文档迁移后的路径。

## 主工作区合回后的新鲜验证

所有命令在主工作区执行。Cargo 检查使用 `--locked --offline`（并发度由主机决定），测试使用 `--test-threads=1`，每条 shell 调用有明确的 60 秒上限；未重复整个 workspace 或先前未变更的完整后台套件。

| 检查 | 实际结果 |
| --- | --- |
| backend、pi、ui-sessions、ui-subagents、ui-app 的 all-targets `cargo check` | PASS |
| 同五个 crate 的 all-targets/all-features Clippy，`-D warnings` | PASS |
| 受影响七个 crate 的 `cargo fmt -- --check`；`git diff --check` | PASS |
| ui-subagents all-targets | 54 单元/窗口测试 + 2 集成测试通过 |
| backend `backend::tests::inspection` | 25 通过 |
| ui-sessions `controller::typed_client::tests` | 10 通过 |
| producer 监控补丁、桥接层和旧 full-tree 补丁的 Node 测试 | 50 通过 |
| 16 个变更生产 Rust 文件的主动 LSP 探测 | 16 clean，0 error，无不可用或不确定结果 |

上述新鲜主工作区测试共 141 项通过。独立复核确认原先发现的历史保留、无 READY 恢复通道及刷新操作生命周期问题已修复。受控 producer→嵌入桥接层→生产 Rust decoder/domain 的恢复 fixture 也已验证：观察查询失败后，不发送 READY，通过注册命令恢复，空闲不发重复查询，退出后监听清理。

合回前的 macOS 原生文件监听 fixture 和受控 detached runner/source/bundle 测试有独立记录；它们不是真实模型或桌面系统输入验收。早先后台 786 项通过的结果属于 P1 输入，不宣称为最终代码上重新执行的 786 项。

临时执行证据位于 `/tmp/octarium-event-monitoring/`：`parent-merge/applied.json`、`accepted-integration-manifest.json`、`refresh-lifecycle-review.md`，以及 `logs/parent-merged-*.log`。临时目录不作为永久发布产物；源码测试和以下命令可用于复现。

```sh
cargo test -p octarium-ui-subagents --all-targets --locked --offline -- --test-threads=1
cargo test -p octarium-backend --lib --locked --offline backend::tests::inspection -- --test-threads=1
cargo test -p octarium-ui-sessions --lib controller::typed_client::tests --locked --offline -- --test-threads=1
node --test scripts/patch-pi-subagents-monitoring.test.mjs crates/pi/src/process/subagents_bridge.test.mjs scripts/patch-pi-subagents-full-tree.test.mjs
```

## 运行时采用与尚未验证的边界

源码合回不代表当前存活 Pi 已加载新模块。该实现需要重建 Octarium，并对明确选定的兼容 pi-subagents 0.81.0 安装应用仓库中的版本/hash 保护补丁，顺序为：

```sh
node scripts/patch-pi-subagents-full-tree.mjs <pi-subagents-package-directory>
node scripts/patch-pi-subagents-monitoring.mjs <pi-subagents-package-directory>
```

随后使用新启动的 Pi 运行时。已运行进程继续保留缓存模块。本次没有修改真实安装包、全局配置或启动真实模型，未对当前活动会话宣称采用成功。未知版本/hash 会拒绝；恢复时先 `--restore` monitoring 层，再恢复 full-tree 层。

真实模型、原生桌面 compositor/系统输入、Linux/Windows 原生通知，以及原来三个需要真实 native receipt 的忽略测试未执行。本实现没有新增 heartbeat；完全静默的进程或文件系统故障不能仅凭没有事件被判定为执行结束。
