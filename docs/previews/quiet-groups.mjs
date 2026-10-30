/* Browser projection over authored neutral rows, mirroring the current native
   group seam. No source protocol parsing or tool-name schema interpretation.
   User/assistant prose are boundaries; every consecutive information run,
   including a singleton, becomes one group. Result parts remain inside a row. */
export const QuietGroups = (() => {
  "use strict";
  const actions = [
    ["read", "读取文件", "正在读取文件"],
    ["edit", "修改文件", "正在修改文件"],
    ["write", "写入文件", "正在写入文件"],
    ["search", "搜索", "正在搜索"],
    ["command", "运行命令", "正在运行命令"],
    ["agent", "代理调用", "正在调用代理"],
    ["think", "思考", "正在思考"],
    ["other", "其他活动", "正在处理"],
  ];
  // Match projected row category, not an allowlist of known information kinds.
  // Future visible information falls back inside a group, never as bare prose.
  const boundaries = new Set([
    "user",
    "prose",
    "work-duration",
    "live-work-timer",
    "placeholder",
  ]);
  const activeStates = new Set(["running", "queued", "waiting"]);
  const actionFor = (row) =>
    actions.find((action) => action[0] === row.action) ||
    actions[actions.length - 1];
  const bounded = (text) =>
    String(text || "")
      .replace(/\s+/g, " ")
      .trim()
      .slice(0, 60);

  function summarize(children) {
    const counts = new Map(actions.map(([key]) => [key, 0]));
    let active = null;
    for (const row of children) {
      const action = actionFor(row);
      counts.set(action[0], counts.get(action[0]) + 1);
      if (
        activeStates.has(row.state) ||
        (row.isLive === true && row.state == null)
      )
        active = action;
    }
    const ranked = actions
      .filter(([key]) => counts.get(key) > 0)
      .sort((a, b) => counts.get(b[0]) - counts.get(a[0]));
    let label = ranked
      .slice(0, 3)
      .map((action) => action[1])
      .join("、");
    if (ranked.length >= 3) label += "等操作";
    if (active) label = active[2];
    const code = children.find((row) => row.kind === "execution-code");
    if (code) label = `代码 · ${bounded(code.preview || code.source)}`;
    // Deliberately matches current native behavior: active type comes from the
    // last active child, detail from the group's last child. No new status policy.
    const latest = children[children.length - 1];
    const detail = active
      ? [latest.title, latest.target, bounded(latest.preview)]
          .filter(Boolean)
          .join(" · ")
      : "";
    return { label, detail, count: children.length };
  }

  function canonical(items) {
    return items.flatMap((item) => {
      if (item.kind !== "failure" || item.visibility === "hidden")
        return [item];
      // A partial authored response stays prose; its message error is information.
      const rows = [];
      if (item.source)
        rows.push({
          ...item,
          id: `${item.id}-prose`,
          kind: "prose",
          source: item.source,
        });
      rows.push({
        ...item,
        id: item.id,
        kind: "notice",
        severity: "error",
        title: item.title,
        source: item.reason,
        action: "other",
      });
      return rows;
    });
  }

  function project(items) {
    const rows = [];
    let pending = [];
    let coveredEnd = null;
    function flush() {
      if (!pending.length) return;
      rows.push({
        id: `group-${pending[0].id}`,
        kind: "chain",
        children: pending,
        summary: summarize(pending),
      });
      pending = [];
      coveredEnd = null;
    }
    for (const item of canonical(items)) {
      // An authored hidden record represents a source gap, not transparent prose.
      if (item.visibility === "hidden" || item.kind === "boundary") {
        flush();
        continue;
      }
      if (boundaries.has(item.kind)) {
        flush();
        rows.push(item);
        continue;
      }
      const first = item.sourceRange?.[0];
      if (
        coveredEnd !== null &&
        Number.isInteger(first) &&
        first > coveredEnd + 1
      )
        flush();
      pending.push(item);
      if (Number.isInteger(item.sourceRange?.[1]))
        coveredEnd = Math.max(coveredEnd ?? -1, item.sourceRange[1]);
    }
    flush();
    return rows;
  }
  return Object.freeze({ project, summarize });
})();
