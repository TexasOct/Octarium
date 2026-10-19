# C1 串行恢复安全 checkpoint

状态：按父级即时 steering 暂停。当前无 Cargo/rustc/runner 后台进程；没有启动后续命令。源码未回滚。本候选尚不能通过编译，不能集成或视为 C1 验收。

## 源码与精确基线

比较目标仅为 `/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/baseline`，不是 HEAD。产品变更 13 个文件；此 checkpoint 的两个 research 文件另计。精确 unified delta：`/tmp/minipi-c1-recovery/baseline-delta.patch`，SHA256 `56d00128a3ea4405230d0b8ceae7134f82776a204aabf1b7731d8e4089a94937`。每条 baseline/current 哈希、加删行数及命令启动快照均在 [JSON](c1-recovery-02-checkpoint.json)。未暂存任何本轮文件。

| 路径 | 本轮delta | 当前SHA256 |
| --- | --- | --- |
| `Cargo.lock` | +2 / -1 | `3c10cb1e296092d3f2d02d75f9d23b9962556765b60020e8252fd42b0f96177f` |
| `crates/minipi-app-ui/Cargo.toml` | +3 / -2 | `10f2a365351a56d21625cfd4f2445f8c6a48c50d3981faf483fbb518a332d605` |
| `crates/minipi-app-ui/src/app/terminals.rs` | +103 / -32 | `0a042edcc144feb2c79ed7c0daa6cef04a530bdc3bf50832f361c6e823c4a01d` |
| `crates/minipi-app-ui/src/app.rs` | +172 / -94 | `dbcc5740aad9fa6ed6e1eed5146c8e67385ad18ffb39dff24d38ce4c03b64c6a` |
| `crates/minipi-app-ui/src/client.rs` | +18 / -6 | `4f4c95118aeeb03cdf588fd0b6c71a5517c72340051f1d2f1419753b1c273e11` |
| `crates/minipi-app-ui/src/hosting/close.rs` | +244 / -0 | `7567a1ad137c1475da3d305909012b82752f60f4b1df8ed37eb8857d257310c2` |
| `crates/minipi-app-ui/src/hosting.rs` | +202 / -0 | `7d94a7b6bc875cca99cfd89c570ad3c54aa4c38942c7598b618aa933c1fb68fb` |
| `crates/minipi-app-ui/src/lib.rs` | +1 / -0 | `e629becbf3391c7138843b8b0bb96f28c068db624060210bbc3de633fc8da2e5` |
| `crates/minipi-app-ui/src/selected_controls.rs` | +836 / -68 | `3871425ff53f0e826dd127ac706323fe3ea7bff931fd4c8027d4a61d446d6dc2` |
| `crates/minipi-app-ui/src/startup_controls.rs` | +1 / -1 | `e1584004c8977fda92a33def59739eafec496b763871ae54f5c443a81dd544c0` |
| `crates/minipi-terminal-ui/src/lifecycle.rs` | +8 / -0 | `562ce5c692b6fe9f550a951a2d0d532b68863773c78c20bd586967340d68cd99` |
| `crates/minipi-ui-framework/src/dock.rs` | +23 / -0 | `57f85e06353762d965e06bb433559209b21ee1d41ab7a486c3c5d5e27eee8b7c` |
| `crates/minipi-ui-framework/src/panel.rs` | +16 / -2 | `3836cbf6b8bc3bd0a3250b5bfebf6095cd72e6edb306293f6bbbb290dc271bf7` |

## 已执行命令

所有 Cargo 使用唯一获准 target `/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target`。预热缓存只作缓存。日志明确重编译/Checking 本地 c1 App/Framework/Session/Terminal，非兄弟候选。

| 命令 | exit | 完整日志 |
| --- | --- | --- |
| `cargo check -p minipi-app-ui --all-targets --locked --offline -j1` | 101 | `/tmp/minipi-c1-recovery/check-01.log` |
| `cargo check -p minipi-app-ui --all-targets --locked --offline -j1` | 101 | `/tmp/minipi-c1-recovery/check-02.log` |
| `cargo test -p minipi-app-ui --lib --locked --offline -j1 -- --test-threads=1` | 101 | `/tmp/minipi-c1-recovery/app-tests-01.log` |
| `cargo test -p minipi-app-ui --lib --locked --offline -j1 -- --test-threads=1` | 101 | `/tmp/minipi-c1-recovery/app-tests-02.log` |

`app-tests-01`：8 个原有 App 测试 PASS，2 个新增 App integration FAIL。两个失败的直接原因：测试 Backend snapshot 未包含绑定 workspace，原 SessionsHandle 正确拒绝构造，root.selected 为空。已修复 fixture registry，但下一轮被 production locale 编译错误阻断，不能称新增测试 PASS。

`app-tests-02`：两处 `SettingsView::resolved_locale()` 编译失败。该方法仅在 settings crate 自身 cfg(test) 下存在，App 不能访问。暂停前未修复；这是本轮剩余阻塞，不能用历史 PASS 掩盖。

Standalone `rustfmt --edition 2024 --config skip_children=true` 已对改动Rust路径执行，解析成功；最新添加测试后只格式化该测试和 close.rs。未跑主动LSP。

## 已实现与未尽工作

- client::SelectedFeatures 的 dock 已直接为公共 DockHost；App/Terminal 不再调用 WorkspaceDockHandle，也没有 legacy host facade。
- 同一 SelectedFeatures 构造注册 Session/Terminal codec+Pending factories，队列保存原 RestoreRequest。初始 Terminal restore 和迟到 Session discovery 都 preflight 原 slot，通过 complete_restore 完成；新建前 has_target。
- App painted close queue 保存原 Host CloseRequest，Session 保存原 CloseIntentKey；等真实 owner 完成才 resolve。Terminal retains startup settlement guards、等待物理 cleanup；detached retirement 和 remount 同一 settling registration 的清理已写入，未验证。
- Session Cancel/Confirm 实际按钮、pending/producer-refuse/accepted、重复打开/关闭、Terminal stale completion/物理cleanup/detached-remount、同key新slot拒绝旧RestoreRequest和过时target无资源admission的 App 测试已经加入，尚未通过。
- 8 个原有 App tests 身份和关键断言保留。原 selected_material 测试迁移为公共 DockHost，保留资源/面板ID、草稿、焦点、late placement、原 admission error 和丢失UI后guard cleanup断言；旧Workspace slot查询仅在测试内改为检查capture，不增加产品 facade。原 Feature/Framework 测试未移除或弱化。
- 全量 Sessions 历史 69 失败仍 OPEN；本次没有全量重构或称其 green。Framework/Terminal/Session adapter 验证批次及本scope严格Clippy尚未执行。

## 后续 C2/C3 接口简报

```rust
pub struct MaterialCallbacks(pub Rc<dyn Fn(MaterialIntent, &mut Window, &mut App)>);
pub enum MaterialIntent { NewSession { target: NodeId }, NewTerminal { target: NodeId } }
SelectedFeatures::new(sessions: SessionsHandle, files: FilesSurface,
    navigator: AnyView, registry: PanelRegistry, callbacks: MaterialCallbacks,
    window: &mut Window, cx: &mut App) -> Result<SelectedFeatures, String>;
// pub sessions/files/dock: DockHost/navigator 保留；原owner由该struct统一持有。
SelectedFeatures::open_session(&mut self, id: &SessionId, target: Option<NodeId>,
    window: &mut Window, cx: &mut App) -> Result<bool, String>;
SelectedFeatures::set_locale(&mut self, locale: SupportedLocale, cx: &mut App);
```

SelectedBinding::construct_selected 其余参数保留，callbacks 类型改为 App client::MaterialCallbacks。调用方可在传入 registry 预注册 C3 codecs/factories；构造后用 `dock.restore(state, canonical_validate, window, cx)`，必须处理 RestoreReport。C1 内部 stores：restores Arc<Mutex<Vec<RestoreRequest>>>、close_requests 同型队列、exact registrations HashMap、session_closes Vec(original host request + intent)。未公开可变资源权威。

Framework 增加只读 `is_restore_current`、`can_complete_restore`（含pending close fence）、`is_close_current`、`is_mounted`；PanelRegistration 增加 same_instance 和 presentation（同一 retained presentation，用于locale refresh）；TerminalRegistry 仅新增 get 原面板查询。Window不在本轮改动内。

C3 的新feature close路由仍需自己实现；C1目前对非Session/Terminal live close明确Refused。C2仍需 concrete Desktop RootStartupResources/SelectedBinding 和原全局close provider。现有 App fixture 是唯一 SelectedBinding，不代表 native 接入。

## 下一步

等待父级安全替换workflow并原生续接后，先解决 cfg(test)-only locale access（可在授权范围内从已公开 preferences 恢复现有locale策略，或由实际owner提供窄production getter；不要直接复制兄弟未验收实现），再跑 App tests、修复具体失败、完成有界 Framework/Terminal/Session adapter 批次和严格Clippy。完成前每命令继续更新原JSON/日志/哈希。候选交付必须经过独立 C1 review。
