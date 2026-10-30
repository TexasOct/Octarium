/* Preview-only local scheduling. Single schedule value, never an executor.
   Date-only ends are inclusive; timed ends exclusive. Fixed Asia/Shanghai
   (UTC+08:00 for the supported 2000–2099 range), independent of browser timezone. */
import { QuietImport as imports } from "./quiet-import.mjs";

export const QuietSchedule = (() => {
  "use strict";
  const DAY = 86400000, OFFSET = 8 * 3600000;
  const dayValue = (date) => Date.parse(`${date}T00:00:00Z`);
  const shiftDay = (date, days) => new Date(dayValue(date) + days * DAY).toISOString().slice(0, 10);
  const shortDate = (date) => `${Number(date.slice(5, 7))}/${Number(date.slice(8))}`;
  function localParts(value) {
    const local = new Date(Date.parse(value) + OFFSET).toISOString();
    return { date: local.slice(0, 10), time: local.slice(11, 23).replace(/\.000$/, "").replace(/:00$/, "") };
  }
  function validClock(value) {
    return /^\d{2}:\d{2}(?::\d{2}(?:\.\d{1,3})?)?$/.test(value) &&
      Number(value.slice(0, 2)) < 24 && Number(value.slice(3, 5)) < 60 && Number(value.slice(6) || 0) < 60;
  }
  const timestamp = (date, time) => `${date}T${time.length === 5 ? `${time}:00` : time}+08:00`;
  function range(schedule) {
    if (!schedule) return null;
    if (schedule.kind === "all-day") return { start: schedule.start, end: schedule.end };
    return { start: imports.dateOf(schedule.start), end: imports.dateOf(new Date(Date.parse(schedule.end) - 1).toISOString()) };
  }
  function describe(schedule) {
    if (!schedule) return "未排期";
    if (schedule.kind === "all-day") return `${shortDate(schedule.start)} – ${shortDate(schedule.end)} · ${(dayValue(schedule.end) - dayValue(schedule.start)) / DAY + 1} 天 · 全天`;
    const start = localParts(schedule.start), end = localParts(schedule.end);
    const minutes = Math.round((Date.parse(schedule.end) - Date.parse(schedule.start)) / 60000);
    let duration = `${minutes} 分钟`;
    if (minutes < 1) duration = "不足 1 分钟";
    else if (minutes % 60 === 0) duration = `${minutes / 60} 小时`;
    return `${shortDate(start.date)} ${start.time} – ${shortDate(end.date)} ${end.time} · ${duration}`;
  }
  function validSchedule(schedule) {
    if (!schedule) return true;
    if (schedule.kind === "all-day") return imports.validDate(schedule.start) && imports.validDate(schedule.end) && schedule.end >= schedule.start;
    if (schedule.kind !== "timed") return false;
    return Number.isFinite(Date.parse(schedule.start)) && Number.isFinite(Date.parse(schedule.end)) &&
      Date.parse(schedule.end) > Date.parse(schedule.start) && imports.validDate(imports.dateOf(schedule.start)) && imports.validDate(imports.dateOf(schedule.end));
  }
  function move(schedule, date) {
    if (!schedule) return { kind: "all-day", start: date, end: date };
    if (schedule.kind === "all-day") return { ...schedule, start: date, end: shiftDay(date, (dayValue(schedule.end) - dayValue(schedule.start)) / DAY) };
    const delta = dayValue(date) - dayValue(imports.dateOf(schedule.start));
    return { kind: "timed", start: new Date(Date.parse(schedule.start) + delta).toISOString(), end: new Date(Date.parse(schedule.end) + delta).toISOString() };
  }
  function fromSource(time) {
    if (!time) return null;
    if (time.kind === "event") {
      return { kind: imports.validDate(time.start) ? "all-day" : "timed", start: time.start, end: time.end };
    }
    const date = imports.dateOf(time.start);
    // A received/updated/due timestamp is a point, not an invented work duration.
    return { kind: "all-day", start: date, end: date };
  }
  function createEditor({ el, button, schedule = null, deadline = "", sourceTime = null, today, items = [], itemId = "" }) {
    const root = el("section", "schedule-editor");
    const intro = el("p", "", "本地排期 · Asia/Shanghai（UTC+8）。保存不会启动 Agent、发送提醒或修改来源日程。");
    root.append(intro);
    if (sourceTime) {
      const source = el("div", "schedule-source");
      source.append(el("span", "", `来源：${imports.timeLabel(sourceTime)}`));
      const use = button(sourceTime.kind === "event" ? "采用来源时段" : "采用来源日期", null, () => {
        fill(fromSource(sourceTime));
        update();
      });
      use.className = "quiet-button"; use.id = "schedule-use-source";
      source.append(use); root.append(source);
    }
    const modeLabel = el("label", "", "安排方式");
    const mode = el("select"); mode.setAttribute("aria-label", "安排方式");
    for (const [value, label] of [["none", "暂不安排"], ["all-day", "全天 / 跨天"], ["timed", "具体时段"]]) {
      const option = el("option", "", label); option.value = value; mode.append(option);
    }
    modeLabel.append(mode); root.append(modeLabel);
    const controls = el("div", "schedule-controls");
    const shortcuts = el("div", "schedule-shortcuts");
    for (const [label, offset] of [["今天", 0], ["明天", 1]]) {
      const control = button(label, null, () => {
        const value = read();
        if (value.error) { message.textContent = value.error; value.field.focus(); return; }
        fill(move(value.schedule, shiftDay(today, offset)));
        update();
      });
      control.className = "quiet-button"; shortcuts.append(control);
    }
    const dates = el("div", "plan-date-fields");
    function field(labelText, type, parent) {
      const label = el("label", "", labelText), input = el("input");
      input.type = type; input.setAttribute("aria-label", labelText);
      if (type === "date") { input.min = "2000-01-01"; input.max = "2099-12-31"; }
      if (type === "time") input.step = "60";
      label.append(input); parent.append(label); return input;
    }
    const startDate = field("开始日期", "date", dates);
    const endDate = field("结束日期", "date", dates);
    const clocks = el("div", "plan-date-fields");
    const startClock = field("开始时间", "time", clocks), endClock = field("结束时间", "time", clocks);
    const durations = el("div", "schedule-shortcuts");
    durations.append(el("span", "", "时长"));
    for (const minutes of [30, 60, 120]) {
      const label = minutes === 30 ? "30 分钟" : `${minutes / 60} 小时`;
      const control = button(label, null, () => {
        if (!imports.validDate(startDate.value) || !validClock(startClock.value)) { message.textContent = "先填写有效的开始日期和时间。"; startDate.focus(); return; }
        const end = new Date(Date.parse(timestamp(startDate.value, startClock.value)) + minutes * 60000).toISOString();
        const parts = localParts(end);
        endDate.value = parts.date; endClock.value = parts.time; update();
      });
      control.className = "quiet-button"; durations.append(control);
    }
    controls.append(shortcuts, dates, clocks, durations); root.append(controls);
    const due = field("截止日期（可选，与排期独立）", "date", root);
    due.value = deadline;
    if (sourceTime?.kind === "due") {
      root.append(el("p", "schedule-note", "留空时沿用来源截止；本地截止不会覆盖来源记录。"));
    }
    const summary = el("p", "schedule-summary"); summary.setAttribute("role", "status");
    const conflicts = el("p", "schedule-note");
    const message = el("p", "schedule-error"); message.setAttribute("role", "alert");
    root.append(summary, conflicts, message);
    const clear = button("清除本地计划", null, () => { fill(null); update(); });
    clear.className = "quiet-button"; clear.id = "plan-clear-dates"; root.append(clear);
    function fill(value) {
      mode.value = value?.kind || "none";
      startClock.step = "60"; endClock.step = "60";
      if (value?.kind === "timed") {
        const a = localParts(value.start), b = localParts(value.end);
        if (a.time.length > 5) startClock.step = ".001";
        if (b.time.length > 5) endClock.step = ".001";
        startDate.value = a.date; startClock.value = a.time; endDate.value = b.date; endClock.value = b.time;
      } else {
        startDate.value = value?.start || ""; endDate.value = value?.end || "";
        startClock.value = "09:00"; endClock.value = "10:00";
      }
    }
    function read() {
      let next = null;
      if (mode.value !== "none") {
        if (!imports.validDate(startDate.value) || !imports.validDate(endDate.value)) return { error: "请同时填写 2000–2099 年内有效的开始和结束日期。", field: startDate };
        if (mode.value === "timed") {
          if (!validClock(startClock.value) || !validClock(endClock.value)) return { error: "请填写开始和结束时间。", field: startClock };
          next = { kind: "timed", start: timestamp(startDate.value, startClock.value), end: timestamp(endDate.value, endClock.value) };
        } else next = { kind: "all-day", start: startDate.value, end: endDate.value };
        if (!validSchedule(next)) return { error: "结束不能早于开始；具体时段的结束必须晚于开始。", field: endDate };
      }
      if ((due.value || due.validity.badInput) && !imports.validDate(due.value)) return { error: "请填写有效的截止日期。", field: due };
      return { schedule: next, deadline: due.value, error: "" };
    }
    function update() {
      const isTimed = mode.value === "timed", isNone = mode.value === "none";
      controls.hidden = isNone; clocks.hidden = !isTimed; durations.hidden = !isTimed;
      for (const input of [startDate, endDate]) input.disabled = isNone;
      for (const input of [startClock, endClock]) input.disabled = !isTimed;
      const result = read();
      message.textContent = result.error;
      summary.textContent = result.error ? "" : `计划：${describe(result.schedule)}${result.deadline ? ` · 截止 ${shortDate(result.deadline)}` : ""}`;
      const overlaps = [];
      if (result.schedule?.kind === "timed") {
        for (const item of items) {
          if (item.id === itemId || item.status === "done") continue;
          const other = item.schedule || (item.source?.time?.kind === "event" ? fromSource(item.source.time) : null);
          if (other?.kind === "timed" && Date.parse(result.schedule.start) < Date.parse(other.end) && Date.parse(result.schedule.end) > Date.parse(other.start)) overlaps.push(item.title);
        }
      }
      const warnings = [];
      if (overlaps.length) warnings.push(`与 ${overlaps.length} 项预览安排重叠：${overlaps.slice(0, 3).join("、")}。仍可保存，不代表远程忙闲检查。`);
      const effectiveDue = result.deadline || (sourceTime?.kind === "due" ? imports.dateOf(sourceTime.start) : "");
      if (result.schedule && effectiveDue && range(result.schedule).end > effectiveDue) warnings.push("计划结束晚于截止日期；保存不会自动顺延截止。");
      conflicts.textContent = warnings.join(" ");
      conflicts.hidden = !warnings.length;
    }
    mode.addEventListener("change", () => {
      if (mode.value !== "none" && !startDate.value) { startDate.value = today; endDate.value = today; }
      update();
    });
    root.addEventListener("input", update);
    fill(schedule); update();
    return { element: root, read, validate: () => {
      update(); const result = read();
      if (result.error) result.field.focus();
      return !result.error;
    } };
  }
  return { range, describe, validSchedule, move, fromSource, createEditor };
})();
