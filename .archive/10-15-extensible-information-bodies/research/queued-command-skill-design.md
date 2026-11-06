# Command / Skill 排队发送设计

归档状态：随 10-15 父任务按用户要求归档；[归档说明](../archive-note.md)保留未完成范围，不代表通用 command/skill 排队验收通过。

原稿状态：**新增需求与设计建议，尚未实施**。用户在 compact 标识设计中补充：command 和 skill 也应允许排队发送，方便连续操作。本稿与 [compact 标识](compaction-visual-design.md) 配套，不代表已修复队列或已授予任意扩展命令延迟执行能力。

## 1. 用户行为

用户可以在 Agent 工作时继续输入或选择 `/skill:<name>`、提示模板和支持延后执行的命令，然后排队。无需等待当前操作结束，也不需要手动把 skill 展开成正文。

- 补全列表选择只填入草稿，不立即执行、不自动排队。
- 无补全菜单时，Enter 与发送按钮走同一个提交路径；Shift+Enter 换行，IME 组词不提交。
- 空闲时沿用原有发送／命令行为。忙碌时，对可排队项显示“排队发送”，不要假装它立即开始执行。
- 排队消息默认采用非打断的后续执行语义；既有明确的优先处理动作仍可使用现有受控队列机制，不为 slash 输入偷偷提升优先级。
- 清楚保留原始调用，如 `/skill:gpui-kit 检查布局`、`/review 当前改动`；编辑取回原始调用，不把展开后的大段提示替换进草稿。
- 参数、换行、空白、附件及重复项各自保留。相同调用可以排两次，不能靠文本相同去重。

本稿不恢复常驻 Steer/Follow-up 开关，也不新增一组发送模式。保留一个清楚的排队入口，行为差异由真实类别与能力说明。

## 2. 不同类别的执行承诺

| 输入类别 | 设计行为 | 边界 |
| --- | --- | --- |
| 普通消息 | 使用现有队列 | 保留准确 slot、原文和附件 |
| Skill 调用 | 可排队发送，展示原始 `/skill:…` | 不在 UI 预展开，不解析文本猜身份 |
| Prompt 模板 | 可排队发送，展示原始 `/name …` | 展开内容由 Pi 源边界处理；需修复原始调用与实际投递的对应 |
| `/compact` | 可作为“等待执行的命令”排队，到已验证的安全边界执行 | 不是给模型的普通文本；不得在忙碌时绕过 compact admission，不能宣称当前已在压缩 |
| `/abort` | 保持立即停止 | 不排队；停止本来就是为了结束当前工作 |
| `/new`、`/clear` | 保持明确的新会话操作，不能当普通排队消息 | 延迟后会改变作用对象，必须另有清楚的会话范围与安全交接设计才可支持 |
| 扩展命令 | 仅在确认支持延后执行后提供排队 | Pi 可能在处理 prompt 时先执行命令；不能简单附上 streamingBehavior 就宣称已延后。能力不明时保留草稿并解释，不提前执行或静默降级 |

用户所说的 command 不是一种统一的“发给模型的文本”。界面可以提供统一入口，但 Backend 必须保留消息意图和控制操作的不同执行承诺。不能为了统一外观，把 `/compact`、扩展副作用或 `/new` 偷偷作为普通消息重放。

## 3. 与 compact 状态一起呈现

```text
◌  正在压缩上下文                         本轮累计 1h 17m 57s

待发送 2
1  技能  /skill:gpui-kit 检查布局           [编辑] [移除]
2  模板  /review 检查上述修改               [编辑] [移除]
   等待压缩结束

[输入内容……]                                  [排队发送] [停止]
```

数字和时长只是沿用截图的布局示意，不是新执行证据。

- 使用现有输入区上方有界队列卡片，不做新面板或常驻大 banner；多项继续内部滚动，输入框和停止按钮始终可达。
- “技能／模板／命令”用低强调文字或图标＋文字识别，不给每种类型上彩色 badge。长参数可截断预览，但完整原文可取回编辑。
- 本地已接纳、尚未投递期间标记为“等待发送／等待压缩结束”；只有取得对应 Pi 队列事实后才可叫“已排队”；开始消费后才称“执行中”。传输接纳不是执行完成。
- 手动 compact 会拒绝普通 prompt，因此此时必须由现有 Backend 调度所有权安全保留未发送意图，等真实结束与 admission 再发，不在 UI 定时重试。
- 自动 compact、手动 compact、设置同步／队列操作争用分别服从真实 admission；不把所有 Compacting 都假定为同一可投递状态。
- Stop 不把等待项算作已执行。按现有恢复规则把确认为未发送／取回的原文恢复；结果不明的已接受投递不自动重发。
- 若 compact 失败或退出，保留未发送意图并显示实际阻碍；未经确认不自动重新启动模型或丢掉队列。

## 4. 队列操作与身份

沿用已有 typed QueueItemId／完整 runtime lease／原始 request 与一次性 recovery 规则：

- **编辑**：取回指定原项及其附件到草稿，重新提交后获得新身份。
- **移除**：只取消指定尚可变项，不影响当前执行和其他相同文本项。
- **优先处理**：只在该项语义及生产者支持时提供；普通消息按现有 steering 边界处理，不能把控制命令强行改成 steer。
- 已开始、正在确认或结果不明的项目按事实禁用修改，不提供看似可用但无法兑现的操作。
- 普通消息、skill/template 可以共用现有队列投递；控制命令仍走原来的 typed command admission。若为等待命令扩展队列模型，放在现有 Backend 调度所有者内，不建立第二套 UI 执行队列。
- 无需为此任务写 Pi JSONL、创建通用插件执行框架或默认持久化待发送队列。应用重启后的恢复能力属于另行确认的范围。

## 5. 当前源码发现的缺口

1. Completion 已区分 `prompt/skill/extension`，但 public command 元数据还没有可靠的“可排队／延后执行”能力声明；不能根据名称推断。
2. Pi 能将 skill/template 展开后排队，但 Octarium 的原始文本与 Pi 队列展开文本比较可能失配。必须让原始 invocation 与实际投递建立源边界 correspondence，保护消费确认、inventory 校验、clear/replay、原文恢复和重复项身份。不使用相似度匹配，不从生成的长正文反推命令。
3. 本地 native command 拦截早于普通队列提交；不能仅解除 busy guard 就实现 `/compact` 的延迟执行。
4. 手动 compact 期间 `native_pending` 与普通发送 guard 需要配合 Backend 未发送意图调度；不能仅启用按钮或用 UI 重试掩盖拒绝。
5. 现有 Edit/Delete/Priority 是 correlated clear/replay，不是本地删除一张卡片。扩展 slash 支持不能绕过原有原始收据、lease、库存和未知结果处理。

后续实现边界：已交付 typed compact RPC、一个面板内存中的 pending intent 和独立 compact Stream item，见 [compact 交付](compaction-visual-design.md)。它们不是 Backend 通用调度队列，不持久化，也不证明本稿的 skill/template 展开对应、编辑/clear/replay、任意扩展命令能力及失败恢复已实施。下方顺序和原始缺口保持为未完成设计。

相关 owner：`panel/completion.rs`、`panel/native_commands.rs`、`panel/composer.rs`、`controller/authority.rs`、Backend `prompt.rs/queue_control.rs/native_commands.rs`、runtime host 的 pending prompt/queue 库存与 Pi 适配边界。行为契约参考 [queue control](../../../docs/spec/sessions/queue-control-contract.md)、[composer transitions](../../../docs/spec/sessions/session-composer-transitions-contract.md)。

## 6. 实施与验收顺序

1. 先修复 skill/prompt-template 的队列投递对应和原文恢复；复用现有 UI。
2. 支持手动 compact 期间安全保留未发送意图，明确等待态和失败恢复。
3. 增加 `/compact` 的延迟 typed command 语义；扩展命令须按可验证能力逐类支持，不宣称任意 slash 均可排队。
4. 再对原生 UI 做补全→Enter／发送→真实队列确认→编辑／移除→执行／恢复的集成验收。

必测：繁忙/空闲、手动/自动压缩、skill/template展开前后对应、参数与附件、两条相同调用、未知扩展、名称冲突、配置/目录变化、一次性消费、部分 replay 失败、未知 flight、Stop 与 compact 结束交错、会话切换和代际拒绝、IME 与补全优先、明暗/窄窗/放大字号。不是只验证卡片显示。

本轮只记录需求与设计；没有修改上述实现、运行生产者、发送命令或验收可排队能力。
