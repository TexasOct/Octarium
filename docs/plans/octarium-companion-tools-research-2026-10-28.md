# Octarium 多 Agent 与伴随管理工具调研

日期：2026-10-28。状态：研究、候选使用方案与验证清单；不是实现授权、已交付能力或产品验收。

补充：[推广分析](octarium-promotion-research-2026-10-28.md)、[公开平台反馈](octarium-platform-feedback-2026-10-28.md)。用户明确未来要兼容其他 Agent，并倾向结合 Magpie、CC Switch 等现有 UI 工具管理，而非由 Octarium 重做全部管理能力。

## 结论

**方向可行：让 Octarium 做执行工作台，与现有管理工具组合；不要把接上模型网关误当成支持了另一个 Agent。**

- Magpie、CC Switch 优先承担它们已有的 provider、模型、路由和资源配置能力。
- 各 Agent 继续拥有执行语义、原生会话、认证及权限规则。
- Octarium 聚焦工作区、运行中会话、任务观察、用户介入和文件/终端上下文。
- 各工具已有部分会话浏览/恢复/用量功能，分工并非完全不重叠；差异必须靠实际工作流验证，不能只靠功能分类。
- 先做一个组合闭环，再选第二个真实 Agent；不是同时接入全部工具、全部 Agent，也不是同时让两个管理器接管同一配置。

## 1. 必须区分的三种选择

| 用户选择 | 例子 | 谁负责 |
| --- | --- | --- |
| 用哪个 Agent/harness 执行 | Pi、Codex、Claude Code、OpenCode | Agent driver 与 Agent 本身 |
| Agent 使用哪个模型/provider/路由 | 某 API provider、某本地网关、直连或路由组 | 用户、管理工具与 Agent 配置 |
| 在哪里观察和操作任务 | CLI、Octarium、其他 GUI | 执行工作台 |

例如“Pi 经 Magpie 调用某模型”仍是 **Pi 执行**，不会因此获得 Claude Code 的 hooks、Codex 的原生历史或另一 Agent 的子代理控制协议。MCP 管工具接入，也不能替代完整 Agent 会话协议。

未来候选结构：

```text
用户
├─ Magpie / CC Switch：配置、资源、可选模型网关
└─ Octarium：项目、会话、任务、介入、结果
   ├─ Pi driver → Pi → 用户选择的直连/provider/网关
   └─ 第二 Agent driver → 对应 Agent → 它自己的配置链
```

“/”表示用户可选工具，不表示应把两个代理串起来。Octarium 无须保存它们全部 provider 配置或上游密钥，也不应绕过 Agent 原有授权。

## 2. 项目与本机证据

### Magpie

一手仓库：[yetone/magpie](https://github.com/yetone/magpie)。仓库 README 指向的官网是 `https://usemagpie.ai`；本轮不依赖同名网站或第三方比较文章判定能力。

文档表明：

- 提供本地模型网关和接口格式转换，不只是配置切换；支持的接口包括 OpenAI Chat/Responses、Anthropic Messages、Gemini。
- 列出 Pi、oh-my-pi、Codex、Claude Code、OpenCode 等 Agent，并能编辑相应 Agent 配置、保存 profile。
- Pi 配置表列出 `~/.pi/agent/settings.json` 的模型设置；这不是所有版本下完整写入集合的源代码审计。
- 提供 GUI、TUI、CLI；普通 `magpie` 会打开应用，TUI 在没有其他实例提供网关时也可能承担网关服务。不能把启动 GUI/TUI视为无副作用的状态查询。
- 有资源管理、会话统计/重开及 Claude Code 项目会话迁移等重叠能力，不应宣传它“完全不管会话”。这些不等于 Octarium 的受控执行接口。

来源：[README（本机版本标签）](https://github.com/yetone/magpie/blob/v0.1.1823/README.md)、[reference（本机版本标签）](https://github.com/yetone/magpie/blob/v0.1.1823/docs/reference.md)、[会话迁移说明](https://github.com/yetone/magpie/blob/v0.1.1823/docs/session-relocation.md)。

### CC Switch

一手仓库：[farion1231/cc-switch](https://github.com/farion1231/cc-switch)，README 标明唯一官网为 `https://ccswitch.io`。

文档表明：

- 管理 provider、MCP、Skills、Prompts，支持多种 Agent，包括 Pi；也有会话浏览、搜索、恢复和删除。
- **不只是直连配置切换器**：有可选本地路由、格式转换、故障转移和聚合模式。但各模式只支持特定应用，不能外推到全部 Agent。
- 路由文档列出的应用包括 Claude Code、Codex、Gemini CLI、Grok Build；不能因此称 Pi 已有相同 CC Switch 路由能力。
- Pi 是 additive 管理：写入显式管理的 `models.json` provider 节点，可管理 `mcp.json`；`settings.json` 的默认 provider/model 对 CC Switch 为只读，`auth.json` 不读不写。**添加 provider 不等于选中了默认模型，更不等于当前会话已经切换。**
- macOS 会话恢复通过首选终端运行恢复命令，并不是 Octarium 可直接接管的统一会话 RPC。删除会直接删除源文件，不经废纸篓。
- README 链接独立维护的社区 CLI，数据库版本可能滞后；不能把它当桌面应用承诺的稳定控制接口。

来源：[README](https://github.com/farion1231/cc-switch)、[配置文件（本机版本）](https://github.com/farion1231/cc-switch/blob/v4.0.18/docs/user-manual/en/5-faq/5.1-config-files.md)、[切换说明](https://github.com/farion1231/cc-switch/blob/main/docs/user-manual/zh/2-providers/2.2-switch.md)、[路由说明](https://github.com/farion1231/cc-switch/blob/main/docs/user-manual/zh/4-proxy/4.2-routing.md)、[会话说明](https://github.com/farion1231/cc-switch/blob/main/docs/user-manual/zh/3-extensions/3.4-sessions.md)。main 文档为采集时快照，不保证与本机二进制全部相同。

### 本轮实际检查了什么

只读检查固定安装路径的 app bundle 元数据与 URL scheme；Agent CLI 仅运行 `--version`/相关 `--help`，没有发送 prompt。

| 工具 | 本机观察 | 证明范围 |
| --- | --- | --- |
| Magpie | `/Applications/Magpie.app`，版本 `0.1.1823`，bundle `com.yetone.magpie`，注册 `magpie` scheme | 已安装与声明入口，不证明网关运行或当前路由 |
| CC Switch | `/Applications/CC Switch.app`，版本 `4.0.18`，bundle `com.ccswitch.desktop`，注册 `ccswitch` scheme | 同上，不证明 provider 已配置 |
| Pi | `1.4.0` | CLI 可报告版本，不证明在 Octarium 中验收通过 |
| Codex | `codex-cli 0.164.0` | 版本与帮助可读，不证明登录、协议握手或模型调用 |
| Claude Code | `2.1.310` | 版本可读，不证明 SDK/ACP 接入 |
| OpenCode | `v2.2.0` | 版本/帮助可读；其帮助与抓到的部分 server 文档已有差异，不能直接照旧文档实施 |

没有打开管理器、查询模型/账户列表、读取 provider 配置/凭据/私有会话，也没有改写设置、调用模型、升级或安装工具。前期 CLI 元数据检查不等于“已组合使用成功”。

## 3. 组合方式分级

### L0：伴随使用，先验证闭环

- 用户在自己选择的管理器中维护配置。
- Octarium 通过 Agent 的正常入口使用该 Agent 的配置，不读取管理器私有数据库当成事实来源。
- 用户可从 Octarium 的说明或未来入口打开指定管理应用；本轮只验证已安装，没有新增入口或自动启动。
- 管理器变更配置后，由用户显式创建新会话或触发经验证的配置刷新；不静默重启运行中任务。

这是最适合第一轮的方式：集成成本小，可以先验证用户是否真的愿意组合使用。

### L1：用户确认的配置交接

两个项目都有导入 deep link，但不是通用控制接口：

- Magpie：`magpie://import?...`，导入前展示 provider、目标主机和模型，用户点 Add 才保存。文档支持省略 key 后让用户补填。
- CC Switch：`ccswitch://v1/import?resource=...`，可导入 provider/MCP/prompt/skill，应用范围和执行效果不同。Pi provider 确认时默认启用/写入配置的行为与 Claude/Codex 默认仅导入不同；`enabled` 只是确认框初始值。
- CC Switch provider 的 key 必须在 URL 或配置载荷中提供，不能想当然生成一个“无凭据、自动完成”的 provider 导入链接。Base64 不保护秘密。
- MCP 导入确认后可能立即写应用配置；prompt 启用会替换当前 prompt；不能统称“只导入，不生效”。

建议优先普通打开应用和操作指引；只有存在明确用户需求后再做导入。若未来生成链接，需类型/动作 allowlist、预览和确认、秘密不入日志/分析/剪贴板历史，不接受网页下发的任意执行指令。没有找到文档承诺的通用导入结果 callback，不能仅因打开成功就显示“配置完成”。

来源：[Magpie import links](https://github.com/yetone/magpie/blob/v0.1.1823/docs/reference.md#import-links)、[CC Switch deeplink（本机版本）](https://github.com/farion1231/cc-switch/blob/v4.0.18/docs/user-manual/zh/5-faq/5.3-deeplink.md)、[CC Switch 外部接入指南](https://github.com/farion1231/cc-switch/blob/main/docs/guides/deeplink-site-integration-guide-zh.md)。

### L2：有限只读状态，不先读取全部账户

可考虑显示：管理器是否安装、已知版本、用户指定网关的可达性，以及当前 Agent 原生回报的 provider/model。

应区分：

1. 配置选择了什么；
2. 当前进程实际加载了什么；
3. 某次请求最后实际路由到了什么。

三者可能不同。Magpie 有模型目录/部分配额接口，但查询不一定是纯本地、也可能包含账户信息或触发刷新；不默认轮询。没有对两个管理器都验证出稳定的通用 status API。不能用端口开放推断服务身份，更不能扫库推断登录有效。

### L3：正式管理适配，条件成熟后再谈

只有在公开、版本明确的接口能满足需要时才做程序化控制。Tauri 内部命令、私有 SQLite、内部 HTTP 管理路由、providers.json 和备份文件不作为产品稳定接口。

需要与维护者确认：资源 ID、权限、操作回执、版本、冲突、撤销、脱敏状态和失败语义。协议变更由一个有明确接口的适配模块吸收，不把工具分支散落到会话和工作区代码。

## 4. 多个管理器的共存风险

### 原则：一个配置链只有一个主要写入者

“都安装”可以，“同时都接管同一个 Agent 的同一组关键字段”不应作为默认方案。可以一个 Agent 使用 Magpie，另一个使用 CC Switch，但也要核对其全局资源同步是否写到其他 Agent。

| 层 | 所有权建议 |
| --- | --- |
| 上游账户、API key、provider 列表 | 用户选择的管理工具/Agent 所有；Octarium 不复制其全量秘密 |
| Agent endpoint/model 等关键配置 | 由用户明确一个主管理者；Octarium 不做第三个无协调的文件写入者 |
| MCP/Skills/Prompts | 同样需要指定同步来源；修改会影响执行能力，不仅是展示设置 |
| 原生会话与认证 | 对应 Agent 管理；恢复/删除须走明确流程 |
| Octarium 工作区、布局、观察状态 | Octarium 管理，不由 provider 工具接管 |

Magpie 的文档支持从 CC Switch 导入本地配置，**导入不是双方持续双向同步的承诺**。即便 Pi 文档看起来写入文件不同，也未完整审计全部写入集合，不能据此承诺永不冲突。

有一手问题报告支持谨慎处理：

- [Magpie #3186](https://github.com/yetone/magpie/issues/3186)，2026-10-21，用户报告在 `0.1.1307` 多次切换后 Codex 绕过网关直连，配置中残留 CC Switch 条目。采集时 open、无评论；未独立复现，不能断言当前版本仍有缺陷。
- [Magpie #504](https://github.com/yetone/magpie/issues/504)，2026-10-02，报告 CC Switch 的官方 provider 镜像分类影响账户 failover。已关闭，不等于本轮验证修复或所有共存问题已解。

还要避免：

- 默认串联 `Agent → CC Switch 路由 → Magpie → provider`：增加权限、协议转换、错误归属和统计歧义；不是绝对不能做，而是无明确收益和测试前不推荐。
- 在多个工具中同时恢复同一个活跃原生会话；没有统一互斥承诺。
- 工具 A 恢复旧备份时覆盖工具 B 的新配置；恢复必须核对当前写入者和目标字段。
- 将网关显示的模型等同为未被降级/failover 的实际模型，或把不同工具的 token/费用直接相加。

## 5. 对 Octarium 多 Agent 技术方向的影响

### 当前已有基础，但不能宣传已兼容其他 Agent

源码调查发现 Backend 命令/查询、订阅、身份、资源生命周期和一部分 Domain 投影可复用；但 RuntimeAdapter、历史、模型/认证发现、extension response、子代理命令仍明显依赖 Pi。

参考：

- `crates/backend/src/sessions/service/adapter.rs`
- `crates/pi/src/process/supervisor.rs`
- `crates/pi/src/history/saved.rs`
- [子代理契约](../spec/sessions/subagent-observation-contract.md)
- [已有多 Agent 方向提案](10-04-workspace-remote-refactor/research/modular-multi-agent-direction.md)

已有提案不是当前完成度；其早期包数量/Backend 进度已过时，当前状态以[current status](current-status.md)为准。本地/远程 Backend 分离也不等于 Agent driver 已中立化。

### 建议的通用范围

先让两个真实 Agent 验证同一个小接口，而不是一次设计“万能 Agent API”：

- 创建/绑定会话，保留不透明的原生会话引用；
- 发起输入、流式文本/工具事件、明确完成/失败/未知结果；
- 原样表达权限/问答请求与精确响应身份；
- 中断、关闭会话、释放共享连接分开；
- 能力标记区分不支持、未配置、当前不可用，不能将“有子代理”自动等价为“可逐个 steer”。

Agent 选择和 model/provider 选择分离。Pi 的队列/steer、Claude 的 hooks、Codex 的 turn/thread 和 ACP 的可选能力不能硬映射成同义操作。跨 Agent 交接创建关联的新会话，使用用户确认的摘要/文件，不复制对话假装恢复原生执行。

### 候选接入资料，不作为当前实现承诺

| 候选 | 本轮一手资料显示 | 判断 |
| --- | --- | --- |
| Codex app-server | 有 thread/turn、流事件、审批、中断/steer；文档/本机帮助仍标实验性 | 可作为第二 Agent 候选，但需固定版本/schema并验收，不因共享 OpenAI 接口就跳过 driver |
| OpenCode | 官方有 server/SDK 与 ACP 路径；本机是 v2，部分抓取文档与 help 不一致 | 先查匹配版本，不能直接用旧 HTTP 路径写集成 |
| Claude Agent SDK | 官方提供 Python/TypeScript 接入、会话、权限、hooks/子代理等 | 涉及运行时、认证及产品嵌入条款；不把普通 CLI --init-only 当无副作用探测，它会执行 hooks |
| ACP | 有初始化/能力协商等标准；Codex/Claude/Pi 的列表含适配器，OpenCode有自身入口；v2 文档仍为 draft | 适合评估通用接入，但“列入 ACP agents”不等于原厂支持或完整能力对等；Pi 原生深度支持不必立即退化到共同最低集 |

来源：[Codex app-server](https://developers.openai.com/codex/app-server/)、[OpenCode server](https://opencode.ai/docs/server/)、[OpenCode CLI](https://opencode.ai/docs/cli/)、[Claude Agent SDK](https://platform.claude.com/docs/en/agent-sdk/overview)、[Claude CLI](https://code.claude.com/docs/en/cli-reference)、[ACP agents](https://agentclientprotocol.com/get-started/agents.md)、[ACP 文档索引](https://agentclientprotocol.com/llms.txt)、[ACP v1 初始化](https://agentclientprotocol.com/protocol/v1/initialization.md)。

## 6. 可以怎样实际使用与验证

以下为待执行步骤，**不是本轮已成功使用**。变更真实配置、打开可能扫描登录信息的管理器和调用模型前，要确认范围、provider及预算。

### 试验 A：Octarium + CC Switch + Pi

1. 使用专用测试配置/工作目录；确认工具支持该目录，不依赖猜测的隔离变量。
2. 用户在 CC Switch 选定一个 Pi provider，确认启用前后的写入范围。
3. 在 Pi/Octarium 的正常选择流程中显式选择该 provider/model；不假定 CC Switch 已改默认值。
4. 完成一个小型真实任务，验证流式输出、工具、一个用户交互、一个中断，以及历史重开。
5. 修改 provider 配置后，观察旧进程与新会话各自行为，不自动强制刷新运行中任务。

通过条件：配置可恢复；无额外秘密复制；用户知道实际使用什么；任务/权限/历史仍正确。若刷新链未实现，就先要求显式新建会话/重启并说明限制。

### 试验 B：Octarium + Magpie + Pi

1. 单独测试，不同时启用 CC Switch 对该 Agent 的接管；先记录明确回退方案。
2. 用户在 Magpie 选择测试模型，保持网关服务可用。
3. 创建新的 Pi/Octarium 会话验证配置加载，运行与试验 A 相同任务；检查工具调用、输出与 reasoning 等是否保持预期，不只测一条“你好”。
4. 在隔离任务中停止网关，观察 Octarium 能否区分不可达/错误/未知执行结果，不静默换路由或重发已可能接受的任务。
5. 经用户允许，再测一次用户明确发起的模型变更，说明后续请求、当前轮次和新会话的差别。

通过条件：真实流量路径得到用户认可的脱敏验证；停止网关时明确失败；无暗中直连兜底；恢复不覆盖无关设置。

### 试验 C：第二 Agent 与伴随管理器

先选 **Codex 或 OpenCode 中一个**，从匹配版本协议做最小 driver 验证；仍只选一个主管理器。验证创建、输入、事件、权限、中断、恢复后，再复用 Octarium 工作区操作。Claude Code 可以并列做文档/交互调研，不承诺同时交付三套 driver。

组合兼容性至少包含三个维度：`Octarium 构建 × Agent/插件版本 × 管理器/连接模式`。一条“连通”不能覆盖整个矩阵。

### 试验 D：无需付费模型的下一步

- 现在可复用的证据：固定路径 app 元数据、scheme、CLI 版本/帮助，未碰用户数据。
- 下一步可设计 fixture/fake 驱动验证消息、能力缺失、权限回复、断线未知态和共享连接关闭，不需要模型。
- 有隔离和匹配文档后再做 initialize/health-only 测试，不发送 prompt，不创建真实会话；握手成功只能证明协议连接。
- 不直接用 Magpie 的 provider/账户清单做“安全探测”：文档显示部分命令/页面涉及 key、账户发现或远端查询，读取也是需要控制的操作。

当前测试缝可参考 `crates/test-support/src/backend.rs` 和 `crates/backend/src/sessions/service/tests.rs`。本轮未运行 Cargo 测试，也未修改 driver、UI 或配置。

## 7. 推广策略也应随之修订

### 当前与未来分开讲

- 当前：Octarium 是 Pi 原生桌面工作台，组合管理工具的兼容性仍待实测。
- 方向：面向多 Agent 的本地执行工作台，尊重现有配置与管理工具。
- 验收后可讲："用你已有的 Magpie/CC Switch 管配置，在 Octarium 跟进任务。" 必须注明实测 Agent/版本/模式，而非“任意工具随便接”。

### 有价值的内容选题

1. Octarium + CC Switch：从添加 Pi provider 到完成一个真实多任务工作流，解释默认模型不会自动改变。
2. Octarium + Magpie：同一个 Agent 选择模型与网关路径，展示工具交互和故障提示，不炒作“免费替代任何订阅”。
3. 第二 Agent 交付后：同一项目中分开运行 Pi 与另一 Agent，对比任务组织；不宣传无损跨 Agent 原生会话迁移。

先将组合教程作为面向相关人群的试验。只有验收通过且遵循对方社区规则，才考虑提交集成文档或联系维护者讨论展示入口；本轮未联系，不暗示官方合作/背书。

## 建议执行顺序

1. 固定第一条组合：**Pi + 一个管理器 + Octarium**，只测试一个 provider/模式。
2. 明确配置写入者和回退，补首次运行/实际配置状态说明。
3. 完成真实任务与失败路径验收，产出兼容性记录和短教程。
4. 选第二个 Agent 实现真实 adapter，用两套驱动反推通用接口。
5. 再评估只读状态/用户确认导入；最后才考虑程序化深度管理。

这条路线保留未来多 Agent 方向，同时避免把 Octarium做成第三个 provider 配置管理器。最先要证明的仍是：组合后用户更容易完成任务，而不是只是多打开了一个窗口。
