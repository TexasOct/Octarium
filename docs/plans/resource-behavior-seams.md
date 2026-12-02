# 资源行为提取与身份开放（重新审视）

> 这是早期方案。标签呈现、关闭与重命名的接入以[当前窗口契约](../architecture/window-and-events.md#通用行为契约与代码归属)为准；本文的分行为注册表与重命名 trait 方案不再适用。尚未确定的议题是是否开放资源身份及持久化编码。

客户端把"资源种类"和"行为"混在一起：enum 分支散落在窗口、投影、拖拽、
持久化与关闭里，功能 crate 的具体类型又出现在 policy、菜单与命名表单中。
本计划重新划定边界，按"最小行为 trait + 每行为注册表"推进，不定义完整插件。

## 一、现状审视（非测试文件）

| 耦合 | 位置 | 量级 |
| --- | --- | --- |
| `PaneItem` 分支 | `window/pane/projection.rs` 28、`window/persistence.rs` 27、`window/drag.rs` 16、`ui/shell/layout.rs` 7、`window/tab_activity.rs` 6、`closing/queue.rs`、`ui/dock/tabs/resource.rs` | 非测试约 130 处 |
| `ResourceIdentity` 分支 | `projection.rs` 22、`persistence.rs` 9、`pane/placement.rs` 9、`session/hosts.rs` 8、`closing.rs` 8 | 非测试约 80 处 |
| 功能 crate 类型 | `ui/shell/naming.rs` 14、`closing/policy.rs` 10、`ui/hosts/terminal.rs` 9、`files/create.rs` 8、`tabs/resource.rs` 7、`confirmation.rs` 7 | 非测试约 70 处 |

结论：关闭链路已基本收口（consent、summary 都走注册表），但"身份"本身仍是
封闭 enum，导致：

- 呈现（`TabRef`/`resource::tab`）仍按 variant 构造具体 tab；
- 拖拽、布局持久化、活动台账、placement 都直接 match variant；
- 新资源种类必须改窗口核心，而不是注册。

## 二、目标原则

1. **每个消费者只约束它需要的行为**：
   - 渲染只需要 `Tab`；
   - 关闭只需要 `Closeable`（`close_kind` + `active`）；
   - 改名只需要 `Renamable`；
   - 窗口摘要只需要 `CloseSummary`；
   - 拖拽需要 `ResourceKey` + 可比较身份；
   - 持久化需要 `encode`/`decode`。
2. **身份是 `kind id + 不透明 payload`**：注册表按 id 查能力，功能 crate 自行
   downcast 自己的身份类型。
3. **事实是值，规则在功能 crate**：跨边界传"owned 快照/事实"（`Any` 要求
   `'static`），不用借用宿主模型；是否运行、是否脏、文案、图标都由功能 crate 决定。
4. **组合根唯一**：`nsh/window/kinds/`（现 `closing/targets.rs` 演化）是唯一
   知道内置 kind 列表与事实来源的地方；policy、commands、drag、persistence 不得
   出现功能 crate 名称或 `PaneItem::` 分支。
5. **能力缺失 = 该行为不存在**，不 panic；注册按 id 幂等。

## 三、目标分层

```
surface                        功能 crate                       client 组合根
-------                        ---------                       -------------
Tab / Closeable / Renamable    SessionTab/FileTab/TerminalTab   kinds::* (facts + register)
CloseSummary (+count)          SUMMARY / CloseSnapshot            lifecycle: 注册一次
CloseKindSource                CLOSE_SOURCE / CloseHost           kinds::* 构造 owned host
TabKind (identity→Tab)         Kind (后续)                        tab registry 注入
ResourceKey (kind+key string)  encode/decode (后续)              persistence 调用注册表
```

注册表按行为拆分（不做单体 `Plugin`）：`TabKinds`、`CloseKindSources`、
`CloseGroups`，后续 `RenameSources`、`ResourceCodecs`、`DragSources`。
每个注册表只要求对应能力；组合使用处（如 context menu）同时查询多个注册表，
能力缺失时只少一个菜单项。

## 四、改造顺序（每步可独立验证）

### R1 关闭链路零 variant
- `policy.rs` 已只用 `state.close_targets.requirement(...)` 与 pane 快照；
  确认文件中不再出现 `PaneItem::` / 功能 crate 名称。
- 把 `closing/targets.rs` 迁到 `nsh/window/kinds/close.rs`，命名上明确"组合根"。
- 验收：`cargo nextest run -p octarium-client --lib nsh::window::closing`。

### R2 呈现链路注册表化
- `TabKind` 已就位（`surface/window/tab.rs`）。把 `SessionTab`/`FileTab` 的
  借用事实改为 owned 输入（session: 合并标题 + 状态；file: `FileTabLabel`；
  terminal: 自有 `TabProjection`），`TabKind::tab` 返回 `Box<dyn Tab>`。
- 删除 `tabs/resource.rs` 的 `TabRef` 与 `resource::tab` 的 variant 构造，
  `tabs/dispatch.rs` 改为注册表查询。
- 验收：client dock 46 + activity/marks 相关用例；ui-sessions/files/terminal 全量。

### R3 改名能力注册
- surface 增加 `RenameSource { id, target(identity, host) -> Option<RenameTarget> }`；
  sessions/files 注册，terminal 不注册。
- `commands.rs` 删除 `Target { session, identity, terminal }` 中的种类判断；
  菜单项来自 `rename` 注册表命中与否。
- 验收：naming 21 + dock 菜单用例。

### R4 拖拽与 placement 去 variant
- 定义 `ResourceKey { kind: &'static str, key: String }`（无损、可比较、可持久化）；
  `PaneItem` 只保留 `key()` 与 `payload(&dyn Any)`。
- `drag.rs`、`placement.rs` 的 match 改为按 `kind` 查注册表；比较用 `ResourceKey`。
- 验收：`nsh::window::drag`、`window::pane`、`window::tests`。

### R5 持久化解码走注册表
- `persistence.rs` 存 `Vec<ResourceKey>`，加载时按 `kind` 调 `Codec::decode`，
  未知 kind 丢弃并记录一条诊断（不阻断窗口恢复）。
- 验收：`home` 重启恢复用例、`persistence` 全量。

### R6 活动台账
- `tab_activity.rs` 的 kind 分支改为 `Activity` 能力（或在 `Tab` 上增加可选
  `activity()`），台账只存 `ResourceKey → Outcome`。
- 验收：`nsh::window::tab_activity` 与 dock 徽标用例。

### R7 删除封闭 enum
- `PaneItem`/`ResourceIdentity` 收敛为 `kind + payload` 结构；非测试代码中
  `PaneItem::`/`ResourceIdentity::` 归零。
- 增加 CI 检查：`rg "PaneItem::|ResourceIdentity::" apps/octarium-client/src --glob '!**/tests*'`
  只允许出现在 `nsh/window/kinds/`。

## 五、不变式

1. surface 不出现 `octarium-api`/`octarium-domain` 之外的资源语义；不出现窗口或主题类型。
2. 功能 crate 不依赖 client；host 事实以其自有类型定义。
3. 注册表按行为拆分；`dyn` 只出现在注册表返回的能力对象与 `CloseTarget` 擦除点。
4. 每新增一种资源：实现所需能力 + 在组合根注册；其它文件零改动。
5. 能力缺失是合法状态（不 panic），菜单/摘要/拖拽相应退化。

## 六、验证与度量

- 每阶段跑该阶段 scoped nextest + 相关功能 crate 全量。
- 耦合预算：非测试 `PaneItem::` 分支数、功能 crate 名称出现数，逐阶段下降；
  R7 结束时应为 0（`kinds/` 与测试除外）。
