# store 拆解与模块自治存储（设计待审）

目标：store 只保留**基础能力**；每个业务模块自己管理自己的存储；UI 业务
封装回到对应 UI crate。同时收尾两件已排期的事：

1. session rename 命令构造迁入 `ui/sessions`；
3. 新建工作区流程迁入 `ui/sessions`（draft session）。

本文只做设计，不改代码。审阅通过后按阶段实施。

## 一、现状盘点

`crates/store` 目前混了三层职责：

| 层 | 内容 | 行数 | 问题 |
| --- | --- | --- | --- |
| 基础能力 | `persistence/private_blob.rs`、`private_directory.rs`、`file_operations.rs`、`draft_io.rs`、`split_store.rs`、`instrumentation.rs` | ~900 | 与业务类型同 crate，无法复用 |
| 后端域 | `workspaces/*`（registry、mount、switch、restore）、`files/*`（tree、resource、watch、service）、`persistence/state/backend_state.rs` | ~5.5k | 单体 `BackendStateV6` 一个文件承载 registry、session bindings、命名、导航等所有内容 |
| 客户端/UI 域 | `persistence/client_store.rs`、`state/client_state.rs`、`drafts.rs`、`preferences.rs`、`workspaces/layout.rs`、`workspaces/dock.rs` | ~1.2k | 桌面布局、dock 面板、草稿内容是 UI 领域，却被 service/backend 共享 crate 持有 |

耦合证据：client 直接引用的 store 符号里，`client_store`/`ClientStateV*`、
`workspaces::layout::*`、`persistence::DraftScope/SessionBinding` 都是 UI
语义；后端只真正需要 registry、session bindings 与文件操作。

## 二、目标分层

```
crates/store-base           仅基础能力，无业务类型
  Storage      命名空间 + 原子写 + 读
  Versioned    per-namespace 版本 + 迁移链
  Cas          compare-and-swap / 单写者锁
  Codec        JSON/二进制、未知字段保留
  PrivateDir   私有目录/权限

crates/store (backend)      只服务 daemon/service
  workspaces/registry.rs
  workspaces/session_bindings.rs
  workspaces/naming.rs
  files/operations.rs
  files/watch.rs

apps/octarium-client/src/persistence/   (client-local)
  layout/       桌面布局 DTO + codec
  dock/         面板 encode/decode
  drafts/       编辑器草稿
  preferences/  本地偏好

ui/files, ui/sessions      只导出“数据类型 + 规则的 codec 接口”，不碰 IO
```

依赖方向：`ui/*` → `store-base`（仅类型/纯规则）；client → `ui/*` +
`store-base`；daemon/service → `store` → `store-base`。禁止 `ui/*` 依赖
`store`（backend 域）或 client。

## 三、模块自治存储

每个模块一个命名空间、一个版本号、一把锁、一份文件：

```
<data>/store/
  registry/            registry.json (v1)          # workspace 注册表
  bindings/            session_bindings.json (v1)  # 会话绑定/配额
  naming/              workspace_naming.json (v1)  # 工作区命名
  files/               tree.json, watchers.json
  client-layout/       <backend>/<workspace>/layout.json
  client-drafts/       <backend>/<workspace>/drafts/<file>.json
  client-prefs/        prefs.json
```

规则：

- **版本独立**：每个命名空间自己的 `version` 与迁移函数；未知字段保留；
  降级读取遇到更高版本 → 只读并报告，不覆盖。
- **锁独立**：每命名空间单写者（文件锁或进程内 lease），跨模块写不共享一把
  全局锁；需要跨模块一致时用“权威 + 可重建缓存”而非跨文件事务。
- **权威定义**：registry 是 workspace 身份权威；bindings/naming 是附属但各自
  权威；layout/drafts 是可重建的 UI 状态，损坏时丢弃并记录诊断。
- **写放大**：只序列化脏模块；client 的逐帧状态用 debounce + 批量写；草稿按
  文件单写，避免整个桌面重写。
- **崩溃一致性**：tmp + fsync + rename；每次迁移先备份（`.v6.bak`），迁移失败
  保持旧文件与只读状态。
- **迁移**：一次性读取旧 `BackendStateV6` / `ClientStateV4`，按命名空间拆分写出，
  成功后写 `migrated` 标记；旧文件保留一个版本周期。

## 四、业务封装回归 UI crate

| 现状 | 迁入 | 形式 |
| --- | --- | --- |
| `workspaces/layout.rs`（DesktopLayout/FocusTarget） | `apps/octarium-client/src/persistence/layout` | DTO + codec；`ui/surface` 只提供 `FocusTarget` 语义接口 |
| `workspaces/dock.rs` 面板 encode/decode | client `persistence/dock` | `PanelSnapshot` 结构保留在 `octarium-domain`（wire 需要） |
| `client_store.rs` / `client_state.rs` | client `persistence` | 文件头 + 版本 + 迁移 |
| `drafts.rs` / `draft_io.rs` | `ui/files` 导出 `Draft` 类型与校验；client 负责 IO | UI 规则在 crate，IO 在 client |
| `preferences.rs` | `ui-settings` 导出偏好结构与迁移；client 写盘 | 同上 |
| `files` 业务封装 | `ui/files`（树规则/名称/类型）与 `store::files`（IO/watch）分离 | UI 不依赖 backend store |

## 五、阶段计划

- **S0 边界冻结**（0.5 天）：导出符号清单 + 消费者表；CI 禁止 `ui/* → store`。
- **S1 抽 `store-base`**：迁移 private_dir/blob、原子写、版本 codec、CAS、
  instrumentation；store 仅 re-export，行为不变；全量 store 测试。
- **S2 后端 state 分片**：`BackendStateV6` → registry/bindings/naming 三个命名
  空间，带 V6→V7 迁移与备份；写路径先双写（旧文件只读），验证后切换。
- **S3 client 域迁出**：layout/dock/client_store/client_state 移到 client；
  service 不引用这些符号（先用 `cargo tree` 验证）。
- **S4 UI 规则回归**：drafts/preferences 的 DTO + 校验迁入 `ui/files` /
  `ui-settings`；client 仅调用 codec。
- **S5 清理**：删除 store 的 UI re-export、`ClientStateV4` 兼容层；补迁移与
  崩溃恢复测试；更新 architecture 文档。

## 六、风险与验收

- **跨模块一致性**：session title + layout 需要同时更新时，以 registry 为准，
  layout 作为缓存可重建；禁止跨文件事务。
- **迁移窗口**：旧 client 读新目录时行为（忽略新目录、保留旧文件）；新 client
  首次启动迁移失败必须保留旧数据并可回退。
- **性能指标**：启动只打开需要的命名空间；单次 flush 字节数上限；草稿写不触发
  全量 layout 序列化。
- **验收**：每阶段 scoped `nextest`；S2 增加 V6→新格式往返 + 中断恢复测试；
  S3 用 `cargo tree -p octarium-service` 确认无 client 类型。

## 七、本次同时实施的两件事

### (1) session rename 命令构造迁入 `ui/sessions`

`RenameCapture::command(name) -> Result<Command, String>`：校验、`Command::RenameSession`
（后续方案 B 改为 `SetSessionTitle`）都在 `ui/sessions`；client 只调用并投递。
命令类型来自 `octarium-api`，UI crate 已依赖它，无需新增依赖。

### (3) 新建工作区流程迁入 `ui/sessions`

- `nsh/ui/pages/workspace_draft` 的 phase/校验/文案迁入
  `ui/sessions::draft`（`DraftPhase`、`can_submit`、copy）；client 保留模板、
  IPC 与焦点。
- `workspace_draft` 页面变成“渲染 + 端口注入”；`ui/sessions` 不依赖 client 类型。
- 验收：现有 draft 页面测试改为对 `ui/sessions::draft` 的规则测试 + client 渲染
  测试。

## 八、待你确认

1. `store-base` 是新 crate，还是 `store::base` 子模块？（我建议独立 crate，便于
   `ui/*` 只依赖基础类型）
2. client 持久化放 `apps/octarium-client/src/persistence/`，还是新建
   `crates/client-store`？（我建议先放 client 内，等第二个消费者出现再抽）
3. `octarium-domain` 的 `PanelSnapshot` 是否保留为 wire 类型、其 UI 语义移入
   client？（我建议保留 wire，UI 语义移出）
4. drafts 的权威在 client 还是 backend？（我建议 client：编辑器内容随窗口写，
   backend 只保存显式导出的文件）
