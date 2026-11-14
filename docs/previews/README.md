# Octarium 预览

浏览用的静态 HTML 原型。Modern 是 [DESIGN.md](../../DESIGN.md) 采用的当前视觉参考，
**不是**原生验收或行为契约；演示交互不证明生产能力已经接入。

| 入口 | 内容 |
| --- | --- |
| [index.html](index.html) | 历史 Quiet 工作区，只读视觉参考 |
| [modern.html](modern.html) | 当前 Modern 视觉参考：紧凑标题栏、面板卡片、不透明／透明／背景模糊三档；原生接入以 NSH README 为准 |
| [modern-components.md](modern-components.md) | C01–C70 组件映射与验收边界 |
| [task-planning.md](task-planning.md) | 规划与导入的事项模型、来源和边界 |

被替代的旧预览（`workspace-m3*`、Graphite／Paper／Studio 方案切换台、
`visual-languages-20261025/`）已直接删除，不保留兼容层或跳转页。

## 运行

脚本统一为 ESM `.mjs`，无需安装依赖或构建。浏览器通常不允许 `file://` 加载 ESM，
从仓库根目录启动本地服务：

```sh
python3 -m http.server 4186 --bind 127.0.0.1 --directory docs/previews
```

访问 <http://127.0.0.1:4186/>。`?theme=light|dark|system` 指定初始外观（默认浅色），
`modern.html?material=opaque|transparent|blurred` 选材质（旧 `glass` 兼容为 `blurred`）。
设置只写入浏览器偏好。

## 模拟到什么程度

可交互的部分：工作区切换、标签与草稿、队列／停止、文件与子会话打开、
面包屑键盘导航、分隔条拖动、搜索与设置快捷键、明暗与阅读字号。
发送、排队、附件和模型／分支／用量全是构造值：不调用真实 agent、不读系统文件、
不上传附件、不解析 Pi 协议。规划页面的示例今天固定为 `2026-10-28`（`Asia/Shanghai`）。

背景是本地静态山景 SVG，不读桌面壁纸。材质只模拟整窗背景：模糊模式在窗口容器用
`backdrop-filter`，不提供逐面板模糊或折射；「减少透明效果」在本页模拟为不透明降级。
这不是原生材质的实现或验收证据。当前 app-local 材质适配与未完成项见
[NSH 实现边界](../../apps/octarium-client/src/nsh/README.md)；不要把浏览器效果当作桌面 compositor 效果。
旧 GPUI 可行性讨论属于历史，见
[GPUI 材质调研](../plans/11-06-nsh-ui-migration/research/gpui-material-feasibility.md)。

## 文件

| 文件 | 职责 |
| --- | --- |
| `index.html` | Quiet 窗口骨架与可访问入口 |
| `quiet.css` / `quiet-results.css` / `quiet-planner.css` | token、外壳与响应式布局；信息体、语法示意、diff；紧凑规划布局 |
| `quiet-workspace.mjs` | ESM 入口：标签、草稿、工作区、队列、文件／子会话、键盘交互 |
| `quiet-planner.mjs` | 内存事项、本地状态与排期、时间／状态投影、详情、拖放与撤销 |
| `quiet-import.mjs` | 来源中立的标准化导入、时间校验、重复检查与确认（非服务商适配器） |
| `quiet-schedule.mjs` | 全天／时段配置、独立截止、来源采用、时长与重叠提示 |
| `quiet-report.mjs` | 只读进度快照、范围选择、Markdown 复制与下载 |
| `quiet-calendar.mjs` / `quiet-calendar.css` | 周排期画布、全天／小时布局、重叠分列、拖放 |
| `quiet-groups.mjs` | 中立信息行的连续归组与来源边界；不按工具名猜语义 |
| `information-bodies.mjs` / `information-fixtures.mjs` | 中立结果体、格式化、Copy、折行；按统计结构制作的虚构数据 |
| `planner-import.example.json` | 可直接读取的虚构 v1 导入样例 |
| `assets/tag-layout.svg` | 本地构造附件 |

## 验证

```sh
for file in docs/previews/*.mjs; do node --check "$file" || exit; done
```

这只能证明语法通过。预览的历史断言数量和截图不随文档保留；
它不证明原生窗口、系统剪贴板、真实协议、性能或辅助技术验收。
