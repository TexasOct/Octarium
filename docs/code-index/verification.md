# 按 owner 选择验证

[代码索引](README.md) · [调用链](flows.md) · [测试组织](../spec/engineering/testing-guidelines.md)

从 workspace 根目录执行；命令形状与前置条件以[根 README](../../README.md)为准。
下面是选择入口，不是本轮测试执行结果。每个 owner README 保留详细过滤器、fixture 和证据范围。

## 基础命令

先选变更涉及的包，再把 `PACKAGE` 替换为[crate 地图](README.md)中的实际 Cargo package 名。
跨层改动可重复 `-p`，共享组件改动也检查实际 consumer；不要只验证被改的底层包。

```sh
cargo fmt --all -- --check
cargo ck -p PACKAGE
cargo ckt -p PACKAGE    # 仅涉及该包测试时
cargo nextest run -p PACKAGE --lib
```

完整格式、Clippy、离线与跨包门禁仍以根 README 为准；离线检查需要锁定依赖已缓存。
根目录不带 `--workspace` 的 Cargo 默认只选 `octarium-client`，
不能据此报告全工作区通过。完整组合检查使用根 README 的 `--workspace` 命令。

## 依赖与架构

入口：[workspace manifest](../../Cargo.toml)、[UI architecture guards](../../apps/octarium-client/tests/architecture.rs)、
[headless Test support](../../crates/test-support/README.md)。

```sh
cargo metadata --no-deps --format-version 1 --locked --offline
cargo nextest run -p octarium-client --test architecture --locked --offline
```

metadata 不编译也不运行测试；源码扫描的架构测试不等于完整 Cargo 依赖闭包或原生验收。

## 会话与子代理

| 改动 | 包 / 测试入口 |
| --- | --- |
| 请求 admission、prompt、release、history/inspection | [Service tests](../../crates/service/README.md#tests)、[API](../../crates/api/README.md) |
| 客户端请求回执、草稿、队列、真实 panel controls | [Sessions tests](../../crates/ui-sessions/README.md#tests)，包 `octarium-ui-sessions`；按当前 `--lib` 测试选取，不使用未注册的旧 `retained_sessions` target |
| 子树、child transcript、steer、host codec | [Subagents tests](../../crates/ui-subagents/README.md#tests-and-scoped-verification)，包 `octarium-ui-subagents`；当前为 `--lib`，旧 `subagent_stream` 文件未注册为 target |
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
| 资源发布、residents、navigation、窗口最终 close | `octarium-ui-app` 已于 2026-11-11 删除；当前 App selection/navigation 在 [NSH App](../../apps/octarium-client/src/nsh/README.md)，close 未挂载 |
| 生产启动、client-only writer、文件/Git/PTY IPC | [Client](../../apps/octarium-client/README.md#checks) / [Daemon](../../apps/octarium-daemon/README.md#tests-and-checks) 当前包测试；独立集成包已退役，wrapper 默认分支不可用，跨进程覆盖待恢复 |
| workspace owner、持久化 writer、注册/移除 | [Host](../../crates/host/README.md)、[Store](../../crates/store/README.md)；两端内部单元测试保留在各自包中 |
| generic page registry/restore/close/window | `octarium-ui-framework` 已删除；未挂载，见[账本](../../.archive/nsh-client-ui-boundary/README.md) |
| mounted layout/navigation、pane header | [NSH shell](../../apps/octarium-client/src/nsh/README.md)（`ui/shell/layout/projection.rs`、`sidebar/model.rs`） |

## 文件与内容

| 改动 | 包 / 测试入口 |
| --- | --- |
| canonical editor、save、preview、stale reply | [Files controls](../../crates/ui-files/README.md#tests-and-scoped-checks)，包 `octarium-ui-files`；具体 I/O 查 daemon file service 单测；旧公共包的 `files` / `client_startup` targets 已退役，不代表跨进程覆盖仍在 |
| syntax registry/parser/retained adapter | [Syntax](../../crates/ui-syntax/README.md)，包 `octarium-ui-syntax`；集成查 App file controls |
| transcript projection、scroll、rich Copy | [Message](../../crates/ui-message/README.md)、[Text](../../crates/ui-text/README.md)，并检查 main/child consumer |
| terminal input/paint/retirement | [Terminal](../../crates/ui-terminal/README.md)，物理 PTY 查 [Daemon](../../apps/octarium-daemon/README.md#tests-and-checks) 当前单测；旧公共包 `pty` target 已退役，client 只做 VT 解析和绘制 |
| terminal binary output / Windows / remote relay | [TTY 阶段门禁](../plans/11-14-tty-binary-stream/implement.md)；当前Unix真实daemon测试位于client lib的 `ipc::pty::output::tests`，parser测试位于terminal lib的 `controller::runtime::tests::output`；Windows／remote与原生性能门禁未完成 |

## 共享 UI 与本地化

| 改动 | 包 / 测试入口 |
| --- | --- |
| 共享 widget/selector/menu/input recipe | 旧 `octarium-component` 控件包已于 2026-11-09 删除；现由 [NSH style adapter](../../crates/ui-theme/src/style.rs) 与受影响 feature 的当前 NSH 实现承接；旧 GPUI 参考源码仅保留在 Git 历史中 |
| token/font/theme/frame geometry | [Theme](../../crates/ui-theme/README.md)，包 `octarium-ui-theme`，以及使用该 role 的 consumer |
| appearance/locale/syntax settings | [Settings](../../crates/ui-settings/README.md)，包 `octarium-ui-settings`；持久化再查 Backend/App |
| MessageId、catalog、变量 | [i18n](../../crates/i18n/README.md)，包 `octarium-i18n`，以及使用 key 的 view |

旧 `native_markdown_width` 与 `native_input_width` 已不在 `octarium-ui-theme`
注册；不要将历史执行记录当成当前可运行命令。当前 Theme 验证入口见其 README。
历史 GPUI 虚拟窗口的通过只覆盖当时断言；NSH headless 测试同样不覆盖
原生 OS 输入、compositor、accessibility 和发布验收。
