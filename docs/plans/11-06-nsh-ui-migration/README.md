# NSH 界面迁移与 Modern 响应式设计

状态：**当前**。整理日期：2026-11-13。
NSH 已接管默认 `octarium-ui` 入口，当前依赖为 workspace／lockfile 锁定的 NSH `0.5.0`。
完整任务闭环、Modern 原生对照和分平台验收仍未完成。

## 从哪里开始

| 要做什么 | 入口 | 负责什么 |
| --- | --- | --- |
| 看进展、阻塞和下一步 | [当前状态](current-status.md) | 汇总已实现范围、最近验证的边界和开放门禁，不累加历史 PASS 数字 |
| 领取页面／组件／交互任务 | [UI 开发清单](ui-development-backlog.md) | 稳定的 `UI-…` 编号、缺口、owner 和逐项验收；状态需对当前源码复核 |
| 判断阶段是否完成、是否可发布 | [实施与验收门禁](implement.md) | 阶段退出、响应式矩阵、性能和逐端发布标准；门禁唯一入口 |
| 对齐外观和响应式 | [Modern 设计规则](design.md) · [浏览器预览](../../previews/modern.html) | 视觉参考与共享 tokens，不新增业务能力或命令权限 |
| 继续 Wave 3–5 | [派发导航](dispatch/README.md) | 主题基础 → feature 切片 → 集成验证；旧任务底稿须重新绑定当前 owner |
| 找当前实现与适用契约 | [NSH README](../../../apps/octarium-client/src/nsh/README.md) · [UI 契约](../../spec/ui/README.md) · [代码索引](../../code-index/README.md) | 按任务定位实际模块和测试，不从旧计划推断当前 API |
| 查目标架构、旧交接或调查 | [设计提案](design/README.md) · [历史记录](history/README.md) · [研究记录](research/README.md) | 解释决策和当时证据，不直接认证当前构建 |

## 目录职责

```text
11-06-nsh-ui-migration/
├── README.md                    # 总入口与阅读路线
├── current-status.md            # 当前进展、验证边界、下一步
├── ui-development-backlog.md    # UI 任务清单
├── implement.md                 # 阶段与发布门禁
├── design.md                    # 当前 Modern 视觉与响应式规则
├── dispatch/                    # Wave 3–5 任务底稿及分项报告
├── design/                      # 架构、所有权和复用提案，含示意图
├── history/                     # 旧总览、逐轮记录、交接、Wave 1–2
└── research/                    # 有日期／版本边界的源码与可行性调查
```

## 范围与优先级

- 目标是一个 Rust-first NSH 产品，不维护可运行的 GPUI 回退产品；不恢复已移除的
  GPUI skills 或 `reference/`。历史材料仅用于核对待保留行为。
- 桌面保留本地工作能力；手机、平板与 Web 的远程连接、认证、凭据和发布能力分别验收，
  不从桌面窗口通过推导其他平台已完成。
- Modern 视觉参考是 [modern.html](../../previews/modern.html)，不是待提供的另一份设计。
  公共数值由 [`ui-theme::design`](../../../crates/ui/ui-theme/src/design.rs) 维护，feature 不另建调色板。
- 行为、身份、权限、原始回执与持久化遵守当前源码及有效契约，不能用预览脚本替代。
  文件模式按[文件呈现契约](../../spec/ui/file-presentation-contract.md)区分普通源码与文档预览；
  预览里的 Git、材质、字体或其他控件不自动授权新增产品能力。
- 当前布局、控件和样式规则从 [DESIGN.md](../../../DESIGN.md)、[UI 契约](../../spec/ui/README.md)
  与 [design.md](design.md) 进入。旧派发文档中的固定窗格、接口签名、版本和路径不是覆盖当前契约的理由。

## 更新方式

1. 开工先读当前状态和对应 `UI-…` 项，再定位 owner README／源码；只读相关契约。
2. 改任务状态时附实际源码基线、验证命令、平台和限制。某个历史快照的测试通过不等于当前 main 通过。
3. 当前结论更新 [current-status.md](current-status.md)；逐轮证据写入
   [集成推进记录](dispatch/reports/r-integration.md)或 [history/records.md](history/records.md)，不把长日志塞入导航。
4. 提案未签收前不写成现状；交接报告里的测试暂停、旧授权和旧 API 只按当时范围成立。
5. 浏览器、headless、编译、原生窗口、IME／辅助技术和发布验收分别记录。
   “完成”必须说明完成了哪一层，不能以文档整理或组件数量替代 [implement.md](implement.md) 的门禁。
