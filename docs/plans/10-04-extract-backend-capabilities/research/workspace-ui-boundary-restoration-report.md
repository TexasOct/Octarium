# Workspace boundary restoration — phase record

## Latest authorized delivery: physical Workspace boundary, assembly deferred

本节覆盖上文旧排序与capacity判断。用户明确将真实生产装配后置；Parent已批准按职责保存暂未声明的原函数/测试。本批完成Workspace物理范围与正常依赖收窄，不声称App/B5完成。此前“预算2”仅来自响应生成剩余额度提示，不是上下文测量或provider/tool错误，不能作为已验证的容量阻塞。

Workspace现在仅9个源码文件：lib.rs、navigation.rs、dock.rs、dock/material.rs、dock/presentation.rs、registration.rs、registration/placeholder.rs、snapshot.rs、snapshot/tests.rs。已删除旧ui.rs模块入口及整个旧ui实现路径，没有新转发/NoOp入口或反向依赖。

正常本地依赖仅 minipi-ui/minipi-domain/minipi-i18n；外部仅gpui-kit/serde_json。Backend仅dev依赖，用于原snapshot验证断言；原资源/保存策略仍归Backend，未迁入Workspace。移除正常Sessions/API/Pi/Backend/markdown/base64/image/anyhow/serde/libc/alacritty/syntect依赖。Cargo metadata确认17成员，Desktop唯一默认成员；903个外部完整records逐项相等。执行前锁备份为/tmp/minipi-boundary-lock-before.toml，外部records为/tmp/minipi-boundary-external-records.json。

105个完整原源码文件按职责移到已有owner，全部仍未声明接入：AppUI59、FilesUI15、SettingsUI11、SubagentsUI7、SharedUI5、Syntax3、TerminalUI5。逐文件旧路径→新路径/hash/mode/字节数/未声明状态的权威明细已保存到项目内的 [迁移清单](./minipi-boundary-move-plan.json)，与原 `/tmp/minipi-boundary-move-plan.json` 字节相同。该清单包含所有原测试文件对应位置；每个目标与改前sha256逐项验证一致，共保留322处原测试属性，未改名/改断言/ignore。此为源码保持证据，不是可执行保持证据。

关键唯一协调归属：原AppView字段/构造保存在AppUI app/original_state.rs（未声明，不是第二个生产AppView）；原launch在startup/original_window.rs；shell/close在lifecycle/original_window_close.rs，persistence在persistence/original_capture.rs，background在background/original_poll.rs；workspace switch/residency/teardown按原相对职责落AppUI lifecycle/original_*；跨功能composition测试在AppUI composition_tests/。原特征实现保存在对应owner下的original_*文件，不为过编译加入Backend/Pi依赖。后续应逐函数适配并与现owner合并，不能永久保留未声明副本。原mixed Shell视觉/应用协调、旧注册/文件/恢复适配仍需进一步拆分，未声称它们已唯一实现。

35份Workspace语法资源/README/许可证已删除；与minipi-syntax/resources对应文件全部逐字节相等，后者实际bundled.rs仍正常引用唯一资源。逐文件旧路径→资源owner/hash/mode/字节数已保存到项目内的 [资源清单](./minipi-boundary-resource-map.json)，与原 `/tmp/minipi-boundary-resource-map.json` 字节相同。其中原Syntect bundled/parsing/registry源码保存在Syntax的original_*未声明文件，旧include路径需后续适配；不将其视为可编译实现。实际Syntax现有bundled资源引用保持。

为保留neutral Material生产使用，按此前已批准purewire常量例外将DOCK_STATE_VERSION原值1移到Domain layout，Backend原路径reexport，Workspace Material直接用Domain常量。没有业务限额、Schema、阶段deadline、ThinkingLevel或headless行为改动。Dock内部原测试的Material调用路径更新为当前真实crate::dock::material::material_area，断言不变。

本批精确验证：
- cargo check -p minipi-workspace-ui --all-targets --all-features --offline -j1：首次失败，测试子模块未限定material路径；原始失败保存在/tmp/minipi-boundary-narrow-check.log。随后修正为完整路径，未改断言。
- cargo check -p minipi-workspace-ui --all-targets --all-features --locked --offline -j1：PASS；/tmp/minipi-boundary-narrow-check-final.log。
- cargo clippy -p minipi-workspace-ui --all-targets --all-features --locked --offline -j1 -- -D warnings：PASS；/tmp/minipi-boundary-narrow-clippy.log。
- cargo test -p minipi-workspace-ui --all-features --locked --offline -j1 -- --test-threads=1：22 passed/0 failed/0 ignored（Dock9/nav2/registry-placeholder3/snapshot8），doc0；/tmp/minipi-boundary-narrow-tests.log。覆盖整个当前Workspace包，不仅dock::tests过滤。
- cargo test -p minipi-files-ui --all-features --locked --offline -j1 -- --test-threads=1：34 passed/0 failed/0 ignored，doc0；/tmp/minipi-boundary-files-save.log。包含rendered_save_shortcut_and_action_write_only_focused_canonical_buffer。
- cargo metadata --no-deps --format-version 1 --locked --offline：PASS；/tmp/minipi-boundary-metadata.json。
- Python逐文件校验：105文件目标sha256与原输入相同，旧路径不存在；903外部records相等；17成员/Desktop默认保持。

原始编译过的跨功能旧Workspace测试现已退出Workspace图。其原体完整迁移但暂未适配/运行；22项当前中性测试不能替代旧322项测试保持执行的证据。现有Files34仅证明原现owner运行，不证明所有旧Files函数等价。Desktop仍调用已无的workspace::app，生产启动/完整全仓编译不通；用户本批明确后置，不造兼容假入口、不声称应用通过。上文六项Root接线点全部是后续事项。

停止写入与Cargo：NOEDIT/NOGATE。本批Workspace物理边界达成；独有协调与原测试的真实接入、同owner原副本逐函数合并、Shell混合职责进一步拆分和应用装配仍未完成。

Parent已独立核对实际9文件目录、manifest生产依赖、105个迁移目标与35个资源目标的SHA256/模式/字节数及旧路径删除状态。105项均与wire迁移后的原生续跑检查点清单一致；较早的首批快照中7文件存在已发生的Shared codec路径/snapshot路径调整或格式变化，不混用这两个基线。当前保留的Dock9/nav2/registry-placeholder3测试名称与首批快照一致，Dock测试仅改Material函数路径，原断言未改。已有check/strict日志完成、Workspace22与Files34运行结果已读取；17成员/Desktop默认与903个完整外部锁记录相等已复核。未重跑这些未变验证，也未据此宣称暂未接入的原测试已执行。

## Capacity checkpoint on same-session continuation

本续跑没有修改源码、没有启动Cargo，没有重复上一批验证。平台当前明确把模型推理预算限制为2，无法在该容量内安全完成Root/Native原生命周期迁移；这是容量限制，不是产品阻塞或验收终态。当前141个AppUI/Desktop/Workspace源码完整字节与sha256/mode清单保存在 `/tmp/minipi-boundary-capacity-checkpoint-1792290794459944000/`，manifest.json逐文件列出。恢复时须对比当前字节，禁止覆盖后续用户变化。

精确下一编辑点：
1. `minipi-app-ui/src/client.rs` 的 SelectedFeatures/SelectedBinding：按已批准形状加入实际subscription保留和SelectedPresentation有限组合。当前construct_selected参数仅MaterialCallbacks/CatalogSink，没有navigation/CloseSink/placeholder配置。
2. `minipi-app-ui/src/app.rs` 的启动adoption中 `binding.construct_selected` 调用（约580行）：创建绑定原scope的导航/close回调，外层Window延期，先验证当前scope及原CloseRequest身份。必须实现实际消费者，不可空回调。root Render仍仅Shell，当前只监听OpenSettings；原导航/关闭状态机仍在旧Workspace。
3. `apps/minipi-desktop/src/composition/startup.rs` 的 NativeSelectedDescriptor：目前仅descriptor/factory能力，无SelectedBinding和RootStartupResources实现。用实际from_backend SessionsHandle、FilesSurface、neutral Dock/typed Navigator构造；Navigator须先订阅再转AnyView，subscription随SelectedFeatures保留。
4. `minipi-app-ui/src/selected_controls.rs:171` 与 startup_controls.rs:76 是实际trait测试实现，接口更新必须保持所有原断言、同资源指针检查、Material回调、catalog和Terminal重挂载断言。不要在Root实体借用中render。
5. Native Root资源retire与真实主动关闭是不同路径；原Workspace `ui/shell/close.rs`、`ui/workspace/switch*` 的完整函数尚未读完，需读完再搬。禁止为编译造NoOp retire或把writer outcome当physical join。
6. Desktop bootstrap仍调用不存在的workspace::app；仅最终真实Native→AppUI接线能闭环，不恢复旧转发。允许的中间ui::open_app仅为临时编译步骤，尚未实施。

Parent两次批准已在同会话工具回复中：SelectedPresentation有限形状与五个purewire迁移例外；没有待决请求，无需用户重授权。最终目标与原测试/资源/阶段deadline保护不变。此次snapshot文件已重新读取，未覆盖自动格式化修改。NOEDIT/NOGATE是容量checkpoint的写入/编译状态，不表示任务完成。

任务未完成；此文件记录已落地第一批，不能作为整个职责收敛验收。

当前真实入口：apps/minipi-desktop/src/composition/bootstrap.rs仍调用workspace::app::open_app，但本轮开始时Workspace lib.rs已经没有app导出。改前完整Workspace src在/tmp/minipi-boundary-before/workspace-src，Native capture在native-capture.rs，Backend dock在backend-dock.rs，Domain workspace在domain-workspace.rs。没有恢复或覆盖这一既有差异，没有stage/index操作。

已获Parent有限例外批准：五个纯wire值DockSnapshot/PanelSnapshot/PanelSnapshotInfo/SideDockSnapshot/DockSidePlacement及PanelSnapshot Default从Backend迁至Domain私有workspace/layout.rs，经workspace.rs精确导出，Backend原路径精确重导出。Python与改前捕获原始定义逐字节比较通过；serde属性、字段、variant、浮点、未知JSON未变，业务策略/WorkspaceSnapshot/校验/常量未迁。无headless UI依赖。

Workspace原ui/workspace/snapshot.rs移动为公开snapshot.rs，改用Domain wire类型；八个原测试完整移动至snapshot/tests.rs。旧Dock调用正常接口，encode_panel_state消费者直接调用Shared原接口。Native capture.rs删除双向重复转换实现，实际restore/capture调用Workspace转换。没有生产include或新mod.rs。

待迁归属：ui/app与launch及所有跨特征测试→AppUI；shell/background/close/persistence与workspace/residency/switch/teardown/restore/registration/session_commands/files协调→AppUI，具体权限与存储→Desktop；files实现→现有FilesUI；syntax core→现有Syntax，service/adapter→Shared；settings本地渲染→SettingsUI，global fanout→AppUI；terminal→TerminalUI，PTY→Desktop；subagents→SubagentsUI，placement→AppUI；shell视觉→ShellUI；workspace navigator/sidebar/Dock/neutral注册/placeholder/Material/布局→Workspace。尚未完整读完全部生产和测试函数，不声称完成调用/断言映射。

Parent批准下一步SelectedPresentation有限组合使用现有MaterialCallbacks、NavigationIntent sink、CloseSink、PlaceholderPresentation/labels，不复制DTO或策略。Native typed Navigator须在转AnyView前订阅，Root持有subscription；窗口延期与scope再次校验；CloseRequest保留原Arc并在canonical接受前/移除时双重校验；Deferred/Cancel不算接受。此接口尚未实现。原分阶段3s/5s/5s+2s/admission min与physical join要求保持。

已执行命令（当前项目，单Cargo owner）：
- cargo test -p minipi-domain --locked --offline -j1：31 pass，doc0；/tmp/minipi-boundary-domain.log。
- cargo test -p minipi-backend --lib --locked --offline -j1 workspaces::dock -- --test-threads=1：17 pass；/tmp/minipi-boundary-backend.log。
- cargo test -p minipi-workspace-ui --lib --locked --offline -j1 snapshot::tests -- --test-threads=1：8 pass；/tmp/minipi-boundary-snapshot.log。
- cargo test -p minipi-desktop --lib --locked --offline -j1 capture -- --test-threads=1：3 pass；/tmp/minipi-boundary-native.log。
- cargo clippy -p minipi-workspace-ui -p minipi-domain -p minipi-backend --all-targets --all-features --locked --offline -j1 -- -D warnings：PASS；/tmp/minipi-boundary-clippy.log。
- cargo check --workspace --all-targets --all-features --locked --offline -j1：FAIL，Desktop调用已无导出的workspace::app；/tmp/minipi-boundary-check.log。改前副本确认该不一致已存在，不宣称整体编译通过。
- cargo tree -p minipi-domain -e normal,build,dev --locked --offline 和对应minipi-backend：exit0；/tmp/minipi-boundary-{domain,backend}-tree.log。

所有原断言/ignore原因保持；这批无新增测试。尚未执行本轮normal Dock/nav/Save/registry、最终workspace check/strict。正常Workspace依赖尚未收敛，旧Root仍在物理源码中；实际生产入口与完整生命周期接线仍需继续。不得把本阶段当作完成报告。
