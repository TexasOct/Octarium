/* PREVIEW ONLY: compare project navigation, a week timeline and vertical status
   lanes in the existing Quiet shell. One in-memory task model; no persistence,
   scheduling service or Agent execution. Demo clock: 2026-10-28, calendar days
   are UTC date-only values (not elapsed work). Remove/rewrite after evaluation. */
import { QuietImport as imports } from "./quiet-import.mjs";
import { QuietSchedule as schedules } from "./quiet-schedule.mjs";
import { QuietReport } from "./quiet-report.mjs";
import { QuietCalendar } from "./quiet-calendar.mjs";

export const QuietPlanner = (() => {
  "use strict";
  const DAY = 86400000;
  const TODAY = "2026-10-28";
  const WEEK = "2026-10-26";
  const statuses = {
    planned: { label: "待开始", icon: "clock" },
    active: { label: "进行中", icon: "loader" },
    waiting: { label: "等待中", icon: "warning" },
    done: { label: "已完成", icon: "check" },
  };
  const dateValue = (date) => Date.parse(`${date}T00:00:00Z`);
  const shift = (date, days) => new Date(dateValue(date) + days * DAY).toISOString().slice(0, 10);
  const distance = (a, b) => Math.round((dateValue(b) - dateValue(a)) / DAY);
  const shortDate = (date) => `${Number(date.slice(5, 7))}/${Number(date.slice(8))}`;
  const spanLabel = (task) => schedules.describe(task.schedule);
  const sourceLabel = (task) => task.source ? imports.providerLabel(task.source.provider) : "本地";
  function timeRange(task) {
    if (task.schedule) return schedules.range(task.schedule);
    if (task.deadline) return { start: task.deadline, end: task.deadline };
    const time = task.source?.time;
    if (!time) return null;
    let end = time.end || time.start;
    // Timed events end exclusively; an event ending at midnight does not occupy the next day.
    if (time.kind === "event" && !imports.validDate(time.start)) end = new Date(Date.parse(end) - 1).toISOString();
    return { start: imports.dateOf(time.start), end: imports.dateOf(end) };
  }
  function timeLabel(task) {
    if (task.schedule) return `计划 ${spanLabel(task)}`;
    if (task.deadline) return `截止 ${shortDate(task.deadline)}`;
    if (task.source?.time) return imports.timeLabel(task.source.time);
    return "待安排";
  }
  function dueDate(task) {
    if (task.deadline) return task.deadline;
    if (task.source?.time?.kind === "due") return imports.dateOf(task.source.time.start);
    return "";
  }
  const overdue = (task) => dueDate(task) && dueDate(task) < TODAY && task.status !== "done";
  const stepsDone = (task) => task.steps.filter((step) => step.done).length;
  const fixtures = () => [
    { id: "tags", title: "完善标签筛选体验", workspace: "search", status: "active", schedule: { kind: "all-day", start: "2026-10-26", end: "2026-10-29" }, deadline: "2026-10-29", minutes: 130, workedDays: 3,
      note: "切换标签时保留搜索词，让键盘和鼠标都能顺畅完成筛选。", blocker: "",
      steps: [{ title: "确认筛选与搜索组合规则", done: true }, { title: "完成标签切换", done: true }, { title: "补充键盘回归", done: false }],
      history: ["10/28 · 完成标签切换，继续键盘回归", "10/26 · 开始任务"] },
    { id: "sync", title: "确认笔记同步边界", workspace: "notes", status: "waiting", schedule: { kind: "all-day", start: "2026-10-26", end: "2026-10-27" }, deadline: "2026-10-27", minutes: 35, workedDays: 1,
      note: "先明确离线编辑与冲突处理的范围，再继续实现。", blocker: "等待同步接口约定",
      steps: [{ title: "列出冲突场景", done: true }, { title: "确认接口约定", done: false }],
      history: ["10/27 · 等待同步接口约定", "10/26 · 整理冲突场景"] },
    { id: "capture", title: "探索快速收集入口", workspace: "", status: "planned", schedule: null, deadline: "", minutes: 0, workedDays: 0,
      note: "一个还没有排期的想法，暂时不创建工作区。", blocker: "",
      steps: [{ title: "梳理使用场景", done: false }], history: ["10/28 · 加入待规划"] },
  ];

  function create({ host, el, button, icon, openModal, workspaces, projects, createWorkspace, openWorkspace, onViewChange }) {
    const params = new URLSearchParams(location.search);
    let view = params.get("view") === "status" ? "status" : "timeline";
    const sourceFixtures = imports.normalize(imports.sampleBundle()).slice(1, 4).map((entry, ix) => imports.makeTask(entry, `source-${ix}`));
    let tasks = [...fixtures(), ...sourceFixtures];
    let selected = "tags", week = WEEK, day = "", query = "", scope = "";
    let serial = 0, undo = null, feedback = "", dragId = null;
    const collapsed = new Set(["done"]);
    const workspaceLabel = (id) => {
      const space = workspaces().find((entry) => entry.id === id);
      return space ? `${space.project} / ${space.name}` : "未关联工作区";
    };
    const taskById = (id) => tasks.find((task) => task.id === id);
    const action = (label, id, run, className = "") => {
      const node = button(label, null, run);
      node.id = id;
      node.className = className;
      return node;
    };
    const glyphButton = (label, glyph, id, run) => {
      const node = button(label, glyph, run);
      node.id = id;
      node.className = "icon-button";
      node.title = label;
      return node;
    };
    function commit(message, mutate, focusId) {
      undo = { tasks: structuredClone(tasks), selected };
      mutate();
      feedback = message;
      render(focusId);
    }
    function log(task, text) {
      task.history.unshift(`10/28 · ${text}`);
    }
    function setStatus(id, status, focusId) {
      const task = taskById(id);
      if (!task || task.status === status) return;
      commit(`「${task.title}」已移至${statuses[status].label}`, () => {
        task.status = status;
        log(task, `状态改为${statuses[status].label}`);
        collapsed.delete(status);
      }, focusId);
    }
    function moveDate(id, date) {
      const task = taskById(id);
      if (!task || (task.schedule && schedules.range(task.schedule).start === date)) return;
      const next = schedules.move(task.schedule, date);
      if (!schedules.validSchedule(next)) { feedback = "移动后的排期超出 2000–2099 年范围"; render(); return; }
      // Only local plans move. Source timestamps and deadlines remain intact.
      commit(`「${task.title}」本地计划已移至 ${shortDate(date)}；截止与来源时间不变`, () => {
        task.schedule = next;
        log(task, `排期改为 ${spanLabel(task)}`);
      }, `plan-day-${date}`);
    }
    function addDropTarget(node, run) {
      node.addEventListener("dragover", (event) => {
        if (!dragId) return;
        event.preventDefault();
        event.dataTransfer.dropEffect = "move";
        node.classList.add("plan-drop-target");
      });
      node.addEventListener("dragleave", (event) => {
        if (!node.contains(event.relatedTarget)) node.classList.remove("plan-drop-target");
      });
      node.addEventListener("drop", (event) => {
        event.preventDefault();
        node.classList.remove("plan-drop-target");
        const id = dragId;
        dragId = null;
        if (id) run(id);
      });
    }
    function filtered() {
      const search = query.trim().toLocaleLowerCase();
      return tasks.filter((task) => (!scope || (task.source?.provider || "__local") === scope) &&
        `${task.title} ${sourceLabel(task)} ${workspaceLabel(task.workspace)} ${task.blocker}`.toLocaleLowerCase().includes(search));
    }
    function statusMark(status) {
      const mark = el("span", `plan-status-icon is-${status}`);
      mark.append(icon(statuses[status].icon));
      mark.setAttribute("aria-hidden", "true");
      return mark;
    }
    function chooseTask(id) {
      selected = id;
      render(`plan-task-${id}`);
      taskDetails(id);
    }
    function taskRow(task) {
      const row = action(task.title, `plan-task-${task.id}`, () => chooseTask(task.id), "plan-task");
      row.setAttribute("aria-pressed", String(selected === task.id));
      row.draggable = true;
      row.dataset.taskId = task.id;
      row.dataset.status = task.status;
      row.setAttribute("aria-label", `${task.title}，${sourceLabel(task)}，${statuses[task.status].label}，${timeLabel(task)}${overdue(task) ? "，已逾期" : ""}，详情`);
      row.textContent = "";
      const title = el("span", "plan-task-title");
      title.append(statusMark(task.status), el("span", "", task.title));
      const meta = el("span", "plan-task-meta");
      meta.append(el("span", "plan-source-name", sourceLabel(task)), el("span", "", timeLabel(task)));
      row.append(title, meta);
      if (overdue(task)) row.append(el("span", "plan-overdue", `逾期 ${distance(dueDate(task), TODAY)} 天`));
      row.addEventListener("dragstart", (event) => {
        dragId = task.id;
        event.dataTransfer.effectAllowed = "move";
        event.dataTransfer.setData("text/plain", task.id);
        row.classList.add("is-dragging");
        host.classList.add("is-dragging-task");
      });
      row.addEventListener("dragend", () => {
        dragId = null;
        host.classList.remove("is-dragging-task");
        host.querySelectorAll(".plan-drop-target,.is-dragging").forEach((node) => node.classList.remove("plan-drop-target", "is-dragging"));
      });
      return row;
    }
    function emptyList(parent, message) {
      const empty = el("div", "plan-empty");
      empty.append(icon("calendar"), el("p", "", message));
      empty.append(action("新建事项…", "plan-empty-add", () => taskForm(), "quiet-button"));
      if (query || scope) empty.append(action("清除筛选", "plan-clear-filter", () => {
        query = ""; scope = ""; render("plan-search");
      }, "quiet-button"));
      parent.append(empty);
    }
    function renderTimeline(list) {
      const matches = filtered();
      const start = day || week, end = day || shift(week, 6);
      const scheduled = matches.filter((task) => {
        const range = timeRange(task);
        return range && range.start <= end && range.end >= start;
      });
      scheduled.sort((a, b) => timeRange(a).start.localeCompare(timeRange(b).start) || a.id.localeCompare(b.id));
      const heading = el("div", "plan-list-heading");
      let rangeTitle = week === WEEK ? "本周事项" : "当周事项";
      if (day) rangeTitle = `${shortDate(day)} 的安排`;
      heading.append(el("span", "", rangeTitle), el("span", "", `${scheduled.length} 项`));
      list.append(heading);
      for (const task of scheduled) list.append(taskRow(task));
      if (!scheduled.length) emptyList(list, day ? "这一天没有事项" : "这一周没有事项");
      const unscheduled = matches.filter((task) => !timeRange(task));
      if (unscheduled.length) {
        const section = el("section", "plan-unscheduled");
        const label = el("div", "plan-list-heading");
        label.append(el("span", "", "待安排"), el("span", "", `${unscheduled.length} 项`));
        section.append(label);
        for (const task of unscheduled) section.append(taskRow(task));
        list.append(section);
      }
    }
    function renderStatus(list) {
      const matches = filtered();
      if (!matches.length) emptyList(list, "没有符合筛选条件的事项");
      for (const status of ["active", "waiting", "planned", "done"]) {
        const info = statuses[status];
        const group = el("section", "plan-lane");
        group.dataset.lane = status;
        const items = matches.filter((task) => task.status === status);
        const toggle = action(info.label, `plan-lane-${status}`, () => {
          if (collapsed.has(status)) collapsed.delete(status);
          else collapsed.add(status);
          render(`plan-lane-${status}`);
        }, "plan-lane-heading");
        toggle.textContent = "";
        toggle.setAttribute("aria-expanded", String(!collapsed.has(status)));
        toggle.setAttribute("aria-controls", `plan-lane-body-${status}`);
        toggle.append(statusMark(status), el("span", "", info.label), el("span", "plan-count", String(items.length)), icon("chevron"));
        const body = el("div", "plan-lane-body");
        body.id = `plan-lane-body-${status}`;
        body.hidden = collapsed.has(status);
        for (const task of items) body.append(taskRow(task));
        if (!items.length) body.append(el("p", "plan-lane-empty", "暂无任务 · 可拖到这里"));
        group.append(toggle, body);
        addDropTarget(group, (id) => setStatus(id, status, `plan-task-${id}`));
        list.append(group);
      }
    }
    function renderWeek(parent) {
      const toolbar = el("div", "plan-week-toolbar");
      const heading = el("strong", "", `${shortDate(week)} – ${shortDate(shift(week, 6))}`);
      heading.setAttribute("aria-live", "polite");
      toolbar.append(heading, action("本周", "plan-this-week", () => { week = WEEK; day = ""; render("plan-this-week"); }, "plan-small-button"));
      toolbar.append(glyphButton("上一周", "chevron-left", "plan-prev-week", () => { week = shift(week, -7); day = ""; render("plan-prev-week"); }));
      toolbar.append(glyphButton("下一周", "chevron", "plan-next-week", () => { week = shift(week, 7); day = ""; render("plan-next-week"); }));
      toolbar.append(glyphButton("展开周排期画布…", "expand", "plan-calendar-open", calendarDialog));
      const strip = el("div", "plan-week-strip");
      strip.setAttribute("role", "group");
      strip.setAttribute("aria-label", "选择日期筛选；拖入事项可设置本地计划，不修改来源时间");
      const matches = filtered();
      ["一", "二", "三", "四", "五", "六", "日"].forEach((label, ix) => {
        const date = shift(week, ix);
        const count = matches.filter((task) => {
          const range = timeRange(task);
          return range && range.start <= date && range.end >= date;
        }).length;
        const control = action(`${shortDate(date)}，周${label}，${count} 项事项${date === TODAY ? "，示例今天" : ""}`, `plan-day-${date}`, () => { day = day === date ? "" : date; render(`plan-day-${date}`); }, "plan-day");
        control.textContent = "";
        control.setAttribute("aria-pressed", String(day === date));
        if (date === TODAY) control.classList.add("is-today");
        control.append(el("span", "plan-day-name", label), el("strong", "", String(Number(date.slice(8)))));
        addDropTarget(control, (id) => moveDate(id, date));
        strip.append(control);
      });
      const all = action("整周", "plan-whole-week", () => { day = ""; render("plan-whole-week"); }, "plan-small-button");
      all.hidden = !day;
      toolbar.append(all);
      parent.append(toolbar, strip);
    }
    function calendarDialog() {
      QuietCalendar.open({ el, button, openModal,
        snapshot: () => ({ week, currentWeek: WEEK, today: TODAY, selected, hasUndo: Boolean(undo), feedback,
          items: tasks.map((task) => ({ ...task, timing: timeLabel(task), sourceLabel: sourceLabel(task) })) }),
        onWeek: (next) => { week = next; day = ""; render(); },
        onEdit: (id, onReturn) => {
          const task = taskById(id); selected = id;
          const seed = task.schedule || (task.source?.time?.kind === "event" ? schedules.fromSource(task.source.time) : null);
          scheduleDialog(id, { onReturn, seed });
        },
        onCreate: (seed, onReturn) => taskForm(undefined, { seed, onReturn }),
        onPlace: (id, date, hour) => {
          const task = taskById(id); if (!task) return;
          const base = task.schedule || (task.source?.time?.kind === "event" ? schedules.fromSource(task.source.time) : null);
          let next;
          if (hour === null) {
            const days = base?.kind === "all-day" ? distance(base.start, base.end) : 0;
            next = { kind: "all-day", start: date, end: shift(date, days) };
          } else {
            const start = Date.parse(`${date}T${String(hour).padStart(2, "0")}:00:00+08:00`);
            const duration = base?.kind === "timed" ? Date.parse(base.end) - Date.parse(base.start) : 3600000;
            next = { kind: "timed", start: new Date(start).toISOString(), end: new Date(start + duration).toISOString() };
          }
          if (!schedules.validSchedule(next)) { feedback = "排期超出支持日期，请通过编辑调整。"; render(); return; }
          commit(`已安排「${task.title}」；仅修改本地排期`, () => { task.schedule = next; selected = id; log(task, `画布排期：${spanLabel(task)}`); });
        },
        onClear: (id) => {
          const task = taskById(id); if (!task?.schedule) return;
          commit(`已清除「${task.title}」的本地排期；截止和来源不变`, () => { task.schedule = null; log(task, "清除本地排期"); });
        },
        onUndo: () => {
          if (!undo) return; tasks = undo.tasks; selected = undo.selected; undo = null; feedback = "已撤销上一次修改"; render();
        },
      });
    }
    const importer = imports.create({
      el, button, openModal,
      importedKeys: () => new Set(tasks.filter((task) => task.source).map((task) => imports.keyOf(task.source))),
      onImport: (candidates) => commit(`已导入 ${candidates.length} 项；未连接或修改源服务`, () => {
        const added = candidates.map((candidate) => imports.makeTask(candidate, `import-${++serial}`));
        tasks.push(...added); selected = added[0].id;
        query = ""; scope = ""; day = ""; view = "status"; collapsed.delete("planned");
        onViewChange(view);
      }),
    });
    function focusSelection() {
      const row = document.querySelector(`#plan-task-${CSS.escape(selected)}`);
      if (row && row.getClientRects().length) row.focus();
      else document.querySelector("#plan-search")?.focus();
    }
    function reportDialog(single = false) {
      // Capture once: report controls are a read-only projection, never a task
      // mutation or an undo entry. Source credentials/identifiers stay out.
      const source = scope === "__local" ? "本地" : imports.providerLabel(scope);
      const filterDescription = `${scope ? `来源 ${source}` : "所有来源"}${query.trim() ? ` · 搜索「${query.trim()}」` : ""}`;
      const snapshot = structuredClone({
        asOf: TODAY, selectedId: selected, view, start: day || week, end: day || shift(week, 6),
        filterDescription, filteredIds: filtered().map((task) => task.id),
        statusLabels: Object.fromEntries(Object.entries(statuses).map(([key, info]) => [key, info.label])),
        items: tasks.map((task) => ({
          id: task.id, title: task.title, status: task.status, note: task.note, blocker: task.blocker,
          workspace: workspaceLabel(task.workspace), source: sourceLabel(task), sourceTime: task.source?.time || null,
          schedule: task.schedule, deadline: dueDate(task), timing: timeLabel(task), range: timeRange(task),
          overdue: Boolean(overdue(task)), steps: task.steps, history: task.history,
        })),
      });
      QuietReport.open({ el, button, openModal, snapshot, single,
        onBack: single ? () => {
          taskDetails(snapshot.selectedId);
          document.querySelector("#plan-item-report").focus();
        } : null });
    }
    function render(focusId) {
      const focused = host.contains(document.activeElement) ? document.activeElement : null;
      const restore = focusId || focused?.id;
      const caret = focused?.id === "plan-search" ? focused.selectionStart : null;
      const scroll = host.querySelector(".plan-scroll")?.scrollTop || 0;
      host.replaceChildren();
      host.className = "planner";
      const controls = el("div", "plan-controls");
      const switcher = el("div", "plan-view-switch");
      switcher.setAttribute("role", "group"); switcher.setAttribute("aria-label", "规划视图");
      for (const [value, label, glyph] of [["timeline", "时间", "calendar"], ["status", "状态", "columns"]]) {
        const control = action(label, `plan-view-${value}`, () => { view = value; onViewChange(view); render(`plan-view-${value}`); }, "");
        control.setAttribute("aria-pressed", String(view === value));
        control.prepend(icon(glyph));
        switcher.append(control);
      }
      const filters = el("div", "plan-filters");
      const searchLabel = el("label", "plan-search-field");
      const input = el("input"); input.type = "search"; input.id = "plan-search"; input.placeholder = "搜索事项"; input.value = query;
      input.setAttribute("aria-label", "搜索事项");
      input.addEventListener("input", () => { query = input.value; render(); });
      searchLabel.append(icon("search"), input);
      const select = el("select"); select.id = "plan-scope"; select.setAttribute("aria-label", "筛选来源");
      const providers = new Set([...Object.keys(imports.providers), ...tasks.filter((task) => task.source).map((task) => task.source.provider)]);
      for (const entry of [{ id: "", name: "所有来源" }, { id: "__local", name: "本地" }, ...[...providers].map((id) => ({ id, name: imports.providerLabel(id) }))]) {
        const option = el("option", "", entry.name); option.value = entry.id; select.append(option);
      }
      select.value = scope; select.addEventListener("change", () => { scope = select.value; render("plan-scope"); });
      filters.append(searchLabel, select);
      const viewTools = el("div", "plan-view-tools");
      viewTools.append(switcher, glyphButton("进度报告…", "report", "plan-report", () => reportDialog()));
      controls.append(viewTools, filters);
      if (view === "timeline") renderWeek(controls);
      const viewport = el("div", "plan-scroll");
      viewport.tabIndex = 0; viewport.setAttribute("aria-label", "事项列表");
      const list = el("div", "plan-list");
      if (view === "timeline") renderTimeline(list); else renderStatus(list);
      viewport.append(list);
      host.append(controls, viewport);
      const undoRow = el("div", "plan-feedback");
      const message = el("span", "", feedback); message.setAttribute("role", "status");
      undoRow.append(message);
      if (undo) undoRow.append(action("撤销", "plan-undo", () => {
        tasks = undo.tasks; selected = undo.selected; undo = null; feedback = "已撤销上一次修改"; render("plan-search");
      }, "plan-small-button"));
      undoRow.hidden = !feedback;
      host.append(undoRow, el("p", "plan-demo-note", "示例 10/28 · UTC+8 · 刷新重置"));
      viewport.scrollTop = scroll;
      if (restore) (document.querySelector(`#${CSS.escape(restore)}`) || document.querySelector("#plan-search"))?.focus({ preventScroll: true });
      if (caret !== null && document.activeElement?.id === "plan-search") document.activeElement.setSelectionRange(caret, caret);
    }
    // One inline picker for immediate detail changes and uncommitted form drafts.
    // Workspace identity/session creation remains owned by quiet-workspace.mjs.
    function workspacePicker({ value = "", defaultName, onChange, draft = false }) {
      let selectedWorkspace = value;
      const section = el("section", "workspace-picker");
      const label = el("label", "workspace-picker-label", "工作区");
      label.htmlFor = "plan-workspace-select";
      const row = el("div", "workspace-picker-row");
      const select = el("select"); select.id = "plan-workspace-select";
      select.setAttribute("aria-label", "关联工作区");
      const open = glyphButton("打开工作区", "open", "plan-open-workspace", () => {
        if (!selectedWorkspace) return;
        openWorkspace(selectedWorkspace);
        document.querySelector("#modal").close();
      });
      // A draft must be saved/cancelled explicitly, not lost through navigation.
      open.hidden = draft;
      const toggle = glyphButton("新建工作区…", "plus", "plan-create-workspace", () => showCreation(creation.hidden));
      toggle.setAttribute("aria-controls", "workspace-create-fields");
      row.append(select, open, toggle);
      const hint = el("p", "workspace-picker-hint", draft ? "选择随事项保存；新建的工作区会立即保留。" : "选择即关联，不切换当前会话；选择「未关联」可取消。");
      const creation = el("div", "workspace-create-fields"); creation.id = "workspace-create-fields";
      function field(text, tag, parent) {
        const holder = el("label", "", text), input = el(tag);
        input.setAttribute("aria-label", text); holder.append(input); parent.append(holder); return input;
      }
      const project = field("所属项目", "select", creation);
      function refreshProjects(preferred) {
        project.replaceChildren();
        for (const item of projects()) { const option = el("option", "", item.name); option.value = item.id; project.append(option); }
        const newProject = el("option", "", "新建项目…"); newProject.value = "__new"; project.append(newProject);
        project.value = preferred || projects()[0]?.id || "__new";
      }
      refreshProjects(workspaces().find((space) => space.id === selectedWorkspace)?.projectId);
      const projectName = field("新项目名称", "input", creation); projectName.maxLength = 60;
      const name = field("工作区名称", "input", creation); name.maxLength = 60; name.value = defaultName.slice(0, 60);
      const error = el("p", "workspace-create-error"); error.setAttribute("role", "alert");
      creation.append(el("p", "workspace-picker-hint", "仅创建本地预览工作区，不创建本机目录或启动 Agent。"), error);
      const actions = el("div", "workspace-create-actions");
      const cancel = action("取消新建", "workspace-create-cancel", () => { showCreation(false); toggle.focus(); }, "quiet-button");
      const commitCreation = action(draft ? "创建并选择" : "创建并关联", "workspace-create-confirm", () => {
        if (!name.value.trim()) { error.textContent = "请输入工作区名称。"; name.focus(); return; }
        if (project.value === "__new" && !projectName.value.trim()) { error.textContent = "请输入项目名称。"; projectName.focus(); return; }
        try {
          const space = createWorkspace({ projectId: project.value === "__new" ? "" : project.value, projectName: projectName.value, name: name.value });
          selectedWorkspace = space.id;
          refreshProjects(space.projectId);
          refresh(); showCreation(false);
          onChange(space.id, true);
          select.focus();
        } catch (failure) {
          error.textContent = failure.message;
        }
      }, "quiet-button plan-commit");
      actions.append(cancel, commitCreation); creation.append(actions);
      function showProjectName() { projectName.parentElement.hidden = project.value !== "__new"; }
      project.addEventListener("change", () => { showProjectName(); error.textContent = ""; });
      creation.addEventListener("input", () => { error.textContent = ""; });
      creation.addEventListener("keydown", (event) => {
        if (event.key === "Enter" && !event.isComposing && event.target instanceof HTMLInputElement) {
          event.preventDefault(); commitCreation.click();
        }
      });
      function showCreation(visible) {
        creation.hidden = !visible;
        toggle.setAttribute("aria-expanded", String(visible));
        toggle.setAttribute("aria-pressed", String(visible));
        if (visible) { error.textContent = ""; showProjectName(); name.focus(); name.select(); }
      }
      function refresh() {
        select.replaceChildren();
        const none = el("option", "", "未关联"); none.value = ""; select.append(none);
        const spaces = workspaces();
        for (const owner of projects()) {
          const group = el("optgroup"); group.label = owner.name;
          for (const space of spaces.filter((entry) => entry.projectId === owner.id)) {
            const option = el("option", "", `${space.name} · ${owner.name}`); option.value = space.id; group.append(option);
          }
          if (group.childElementCount) select.append(group);
        }
        select.value = selectedWorkspace;
        open.disabled = !selectedWorkspace;
        if (!spaces.length) hint.textContent = draft ? "还没有工作区，可在下方创建并选择；工作区会立即保留。" : "还没有工作区，填写下方名称即可创建并关联。";
        else hint.textContent = draft ? "选择随事项保存；新建的工作区会立即保留。" : "选择即关联，不切换当前会话；选择「未关联」可取消。";
      }
      select.addEventListener("change", () => {
        selectedWorkspace = select.value;
        open.disabled = !selectedWorkspace;
        onChange(selectedWorkspace, false);
      });
      refresh(); showProjectName();
      creation.hidden = workspaces().length > 0;
      toggle.setAttribute("aria-expanded", String(!creation.hidden));
      toggle.setAttribute("aria-pressed", String(!creation.hidden));
      section.append(label, row, hint, creation);
      return { element: section, value: () => selectedWorkspace };
    }
    function taskDetails(id) {
      const task = taskById(id);
      if (!task) return;
      const body = el("div", "plan-detail");
      const meta = el("div", "plan-detail-meta");
      meta.append(statusMark(task.status), el("span", "", statuses[task.status].label));
      const statusLabel = el("label", "", "本地状态");
      const status = el("select"); status.setAttribute("aria-label", "本地状态");
      for (const [value, info] of Object.entries(statuses)) {
        const option = el("option", "", info.label); option.value = value; status.append(option);
      }
      status.value = task.status;
      status.addEventListener("change", () => { setStatus(id, status.value); taskDetails(id); document.querySelector('[aria-label="本地状态"]')?.focus(); });
      statusLabel.append(status);
      const workspace = workspacePicker({ value: task.workspace, defaultName: task.title,
        onChange: (next, created) => {
          if (next === task.workspace) return;
          const message = next ? `已关联 ${workspaceLabel(next)}` : "已取消工作区关联";
          commit(created ? `${message}；撤销关联不会删除新工作区` : message, () => {
            task.workspace = next; log(task, message);
          });
          renderHistory();
        } });
      body.append(meta, workspace.element, el("p", "", task.note || "还没有任务说明。"));
      const facts = el("dl", "plan-facts");
      const hours = Math.floor(task.minutes / 60);
      let worked = "尚无投入记录";
      if (task.minutes) {
        const hourLabel = hours ? `${hours}h ` : "";
        worked = `${hourLabel}${task.minutes % 60}m · 分布在 ${task.workedDays} 天`;
      }
      const scheduleValue = el("dd", "plan-schedule-value");
      scheduleValue.append(el("span", "", spanLabel(task)), glyphButton(task.schedule ? "调整排期…" : "安排…", "calendar", "plan-schedule", () => scheduleDialog(id)));
      facts.append(el("dt", "", "本地计划"), scheduleValue);
      if (dueDate(task)) facts.append(el("dt", "", "截止日期"), el("dd", "", `${dueDate(task)}${task.deadline ? " · 本地" : " · 来源"}`));
      if (task.minutes) facts.append(el("dt", "", "示例投入"), el("dd", "", worked));
      if (task.source) {
        const source = task.source;
        facts.append(el("dt", "", "来源"), el("dd", "", `${sourceLabel(task)} · ${imports.kinds[source.kind]} · ${source.container}`));
        facts.append(el("dt", "", "账号"), el("dd", "", source.account));
        facts.append(el("dt", "", "来源时间"), el("dd", "", imports.timeLabel(source.time)));
        facts.append(el("dt", "", "来源状态"), el("dd", "", source.originalStatus || "未提供"));
        facts.append(el("dt", "", "导入方式"), el("dd", "", "单次快照 · 本地修改不回写"));
        if (source.url) {
          const link = el("a", "", "在来源中打开 ↗"); link.href = source.url; link.target = "_blank"; link.rel = "noopener noreferrer"; link.referrerPolicy = "no-referrer";
          const value = el("dd"); value.append(link); facts.append(el("dt", "", "原始链接"), value);
        }
      }
      if (overdue(task)) facts.append(el("dt", "plan-overdue", "逾期"), el("dd", "plan-overdue", `${distance(dueDate(task), TODAY)} 天 · 不会自动顺延`));
      if (task.status === "waiting") facts.append(el("dt", "", "等待原因"), el("dd", "", task.blocker || "待补充"));
      body.append(facts, statusLabel);
      const stepTitle = el("h3", "", `任务步骤 · ${stepsDone(task)}/${task.steps.length}`);
      const checklist = el("div", "plan-checklist");
      task.steps.forEach((step) => {
        const label = el("label");
        const input = el("input"); input.type = "checkbox"; input.checked = step.done;
        input.addEventListener("change", () => {
          commit(input.checked ? `已完成「${step.title}」` : `已重新打开「${step.title}」`, () => {
            step.done = input.checked;
            log(task, `${input.checked ? "完成" : "重新打开"}步骤：${step.title}`);
          });
          stepTitle.textContent = `任务步骤 · ${stepsDone(task)}/${task.steps.length}`;
          renderHistory();
        });
        label.append(input, el("span", "", step.title));
        checklist.append(label);
      });
      if (task.steps.length) body.append(stepTitle, checklist);
      body.append(el("h3", "", "最近进展"));
      const history = el("ol", "plan-history");
      function renderHistory() {
        history.replaceChildren(...task.history.slice(0, 5).map((entry) => el("li", "", entry)));
      }
      renderHistory(); body.append(history);
      const actions = el("div", "dialog-actions");
      actions.append(glyphButton("进度报告…", "report", "plan-item-report", () => reportDialog(true)));
      actions.append(glyphButton("编辑本地事项…", "edit", "plan-edit-task", () => taskForm(id)));
      body.append(actions);
      openModal(task.title, body);
    }
    function scheduleDialog(id, options = {}) {
      const task = taskById(id);
      if (!task) return;
      const form = el("form", "plan-form schedule-form");
      form.noValidate = true;
      form.append(el("h3", "schedule-item-title", task.title));
      const editor = schedules.createEditor({ el, button, schedule: options.seed || task.schedule, deadline: task.deadline,
        sourceTime: task.source?.time, today: TODAY, items: tasks, itemId: id });
      const actions = el("div", "dialog-actions");
      actions.append(action(options.onReturn ? "返回画布" : "取消", "schedule-cancel", () => options.onReturn ? options.onReturn() : taskDetails(id), "quiet-button"));
      const save = el("button", "quiet-button plan-commit", "保存排期"); save.type = "submit";
      actions.append(save); form.append(editor.element, actions);
      form.addEventListener("submit", (event) => {
        event.preventDefault();
        if (!editor.validate()) return;
        const { schedule, deadline } = editor.read();
        commit("本地排期已保存；截止和来源时间分别保留", () => {
          task.schedule = schedule; task.deadline = deadline;
          log(task, `本地计划：${spanLabel(task)}；本地截止：${deadline || "未设置"}`);
        });
        if (options.onReturn) options.onReturn();
        else { taskDetails(id); document.querySelector("#plan-schedule").focus(); }
      });
      openModal("安排事项", form, { onCancel: options.onReturn });
      document.querySelector('[aria-label="安排方式"]').focus();
    }
    function taskForm(id, options = {}) {
      const task = taskById(id);
      const form = el("form", "plan-form");
      form.append(el("p", "", "只修改本地事项和计划。来源时间保留不变，不回写外部服务。"));
      const fields = {};
      function field(labelText, key, type, value, options) {
        const label = el("label", "", labelText);
        let tag = "input";
        if (options) tag = "select";
        else if (type === "textarea") tag = "textarea";
        const input = el(tag);
        if (options) for (const [optionValue, text] of options) {
          const option = el("option", "", text); option.value = optionValue; input.append(option);
        }
        else if (type !== "textarea") input.type = type;
        if (type === "date") { input.min = "2000-01-01"; input.max = "2099-12-31"; }
        input.name = key; input.value = value || "";
        input.setAttribute("aria-label", labelText);
        fields[key] = input; label.append(input); form.append(label);
        return input;
      }
      const title = field("事项名称", "title", "text", task?.title);
      title.required = true; title.maxLength = 80;
      const workspace = workspacePicker({ value: task?.workspace, defaultName: task?.title || "新工作区", draft: true, onChange: () => {} });
      form.append(workspace.element);
      field("本地状态", "status", "", task?.status || "planned", Object.entries(statuses).map(([value, info]) => [value, info.label]));
      const scheduleSection = el("details", "plan-advanced");
      scheduleSection.append(el("summary", "", "排期与截止"));
      const initialSchedule = options.seed || task?.schedule || (!task && day ? { kind: "all-day", start: day, end: day } : null);
      scheduleSection.open = Boolean(options.seed);
      const editor = schedules.createEditor({ el, button, schedule: initialSchedule, deadline: task?.deadline,
        sourceTime: task?.source?.time, today: TODAY, items: tasks, itemId: id });
      scheduleSection.append(editor.element); form.append(scheduleSection);
      field("等待原因", "blocker", "text", task?.blocker).maxLength = 120;
      field("说明", "note", "textarea", task?.note).maxLength = 800;
      const steps = field("步骤（每行一项，最多 20 项）", "checklist", "textarea", task?.steps.map((step) => step.title).join("\n"));
      steps.maxLength = 2000;
      function validate() {
        title.setCustomValidity(title.value.trim() ? "" : "请输入事项名称");
        steps.setCustomValidity(steps.value.split("\n").filter((line) => line.trim()).length > 20 ? "最多填写 20 项步骤。" : "");
      }
      form.addEventListener("input", validate);
      const advanced = el("details", "plan-advanced plan-content-fields");
      advanced.append(el("summary", "", "说明与步骤"));
      for (const key of ["blocker", "note", "checklist"])  advanced.append(fields[key].parentElement);
      form.append(advanced);
      const actions = el("div", "dialog-actions");
      actions.append(action(options.onReturn ? "返回画布" : "取消", "plan-form-cancel", () => options.onReturn ? options.onReturn() : document.querySelector("#modal").close(), "quiet-button"));
      const save = el("button", "quiet-button plan-commit", task ? "保存" : "创建事项"); save.type = "submit";
      actions.append(save); form.append(actions);
      form.noValidate = true;
      form.addEventListener("submit", (event) => {
        event.preventDefault(); validate();
        if (!title.checkValidity()) { title.reportValidity(); return; }
        if (!steps.checkValidity()) { advanced.open = true; steps.reportValidity(); return; }
        if (editor.read().error) { scheduleSection.open = true; editor.validate(); return; }
        const { schedule, deadline } = editor.read();
        const { checklist, ...values } = Object.fromEntries(Object.entries(fields).map(([key, input]) => [key, input.value.trim()]));
        values.workspace = workspace.value();
        const nextSteps = [...new Set(checklist.split("\n").map((line) => line.trim()).filter(Boolean))].map((title) => ({
          title, done: task?.steps.find((step) => step.title === title)?.done || false,
        }));
        const nextId = id || `task-${++serial}`;
        commit(task ? "事项已更新" : "事项已创建", () => {
          if (task) { Object.assign(task, values, { schedule, deadline, steps: nextSteps }); log(task, "更新事项与排期"); }
          else tasks.push({ id: nextId, ...values, schedule, deadline, minutes: 0, workedDays: 0, steps: nextSteps, history: ["10/28 · 创建事项"] });
          selected = nextId; collapsed.delete(values.status);
          // Reveal a newly created task without silently changing an existing filter.
          if (!task && !options.onReturn) {
            query = ""; scope = ""; day = "";
            if (schedule) {
              const firstDay = schedules.range(schedule).start;
              const weekday = new Date(dateValue(firstDay)).getUTCDay();
              week = shift(firstDay, -((weekday + 6) % 7));
            }
          }
        });
        if (options.onReturn) options.onReturn();
        else document.querySelector("#modal").close();
      });
      openModal(task ? "编辑本地事项" : "新建事项", form, { onCancel: options.onReturn });
    }
    return { render, addTask: () => taskForm(), importItems: importer.open, focusSelection, view: () => view };
  }
  return { create };
})();
