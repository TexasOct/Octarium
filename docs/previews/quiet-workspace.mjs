/* Quiet-only workspace, rebuilt for the approved information-body proposal.
   Retained browser tabs own drafts/scroll/disclosure. All data and commands are
   local demonstrations; no Agent protocol, model, filesystem or network calls. */
import { InformationBodies } from "./information-bodies.mjs";
import { InformationFixtures } from "./information-fixtures.mjs";
import { QuietGroups } from "./quiet-groups.mjs";
import { QuietPlanner } from "./quiet-planner.mjs";

(() => {
  "use strict";
  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => [
    ...root.querySelectorAll(selector),
  ];
  const el = (tag, className = "", text) => {
    const node = document.createElement(tag);
    node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  };
  // One Lucide-style outline family; paths are fixed author-controlled data.
  const paths = {
    file: "M6 3h8l4 4v14H6ZM14 3v5h5",
    folder: "M3 7V5h6l2 2h10v13H3Z",
    plus: "M12 5v14M5 12h14",
    x: "m6 6 12 12M18 6 6 18",
    search: "M10 17a7 7 0 1 0 0-14 7 7 0 0 0 0 14Zm5-2 6 6",
    sidebar: "M3 4h18v16H3ZM9 4v16",
    panel: "M3 4h18v16H3ZM15 4v16",
    columns: "M3 4h18v16H3ZM12 4v16",
    branch:
      "M7 7v10M17 7v3c0 4-10 1-10 5M7 3a2 2 0 1 0 0 4 2 2 0 0 0 0-4ZM7 17a2 2 0 1 0 0 4 2 2 0 0 0 0-4ZM17 3a2 2 0 1 0 0 4 2 2 0 0 0 0-4Z",
    agents: "M5 8h14v12H5ZM12 4v4M9 12v3M15 12v3M2 12v4M22 12v4M9 4h3",
    settings:
      "m9 3 6 0 1 3 3 1 2 5-2 5-3 1-1 3H9l-1-3-3-1-2-5 2-5 3-1ZM12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8Z",
    chevron: "m9 5 7 7-7 7",
    "chevron-left": "m15 5-7 7 7 7",
    calendar: "M4 5h16v16H4ZM4 10h16M8 3v4M16 3v4",
    expand: "M15 3h6v6M9 21H3v-6M21 3l-7 7M3 21l7-7",
    import: "M12 3v12m-4-4 4 4 4-4M5 16v5h14v-5",
    report: "M6 3h8l4 4v14H6ZM14 3v5h4M9 17v-3M12 17v-6M15 17v-4",
    edit: "m16 3 5 5-12 12H4v-5ZM14 5l5 5",
    open: "M14 3h7v7M21 3l-9 9M10 5H5v14h14v-5",
    undo: "M3 10h11a6 6 0 0 1 0 12M3 10l5-5M3 10l5 5",
    "arrow-up": "M12 19V5m-6 6 6-6 6 6",
    paperclip: "m8 13 7-7a3 3 0 0 1 4 4l-9 9a5 5 0 0 1-7-7l9-9m-5 12 8-8",
    copy: "M9 8h11v13H9ZM5 16H3V3h12v2",
    check: "m5 12 4 4L19 6",
    terminal: "m5 7 5 5-5 5M13 17h6",
    stop: "M6 6h12v12H6Z",
    context: "M12 3a9 9 0 1 0 9 9h-9ZM15 3v6h6",
    moon: "M20 13a8 8 0 0 1-9-9 8 8 0 1 0 9 9Z",
    sun: "M12 8a4 4 0 1 0 0 8 4 4 0 0 0 0-8ZM12 2v2M12 20v2M2 12h2M20 12h2M5 5l1 1M18 18l1 1M5 19l1-1M18 6l1-1",
    thinking:
      "M9 4a4 4 0 0 0-5 6 4 4 0 0 0 1 7 4 4 0 0 0 7 3V5a3 3 0 0 0-3-1Zm6 0a4 4 0 0 1 5 6 4 4 0 0 1-1 7 4 4 0 0 1-7 3M8 9l4 2M16 9l-4 2",
    error: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM8 8l8 8M16 8l-8 8",
    warning: "m12 3 10 18H2ZM12 9v4M12 17h.01",
    loader: "M20 12a8 8 0 1 1-8-8",
    info: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM12 10v7M12 7h.01",
    clock: "M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM12 7v5l3 2",
  };
  function icon(name, className = "") {
    const node = document.createElementNS("http://www.w3.org/2000/svg", "svg");
    node.setAttribute("viewBox", "0 0 24 24");
    node.setAttribute("aria-hidden", "true");
    if (className) node.setAttribute("class", className);
    const path = document.createElementNS(node.namespaceURI, "path");
    path.setAttribute("d", paths[name] || paths.file);
    node.append(path);
    return node;
  }
  $$("[data-icon]").forEach((node) => node.append(icon(node.dataset.icon)));
  function button(label, glyph, action) {
    const node = el("button", glyph ? "icon" : "", glyph ? undefined : label);
    node.type = "button";
    node.setAttribute("aria-label", label);
    if (glyph) { node.append(icon(glyph)); node.title = label; }
    node.addEventListener("click", action);
    return node;
  }
  let toastTimer;
  function announce(text) {
    $("#stream-feedback").textContent = text;
    $("#toast").textContent = text;
    $("#toast").hidden = false;
    clearTimeout(toastTimer);
    toastTimer = setTimeout(() => ($("#toast").hidden = true), 2400);
  }
  async function copy(text, confirmation = "已复制原文") {
    try {
      await navigator.clipboard.writeText(text);
      announce(confirmation);
    } catch {
      announce("浏览器未允许复制，请选择文本后复制。");
    }
  }
  let imageReturn;
  function gallery(images) {
    const row = el("div", "gallery");
    for (const image of images) {
      const control = button(`查看原图：${image.name}`, null, () => {
        imageReturn = control;
        $("#image-name").textContent = image.name;
        $("#image-dialog>img").src = image.url;
        $("#image-dialog>img").alt = image.name;
        $("#image-dialog").showModal();
        $("#image-close").focus();
      });
      control.textContent = "";
      const img = el("img");
      img.src = image.url;
      img.alt = image.name;
      control.append(img, el("span", "gallery-name", image.name));
      row.append(control);
    }
    return row;
  }
  $("#image-close").addEventListener("click", () => $("#image-dialog").close());
  $("#image-dialog").addEventListener("close", () => imageReturn?.focus());
  const resultViews = InformationBodies.create({
    el,
    button,
    copy,
    gallery,
  });
  const files = {
    "README.md":
      "# Moss Notes\n\n一个虚构的本地笔记项目。\n\n搜索与标签可以组合使用。\n",
    "src/search.ts":
      'import { matchesTag } from "./tags";\n\nexport function searchNotes(notes, query, tag) {\n  const text = query.trim().toLowerCase();\n  return notes.filter(note =>\n    note.title.toLowerCase().includes(text) &&\n    matchesTag(note, tag)\n  );\n}\n',
    "src/tags.ts":
      'export const tags = ["全部", "灵感", "工作", "阅读"];\n\nexport function matchesTag(note, tag) {\n  const selected = tag.trim();\n  return selected === "全部" || note.tags.includes(selected);\n}\n',
    "tests/search.test.ts":
      'describe("tag navigation", () => {\n  it("preserves the current query", () => {\n    expect(queryAfterTagChange).toEqual("design");\n  });\n});\n',
  };
  const states = {
    complete: ["已完成", "check"],
    running: ["运行中", "loader"],
    failed: ["失败", "error"],
    interrupted: ["已中断", "warning"],
    waiting: ["等待输入", "clock"],
    queued: ["排队中", "clock"],
    cancelled: ["已取消", "stop"],
  };
  function prose(item, user = false) {
    const node = el("article", `message${user ? " user-message" : ""}`);
    node.setAttribute("aria-label", user ? "你发送的消息" : "助手消息");
    const body = el("div", "message-body");
    for (const block of item.blocks || [{ kind: "p", text: item.source }]) {
      if (block.kind === "list") {
        const list = el("ul");
        block.items.forEach((text) => list.append(el("li", "", text)));
        body.append(list);
      } else
        body.append(el(block.kind === "heading" ? "h3" : "p", "", block.text));
    }
    if (item.images) body.append(gallery(item.images));
    node.append(body);
    if (!user) {
      const actions = el("div", "message-toolbar");
      actions.append(button("复制消息", "copy", () => copy(item.source)));
      node.append(actions);
    }
    return node;
  }
  function operation(item) {
    const node = el("details", `tool information-${item.kind}`);
    node.open = Boolean(item.expanded);
    const summary = el("summary");
    const leading = el("span", "tool-leading");
    const hasToolState = item.kind === "operation" && Boolean(item.state);
    if (item.state) node.dataset.state = item.state;
    if (hasToolState) {
      node.classList.add("has-tool-state");
      const [label, glyph] = states[item.state] || ["状态未知", "info"];
      const status = el("span", "tool-status");
      status.setAttribute("aria-label", label);
      status.title = label;
      status.append(icon(glyph));
      leading.append(status);
    } else {
      const glyph = item.kind === "thinking" ? "thinking" : item.icon || "file";
      leading.append(
        icon(glyph, "tool-glyph"),
        icon("chevron", "disclosure-arrow"),
      );
    }
    const text = el("span", "tool-text");
    const name = el("span", "tool-name", item.title);
    const target = el("span", "tool-target", item.target || "");
    target.title = item.target || "";
    const previewText =
      item.preview ||
      (item.kind === "thinking"
        ? item.sections?.find((section) => section.source?.trim())?.source
        : "") ||
      "";
    const preview = el(
      "span",
      "tool-preview",
      previewText.replace(/\s+/g, " ").trim().slice(0, 60),
    );
    preview.title = previewText;
    text.append(name, target, preview);
    summary.append(leading, text);
    // No elapsed lane without explicit observed timing. Never infer it from a
    // saved result or invent a Thinking duration to resemble a screenshot.
    if (item.observedDuration)
      summary.append(el("span", "tool-duration", item.observedDuration));
    summary.setAttribute(
      "aria-label",
      [item.title, item.target, previewText, states[item.state]?.[0]]
        .filter(Boolean)
        .join(" · "),
    );
    node.append(summary);
    const body = el("div", "information-body");
    if (item.result)
      body.append(
        resultViews.resultBody({ ...item.result, evidence: undefined }),
      );
    else
      for (const section of item.sections || [])
        body.append(
          resultViews.payload(section.label, section.source, section.format),
        );
    node.append(body);
    return node;
  }
  function notice(item) {
    const node = el(
      "details",
      `stream-notice notice-${item.severity || "info"}`,
    );
    const summary = el("summary", "notice-heading");
    summary.append(
      icon(item.severity === "error" ? "error" : "warning"),
      el("span", "", item.title),
      icon("chevron"),
    );
    const body = el("div", "notice-body", item.source);
    body.append(button("复制提示", "copy", () => copy(item.source)));
    node.append(summary, body);
    return node;
  }
  function renderItem(item) {
    let node;
    if (item.kind === "user" || item.kind === "prose")
      node = prose(item, item.kind === "user");
    else if (item.kind === "operation" || item.kind === "thinking")
      node = operation(item);
    else if (item.kind === "result")
      node = resultViews.resultBody({ ...item.result, evidence: undefined });
    else if (item.kind === "chain") {
      node = el("details", "action-chain");
      const summary = el("summary");
      const leading = el("span", "chain-leading");
      leading.append(icon("chevron", "chain-arrow"));
      const facts = item.summary;
      const label = el("span", "chain-label", facts.label);
      label.title = facts.label;
      const latest = el("span", "chain-latest");
      latest.append(label);
      if (facts.detail) {
        latest.classList.add("is-active");
        const detail = el("span", "chain-detail", facts.detail);
        detail.title = facts.detail;
        latest.append(detail);
      }
      const count = `${facts.count} 个操作`;
      summary.append(leading, latest, el("span", "chain-count", count));
      const updateLabel = () =>
        summary.setAttribute(
          "aria-label",
          `${node.open ? "收起" : "展开"}操作：${facts.label}${facts.detail ? " · " + facts.detail : ""} · ${count}`,
        );
      node.addEventListener("toggle", updateLabel);
      updateLabel();
      const body = el("div", "chain-body");
      for (const child of item.children) body.append(renderItem(child));
      node.append(summary, body);
    } else if (item.kind === "activity") {
      node = button(item.title, null, () => showInspector("agents"));
      node.className = "stream-activity";
      node.textContent = "";
      node.append(
        icon("agents"),
        el("span", "", item.title),
        el("span", "activity-value", item.value),
        icon("chevron"),
      );
    } else if (item.kind === "notice") node = notice(item);
    else if (item.kind === "failure") {
      node = el("section", "stream-response");
      node.append(
        prose({ source: item.source }),
        notice({ title: item.title, source: item.reason, severity: "error" }),
      );
    } else if (item.kind === "marker") {
      node = el("details", "stream-marker");
      const summary = el("summary", "", item.title);
      summary.append(el("span", "marker-value", item.value));
      node.append(summary, resultViews.payload("记录详情", item.source));
    } else {
      node = el("section", "stream-authored");
      node.append(
        el("div", "stream-eyebrow", item.title || "未识别内容 · 保留原文"),
        el("p", "information-text", item.source),
      );
      node.append(button("复制信息原文", "copy", () => copy(item.source)));
    }
    node.dataset.streamId = item.id;
    node.dataset.streamKind = item.kind;
    return node;
  }
  function fillStream(host, items) {
    for (const row of QuietGroups.project(items))
      host.append(renderItem(row));
  }
  const makeTab = (id, label, kind, items = [], extra = {}) => ({
    id,
    label,
    kind,
    items,
    draft: "",
    model: "demo / coding-model",
    thinking: "High",
    attachments: [],
    queue: [],
    running: false,
    ...extra,
  });
  const mainFixtures = InformationFixtures.main(files);
  const mainItems = [
    {
      id: "request",
      kind: "user",
      source:
        "为 Moss Notes 加上标签筛选。切换标签时保留搜索内容，也要能用键盘完成操作。",
    },
    {
      id: "private-state",
      kind: "extension",
      visibility: "hidden",
      source: "隐藏状态样例，不进入显示或复制。",
    },
    {
      id: "thinking",
      kind: "thinking",
      action: "think",
      title: "思考中",
      sections: [
        {
          label: "思考原文",
          source:
            "搜索词、选中标签分别保存；组合条件不改写原始笔记。\n\t键盘切换只改变标签。\n",
        },
      ],
    },
    {
      id: "intro",
      kind: "prose",
      source:
        "搜索词和标签会各自保留状态，筛选时再组合。我先核对现有实现，然后给你看变更。",
    },
    {
      id: "read-search",
      kind: "operation",
      action: "read",
      state: "complete",
      title: "read",
      target: "src/search.ts",
      result: {
        id: "read-search-result",
        parts: [
          {
            id: "read-source",
            kind: "code",
            language: "typescript",
            title: "源码",
            source: files["src/search.ts"],
          },
        ],
        input: { source: '{"path":"src/search.ts"}' },
      },
    },
    {
      id: "read-tags",
      kind: "operation",
      action: "read",
      state: "complete",
      title: "read",
      target: "src/tags.ts",
      result: {
        id: "read-tags-result",
        parts: [
          {
            id: "read-tags-source",
            kind: "code",
            language: "typescript",
            title: "源码",
            source: files["src/tags.ts"],
          },
        ],
        input: { source: '{"path":"src/tags.ts"}' },
      },
    },
    {
      id: "result",
      kind: "prose",
      source:
        "标签切换会保留搜索词。\n\n- 搜索与标签同时生效。\n- 键盘焦点留在筛选栏。\n- 不修改已有的笔记。\n",
      blocks: [
        { kind: "heading", text: "保留搜索，只改变筛选条件" },
        {
          kind: "list",
          items: [
            "搜索与标签同时生效。",
            "键盘焦点留在筛选栏。",
            "不修改已有的笔记。",
          ],
        },
      ],
    },
    ...mainFixtures.filter(
      (item) => !["result-transition", "source-known"].includes(item.id),
    ),
    {
      id: "task-link",
      kind: "activity",
      action: "other",
      title: "子代理",
      value: "2 项任务 · 查看详情",
    },
    {
      id: "main-conclusion",
      kind: "prose",
      source:
        "变更、配置和报告已保留在上方操作组中。展开可以逐项核对，原始输入和输出仍分别可复制。没有把多个输出块算成更多操作。",
    },
  ];
  const reviewItems = [
    {
      id: "review-request",
      kind: "user",
      source: "检查键盘导航和结果展示。请保留完整输出，告诉我还有哪些问题。",
    },
    {
      id: "review-level",
      kind: "marker",
      title: "思考强度",
      value: "High",
      source: "思考强度：High\n构造的配置变更记录，不是正在运行的过程。\n",
    },
    {
      id: "review-summary",
      kind: "extension",
      title: "上下文摘要",
      source:
        "已确认搜索与标签状态独立。接下来核对键盘导航、完整输出和辅助功能名称。此处为历史摘要，不显示压缩动画。",
    },
    {
      id: "review-intro",
      kind: "prose",
      source:
        "左右键切换会保留搜索词。检查发现一个需要补充的可访问名称；下面保留具体位置和验证输出。",
    },
    ...InformationFixtures.review().filter(
      (item) => item.id !== "review-transition",
    ),
    {
      id: "partial-response",
      kind: "failure",
      source: "已保留检查结果。后续回复没有完整到达。",
      title: "回复中断",
      reason:
        "构造连接中断样例。已有正文和工具结果不被替换，也不提供虚构的重试命令。",
    },
  ];
  const spaces = new Map();
  spaces.set("search", {
    groups: [
      {
        active: "main",
        tabs: [
          makeTab("main", "标签筛选", "chat", mainItems),
          makeTab("file-readme", "README.md", "file", [], {
            filename: "README.md",
          }),
        ],
      },
      {
        active: "checks",
        tabs: [
          makeTab("checks", "检查与输出", "chat", reviewItems),
          makeTab("child-keyboard", "键盘评审", "chat", [
            {
              id: "child-context",
              kind: "extension",
              title: "子会话 · 本地构造观察",
              source: "独立阅读视图；不把这里的模拟输入当作真实子代理指示。",
            },
            {
              id: "child-request",
              kind: "user",
              source: "检查标签名称、左右键切换与焦点。",
            },
            {
              id: "child-answer",
              kind: "prose",
              source:
                "搜索内容在切换后保持不变。标签按钮还需要可访问名称。结论已回传到检查会话。",
            },
          ]),
        ],
      },
    ],
  });
  spaces.set("notes", {
    groups: [
      {
        active: "notes-main",
        tabs: [
          makeTab("notes-main", "笔记整理", "chat", [
            {
              id: "notes-empty",
              kind: "prose",
              source:
                "这是另一份本地工作区。你可以在这里保留独立草稿，再切回搜索体验。",
            },
          ]),
        ],
      },
      {
        active: "notes-review",
        tabs: [makeTab("notes-review", "新会话", "chat")],
      },
    ],
  });
  const projects = [
    {
      id: "moss",
      name: "Moss Notes",
      open: true,
      workspaces: [
        { id: "search", name: "搜索体验" },
        { id: "notes", name: "笔记整理" },
      ],
    },
    { id: "field", name: "Field Kit", open: false, workspaces: [] },
  ];
  let currentSpace = "search",
    activePane = 0,
    serial = 0,
    manualSingle = false,
    inspectorMode = "agents",
    selectedAgent = "keyboard";
  const activeTab = (p) => {
    const group = spaces.get(currentSpace).groups[p];
    return group.tabs.find((tab) => tab.id === group.active);
  };
  function saveDraft(p) {
    const tab = activeTab(p);
    if (tab) {
      tab.draft = $(`#draft-${p}`).value;
      tab.model = $(`[data-model="${p}"]`).value;
      tab.thinking = $(`[data-thinking="${p}"]`).value;
    }
  }
  function setActivePane(p) {
    activePane = p;
    syncLayout();
  }
  function tabSurface(tab, p) {
    if (tab.surface) return tab.surface;
    const surface = el("section", "tab-surface");
    surface.id = `surface-${tab.id}`;
    surface.setAttribute("role", "tabpanel");
    surface.setAttribute("aria-labelledby", `tab-${tab.id}`);
    if (tab.kind === "file") {
      surface.append(
        el(
          "div",
          "file-heading",
          `moss-notes / ${tab.filename} · 只读构造文件`,
        ),
      );
      const scroll = el("div", "file-scroll");
      scroll.tabIndex = 0;
      scroll.append(
        resultViews.payload(
          tab.filename,
          files[tab.filename] || "",
          tab.filename.endsWith(".ts") ? "typescript" : "text",
        ),
      );
      surface.append(scroll);
    } else {
      const scroll = el("div", "chat-scroll");
      scroll.tabIndex = 0;
      scroll.setAttribute("aria-label", `${tab.label}会话内容`);
      const column = el("div", "reading-column");
      if (tab.items.length) fillStream(column, tab.items);
      else {
        const empty = el("div", "empty-conversation");
        empty.append(
          el("h3", "", "从一个想法开始"),
          el("p", "", "这里是本地交互预览，不会调用 Agent。"),
        );
        column.append(empty);
      }
      scroll.append(column);
      surface.append(scroll);
      tab.scroll = scroll;
      tab.column = column;
    }
    surface.addEventListener("focusin", () => setActivePane(p));
    surface.addEventListener("pointerdown", () => setActivePane(p));
    tab.surface = surface;
    return surface;
  }
  function tabKeyNavigation(list, choose) {
    list.forEach((control, ix) =>
      control.addEventListener("keydown", (event) => {
        if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key))
          return;
        event.preventDefault();
        let next = ix;
        if (event.key === "Home") next = 0;
        else if (event.key === "End") next = list.length - 1;
        else
          next =
            (ix + (event.key === "ArrowLeft" ? -1 : 1) + list.length) %
            list.length;
        const selected = choose(list[next]);
        (
          selected ||
          document.getElementById(list[next].id) ||
          list[next]
        ).focus();
      }),
    );
  }
  function renderTabs(p) {
    const group = spaces.get(currentSpace).groups[p],
      host = $(`#tabs-${p}`);
    host.replaceChildren();
    for (const tab of group.tabs) {
      const wrap = el("div", "tab-wrap");
      const control = button(tab.label, null, () => selectTab(p, tab.id));
      control.id = `tab-${tab.id}`;
      control.className = "pane-tab";
      control.setAttribute("role", "tab");
      control.setAttribute("aria-selected", String(group.active === tab.id));
      control.setAttribute("aria-controls", `surface-${tab.id}`);
      control.tabIndex = group.active === tab.id ? 0 : -1;
      control.dataset.tabId = tab.id;
      if (tab.running) control.prepend(el("span", "tab-dot"));
      const close = button(`关闭 ${tab.label} 标签`, "x", () =>
        closeTab(p, tab.id),
      );
      close.className = "tab-close";
      wrap.append(control, close);
      host.append(wrap);
    }
    tabKeyNavigation($$('[role="tab"]', host), (control) =>
      selectTab(p, control.dataset.tabId),
    );
  }
  function renderPane(p) {
    renderTabs(p);
    const current = activeTab(p);
    const surfaces = $(`#surfaces-${p}`);
    for (const space of spaces.values())
      for (const group of space.groups)
        for (const tab of group.tabs)
          if (tab.surface && tab.surface.parentElement === surfaces)
            tab.surface.hidden = tab !== current;
    const surface = tabSurface(current, p);
    if (!surface.parentElement) surfaces.append(surface);
    surface.hidden = false;
    $(`#composer-area-${p}`).hidden = current.kind === "file";
    $(`#draft-${p}`).value = current.draft;
    $(`[data-model="${p}"]`).value = current.model;
    $(`[data-thinking="${p}"]`).value = current.thinking;
    paintComposer(p);
  }
  const closedTabs = new Map();
  function selectTab(p, id) {
    const group = spaces.get(currentSpace).groups[p];
    if (!group.tabs.some((tab) => tab.id === id)) return null;
    saveDraft(p);
    group.active = id;
    activePane = p;
    renderPane(p);
    syncLayout();
    const control = $(`#tab-${id}`);
    control.focus();
    return control;
  }
  function closeTab(p, id) {
    saveDraft(p);
    const group = spaces.get(currentSpace).groups[p];
    const ix = group.tabs.findIndex((tab) => tab.id === id);
    if (ix < 0) return;
    const removed = group.tabs.splice(ix, 1)[0];
    if (removed.surface) removed.surface.hidden = true;
    closedTabs.set(`${currentSpace}:${p}:${id}`, removed);
    if (!group.tabs.length)
      group.tabs.push(makeTab(`new-${++serial}`, "新会话", "chat"));
    if (group.active === id) group.active = group.tabs[Math.max(0, ix - 1)].id;
    renderPane(p);
    syncLayout();
    $(`#tabs-${p} [aria-selected="true"]`).focus();
  }
  function reopenChild(id) {
    if (currentSpace !== "search") switchSpace("search");
    const group = spaces.get("search").groups[1];
    if (!group.tabs.some((tab) => tab.id === id)) {
      const retained = closedTabs.get(`search:1:${id}`);
      if (!retained) {
        announce("没有可用的构造子会话。");
        return;
      }
      group.tabs.push(retained);
      closedTabs.delete(`search:1:${id}`);
    }
    selectTab(1, id);
  }
  function addTab(p) {
    saveDraft(p);
    const group = spaces.get(currentSpace).groups[p];
    const tab = makeTab(`new-${++serial}`, "新会话", "chat");
    group.tabs.push(tab);
    group.active = tab.id;
    renderPane(p);
    setActivePane(p);
    $(`#draft-${p}`).focus();
  }
  function openFile(name) {
    saveDraft(activePane);
    const group = spaces.get(currentSpace).groups[activePane];
    let tab = group.tabs.find((item) => item.filename === name);
    if (!tab) {
      tab = makeTab(`file-${++serial}`, name.split("/").at(-1), "file", [], {
        filename: name,
      });
      group.tabs.push(tab);
    }
    group.active = tab.id;
    renderPane(activePane);
    syncLayout();
    $(`#tab-${tab.id}`).focus();
  }
  function switchSpace(id) {
    if (id === currentSpace) return;
    saveDraft(0);
    saveDraft(1);
    currentSpace = id;
    renderNavigation();
    renderPane(0);
    renderPane(1);
    syncLayout();
    $(`#workspace-${id}`)?.focus();
    announce("已切换工作区，草稿和阅读位置分别保留。");
  }
  // Shared preview creation boundary. Creation never changes the active space;
  // navigation may open it explicitly, while planning only associates its id.
  function createWorkspace({ projectId, projectName = "", name }) {
    name = name.trim();
    projectName = projectName.trim();
    if (!name || name.length > 60) throw new Error("工作区名称需为 1–60 个字符。");
    let project = projects.find((entry) => entry.id === projectId);
    if (!projectId) {
      if (!projectName || projectName.length > 60) throw new Error("项目名称需为 1–60 个字符。");
      if (projects.some((entry) => entry.name.toLocaleLowerCase() === projectName.toLocaleLowerCase())) throw new Error("已有同名项目，请选择该项目。");
    } else if (!project) throw new Error("所选项目已不可用，请重新选择。");
    if (project?.workspaces.some((space) => space.name.toLocaleLowerCase() === name.toLocaleLowerCase())) throw new Error("该项目已有同名工作区，请直接选择或修改名称。");
    if (!project) {
      project = { id: `project-${++serial}`, name: projectName, open: true, workspaces: [] };
      projects.push(project);
    }
    const workspace = { id: `space-${++serial}`, name };
    project.open = true;
    project.workspaces.push(workspace);
    spaces.set(workspace.id, {
      groups: [0, 1].map(() => {
        const tab = makeTab(`new-${++serial}`, "新会话", "chat");
        return { active: tab.id, tabs: [tab] };
      }),
    });
    renderNavigation();
    return { ...workspace, projectId: project.id, project: project.name };
  }
  function renderNavigation() {
    const focusedId = $("#project-list").contains(document.activeElement)
      ? document.activeElement.id
      : null;
    const host = $("#project-list");
    host.replaceChildren();
    for (const project of projects) {
      const section = el("section", "project"),
        heading = el("div", "project-heading");
      const toggle = button(project.name, null, () => {
        project.open = !project.open;
        renderNavigation();
      });
      toggle.id = `project-${project.id}`;
      toggle.textContent = "";
      toggle.setAttribute("aria-expanded", String(project.open));
      toggle.append(icon("folder"), el("span", "", project.name));
      heading.append(
        toggle,
        button(`在 ${project.name} 新建工作区…`, "plus", () =>
          nameDialog("新建工作区", "工作区名称", (name) => {
            try {
              const workspace = createWorkspace({ projectId: project.id, name });
              switchSpace(workspace.id);
            } catch (error) {
              announce(error.message);
              return false;
            }
          }),
        ),
      );
      section.append(heading);
      if (project.open)
        for (const workspace of project.workspaces) {
          const control = button(workspace.name, null, () =>
            switchSpace(workspace.id),
          );
          control.id = `workspace-${workspace.id}`;
          control.className = "workspace-item";
          control.textContent = "";
          control.append(icon("branch"), el("span", "", workspace.name));
          if (workspace.id === currentSpace)
            control.setAttribute("aria-current", "page");
          section.append(control);
        }
      host.append(section);
    }
    const project = projects.find((item) =>
      item.workspaces.some((w) => w.id === currentSpace),
    );
    $("#project-name").textContent = project.name;
    $("#workspace-name").textContent = project.workspaces.find(
      (w) => w.id === currentSpace,
    ).name;
    if (planner && navigationMode === "plan") planner.render();
    if (focusedId) document.getElementById(focusedId)?.focus();
  }
  function paintComposer(p) {
    const tab = activeTab(p);
    $(`[data-stop="${p}"]`).hidden = !tab.running;
    $(`#execution-${p}`).textContent = tab.running
      ? "模拟处理中 · 新消息会先进入本地队列"
      : "";
    const attachments = $(`#attachments-${p}`);
    attachments.replaceChildren();
    tab.attachments.forEach((name, ix) => {
      const chip = el("span", "attachment-chip", name);
      chip.append(
        button(`移除附件 ${name}`, "x", () => {
          tab.attachments.splice(ix, 1);
          paintComposer(p);
        }),
      );
      attachments.append(chip);
    });
    const queue = $(`#queue-${p}`);
    queue.replaceChildren();
    tab.queue.forEach((entry, ix) => {
      const chip = el("span", "queued-message", entry.text);
      chip.append(
        button("移除排队消息", "x", () => {
          tab.queue.splice(ix, 1);
          paintComposer(p);
        }),
      );
      queue.append(chip);
    });
  }
  function appendLocal(tab, entry) {
    tab.column.querySelector(".empty-conversation")?.remove();
    const message = prose({ source: entry.text }, true);
    if (entry.attachments.length)
      message
        .querySelector(".message-body")
        .append(
          el(
            "p",
            "result-caption",
            `附件：${entry.attachments.join("、")}（仅保留名称，未读取文件）`,
          ),
        );
    tab.column.append(
      message,
      prose({
        source: "已接收本地演示消息。这里不会调用模型、执行工具或修改文件。",
      }),
    );
    tab.scroll.scrollTop = tab.scroll.scrollHeight;
  }
  function send(p) {
    const tab = activeTab(p);
    const text = $(`#draft-${p}`).value.trim();
    if (!text && !tab.attachments.length) return;
    const entry = {
      text: text || "（本地附件）",
      attachments: [...tab.attachments],
    };
    if (tab.running) tab.queue.push(entry);
    else {
      appendLocal(tab, entry);
      tab.running = true;
    }
    tab.draft = "";
    tab.attachments = [];
    $(`#draft-${p}`).value = "";
    paintComposer(p);
    renderTabs(p);
  }
  for (const p of [0, 1]) {
    const pane = $(`.conversation-pane[data-pane="${p}"]`);
    pane.addEventListener("focusin", () => setActivePane(p));
    pane.addEventListener("pointerdown", () => setActivePane(p));
    $(`[data-composer="${p}"]`).addEventListener("submit", (event) => {
      event.preventDefault();
      send(p);
    });
    $(`#draft-${p}`).addEventListener("input", () => saveDraft(p));
    $(`#draft-${p}`).addEventListener("focus", () => setActivePane(p));
    $(`#draft-${p}`).addEventListener("keydown", (event) => {
      if (
        (event.metaKey || event.ctrlKey) &&
        event.key === "Enter" &&
        !event.isComposing
      ) {
        event.preventDefault();
        send(p);
      }
    });
    $(`[data-model="${p}"]`).addEventListener("change", () => saveDraft(p));
    $(`[data-thinking="${p}"]`).addEventListener("change", () => saveDraft(p));
    $(`[data-attach="${p}"]`).addEventListener("click", () =>
      $(`#attachment-picker-${p}`).click(),
    );
    $(`#attachment-picker-${p}`).addEventListener("change", (event) => {
      activeTab(p).attachments.push(
        ...[...event.target.files].map((file) => file.name),
      );
      event.target.value = "";
      paintComposer(p);
    });
    $(`[data-stop="${p}"]`).addEventListener("click", () => {
      const tab = activeTab(p);
      tab.running = false;
      for (const entry of tab.queue.splice(0)) appendLocal(tab, entry);
      paintComposer(p);
      renderTabs(p);
      announce("已结束模拟任务，排队消息留在本地预览。");
    });
    $(`[data-context="${p}"]`).addEventListener("click", () => {
      const body = el("div");
      body.append(
        el(
          "p",
          "",
          `构造上下文用量：${p === 0 ? "28%" : "16%"}。仅说明入口位置，不根据任意扩展数据推算。`,
        ),
      );
      openModal("上下文用量", body);
    });
    $(`[data-new-session="${p}"]`).addEventListener("click", () => addTab(p));
  }
  const agents = [
    {
      id: "keyboard",
      name: "键盘评审",
      state: "已完成",
      task: "检查左右键切换、焦点与标签名称。",
      note: "发现一个可访问名称需要补充。输出位于检查会话。",
      target: "child-keyboard",
    },
    {
      id: "source",
      name: "实现核对",
      state: "已完成",
      task: "核对搜索与标签组合条件。",
      note: "结构检查报告已保留。没有构造可执行的子代理控制命令。",
    },
  ];
  function renderInspector() {
    const host = $("#inspector-body");
    host.replaceChildren();
    $("#inspector-title").textContent =
      inspectorMode === "files" ? "文件" : "子代理";
    host.setAttribute(
      "aria-labelledby",
      inspectorMode === "files" ? "files-tab" : "agents-tab",
    );
    for (const tab of $$("[data-inspector]")) {
      const on = tab.dataset.inspector === inspectorMode;
      tab.setAttribute("aria-selected", String(on));
      tab.tabIndex = on ? 0 : -1;
    }
    if (inspectorMode === "files") {
      host.append(
        el(
          "p",
          "result-caption",
          "虚构的只读文件。在当前会话栏打开，不读取本机目录。",
        ),
      );
      for (const name of Object.keys(files)) {
        const control = button(`打开 ${name}`, null, () => openFile(name));
        control.className = "file-row";
        control.textContent = "";
        control.append(icon("file"), el("span", "", name));
        host.append(control);
      }
      return;
    }
    for (const agent of agents) {
      const control = button(agent.name, null, () => {
        selectedAgent = agent.id;
        renderInspector();
        $(`#agent-${agent.id}`).focus();
      });
      control.id = `agent-${agent.id}`;
      control.className = "agent-row";
      control.setAttribute("aria-selected", String(agent.id === selectedAgent));
      control.textContent = "";
      control.append(
        el("strong", "", agent.name),
        el("small", "", agent.state),
      );
      host.append(control);
    }
    const agent = agents.find((item) => item.id === selectedAgent);
    const detail = el("section", "agent-detail");
    detail.append(
      el("strong", "", agent.name),
      el("p", "", agent.task),
      el("p", "", agent.note),
    );
    if (agent.target) {
      const open = button("打开对话", null, () => reopenChild(agent.target));
      open.className = "quiet-button";
      detail.append(open);
    }
    host.append(detail);
  }
  function showInspector(mode) {
    inspectorMode = mode;
    $("#inspector").hidden = false;
    $("#toggle-inspector").setAttribute("aria-expanded", "true");
    renderInspector();
    syncLayout();
  }
  function closeInspector() {
    $("#inspector").hidden = true;
    $("#toggle-inspector").setAttribute("aria-expanded", "false");
    syncLayout();
    $("#toggle-inspector").focus();
  }
  $("#toggle-inspector").addEventListener("click", () =>
    $("#inspector").hidden ? showInspector(inspectorMode) : closeInspector(),
  );
  $("#inspector-close").addEventListener("click", closeInspector);
  for (const tab of $$("[data-inspector]"))
    tab.addEventListener("click", () => showInspector(tab.dataset.inspector));
  tabKeyNavigation($$("[data-inspector]"), (tab) => tab.click());
  let modalReturn, modalCancel;
  function openModal(title, body, options = {}) {
    // Replacing a detail with its editor keeps the original outside trigger.
    if (!$("#modal").open) modalReturn = document.activeElement;
    modalCancel = options.onCancel || null;
    $("#modal").classList.toggle("calendar-dialog", options.layout === "calendar");
    $("#modal-title").textContent = title;
    $("#modal-body").replaceChildren(body);
    if (!$("#modal").open) $("#modal").showModal();
    const firstField = $$("input, select, textarea", $("#modal-body")).find((node) => !node.disabled && node.getClientRects().length);
    (firstField || $("#modal-close")).focus();
  }
  $("#modal-close").addEventListener("click", () => $("#modal").close());
  $("#modal").addEventListener("cancel", (event) => {
    if (modalCancel) { event.preventDefault(); modalCancel(); }
  });
  $("#modal").addEventListener("close", () => {
    modalCancel = null;
    $("#modal").classList.remove("calendar-dialog");
    const replacement = modalReturn?.id ? document.getElementById(modalReturn.id) : null;
    if (modalReturn?.isConnected && modalReturn.getClientRects().length) modalReturn.focus();
    else if (replacement?.getClientRects().length) replacement.focus();
    else if (navigationMode === "plan") planner.focusSelection();
    else $("#toggle-nav").focus();
  });
  function nameDialog(title, label, onCommit) {
    const form = el("form");
    const description = el("p", "", "仅添加到当前浏览器预览，不创建本机目录。");
    const field = el("label", "", label);
    const input = el("input");
    input.required = true;
    input.maxLength = 60;
    field.append(input);
    const actions = el("div", "dialog-actions");
    const cancel = button("取消", null, () => $("#modal").close());
    cancel.className = "quiet-button";
    const commit = el("button", "quiet-button", "创建");
    commit.type = "submit";
    actions.append(cancel, commit);
    form.append(description, field, actions);
    form.addEventListener("submit", (event) => {
      event.preventDefault();
      if (!input.value.trim()) return;
      if (onCommit(input.value.trim()) === false) return;
      $("#modal").close();
    });
    openModal(title, form);
  }
  $("#new-project").addEventListener("click", () =>
    nameDialog("新建项目", "项目名称", (name) => {
      projects.push({
        id: `project-${++serial}`,
        name,
        open: true,
        workspaces: [],
      });
      renderNavigation();
      announce("已添加本地构造项目。");
    }),
  );
  function searchDialog() {
    const body = el("div"),
      input = el("input");
    input.type = "search";
    input.setAttribute("aria-label", "搜索会话");
    input.placeholder = "搜索会话或文件标签";
    const results = el("div", "search-results");
    function paint() {
      results.replaceChildren();
      for (const [spaceId, space] of spaces)
        for (let p = 0; p < 2; p++)
          for (const tab of space.groups[p].tabs)
            if (tab.label.toLowerCase().includes(input.value.toLowerCase())) {
              const control = button(tab.label, null, () => {
                if (spaceId !== currentSpace) switchSpace(spaceId);
                selectTab(p, tab.id);
                modalReturn = $(`#tab-${tab.id}`);
                $("#modal").close();
              });
              control.append(
                el(
                  "small",
                  "",
                  spaceId === "search" ? "搜索体验" : "本地工作区",
                ),
              );
              results.append(control);
            }
    }
    input.addEventListener("input", paint);
    input.addEventListener("keydown", (event) => {
      if (event.key === "ArrowDown") {
        event.preventDefault();
        $("button", results)?.focus();
      }
    });
    body.append(input, results);
    paint();
    openModal("搜索会话", body);
  }
  $("#search-open").addEventListener("click", searchDialog);
  const systemDark = matchMedia("(prefers-color-scheme: dark)");
  const params = new URLSearchParams(location.search);
  const appearanceKey = "octarium-quiet-preview-v1";
  let saved = {};
  try {
    saved = JSON.parse(localStorage.getItem(appearanceKey)) || {};
  } catch {}
  const requestedTheme = params.get("theme");
  let initialMode = "light";
  if (["light", "dark", "system"].includes(requestedTheme))
    initialMode = requestedTheme;
  else if (["light", "dark", "system"].includes(saved.mode))
    initialMode = saved.mode;
  const preferences = {
    mode: initialMode,
    syntax: ["follow", "github", "ocean"].includes(saved.syntax)
      ? saved.syntax
      : "follow",
    font: ["system", "large"].includes(saved.font) ? saved.font : "system",
  };
  function applyAppearance() {
    let mode = preferences.mode;
    if (mode === "system") mode = systemDark.matches ? "dark" : "light";
    document.documentElement.dataset.theme = mode;
    document.documentElement.dataset.syntax = preferences.syntax;
    document.documentElement.dataset.readingSize = preferences.font;
    $("#theme-toggle").setAttribute(
      "aria-label",
      mode === "dark" ? "切换到浅色外观" : "切换到深色外观",
    );
    $("#theme-toggle").replaceChildren(icon(mode === "dark" ? "sun" : "moon"));
    try {
      localStorage.setItem(appearanceKey, JSON.stringify(preferences));
    } catch {}
  }
  $("#theme-toggle").addEventListener("click", () => {
    preferences.mode =
      document.documentElement.dataset.theme === "dark" ? "light" : "dark";
    applyAppearance();
  });
  systemDark.addEventListener("change", applyAppearance);
  function settingsDialog() {
    const body = el("div");
    body.append(
      el("p", "", "只调整此 Quiet 预览；不会修改 Octarium 的原生设置。"),
    );
    for (const [key, title, choices] of [
      [
        "mode",
        "外观",
        [
          ["light", "浅色"],
          ["dark", "深色"],
          ["system", "跟随系统"],
        ],
      ],
      [
        "syntax",
        "代码高亮",
        [
          ["follow", "跟随外观"],
          ["github", "浅色语法"],
          ["ocean", "深色语法"],
        ],
      ],
      [
        "font",
        "阅读字号",
        [
          ["system", "标准"],
          ["large", "较大"],
        ],
      ],
    ]) {
      const section = el("section", "settings-section");
      section.append(el("h3", "", title));
      const label = el("label", "", title);
      const select = el("select");
      select.setAttribute("aria-label", title);
      for (const [value, text] of choices) {
        const option = el("option", "", text);
        option.value = value;
        select.append(option);
      }
      select.value = preferences[key];
      select.addEventListener("change", () => {
        preferences[key] = select.value;
        applyAppearance();
      });
      label.append(select);
      section.append(label);
      body.append(section);
    }
    body.append(
      el(
        "p",
        "",
        "代码着色是设计示意。真实实现复用原生语法资源；构造报告、文件和消息始终保留原文。",
      ),
    );
    openModal("设置", body);
  }
  $("#settings-open").addEventListener("click", settingsDialog);
  let navigationMode = params.get("nav") === "plan" ? "plan" : "projects";
  let planner = QuietPlanner.create({
    host: $("#planner"), el, button, icon, openModal,
    workspaces: () => projects.flatMap((project) => project.workspaces.map((space) => ({ ...space, projectId: project.id, project: project.name }))),
    projects: () => projects.map(({ id, name }) => ({ id, name })),
    createWorkspace,
    openWorkspace: switchSpace,
    onViewChange: () => updateNavigationUrl(),
  });
  function updateNavigationUrl() {
    // file:// may disallow replaceState. The preview still works without it.
    try {
      const url = new URL(location.href);
      url.searchParams.set("nav", navigationMode);
      url.searchParams.set("view", planner.view());
      history.replaceState(null, "", url);
    } catch {}
  }
  function setNavigationMode(mode) {
    navigationMode = mode;
    document.documentElement.dataset.navigation = mode;
    $("#project-list").hidden = mode === "plan";
    $("#planner").hidden = mode !== "plan";
    $("#new-project").hidden = mode === "plan";
    $("#plan-add").hidden = mode !== "plan";
    $("#plan-import").hidden = mode !== "plan";
    $("#plan-search-session").hidden = mode !== "plan";
    $("#search-open").hidden = mode === "plan";
    $("#nav-heading-label").textContent = mode === "plan" ? "规划" : "工作空间";
    $("#nav-projects").setAttribute("aria-pressed", String(mode === "projects"));
    $("#nav-plan").setAttribute("aria-pressed", String(mode === "plan"));
    $("#navigation").setAttribute("aria-label", mode === "plan" ? "任务规划与工作区" : "项目与工作区");
    $("#toggle-nav").setAttribute("aria-label", $("#navigation").hidden ? "显示工作空间导航" : "隐藏工作空间导航");
    if (mode === "plan") planner.render();
    updateNavigationUrl();
    syncLayout();
  }
  $("#plan-search-session").addEventListener("click", searchDialog);
  $("#plan-add").addEventListener("click", () => planner.addTask());
  $("#plan-import").addEventListener("click", () => planner.importItems());
  $("#nav-projects").addEventListener("click", () => setNavigationMode("projects"));
  $("#nav-plan").addEventListener("click", () => setNavigationMode("plan"));
  let split = 50;
  function syncLayout() {
    const layout = $("#pane-layout"),
      width = layout.clientWidth;
    const single = manualSingle || width < 897 || innerWidth < 1000;
    $("#app").classList.toggle("single", single);
    for (const node of $$(".conversation-pane"))
      node.classList.toggle(
        "visible",
        Number(node.dataset.pane) === activePane,
      );
    for (const control of $$("[data-visible-pane]")) {
      const pane = Number(control.dataset.visiblePane);
      control.setAttribute("aria-pressed", String(pane === activePane));
      const label = activeTab(pane)?.label || "新会话";
      if (control.textContent !== label) control.textContent = label;
    }
    const min = width >= 897 ? Math.max(35, (448 / width) * 100) : 35,
      max = 100 - min;
    const actual = Math.min(max, Math.max(min, split));
    layout.style.setProperty("--split", actual);
    $("#pane-resizer").setAttribute(
      "aria-valuenow",
      String(Math.round(actual)),
    );
    const forcedSingle = width < 897 || innerWidth < 1000;
    let splitLabel = single ? "切换为双栏" : "切换为单栏";
    if (forcedSingle) splitLabel = "当前宽度仅支持单栏";
    $("#split-toggle").disabled = forcedSingle;
    $("#split-toggle").title = forcedSingle
      ? "当前宽度不足以容纳两栏，可隐藏辅助面板或加宽窗口"
      : "单栏 / 双栏";
    $("#split-toggle").setAttribute("aria-pressed", String(!single));
    $("#split-toggle").setAttribute("aria-label", splitLabel);
  }
  $("#split-toggle").addEventListener("click", () => {
    manualSingle = !manualSingle;
    syncLayout();
  });
  for (const control of $$("[data-visible-pane]"))
    control.addEventListener("click", () => {
      activePane = Number(control.dataset.visiblePane);
      syncLayout();
    });
  $("#toggle-nav").addEventListener("click", () => {
    const nav = $("#navigation");
    nav.hidden = !nav.hidden;
    $("#toggle-nav").setAttribute("aria-expanded", String(!nav.hidden));
    $("#toggle-nav").setAttribute(
      "aria-label",
      nav.hidden ? "显示工作空间导航" : "隐藏工作空间导航",
    );
    syncLayout();
  });
  const resizer = $("#pane-resizer");
  resizer.addEventListener("keydown", (event) => {
    if (!["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    if (event.key === "Home") split = 50;
    else if (event.key === "End") split = 65;
    else split += event.key === "ArrowLeft" ? -2 : 2;
    split = Math.max(35, Math.min(65, split));
    syncLayout();
  });
  resizer.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    event.preventDefault();
    resizer.setPointerCapture(event.pointerId);
    const start = event.clientX,
      previous = split,
      width = $("#pane-layout").clientWidth;
    const move = (next) => {
      split = Math.max(
        35,
        Math.min(65, previous + ((next.clientX - start) / width) * 100),
      );
      syncLayout();
    };
    const stop = () => {
      resizer.removeEventListener("pointermove", move);
      resizer.removeEventListener("pointerup", stop);
      resizer.removeEventListener("pointercancel", stop);
      resizer.removeEventListener("lostpointercapture", stop);
    };
    resizer.addEventListener("pointermove", move);
    resizer.addEventListener("pointerup", stop);
    resizer.addEventListener("pointercancel", stop);
    resizer.addEventListener("lostpointercapture", stop);
  });
  new ResizeObserver(syncLayout).observe($("#pane-layout"));
  document.addEventListener("keydown", (event) => {
    if ((event.metaKey || event.ctrlKey) && event.key.toLowerCase() === "k") {
      event.preventDefault();
      if (!document.querySelector("dialog[open]")) searchDialog();
    } else if ((event.metaKey || event.ctrlKey) && event.key === ",") {
      event.preventDefault();
      if (!document.querySelector("dialog[open]")) settingsDialog();
    } else if (
      event.key === "Escape" &&
      !document.querySelector("dialog[open]")
    ) {
      if (!$("#inspector").hidden) closeInspector();
      else if (innerWidth < 700 && !$("#navigation").hidden)
        $("#toggle-nav").click();
    }
  });
  if (innerWidth < 700) {
    $("#navigation").hidden = true;
    $("#toggle-nav").setAttribute("aria-expanded", "false");
    $("#toggle-nav").setAttribute("aria-label", "显示项目导航");
  }
  renderNavigation();
  renderPane(0);
  renderPane(1);
  setNavigationMode(navigationMode);
  applyAppearance();
  syncLayout();
})();
