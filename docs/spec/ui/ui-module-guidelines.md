# UI module guidelines

[UI contracts](README.md) · [Visual](ui-style-system.md) · [Layout](ui-layout-contract.md) · [Controls](ui-controls-contract.md) · [NSH implementation](../../../apps/octarium-client/src/nsh/README.md)

当前 UI 是 `apps/octarium-client/src/nsh/` 里的 NSH 实现。它渲染已类型化的状态并派发命令；
它不拥有协议解码、执行裁决、持久化 schema 或设计取值。

## 谁拥有什么

| 关注点 | Owner |
| --- | --- |
| 设计取值（角色、字号、间距、圆角、断点） | [`crates/ui-theme/src/design.rs`](../../../crates/ui-theme/src/design.rs) |
| 共享控件配方与主题映射 | [`nsh/ui/shell/style.rs`](../../../apps/octarium-client/src/nsh/ui/shell/style.rs) |
| 响应式几何与面板预算 | [`nsh/ui/shell/layout.rs`](../../../apps/octarium-client/src/nsh/ui/shell/layout.rs) |
| 原生材质与降级 | [`nsh/ui/shell/material.rs`](../../../apps/octarium-client/src/nsh/ui/shell/material.rs) |
| 客户端协调（连接、草稿、队列、权限、偏好、检查） | `nsh/controller/` |
| 视图状态与原生呈现 | `nsh/ui/`、`nsh/model.rs` |
| 协议、执行、快照、持久化 | 对应 headless crate（`pi`、`service`、`sessions`、`store`、`domain`） |

模块级的完整树见 [NSH README](../../../apps/octarium-client/src/nsh/README.md#ownership-and-source-map)；
包级所有权见[目录结构](../architecture/directory-structure.md)与[代码索引](../../code-index/core/README.md)。
本页不复制那份清单。

## 模块职责与依赖方向

- `nsh.rs` 是入口、CLI 和原生组件注册；`nsh/model.rs` 是不可变视图投影。
- `nsh/controller/` 是**客户端协调**，不是 daemon 执行，也不是视图控制器。
  它不持有原生控件或响应式信号。每个子模块对应一个 drain：连接、草稿、编辑器、
  队列、权限、偏好、session 与 child inspection。
- `nsh/ui/` 拥有原生呈现和视图状态，调用既有 worker，不接管连接、草稿持久化或命令策略。
  `shell/` 只负责布局、样式、材质和导航绑定。
- 未迁移的功能在 `nsh/ui/` 里是空声明；其 GPUI 实现在对应 crate 的 `reference/`，
  是行为迁移输入，不是可运行的备选产品。

依赖从 `ui` 指向 `controller`、`model` 和既有 headless 契约，反向不成立。
跨 seam 用窄方法、回调或 sink trait，不靠放宽字段可见性。

## 可见性

子模块默认私有。只有真实兄弟或 crate 级调用者才加 `pub(super)`／`pub(crate)`。
不把嵌套 UI 路径当公开 API 暴露，除非它是带真实调用方的共享能力。
字段保持私有，用窄访问器或分组状态契约做跨 feature 协调；
子模块里定义的方法被父模块调用时需要显式受限可见性。
不为掩盖错误边界而加转发方法。

## 文件内聚与命名

Use `snake_case` Rust module names that describe the responsibility, such as `chrome`, `sidebar`, and `composer`. Keep related types, impl blocks, direct helpers, and behavior tests together. Split when a file mixes independent responsibilities or when a cohesive area needs separate tests, not at an arbitrary line count. Facade modules such as `controller.rs` may coordinate submodules and expose a small internal API; they should not become a second implementation dumping ground.

## 测试位置

Test placement for new and relocated tests follows
[Test organization](../engineering/testing-guidelines.md): unit tests are external child
modules beside their owning implementation, package integration targets stay at
`tests/<contract>.rs`, and helpers sit at the reuse scope that needs them. Keep
app lifecycle, persistence ordering, workspace switching, native close, and
cross-feature interaction tests at the shell/app composition boundary; keep each
feature's public contract with that feature crate.

The sole `include!` exception remains the exact member-relative
`/tests/fixtures/session_performance_fixture.rs` expression, included under an
explicit `#[cfg(test)]` performance module in
`crates/ui-sessions/src/controller/tests.rs` and read from
`crates/ui-sessions/tests/fixtures/session_performance_fixture.rs`. It shares a
pre-existing measurement fixture with that controller harness; it is not a
production module or arbitrary test shard, and
[Test organization](../engineering/testing-guidelines.md) records it as the only named
exception. `crates/ui-framework/tests/ui_architecture.rs` scans all UI source
files and permits only that exact expression and test scope. Its lexical checks
do not substitute for Rust name resolution or native interaction tests. Cross-package
test configuration and deferred rename compatibility follow
[Directory Structure](../architecture/directory-structure.md).

Follow the acceptance evidence rules in
[Quality guidelines](../engineering/quality-guidelines.md): avoid `use super::*` under
widget-kit wildcard imports when Rust's `#[test]` could be shadowed; honor
render/paint frame boundaries; scope shell selectors by named product region;
drive background tasks to an observable result with bounded waits. Preserve
assertions when moving tests. Control state coverage is owned by the
[controls contract](ui-controls-contract.md).

## 禁止模式

- Reintroducing a catch-all UI facade crate, or a `theme`/`components` re-export
  shim, instead of depending on the owning crate.
- Adding a second palette, breakpoint table or control recipe outside the
  [visual](ui-style-system.md), [layout](ui-layout-contract.md) and
  [controls](ui-controls-contract.md) owners.
- Making broad fields or nested modules public to bypass an unclear boundary.
- Importing raw Pi protocol or JSON decoding into presentation modules.
- Moving file containment, workspace identity, persistence schema, or theme ownership into UI modules.
- Adding a shared component after seeing only one call site.
- Creating cyclic dependencies between `ui`, `controller`, `model` and the
  migrating feature modules.
- Moving tests without preserving their existing behavior assertions.
- Mixing structural extraction with user-visible behavior changes unless the behavior change is separately specified and tested.
- Replacing Rust submodules with `include!` fragments to make files appear smaller while sharing the same implementation scope.
- Leaving private-method forwarding failures, unresolved module declarations, or placeholder bodies between reported milestones.
- Changing the approved tree in documentation to match an incomplete implementation.
