/* Large scheduling canvas, preview-only. Retains only its viewport/filter state;
   callbacks mutate the planner's one task model. Reference timestamps never
   become occupied time unless the user explicitly schedules the item. */
import { QuietSchedule } from "./quiet-schedule.mjs";

export const QuietCalendar = (() => {
  "use strict";
  const DAY = 86400000, MINUTE = 60000;
  const stamp = (date, hour = 0) => Date.parse(`${date}T${String(hour).padStart(2, "0")}:00:00+08:00`);
  const shift = (date, days) => new Date(Date.parse(`${date}T00:00:00Z`) + days * DAY).toISOString().slice(0, 10);
  const short = (date) => `${Number(date.slice(5, 7))}/${Number(date.slice(8))}`;
  function lanes(segments) {
    const sorted = [...segments].sort((a, b) => a.start - b.start || a.end - b.end || a.item.id.localeCompare(b.item.id));
    let cluster = [], clusterEnd = -1;
    function flush() {
      const ends = [];
      for (const entry of cluster) {
        let lane = ends.findIndex((end) => end <= entry.start);
        if (lane < 0) lane = ends.length;
        ends[lane] = entry.end; entry.lane = lane;
      }
      for (const entry of cluster) entry.lanes = ends.length;
      cluster = [];
    }
    for (const entry of sorted) {
      if (entry.start >= clusterEnd) flush();
      cluster.push(entry); clusterEnd = Math.max(clusterEnd, entry.end);
    }
    flush(); return sorted;
  }
  function open({ el, button, openModal, snapshot, onWeek, onPlace, onEdit, onCreate, onClear, onUndo }) {
    let query = "", dragging = "", scrollTop = 0, scrollLeft = 0, fullDay = false;
    function command(label, glyph, run, id) {
      const node = button(label, glyph, run); node.className = "icon-button"; node.title = label; if (id) node.id = id; return node;
    }
    function effective(item) {
      if (item.schedule) return item.schedule;
      if (item.source?.time?.kind === "event") return QuietSchedule.fromSource(item.source.time);
      return null;
    }
    function saveScroll() {
      const scroll = document.querySelector(".calendar-scroll");
      if (scroll) { scrollTop = scroll.scrollTop; scrollLeft = scroll.scrollLeft; }
    }
    function returnToCanvas(id) {
      draw(id);
    }
    function edit(item, focusId) {
      saveScroll(); onEdit(item.id, () => returnToCanvas(focusId));
    }
    function create(date, hour, focusId) {
      saveScroll();
      const schedule = hour === null ? { kind: "all-day", start: date, end: date }
        : { kind: "timed", start: new Date(stamp(date, hour)).toISOString(), end: new Date(stamp(date, hour) + 60 * MINUTE).toISOString() };
      onCreate(schedule, () => returnToCanvas(focusId));
    }
    function drop(node, date, hour, focusId) {
      node.addEventListener("dragover", (event) => {
        if (!dragging) return; event.preventDefault(); event.dataTransfer.dropEffect = "move"; node.classList.add("calendar-drop");
      });
      node.addEventListener("dragleave", (event) => { if (!node.contains(event.relatedTarget)) node.classList.remove("calendar-drop"); });
      node.addEventListener("drop", (event) => {
        event.preventDefault(); event.stopPropagation(); node.classList.remove("calendar-drop");
        const id = dragging; dragging = "";
        if (!id) return;
        const targetHour = typeof hour === "function" ? hour(event) : hour;
        saveScroll(); onPlace(id, date, targetHour); draw(focusId);
      });
    }
    function draggable(node, item) {
      node.draggable = true;
      node.addEventListener("dragstart", (event) => { dragging = item.id; event.dataTransfer.setData("text/plain", item.id); event.dataTransfer.effectAllowed = "move"; node.classList.add("calendar-dragging"); });
      node.addEventListener("dragend", () => { dragging = ""; node.classList.remove("calendar-dragging"); document.querySelectorAll(".calendar-drop").forEach((entry) => entry.classList.remove("calendar-drop")); });
    }
    function draw(focusId) {
      const state = snapshot();
      const items = state.items.filter((item) => `${item.title} ${item.sourceLabel}`.toLocaleLowerCase().includes(query.trim().toLocaleLowerCase()));
      let firstHour = fullDay ? 0 : 8, lastHour = fullDay ? 24 : 20;
      for (let ix = 0; ix < 7; ix++) for (const item of items) {
        const schedule = effective(item), date = shift(state.week, ix);
        if (schedule?.kind !== "timed") continue;
        const start = Math.max(stamp(date), Date.parse(schedule.start)), end = Math.min(stamp(date) + DAY, Date.parse(schedule.end));
        if (end <= start) continue;
        firstHour = Math.min(firstHour, Math.floor((start - stamp(date)) / 3600000));
        lastHour = Math.max(lastHour, Math.ceil((end - stamp(date)) / 3600000));
      }
      const root = el("div", "calendar-canvas");
      const toolbar = el("div", "calendar-toolbar");
      const heading = el("strong", "", `${state.week} — ${shift(state.week, 6)}`); heading.setAttribute("aria-live", "polite");
      toolbar.append(command("上一周", "chevron-left", () => { saveScroll(); onWeek(shift(state.week, -7)); draw("calendar-prev"); }, "calendar-prev"),
        command("下一周", "chevron", () => { saveScroll(); onWeek(shift(state.week, 7)); draw("calendar-next"); }, "calendar-next"), heading);
      const current = button("本周", null, () => { saveScroll(); onWeek(state.currentWeek); draw("calendar-today"); }); current.className = "quiet-button"; current.id = "calendar-today";
      const undo = command("撤销上一次修改", "undo", () => { saveScroll(); onUndo(); draw("calendar-undo"); }, "calendar-undo"); undo.disabled = !state.hasUndo;
      const search = el("input"); search.type = "search"; search.placeholder = "搜索画布事项"; search.setAttribute("aria-label", "搜索画布事项"); search.id = "calendar-search"; search.value = query;
      search.addEventListener("input", () => { const caret = search.selectionStart; query = search.value; saveScroll(); draw("calendar-search"); document.querySelector("#calendar-search").setSelectionRange(caret, caret); });
      const hoursToggle = button("24 小时", null, () => { saveScroll(); fullDay = !fullDay; scrollTop = 0; draw("calendar-full-day"); });
      hoursToggle.id = "calendar-full-day"; hoursToggle.className = "quiet-button"; hoursToggle.setAttribute("aria-pressed", String(fullDay));
      toolbar.append(current, undo, hoursToggle, search);
      root.append(toolbar, el("p", "calendar-help", "整周 · UTC+8 · 全部事项（不继承侧栏筛选）。拖入日期设为全天，拖入小时格设定开始；点击安排可精确编辑。只改本地排期。"));
      const feedback = el("p", "calendar-feedback", state.feedback); feedback.setAttribute("role", "status"); feedback.hidden = !state.feedback; root.append(feedback);
      const body = el("div", "calendar-body");
      const inbox = el("aside", "calendar-inbox"); inbox.setAttribute("aria-label", "待排期与时间参考");
      const pending = items.filter((item) => !item.schedule && item.source?.time?.kind !== "event" && item.status !== "done");
      const unscheduled = pending.filter((item) => !item.source?.time && !item.deadline);
      const reference = pending.filter((item) => item.source?.time || item.deadline);
      for (const [title, list] of [["待安排", unscheduled], ["时间参考", reference]]) {
        inbox.append(el("h3", "", `${title} · ${list.length}`));
        if (title === "时间参考") inbox.append(el("p", "", "收到、更新和截止不是忙碌时段。拖入画布后才创建安排。"));
        if (!list.length) inbox.append(el("p", "", "暂无事项"));
        for (const item of list) {
          const id = `calendar-pending-${item.id}`;
          const row = button(`安排 ${item.title}…`, null, () => edit(item, id)); row.id = id; row.className = "calendar-pending"; row.textContent = "";
          row.append(el("strong", "", item.title), el("span", "", item.timing)); draggable(row, item); inbox.append(row);
        }
      }
      const newDate = state.today >= state.week && state.today <= shift(state.week, 6) ? state.today : state.week;
      const newItem = button("新建事项…", null, () => create(newDate, null, "calendar-new")); newItem.id = "calendar-new"; newItem.className = "quiet-button"; inbox.append(newItem);
      const scroll = el("div", "calendar-scroll"); scroll.tabIndex = 0; scroll.setAttribute("aria-label", "周排期画布，可横向和纵向滚动");
      const grid = el("div", "calendar-grid");
      grid.style.setProperty("--calendar-hours", String(lastHour - firstHour));
      grid.append(el("div", "calendar-corner", "全天"));
      for (let ix = 0; ix < 7; ix++) {
        const date = shift(state.week, ix);
        const header = el("div", "calendar-day-header"); if (date === state.today) header.classList.add("is-today");
        header.append(el("span", "", `周${["一", "二", "三", "四", "五", "六", "日"][ix]}`), el("strong", "", short(date)));
        grid.append(header);
      }
      grid.append(el("div", "calendar-all-day-label", "跨日"));
      for (let ix = 0; ix < 7; ix++) {
        const date = shift(state.week, ix), cell = el("div", "calendar-all-day"); cell.dataset.date = date;
        const addId = `calendar-all-${date}`;
        cell.append(command(`${date} 新建全天事项…`, "plus", () => create(date, null, addId), addId));
        for (const item of items) {
          const schedule = effective(item);
          if (schedule?.kind !== "all-day" || date < schedule.start || date > schedule.end) continue;
          const id = `calendar-event-${item.id}-${date}`;
          const event = button(`调整 ${item.title} 的排期…`, null, () => edit(item, id)); event.id = id; event.className = "calendar-event calendar-all-event"; event.textContent = "";
          event.dataset.origin = item.schedule ? "local" : "source";
          event.setAttribute("aria-pressed", String(item.id === state.selected));
          event.append(el("strong", "", item.title), el("span", "", `${item.schedule ? "本地" : "来源日程"}${date > schedule.start ? " · 延续" : ""}${date < schedule.end ? " →" : ""}`));
          draggable(event, item); cell.append(event);
        }
        drop(cell, date, null, addId); grid.append(cell);
      }
      const hours = el("div", "calendar-hours");
      for (let hour = firstHour; hour < lastHour; hour++) hours.append(el("span", "", `${String(hour).padStart(2, "0")}:00`));
      grid.append(hours);
      for (let ix = 0; ix < 7; ix++) {
        const date = shift(state.week, ix), column = el("div", "calendar-day-column"); column.dataset.date = date;
        if (date === state.today) column.classList.add("is-today");
        for (let hour = firstHour; hour < lastHour; hour++) {
          const id = `calendar-slot-${date}-${hour}`;
          const slot = button(`${date} ${String(hour).padStart(2, "0")}:00 新建事项…`, null, () => create(date, hour, id));
          slot.id = id; slot.className = "calendar-slot"; slot.textContent = ""; slot.title = `${String(hour).padStart(2, "0")}:00 新建事项…`;
          slot.tabIndex = ix === 0 && hour === firstHour ? 0 : -1;
          slot.addEventListener("keydown", (event) => {
            if (!["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Home", "End"].includes(event.key)) return;
            event.preventDefault();
            let nextDay = ix, nextHour = hour;
            if (event.key === "ArrowLeft") nextDay = Math.max(0, ix - 1);
            if (event.key === "ArrowRight") nextDay = Math.min(6, ix + 1);
            if (event.key === "ArrowUp") nextHour = Math.max(firstHour, hour - 1);
            if (event.key === "ArrowDown") nextHour = Math.min(lastHour - 1, hour + 1);
            if (event.key === "Home") nextHour = firstHour;
            if (event.key === "End") nextHour = lastHour - 1;
            const next = root.querySelector(`#calendar-slot-${shift(state.week, nextDay)}-${nextHour}`);
            root.querySelectorAll(".calendar-slot").forEach((entry) => entry.tabIndex = -1);
            next.tabIndex = 0; next.focus();
          });
          slot.style.top = `calc(${hour - firstHour} * var(--calendar-hour))`; drop(slot, date, hour, id); column.append(slot);
        }
        const segments = [];
        for (const item of items) {
          const schedule = effective(item); if (schedule?.kind !== "timed") continue;
          const start = Math.max(stamp(date), Date.parse(schedule.start)), end = Math.min(stamp(date) + DAY, Date.parse(schedule.end));
          if (end <= start) continue;
          segments.push({ item, start: (start - stamp(date)) / MINUTE, end: (end - stamp(date)) / MINUTE, schedule });
        }
        for (const segment of lanes(segments)) {
          const { item, schedule } = segment, id = `calendar-event-${item.id}-${date}`;
          const event = button(`调整 ${item.title} 的排期…`, null, () => edit(item, id)); event.id = id; event.className = "calendar-event calendar-timed-event";
          event.dataset.origin = item.schedule ? "local" : "source"; event.textContent = "";
          event.setAttribute("aria-pressed", String(item.id === state.selected));
          event.style.top = `calc(${segment.start / 60 - firstHour} * var(--calendar-hour))`;
          event.style.height = `max(1.5rem, calc(${(segment.end - segment.start) / 60} * var(--calendar-hour)))`;
          event.style.left = `${segment.lane * 100 / segment.lanes}%`; event.style.width = `${100 / segment.lanes}%`;
          event.title = `${item.title} · ${QuietSchedule.describe(schedule)} · ${item.schedule ? "本地计划" : "来源日程，调整不会写回"}`;
          event.append(el("strong", "", item.title), el("span", "", `${item.schedule ? "本地" : "来源"} · ${QuietSchedule.describe(schedule)}`));
          draggable(event, item); column.append(event);
        }
        // Occupied event hitboxes still accept drops: resolve the containing
        // hour from the column, while slot drops stop propagation above.
        drop(column, date, (event) => {
          const offset = event.clientY - column.getBoundingClientRect().top;
          return Math.max(firstHour, Math.min(lastHour - 1, firstHour + Math.floor(offset / (column.clientHeight / (lastHour - firstHour)))));
        }, `calendar-slot-${date}-${firstHour}`);
        grid.append(column);
      }
      scroll.append(grid); body.append(inbox, scroll); root.append(body);
      root.append(el("p", "calendar-legend", "实线：本地计划 · 虚线：来源日程 · 拖动来源日程会建立本地副本。清除本地计划后，来源日程仍保留。"));
      const selected = state.items.find((item) => item.id === state.selected);
      if (selected?.schedule) {
        const clear = button(`清除「${selected.title}」的本地排期`, null, () => { saveScroll(); onClear(selected.id); draw("calendar-new"); }); clear.className = "quiet-button calendar-clear"; root.append(clear);
      }
      openModal("周排期", root, { layout: "calendar" });
      scroll.scrollTop = scrollTop;
      scroll.scrollLeft = scrollLeft;
      const target = focusId && document.getElementById(focusId);
      if (target?.classList.contains("calendar-slot")) {
        root.querySelectorAll(".calendar-slot").forEach((entry) => entry.tabIndex = -1); target.tabIndex = 0;
      }
      (target || search).focus({ preventScroll: true });
    }
    draw();
  }
  return { open };
})();
