# 中性 seam 设计：ui-sessions host trait 与 startup 接缝

状态：**设计草案（2026-11-09）**。结论基于 `reference/` 里的实测源码，不含实施。
对应 [records.md](records.md) P6 节最后列出的两处"需要设计决定"的项。

## 1. 结论

两项都可以做，成本比听起来小，因为它们**不是**整块 GPUI 代码：

| 项 | 现状 | 要动的量 | 判断 |
| --- | --- | --- | --- |
| `ui-sessions` 回填 | 12 个子模块已泛型于 `AppContext`，控制器真正的宿主需求只有 5 类调用 | 新增 3 个 trait + 替换 9 处 `Entity<>` / 13 处 `cx.notify()` | 可做；产出是 ~2,000 行控制器测试不再依赖 GPUI |
| `client_startup` 恢复 | 测试本身 **0 处 gpui**；客户端 `workspaces/` **1,491 行 0 处 gpui** | 依赖闭包约 3.5k 行，gpui 引用只集中在 4 个文件的 32 处 | 可做；产出是启动/恢复回归能跑 |
| `client_ui` 恢复 | 需要真实 GPUI 窗口 | — | **不做**。它是 GPUI 专属的窗口测试，NSH 需要自己的等价物，不要为它保留一个 GPUI 引擎 |

## 2. ui-sessions host trait

### 2.1 实测耦合面

`reference/controller.rs` + `controller/*.rs` 合计 3,000+ 行里的宿主调用：

| 宿主需求 | 次数 | 说明 |
| --- | --- | --- |
| `cx.notify()` | 13 | 视图重绘通知 |
| `cx.new(\|cx\| …)` | 2 | 创建 `SessionResource` 与 `SessionPanel`（`controller/opening.rs:71,78`） |
| `Entity<SessionResource>` | 9 | 资源句柄字段/参数/返回值 |
| `Entity<SessionPanel>` | 5 | `OwnedSession.panel`、`resource(id)`/`panel(id)`/`panels()` |
| `panel.update(cx, \|panel, cx\| …)` | 全部面板操作 | 见下一行 |
| 面板端口方法 | 5 | `show_command_failure`、`prepare_queue_restoration`、`set_queue_cards`、`set_locale`、`finish_queue_action` |
| `cx.add_window_view(…)` | 1 | **只在** `controller/tests.rs` 的测试 harness 里 |
| `window.*` | 0 | 控制器聚合内无窗口操作（`opening.rs` 只把 `Window` 透传给 `cx.new`） |

关键点：签名已经是 `fn foo<C: AppContext>(&mut self, cx: &mut C)`。也就是说耦合的是
**一个 trait**，不是 GPUI 运行时；替换对象是我们自己的同名小 trait，而不是重写逻辑。

### 2.2 目标形态（静态派发，运行期零抽象）

原则：seam 只做**编译期**替换。`SessionController` 泛型于宿主 trait，具体实现单态化后
与手写调用等价；不用 `dyn`、不装箱、不在每次 notify/面板命令上做分配或引用计数。

新增 `crates/ui-sessions/src/host.rs`（中立）：

```rust
/// 宿主最小能力。关联类型而非 `Box<dyn …>`：实现只有一个，单态化后内联。
pub trait SessionHost {
    type Resource: SessionResourceHandle;
    type Panel: SessionPanelPort;

    fn notify(&self);
    /// 泛型闭包参数：单态化，不分配。
    fn create_resource(&self, init: impl FnOnce(&mut SessionResource)) -> Self::Resource;
    fn create_panel(&self, init: impl FnOnce(&mut Self::Panel)) -> Self::Panel;
}

/// 资源句柄。`Copy` 是硬要求：句柄本身应当是一条指针或一个索引，
/// clone/传参不产生堆分配，也不增加引用计数（GPUI `Entity<T>` 本就是 `Copy`）。
pub trait SessionResourceHandle: Copy {
    fn read<R>(&self, f: impl FnOnce(&SessionResource) -> R) -> R;
    fn update<R>(&self, f: impl FnOnce(&mut SessionResource) -> R) -> R;
}

/// 面板端口：对应现有 5 个方法。同样泛型参数、`Copy` 句柄、无 `Vec` 之外的额外分配。
pub trait SessionPanelPort: Copy {
    fn show_command_failure(&self, message: &str);
    fn prepare_queue_restoration(&self);
    fn set_queue_cards(&self, cards: Vec<QueueCard>);
    fn set_locale(&self, locale: &SupportedLocale);
    fn finish_queue_action(&self, outcome: QueueActionOutcome);
}
```

约定与后果：

- 三个 trait 都**不是** object-safe（泛型方法 / `Copy` 句柄）。这是有意的：它从语言层面
  禁止把 seam 变成运行期插件层，也保证没有 vtable 调用。
- `OwnedSession` 的字段从 `Entity<SessionResource>` / `Entity<SessionPanel>` 换成
  `H::Resource` / `H::Panel`；两者都是 `Copy`，现有"先 clone 句柄、稍后使用"的写法零成本保留。
- `cx.notify()` → `self.host.notify()`：`notify` 在实现里是 `#[inline]` 的单行转发，
  单态化后与直接调用等价。
- 借用关系不变：`update` 拿 `&mut` 就地改，不做整份 clone、不做双缓冲。

### 2.3 迁移步骤（每步都保持可编译）

> 2026-11-09 实施记录：第 1 步已完成（`host.rs` + 27 项测试）。第 2 步的一次
> 脚本化尝试把 193 个错误降到 43 个后，因跨文件正则误伤类型语法而**回退**；
> 教训与逐文件顺序见 [records.md](records.md) 的"第 2 步尝试与回退"一节。


1. **引入 trait 与新模块**：只加 `host.rs`，未接任何调用点；补 1 个纯测试
   （`RecordingHost` 记录 notify 次数）。此步不改行为。
2. **把 `resource.rs` 与 `input_policy.rs` 的读写面挂到 `SessionResourceHandle`**：
   `resource.rs` 已是纯数据，只需让 `update` 语义在 trait 侧表达；`OwnedSession` 字段类型切换。
3. **面板端口化**：`controller/{projection,drafts,queue,lifecycle}.rs` 里的 5 个面板方法改为
   调 `H::Panel`；`panel.update(cx, …)` 全部删除。
4. **控制器泛型化**：`SessionController` → `SessionController<H: SessionHost>`；
   13 处 `cx.notify()` 换 `host.notify()`；`opening.rs` 的 `cx.new` 换
   `host.create_resource/create_panel`。
5. **中立测试宿主**：`TestHost`（`ResourceHandle`/`Panel` 用 `Rc<RefCell<…>>` 实现），
   把 `controller/tests.rs`（492 行）与各子模块测试的 `VisualTestContext` 换掉。
   这一步是收益点：测试从"必须有 GPUI"变成"纯 Rust 断言"。
6. **GPUI 适配器**（留在 `reference/`）：一个 `impl SessionHost for GpuiHost`，
   用 `Entity`/`AppContext` 实现两个端口；等 NSH 的会话面板就绪时再决定是否保留。

### 2.4 验证与退出条件

- 每步 `cargo ck -p octarium-ui-sessions` + `cargo nextest run -p octarium-ui-sessions --lib`。
- 第 5 步后应看到测试数从当前 **24** 增长到 24 + 控制器/子模块测试（估计 +120 项以上）；
  测试不得依赖 `gpui_kit`。
- 退出条件：`ui-sessions` 的 `Cargo.toml` 里没有 `gpui-kit`，`src/` 里没有 `Entity`/`AppContext`
  字样，`controller/` 12 个子模块全部编译。

### 2.5 风险与回退

- 最大风险是第 4 步把"借用/通知顺序"改错：现有代码依赖 `cx.notify()` 在更新之后，
  迁移时保持"改完再 notify"的先后关系，并用 `RecordingHost` 断言通知次数（而非时机）。
- 回退点：第 1–2 步纯增量；第 4 步集中在 `controller.rs`，可用单文件回退。
- 明确不承诺：面板的**渲染语义**（滚动位置、焦点）不在本轮范围，端口只传命令。

## 3. startup 接缝中立化（client_startup）

### 3.1 实测依赖闭包

`tests/reference/client_startup.rs`（524 行）：**0 处 gpui**。它只用
`octarium_client::{ClientControl, startup::RemoteStartup}`、
`octarium_ui_app::{client::*, ports::StartupPort}`、`octarium_store::persistence::*`。

要恢复它，需要把下面这些移回 `src/`：

| 文件 / 目录 | 行数 | gpui 引用 | 说明 |
| --- | --- | --- | --- |
| `apps/octarium-client/reference/app/startup.rs` | 475 | **2**（`BackgroundExecutor` 两处字段） | 实现 `StartupView`/`ClientWriteEvents`/`WorkspaceCaptureWriter`/`ClientPreferencesWriter`/`SessionRegistration` |
| `apps/octarium-client/reference/app/startup/remote.rs` | 390 | **0** | `RemoteStartup: StartupPort` |
| `apps/octarium-client/reference/workspaces/` | 1,491 | **0** | workspace acquire token/句柄 |
| `apps/octarium-client/reference/app/persistence.rs` | 96 | **0** | 偏好写入 |
| `crates/ui-app/reference/client.rs` | 503 | 10 | 9 个中立 trait + 12 个中立结构；gpui 集中在 dock 捕获与 sink |
| `crates/ui-app/reference/persistence.rs` + `persistence/` | 365 | 10 | close-writer 退休（用 `BackgroundExecutor`） |
| `crates/ui-app/reference/hosting.rs` | 434 | 10 | `SelectedFeatures` 等组合值 |

合计约 **3.8k 行、32 处 gpui 引用**，且这 32 处只属于三类形状。

### 3.2 三类替换

1. **`gpui_kit::BackgroundExecutor` → 中立 spawner**（10 处）
   ```rust
   /// 交出一个后台任务。泛型参数，不做每任务一次装箱；
   /// 需要装箱的只有"真正跨线程投递"的实现内部。
   pub trait BackgroundTasks: Copy {
       fn spawn<J: FnOnce() + Send + 'static>(&self, job: J);
   }
   /// 无框架默认实现：把 job 内联投递到线程池；不引入中间任务对象。
   #[derive(Clone, Copy)]
   pub struct ThreadTasks;
   ```
   `retire_until(executor, deadline)` → `retire_until(tasks, deadline)`。
   GPUI 侧用一个 `#[inline]` shim 实现（`executor.spawn(async move { job() }).detach()`），
   留在 `reference/`，不影响最终产物的开销。

2. **`DockAreaState` → `DockSnapshot`**（1 处）
   `WorkspaceLayoutCapture.dock` 改为 `octarium_domain::workspace::DockSnapshot`——中立类型
   已经存在；`dock_from_gpui` 转换本来就在 `ui-framework/reference/snapshot.rs`，属于渲染适配层。

3. **`MaterialIntent` 的 dock 目标与 `Window`/`App` sink → 拆到 `client/gpui.rs`**（约 20 处）
   `MaterialIntent::{NewSession,NewTerminal,NewTerminalPane…}` 的 `NodeId`、`MaterialIntentSink`、
   `CatalogSink`、带 `window`/`cx` 的那个函数整体搬进 `client/gpui.rs`（reference-only）。
   中立核心保留 9 个 trait 与 12 个值类型，`StartupView` 本来就中立。

### 3.3 迁移步骤

1. 在 `ui-app` 里加 `client.rs`（中立核心）+ `client/gpui.rs`（搬走的 dock/sink），
   `lib.rs` 重新声明 `pub mod client;` 与 `pub mod persistence;`。
2. `persistence` 换成 `BackgroundTasks`；`ui-app` 去掉 gpui 依赖（`Cargo.toml` 只剩 domain/api/store 等）。
3. 客户端 `app/startup*.rs`、`workspaces/`、`app/persistence.rs` 移回 `src/`：
   `executor: gpui_kit::BackgroundExecutor` → `tasks: impl BackgroundTasks`（两处）。
4. `tests/reference/client_startup.rs` 移回 `tests/`，加显式 `[[test]]` 条目。
5. 跑 `python3 scripts/test_client_daemon.py --test client_startup`（其 4 项：
   项目校验走 daemon 权威、无 writer 时恢复偏好、客户端移除 flush 引用、失败启动保留原文档）。

### 3.4 验证与退出条件

- `cargo test -p octarium-client-daemon-tests --test client_startup` 4 项通过（经 runner 注入 daemon）。
- `ui-app` 的 `Cargo.toml` 无 `gpui-kit`；`client.rs` 内无 `gpui` 字样。
- `cargo clippy --workspace --all-targets --all-features -- -D warnings` 保持 0 error。

### 3.5 `client_ui` 的处理

`tests/reference/client_ui.rs` 需要真实 `gpui` 窗口与真实控件，**不中立化**。
它是 GPUI 专属验收；NSH 需要自己的等价物（真实窗口 + 软键盘 + 焦点），属于 P1/P6 的
原生验收项，而不是本轮清理目标。保留在 `tests/reference/` 并在此文档登记为"已被 NSH 原生
验收取代，待新验收落地后删除"。

## 4. 零开销约束（适用于两处 seam）

交付目标是 NSH 客户端，seam 必须在最终产物里**编译成与手写等效的代码**。据此定四条硬约束：

1. **静态派发**：控制器与启动路径都泛型于 trait；禁止 `dyn SessionHost`/`dyn SessionPanelPort`
   /`Box<dyn FnOnce>` 出现在每次 tick、每次通知、每次面板命令上。唯一的例外是参考实现里
   需要跨线程投递的任务体（`BackgroundTasks::spawn` 的实现内部可以装箱）。
2. **句柄 `Copy`**：`SessionResourceHandle`/`SessionPanelPort` 必须是 `Copy`。GPUI 的
   `Entity<T>` 满足；中立测试宿主用 `u32` arena 索引满足；这样"取句柄→传参→调用"都是寄存器操作，
   没有 `Rc` 计数、没有堆分配。
3. **就地更新，不复制状态**：`update` 拿 `&mut`；禁止为了"中立"而先 clone 一份 `SessionResource`
   或把面板数据序列化后再交给渲染器。`set_queue_cards` 之类的整块数据用 move 传参。
4. **可验证，而不是只写在文档里**：
   - 迁移第 5 步的中立测试宿主加一个**计数分配器**测试：跑一次控制器 tick（含 notify 与一次
     面板命令）断言分配次数为 0（或与迁移前基线相同），把"零开销"变成可回归的断言。
   - 用 `cargo asm -p octarium-ui-sessions --lib 'session_controller::tick'`（或等价
     `--emit=llvm-ir` 检查）确认 notify/面板命令处没有间接调用（`call *`）。
   - 这两项进 [implement.md](implement.md) 的 P6 验收项，而不是只做一次人工检查。

## 5. 建议顺序与工作量

| 顺序 | 项 | 预计改动量 | 收益 |
| --- | --- | --- | --- |
| 1 | `ui-sessions` 第 1–3 步（trait + 句柄 + 面板端口） | +250 行 trait，改 5 个文件 | 结构就位，行为不变 |
| 2 | `ui-sessions` 第 4–5 步（泛型化 + 中立测试宿主） | 改 13 个文件，测试 +120 项 | **最大的测试回收**，且未来 NSH 面板可直接接 |
| 3 | `startup` 接缝三类替换（3.2） | 改 10 个文件，+2 个小 trait | `ui-app` 去 gpui |
| 4 | 回填客户端 `startup`/`workspaces` 并恢复 `client_startup` | 移回 ~3.8k 行 | 启动/恢复回归恢复 |

## 6. 本轮明确不做

- 不恢复 `client_ui`（GPUI 窗口测试，由 NSH 原生验收取代）。
- 不为 `ui-sessions` 的面板写任何渲染实现；端口只表达命令。
- 不在本轮把 `ui-sessions` 的 `handle`/`host`/`draft_image` 中立化（它们各自还需要一次评估）。
- 不改动 `octarium-domain::workspace::DockSnapshot` 的既有契约。
