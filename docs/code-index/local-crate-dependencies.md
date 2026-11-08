# 本地 crate 依赖图

根据当前工作树的 `cargo metadata --offline --no-deps --format-version 1` 生成。

- **41 个 workspace 成员**：3 个应用、38 个库（含独立测试包）；所有节点省略 `octarium-` 前缀。
- **187 条生产直接依赖**：166 条非 optional、21 条 optional。
- **55 条 dev-dependency**，单独绘图；无本地 build-dependency。
- 箭头方向：**依赖者 → 被依赖者**；实线为普通依赖，琥珀色虚线为 optional 普通依赖。
- optional 表示 manifest 声明的可选依赖，不表示当前 feature 组合一定启用；不展示 crates.io / git 外部包，也不展开传递依赖。
- 同一依赖在多个 target 条件下出现时合并显示；图不表示某个平台、feature 组合的具体构建结果。
- 配色仅辅助导航：蓝色应用，绿色 UI，紫色后端服务，黄色 agent 适配器/契约，粉色测试支持，灰色共享基础设施；不表示额外架构规则。
- `component` 的目录是 `crates/ui-component`；`client` 的可执行文件名为 `octarium-ui`。

## 架构布局：daemon、共享、client

[打开交互拓扑图](local-crate-dependencies-topology.html) · [三栏 SVG](local-crate-dependencies-layered.svg)

默认从左到右分为三栏，公共测试独立置底。节点位置固定，切换 optional、测试边或完整连线不会重新混排。

- **daemon scope**：`daemon`、`supervisor` 入口，以及 11 个执行侧模块。`agent-protocol` 是 daemon 的 agent 适配契约，放在此 scope，不归入跨端共享。
- **跨端共享**：按架构职责放置跨端契约与基础设施，不直接等同于依赖闭包交集。`daemon-manager` 由 `supervisor` 与 client 共用，因此位于中央。
- **client scope**：`client` 入口；只在客户端复用的 16 个 UI、国际化 crate 收在端内虚线框中，不混入中央共享栏。
- **公共测试**：`client-daemon-tests` 与 `test-support`；dev 依赖不参与三栏归属计算。

这里的 **scope 仅表示架构图中的使用范围**，不对应代码目录搬迁，也不修改真实依赖。
`store` 保持原来的共享位置和现有使用关系。

## 生产依赖（完整）

[打开可缩放 SVG](local-crate-dependencies.svg)

![本地 crate 生产依赖图](local-crate-dependencies.svg)

## 测试依赖（仅 dev 边）

此图不重复生产边。当前普通依赖与 dev 依赖合并后也没有有向环；环形视图仅是一种布局。

[打开可缩放 SVG](local-crate-dependencies-dev.svg)

![本地 crate 测试依赖图](local-crate-dependencies-dev.svg)

## 完整直接依赖表

`?` 表示 optional；`—` 表示没有该类本地直接依赖。

| crate（省略前缀） | 目录 | 普通直接依赖 | dev 直接依赖 |
| --- | --- | --- | --- |
| `acp` | `crates/acp` | `agent-protocol`, `domain`, `logging` | `api`, `host`, `store` |
| `agent-protocol` | `crates/agent-protocol` | `domain`, `logging` | — |
| `agents` | `crates/agents` | `agent-protocol`, `api`, `domain`, `logging`, `store` | `pi`, `store` |
| `api` | `crates/api` | `domain` | — |
| `client` | `apps/octarium-client` | `agent-protocol?`, `api`, `daemon-manager`, `domain`, `i18n?`, `logging?`, `paths`, `protocol`, `store?`, `transport`, `ui-app?`, `ui-files?`, `ui-framework?`, `ui-sessions?`, `ui-settings?`, `ui-shell?`, `ui-terminal?`, `ui-text?`, `ui-theme?`, `ui-workspace?`, `wire` | `store` |
| `client-daemon-tests` | `crates/client-daemon-tests` | `logging?`, `ui-app?`, `ui-files?`, `ui-terminal?` | `agent-protocol`, `api`, `client`, `daemon-manager`, `domain`, `host`, `protocol`, `store`, `transport`, `wire` |
| `codex` | `crates/codex` | `agent-protocol`, `domain`, `logging` | `api`, `host`, `store` |
| `component` | `crates/ui-component` | `ui-theme` | — |
| `daemon` | `apps/octarium-daemon` | `acp`, `agent-protocol`, `api`, `codex`, `domain`, `git`, `host`, `pi`, `protocol`, `service`, `store`, `terminal-agents`, `transport`, `wire` | — |
| `daemon-manager` | `crates/daemon-manager` | — | — |
| `domain` | `crates/domain` | — | — |
| `git` | `crates/git` | `api` | `domain` |
| `host` | `crates/host` | `agent-protocol`, `agents`, `api`, `domain`, `logging`, `paths`, `service`, `sessions`, `store`, `telemetry` | `agents`, `pi`, `service`, `sessions`, `store` |
| `i18n` | `crates/i18n` | `domain`, `logging` | — |
| `logging` | `crates/logging` | `paths` | — |
| `paths` | `crates/paths` | — | — |
| `pi` | `crates/pi` | `agent-protocol`, `domain`, `logging` | — |
| `protocol` | `crates/protocol` | — | — |
| `service` | `crates/service` | `agent-protocol`, `api`, `domain`, `logging`, `sessions`, `store`, `telemetry` | `agents`, `pi`, `sessions`, `store` |
| `sessions` | `crates/sessions` | `agent-protocol`, `agents`, `api`, `domain`, `logging`, `pi?`, `store`, `telemetry` | `pi` |
| `store` | `crates/store` | `agent-protocol`, `api`, `domain`, `logging`, `paths` | — |
| `supervisor` | `apps/octarium-supervisor` | `daemon-manager` | — |
| `telemetry` | `crates/telemetry` | `api`, `domain`, `logging` | `agent-protocol` |
| `terminal-agents` | `crates/terminal-agents` | `api` | — |
| `test-support` | `crates/test-support` | `agent-protocol`, `api`, `component?`, `domain`, `service`, `sessions`, `store`, `ui-theme?` | — |
| `transport` | `crates/transport` | `paths`, `protocol` | — |
| `ui-app` | `crates/ui-app` | `api`, `component`, `domain`, `i18n`, `logging`, `ui-composer`, `ui-files`, `ui-framework`, `ui-sessions`, `ui-settings`, `ui-shell`, `ui-subagents`, `ui-syntax`, `ui-terminal`, `ui-theme`, `ui-workspace` | `agent-protocol`, `pi`, `service`, `sessions`, `store` |
| `ui-composer` | `crates/ui-composer` | `component`, `ui-theme` | — |
| `ui-files` | `crates/ui-files` | `api`, `component`, `domain`, `i18n`, `paths`, `ui-framework`, `ui-syntax`, `ui-text`, `ui-theme` | `git`, `store` |
| `ui-framework` | `crates/ui-framework` | `component`, `domain`, `ui-theme` | `store` |
| `ui-message` | `crates/ui-message` | `api`, `component`, `domain`, `i18n`, `ui-composer`, `ui-text`, `ui-theme` | `test-support` |
| `ui-sessions` | `crates/ui-sessions` | `api`, `component`, `domain`, `i18n`, `logging`, `ui-composer`, `ui-framework`, `ui-message`, `ui-text`, `ui-theme` | `agent-protocol`, `host`, `pi`, `service`, `sessions`, `store`, `test-support`, `ui-message` |
| `ui-settings` | `crates/ui-settings` | `component`, `domain`, `i18n`, `ui-syntax`, `ui-theme` | — |
| `ui-shell` | `crates/ui-shell` | `component`, `ui-theme` | — |
| `ui-subagents` | `crates/ui-subagents` | `component`, `domain`, `i18n`, `ui-framework`, `ui-message`, `ui-sessions`, `ui-text`, `ui-theme` | `api`, `pi`, `service`, `sessions`, `test-support`, `ui-message` |
| `ui-syntax` | `crates/ui-syntax` | — | — |
| `ui-terminal` | `crates/ui-terminal` | `api`, `component`, `domain`, `i18n`, `logging`, `ui-framework`, `ui-theme` | `ui-workspace` |
| `ui-text` | `crates/ui-text` | `component`, `logging`, `ui-syntax`, `ui-theme` | — |
| `ui-theme` | `crates/ui-theme` | `domain` | — |
| `ui-workspace` | `crates/ui-workspace` | `component`, `domain`, `i18n`, `ui-framework`, `ui-theme` | — |
| `wire` | `crates/wire` | `api`, `domain` | — |

## Mermaid 源码（完整生产依赖）

<details>
<summary>展开可复制的 Mermaid 图</summary>

```mermaid
flowchart LR
    acp["acp"]
    agent_protocol["agent-protocol"]
    agents["agents"]
    api["api"]
    client["client"]
    client_daemon_tests["client-daemon-tests"]
    codex["codex"]
    component["component"]
    daemon["daemon"]
    daemon_manager["daemon-manager"]
    domain["domain"]
    git["git"]
    host["host"]
    i18n["i18n"]
    logging["logging"]
    paths["paths"]
    pi["pi"]
    protocol["protocol"]
    service["service"]
    sessions["sessions"]
    store["store"]
    supervisor["supervisor"]
    telemetry["telemetry"]
    terminal_agents["terminal-agents"]
    test_support["test-support"]
    transport["transport"]
    ui_app["ui-app"]
    ui_composer["ui-composer"]
    ui_files["ui-files"]
    ui_framework["ui-framework"]
    ui_message["ui-message"]
    ui_sessions["ui-sessions"]
    ui_settings["ui-settings"]
    ui_shell["ui-shell"]
    ui_subagents["ui-subagents"]
    ui_syntax["ui-syntax"]
    ui_terminal["ui-terminal"]
    ui_text["ui-text"]
    ui_theme["ui-theme"]
    ui_workspace["ui-workspace"]
    wire["wire"]
    acp --> agent_protocol
    acp --> domain
    acp --> logging
    agent_protocol --> domain
    agent_protocol --> logging
    agents --> agent_protocol
    agents --> api
    agents --> domain
    agents --> logging
    agents --> store
    api --> domain
    client -. optional .-> agent_protocol
    client --> api
    client --> daemon_manager
    client --> domain
    client -. optional .-> i18n
    client -. optional .-> logging
    client --> paths
    client --> protocol
    client -. optional .-> store
    client --> transport
    client -. optional .-> ui_app
    client -. optional .-> ui_files
    client -. optional .-> ui_framework
    client -. optional .-> ui_sessions
    client -. optional .-> ui_settings
    client -. optional .-> ui_shell
    client -. optional .-> ui_terminal
    client -. optional .-> ui_text
    client -. optional .-> ui_theme
    client -. optional .-> ui_workspace
    client --> wire
    client_daemon_tests -. optional .-> logging
    client_daemon_tests -. optional .-> ui_app
    client_daemon_tests -. optional .-> ui_files
    client_daemon_tests -. optional .-> ui_terminal
    codex --> agent_protocol
    codex --> domain
    codex --> logging
    component --> ui_theme
    daemon --> acp
    daemon --> agent_protocol
    daemon --> api
    daemon --> codex
    daemon --> domain
    daemon --> git
    daemon --> host
    daemon --> pi
    daemon --> protocol
    daemon --> service
    daemon --> store
    daemon --> terminal_agents
    daemon --> transport
    daemon --> wire
    git --> api
    host --> agent_protocol
    host --> agents
    host --> api
    host --> domain
    host --> logging
    host --> paths
    host --> service
    host --> sessions
    host --> store
    host --> telemetry
    i18n --> domain
    i18n --> logging
    logging --> paths
    pi --> agent_protocol
    pi --> domain
    pi --> logging
    service --> agent_protocol
    service --> api
    service --> domain
    service --> logging
    service --> sessions
    service --> store
    service --> telemetry
    sessions --> agent_protocol
    sessions --> agents
    sessions --> api
    sessions --> domain
    sessions --> logging
    sessions -. optional .-> pi
    sessions --> store
    sessions --> telemetry
    store --> agent_protocol
    store --> api
    store --> domain
    store --> logging
    store --> paths
    supervisor --> daemon_manager
    telemetry --> api
    telemetry --> domain
    telemetry --> logging
    terminal_agents --> api
    test_support --> agent_protocol
    test_support --> api
    test_support -. optional .-> component
    test_support --> domain
    test_support --> service
    test_support --> sessions
    test_support --> store
    test_support -. optional .-> ui_theme
    transport --> paths
    transport --> protocol
    ui_app --> api
    ui_app --> component
    ui_app --> domain
    ui_app --> i18n
    ui_app --> logging
    ui_app --> ui_composer
    ui_app --> ui_files
    ui_app --> ui_framework
    ui_app --> ui_sessions
    ui_app --> ui_settings
    ui_app --> ui_shell
    ui_app --> ui_subagents
    ui_app --> ui_syntax
    ui_app --> ui_terminal
    ui_app --> ui_theme
    ui_app --> ui_workspace
    ui_composer --> component
    ui_composer --> ui_theme
    ui_files --> api
    ui_files --> component
    ui_files --> domain
    ui_files --> i18n
    ui_files --> paths
    ui_files --> ui_framework
    ui_files --> ui_syntax
    ui_files --> ui_text
    ui_files --> ui_theme
    ui_framework --> component
    ui_framework --> domain
    ui_framework --> ui_theme
    ui_message --> api
    ui_message --> component
    ui_message --> domain
    ui_message --> i18n
    ui_message --> ui_composer
    ui_message --> ui_text
    ui_message --> ui_theme
    ui_sessions --> api
    ui_sessions --> component
    ui_sessions --> domain
    ui_sessions --> i18n
    ui_sessions --> logging
    ui_sessions --> ui_composer
    ui_sessions --> ui_framework
    ui_sessions --> ui_message
    ui_sessions --> ui_text
    ui_sessions --> ui_theme
    ui_settings --> component
    ui_settings --> domain
    ui_settings --> i18n
    ui_settings --> ui_syntax
    ui_settings --> ui_theme
    ui_shell --> component
    ui_shell --> ui_theme
    ui_subagents --> component
    ui_subagents --> domain
    ui_subagents --> i18n
    ui_subagents --> ui_framework
    ui_subagents --> ui_message
    ui_subagents --> ui_sessions
    ui_subagents --> ui_text
    ui_subagents --> ui_theme
    ui_terminal --> api
    ui_terminal --> component
    ui_terminal --> domain
    ui_terminal --> i18n
    ui_terminal --> logging
    ui_terminal --> ui_framework
    ui_terminal --> ui_theme
    ui_text --> component
    ui_text --> logging
    ui_text --> ui_syntax
    ui_text --> ui_theme
    ui_theme --> domain
    ui_workspace --> component
    ui_workspace --> domain
    ui_workspace --> i18n
    ui_workspace --> ui_framework
    ui_workspace --> ui_theme
    wire --> api
    wire --> domain
```

</details>

## 范围外的归档 crate

`.archive/memory-optimization/probe` 的 `octarium-memory-probe` 属于独立 workspace，
不计入上述 41 个成员；它另外直接依赖 `octarium-api` 和 `octarium-domain`。
主 workspace 成员没有指向非 workspace 本地 path crate 的依赖。
