# TTY 二进制输出流与跨平台接入

状态：**Unix 本地源码已替换，macOS本机功能回归通过；性能／原生窗口验收未完成**。2026-11-14 建立。
Windows Named Pipe 与 remote QUIC adapter 尚未实施，本轮按用户要求不验证 Windows。

目标是减少持续刷屏时 PTY 输出链路的 JSON 分配、轮询和共享请求队列竞争，
并把未解析输出内存限制在显式预算内。不能据此宣称已定位或解决整个 client 的卡顿。

| 文档 | 用途 |
| --- | --- |
| [design.md](design.md) | 输出协议、解析确认、背压、安全与生命周期 |
| [platforms.md](platforms.md) | Unix、Windows、remote daemon 的接入矩阵与前置条件 |
| [files.md](files.md) | 必改、新增、外部前置与明确不改的文件清单 |
| [implement.md](implement.md) | 实施顺序及唯一验收门禁 |
| [records.md](records.md) | 已有观察、待测假设和交付证据 |

## 范围

- 物理 PTY → daemon replay → 二进制 output lane → client VT parser。
- 三种 adapter 共用协议：Unix 独立本地连接、Windows 独立本地 Named Pipe、
  remote daemon 同一条已认证 QUIC business connection 上的独立可靠双向流。
- 控制、输入与 resize 暂留原请求路径；输入 ACK 仍仅代表 daemon 队列接纳，
  不代表子进程已经读取，不改变 Unknown 结果不得自动重放的规则。
- 可见与隐藏终端使用相同有界输出接收机制；隐藏仍解析，不恢复为无限缓存。

## 不混在本轮的工作

AppKit 字形／属性缓存、合并绘制、脏行、frame 行复用、scrollback 总预算另设性能阶段；
测量若显示它们仍占主导，就继续优化，不以传输改造替代原生 UI 验收。
本计划不重做远程 enrollment、SSH 初始化、配对管理、Windows 服务安装或 Windows 原生 UI。

远程业务接入复用 [11-10 任务](../11-10-quic-direct-remote/tasks/00-index.md)，
不是另起一套 server 或恢复协议。
新增帧、版本及公共 seam 必须先走
[冻结面变更流程](../11-10-quic-direct-remote/contracts.md#8-change-control)。
本轮 Unix 实施同步更新 protocol4/schema10、帧表和 ALPN 契约；不把 Windows／remote
前置计划写成已完成。实际证据与未通过项见 [records.md](records.md)。

## 完成定义

Unix 本地可先交付，但不是全场景完成。Windows 与 remote 必须分别提供真实 adapter、
权限／撤销／背压／断线测试以及平台证据；尚无可运行 client 的平台只能报告 headless 通过。
具体阶段与不通过条件只以 [implement.md](implement.md) 为准。
