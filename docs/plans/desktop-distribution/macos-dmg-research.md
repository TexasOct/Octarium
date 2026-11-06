# Magpie 的 macOS DMG 发行流程与 Octarium 对照

本次分析的是 `yetone/magpie` 及其独立发布仓库
`yetone/magpie-releases`，以官方源码为证据，没有修改 Octarium 的发行实现。

## 结论

Magpie 用 DMG 提供首次拖拽安装，用 ZIP 提供 macOS 自动更新。
DMG 由系统 `hdiutil` 制作；正式签名分支包含应用签名、DMG 签名、
Apple 公证、票据装订和 Gatekeeper 检查。它不是靠某个专门的桌面
打包框架实现这些功能。[R1][U1]

Octarium 当前源码已有基础 DMG 和可选本机签名、公证入口。
更值得补齐的是正式 CI 的证书注入、强制签名公证门禁、DMG 签名和
安装验收。自动更新可以另行实施，不必阻塞首次正式 DMG 发行。

## 固定源码证据

以下链接固定到调研读取的 commit，不随 main 分支变动：

| 编号 | 来源 |
| --- | --- |
| M1 | [Magpie Makefile](https://github.com/yetone/magpie/blob/d792e7ce4d2192d67c9a58031bffb112506dd367/Makefile) |
| M2 | [Info.plist](https://github.com/yetone/magpie/blob/d792e7ce4d2192d67c9a58031bffb112506dd367/build/darwin/Info.plist) |
| M3 | [源码仓库 release workflow](https://github.com/yetone/magpie/blob/d792e7ce4d2192d67c9a58031bffb112506dd367/.github/workflows/release.yml) |
| R1 | [发布仓库 release workflow](https://github.com/yetone/magpie-releases/blob/d1d2aaf636d4b96e4073a8dd9ffaed6dc148b965/.github/workflows/release.yml) |
| U1 | [macOS 更新实现](https://github.com/yetone/magpie/blob/d792e7ce4d2192d67c9a58031bffb112506dd367/internal/update/update.go) |
| U2 | [Unix 进程辅助实现](https://github.com/yetone/magpie/blob/d792e7ce4d2192d67c9a58031bffb112506dd367/internal/update/proc_unix.go) |
| A1 | [v0.1.1424 的官方资产列表](https://api.github.com/repos/yetone/magpie-releases/releases/tags/v0.1.1424) |

## 应用与 DMG 如何生成

Makefile 构建原生 Go GUI 程序并组装 `magpie.app`：可执行文件在
`Contents/MacOS/magpie`，资源含 `magpie.icns` 和 `Assets.car`，
Info.plist 的版本占位符替换为发行版本。bundle ID 为
`com.yetone.magpie`；编译参数和 plist 均声明 macOS 12.0。
该声明不代替最低系统实机验收。[M1][M2]

它分别构建 arm64 和 amd64，不是将两个架构合并成 universal app。
发布矩阵使用原生 Apple Silicon 和 Intel runner，文件名为
`magpie-darwin-{arm64,amd64}.{dmg,zip}`。[R1]

DMG staging 只有应用和指向 `/Applications` 的符号链接，核心命令为：

```sh
mkdir -p "$STAGING"
cp -R magpie.app "$STAGING/"
ln -s /Applications "$STAGING/Applications"
hdiutil create -volname magpie -srcfolder "$STAGING" -ov -format UDZO "$DMG"
```

上例将工作流路径变量简化为示意变量。实际脚本没有使用 `create-dmg`
或 `dmgbuild`，也没有配置背景图、图标坐标或 `.DS_Store`。
因此可确认基础拖拽布局，不能声称它有定制安装背景。[R1]

## 签名、公证和 ZIP 的实际顺序

有 Developer ID 凭据时，工作流按以下顺序执行：[R1]

1. `codesign --options runtime --timestamp` 签应用，验证应用签名。
2. 将已签应用复制进 staging，生成 UDZO DMG。
3. 对 DMG 单独 `codesign --timestamp`。
4. `notarytool submit` 提交 DMG，等待并解析 JSON；状态必须为 `Accepted`。
   失败时获取 notary log 并退出。
5. 给 DMG 和工作目录中的应用分别 `stapler staple`，包含有限重试。
6. `spctl` 分别检查应用执行和 DMG 打开策略。
7. 用 `ditto -c -k --keepParent` 将已装订票据的应用打成更新 ZIP。
8. 为最终发行文件生成 SHA256SUMS 并上传 release assets。

这里存在两个应用副本：DMG 在先前已经封装；后来装订的工作目录应用
用于 ZIP，没有再复制回已生成的 DMG。DMG 自己也装订了票据。
该流程只提交 DMG 公证，没有额外提交 ZIP。[R1]

应用签名命令没有传入 `--entitlements`；是否最终存在 entitlement
字典仍需检查实际二进制。不能从缺少此参数推断其内容必定为空。[R1]

## GitHub Actions 如何管理凭据与发布

源码仓库 `v*` tag 或手动触发通过 `repository_dispatch` 请求发布仓库构建。
发布仓库生成资产、发布 GitHub Release；源码仓库随后镜像资产。
源码和发行权限由此分开，但 Octarium 规模较小时可用一个仓库的独立
release workflow 实现，不必复制双仓库结构。[M3][R1]

签名证书使用 `MAC_CERTIFICATE_P12` 和 `MAC_CERTIFICATE_PASSWORD`：
CI 创建临时 keychain，导入 P12，设置签名工具访问权限，选取
Developer ID Application 身份；删除临时 P12，并在 always 步骤清理 keychain。
公证优先使用 Apple API key 的 P8、key ID、issuer；另支持 Apple ID、
应用专用密码和 Team ID。[R1]

重要限制：证书 secret 缺失时，工作流允许 ad-hoc 签应用并跳过正式公证，
仍可继续发布。因此“存在 GitHub Release”不能证明某次资产已正式签名公证。
公开源码也不能证明相关 secrets 实际已配置。[R1]

## 自动更新为何使用 ZIP

macOS 的更新实现按架构选择 `magpie-darwin-ARCH.zip`，不下载 DMG。[U1]

- 更新 feed 提供 URL 和 SHA256；缺 hash 就拒绝下载，下载时流式核对。
- 使用 `ditto` 解包；验证新应用的代码签名，并比较新旧应用的 TeamIdentifier。
- 将旧 bundle 移至 `old.app`，将新 bundle 移到原位置。
  第二次移动失败时尝试恢复，成功后清理 staging。

这是一套自定义更新实现，不能将其描述为使用 Sparkle。
它同时提供等待旧进程退出后重启和并行启动交接接口；本次没有追完
GUI 的最终调用链，不能断言所有更新均采用相同退出顺序。[U1][U2]

不建议直接照搬的细节：`sameSigner()` 只比较 TeamIdentifier 字符串；
缺失身份时 `team()` 返回空字符串，两个空值可以相等。正式更新应要求
明确、非空的预期 Team ID，并单独设计恢复失败的处理。[U1]

## Octarium 当前差距与建议

对照以本地 HEAD `26f4994` 的源文件为基础：
[打包脚本](../../../packaging/distribute.py)、
[CI](../../../.github/workflows/desktop-artifacts.yml)、
[当前发行说明](packaging.md)。

| 环节 | Octarium 源码现状 | 建议 |
| --- | --- | --- |
| 应用与 DMG | arm64 app、hdiutil UDZO、Applications 链接 | 保留基础布局，完善正式图标和 bundle ID |
| 应用签名 | 可选本机 identity，否则 ad-hoc | 内部模式保留；正式发布缺身份立即失败 |
| DMG 签名 | 没有单独签 DMG | 公证前增加 DMG 签名 |
| 公证 | 可选 profile；submit 后 staple DMG | 增加明确 Accepted/log 门禁、票据和 Gatekeeper 检查 |
| CI 凭据 | 内部 artifact workflow，无正式证书注入 | 增加临时 keychain、受保护 release job 和 always 清理 |
| 发布渠道 | workflow artifacts，没有 tag release 流程 | 先打通正式 DMG 发布，再考虑更新服务 |
| 架构 | arm64 | 有 Intel 用户需求后增加独立 Intel job |
| 自动更新 | 手动替换 | 后续单独设计 ZIP/feed、身份校验、退出与恢复 |

建议顺序：确定发行身份与图标 → 完成真实安装验收 → 正式签名公证 CI →
tag 触发可审阅 release → 根据需求扩展 Intel → 最后实现自动更新。

Octarium 继续只分发应用；用户安装的 Node、Pi agent **严格 >1.2.0**、
同源 SDK 和 plugins 不应因引入 DMG 发布流程而被重新捆绑或锁定。

## 验证边界

本次直接读取官方固定版本源码，没有访问 Magpie secrets 或签名日志，
没有下载其 DMG/ZIP 实物验证。结论描述可见实现，不能证明某次发行实物
通过了 Developer ID、公证或 Gatekeeper。

本次 Octarium 的旧 `target/distribution/octarium-only/darwin-arm64/` 应用和
DMG 已不存在，未重新构建。历史构建与挂载记录不能当作本次实物验证。
上述对照表示源码具备哪些生成能力，不表示当前仍有已验签安装包。
