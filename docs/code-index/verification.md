# 按 owner 选择验证

[代码索引](README.md) · [调用链](flows.md) · [测试组织](../spec/engineering/testing-guidelines.md)

从 workspace 根目录执行；命令形状与前置条件以[根 README](../../README.md)为准。
下面是选择入口，不是本轮测试执行结果。每个 owner README 保留详细过滤器、fixture 和证据范围。

## 基础命令

先选变更涉及的包，再把 `PACKAGE` 替换为[crate 地图](README.md)中的实际 Cargo package 名。
跨层改动可重复 `-p`，共享组件改动也检查实际 consumer；不要只验证被改的底层包。

```sh
cargo fmt --all -- --check
cargo check -p PACKAGE --all-targets --locked --offline
cargo clippy -p PACKAGE --all-targets --all-features --locked --offline -- -D warnings
cargo test -p PACKAGE --all-targets --locked --offline -- --test-threads=1
```

离线检查需要锁定依赖已缓存。根目录不带 `--workspace` 的 Cargo 默认只选 Desktop，
不能据此报告全工作区通过。完整组合检查使用根 README 的 `--workspace` 命令。

## 依赖与架构

入口：[workspace manifest](../../Cargo.toml)、[Framework architecture tests](../../crates/ui-framework/README.md#tests-and-scoped-checks)、
[headless Test support](../../crates/test-support/README.md)。

```sh
cargo metadata --no-deps --format-version 1 --locked --offline
cargo test -p octarium-ui-framework --test architecture --test ui_architecture --locked --offline -- --test-threads=1
```

metadata 不编译也不运行测试；源码扫描的架构测试不等于完整 Cargo 依赖闭包或原生验收。

## 会话与子代理

| 改动 | 包 / 测试入口 |
| --- | --- |
| 请求 admission、prompt、release、history/inspection | [Backend tests](../../crates/backend/README.md#tests-and-scoped-checks)，包 `octarium-backend` |
| 客户端请求回执、草稿、队列、真实 panel controls | [Sessions tests](../../crates/ui-sessions/README.md#tests-and-scoped-verification)，包 `octarium-ui-sessions`；public target `retained_sessions` 使用 `--features test-support` |
| 子树、child transcript、steer、host codec | [Subagents tests](../../crates/ui-subagents/README.md#tests-and-scoped-verification)，包 `octarium-ui-subagents`；target `subagent_stream` |
| JSONL、历史回放、bridge | [Pi tests](../../crates/pi/README.md#tests-and-non-rust-resources)，包 `octarium-pi`；target `domain_projection` |

Pi 的 Node 控制直接指向现有脚本：

```sh
node --test crates/pi/tests/node/*.test.mjs
```

Rust SDK discovery 同样需要 Node（PATH 或 `OCTARIUM_NODE_PATH`）。runner、installed producer、
provider、逆境生命周期和 native 有独立验收边界；不要将 helper tests 作为其替代。

## 启动与工作区

| 改动 | 包 / 测试入口 |
| --- | --- |
| 资源发布、residents、navigation、窗口最终 close | [App tests](../../crates/ui-app/README.md#tests-and-checks)，包 `octarium-ui-app` |
| 生产启动、client-only writer、文件/Git/PTY IPC | [Daemon integration tests](../../apps/octarium-daemon/README.md#tests-and-checks)，包 `octarium-daemon`；实际 UI startup 另加 `--features ui-tests` |
| workspace owner、持久化 writer、注册/移除 | [Host](../../crates/host/README.md)、[Store](../../crates/store/README.md)、[daemon controls](../../apps/octarium-daemon/README.md#tests-and-checks)；client 的历史 in-process fixtures 仅在 `legacy-test-support` 下编译 |
| generic page registry/restore/close/window | [Framework tests](../../crates/ui-framework/README.md#tests-and-scoped-checks)，包 `octarium-ui-framework`；guide 另有 `--doc` |
| mounted layout/navigation、pane header | [Workspace](../../crates/ui-workspace/README.md)、[Shell](../../crates/ui-shell/README.md)的测试入口 |

## 文件与内容

| 改动 | 包 / 测试入口 |
| --- | --- |
| canonical editor、save、preview、stale reply | [Files controls](../../crates/ui-files/README.md#tests-and-scoped-checks)，包 `octarium-ui-files`；具体 I/O 还需 daemon `files` / `client_startup` targets |
| syntax registry/parser/retained adapter | [Syntax](../../crates/ui-syntax/README.md)，包 `octarium-ui-syntax`；集成查 App file controls |
| transcript projection、scroll、rich Copy | [Message](../../crates/ui-message/README.md)、[Text](../../crates/ui-text/README.md)，并检查 main/child consumer |
| terminal input/paint/retirement | [Terminal](../../crates/ui-terminal/README.md)，物理 PTY 另查 daemon `pty` target，client 只做 VT 解析和绘制 |

## 共享 UI 与本地化

| 改动 | 包 / 测试入口 |
| --- | --- |
| 共享 widget/selector/menu/input recipe | [Components](../../crates/ui-component/README.md)，包 `octarium-component`，以及受影响的 feature controls |
| token/font/theme/frame geometry | [Theme](../../crates/ui-theme/README.md)，包 `octarium-ui-theme`，以及使用该 role 的 consumer |
| appearance/locale/syntax settings | [Settings](../../crates/ui-settings/README.md)，包 `octarium-ui-settings`；持久化再查 Backend/App |
| MessageId、catalog、变量 | [i18n](../../crates/i18n/README.md)，包 `octarium-i18n`，以及使用 key 的 view |

`native_markdown_width` 与 `native_input_width` 是 `octarium-ui-theme` 的显式
`harness = false` targets，使用条件和证据范围在 Theme README。
GPUI 虚拟窗口的通过只覆盖其断言；原生 OS 输入、compositor、accessibility 和发布验收另行记录。
