# Git 仓库引导与工作树入口

[设计](design.md) · [实施与门禁](implement.md) · [证据](records.md)

**状态：P0、P1 已实施；P2 已实施创建部分（`feat/git-worktree-onboarding` 分支），
"打开为工作区"与 P3 未实施。原生验收未做。**

已落地：presence 模型（`GitRepositoryState`/`GitProbe`/`GitTool`）、wire schema 28、
daemon 缺席即载荷与源失效、面板引导态、`Init`/`Commit`/`SetIdentity`、首提交卡片。
未落地：`AddRemote`、`SetIdentity` 之外的 P3 收尾、工作树卡片与"打开为工作区"。

## 要解决什么

在不是 Git 仓库的项目文件夹里打开 Git 面板，会弹全局错误：

```
no supported Git worktree at workspace root: fatal: not a git repository
(or any of the parent directories): .git
```

这是常态被当成故障。目标是把"没有仓库"变成可解释、可操作的状态：面板就地引导
`创建仓库 → 首次提交 →（可选）remote →（可选）工作树`，并把"打开为工作区"
接上现有注册流程。

## 结论（三条决定其余细节）

1. **缺席是值，失败是错误**。新增 `GitRepositoryState`/`GitProbe`，探测本身不因"没有 `.git`"失败，面板因此有东西可渲染，而不是只有一段字符串。
2. **新增能力只到必要处**：`Init`、`Commit`、`AddRemote`、`SetIdentity`。不引入 push/pull/fetch、不写全局配置、不做强制操作。
3. **只有用户动作失败才 toast**。后台刷新失败留在面板内，带重试。

## 需要一起改的原因

单一层修不好：错误文本由 `crates/git` 产生，被 daemon 的观察源缓存
（`apps/octarium-daemon/src/backend/git/overview.rs:143`），经流降级成 `Resync`
丢掉错误码，最后由 `ui/files/src/view/git.rs:134` 送进窗口 toast。同时应用里没有任何
创建仓库的 mutation——即使面板想引导也无处可调。四层缺一不可。

## 里程碑

| 阶段 | 内容 | 用户可见结果 |
| --- | --- | --- |
| P0 | 状态模型、探测、缺席载荷、面板分支、toast 收口 | ✅ 不再报错，看到引导说明 |
| P1 | `Init`、`Commit`、身份本地写入、引导前三步 | ✅ 空文件夹在面板内变成可用仓库 |
| P2 | 工作树引导 + "打开为工作区" | 卡片已可创建（自动推导同级目录与新分支）；一键打开待做 |
| P3 | `AddRemote`、`SetIdentity`、诊断详情面 | 引导闭环 |
| P4 | 文档同步与全库验证 | 契约一致 |

## 未决点（评审时确认）

见[设计 §11](design.md#11-风险与待确认)。最关键的三条：

- wire schema 27 → 28 必须 client/daemon 成对升级，没有兼容窗口，建议只在 P0 做一次。
- `ui/files/src/view/git/tests/authority.rs:71` 现有断言"该文本应进入 toast"，本计划有意推翻它。
- 无提交的仓库能否创建工作树在不同 Git 版本行为不同；建议统一步骤顺序（先提交），而不是靠版本判断。
