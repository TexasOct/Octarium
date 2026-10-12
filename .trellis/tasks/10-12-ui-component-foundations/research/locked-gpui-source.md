# Locked GPUI source and staged fixture references

The working root declares `gpui-kit = "0.7.0"` in workspace dependencies. The UI member inherits it and pins its test-support dependency to `=0.7.0`. No dependency upgrade or manifest change is required. The package-doc lookup's missing-direct-dependency warning was caused by workspace lookup and is contradicted by these manifests.

Installed source root: `/Users/texas/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/`.

| Concern | Installed file |
| --- | --- |
| Kit facade | `gpui-kit-0.7.0/src/lib.rs` |
| Virtual test helpers | `gpui-kit-0.7.0/src/test.rs` |
| Base tabs | `gpui-base-0.7.0/src/tabs.rs` |
| Base popover | `gpui-base-0.7.0/src/popover.rs` |
| Component buttons | `gpui-component-0.7.0/src/button/button.rs` |
| Component popover | `gpui-component-0.7.0/src/popover.rs` |
| Size trait | `gpui-component-0.7.0/src/sizing.rs` |
| ElementSnapshot / observation | `gpui-base-0.7.0/src/test_support.rs`, `src/observe.rs` |
| Core window and frame APIs | `gpui-pre-0.3.7/src/window.rs` |

Read the exact implementation needed before using its builders. Base Tab/Tabs retain collection semantics; component Button/Popover retain Kit interaction. Avoid wildcard imports in tests because the reexported `test` macro can shadow Rust's built-in attribute.

Use `crate::ui::test_support::app::init_themed_app`, `#[gpui_kit::test]`, and the returned VisualTestContext. Component fixtures mount stock Root when needed and paint handlers before sending actual virtual input. Existing examples live in `ui/workspace/dock/skin/tests.rs`, `ui/subagents/tests.rs`, and `ui/terminal/tests.rs`.

Existing behavior references for later migration include `workspace/subagents/tests.rs::shared_files_sidebar_switches_sources_without_recreating_either_view`, `panel/tests/settings.rs::pointer_search_keyboard_confirm_escape_preserve_draft`, `panel/attachments/tests.rs::user_gallery_tiles_take_the_accepted_height_and_step`, the extension request tests, and the composer slot/refusal tests. This stage leaves those consumers and tests unchanged.
