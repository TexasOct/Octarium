# C1 source-review P1 定向返工候选 04

P1源码修复与3个真实App回归的测试代码已完成，**当前为未编译、未执行测试的返工候选**，等待原reviewer复审与父级安排有界动态验证。本轮没有Cargo、构建或active LSP；C3仍是唯一Cargo owner，随后C4接续，到达动态边界即交付，没有等待或推断租约可用。

本轮仅处理[独立review P1](/Users/texas/.pi/agent/sessions/--Users-texas-Workspace-minipi-ui--/subagent-artifacts/outputs/86e36cc9-af56-4ff9-aecd-67590dca7d0e/reviews/c1-source.md)。恢复前14个产品文件均与03候选SHA256一致；没有重写既有候选、读取兄弟实现、修改主worktree/C2/C3/C4、commit、push或暂存。本轮相对03仅4个Rust文件，+414/-2；累计相对原冻结baseline仍14个产品文件，+2250/-218。

## 修复行为与authority

- `hosting/close.rs`检查原 `resolve_close` 的实际返回值。原Session owner确认原CloseIntentKey已completed后，若旧HostCloseRequest失效而**原exact registration**仍mounted，使用公共 `DockHost::request_close(&original_registration)`取得当前精确请求，并以同一原owner已完成的authority完成展示移除。没有重新发Session commit，也没有按SessionId取得新资源的关闭许可。
- 移除后再次检查真实host状态；exact registration仍retained/mounted时保留原SessionClose和App registration继续重试。只有原实例已离开host才清理与原registration `same_instance` 的App映射并丢跟踪；相同PanelKey的不同registration不会被删。
- `hosting.rs`给原SessionClose增加内部 `completed` latch。观察到原owner accepted后保留这项事实直到exact host移除成功，避免重试依赖controller有限完成历史。保留原request、intent、registration，无新owner/资源副本。
- `dock.rs`只新增只读 `DockHost::is_retained(&PanelRegistration) -> bool`，通过registry内原Arc指针判定exact身份，区分“已移除/已替换”和“仍detached保留”；不增加资源权限，不更改close协议或placement。Terminal分支原样保留。

完成分支以host最终状态决定丢弃跟踪，第二次resolve的返回值也不能单独替代状态证明。若其他exact close request仍占用协议，保留原owner完成记录，待可移除后收敛。

## 新增回归（仅代码，未执行）

- `session_commit_settlement_retires_exact_registration_after_omit_and_remount`
- `session_commit_settlement_preserves_different_registration_with_same_key`
- `session_commit_settlement_keeps_tracking_until_exact_host_removal_succeeds`

全部经既有 `mounted_app` /真实 `AppView`、`SessionsHandle`、`ClosingBackend`的painted Close/Confirm准入，持有原 `CommitSessionClose` receipt。未新增假controller或将测试改为产品helper镜像：

1. 保存布局→省略Session（断言原HostCloseRequest被prune但原resource仍在）→恢复保存布局→`open_session`复选同一registration→完成原receipt。末端断言Session resource/panel消失、live页消失、Framework registry与App registration移除、原pending记录/close队列为空。
2. 同样持有原pending commit并省略Session；先由**原SessionsHandle.try_drain**结算原receipt，确认原资源消失后才合法retire其detached registration，再由原owner实际 `open_retained` 创建不同resource/panel、公共adapter创建不同registration，挂入同key替代并更新App映射。App随后观察旧completion；断言新resource实体/草稿/panel、Framework live页/registry和App exact映射均保留，旧pending记录收敛。测试中显式安装替代registration用于模拟这一交错，未把旧receipt改写成新意图，也未声称 `open_session` 自行完成替代构造。
3. 省略后经 `open_session` 挂回原exact实例；另一个真实host close request阻挡当前移除。原receipt完成后的第一轮必须保留completed latch、原SessionClose及App映射；取消阻挡host request后下一轮实际移除原实例，并断言所有跟踪收敛。

03候选 `selected_controls.rs` 原1733行整个内容仍是当前文件的逐字节前缀，所以原4个新增测试及其中原测试断言未动。`startup_controls.rs`未改。源级复核：8个原App测试身份仍在；Framework/Terminal/Sessions列出的73个原测试文件仍与baseline逐字节一致。保存测试不等于它们已通过执行。

## 精确候选身份与manifest说明修正

四个本轮变动文件的03/04 SHA256：

| 路径 | 03 | 04 |
| --- | --- | --- |
| `crates/minipi-app-ui/src/hosting.rs` | `7b38064d4f3f45604aa91bd63b66b408c51ac22a8a17fa33039ba298855654cb` | `5282a58ca409a48f9eca30b3c78d961cb3802954e9b9054d437a13451b269226` |
| `crates/minipi-app-ui/src/hosting/close.rs` | `5564d59e708e32dc4f476377a53f9aff05caafddedd04f5212e2b13a65bef980` | `64f98c3c8061677f62f9684f6bbac0fc8180ff20bc55e991ef8b7dec898ebc85` |
| `crates/minipi-app-ui/src/selected_controls.rs` | `b4f81002580a64ecfd74729c5436966c47ae61ad6cfbd06541c53a6fd2bdd28e` | `c39dde6f18b57f935fd061b2a106381d0743e33778de74a5574032e89e156acd` |
| `crates/minipi-ui-framework/src/dock.rs` | `57f85e06353762d965e06bb433559209b21ee1d41ab7a486c3c5d5e27eee8b7c` | `b01a5540e5e12cd498bbdab4711977c438de2916b3095e11d3fef284323a1bad` |

- 03→04定向patch：`/tmp/minipi-c1-rework-04/reviewed-03-to-rework-04.patch`，SHA256 **`56de4613a8c61ccded3b902d8ba51d162e93b1560b5425711fd05f3407ef195c`**；完整patch内容同时嵌入durable JSON的 `reviewed03ToRework04Patch`，便于跨运行恢复。
- 04相对冻结baseline的14文件完整patch：`/tmp/minipi-c1-rework-04/baseline-delta.patch`，SHA256 **`b1c169f45c8ffcbfb88370ebc3c931f9097a00c01595ed13fcb4591b05412bcc`**。
- 04 canonical产品manifest SHA256：**`6588014ecfbce438d16d75cb401bde13cf2a60e68aafe584768daf16f46f9b70`**。14项baseline/current SHA256及各文件增删见[durable JSON](/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1/docs/plans/10-18-ui-host-panel-core/research/c1-review-rework-04-checkpoint.json)；standalone静态命令、source hashes和patch也另存在 `/tmp/minipi-c1-rework-04/`。

**canonical定义**：将14个产品文件的完整相对POSIX路径按UTF-8字节升序排列；每项拼接 `UTF8(path) + NUL + ASCII(lowercase SHA256 hex) + LF`；对全部拼接字节做SHA256。不包括绝对路径、JSON标点、header或checkpoint文档。本轮manifest数组也按此顺序。

03旧文档“按排序”描述错误：旧 **`aa109872be3c8cd5ddbc04590f84caeb4b1ec6ad8bfe5b081e80cedf6ffab092`** 是原receipt**清单顺序**；同一03源码采用上述canonical顺序确认为 **`966dfc005ba0bb85f2474e52e55ce6aade67133c5a7b43b3210179f6e37e5701`**。未改写旧摘要、checkpoint、receipt或旧失败日志；新说明纠正顺序定义，源码身份没有因这项文字修正改变。

## 实际验证证据

本轮执行并保留原输出到 `/tmp/minipi-c1-rework-04/static-checks.json` 与durable JSON：

- `rustfmt --edition 2024 --check --config skip_children=true` 覆盖本轮4个Rust文件，**exit0**。
- 本轮4文件 `git diff --no-index --check`（03冻结前镜像→04），均**无whitespace诊断**；实际exit1表示文件内容不同，原exit原样记录。
- `git diff --cached --quiet` **exit0**，无暂存文件。
- 人工检查本轮实际delta，确认只改P1相关收尾、identity查询及回归代码；原close/restore owner链、Terminal收尾和既有测试前缀保留。

上述只证明格式、差异与源级约束，**不证明Rust类型检查或行为PASS**。旧四次Cargo命令的exit101及其失败记录仍在 `/tmp/minipi-c1-recovery/`；旧8个原App测试曾PASS不能映射为本候选PASS。此次没有新增动态失败，也没有动态成功。

## 交接与未执行命令

父级需先安排原source-reviewer复审本04源码，再由持有新租约的owner验证，不能以此开发者报告关闭REWORK。cwd为 `/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1`。下列为供父级安排的待执行命令，**本轮全部未运行**；前一条只过滤新增P1三项，后续完整App批次保留原8+4及其他既有测试。是否运行其余批次由父级结合最新有效证据安排，不授予本子会话资源：

```sh
CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo test -p minipi-app-ui --lib --locked --offline -j1 session_commit_settlement_ -- --test-threads=1
CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo test -p minipi-app-ui --lib --locked --offline -j1 -- --test-threads=1
CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo test -p minipi-ui-framework -p minipi-terminal-ui --all-targets --locked --offline -j1 -- --test-threads=1
CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo test -p minipi-sessions-ui --lib host:: --locked --offline -j1 -- --test-threads=1
CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo clippy -p minipi-app-ui -p minipi-ui-framework -p minipi-terminal-ui -p minipi-sessions-ui --all-targets --all-features --locked --offline -j1 -- -D warnings
```

动态失败只针对具体失败修复并刷新manifest，不将格式检查或旧缓存替代编译。C2 concrete Desktop/composition、C3其他feature close路由、native系统locale/OS chrome/真实PTY和provider cleanup、全量Sessions历史失败仍维持原交付边界，未由本P1批次宣称完成。

持久checkpoint：[Markdown](/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1/docs/plans/10-18-ui-host-panel-core/research/c1-review-rework-04-checkpoint.md) / [JSON](/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1/docs/plans/10-18-ui-host-panel-core/research/c1-review-rework-04-checkpoint.json)。旧02/03文档和失败记录保留。

```acceptance-report
{
  "criteriaSatisfied": [
    {
      "id": "criterion-1",
      "status": "satisfied",
      "evidence": "P1定向返工候选已实现，报告记录4文件delta、canonical hashes、3个未执行回归、实际静态结果及剩余验证/复审责任。"
    }
  ],
  "changedFiles": [
    "crates/minipi-app-ui/src/hosting.rs",
    "crates/minipi-app-ui/src/hosting/close.rs",
    "crates/minipi-app-ui/src/selected_controls.rs",
    "crates/minipi-ui-framework/src/dock.rs",
    "docs/plans/10-18-ui-host-panel-core/research/c1-review-rework-04-checkpoint.md",
    "docs/plans/10-18-ui-host-panel-core/research/c1-review-rework-04-checkpoint.json"
  ],
  "testsAddedOrUpdated": [
    "crates/minipi-app-ui/src/selected_controls.rs"
  ],
  "commandsRun": [
    {
      "command": "rustfmt --edition 2024 --check --config skip_children=true crates/minipi-app-ui/src/hosting.rs crates/minipi-app-ui/src/hosting/close.rs crates/minipi-app-ui/src/selected_controls.rs crates/minipi-ui-framework/src/dock.rs",
      "result": "passed",
      "summary": "exit0；仅standalone rustfmt check"
    },
    {
      "command": "git diff --no-index --check (4 reviewed-03-to-rework-04 files)",
      "result": "passed",
      "summary": "无whitespace诊断；实际diff exit1保存在receipt"
    },
    {
      "command": "git diff --cached --quiet",
      "result": "passed",
      "summary": "exit0；无暂存"
    },
    {
      "command": "CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo test -p minipi-app-ui --lib --locked --offline -j1 session_commit_settlement_ -- --test-threads=1",
      "result": "not-run",
      "summary": "本轮无Cargo/build/active-LSP授权，等待父级安排新租约owner"
    },
    {
      "command": "CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo test -p minipi-app-ui --lib --locked --offline -j1 -- --test-threads=1",
      "result": "not-run",
      "summary": "本轮无Cargo/build/active-LSP授权，等待父级安排新租约owner"
    },
    {
      "command": "CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo test -p minipi-ui-framework -p minipi-terminal-ui --all-targets --locked --offline -j1 -- --test-threads=1",
      "result": "not-run",
      "summary": "本轮无Cargo/build/active-LSP授权，等待父级安排新租约owner"
    },
    {
      "command": "CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo test -p minipi-sessions-ui --lib host:: --locked --offline -j1 -- --test-threads=1",
      "result": "not-run",
      "summary": "本轮无Cargo/build/active-LSP授权，等待父级安排新租约owner"
    },
    {
      "command": "CARGO_TARGET_DIR=/Users/texas/Workspace/.minipi-host-dispatch-8qbmhsa8/c1-target cargo clippy -p minipi-app-ui -p minipi-ui-framework -p minipi-terminal-ui -p minipi-sessions-ui --all-targets --all-features --locked --offline -j1 -- -D warnings",
      "result": "not-run",
      "summary": "本轮无Cargo/build/active-LSP授权，等待父级安排新租约owner"
    }
  ],
  "validationOutput": [
    "恢复前14文件与冻结03 SHA256全部匹配。",
    "新增3个真实App/ClosingBackend测试代码；03 selected_controls.rs整体字节前缀未变，startup_controls.rs未改。",
    "73个原Framework/Terminal/Sessions测试文件与baseline逐字节相同。",
    "未运行当前候选编译、测试或Clippy；旧失败与历史PASS不作当前PASS。"
  ],
  "residualRisks": [
    "Current source has no Cargo compilation/test/Clippy PASS.",
    "Three new P1 integration controls and previous four added App tests all await execution.",
    "Independent source-review recheck required; previous REWORK is not superseded by developer self-review.",
    "Existing C2/C3 native/composition dependencies and historical Sessions failures remain open."
  ],
  "noStagedFiles": true,
  "diffSummary": "相对03仅4文件+414/-2；相对baseline仍14产品文件+2250/-218。Canonical manifest SHA256=6588014ecfbce438d16d75cb401bde13cf2a60e68aafe584768daf16f46f9b70",
  "reviewFindings": [
    "P1实现修复候选已准备；原REWORK等待独立source-reviewer复审，未标为PASS。",
    "动态验证缺口仍是交付限制，不能据源码或rustfmt关闭功能验收。"
  ],
  "manualNotes": "本轮仅定向P1返工，不运行Cargo/build/activeLSP。completed latch保留原owner完成authority，host exact身份决定何时丢弃跟踪；不同registration同key不授权删除。旧清单顺序摘要aa109...与全部receipt原样保留，新canonical说明明确。"
}
```
