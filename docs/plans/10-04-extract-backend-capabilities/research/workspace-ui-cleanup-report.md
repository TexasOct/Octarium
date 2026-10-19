# Workspace UI cleanup

本轮仅完成小范围转发收拢，不声称完成全包冗余审计。

实际改动：src/app.rs 直接重导出 crate::ui::open_app，删除 src/app/bootstrap.rs 单调用包装与私有模块声明。Desktop apps/minipi-desktop/src/composition/bootstrap.rs:7 实际使用此公开入口；ui.rs 仍重导出 launch::open_app，真实设置初始化、Files快捷键、AppView/Root创建和窗口关闭处理保持原样。

改前真实字节与HEAD差异保存于 /tmp/minipi-workspace-cleanup-before/ 的 app.rs、bootstrap.rs、input.diff。仅改上述两个源码文件，无测试、断言、ignore、资源、依赖、其他包修改。未stage/commit/push，已有659条staged路径，noStagedFiles=false。

保留活跃旧实现：files/editor/resource.rs仍消费旧syntax的EditorSyntax/ResourceRegistry；ui/app.rs仍创建旧SyntaxSettings；workspace/navigator.rs:444仍调用本地项目验证。旧ui/app/open_app实际生产路径不能删除。Dock select、terminal_slots、opaque accepted-close、Material/nav与placeholder身份未改。

验证均在当前项目串行执行：
- cargo check -p minipi-workspace-ui --all-targets --locked --offline -j1：exit0，/tmp/minipi-workspace-cleanup-check.log。
- cargo clippy -p minipi-workspace-ui --all-targets --locked --offline -j1 -- -D warnings：exit0，/tmp/minipi-workspace-cleanup-clippy.log。
- cargo test -p minipi-workspace-ui --lib --locked --offline -j1 dock::tests -- --test-threads=1：13 passed，0 failed，/tmp/minipi-workspace-cleanup-dock.log。不是全部normal Dock测试。
- cargo test -p minipi-workspace-ui --lib --locked --offline -j1 navigation::tests -- --test-threads=1：2 passed，0 failed，/tmp/minipi-workspace-cleanup-nav.log。
- rustfmt --check --edition 2024 crates/minipi-workspace-ui/src/app.rs：exit0。

未执行Save/registry专门测试或整个legacy套件。原测试全部保持。本轮未完整阅读所有拆分生产/测试源码及追踪全部17包动态注册，因此全面冗余清理仍未完成。其余旧实现需先完成App Root实际生产接线和原持久化、关闭、资源身份验证再逐模块退休；不可仅凭旧目录名称删除。

NOEDIT/NOGATE：已停止源码写入与Cargo，Parent可继续App Root装配。残留风险：全包审计、Save/registry运行验证和完整生产启动行为验证未完成；当前改动仅获编译、严格Clippy及上述有限测试支持。
