# Agent

Octarium 不实现 agent，它通过一个中性端口驱动外部 agent 产品。本页描述这个端口、实现
目录、模型与设置、子代理观察，以及三个现有适配器的差异。

相关 crate：`octarium-agent-protocol`、`octarium-agents`、`octarium-pi`、
`octarium-codex`、`octarium-acp`。

## 中性端口

`octarium-agent-protocol` 只回答"Octarium 需要 agent 提供什么"，不命名任何产品的
命令、事件、JSONL 形状、CLI 参数、文件布局或版本号。

| 端口 | 必需 | 调用方 | 职责 |
| --- | --- | --- | --- |
| `AgentProfile` | 是 | 目录、设置 | 静态事实、能力位、可用性、工具展示分类 |
| `AgentCatalog` | 是 | 发现、打开、模型选择 | 只读：已保存会话、历史来源、离线模型目录 |
| `AgentRuntimeHost` | 是 | 会话运行时 | `start(AgentLaunchRequest)`、`send(SessionIntent)`、`stop`、`poll` |
| `BoundedPoll` / `AccountedPoll` | 否 | 会话运行时 | 可选的部分排空，后者带精确统计 |
| `QueueCustody` | 否 | 队列控制 | 队列响应凭据；缺失时保守阻断 |
| `SubagentObserver` | 否 | 子代理观察 | 发现、检查、刷新、steer |

规则：

- 能力**可以少声明**，不可以多声明；越权调用必须返回 `Unsupported`，而不是尽力而为。
- 实现可以比契约更丰富；实现拥有的编解码、进程模型和存储布局不向上暴露。
- `AgentLaunchRequest` 携带 workspace、捕获的存储根、resume 句柄、记录的选择与
  provenance，以及本次成员关系的 epoch。
- `AgentCatalog::requires_runtime_history` 为真表示：读取原生历史会激活对话。此时发现
  保持只读、打开不加载，只有显式保留的运行时 admission 才能激活并引导历史。
  **空的历史不等于空对话。**

## 目录与绑定

`octarium-agents::AgentDirectory` 是一个可克隆的句柄，回答三件事：

1. 这次构建里有哪些 agent（注册表，按 `AgentKey`）；
2. 某次持久会话由哪个 agent 拥有（不可变绑定）；
3. 某个所在范围的设置可以读哪些值（项目默认 / 会话）。

- 注册由组合根注入：daemon 组装 Pi、Codex、ACP，业务库只看得到描述符。
- 宿主（host）按会话创建，不跨会话共享。
- 原生身份采纳在 `native`，候选选择与持久绑定在 `binding`，分页历史目录在 `catalog`，
  运行时宿主适配在 `host`。
- 从已存在会话切换 agent 会打开**单独的**标签页，不重新解释该会话的历史。

## 模型、设置与历史

- `ModelCatalog` 是离线目录：模型身份、展示名、是否支持图片输入、可用 thinking 级别。
  `agents::settings::settings_snapshot` 把它摊平成项目/会话设置快照。
- 设置发现可以是 `Offline` 或需要 `Session`；后者只在会话启动后才能回答。
- `AgentCatalog::open_history_pages` 打开一个有界、非激活的历史源：固定一个视图，接受
  不透明的"更早"续页游标，区分 reset / budget / oversized / unavailable 与真正的耗尽。
  页内条目不是全文替代，也不是活跃 leaf 证据。
- `open_history_index` 是独立的可选能力，用于 worker 构建索引，有自己的源与记录预算。
- 输入/工作预算是分开校验的；源字节不等于堆字节。

## 三个适配器

| crate | 进程与协议 | 备注 |
| --- | --- | --- |
| `octarium-pi` | Pi RPC/JSONL 子进程；拥有协议名、意图适配、原生回执关联、子进程语义、保存格式与 SDK/插件兼容 | 子代理观察的扩展宿主 |
| `octarium-codex` | 原生 Codex App Server（JSONL、请求关联、thread/turn/item 身份、原生存储引用、子进程生命周期） | 不依赖 Pi 或 GPUI |
| `octarium-acp` | 官方 `agent-client-protocol` SDK（`process` feature）承载 JSON-RPC/stdio，本 crate 显式拥有进程关闭与回收 | 通过 `codex-acp` 服务器接 Codex；`OCTARIUM_CODEX_ACP_PATH` 覆盖 |

三者都把已接受的更新映射到同一套 `octarium_domain::session::event::SessionEvent`，
因此会话运行时、投影和 UI 不为产品分支。

**已实现不等于等价验收**：Codex 的 provider 对照与原生 Desktop 验收仍按当前验证记录
为准；ACP 需要一个已安装的 ACP server 与对应产品版本。不要从"crate 存在"推断产品级等价。

## 子代理观察

观察以 Octarium 自有 Pi 扩展实现，不重写插件源码、不安装 module-loader hook、不锁定
bundle 文件名：

```
父会话（Pi）── documented status / RPC 通知 ──► Octarium 观察器
原生子会话 ◄── pi-subagents/required-child-extensions 导出（session-local）── 观察器
```

- 父会话查询有文档的状态/RPC 通知；公共导出 `pi-subagents/required-child-extensions`
  在可用时把 session-local 观察器加载进原生子会话。
- 集成缺失时，原生清单仍可读，但报告为**部分覆盖**，不是失败也不是完整。
- 独立捕获使用自己的 session/capture 身份，不猜测插件的 run/attempt 关联。
- 原生清单保留上游的 caps 与 omitted 计数。
- 不声明：精确执行结果、外部 runner 流、委派任务归因、精确 fork/attempt 历史边界、
  父进程退出后的流。

对应命令：`InspectSubagentObservation`、`RefreshSubagentObservation`、
`SteerSubagentObservation`、`CancelSubagentInspection`，都带 `RuntimeLease`。它们不经过普通
派发，而是在原始请求完成时由保留的回执准入（普通 `command` 路径只会返回 `Unsupported`）。
观察的视图模型归 `ui/subagents`，它不依赖 `ui/sessions`，只发出 `InspectionIntent`
交给请求方裁决。

## 新增一个 agent

1. 在 `octarium-agent-protocol` 之上实现 `AgentProfile` + `AgentFactory`，需要历史/模型
   再实现 `AgentCatalog`。
2. 把产品语义映射为 `SessionEvent`、`SessionIntent`、`ModelCatalog`；不要向上暴露原生
   类型。
3. 在 daemon 的组合根注册；不要修改 `octarium-service` / `octarium-sessions` 去识别产品。
4. 明确声明能力：用户可见的功能必须以能力位和拒绝原因为准，不能靠宿主"试试看"。
5. 提供 fixture 级测试；真实 provider 对照需要单独记录，不写进 crate 契约。

## 验证入口

```sh
cargo nextest run -p octarium-agent-protocol --lib
cargo nextest run -p octarium-agents --lib
cargo nextest run -p octarium-pi --lib
node --test agents/pi/tests/node/installed/*.test.mjs   # 安装态观察器对照
```
