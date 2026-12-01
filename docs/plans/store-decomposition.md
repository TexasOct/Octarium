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
crates/store                单 crate，内部分层
  base/       仅基础能力，无业务类型
    Storage      命名空间 + 原子写 + 读
    Versioned    per-namespace 版本 + 迁移链
    Cas          compare-and-swap / 单写者锁
    Codec        JSON/二进制、未知字段保留
    PrivateDir   私有目录/权限
  其余模块     backend 域，只服务 daemon/service
  workspaces/registry.rs
  workspaces/session_bindings.rs
  workspaces/naming.rs
  files/operations.rs
  files/watch.rs

apps/octarium-client/src/persistence/   (client-local, IO only)
  layout/       调用 ui/surface 的布局类型做落盘
  dock/         调用 ui/surface 的面板 encode/decode
  drafts/       调用 ui/sessions 的草稿类型（按 session 归属）
  preferences/  调用 ui-settings 的偏好类型

ui/files, ui/sessions      拥有各自数据类型、校验，并可直接调用 store::base 管理落盘
```

依赖方向：`ui/*` 依赖自己的类型、`octarium-domain` 以及 `octarium-store`（主要是
`persistence::base` 等基础存储原语/按自身数据直接调用 store）；client 依赖
`ui/*` + `store::base`；daemon/service 依赖 `store`（含 `base`）。`crates/store`
本身不反向依赖或承载 UI 业务类型。

## 三、模块自治存储

每个模块一个命名空间、一个版本号、一把锁、一份文件：

```
<data>/store/
  registry/            registry.json (v1)          # workspace 注册表
  bindings/            session_bindings.json (v1)  # 会话绑定/配额
  naming/              workspace_naming.json (v1)  # 工作区命名
  files/               tree.json, watchers.json
  client-layout/       <backend>/<workspace>/layout.json
  client-drafts/       <backend>/<workspace>/<session>/<file>.json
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
| `drafts.rs` / `draft_io.rs` | `ui/sessions` 导出草稿类型与校验（按 session 归属）；client 负责 IO | 草稿不再属于 workspace |
| `preferences.rs` | `ui-settings` 导出偏好结构与迁移；client 写盘 | 同上 |
| `files` 业务封装 | `ui/files`（树规则/名称/类型）与 `store::files`（IO/watch）分离 | UI 不依赖 backend store |

## 五、阶段计划

- **S0 边界冻结**（0.5 天）：导出符号清单 + 消费者表；禁止 `store` 反向承载 UI 业务语义，`ui/*` 允许按需直接调用 `store`（优先 `persistence::base`）。
- **S1 分出 `store::base`**：迁移 private_dir/blob、原子写、版本 codec、CAS、
  instrumentation 到子模块，old 路径 re-export；行为不变；全量 store 测试。
  - 已建立 `persistence::base` 门面（private dir/blob、原子写、锁函数）；
    后续把文件逐个 `git mv` 进 `persistence/base/`。
  - 审计结论：`SessionDraftStore` 已存在且按 `SessionKey` 存放 composer 草稿；
    `FileDraft`（编辑器文件草稿）仍是 workspace 作用域，是 #4 需要改为
    session 归属的部分。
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

## 八、存储后端选型：JSON 文件 vs SQLite

### 现状负载

| 数据 | 体量 | 写入频率 | 访问方式 |
| --- | --- | --- | --- |
| registry / bindings / naming | < 100 KB | 低（工作区操作） | 启动读全部 |
| 桌面布局（每 workspace） | < 100 KB | 中（拖拽、开关 tab，可 debounce） | 启动按需读 |
| 草稿（每文件） | 单文件几 KB–几 MB | 高（编辑中节流写） | 打开文件时读一份 |
| 偏好 | < 10 KB | 低 | 启动读 |

特点：无 join/范围查询，无多进程共享（client 单实例；daemon 数据目录独立），
需要可回退、可诊断、跨平台。

### 对比

| 维度 | JSON + 原子 rename（现状） | SQLite（rusqlite bundled） | 纯 Rust KV（redb/sled） |
| --- | --- | --- | --- |
| 崩溃一致性 | 单文件原子，跨文件无事务 | 单库 ACID/WAL | ACID（redb） |
| 写放大 | 每个模块整文件重写 | 只写脏页 | 只写脏页 |
| 大量小对象（草稿） | 文件数多、启动遍历慢 | 表 + 索引，按需读 | KV 前缀扫描 |
| 可诊断/可手工修复 | 高（文本） | 低（二进制，需工具） | 低 |
| 依赖与构建 | 零 | 原生库（bundled 可接受） | 无 |
| 迁移 | 手写版本 + 字段保留 | `user_version` + 事务 | 手写 |
| 并发写 | 需自行加锁 | WAL + busy_timeout | 单写者 |
| 生态稳定性 | — | 高 | 中（格式/版本风险） |

### 判断

- **registry / bindings / naming / 布局 / 偏好**：继续 JSON 文件更合适。
  体量小、写入低频、需要人工诊断与备份；SQLite 带来的 ACID 收益不足以抵消
  二进制格式与迁移成本。
- **草稿**：是唯一规模与写入频率都明显更高的数据。如果实际用户有数百个草稿
  文件或单文件频繁写，SQLite（或 redb）能显著降低写放大与启动遍历成本。
- **按模块自治**：若采用 SQLite，应**每模块一个库**（`client-drafts.db`、
  `client-layout.db`），而不是一个大库；这保持“模块自己管理存储”，也避免
  跨模块 schema 耦合。不要做单库多表 + 全局迁移。

### 其他候选（SQLite 之外）

| 方案 | 适配度 | 风险 |
| --- | --- | --- |
| **redb**（纯 Rust，copy-on-write B+tree，ACID，KV） | 高：草稿是精确 key 的 get/put/delete，无需 SQL | 文件格式在 3.0 已换代（2→3 需 `upgrade()`）；官方只承诺“合理努力”提供升级路径；版本升级需锁版本并写迁移 |
| **heed / LMDB**（mmap B+tree） | 读性能最好 | C 依赖、mmap 增长与文件预分配、Windows 语义差异；对几 MB 草稿属过度设计 |
| **fjall**（LSM） | 写吞吐高 | 生态较新，LSM  compaction 对小型数据无收益 |
| **sled** | 不推荐 | 长期 beta，文件格式曾明确不稳定 |
| **自定义 append-only log + 周期快照** | 写放大最低 | 需要自己实现 recovery/compaction，正确性成本高 |
| **每草稿一个原子 JSON 文件（现状）** | 实际已按 key 粒度写，不存在“整库重写” | 文件数多时启动遍历与 inode 压力 |

### 建议路线

1. S2/S3 仍用 JSON + 原子写（模块自治、可诊断、迁移简单）；
2. 给草稿加**测量**：草稿文件数、单次 flush 字节、打开工作区耗时；
3. 达到阈值（例如 >200 个草稿文件或启动遍历 >50ms）时，把草稿模块单独切到
   SQLite（`client-drafts.db`，表 `draft(file_key TEXT PRIMARY KEY, body BLOB,
   generation, updated_at)`），其余模块不动；
4. 达到阈值时在 **SQLite 与 redb** 之间做一次小型 spike（各写 1k 草稿的
   open/put/get/close 与崩溃恢复），按结果选型：
   - 草稿是用户数据、需要成熟恢复工具与长期格式稳定 → **SQLite**（rusqlite
     bundled）；
   - 更看重纯 Rust、无 C 工具链、依赖体积 → **redb**（锁 major 版本，写迁移）。
   当前倾向：**SQLite 作为默认备选**，redb 作为通过 spike 后的轻量备选。
5. 切换只发生在 `persistence/drafts` 一个模块内，接口不变，便于回退。

这样既满足“模块自治存储”，又避免为了低价值数据引入全局数据库。

## 九、已确认的决策

1. **单个 `crates/store`**；`store::base` 作为内部子模块，不再新 crate。
2. client 持久化放 `apps/octarium-client/src/persistence/`；其中**领域类型与
   规则回到对应 crate 并由其内部直接调用**：
   - 布局/面板语义 → `ui/surface`；
   - 草稿 → `ui/sessions`；
   - 偏好 → `ui-settings`；
   client 的 persistence 只负责命名空间、原子写与迁移。
3. `octarium-domain::PanelSnapshot` 保留为 wire 类型，UI 语义移入 client/UI crate。
4. **草稿归属 session，不再与 workspace 绑定**：
   - 存储 key 为 `(backend, workspace, session, file)`；
   - 类型、校验、序列化由 `ui/sessions` 提供；
   - 旧 workspace 草稿迁移策略：优先归入该 workspace 最近活动的 session；
     无法归属的草稿保留只读一个版本周期并记录诊断，不做静默删除。
5. **settings 保持单 JSON**：继续以单文件 JSON 形式存放用户偏好（方便用户直接查看与手工编辑），不拆分为多文件或二进制库。
