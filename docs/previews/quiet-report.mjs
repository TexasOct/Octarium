/* Preview-only deterministic progress reports. Snapshot on open; no LLM,
   mutation, filesystem access, upload, provider sync, or invented completion dates. */
export const QuietReport = (() => {
  "use strict";
  const statusOrder = ["done", "active", "waiting", "planned"];
  // Imported/user-authored text is content, not Markdown syntax or executable HTML.
  const markdownText = (text) => String(text).replace(/[\r\n\t]+/g, " ").replace(/[\\`*_{}\[\]()<>#+.!|~-]/g, "\\$&");
  function selectItems(snapshot, scope, includeUndated) {
    if (scope === "selected") return snapshot.items.filter((item) => item.id === snapshot.selectedId);
    if (scope === "all") return snapshot.items;
    const visible = new Set(snapshot.filteredIds);
    let items = snapshot.items.filter((item) => visible.has(item.id));
    if (snapshot.view === "timeline") items = items.filter((item) => item.range
      ? item.range.start <= snapshot.end && item.range.end >= snapshot.start
      : includeUndated);
    return items;
  }
  function build(snapshot, options) {
    const items = selectItems(snapshot, options.scope, options.includeUndated);
    let scope = "全部事项 · 不应用侧栏筛选";
    if (options.scope === "selected") scope = "当前事项 · 不应用侧栏筛选";
    if (options.scope === "current") {
      scope = `当前筛选 · ${snapshot.filterDescription}`;
      if (snapshot.view === "timeline") scope += ` · 日期 ${snapshot.start} 至 ${snapshot.end}${options.includeUndated ? " · 含待安排" : " · 不含待安排"}`;
      else scope += " · 所有日期，含折叠分组";
    }
    const summary = Object.fromEntries(statusOrder.map((key) => [key, items.filter((item) => item.status === key).length]));
    const stepTotal = items.reduce((sum, item) => sum + item.steps.length, 0);
    const stepDone = items.reduce((sum, item) => sum + item.steps.filter((step) => step.done).length, 0);
    const overdue = items.filter((item) => item.overdue);
    const title = options.title.trim() || "规划进度报告";
    const sections = [];
    sections.push({ title: "概览", lines: [
      `共 ${items.length} 项 · 已完成 ${summary.done} · 进行中 ${summary.active} · 等待中 ${summary.waiting} · 待开始 ${summary.planned}`,
      `事项完成 ${summary.done}/${items.length}；步骤完成 ${stepDone}/${stepTotal}。二者独立，不合并为进度百分比。`,
      `逾期 ${overdue.length} 项；逾期按明确截止日期判断，不按计划跨度。`,
    ] });
    const risks = items.filter((item) => item.status === "waiting" || item.overdue).map((item) => {
      const details = [];
      if (item.status === "waiting") details.push(item.blocker || "等待原因未填写");
      if (item.overdue) details.push(`已过截止 ${item.deadline}`);
      return `${item.title}：${details.join("；")}`;
    });
    sections.push({ title: "需要关注", lines: risks.length ? risks : ["此范围内没有等待中或逾期事项。"] });
    for (const key of statusOrder) {
      const group = items.filter((item) => item.status === key);
      if (!group.length) continue;
      sections.push({ title: `${snapshot.statusLabels[key]} · ${group.length} 项`, items: group });
    }
    const candidates = items.filter((item) => item.status !== "done").map((item) => {
      const step = item.steps.find((entry) => !entry.done);
      if (step) return `${item.title}：${step.title}`;
      if (item.status === "waiting" && item.blocker) return `${item.title}：确认「${item.blocker}」`;
      return `${item.title}：待明确下一步`;
    });
    sections.push({ title: "待推进（依据未完成步骤，非新增承诺）", lines: candidates.length ? candidates : ["此范围内没有未完成事项。"] });
    if (options.note.trim()) sections.push({ title: "补充说明（手动填写）", lines: [options.note.trim()] });
    const markdown = [`# ${markdownText(title)}`, "", `截至 ${snapshot.asOf} · Asia/Shanghai · 本地预览快照`, "", markdownText(scope), "",
      "> 此报告只反映当前状态，不代表期间新增／完成。示例日期不是文件生成时间；来源数据未实时同步。", "",
      "> 默认不含来源账号、外部 ID、原始链接、会话正文及工时。事项标题、工作区和手动说明仍可能含敏感内容，请检查后分享。", ""];
    for (const section of sections) {
      markdown.push(`## ${markdownText(section.title)}`, "");
      if (section.lines) for (const line of section.lines) markdown.push(`- ${markdownText(line)}`);
      if (section.items) for (const item of section.items) {
        markdown.push(`- **${markdownText(item.title)}** — ${markdownText(item.timing)}`);
        markdown.push(`  - 来源：${markdownText(item.source)}；工作区：${markdownText(item.workspace)}`);
        if (item.deadline) markdown.push(`  - 截止：${markdownText(item.deadline)}`);
        if (item.steps.length) markdown.push(`  - 步骤：${item.steps.filter((step) => step.done).length}/${item.steps.length}`);
        if (options.detail === "handoff") {
          if (item.note) markdown.push(`  - 说明：${markdownText(item.note)}`);
          for (const step of item.steps) markdown.push(`  - [${step.done ? "x" : " "}] ${markdownText(step.title)}`);
          if (options.history) for (const entry of item.history.slice(0, 5)) markdown.push(`  - 本地记录：${markdownText(entry)}`);
        }
      }
      markdown.push("");
    }
    // Explicit allowlist: never serialize the task/source object wholesale.
    const exported = items.map((item) => {
      const value = { id: item.id, title: item.title, status: item.status, statusLabel: snapshot.statusLabels[item.status],
        workspace: item.workspace, source: item.source, localSchedule: item.schedule, effectiveDeadline: item.deadline || null,
        sourceTime: item.sourceTime, displayTime: item.timing, overdue: item.overdue,
        progress: { stepsDone: item.steps.filter((step) => step.done).length, stepsTotal: item.steps.length }, blocker: item.blocker || null,
        nextStep: item.steps.find((step) => !step.done)?.title || null };
      if (options.detail === "handoff") {
        value.note = item.note; value.steps = item.steps;
        if (options.history) value.history = item.history.slice(0, 5);
      }
      return value;
    });
    return { title, scope, items, sections, markdown: markdown.join("\n"), json: JSON.stringify({
      schema: "octarium.progress-report", version: 1, previewOnly: true, asOf: snapshot.asOf, timezone: "Asia/Shanghai",
      title, scope, format: options.detail, summary: { total: items.length, ...summary, stepsDone: stepDone, stepsTotal: stepTotal, overdue: overdue.length },
      note: options.note.trim(), items: exported,
      limitations: ["当前状态快照，不是期间变更记录", "不是可回导的事项导入格式", "来源账号、外部 ID、原始链接、会话正文、工时不在导出字段内"],
    }, null, 2) + "\n" };
  }
  function open({ el, button, openModal, snapshot, single = false, onBack }) {
    const body = el("div", "progress-report");
    const options = { scope: single ? "selected" : "current", detail: "brief", includeUndated: true, history: false, title: single ? "事项进度报告" : "规划进度报告", note: "" };
    body.append(el("p", "report-intro", "依据本地事项直接整理，不调用 AI。先检查报告，再复制或下载；不会向飞书、邮件或 GitHub 发送。"));
    const fields = el("div", "report-fields");
    function select(labelText, values, initial) {
      const label = el("label", "", labelText), node = el("select"); node.setAttribute("aria-label", labelText);
      for (const [value, text] of values) { const option = el("option", "", text); option.value = value; node.append(option); }
      node.value = initial; label.append(node); fields.append(label); return node;
    }
    const scopeOptions = [["current", "当前筛选与日期"], ["all", "全部事项"]];
    if (snapshot.items.some((item) => item.id === snapshot.selectedId)) scopeOptions.push(["selected", "当前事项"]);
    const scope = select("报告范围", scopeOptions, options.scope);
    const detail = select("报告内容", [["brief", "进度简报"], ["handoff", "详细交接"]], options.detail);
    body.append(fields);
    const toggles = el("div", "report-options");
    function checkbox(labelText, checked) {
      const label = el("label"), input = el("input"); input.type = "checkbox"; input.checked = checked;
      label.append(input, el("span", "", labelText)); toggles.append(label); return input;
    }
    const undated = checkbox("包含待安排事项", true);
    const history = checkbox("包含最近 5 条本地记录", false);
    body.append(toggles);
    const customization = el("details", "report-customize");
    customization.append(el("summary", "", "标题与补充说明"));
    const titleLabel = el("label", "", "报告标题"), title = el("input"); title.value = options.title; title.maxLength = 80; title.setAttribute("aria-label", "报告标题"); titleLabel.append(title);
    const noteLabel = el("label", "", "补充说明"), note = el("textarea"); note.maxLength = 1500; note.setAttribute("aria-label", "补充说明"); noteLabel.append(note);
    customization.append(titleLabel, noteLabel); body.append(customization);
    const count = el("p", "report-scope"); count.setAttribute("role", "status"); body.append(count);
    const modes = el("div", "report-modes"); modes.setAttribute("role", "group"); modes.setAttribute("aria-label", "报告查看方式");
    const previewButton = button("预览", null, () => setMode("preview")); previewButton.id = "report-preview-mode";
    const rawButton = button("Markdown 原文", null, () => setMode("raw")); rawButton.id = "report-raw-mode";
    modes.append(previewButton, rawButton); body.append(modes);
    const preview = el("article", "report-preview"); preview.tabIndex = 0; preview.setAttribute("aria-label", "进度报告预览");
    const raw = el("textarea", "report-raw"); raw.readOnly = true; raw.setAttribute("aria-label", "Markdown 报告原文"); raw.spellcheck = false;
    body.append(preview, raw);
    body.append(el("p", "report-privacy", "不导出账号、外部 ID、原始链接、会话正文或工时；标题、工作区与手动说明仍可能包含敏感信息。JSON 是进度快照，不是事项回导文件。"));
    const feedback = el("p", "report-feedback"); feedback.setAttribute("role", "status"); body.append(feedback);
    const actions = el("div", "report-actions");
    if (onBack) { const back = button("返回事项", null, onBack); back.className = "quiet-button"; actions.append(back); }
    let copying = false;
    const copy = button("复制 Markdown", "copy", async () => {
      const text = report.markdown;
      copying = true; copy.disabled = true;
      try {
        await navigator.clipboard.writeText(text);
        if (body.isConnected) feedback.textContent = "已复制 Markdown。";
      } catch {
        if (body.isConnected) { setMode("raw"); raw.focus(); raw.select(); feedback.textContent = "浏览器未允许复制。已选中原文，请按 ⌘ / Ctrl + C，或下载文件。"; }
      } finally { copying = false; copy.disabled = !report.items.length; }
    }); copy.id = "report-copy"; copy.className = "icon-button"; copy.title = "复制 Markdown";
    function download(format) {
      let url;
      try {
        const text = format === "md" ? report.markdown : report.json;
        const blob = new Blob([text], { type: format === "md" ? "text/markdown;charset=utf-8" : "application/json;charset=utf-8" });
        url = URL.createObjectURL(blob);
        const anchor = el("a"); anchor.href = url; anchor.download = `octarium-progress-${snapshot.asOf}.${format}`;
        document.body.append(anchor); anchor.click(); anchor.remove();
        feedback.textContent = `已请求下载 ${anchor.download}，请查看浏览器下载记录。`;
      } catch {
        feedback.textContent = "无法发起下载，请复制 Markdown。";
      } finally { if (url) setTimeout(() => URL.revokeObjectURL(url), 1000); }
    }
    const md = button("下载 .md", null, () => download("md")); md.id = "report-download-md"; md.className = "quiet-button";
    const json = button("导出 JSON", null, () => download("json")); json.id = "report-download-json"; json.className = "quiet-button";
    actions.append(copy, md, json); body.append(actions);
    let report, mode = "preview";
    function setMode(next) {
      mode = next; preview.hidden = mode !== "preview"; raw.hidden = mode !== "raw";
      previewButton.setAttribute("aria-pressed", String(mode === "preview")); rawButton.setAttribute("aria-pressed", String(mode === "raw"));
    }
    function paint() {
      options.scope = scope.value; options.detail = detail.value; options.includeUndated = undated.checked;
      options.history = history.checked && detail.value === "handoff"; options.title = title.value; options.note = note.value;
      undated.parentElement.hidden = options.scope !== "current" || snapshot.view !== "timeline";
      history.parentElement.hidden = options.detail !== "handoff";
      report = build(snapshot, options);
      count.textContent = `${report.items.length} 项 · ${report.scope}`;
      preview.replaceChildren();
      preview.append(el("h3", "", report.title), el("p", "", `截至 ${snapshot.asOf} · 本地预览状态快照`),
        el("p", "report-caveat", "不是期间新增／完成统计；不推断完成时间，来源未实时同步。"));
      if (!report.items.length) preview.append(el("p", "report-empty", "此范围没有事项。可切换到全部事项，或返回规划调整筛选。"));
      else for (const section of report.sections) {
        preview.append(el("h4", "", section.title));
        if (section.lines) { const list = el("ul"); for (const line of section.lines) list.append(el("li", "", line)); preview.append(list); }
        if (section.items) for (const item of section.items) {
          const row = el("section", "report-item");
          row.append(el("strong", "", item.title), el("p", "", `${item.timing} · ${item.workspace} · ${item.source}`));
          if (item.deadline) row.append(el("p", "", `截止：${item.deadline}`));
          if (item.steps.length) row.append(el("p", "", `步骤：${item.steps.filter((step) => step.done).length}/${item.steps.length}`));
          if (options.detail === "handoff") {
            if (item.note) row.append(el("p", "", item.note));
            for (const step of item.steps) row.append(el("p", "", `${step.done ? "✓" : "○"} ${step.title}`));
            if (options.history) for (const entry of item.history.slice(0, 5)) row.append(el("p", "report-record", entry));
          }
          preview.append(row);
        }
      }
      raw.value = report.markdown;
      for (const control of [copy, md, json]) control.disabled = !report.items.length;
      if (copying) copy.disabled = true;
      feedback.textContent = ""; setMode(mode);
    }
    for (const control of [scope, detail, undated, history]) control.addEventListener("change", paint);
    title.addEventListener("input", paint); note.addEventListener("input", paint);
    paint(); openModal("进度报告", body); scope.focus();
  }
  return { open };
})();
