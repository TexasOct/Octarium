# R4b + R7 合并设计：身份开放与拖拽/放置能力

> 这是开放身份的候选方案，不是已实现的接口。现有标签行为统一注册，关闭策略使用具体类型，拖放准备使用内部回调；见[当前窗口契约](../architecture/window-and-events.md#通用行为契约与代码归属)。本文提出的开放身份、放置及持久化模型仍未落地。

R4b（拖拽/placement 去 variant）与 R7（删除封闭身份 enum）是同一问题的两面：
**身份一旦可扩展，行为就必须按 kind 注册**。本设计把两者合成一条路径。

## 一、目标形态

```
ResourceKey        kind id + 规范化 key 文本（已实现）
ResourcePayload    kind 私有的 owned 事实快照（Any）
ResourceBehaviors  按 kind 注册的能力集合
```

surface 只定义能力 trait；功能 crate 实现；client `nsh/window/kinds/` 是唯一
知道内置 kind 列表、payload 来源与注册顺序的组合根。

能力按行为拆分（不做单体 plugin trait）：

| 能力 | 用途 | 现状 |
| --- | --- | --- |
| `Tab` | 渲染 | 已注册（R2） |
| `Closeable` | 关闭同意 | 已注册（R1） |
| `CloseSummary` | 窗口关闭摘要 | 已注册（R1） |
| `RenameSource` | 改名入口 | 待做（R3） |
| `DragBehavior` | 是否可拖、拖拽捕获 | 本文 |
| `PlacementBehavior` | leaf 是否接受该 kind | 本文 |
| `ActivityBehavior` | 台账键与提醒 | R6 |
| `ResourceCodec` | 持久化 encode/decode | R5b |

## 二、拖拽/放置能力契约

```rust
// surface
pub trait DragBehavior {
    fn id(&self) -> &'static str;
    /// A drag may start for this item in this host state.
    fn can_drag(&self, item: &dyn Any, host: &dyn Any) -> bool;
    /// Capture the exact resource identity for the drop.
    fn capture(&self, item: &dyn Any, host: &dyn Any) -> Option<CapturedResource>;
}

pub trait PlacementBehavior {
    fn id(&self) -> &'static str;
    /// Which leaf kinds accept this item.
    fn accepts(&self, leaf: LeafKind, item: &dyn Any) -> bool;
}
```

`CapturedResource` 是 surface 结构：`{ key: ResourceKey, identity: Box<dyn Any> }`。
host 事实 owned，和 `TabHost`/`CloseHost` 一样跨 `Any` 边界。

## 三、身份表示（R7 分阶段，不一次替换 enum）

完全删除 `PaneItem` enum 会同时打破拖拽、持久化、布局、活动台账、菜单
（非测试约 130 处）。分三步：

### I1 身份收口（已完成）
- `PaneItem::kind()`、`identity()`、`resource_key()`。
- `ResourceKey` 用 kind + 规范文本；session key 用完整 `SessionKey` JSON。

### I2 行为外移
- `drag.rs`/`placement.rs` 中“按 kind 分支”的代码移入 `nsh/window/kinds/`：
  - `kinds::drag::can_drag(item, state)`
  - `kinds::drag::capture(item, state)`
  - `kinds::placement::accepts(leaf, item)`
- 调用点只按 `item.kind()` 或注册表查询；payload 提取留在 `kinds/` 内。
- 这一步不改变行为，只是把 match 集中到一个模块。

### I3 注册表
- `ResourceBehaviors` 持有每 kind 的 `DragBehavior`/`PlacementBehavior`；
  内置三种在组合根注册。
- 未注册 kind：不可拖、不可放置（合法退化，不 panic）。

### I4 结构替换
- `PaneItem` 变成 `{ key: ResourceKey, payload: ResourcePayload }`；
  `payload` 是 `Box<dyn Any>` 或按 kind 的 JSON。
- `ResourceIdentity` 同样收敛为 `{ workspace, key, facts }`。
- 所有 `PaneItem::Session(x)` 构造改为 `PaneItem::session(x)`，解构改为
  `item.as_session()`；编译错误会精确列出剩余调用点。

### I5 持久化
- 存 `ResourceKey`；`ResourceCodec` 按 kind encode/decode。
- 已知 kind 走现有 `WorkspacePanelPayload`；未知 kind 用已开放的
  `encode_open_panel` 写入，读取时丢弃并记录诊断（R5a 已完成）。

### I6 清理
- 删除 `PaneItem`/`ResourceIdentity` 的公开变体与 `enum`；
- CI 检查：非测试代码的 `PaneItem::`/`ResourceIdentity::` 只允许出现在
  `nsh/window/kinds/`。

## 四、为什么先 I2 再 I3

行为分支里大量是“用 payload 做别的事”（终端绑定迁移、session 选中回退、
文件未打开集合）。先集中到 `kinds/` 可以看清每个 kind 真正需要的 host 事实，
再定义注册表接口；反过来先定 trait 会产出带 client 类型的伪抽象。

## 五、验收

- I2：`cargo nextest run -p octarium-client --lib nsh::window::drag nsh::window::pane`；
  全量 client 窗口测试无变化。
- I3：注册表单元测试 + 未注册 kind 的退化用例。
- I4：编译驱动迁移，`cargo ck -p octarium-client`，窗口全量。
- I5：store/domain 往返、未知 kind 丢弃诊断。
- I6：耦合预算为 0（`kinds/` 与测试除外）。
