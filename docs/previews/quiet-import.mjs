/* Preview import boundary, NOT provider API adapters. Services/export tools can
   produce this v1 bundle; samples never connect to accounts. No remote reads. */
export const QuietImport = (() => {
  "use strict";
  const providers = { feishu: "飞书", gmail: "Gmail", github: "GitHub", calendar: "日历" };
  const providerLabel = (provider) => Object.hasOwn(providers, provider) ? providers[provider] : provider;
  const kinds = { task: "任务", mail: "邮件", issue: "Issue", event: "日程" };
  const timeKinds = { received: "收到", updated: "更新", due: "截止", event: "日程" };
  const zone = "Asia/Shanghai";
  function validDate(value) {
    if (typeof value !== "string" || !/^20\d{2}-\d{2}-\d{2}$/.test(value)) return false;
    const parsed = Date.parse(`${value}T00:00:00Z`);
    return Number.isFinite(parsed) && new Date(parsed).toISOString().slice(0, 10) === value;
  }
  function validTime(value) {
    if (validDate(value)) return true;
    if (typeof value !== "string" || !/^20\d{2}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}(?:\.\d{1,3})?(?:Z|[+-]\d{2}:\d{2})$/.test(value)) return false;
    if (!validDate(value.slice(0, 10))) return false;
    return Number.isFinite(Date.parse(value)) && Number(value.slice(11, 13)) < 24 && Number(value.slice(14, 16)) < 60 && Number(value.slice(17, 19)) < 60;
  }
  function dateOf(value) {
    if (validDate(value)) return value;
    const parts = new Intl.DateTimeFormat("en-CA", { timeZone: zone, year: "numeric", month: "2-digit", day: "2-digit" }).formatToParts(new Date(value));
    const get = (type) => parts.find((part) => part.type === type).value;
    return `${get("year")}-${get("month")}-${get("day")}`;
  }
  function displayTime(value) {
    const date = dateOf(value);
    const label = `${Number(date.slice(5, 7))}/${Number(date.slice(8))}`;
    if (validDate(value)) return label;
    return `${label} ${new Intl.DateTimeFormat("zh-CN", { timeZone: zone, hour: "2-digit", minute: "2-digit", hourCycle: "h23" }).format(new Date(value))}`;
  }
  function timeLabel(time) {
    if (!time) return "无来源时间";
    const end = time.end ? ` – ${displayTime(time.end)}` : "";
    return `${timeKinds[time.kind]} ${displayTime(time.start)}${end}`;
  }
  const keyOf = (source) => JSON.stringify([source.provider, source.account, source.container, source.externalId]);
  const sampleBundle = () => ({ version: 1, items: [
    { provider: "feishu", account: "演示团队", container: "产品待办", externalId: "task-sync", kind: "task", title: "确认离线同步方案", note: "和产品团队确认冲突处理范围。", originalStatus: "待处理", time: { kind: "due", start: "2026-10-30" } },
    { provider: "gmail", account: "demo@example.com", container: "收件箱", externalId: "mail-review", kind: "mail", title: "回复搜索体验评审意见", note: "邮件时间是收到时间，不是完成期限。", originalStatus: "未读", time: { kind: "received", start: "2026-10-28T09:20:00+08:00" } },
    { provider: "github", account: "演示账号", container: "moss/notes", externalId: "issue-42", kind: "issue", title: "#42 修复标签切换后的焦点丢失", note: "Issue 的更新时间只作为来源记录，不自动成为截止时间。", originalStatus: "Open", time: { kind: "updated", start: "2026-10-27T17:30:00+08:00" } },
    { provider: "calendar", account: "演示账号", container: "工作日历", externalId: "review-20261028", kind: "event", title: "搜索体验设计评审", note: "先阅读反馈，再讨论键盘路径。日程时间来自源服务；本地排期独立。", originalStatus: "已确认", time: { kind: "event", start: "2026-10-28T14:00:00+08:00", end: "2026-10-28T14:45:00+08:00" } },
    { provider: "calendar", account: "演示账号", container: "工作日历", externalId: "release-20261030", kind: "event", title: "发布验收窗口", note: "全天、多日示例。标准化 JSON 的全天结束日包含在范围中。", originalStatus: "已确认", time: { kind: "event", start: "2026-10-30", end: "2026-11-02" } },
  ] });
  function normalize(bundle) {
    if (!bundle || bundle.version !== 1 || !Array.isArray(bundle.items)) throw new Error("需要 version: 1 和 items 数组。请先查看 JSON 格式示例。");
    if (!bundle.items.length || bundle.items.length > 100) throw new Error("每批需包含 1–100 条事项。");
    const seen = new Set();
    const string = (value, label, max, optional = false) => {
      if (optional && (value === undefined || value === "")) return "";
      if (typeof value !== "string" || !value.trim() || value.length > max) throw new Error(`${label}需为 1–${max} 字符的文本。`);
      return value.trim();
    };
    return bundle.items.map((raw, ix) => {
      try {
        if (!raw || typeof raw !== "object") throw new Error("事项必须是对象。");
        if (typeof raw.provider !== "string" || !/^[a-z][a-z0-9-]{0,39}$/.test(raw.provider)) throw new Error("来源标识需为小写字母开头的 1–40 位字母、数字或短横线。");
        if (!Object.hasOwn(kinds, raw.kind)) throw new Error("事项类型需为 task、mail、issue 或 event。");
        const source = {
          provider: raw.provider, kind: raw.kind,
          account: string(raw.account, "账号标识", 120), container: string(raw.container, "容器标识", 160),
          externalId: string(raw.externalId, "外部 ID", 240),
          originalStatus: string(raw.originalStatus, "原始状态", 80, true),
          url: "", time: null,
        };
        if (raw.url) {
          const url = new URL(string(raw.url, "原始链接", 2048));
          if (!["https:", "http:"].includes(url.protocol) || url.username || url.password) throw new Error("原始链接只能使用不含凭据的 HTTP(S) 地址。");
          source.url = url.href;
        }
        if (raw.time != null) {
          const time = raw.time;
          if (!Object.hasOwn(timeKinds, time.kind) || !validTime(time.start)) throw new Error("时间需为有效 YYYY-MM-DD 或带时区偏移的 RFC3339 时间。");
          if (time.kind === "event") {
            if (!validTime(time.end) || validDate(time.start) !== validDate(time.end)) throw new Error("日程起止需同时为全天日期，或同时为带时区的时间。");
            if (time.end < time.start && validDate(time.start)) throw new Error("日程结束日不能早于开始日。");
            if (!validDate(time.start) && Date.parse(time.end) <= Date.parse(time.start)) throw new Error("日程结束时间必须晚于开始时间。");
          } else if (time.end) throw new Error("仅日程类型时间可以包含结束时间。");
          source.time = { kind: time.kind, start: time.start, end: time.end || "" };
        }
        const title = string(raw.title, "标题", 80);
        const note = string(raw.note, "说明", 800, true);
        const key = keyOf(source);
        const duplicateInFile = seen.has(key);
        seen.add(key);
        return { title, note, source, duplicateInFile, error: "", row: ix + 1 };
      } catch (error) {
        return { title: `第 ${ix + 1} 条`, error: error.message, row: ix + 1 };
      }
    });
  }
  function makeTask(candidate, id) {
    return { id, title: candidate.title, note: candidate.note, source: structuredClone(candidate.source),
      workspace: "", status: "planned", schedule: null, deadline: "", minutes: 0, workedDays: 0, steps: [],
      history: [`10/28 · 从${providerLabel(candidate.source.provider)}导入快照；未同步源状态`] };
  }
  function create({ el, button, openModal, importedKeys, onImport }) {
    function open() {
      let mode = "all", candidates = [], selected = new Set(), revision = 0;
      const body = el("div", "import-panel");
      body.append(el("p", "", "从不同来源收集到同一份规划。当前使用示例或本地 JSON，不连接账号、不回写源服务。"));
      const sourceLabel = el("label", "", "导入来源");
      const select = el("select"); select.setAttribute("aria-label", "导入来源");
      for (const [value, label] of [["all", "所有来源 · 示例"], ...Object.entries(providers).map(([key, name]) => [key, `${name} · 示例`]), ["file", "本地标准化 JSON"]]) {
        const option = el("option", "", label); option.value = value; select.append(option);
      }
      sourceLabel.append(select); body.append(sourceLabel);
      const fileLabel = el("label", "", "选择 JSON 文件（最多 256 KB）");
      const file = el("input"); file.type = "file"; file.accept = ".json,application/json"; file.setAttribute("aria-label", "选择 JSON 文件");
      fileLabel.append(file); body.append(fileLabel); fileLabel.hidden = true;
      const format = el("details", "import-format");
      format.append(el("summary", "", "JSON 格式与时间规则"));
      format.append(el("p", "", "这是 Octarium 的标准化格式，不是服务商原始导出。其他应用可使用独立 provider 标识（如 linear）。适配器需保留账号、容器和外部 ID；重复日程实例需独立 ID。日期支持 2000–2099；时间戳必须带偏移。全天日程结束日包含在范围中。"));
      format.append(el("pre", "", JSON.stringify({ version: 1, items: [sampleBundle().items[1]] }, null, 2)));
      body.append(format);
      const message = el("p", "import-message"); message.setAttribute("role", "status");
      const list = el("div", "import-list"); list.setAttribute("aria-label", "待导入事项");
      const policy = el("p", "import-policy", "仅添加新事项。相同来源 + 账号 + 容器 + 外部 ID 会跳过；不覆盖本地修改。源时间与本地计划独立，导入后默认待开始。");
      const actions = el("div", "dialog-actions");
      const cancel = button("取消", null, () => document.querySelector("#modal").close()); cancel.className = "quiet-button";
      const confirm = button("导入", null, () => {
        const existing = importedKeys();
        const chosen = candidates.filter((candidate, ix) => selected.has(ix) && !candidate.error && !candidate.duplicateInFile && !existing.has(keyOf(candidate.source)));
        if (!chosen.length) { paint(); return; }
        onImport(chosen);
        document.querySelector("#modal").close();
      });
      confirm.className = "quiet-button plan-commit"; confirm.id = "import-confirm";
      actions.append(cancel, confirm); body.append(message, list, policy, actions);
      function updateCount() {
        confirm.disabled = !selected.size;
        confirm.textContent = `导入 ${selected.size} 项`;
        confirm.setAttribute("aria-label", `导入 ${selected.size} 项`);
      }
      function paint(error = "") {
        list.replaceChildren(); selected.clear();
        const existing = importedKeys();
        let repeats = 0, invalid = 0;
        candidates.forEach((candidate, ix) => {
          const row = el("label", "import-row");
          const checkbox = el("input"); checkbox.type = "checkbox";
          const text = el("span", "import-row-text");
          text.append(el("strong", "", candidate.title));
          let reason = candidate.error;
          if (reason) invalid++;
          else if (candidate.duplicateInFile || existing.has(keyOf(candidate.source))) { reason = "已存在 · 将跳过"; repeats++; }
          if (!candidate.error) {
            const source = candidate.source;
            text.append(el("span", "", `${providerLabel(source.provider)} · ${kinds[source.kind]} · ${source.container}`));
            text.append(el("span", "", timeLabel(source.time)));
          }
          checkbox.disabled = Boolean(reason); checkbox.checked = !reason;
          if (!reason) selected.add(ix);
          if (reason) text.append(el("span", "import-row-reason", reason));
          checkbox.setAttribute("aria-label", `导入 ${candidate.title}`);
          checkbox.addEventListener("change", () => { if (checkbox.checked) selected.add(ix); else selected.delete(ix); updateCount(); });
          row.append(checkbox, text); list.append(row);
        });
        message.textContent = error || `${candidates.length} 项 · ${repeats} 项重复 · ${invalid} 项无效 · 显示时区 ${zone}`;
        updateCount();
      }
      function loadSamples() {
        revision++;
        mode = select.value;
        fileLabel.hidden = mode !== "file";
        candidates = [];
        if (mode !== "file") {
          const bundle = sampleBundle();
          if (mode !== "all") bundle.items = bundle.items.filter((item) => item.provider === mode);
          candidates = normalize(bundle);
        }
        file.value = "";
        paint(mode === "file" ? "选择文件后，先检查内容，再确认导入。文件只在当前页面读取。" : "");
      }
      select.addEventListener("change", loadSamples);
      file.addEventListener("change", async () => {
        const chosen = file.files[0], token = ++revision;
        candidates = []; paint("正在读取文件…");
        if (!chosen) { paint("未选择文件。"); return; }
        if (chosen.size > 256 * 1024) { paint("文件超过 256 KB，请拆分后再导入。"); return; }
        try {
          const text = await chosen.text();
          if (token !== revision || !body.isConnected || !document.querySelector("#modal").open) return;
          candidates = normalize(JSON.parse(text));
          paint();
        } catch (error) {
          if (token !== revision || !body.isConnected) return;
          candidates = [];
          paint(`无法读取：${error.message}`);
        }
      });
      loadSamples();
      openModal("导入事项", body);
      select.focus();
    }
    return { open };
  }
  return { create, normalize, makeTask, keyOf, sampleBundle, providers, providerLabel, kinds, timeLabel, dateOf, validDate, zone };
})();
