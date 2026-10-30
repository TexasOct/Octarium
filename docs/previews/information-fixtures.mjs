/* Fictional Moss Notes content, informed by counted output SHAPES only.
   No raw session excerpts. Every sourceValue is an authored inspection value,
   not a decoded Pi payload. No fixture proves producer/schema compatibility. */
export const InformationFixtures = (() => {
  "use strict";
  const evidence = "构造内容 · 依据近期输出结构设计，非真实执行结果";
  // Explicit neutral action/state facts; presentation never classifies a tool name.
  const operation = (id, title, action, target, result, extra = {}) => ({
    id,
    kind: "operation",
    title,
    action,
    target,
    state: "complete",
    result: { id: `${id}-result`, evidence, ...result },
    ...extra,
  });
  const change =
    '--- a/src/tags.ts\n+++ b/src/tags.ts\n@@ -1,5 +1,6 @@\n export const tags = ["全部", "灵感", "工作", "阅读"];\n \n export function matchesTag(note, tag) {\n-  return tag === "全部" || note.tags.includes(tag);\n+  const selected = tag.trim();\n+  return selected === "全部" || note.tags.includes(selected);\n }\n';
  const config =
    '{"scope":"tag-filter","count":3,"recordId":9007199254740993,"enabled":true,"labels":["灵感","工作","阅读"],"example":"<script>not executed</script>","source":"moss-notes"}\n';
  const reportSource =
    '## 键盘检查\n\n- 左右方向键切换标签。\n- 搜索内容保持不变。\n\n```typescript\nconst activeTag = "工作";\n```\n\n详见本地构造报告。\n';
  const reportBlocks = [
    { kind: "heading", text: "键盘检查" },
    { kind: "list", items: ["左右方向键切换标签。", "搜索内容保持不变。"] },
    {
      kind: "code",
      language: "typescript",
      text: 'const activeTag = "工作";\n',
    },
    { kind: "p", text: "详见本地构造报告。" },
  ];
  const log =
    Array.from(
      { length: 180 },
      (_, ix) =>
        `${String(ix + 1).padStart(3, "0")}  check tag-navigation  fixture=${String(ix % 12).padStart(2, "0")}  expected=search-and-tag-remain-independent  observed=unchanged  duration=0ms`,
    ).join("\n") + "\n";
  function main(files) {
    return [
      {
        id: "result-transition",
        kind: "prose",
        source:
          "下面补充结果的阅读与核对方式：先看修改和检查结论，需要时再展开输入或来源数据。所有内容仍是本地构造样例。",
      },
      operation("change-tags", "edit", "edit", "src/tags.ts", {
        input: {
          source:
            '{"path":"src/tags.ts","edits":[{"oldText":"tag === \\\"全部\\\"","newText":"selected === \\\"全部\\\""}]}',
        },
        parts: [
          {
            id: "change-receipt",
            kind: "text",
            title: "修改回执",
            source: "已更新 src/tags.ts。\n",
          },
          {
            id: "change-diff",
            kind: "diff",
            title: "变更 · src/tags.ts",
            source: change,
          },
          {
            id: "change-note",
            kind: "text",
            title: "附加说明",
            source:
              "保留原有标签顺序；未修改笔记内容。\n\t此说明保持独立内容块。\n",
          },
        ],
        sourceValue: {
          origin: "authored-fixture",
          operation: "change-tags",
          coverage:
            "authored correspondence: receipt + change + additional text",
          unrecognized: { sample: true },
        },
      }),
      {
        id: "verify-thinking",
        kind: "thinking",
        action: "think",
        title: "思考中",
        sections: [
          {
            label: "思考原文",
            source:
              "变更已保留。接下来读取配置，再检查键盘路径；这些连续步骤属于同一操作组。\n",
          },
        ],
      },
      operation("inspect-config", "read", "read", "tag-filter.json", {
        input: { source: '{"path":"tag-filter.json"}' },
        parts: [
          {
            id: "config-json",
            kind: "json",
            title: "筛选配置",
            source: config,
          },
        ],
      }),
      operation("read-with-image", "read", "read", "标签布局参考", {
        input: { source: '{"path":"fixtures/tag-layout.png"}' },
        parts: [
          {
            id: "image-prefix",
            kind: "text",
            title: "读取说明",
            source: "以下图片位于这段说明之后，未跨内容块重排。\n",
          },
          {
            id: "image-native",
            kind: "image",
            title: "图片 · 本地构造附件",
            images: [{ name: "标签布局.png", url: "assets/tag-layout.svg" }],
          },
          {
            id: "image-following",
            kind: "text",
            title: "后续内容",
            source: "检查重点：标签选中态与搜索输入之间的关系。\n",
          },
        ],
      }),
      operation("verify-main", "ctx_execute", "command", "本地验证输出", {
        input: { format: "shell", source: "npm run verify\n" },
        parts: [
          {
            id: "verify-main-log",
            kind: "log",
            title: "验证输出",
            source: log,
          },
        ],
      }),
      operation("report-result", "pi-worker", "agent", "键盘检查报告", {
        parts: [
          {
            id: "report-body",
            kind: "text",
            title: "检查报告",
            source: reportSource,
            blocks: reportBlocks,
          },
          {
            id: "report-artifact",
            kind: "artifact",
            title: "键盘检查完整报告",
            description: "独立报告，不是被截断输出的替代品。",
            action: "打开报告…",
            source: reportSource,
            content: reportSource,
            blocks: reportBlocks,
          },
          {
            id: "report-reference",
            kind: "reference",
            title: "来源 · 键盘交互参考",
            url: "https://example.com/keyboard-reference",
            description: "虚构外部来源；仅点击链接时离开本预览，不预取页面。",
          },
        ],
      }),
      {
        id: "report-receipt",
        kind: "result",
        result: {
          id: "report-receipt-result",
          evidence: "构造关联 · 已明确指向上方报告，不代表近期通知已完成适配",
          label: "任务回执",
          parts: [
            {
              id: "receipt",
              kind: "receipt",
              source: "键盘检查报告已送达。",
              target: "report-result",
            },
          ],
        },
      },
      {
        id: "context-adjustment",
        kind: "extension",
        title: "上下文调整 · 构造样例",
        source:
          "已用当前检查摘要替代旧的临时上下文。保留来源检查；不表示一次新的运行过程。",
      },
      operation("source-known", "read", "read", "src/search.ts · 带明确语言", {
        parts: [
          {
            id: "source-text",
            kind: "code",
            language: "typescript",
            title: "源码",
            source: files["src/search.ts"],
          },
        ],
      }),
    ];
  }
  function review() {
    return [
      {
        id: "review-transition",
        kind: "prose",
        source:
          "继续核对诊断、长输出和未知内容。失败仍归所属工具，不提升成整轮会话状态。",
      },
      operation(
        "diagnostics-result",
        "lens_diagnostics",
        "other",
        "tests/search.test.ts",
        {
          parts: [
            {
              id: "diagnostic-list",
              kind: "diagnostics",
              findings: [
                {
                  severity: "error",
                  location: "tests/search.test.ts:3:12",
                  message: "标签按钮缺少可访问名称。",
                },
                {
                  severity: "warning",
                  location: "src/tags.ts:5:3",
                  message: "构造警告：请确认空标签的预期行为。",
                },
              ],
              source:
                "error tests/search.test.ts:3:12 标签按钮缺少可访问名称。\nwarning src/tags.ts:5:3 请确认空标签的预期行为。\n",
            },
          ],
          sourceValue: {
            origin: "authored-fixture",
            severity: "mixed",
            coverage: "two findings",
            unknownMetadata: "retained",
          },
        },
      ),
      operation("long-check", "bash", "command", "npm run verify · 截断片段", {
        input: { format: "shell", source: "npm run verify\n" },
        parts: [
          { id: "long-output", kind: "log", title: "输出片段", source: log },
          {
            id: "truncation",
            kind: "text",
            title: "输出范围",
            source:
              "构造截断事实：这里只显示 180 行。完整输出另存；未将该片段标为完整结果。\n",
          },
          {
            id: "full-output",
            kind: "artifact",
            title: "完整验证输出",
            description: "与当前片段对应的完整输出；不会自动读取。",
            action: "打开完整输出…",
            contentKind: "log",
            format: "text",
            content: log + "181  final check  result=completed\n",
          },
          {
            id: "missing-report",
            kind: "artifact",
            title: "旧检查附件",
            description: "构造的不可用引用，不自动隐藏或补造内容。",
            available: false,
            action: "检查附件…",
          },
        ],
      }),
      operation(
        "batch-wrapper",
        "ctx_batch_execute",
        "command",
        "两条命令 · 单文本返回",
        {
          input: {
            source:
              '{"commands":[{"label":"types","command":"npm run types"},{"label":"tests","command":"npm test"}]}',
          },
          parts: [
            {
              id: "batch-text",
              kind: "log",
              title: "包装结果原文",
              source:
                "## types\nNo type errors.\n\n## tests\n2 checks passed.\n\n这两个标题不是已验证的子调用身份，仍作为一份输出。\n",
            },
          ],
        },
      ),
      operation(
        "partial-json",
        "inspect",
        "other",
        "不完整数据 · 构造边界样例",
        {
          parts: [
            {
              id: "partial-content",
              kind: "json",
              title: "已收到的内容",
              source: '{"phase":"checking","items":[\n  {"name":"keyboard"',
            },
          ],
        },
        { state: "interrupted" },
      ),
      {
        id: "unknown-task",
        kind: "extension",
        title: "任务消息 · 关联未确认（构造）",
        source:
          "一个来源报告任务已结束，但没有可验证的目标身份。此处独立保留消息，不与上方报告合并，也不提供继续或回复按钮。",
      },
      {
        id: "supervisor-example",
        kind: "extension",
        title: "监督请求 · 仅供查看（构造）",
        source:
          "请确认是否继续检查标签的空值行为。没有已验证的响应通道，因此这里不生成批准、回复或继续命令。",
      },
    ];
  }
  return Object.freeze({
    main,
    review,
    config,
    change,
    log,
    reportSource,
  });
})();
