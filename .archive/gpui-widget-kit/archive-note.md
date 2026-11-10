# GPUI 控件包退役记录

2026-11-09，GPUI 渲染器移除时删除了 `octarium-component` 控件包，并把各 `ui-*`
视图移入对应 crate 的 `reference/`。本目录保留当时的契约与统计，仅作追溯。

| 文件 | 内容 |
| --- | --- |
| [ui-component-inventory.md](ui-component-inventory.md) | AST 静态统计的采用点、重复计数与 inline 提炼记录 |
| [ui-component-inventory.json](ui-component-inventory.json) | 同一轮的采集原始数据 |
| [component-foundations-contract.md](component-foundations-contract.md) | 已退役的共享控件接口与生产迁移契约 |
| [window-chrome.md](window-chrome.md) | GPUI 原生窗口选项、拖动区与 Shell header |
| [ui-module-guidelines-retired.md](ui-module-guidelines-retired.md) | Dock 外观、GPUI settings 窗口、session stream 呈现、Root overlay 0.7、typed observer 检查点、borrowed transcript reader、异步依赖转发、legacy Material 3 子代理行 |

`scripts/ui-component-inventory.mjs` 对当前源码已无输入；重新启用前不要把这里的内容当作现行清单。

现行契约在 [docs/spec/ui/](../../docs/spec/ui/README.md)：
[Modern visual](../../docs/spec/ui/ui-style-system.md)、
[Modern layout](../../docs/spec/ui/ui-layout-contract.md)、
[Modern controls](../../docs/spec/ui/ui-controls-contract.md)、
[module guidelines](../../docs/spec/ui/ui-module-guidelines.md)。
现行控件入口是 NSH adapter：`apps/octarium-client/src/nsh/ui/shell/style.rs`。
