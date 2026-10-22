/* One retained workspace. All messages, files, models and runtime responses are
   fictional browser data. No scene registry, presentation variants or native I/O. */
(() => {
  'use strict';
  const $ = (selector, root = document) => root.querySelector(selector);
  const $$ = (selector, root = document) => [...root.querySelectorAll(selector)];
  const el = (tag, className = '', text) => { const node = document.createElement(tag); node.className = className; if (text !== undefined) node.textContent = text; return node; };
  const icon = name => { const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); const use = document.createElementNS(svg.namespaceURI, 'use'); use.setAttribute('href', `#${name}`); svg.setAttribute('aria-hidden', 'true'); svg.append(use); return svg; };
  const button = (label, name, action) => { const node = el('button', name ? 'icon' : '', name ? undefined : label); node.type = 'button'; node.title = label; node.setAttribute('aria-label', label); if (name) node.append(icon(name)); node.addEventListener('click', action); return node; };
  const frame = $('.window');
  const params = new URLSearchParams(location.search);
  const appearance = window.PreviewAppearance;
  const saved = appearance.readSettings();
  const valid = (value, values, fallback) => values.includes(value) ? value : fallback;
  const settings = {
    mode: valid(params.get('theme') || saved.mode, ['system', 'dark', 'light'], 'dark'),
    preset: valid(params.get('accent') || saved.preset, appearance.presets.map(([name]) => name), 'Rose'),
    locale: valid(params.get('locale') || saved.locale, ['system', 'zh-CN', 'en-US'], 'system'),
    syntaxLight: valid(saved.syntaxLight, ['default', 'github', 'ocean'], 'default'),
    syntaxDark: valid(saved.syntaxDark, ['default', 'github', 'ocean'], 'default'),
    fonts: Object.fromEntries(['unified', 'ui', 'terminal', 'file'].map(key => [key, typeof saved.fonts?.[key] === 'string' ? saved.fonts[key] : ''])),
  };
  let toastTimer;
  function announce(text) {
    $('#stream-feedback').textContent = text;
    let toast = $('.status-toast');
    if (!toast) { toast = el('div', 'status-toast'); document.body.append(toast); }
    toast.textContent = text; toast.hidden = false;
    clearTimeout(toastTimer); toastTimer = setTimeout(() => { toast.hidden = true; }, 2800);
  }
  async function copy(text) {
    try { await navigator.clipboard.writeText(text); announce('已复制原文'); }
    catch { announce('浏览器未允许复制，请选择文本后复制。'); }
  }
  /* Neutral presentation definitions. Production wire/customType adaptation belongs
     in minipi-pi; these authored fixtures do not inspect protocol fields. */
  const streamStates = {
    complete: ['已完成', 'check'], running: ['运行中', 'loader'],
    failed: ['失败', 'error'], waiting: ['等待输入', 'clock'],
    cancelled: ['已取消', 'cancelled'], interrupted: ['已中断', 'warning'],
  };
  function payload(title, source, format = 'text') {
    const section = el('section', 'payload');
    const heading = el('div', 'payload-heading');
    heading.append(el('span', '', title), el('span', 'payload-format', format), button(`复制${title}`, 'copy', () => copy(source)));
    section.append(heading, el(format === 'text' ? 'div' : 'pre', format === 'text' ? 'payload-text' : '', source));
    return section;
  }
  function prose(text, role = 'assistant', blocks) {
    const node = el('article', `message ${role === 'user' ? 'user-message' : ''}`);
    const body = el('div', 'message-body');
    for (const block of blocks || [{ kind: 'p', text }]) {
      if (block.kind === 'list') { const list = el('ul'); block.items.forEach(item => list.append(el('li', '', item))); body.append(list); }
      else if (block.kind === 'code') body.append(payload(block.label || '代码', block.text, block.format || 'code'));
      else body.append(el(block.kind === 'heading' ? 'h3' : 'p', '', block.text));
    }
    node.append(body);
    if (role !== 'user') { const actions = el('div', 'message-toolbar'); actions.append(button('复制消息', 'copy', () => copy(text))); node.append(actions); }
    return node;
  }
  function information(item) {
    const details = el('details', `tool information-${item.kind}`);
    details.dataset.state = item.state || 'complete';
    details.open = Boolean(item.expanded);
    const summary = el('summary');
    const leading = el('span', 'tool-leading'); leading.append(icon(item.icon || 'file'), icon('chevron'));
    const title = el('span', 'tool-name', item.title);
    const target = el('span', 'tool-target', item.target || ''); target.title = item.target || '';
    summary.append(leading, title, target);
    const [label, glyph] = streamStates[item.state || 'complete'];
    const status = el('span', 'tool-status'); status.title = label; status.setAttribute('aria-label', label);
    status.append(icon(glyph));
    if (item.state && item.state !== 'complete') status.append(el('span', '', label));
    summary.append(status); details.append(summary);
    const body = el('div', 'information-body');
    (item.sections || []).forEach(section => body.append(payload(section.label, section.source, section.format)));
    details.append(body); return details;
  }
  function marker(item) {
    const row = el('details', 'stream-marker'); const summary = el('summary');
    summary.append(el('span', '', item.title), el('span', 'marker-value', item.value));
    row.append(summary, payload('记录详情', item.source)); return row;
  }
  function authored(item) {
    const row = el('section', `stream-authored stream-${item.kind}`);
    const heading = el('div', 'stream-eyebrow', item.title);
    row.append(heading, prose(item.source, 'assistant', item.blocks)); return row;
  }
  function notice(item) {
    const row = el('details', `stream-notice notice-${item.severity || 'info'}`);
    const heading = el('summary', 'notice-heading');
    const leading = el('span', 'notice-leading');
    leading.append(icon(item.severity === 'error' ? 'error' : item.severity === 'warning' ? 'warning' : 'info'));
    heading.append(leading, el('span', 'notice-title', item.title), icon('chevron'));
    const body = el('div', 'notice-body');
    const explanation = el('div', 'notice-source', item.source);
    explanation.append(button('复制提示', 'copy', () => copy(item.source))); body.append(explanation);
    if (item.detail) { const detail = el('div', 'notice-source notice-detail', item.detail); detail.append(button('复制原因', 'copy', () => copy(item.detail))); body.append(detail); }
    row.append(heading, body);
    return row;
  }
  function activity(item) {
    const row = button(item.title, null, () => showAgents('sidebar')); row.className = 'stream-activity'; row.textContent = '';
    row.append(icon('agents'), el('span', 'activity-title', item.title), el('span', 'activity-state', item.value), icon('chevron'));
    return row;
  }
  const streamViews = {
    prose: item => prose(item.source, 'assistant', item.blocks),
    user: item => { const row = prose(item.source, 'user'); if (item.images?.length) row.append(gallery(item.images)); return row; },
    thinking: information, operation: information, marker, summary: authored,
    extension: authored, notice, activity,
    failure: item => { const row = el('section', 'stream-response'); if (item.source) row.append(prose(item.source)); row.append(notice({ severity: 'error', title: item.title, source: item.reason, detail: item.detail })); return row; },
    unknown: item => { const row = el('section', 'stream-unknown'); row.append(el('div', 'stream-eyebrow', '未识别内容 · 保留原文'), payload('原始内容', item.source, item.format || 'text')); return row; },
  };
  function renderStream(host, items) {
    for (const item of items) {
      // Visibility is an upstream semantic decision, not a customType heuristic.
      if (item.visibility === 'hidden') continue;
      const view = (streamViews[item.kind] || streamViews.unknown)(item);
      view.dataset.streamKind = item.kind; view.dataset.streamId = item.id; host.append(view);
    }
  }
  function tabKeys(tabs, choose) {
    tabs.forEach((tab, index) => tab.addEventListener('keydown', event => {
      if (!['ArrowLeft', 'ArrowRight', 'ArrowUp', 'ArrowDown', 'Home', 'End'].includes(event.key)) return;
      event.preventDefault(); const direction = ['ArrowLeft', 'ArrowUp'].includes(event.key) ? -1 : 1;
      const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : (index + direction + tabs.length) % tabs.length;
      choose(tabs[next]); tabs[next].focus();
    }));
  }
  function divider(node, axis, min, max, initial, measure, apply) {
    let value = initial;
    node.setAttribute('role', 'separator'); node.tabIndex = 0;
    node.setAttribute('aria-orientation', axis === 'x' ? 'vertical' : 'horizontal');
    node.setAttribute('aria-valuemin', min); node.setAttribute('aria-valuemax', max);
    const set = next => { value = Math.min(max, Math.max(min, next)); apply(value); node.setAttribute('aria-valuenow', Math.round(value)); };
    set(value);
    node.addEventListener('pointerdown', event => {
      if (event.button !== 0) return; event.preventDefault(); node.setPointerCapture(event.pointerId);
      const start = axis === 'x' ? event.clientX : event.clientY; const before = value;
      const move = next => set(before + ((axis === 'x' ? next.clientX : next.clientY) - start) * measure());
      const stop = () => { node.removeEventListener('pointermove', move); for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) node.removeEventListener(type, stop); };
      node.addEventListener('pointermove', move); for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) node.addEventListener(type, stop);
    });
    node.addEventListener('keydown', event => {
      const keys = axis === 'x' ? ['ArrowLeft', 'ArrowRight'] : ['ArrowUp', 'ArrowDown'];
      if (![...keys, 'Home', 'End'].includes(event.key)) return; event.preventDefault();
      set(event.key === 'Home' ? min : event.key === 'End' ? max : value + (event.key === keys[0] ? -1 : 1) * (max > 100 ? 16 : 2));
    });
  }

  const files = {
    'README.md': '# Moss Notes\n\n一个虚构的本地笔记项目。\n\n## Development\n\nnpm run dev\nnpm run verify\n',
    'src/search.ts': 'import { matchesTag } from "./tags";\n\nexport function searchNotes(notes, query, tag) {\n  const text = query.trim().toLowerCase();\n  return notes.filter(note =>\n    note.title.toLowerCase().includes(text) &&\n    matchesTag(note, tag)\n  );\n}\n',
    'src/tags.ts': 'export const tags = ["全部", "灵感", "工作", "阅读"];\n\nexport function matchesTag(note, tag) {\n  return tag === "全部" || note.tags.includes(tag);\n}\n',
    'tests/search.test.ts': 'describe("note search", () => {\n  it("combines text and tag filters", () => {\n    expect(searchNotes(notes, "design", "工作")).toEqual([notes[0]]);\n  });\n});\n',
  };
  let openFilename = 'README.md';
  function selectFile(name) {
    const show = Boolean(name); if (name && files[name]) openFilename = name;
    $('#workspace-file-view').hidden = !show;
    $('.pane-session > .stream-layout').hidden = show;
    $('.pane-session > .composer-spacing').hidden = show;
    for (const [id, selected] of [['session-tab', !show], ['file-tab', show]]) { $(`#${id}`).setAttribute('aria-selected', selected); $(`#${id}`).tabIndex = selected ? 0 : -1; }
    $('#workspace-file-path').textContent = `moss-notes / ${openFilename}`;
    $('#workspace-file-name').textContent = openFilename;
    $('#workspace-file-source').textContent = files[openFilename];
  }
  $('#session-tab').addEventListener('click', () => selectFile());
  $('#file-tab').addEventListener('click', () => selectFile(openFilename));
  tabKeys([$('#session-tab'), $('#file-tab')], tab => selectFile(tab.id === 'file-tab' ? openFilename : null));
  $$('[data-demo-file]').forEach(control => control.addEventListener('click', () => { selectFile(control.dataset.demoFile); $('#file-tab').focus(); }));

  const objectUrls = new Set();
  let imageReturnFocus;
  function openImage(image) {
    imageReturnFocus = document.activeElement;
    $('#image-name').textContent = image.name; $('#image-dialog img').src = image.url; $('#image-dialog img').alt = image.name;
    $('#image-dialog').showModal();
  }
  $('#image-close').addEventListener('click', () => $('#image-dialog').close());
  $('#image-dialog').addEventListener('close', () => imageReturnFocus?.focus());
  function gallery(images) {
    const row = el('div', 'gallery');
    images.forEach(image => { const link = button(`查看原图：${image.name}`, null, () => openImage(image)); link.textContent = ''; const img = el('img'); img.src = image.url; img.alt = image.name; link.append(img, el('span', 'gallery-name', image.name)); row.append(link); });
    return row;
  }
  const mainStream = $('#stream-content');
  $('#session-tab-title').textContent = '为笔记添加标签筛选';
  const mainItems = [
    { id: 'request', kind: 'user', source: '为 Moss Notes 加上标签筛选。保留搜索输入，支持用键盘切换标签，参考附件中的布局。', images: [{ name: '标签筛选参考.png', url: 'stream-m3-assets/workspace-reference.png' }] },
    { id: 'private-state', visibility: 'hidden', kind: 'extension', source: '隐藏状态样例：不进入信息流或复制内容。' },
    { id: 'intro', kind: 'prose', source: '我会先确认搜索与标签的边界，再补充组合筛选和键盘操作。交互检查由旁边的会话跟进。' },
    { id: 'thinking', kind: 'thinking', title: '思考', icon: 'thinking', target: '保持搜索与标签状态独立', sections: [{ label: '思考', format: 'text', source: '先保留搜索输入，再组合标签条件。\n\n```text\n不要在切换标签时清空 query。\n```\n\t键盘焦点仍留在筛选栏。\n' }] },
    { id: 'read-search', kind: 'operation', title: 'read', target: 'src/search.ts', sections: [{ label: '输入', format: 'json', source: '{\n  "path": "src/search.ts"\n}' }, { label: '输出', format: 'typescript', source: files['src/search.ts'] }] },
    { id: 'read-tags', kind: 'operation', title: 'read', target: 'src/tags.ts', sections: [{ label: '输入', format: 'json', source: '{\n  "path": "src/tags.ts"\n}' }, { label: '输出', format: 'typescript', source: files['src/tags.ts'] }] },
    { id: 'extension-note', kind: 'extension', title: '扩展消息 · 工作区约定', source: '标签切换应保留搜索词；不自动修改用户已有的笔记。' },
    { id: 'background', kind: 'activity', title: '子代理 · 2 项任务', value: '运行中' },
    { id: 'result', kind: 'prose', source: '### 筛选流程已整理\n\n- 搜索词与标签同时生效。\n- 切换标签时保留搜索内容。\n- 空结果提供清除筛选的入口。\n\n键盘与辅助功能检查仍在进行。\n', blocks: [{ kind: 'heading', text: '筛选流程已整理' }, { kind: 'list', items: ['搜索词与标签同时生效。', '切换标签时保留搜索内容。', '空结果提供清除筛选的入口。'] }, { kind: 'p', text: '键盘与辅助功能检查仍在进行。' }] },
  ];
  renderStream(mainStream, mainItems);
  const resultLink = button('打开 src/search.ts', null, () => { selectFile('src/search.ts'); $('#file-tab').focus(); }); resultLink.className = 'file-link stream-file-link'; mainStream.append(resultLink);
  const reviewStream = $('#review-content');
  renderStream(reviewStream, [
    { id: 'review-request', kind: 'user', source: '检查标签筛选的键盘操作。保留当前搜索内容，并确认标签有可读的辅助功能名称。' },
    { id: 'setting-change', kind: 'marker', title: '思考强度', value: 'High', source: '思考强度：High\n记录来自本地演示中的设置变更。' },
    { id: 'history-summary', kind: 'summary', title: '上下文摘要', source: '此前已确认：搜索与标签可以组合使用，切换标签不清空输入。接下来检查焦点移动和辅助功能名称。' },
    { id: 'review-read', kind: 'operation', title: 'read', target: 'src/tags.ts', sections: [{ label: '输入', format: 'json', source: '{\n  "path": "src/tags.ts"\n}' }, { label: '输出', format: 'typescript', source: files['src/tags.ts'] }] },
    { id: 'failed-check', kind: 'operation', title: 'bash', icon: 'terminal', target: 'npm run test:keyboard', state: 'failed', sections: [{ label: '输入', format: 'shell', source: 'npm run test:keyboard\n' }, { label: '输出', format: 'text', source: 'FAIL keyboard.test.ts\n\nExpected: accessible name for the tag button\nReceived: ""\n\n1 check failed.\n' }] },
    { id: 'check-warning', kind: 'notice', severity: 'warning', title: '标签按钮缺少辅助功能名称', source: '标签按钮缺少辅助功能名称。检查结果已保留，可展开上方命令查看原因。' },
    { id: 'partial-response', kind: 'failure', source: '已确认左右键切换不会清空搜索内容。还需要补齐标签按钮的辅助功能名称。', title: '回复中断', reason: '连接中断，已保留上方生成内容。', detail: 'Connection closed before the response completed.\n' },
    { id: 'unknown-result', kind: 'unknown', format: 'json', source: '{\n  "check": "keyboard-navigation",\n  "additionalResult": ["标签名称待确认"]\n}\n' },
  ]);

  const menu = el('div', 'choice-menu'); menu.setAttribute('popover', 'auto'); document.body.append(menu);
  function choose(anchor, choices, current, onSelect) {
    if (menu.matches(':popover-open')) menu.hidePopover();
    const search = el('input'); search.type = 'search'; search.placeholder = '搜索'; search.setAttribute('aria-label', '搜索选项');
    const list = el('div');
    const render = () => { list.replaceChildren(); choices.filter(value => value.toLowerCase().includes(search.value.toLowerCase())).forEach(value => { const option = button(`${value}${value === current ? ' ✓' : ''}`, null, () => { onSelect(value); menu.hidePopover(); anchor.focus(); }); list.append(option); }); };
    menu.replaceChildren(search, list); render(); search.addEventListener('input', render);
    menu.showPopover(); const rect = anchor.getBoundingClientRect();
    menu.style.left = `${Math.min(rect.left, innerWidth - menu.offsetWidth - 12)}px`;
    menu.style.top = `${Math.max(8, rect.top - menu.offsetHeight - 8)}px`; search.focus();
    search.addEventListener('keydown', event => { if (event.key === 'ArrowDown') { event.preventDefault(); $('button', list)?.focus(); } });
    menu.onkeydown = event => { if (event.key === 'Escape') anchor.focus(); if (['ArrowDown', 'ArrowUp'].includes(event.key) && document.activeElement !== search) { event.preventDefault(); const options = $$('button', list); const index = options.indexOf(document.activeElement); options[(index + (event.key === 'ArrowDown' ? 1 : -1) + options.length) % options.length]?.focus(); } };
  }
  const sessions = [];
  function mountComposer(pane, stream, label) {
    const composer = $('.composer', pane); const input = $('textarea', composer); const picker = $('input[type="file"]', composer);
    const attachmentHost = $('.composer-attachments', composer); const toolbar = $('.composer-settings', composer);
    const send = $('.send', composer); const stop = $('.stop', composer);
    const queue = el('div', 'queue'); composer.before(queue);
    const state = { pane, stream, input, images: [], queue: [], running: false, timer: null, model: 'demo / coding-model', thinking: 'High' }; sessions.push(state);
    toolbar.append(button('添加图片', 'paperclip', () => picker.click()));
    const model = button(state.model, null, () => choose(model, ['demo / coding-model', 'demo / reasoning-model'], state.model, value => { state.model = value; model.textContent = value; }));
    const thinking = button(state.thinking, null, () => choose(thinking, ['Off', 'Minimal', 'Low', 'Medium', 'High'], state.thinking, value => { state.thinking = value; thinking.textContent = value; }));
    const ring = el('span', 'context-ring'); ring.setAttribute('role', 'img'); ring.setAttribute('aria-label', '上下文已使用 42.3%'); ring.title = '42.3% · 42,232 / 100,000 tokens（演示）';
    const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg'); svg.setAttribute('viewBox', '0 0 20 20');
    for (const foreground of [false, true]) { const circle = document.createElementNS(svg.namespaceURI, 'circle'); for (const [key, value] of Object.entries({ cx:10, cy:10, r:8, fill:'none', stroke:foreground ? 'currentColor' : 'var(--outline)', 'stroke-width':3, ...(foreground ? { 'stroke-dasharray':'21.3 50.3', transform:'rotate(-90 10 10)' } : {}) })) circle.setAttribute(key, value); svg.append(circle); } ring.append(svg); toolbar.append(model, thinking, ring);
    function update() { const hasDraft = Boolean(input.value.trim() || state.images.length); send.disabled = !hasDraft; send.hidden = state.running && !hasDraft; stop.hidden = !state.running; send.title = state.running ? '加入队列' : '发送 (Enter)'; send.setAttribute('aria-label', state.running ? '加入队列' : `发送${label}消息`); }
    function paintImages() { attachmentHost.replaceChildren(); attachmentHost.hidden = !state.images.length; state.images.forEach((image, index) => { const item = el('div', 'attachment'); const img = el('img'); img.src = image.url; img.alt = image.name; item.append(img, button(`移除 ${image.name}`, 'close', () => { state.images.splice(index, 1); paintImages(); update(); })); attachmentHost.append(item); }); }
    function paintQueue() { queue.replaceChildren(); state.queue.forEach((draft, index) => { const row = el('div', 'queue-row'); const text = el('span', '', `${index + 1}. ${draft.text || `${draft.images.length} 张图片`}`); text.title = draft.text; row.append(text, button('恢复到输入框', 'undo', () => { if (input.value || state.images.length) return announce('先处理当前草稿，再恢复队列消息。'); state.queue.splice(index, 1); input.value = draft.text; state.images = draft.images; paintImages(); paintQueue(); update(); input.focus(); }), button('移除排队消息', 'close', () => { state.queue.splice(index, 1); paintQueue(); })); queue.append(row); }); }
    function run(draft) { state.running = true; state.onPhase?.('running'); const message = prose(draft.text, 'user'); if (draft.images.length) message.append(gallery(draft.images)); stream.append(message); update(); stream.parentElement.scrollTop = stream.parentElement.scrollHeight; state.timer = setTimeout(() => { stream.append(prose('演示消息已收到。这是本地预览回复，未调用 Pi 或模型。')); state.running = false; state.onPhase?.('complete'); update(); if (state.queue.length) { const next = state.queue.shift(); paintQueue(); run(next); } }, 1600); }
    function submit() { if (!input.value.trim() && !state.images.length) return; const draft = { text:input.value, images:state.images }; input.value = ''; state.images = []; paintImages(); if (state.running) { state.queue.push(draft); paintQueue(); } else run(draft); update(); input.focus(); }
    function attach(list) { for (const file of list) { if (!file.type.startsWith('image/')) continue; if (file.size > 20 * 1024 * 1024) { announce('浏览器预览仅接收 20 MB 以内的图片。'); continue; } const url = URL.createObjectURL(file); objectUrls.add(url); state.images.push({ name:file.name, url }); } paintImages(); update(); }
    input.addEventListener('input', update); input.addEventListener('keydown', event => { if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); submit(); } });
    composer.addEventListener('paste', event => { const images = [...event.clipboardData.files].filter(file => file.type.startsWith('image/')); if (images.length) { event.preventDefault(); attach(images); } });
    composer.addEventListener('dragover', event => { if (event.dataTransfer.types.includes('Files')) event.preventDefault(); });
    composer.addEventListener('drop', event => { event.preventDefault(); attach(event.dataTransfer.files); });
    picker.addEventListener('change', () => { attach(picker.files); picker.value = ''; }); send.addEventListener('click', submit);
    stop.addEventListener('click', () => { clearTimeout(state.timer); state.running = false; state.onPhase?.('cancelled'); stream.append(prose('演示回复已停止。排队内容保留，可恢复到输入框。')); update(); });
    update(); state.update = update; return state;
  }
  mountComposer($('#workspace-primary'), mainStream, '会话'); mountComposer($('.review-pane'), reviewStream, '检查');
  // The browser does not create native sessions; leave both retained drafts intact.
  function newSession(pane) {
    const old = sessions.find(value => value.pane === pane);
    if (old.input.value || old.images.length) return announce('当前草稿已保留；请先发送或清空后再尝试新会话。');
    announce('预览不创建真实会话，可以直接在当前输入框试发消息。'); old.input.focus();
  }
  $$('.new-session').forEach(control => control.addEventListener('click', () => newSession(control.closest('.pane'))));
  $('#review-tab').addEventListener('click', () => $('.review-viewport').focus());
  $('#native-split-toggle').addEventListener('click', event => { const hidden = frame.classList.toggle('secondary-hidden'); event.currentTarget.setAttribute('aria-expanded', !hidden); });
  $('#native-sessions-toggle').addEventListener('click', event => { const hidden = frame.classList.toggle('rail-collapsed'); event.currentTarget.setAttribute('aria-expanded', !hidden); });
  $('#terminal-toggle').addEventListener('click', event => { const hidden = frame.classList.toggle('terminal-hidden'); event.currentTarget.setAttribute('aria-expanded', !hidden); event.currentTarget.setAttribute('aria-label', hidden ? '显示终端' : '收起终端'); });
  frame.classList.add('terminal-hidden'); $('#terminal-toggle').setAttribute('aria-expanded', 'false'); $('#terminal-toggle').setAttribute('aria-label', '显示终端');
  const terminalText = '❯ npm run verify\n\n✓ TypeScript · no errors\n✓ search.test.ts\n✓ keyboard.test.ts\n\nAll checks passed.\n\n（虚构终端输出，不执行命令）';
  $('#terminal-output').textContent = terminalText;
  $('#terminal-copy').addEventListener('click', () => copy(terminalText)); $('#terminal-replay').addEventListener('click', () => announce('这是只读的终端输出示例，不执行命令。'));
  divider($('.workspace-column-divider'), 'x', 30, 70, 50, () => 100 / $('.panes').clientWidth, value => frame.style.setProperty('--workspace-left', `${value}%`));
  divider($('.workspace-row-divider'), 'y', 30, 75, 65, () => 100 / $('#workspace-secondary').clientHeight, value => $('.terminal-pane').style.flexBasis = `${100 - value}%`);
  const navDivider = el('div', 'workspace-divider nav-divider'); navDivider.setAttribute('aria-label', '调整项目导航宽度'); $('.navigator').after(navDivider);
  divider(navDivider, 'x', 280, 600, 280, () => 1, value => frame.style.setProperty('--nav', `${value}px`));

  let drawerTab = 'agents'; let placement = 'sidebar'; let drawerReturn;
  const agentPane = $('#sa-pane'); const agentViewport = $('#sa-viewport');
  function openDrawer(tab) { drawerReturn = document.activeElement; drawerTab = tab; frame.classList.add('drawer-open'); syncDrawer(); $(`#drawer-tab-${tab}`).focus(); }
  function closeDrawer() { const hadFocus = $('#workspace-drawer').contains(document.activeElement); frame.classList.remove('drawer-open'); syncDrawer(); if (hadFocus) { const target = drawerReturn?.isConnected && !$('#workspace-drawer').contains(drawerReturn) && drawerReturn.getClientRects().length ? drawerReturn : $('#sa-launcher'); target.focus(); } }
  function syncDrawer() { for (const tab of ['files', 'agents']) { const selected = drawerTab === tab; $(`#drawer-tab-${tab}`).setAttribute('aria-selected', selected); $(`#drawer-tab-${tab}`).tabIndex = selected ? 0 : -1; $(`#drawer-${tab}`).hidden = !selected; } $('.drawer-toolbar').hidden = drawerTab === 'agents'; $('#native-files-toggle').setAttribute('aria-expanded', frame.classList.contains('drawer-open')); $('#sa-launcher').setAttribute('aria-expanded', !agentPane.hidden && (placement === 'dock' || (frame.classList.contains('drawer-open') && drawerTab === 'agents'))); }
  function showAgents(where) { placement = where; agentPane.hidden = false; frame.classList.toggle('agents-docked', where === 'dock'); if (where === 'dock') { $('.panes').append(agentPane); closeDrawer(); } else { $('#drawer-agent-host').append(agentPane); openDrawer('agents'); } $$('.sa-place').forEach(control => control.classList.toggle('selected', control.dataset.placement === where)); syncDrawer(); }
  $('#drawer-close').addEventListener('click', closeDrawer); $('#native-files-toggle').addEventListener('click', () => frame.classList.contains('drawer-open') ? closeDrawer() : openDrawer('files'));
  $('#sa-launcher').addEventListener('click', () => showAgents(placement));
  $$('.drawer-tab').forEach(tab => tab.addEventListener('click', () => { drawerTab = tab.id.endsWith('files') ? 'files' : 'agents'; if (drawerTab === 'agents') showAgents('sidebar'); else syncDrawer(); }));
  tabKeys($$('.drawer-tab'), tab => tab.click());
  function closeAgents() { agentPane.hidden = true; frame.classList.remove('agents-docked'); if (placement === 'sidebar') closeDrawer(); syncDrawer(); $('#sa-launcher').focus(); }
  $('#sa-panel-close').addEventListener('click', closeAgents); $('#sa-maximize').hidden = true; $('#sa-pane-tab').setAttribute('aria-selected', 'true'); $('#sa-pane-tab').addEventListener('click', () => agentViewport.focus());
  const toolbar = el('div', 'sa-toolbar'); const scope = el('select'); scope.setAttribute('aria-label', '子代理所属会话');
  for (const [value, label] of [['main', '为笔记添加标签筛选'], ['review', '检查键盘导航'], ['all', '全部会话']]) { const option = el('option', '', label); option.value = value; scope.append(option); } toolbar.append(scope);
  for (const [where, label, glyph] of [['dock', '放入 Dock', 'panel-left'], ['sidebar', '放入侧栏', 'panel-right']]) { const control = button(label, glyph, () => showAgents(where)); control.classList.add('sa-place'); control.dataset.placement = where; control.classList.toggle('selected', where === placement); toolbar.append(control); }
  toolbar.append(button('关闭子代理面板', 'close', closeAgents)); agentViewport.before(toolbar); $('#drawer-agent-host').append(agentPane); agentPane.hidden = false;
  const drawerDivider = el('div', 'workspace-divider drawer-divider'); drawerDivider.setAttribute('aria-label', '调整右侧面板宽度'); $('.files').before(drawerDivider);
  divider(drawerDivider, 'x', 180, 480, 320, () => -1, value => frame.style.setProperty('--drawer', `${value}px`));
  const states = { running:['运行中', 'loader'], complete:['已完成', 'check'], queued:['排队中', 'clock'], partial:['部分完成', 'warning'] };
  const runs = [
    { id:'workflow', label:'标签筛选检查', kind:'工作流', state:'running', session:'main', children:[
      { id:'index', label:'索引检查', kind:'子代理', state:'complete', turns:3, tools:5, target:['demo-owner','demo-provider','run-index','agent-index'], historyMissing:true },
      { id:'review', label:'交互评审', kind:'子代理', state:'running', tool:'read', turns:4, tools:6, target:['demo-owner','demo-provider','run-review','agent-review'] },
      { id:'test', label:'测试验证', kind:'执行步骤', state:'queued' },
    ] },
    { id:'labels', label:'检查标签的辅助功能名称', kind:'子代理', state:'running', session:'main', turns:3, tools:5, attention:true, legacy:true },
  ];
  // Retained child views are keyed by full observation identity, never by name.
  const childViews = new Map(); let activeChild;
  const childPane = $('.review-pane'); const childTabs = $('.tabs', childPane);
  const parentStatus = $('#session-tab-status');
  const phaseLabels = { running:'运行中', compacting:'正在压缩上下文', retrying:'等待重试', waiting:'等待输入', complete:'已完成', cancelled:'已取消', failed:'失败' };
  function paintDockState(dot, phase, fresh = true) {
    dot.className = 'session-tab-status'; dot.dataset.phase = phase; dot.dataset.live = String(fresh);
    dot.style.animationDelay = `${-(performance.now() % 1800)}ms`;
    dot.hidden = phase === 'complete';
    const label = `${fresh ? '' : '最后已知状态：'}${phaseLabels[phase]}`;
    dot.title = label; dot.setAttribute('aria-label', label); dot.setAttribute('role', 'img');
  }
  paintDockState(parentStatus, 'compacting');
  sessions[0].onPhase = phase => paintDockState(parentStatus, phase);
  function activateChild(view, focus = true) {
    activeChild = view;
    $('.review-viewport').hidden = Boolean(view); $('.review-form').hidden = Boolean(view);
    $('#review-tab').setAttribute('aria-selected', String(!view));
    childViews.forEach(child => { child.host.hidden = child !== view; child.tab.setAttribute('aria-selected', String(child === view)); });
    if (view) {
      frame.classList.remove('secondary-hidden'); $('#native-split-toggle').setAttribute('aria-expanded', 'true');
      if (focus) view.tab.focus();
    }
  }
  $('#review-tab').addEventListener('click', () => { activateChild(undefined); $('.review-viewport').focus(); });
  childTabs.addEventListener('keydown', event => {
    if (!['ArrowLeft','ArrowRight','Home','End'].includes(event.key) || event.target.getAttribute('role') !== 'tab') return;
    const tabs = $$('[role="tab"]', childTabs).filter(tab => tab.getClientRects().length);
    const index = tabs.indexOf(event.target); const next = event.key === 'Home' ? 0 : event.key === 'End' ? tabs.length - 1 : (index + (event.key === 'ArrowLeft' ? -1 : 1) + tabs.length) % tabs.length;
    event.preventDefault(); tabs[next].click(); tabs[next].focus();
  });
  function paintChild(view) {
    paintDockState(view.dot, view.phase, view.fresh);
    view.host.dataset.fresh = String(view.fresh);
    view.host.dataset.working = String(view.phase === 'running');
    view.observation.textContent = view.fresh ? `父会话：为笔记添加标签筛选 · 子代理：${phaseLabels[view.phase]}` : `观察已断开 · 子代理上次为${phaseLabels[view.phase]}，未确认结束`;
    const blocked = !view.fresh || ['complete','cancelled','failed'].includes(view.phase);
    view.send.disabled = blocked || Boolean(view.pending) || !view.input.value.trim();
    view.input.placeholder = blocked ? '当前不可发送，草稿保留' : '向此子代理追加指示…';
    view.receipt.textContent = view.pending ? (view.pending.uncertain ? '发送结果未知，草稿已保留；等待同一请求的确认。' : '已派发，等待子代理确认；尚未视为接收。') : view.receiptText || '独立子代理指示 · 不发送到父会话';
    for (const row of $$('.tool', view.host)) {
      row.dataset.state = view.toolState;
      const status = $('.tool-status', row); const [label, glyph] = streamStates[view.toolState];
      status.replaceChildren(icon(glyph), el('span', '', `${view.fresh && view.phase === 'running' ? '' : '上次：'}${label}`));
      status.title = status.textContent; status.setAttribute('aria-label', status.textContent);
    }
    view.value.fresh = view.fresh; view.value.state = view.phase === 'complete' ? 'complete' : view.phase === 'failed' ? 'partial' : 'running';
    renderAgents();
  }
  function openChild(value, focus = true) {
    if (!value.target) return;
    const key = JSON.stringify(value.target); let view = childViews.get(key);
    if (view) { view.tabWrap.hidden = false; activateChild(view, focus); return view; }
    const serial = childViews.size + 1;
    const tabWrap = el('div', 'child-tab-wrap'); const tab = button(`子代理 · ${value.label}`, null, () => activateChild(view));
    tab.className = 'tab child-tab'; tab.setAttribute('role', 'tab'); tab.id = `child-tab-${serial}`;
    tab.textContent = value.label; const dot = el('span'); tab.append(dot);
    const close = button(`关闭 ${value.label} 对话`, 'close', () => { tabWrap.hidden = true; view.host.hidden = true; if (activeChild === view) { activateChild(undefined); $('#review-tab').focus(); } });
    close.classList.add('child-tab-close'); tabWrap.append(tab, close); childTabs.append(tabWrap);
    const host = el('section', 'child-surface'); host.id = `child-surface-${serial}`; host.setAttribute('role', 'tabpanel'); host.setAttribute('aria-labelledby', tab.id); tab.setAttribute('aria-controls', host.id);
    const observation = el('div', 'child-observation'); observation.setAttribute('role', 'status'); observation.setAttribute('aria-live', 'polite');
    const viewport = el('div', 'conversation child-viewport'); viewport.tabIndex = 0; viewport.setAttribute('aria-label', `${value.label} 对话`);
    const stream = el('div', 'reading-column'); viewport.append(stream);
    if (value.historyMissing) stream.append(notice({ title:'完整历史不可用', source:'当前观察只有任务与已保存输出，不能还原完整对话。' }), payload('任务', '检查搜索索引与标签组合。'), payload('已保存输出', '索引检查已完成。'));
    else renderStream(stream, [
      { id:`child-task-${serial}`, kind:'user', source:'检查标签切换、焦点顺序与辅助功能名称。保留搜索输入，报告具体发现。' },
      { id:`child-intro-${serial}`, kind:'prose', source:'搜索词在切换标签后仍然保留。我正在核对标签按钮的辅助功能名称。' },
      { id:`child-tool-${serial}`, kind:'operation', title:'read', target:'src/tags.ts', state:'running', sections:[{label:'输入', format:'json', source:'{"path":"src/tags.ts"}'},{label:'当前输出', format:'typescript', source:files['src/tags.ts']}] },
    ]);
    const form = el('div', 'composer-spacing child-form'); const composer = el('div', 'composer');
    const input = el('textarea'); input.setAttribute('aria-label', `向 ${value.label} 追加指示`);
    const bar = el('div', 'composer-toolbar'); bar.append(el('span', 'child-input-label', '仅发送给此子代理'));
    const send = button('发送子代理指示', 'up', () => {
      if (send.disabled) return;
      view.pending = { id:`${key}:${++view.sequence}`, text:input.value, uncertain:false };
      paintChild(view);
    }); send.classList.add('send'); bar.append(send); composer.append(input, bar);
    const receipt = el('div', 'child-receipt'); receipt.setAttribute('role', 'status'); form.append(composer, receipt);
    host.append(observation, viewport, form); childPane.append(host);
    view = { key, value, tabWrap, tab, dot, host, observation, input, send, receipt, fresh:true, phase:value.state === 'complete' ? 'complete' : 'running', toolState:'running', pending:null, sequence:0 };
    childViews.set(key, view); input.addEventListener('input', () => paintChild(view));
    input.addEventListener('keydown', event => { if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); send.click(); } });
    paintChild(view); activateChild(view, focus); return view;
  }
  const expanded = new Set(['workflow']); let selected;
  function renderAgents(focusId) {
    const host = $('#sa-content'); const scroll = agentViewport.scrollTop; host.replaceChildren();
    const tree = el('ul', 'sa-roots');
    function row(value) { const item = el('li'); const line = el('div', `sa-row${selected === value ? ' current' : ''}`); line.dataset.id = value.id;
      if (value.children) { const control = button(`${expanded.has(value.id) ? '收起' : '展开'} ${value.label}`, 'chevron', () => { if (!expanded.delete(value.id)) expanded.add(value.id); renderAgents(value.id); }); control.className = 'sa-disclosure'; control.setAttribute('aria-expanded', expanded.has(value.id)); line.append(control); } else line.append(el('span', 'sa-disclosure'));
      const control = button(`查看 ${value.label}`, null, () => { selected = selected === value ? undefined : value; renderAgents(value.id); if (selected) $('.sa-inspector').scrollIntoView({ block:'nearest' }); }); control.className = 'sa-select'; control.textContent = ''; control.append(icon(value.children ? 'branch' : 'bot'));
      const text = el('span', 'sa-node-text'); text.append(el('span', 'sa-node-label', value.label)); text.title = value.label; const meta = el('span', 'sa-node-meta');
      [value.kind, value.tool, value.turns !== undefined ? `${value.turns} 轮` : '', value.tools !== undefined ? `${value.tools} 次工具调用` : ''].filter(Boolean).forEach(label => meta.append(el('span', '', label)));
      if (value.attention) meta.append(el('span', 'sa-attention', '需要关注')); text.append(meta); control.append(text); line.append(control);
      const status = el('span', `sa-state ${value.state}${value.fresh === false ? ' stale' : ''}`); const descriptor = states[value.state]; status.append(icon(descriptor[1]), el('span', '', `${value.fresh === false ? '上次：' : ''}${descriptor[0]}`)); line.append(status); item.append(line);
      if (value.children && expanded.has(value.id)) { const children = el('ul', 'sa-children'); children.append(...value.children.map(row)); item.append(children); } return item;
    }
    const visible = runs.filter(run => scope.value === 'all' || run.session === scope.value); tree.append(...visible.map(row)); host.append(tree);
    if (!visible.length) host.append(el('p', 'sa-empty', '此会话暂无子代理。'));
    if (selected) { const inspector = el('section', 'sa-inspector'); const heading = el('div', 'sa-inspector-heading', selected.label); heading.append(button('关闭代理详情', 'close', () => { const id = selected.id; selected = undefined; renderAgents(id); })); inspector.append(heading);
      const detail = el('div', 'sa-detail'); detail.append(payload('任务', `检查 ${selected.label}。\n\n保留已有搜索输入，核对标签选中状态和键盘操作。\n\n这是虚构项目中的任务。`));
      const actions = el('div', 'sa-inspector-actions'); actions.append(button('刷新任务', 'refresh', () => { renderAgents(); announce('演示任务已刷新，子对话与草稿保留。'); }));
      if (selected.target) { const value = selected; const open = button('打开对话', null, () => openChild(value)); open.className = 'open-child'; actions.append(open); }
      else actions.append(el('span', 'sa-empty', '此条目没有可打开的子会话。'));
      inspector.append(detail, actions); host.append(inspector);
    }
    agentViewport.scrollTop = scroll;
    if (focusId) $(`[data-id="${focusId}"] .sa-select`, host)?.focus({ preventScroll:true });
  }
  scope.addEventListener('change', () => { selected = undefined; renderAgents(); }); renderAgents(); syncDrawer();

  // Explicit browser events, outside the product surface. No fake progress timer.
  const demo = el('details', 'motion-demo'); demo.append(el('summary', '', '动态状态演示'));
  const demoBody = el('div', 'motion-demo-body'); demoBody.append(el('p', '', '仅模拟事件，不连接 Pi。父子状态各自更新。'));
  function demoGroup(title, actions) { const group = el('div', 'motion-demo-group'); group.append(el('strong', '', title)); for (const [label, action] of actions) group.append(button(label, null, action)); demoBody.append(group); }
  demoGroup('父会话', [['压缩开始', () => paintDockState(parentStatus, 'compacting')], ['等待重试', () => paintDockState(parentStatus, 'retrying')], ['压缩结束，继续工作', () => paintDockState(parentStatus, 'running')], ['压缩取消', () => paintDockState(parentStatus, 'running')], ['压缩失败', () => paintDockState(parentStatus, 'failed')], ['会话已结束', () => paintDockState(parentStatus, 'complete')]]);
  const demoChild = openChild(runs[0].children[1], false);
  function childEvent(change) { const view = activeChild || demoChild; change(view); paintChild(view); }
  demoGroup('当前子代理', [['打开对话', () => openChild(runs[0].children[1])], ['正在压缩', () => childEvent(v => { v.phase = 'compacting'; })], ['等待重试', () => childEvent(v => { v.phase = 'retrying'; })], ['继续工作', () => childEvent(v => { v.phase = 'running'; })], ['工具完成', () => childEvent(v => { v.toolState = 'complete'; })], ['观察断开', () => childEvent(v => { v.fresh = false; })], ['恢复观察', () => childEvent(v => { v.fresh = true; })], ['执行结束', () => childEvent(v => { v.phase = 'complete'; })]]);
  demoGroup('指示回执', [['结果未知', () => childEvent(v => { if (v.pending) v.pending.uncertain = true; })], ['确认接收', () => childEvent(v => { if (!v.pending) return; if (v.input.value === v.pending.text) v.input.value = ''; v.receiptText = '子代理已确认接收。对话等待后续观察更新。'; v.pending = null; })], ['明确拒绝', () => childEvent(v => { if (!v.pending) return; v.receiptText = '子代理未接收，草稿已保留。'; v.pending = null; })]]);
  demo.append(demoBody); $('.preview-note').append(demo);

  const systemDark = matchMedia('(prefers-color-scheme: dark)');
  const translated = { settings:'Settings', description:'Make MiniPi feel like yours.', appearance:'Appearance', syntax:'Code highlighting', fonts:'Fonts', language:'Language', projects:'Projects', files:'Files', appearanceHint:'Choose your display mode and accent colour.', mode:'Display mode', light:'Light', dark:'Dark', system:'Follow system', colour:'Accent colour', session:'Session', previewMessage:'Start a new idea here.', previewInput:'Message Pi…', syntaxHint:'Choose highlighting for the file editor.', lightSyntax:'In light mode', darkSyntax:'In dark mode', syntaxFollow:'The editor follows the theme for the current appearance.', resources:'Languages & themes', bundled:'Built in', resourceHint:'Resource operations are local browser demonstrations.', import:'Import resources', reload:'Reload resources', languageHint:'Choose the interface language.', interfaceLanguage:'Interface language', languageNote:'Conversation and file content remain in their original language.', reset:'Reset this page', done:'Done' };
  const originalText = new Map($$('[data-settings-copy]').map(node => [node, node.textContent]));
  const english = () => settings.locale === 'en-US' || (settings.locale === 'system' && !navigator.language.toLowerCase().startsWith('zh'));
  function applySettings() {
    const mode = settings.mode === 'system' ? systemDark.matches ? 'dark' : 'light' : settings.mode;
    document.documentElement.dataset.theme = mode;
    appearance.palette(settings.preset, mode).forEach((value,index) => document.documentElement.style.setProperty(['--primary','--on-primary','--container','--on-container'][index],value));
    const resolve = (key, fallback) => settings.fonts[key] || settings.fonts.unified || fallback;
    for (const [variable, key, fallback] of [['--ui','ui','-apple-system, BlinkMacSystemFont, sans-serif'], ['--reading','ui','"Helvetica Neue", Arial, sans-serif'], ['--mono','terminal','ui-monospace, Menlo, monospace'], ['--file','file','ui-monospace, Menlo, monospace']]) { const family = resolve(key, ''); document.documentElement.style.setProperty(variable, family ? `${JSON.stringify(family)}, ${fallback}` : fallback); }
    $$('[data-mode-tile]').forEach(node => node.setAttribute('aria-pressed', node.dataset.modeTile === settings.mode));
    $$('.swatch').forEach(node => node.setAttribute('aria-pressed', node.dataset.preset === settings.preset));
    const en = english(); document.documentElement.lang = en ? 'en-US' : 'zh-CN';
    originalText.forEach((text,node) => { node.textContent = en ? translated[node.dataset.settingsCopy] || text : text; });
    sessions.forEach(state => { state.input.placeholder = en ? 'Message Pi or queue guidance' : '发送消息，或排队追加指示'; });
    $$('[name="settings-locale"]').forEach(node => { node.checked = node.value === settings.locale; });
    $('#settings-system-locale').textContent = navigator.language;
    $('#settings-mode-hint').textContent = en ? 'Changes apply immediately in this preview.' : '更改即时应用到当前工作区。';
    for (const key of ['unified','ui','terminal','file']) { const family = resolve(key, key === 'file' || key === 'terminal' ? 'monospace' : 'system-ui'); $(`#font-effective-${key}`).textContent = `${en ? 'Effective' : '实际字体'}：${family}`; $(`#font-sample-${key}`).style.fontFamily = `${JSON.stringify(family)}, ${key === 'file' || key === 'terminal' ? 'monospace' : 'sans-serif'}`; $(`#font-${key}`).value = settings.fonts[key]; }
    const syntax = mode === 'dark' ? settings.syntaxDark : settings.syntaxLight; const github = syntax === 'github' || (syntax === 'default' && mode === 'light');
    for (const [key,value] of Object.entries({ '--code-bg':github ? '#fff' : '#2b303b', '--code-text':github ? '#24292e' : '#c0c5ce', '--code-keyword':github ? '#a626a4' : '#b48ead', '--code-string':github ? '#4078f2' : '#a3be8c' })) $('#syntax-sample').style.setProperty(key,value);
    $('#syntax-sample-name').textContent = github ? 'GitHub' : 'Base16 Ocean Dark';
    $('#syntax-light').value = settings.syntaxLight; $('#syntax-dark').value = settings.syntaxDark;
  }
  function saveSettings() { applySettings(); try { localStorage.setItem(appearance.storageKey, JSON.stringify(settings)); $('#settings-save-status').textContent = english() ? 'Saved to this preview' : '已保存到本地预览'; } catch { $('#settings-save-status').textContent = '本次已应用，浏览器未允许保存'; } }
  appearance.presets.forEach(([name,seed]) => { const swatch = button(name, null, () => { settings.preset = name; saveSettings(); }); swatch.className = 'swatch'; swatch.dataset.preset = name; swatch.textContent = ''; swatch.style.setProperty('--swatch',seed); swatch.append(el('i'),el('span','',name)); $('#swatch-row').append(swatch); });
  $$('[data-mode-tile]').forEach(node => node.addEventListener('click', () => { settings.mode = node.dataset.modeTile; saveSettings(); }));
  for (const mode of ['light','dark']) { const select = $(`#syntax-${mode}`); for (const [id,label] of [['default','跟随默认'],['github','GitHub'],['ocean','Base16 Ocean Dark']]) { const option = el('option','',label); option.value = id; select.append(option); } select.addEventListener('change', () => { settings[mode === 'dark' ? 'syntaxDark' : 'syntaxLight'] = select.value; saveSettings(); }); }
  $$('[name="settings-locale"]').forEach(node => node.addEventListener('change', () => { settings.locale = node.value; saveSettings(); }));
  for (const [key,label] of [['unified','统一字体'],['ui','界面字体'],['terminal','终端字体'],['file','文件字体']]) { const field = el('section','font-field'); const heading = el('div','font-heading',label); const effective = el('small'); effective.id = `font-effective-${key}`; heading.append(effective); const select = el('select'); select.id = `font-${key}`; select.setAttribute('aria-label',label); const names = [...new Set(['','Arial','Helvetica Neue','Menlo','monospace',settings.fonts[key]].filter(value => typeof value === 'string'))]; names.forEach(name => { const option = el('option','',name || (key === 'unified' ? '系统字体' : '继承统一字体')); option.value = name; select.append(option); }); select.addEventListener('change', () => { settings.fonts[key] = select.value; saveSettings(); }); const sample = el('div','font-sample','MiniPi 工作区 · The quick brown fox · 0123456789'); sample.id = `font-sample-${key}`; field.append(heading,select,sample); $('#font-choices').append(field); }
  let settingsTab = 'appearance'; let settingsReturn;
  function selectSettings(tab) { settingsTab = tab; $$('.settings-tab').forEach(node => { const active = node.dataset.settingsTab === tab; node.setAttribute('aria-selected',active); node.tabIndex = active ? 0 : -1; $(`#settings-${node.dataset.settingsTab}`).hidden = !active; }); }
  function openSettings() { settingsReturn = document.activeElement; selectSettings('appearance'); $('#settings-dialog').showModal(); $('#settings-tab-appearance').focus(); }
  $('#settings-toggle').addEventListener('click',openSettings);
  $$('.settings-tab').forEach(tab => tab.addEventListener('click', () => selectSettings(tab.dataset.settingsTab))); tabKeys($$('.settings-tab'), tab => tab.click());
  for (const id of ['settings-close','settings-done']) $(`#${id}`).addEventListener('click', () => $('#settings-dialog').close());
  $('#settings-dialog').addEventListener('close', () => settingsReturn?.focus());
  $('#settings-reset').addEventListener('click', () => { if (settingsTab === 'appearance') { settings.mode = 'system'; settings.preset = 'Rose'; } else if (settingsTab === 'syntax') { settings.syntaxLight = 'default'; settings.syntaxDark = 'default'; } else if (settingsTab === 'fonts') Object.keys(settings.fonts).forEach(key => { settings.fonts[key] = ''; }); else settings.locale = 'system'; saveSettings(); });
  $('#syntax-import').addEventListener('click', () => $('#syntax-resource-picker').click());
  $('#syntax-resource-picker').addEventListener('change', event => { const names = [...event.target.files].map(file => file.name); const feedback = $('#syntax-resource-feedback'); feedback.hidden = false; feedback.textContent = `已选择 ${names.join('、')}。仅演示选择，不安装原生资源。`; event.target.value = ''; });
  $('#syntax-reload').addEventListener('click', () => announce('本地示例资源已重新显示；未加载系统资源。'));
  systemDark.addEventListener('change',applySettings);
  document.addEventListener('keydown',event => { if ((event.metaKey || event.ctrlKey) && event.key === ',') { event.preventDefault(); if (!$('#settings-dialog').open) openSettings(); } else if (event.key === 'Escape' && !document.querySelector('dialog[open]') && !menu.matches(':popover-open')) closeDrawer(); });
  // Unrepresented management commands stay visibly local rather than pretending to mutate a project.
  $$('.navigator-body button').forEach(control => control.addEventListener('click', () => announce('项目与工作区为固定演示数据，不修改本机项目。')));
  window.addEventListener('pagehide', event => { if (event.persisted) return; objectUrls.forEach(url => URL.revokeObjectURL(url)); sessions.forEach(state => clearTimeout(state.timer)); });
  selectFile(); applySettings();
})();
