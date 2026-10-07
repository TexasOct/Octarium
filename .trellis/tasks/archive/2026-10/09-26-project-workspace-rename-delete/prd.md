# 完善 Project 和 Workspace 改名及删除行为

## Goal

让 Project 和 Workspace 能从导航菜单完成改名；删除 Project 时同步移除其所属 Workspace 元数据，不要求逐个删除 Workspace。

## Background

- 用户已审阅并明确批准本任务实施；删除 Project 时继续保留资源保护与取消流程。
- Project/Workspace 行内改名、验证和持久化逻辑已存在。当前 UI 测试直接调用内部 begin 方法，没有验证真实菜单项到编辑器的流程。
- 两个菜单回调在持有窗口的事件处理中使用 `WeakEntity::update_in`，按锁定 GPUI 实现会因窗口已处于更新栈而失败；回调忽略错误，Rename 菜单选择后实际不会打开编辑框。应使用回调提供的窗口完成 Entity 更新。
- 输入框已预填并聚焦，但当前未全选现有名称；直接键入时会在光标处插入字符。改名时应默认全选，便于直接替换。
- 菜单关闭导致输入失焦的猜测没有锁定源码支持；不增加延迟聚焦，除非真实菜单测试证明存在焦点回归。
- Project 级联删除已清理 Workspace 定义、排序和快照。删除活动 Project 时，先使用现有资源保护和释放流程。
- 删除 Project 只影响应用元数据，不删除项目目录、Pi 会话历史或草稿文件。
- 活动 Project 删除走 workspace switch/draft capture，而不是文件保存/丢弃对话框。当前已有 session-close-cancel 测试覆盖元数据、待删除状态、脏文件和运行会话保留；本任务需补足 Workspace 选择等剩余断言，不另造文件对话框取消路径。
- 相关既有任务：`.trellis/tasks/09-26-workspace-empty-native-drag/`、`.trellis/tasks/09-25-workspace-project-registry/`、`.trellis/tasks/09-25-workspace-navigator/`。本任务不覆盖其余拖拽、布局或导航需求。

## Requirements

- R1：Project 和 Workspace 行的 Rename 菜单项实际进入该行内编辑状态；预填并全选当前名称，支持提交、取消、Enter/Escape，保留现有校验和持久化错误反馈。
- R2：Project 删除在确认后以单个元数据变更移除 Project 及全部所属 Workspace 和关联快照；其他 Project 不受影响。
- R3：活动 Project 删除继续遵循现有会话释放及草稿保存保护。用户取消资源关闭时保留原元数据、Workspace 选择、编辑器与活动会话；不得遗留待处理删除状态。
- R4：名称及删除状态写入后可从持久化元数据恢复；项目目录、Pi 会话历史和草稿文件保持不变。

## Acceptance Criteria

- [x] AC1：Project 和 Workspace 两种行均可通过实际菜单触发改名；输入框聚焦且全选当前名称，可直接键入替换，并可提交或取消；非法/重复名称错误可见且输入内容保留。
- [x] AC2：删除含多个 Workspace 的 Project 不要求逐个移除；Project、所属 Workspace 和快照均被清理，其他 Project 保持完整。
- [x] AC3：活动 Project 删除的取消路径保留元数据与活动资源，不留下 pending removal/switch 状态；失败时不产生部分元数据变更。
- [x] AC4：验证持久化恢复；确认项目目录、Pi 会话历史及草稿文件未被级联删除。

## Out of Scope

- 重命名或删除真实项目目录，删除 Pi 会话历史或草稿文件。
- 窗口拖拽、编辑器布局、主题或 i18n 架构改造。

## Open Questions

无。用户确认删除 Project 时保留未保存内容和活动会话的资源保护及取消流程。
