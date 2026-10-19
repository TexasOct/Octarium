/* Local fixtures for async-status-snapshot v1 and inspect-reply v1.
   Question: how do compact run summaries, nested trees and requested content
   fit the existing Stream? No Pi command or filesystem inspection is issued. */
(() => {
  'use strict';

  const STATES = {
    queued: ['排队中', 'clock'], running: ['运行中', null], complete: ['已完成', 'check'],
    failed: ['失败', 'error'], partial: ['部分完成', 'warning'], paused: ['已暂停', 'clock'],
    stopped: ['已停止', 'cancelled'], rejected: ['已拒绝', 'error'],
  };
  const KINDS = { subagent: ['子代理', 'bot'], workflow: ['工作流', 'branch'], step: ['执行步骤', 'tool'], 'host-step': ['宿主监控', 'info'] };
  const NOW = 1791737269399;
  const RUN_ID = 'demo-review-01';
  const TASK = '检查 Moss Notes 标签筛选的交互。\n\n确认左右键切换标签、Tab 进入结果列表，并验证空结果时的清除筛选入口。\n\t保留原有搜索内容。\n';
  const OUTPUT = '### 标签筛选检查\n\n搜索词与标签筛选可以组合使用，切换标签不会清空输入。\n\n- 左右键移动到相邻标签。\n- Tab 从筛选栏进入结果列表。\n- 空结果显示清除筛选入口。\n\n```ts\nfunction clearFilters() {\n  selectedTag = "全部";\n  searchInput.focus();\n}\n```\n\n这份结果来自虚构项目的演示样例。\n';
  const activity = (tool = 'bash', turns = 20, tools = 20) => ({ state: 'active_long_running', currentTool: tool, lastActivityAt: NOW - 5701, currentToolStartedAt: NOW - 5702, turnCount: turns, toolCount: tools });
  const node = (id, kind, label, state = 'running', extra = {}) => ({ id, kind, label, state, startedAt: NOW - 362472, updatedAt: NOW - 5701, ...(state !== 'running' && state !== 'queued' ? { endedAt: NOW - 5701 } : {}), ...extra });
  const snapshot = runs => ({ kind: 'pi-subagents.async-status-snapshot', version: 1, generatedAt: NOW, caps: { maxRuns: 20, maxChildrenPerNode: 8, maxDepth: 3, maxStringLength: 160, maxSerializedBytes: 32768 }, omitted: { runs: 0, children: 0, byteLimitExceeded: false }, runs });
  const params = new URLSearchParams(location.search);
  let currentCase = ['single', 'workflow', 'states', 'bounded'].includes(params.get('subagents')) ? params.get('subagents') : 'single';
  let showSteps = params.get('steps') === '1';
  let model;
  let helpers;
  let container;
  let selected;
  let selectedTab = 'task';
  let reply;
  let loading = false;
  let requestSequence = 0;
  let tick = 0;
  let snapshotOpen = false;
  const expanded = new Set();
  const picker = document.querySelector('#subagent-case');
  const stepToggle = document.querySelector('#subagent-show-steps');
  const layoutPicker = document.querySelector('#subagent-layout');
  const frame = document.querySelector('.window');
  const main = document.querySelector('.main');
  const panes = document.querySelector('.panes');
  const pane = document.querySelector('#sa-pane');
  const paneContent = document.querySelector('#sa-content');
  const paneViewport = document.querySelector('#sa-viewport');
  const launcher = document.querySelector('#sa-launcher');
  const divider = document.querySelector('#sa-resizer');
  let layout = ['dock', 'adaptive', 'inline'].includes(params.get('presentation')) ? params.get('presentation') : 'dock';
  let entry;
  let active = false;
  let panelOpen = true;
  let maximized = false;
  let mode = 'dock';
  let dockSize = 420;
  let dockHeight = 280;
  let retainedPanelScroll = 0;

  function scrollViewport() {
    return container?.closest('.sa-viewport') || document.querySelector('#stream-viewport');
  }

  function updatePanelStatus() {
    if (!model) return;
    const running = model.runs.filter(value => value.state === 'running').length;
    document.querySelector('#sa-launcher-count').textContent = String(running || model.runs.length);
    launcher.dataset.running = String(running > 0);
    const dot = document.querySelector('#sa-panel-dot');
    dot.hidden = running === 0;
    dot.setAttribute('aria-label', `${running} 项运行中`);
    const summary = entry?.querySelector('.sa-stream-summary');
    if (summary) summary.textContent = running ? `${running} 项后台运行中` : `${model.runs.length} 项运行`;
  }

  function applyLayout() {
    if (!active || !container || !entry?.isConnected) return;
    if (window.WorkspaceLayout.active) {
      const host = document.querySelector('#drawer-agent-host');
      if (pane.parentElement !== host) host.append(pane);
      if (container.parentElement !== paneContent) paneContent.append(container);
      pane.hidden = false; divider.hidden = true; launcher.hidden = false;
      frame.dataset.agentMode = 'drawer';
      updatePanelStatus();
      return;
    }
    const previousViewport = scrollViewport();
    const scrollTop = previousViewport === paneViewport && pane.hidden ? retainedPanelScroll : previousViewport.scrollTop;
    if (previousViewport === paneViewport && !pane.hidden) retainedPanelScroll = scrollTop;
    const focused = document.activeElement;
    const restoreFocus = pane.contains(focused) || container.contains(focused);
    const available = main.getBoundingClientRect().width;
    const compactDock = layout === 'dock' && available < 860;
    mode = layout;
    if (layout === 'adaptive') mode = 'sidebar';
    frame.classList.toggle('sa-dock-open', layout === 'dock' && panelOpen);
    frame.classList.toggle('sa-compact-dock', compactDock && panelOpen && !maximized);
    frame.classList.toggle('sa-sidebar-open', mode === 'sidebar' && panelOpen);
    frame.classList.toggle('sa-maximized', layout === 'dock' && maximized && panelOpen);
    frame.dataset.agentMode = mode;
    document.documentElement.dataset.agentPresentation = layout;
    layoutPicker.value = layout;
    launcher.hidden = layout === 'inline';
    launcher.setAttribute('aria-expanded', String(panelOpen && layout !== 'inline'));
    launcher.setAttribute('aria-label', panelOpen && layout !== 'inline' ? '收起子代理面板' : '打开子代理面板');
    pane.hidden = !panelOpen || layout === 'inline';
    entry.classList.toggle('sa-inline-host', layout === 'inline');
    divider.hidden = !panelOpen || maximized || mode === 'inline';
    divider.setAttribute('aria-orientation', compactDock ? 'horizontal' : 'vertical');
    document.querySelector('#sa-maximize').hidden = layout !== 'dock';
    document.querySelector('#sa-maximize').setAttribute('aria-pressed', String(maximized));
    document.querySelector('#sa-maximize').setAttribute('aria-label', maximized ? '还原子代理面板' : '最大化子代理面板');
    document.querySelector('#sa-maximize').title = maximized ? '还原子代理面板' : '最大化子代理面板';
    let layoutNote = '原位对照 · 代理内容位于会话内';
    if (layout === 'dock') layoutNote = compactDock ? '独立 Dock · 紧凑窗口上下排列' : '独立 Dock · 拖拽分隔线调整宽度';
    if (layout === 'adaptive') layoutNote = '右侧栏 · 关闭后从右上角重新打开';
    document.querySelector('#sa-layout-note').textContent = layoutNote;
    if (pane.parentElement !== panes) panes.append(pane);
    const host = layout === 'inline' ? entry.querySelector('.sa-inline-content') : paneContent;
    if (container.parentElement !== host) host.append(container);
    requestAnimationFrame(() => {
      if (!active) return;
      const currentViewport = scrollViewport();
      if (currentViewport !== paneViewport || !pane.hidden) currentViewport.scrollTop = scrollTop;
      if (restoreFocus && focused?.isConnected && !pane.hidden) focused.focus({ preventScroll: true });
      helpers.updateJump();
    });
    updateDivider();
    updatePanelStatus();
  }

  function changeLayout(value) {
    layout = value;
    maximized = false;
    panelOpen = true;
    updateLayoutUrl();
    applyLayout();
  }

  function updateLayoutUrl() {
    const url = new URL(location.href);
    url.searchParams.set('presentation', layout);
    history.replaceState(null, '', url);
  }

  function closePanel() {
    if (window.WorkspaceLayout.active) { window.WorkspaceLayout.closeDrawer(); return; }
    panelOpen = false;
    applyLayout();
    launcher.focus({ preventScroll: true });
  }

  function openPanel() {
    if (window.WorkspaceLayout.active) { window.WorkspaceLayout.openDrawer('agents'); return; }
    panelOpen = true;
    if (layout === 'inline') {
      container.scrollIntoView({ block: 'nearest' });
    } else {
      applyLayout();
      paneViewport.focus({ preventScroll: true });
    }
  }

  function updateDivider() {
    const horizontal = frame.classList.contains('sa-compact-dock');
    const limit = horizontal ? Math.max(200, Math.min(480, panes.clientHeight - 280)) : Math.max(300, Math.min(680, panes.clientWidth - 320));
    if (horizontal) dockHeight = Math.max(200, Math.min(dockHeight, limit));
    else dockSize = Math.max(300, Math.min(dockSize, limit));
    frame.style.setProperty('--sa-size', `${dockSize}px`);
    frame.style.setProperty('--sa-height', `${dockHeight}px`);
    divider.setAttribute('aria-valuemin', horizontal ? '200' : '300');
    divider.setAttribute('aria-valuemax', String(limit));
    divider.setAttribute('aria-valuenow', String(horizontal ? dockHeight : dockSize));
  }

  function fixture(name) {
    const single = node(RUN_ID, 'subagent', '交互评审', 'running', { activity: activity(), children: [node('step:0', 'step', '交互评审', 'running', { startedAt: NOW - 362469, activity: activity() })] });
    switch (name) {
      case 'workflow': return snapshot([
        node('workflow-preview', 'workflow', '标签筛选检查', 'running', { children: [
          node('research', 'step', '索引检查', 'complete', { activity: { turnCount: 3, toolCount: 5 }, children: undefined }),
          node('implement', 'step', '交互评审', 'running', { activity: activity('read', 4, 6), children: [
            node('nested-copy', 'subagent', '键盘导航', 'running', { activity: activity('bash', 2, 3), children: [node('step:0', 'step', '焦点顺序检查', 'running', { activity: activity('bash', 2, 3) })] }),
            node('nested-width', 'subagent', '空结果提示', 'complete', { activity: { turnCount: 2, toolCount: 4 } }),
          ] }),
          node('check', 'step', '测试验证', 'queued', { startedAt: undefined, updatedAt: undefined }),
          node('host-review', 'host-step', '结果汇总', 'partial', { startedAt: undefined, hostStep: { kind: 'gate', state: 'done', provider: 'demo', role: 'reviewer', verdict: 'inconclusive', detail: '等待键盘导航检查结束。这是虚构的演示任务。', stale: false, report: 'demo-review.md' } }),
        ] }),
        node('independent', 'subagent', '检查标签的辅助功能名称', 'running', { activity: { state: 'needs_attention', lastActivityAt: NOW - 78000, turnCount: 3, toolCount: 5 } }),
      ]);
      case 'states': return snapshot(Object.keys(STATES).map((state, index) => node(`state-${state}`, 'subagent', ['等待依赖检查', '交互评审', '搜索结果检查', '构建入口检查', '部分文件检查', '等待继续的评审', '已停止的布局探索', '未获准启动的任务'][index], state, {
        ...(state === 'running' ? { activity: activity() } : { activity: { turnCount: index + 2, toolCount: index + 4 } }),
        ...(state === 'queued' || state === 'rejected' ? { startedAt: undefined, endedAt: undefined } : {}),
      })));
      case 'bounded': {
        const value = snapshot([
          node('bounded-workflow', 'workflow', '大型工作流 · 部分节点可见', 'running', { children: [node('bounded-step', 'step', '长输出检查', 'complete'), node('forked', 'step', '延续父会话的检查', 'running', { activity: activity('read', 31, 46) })] }),
          node('stale-run', 'subagent', '已清理详情的运行', 'complete'),
        ]);
        value.omitted = { runs: 2, children: 5, byteLimitExceeded: true };
        return value;
      }
      default: return snapshot([single]);
    }
  }

  function setUrl() {
    const url = new URL(location.href);
    url.searchParams.set('subagents', currentCase);
    if (showSteps) url.searchParams.set('steps', '1'); else url.searchParams.delete('steps');
    history.replaceState(null, '', url);
  }

  function reset() {
    requestSequence++;
    model = fixture(currentCase);
    selected = undefined;
    reply = undefined;
    loading = false;
    selectedTab = 'task';
    tick = 0;
    snapshotOpen = false;
    retainedPanelScroll = 0;
    expanded.clear();
    if (currentCase === 'workflow' || currentCase === 'bounded') expanded.add(JSON.stringify([model.runs[0].id]));
    document.querySelector('#subagent-demo-note').textContent = '点击代理名称查看内容';
    if (container) { scrollViewport().scrollTop = 0; paint(); }
  }

  function duration(value) {
    const seconds = Math.max(0, Math.floor(value / 1000));
    return seconds >= 60 ? `${Math.floor(seconds / 60)}分${String(seconds % 60).padStart(2, '0')}秒` : `${seconds}秒`;
  }

  function effectiveChildren(value) {
    const children = value.children || [];
    if (!showSteps && children.length === 1 && children[0].kind === 'step' && children[0].label === value.label && children[0].state === value.state) return children[0].children || [];
    return children;
  }

  function branchKeys() {
    const keys = [];
    const walk = (value, path) => {
      const children = effectiveChildren(value);
      if (children.length) keys.push(JSON.stringify(path));
      children.forEach(child => walk(child, [...path, child.id]));
    };
    model?.runs.forEach(value => walk(value, [value.id]));
    return keys;
  }

  function notice(text, severity = false) {
    const item = helpers.el('div', 'sa-notice');
    item.append(helpers.icon(severity ? 'warning' : 'info'), helpers.el('span', '', text));
    return item;
  }

  function nodeRow(value, path, asyncId) {
    const { el, icon } = helpers;
    const key = JSON.stringify(path);
    const item = el('li', path.length === 1 ? 'sa-root' : 'sa-child');
    const row = el('div', 'sa-row');
    row.dataset.state = value.state;
    row.dataset.key = key;
    row.setAttribute('aria-current', String(selected?.key === key));
    const children = effectiveChildren(value);
    if (children.length) {
      const toggle = el('button', 'sa-disclosure');
      toggle.type = 'button';
      toggle.append(icon('chevron'));
      toggle.setAttribute('aria-expanded', String(expanded.has(key)));
      toggle.setAttribute('aria-label', `${expanded.has(key) ? '收起' : '展开'} ${value.label} 的子节点`);
      toggle.setAttribute('aria-controls', `sa-children-${encodeURIComponent(key)}`);
      toggle.addEventListener('click', () => {
        if (expanded.has(key)) expanded.delete(key); else expanded.add(key);
        paint(key, 'disclosure');
      });
      row.append(toggle);
    } else row.append(el('span'));
    const select = el('button', 'sa-select');
    select.type = 'button';
    const kind = KINDS[value.kind] || ['未知节点', 'raw'];
    select.append(icon(kind[1], 'sa-kind-icon'));
    const text = el('span', 'sa-node-text');
    const label = el('span', 'sa-node-label', value.label);
    label.title = value.label;
    text.append(label);
    const meta = el('span', 'sa-node-meta');
    meta.append(el('span', '', kind[0]));
    const a = value.activity;
    if (a?.currentTool) meta.append(el('span', 'sa-tool', a.currentTool));
    if (a?.turnCount !== undefined) meta.append(el('span', '', `${a.turnCount} 轮`));
    if (a?.toolCount !== undefined) meta.append(el('span', '', `${a.toolCount} 次工具调用`));
    if (a?.state === 'needs_attention') meta.append(el('span', 'sa-attention', '需要关注'));
    else if (a?.state === 'active_long_running') {
      const hint = el('span', 'sa-long-running', '长时运行');
      hint.title = '活动提示；当前工具耗时请查看执行记录。';
      meta.append(hint);
    }
    if (value.hostStep?.verdict) meta.append(el('span', '', value.hostStep.verdict === 'inconclusive' ? '结论待定' : value.hostStep.verdict));
    text.append(meta);
    select.append(text);
    select.setAttribute('aria-label', `查看 ${value.label} 的详情，${kind[0]}，${STATES[value.state]?.[0] || value.state}`);
    select.setAttribute('aria-expanded', String(selected?.key === key));
    select.setAttribute('aria-controls', 'sa-inspector');
    select.addEventListener('click', () => inspect({ key, path, asyncId, node: value }));
    row.append(select);
    const state = el('span', 'sa-state');
    const stateLabel = el('span', 'sa-state-label');
    const descriptor = STATES[value.state] || [value.state, 'info'];
    stateLabel.append(descriptor[1] ? icon(descriptor[1]) : el('span', 'progress-indicator'), el('span', '', descriptor[0]));
    state.append(stateLabel);
    if (value.startedAt !== undefined) state.append(el('span', 'sa-time', duration((value.endedAt ?? model.generatedAt) - value.startedAt)));
    row.append(state);
    item.append(row);
    if (children.length) {
      const list = el('ul', 'sa-children');
      list.id = `sa-children-${encodeURIComponent(key)}`;
      list.hidden = !expanded.has(key);
      list.append(...children.map(child => nodeRow(child, [...path, child.id], asyncId)));
      item.append(list);
    }
    return item;
  }

  function simulatedReply(target) {
    const common = { kind: 'pi-subagents.inspect-reply', version: 1, requestId: `preview-${requestSequence}`, asyncId: target.asyncId, ...(target.path.length > 1 ? { childId: target.node.id } : {}) };
    if (target.node.id === 'stale-run') return { ...common, error: { code: 'stale', message: '这次运行的详情已被清理。状态摘要仍可查看。' } };
    const result = { ...common, status: target.node.state, label: target.node.label, task: TASK, messages: [
      { role: 'user', kind: 'text', text: TASK },
      { role: 'assistant', kind: 'thinking', text: '先检查信息层级，再核对状态与内容来源。\n\t保留原始空行与缩进。\n' },
      { role: 'assistant', kind: 'toolCall', name: 'read', text: '{\n  "path": "src/tags.ts"\n}' },
      { role: 'toolResult', kind: 'text', name: 'read', text: 'export const tags = ["全部", "灵感", "工作", "阅读"];\n\nexport function matchesTag(note, tag) {\n  return tag === "全部" || note.tags.includes(tag);\n}\n' },
      { role: 'assistant', kind: 'toolCall', name: 'bash', text: '检查示例输出\n' },
      { role: 'toolResult', kind: 'text', name: 'bash', text: '键盘操作检查完成\n\n\t搜索词保持不变。\n' },
    ] };
    if (!['queued', 'rejected'].includes(target.node.state)) result.finalOutput = OUTPUT;
    if (target.node.state === 'failed') {
      result.finalOutput = '检查未完成。示例命令返回非零退出码，请查看执行记录。\n';
      result.messages.push({ role: 'toolResult', kind: 'text', name: 'bash', text: 'error: sample command exited with code 1\n', isError: true });
    }
    if (target.node.id === 'forked') delete result.task;
    if (target.node.id === 'bounded-step') {
      result.truncated = { task: false, messages: 18, finalOutput: true };
      result.finalOutput = '### 长输出预览\n\n已完成首批文件检查。其余内容超过本次详情读取上限。\n';
    }
    if (['queued', 'rejected'].includes(target.node.state)) result.messages = [];
    return result;
  }

  function inspect(target, force = false) {
    if (!force && selected?.key === target.key) {
      requestSequence++;
      selected = undefined;
      reply = undefined;
      loading = false;
      paint(target.key, 'select');
      return;
    }
    const same = selected?.key === target.key;
    selected = target;
    if (!same) selectedTab = target.node.kind === 'host-step' ? 'monitor' : 'task';
    reply = undefined;
    loading = target.node.kind !== 'host-step';
    const sequence = ++requestSequence;
    paint(target.key, 'select');
    let loadingScroll;
    requestAnimationFrame(() => {
      if (sequence !== requestSequence) return;
      container?.querySelector('.sa-inspector')?.scrollIntoView({ block: 'nearest' });
      loadingScroll = scrollViewport().scrollTop;
    });
    if (!loading) return;
    setTimeout(() => {
      if (sequence !== requestSequence || !container?.isConnected) return;
      const stillAtDetails = scrollViewport() === paneViewport && panelOpen && Math.abs(paneViewport.scrollTop - loadingScroll) < 1;
      reply = simulatedReply(target);
      loading = false;
      paint();
      if (stillAtDetails) container.querySelector('.sa-inspector')?.scrollIntoView({ block: 'nearest' });
      helpers.announce(`已载入 ${target.node.label} 的详情预览。`);
    }, 350);
  }

  function markdown(source) {
    // Fixture Markdown is rendered through the existing prose/payload helpers.
    const blocks = [];
    for (const block of source.trim().split(/\n\n+/)) {
      if (block.startsWith('```')) {
        const lines = block.split('\n');
        blocks.push({ type: 'payload', label: '代码', format: 'code', source: lines.slice(1, lines.at(-1) === '```' ? -1 : undefined).join('\n') });
      } else if (block.startsWith('### ')) blocks.push({ type: 'h3', text: block.slice(4) });
      else if (block.startsWith('- ')) blocks.push({ type: 'list', items: block.split('\n').map(line => line.replace(/^- /, '')) });
      else blocks.push({ type: 'p', text: block });
    }
    return helpers.prose({ source, blocks, copyLabel: '复制代理输出' });
  }

  function messages(target) {
    const { el, icon, copyButton } = helpers;
    if (!reply.messages?.length) return target.append(el('p', 'sa-detail-empty', '尚无执行记录。'));
    if (reply.truncated?.messages) target.append(notice(`当前仅显示最近的记录，另有 ${reply.truncated.messages} 条被省略。`, true));
    const roles = { user: '任务', assistant: '代理', toolResult: '工具结果' };
    reply.messages.forEach(message => {
      const item = el('section', 'sa-message');
      item.dataset.kind = message.kind;
      item.dataset.error = String(Boolean(message.isError));
      const heading = el('div', 'sa-message-heading');
      heading.append(icon(message.kind === 'thinking' ? 'thinking' : message.name ? 'terminal' : 'bot'), el('span', '', message.kind === 'thinking' ? '思考' : [roles[message.role] || message.role, message.name].filter(Boolean).join(' · ')), copyButton(message.text, '复制这条执行记录'));
      const body = el(message.name ? 'pre' : 'p', message.name ? 'payload-panel' : 'sa-message-text', message.text);
      item.append(heading, body);
      target.append(item);
    });
  }

  function monitor(target) {
    const { el } = helpers;
    const value = selected.node.hostStep || {};
    const meta = el('dl', 'sa-meta-grid');
    for (const [label, field] of [['类型', 'kind'], ['提供方', 'provider'], ['角色', 'role'], ['状态', 'state'], ['结论', 'verdict'], ['报告', 'report']]) {
      if (value[field] !== undefined) meta.append(el('dt', '', label), el('dd', '', value[field]));
    }
    target.append(meta);
    if (value.detail) target.append(helpers.payload({ label: '说明', format: 'text', source: value.detail }));
    if (value.stale) target.append(notice('这份监控结果已过期。', true));
  }

  function detailBody() {
    const { el } = helpers;
    const body = el('div', 'sa-detail');
    body.id = 'sa-detail-panel';
    body.setAttribute('role', 'tabpanel');
    body.setAttribute('aria-labelledby', `sa-tab-${selectedTab}`);
    if (selectedTab === 'raw') {
      body.append(helpers.payload({ label: '节点数据', format: 'json', source: JSON.stringify(selected.node, null, 2) }));
      if (reply) body.append(helpers.payload({ label: '详情回复', format: 'json', source: JSON.stringify(reply, null, 2) }));
    } else if (selectedTab === 'monitor') monitor(body);
    else if (loading) {
      const line = el('div', 'sa-inspection-loading');
      line.append(el('span', 'progress-indicator'), el('span', '', '正在读取详情…'));
      body.append(line);
    } else if (reply?.error) body.append(notice(reply.error.message, true));
    else if (selectedTab === 'task') {
      if (reply?.task !== undefined) {
        if (reply.truncated?.task) body.append(notice('任务正文超过读取上限，以下为部分内容。', true));
        body.append(helpers.payload({ label: '委派任务', format: 'text', source: reply.task }));
      } else body.append(el('p', 'sa-detail-empty', '任务信息不可用。这次运行延续了父会话，无法单独归属任务正文。'));
    } else if (selectedTab === 'messages') messages(body);
    else if (selectedTab === 'output') {
      if (reply?.finalOutput !== undefined) {
        if (selected.node.state === 'running') body.append(notice('运行尚未结束，以下为当前可读取的输出。'));
        if (reply.truncated?.finalOutput) body.append(notice('输出超过读取上限，以下内容已截断；复制也仅包含当前可读取的部分。', true));
        body.append(markdown(reply.finalOutput));
      } else body.append(el('p', 'sa-detail-empty', '尚无输出，运行开始并生成内容后可再次读取。'));
    }
    return body;
  }

  function inspector() {
    const { el, icon, announce } = helpers;
    const panel = el('section', 'sa-inspector');
    panel.id = 'sa-inspector';
    panel.setAttribute('aria-label', `${selected.node.label} 的详情`);
    const heading = el('div', 'sa-inspector-heading');
    heading.append(icon(KINDS[selected.node.kind]?.[1] || 'raw'), el('span', 'sa-inspector-title', selected.node.label));
    if (selected.node.kind !== 'host-step') {
      const refresh = el('button', 'icon');
      refresh.type = 'button';
      refresh.append(icon('refresh'));
      refresh.setAttribute('aria-label', '重新读取代理详情');
      refresh.disabled = loading;
      refresh.addEventListener('click', () => inspect(selected, true));
      heading.append(refresh);
    }
    const close = el('button', 'icon');
    close.type = 'button';
    close.append(icon('close'));
    close.setAttribute('aria-label', '关闭代理详情');
    close.addEventListener('click', () => {
      const key = selected.key;
      selected = undefined;
      requestSequence++;
      paint(key, 'select');
      announce('已关闭代理详情。');
    });
    heading.append(close);
    const tabs = el('div', 'sa-tabs');
    tabs.setAttribute('role', 'tablist');
    tabs.setAttribute('aria-label', '代理详情内容');
    const choices = selected.node.kind === 'host-step' ? [['monitor', '监控详情'], ['raw', '原始数据']] : [['task', '任务'], ['messages', '执行记录'], ['output', '输出'], ['raw', '原始数据']];
    for (const [key, label] of choices) {
      const tab = el('button', 'sa-tab', label);
      tab.type = 'button';
      tab.id = `sa-tab-${key}`;
      tab.setAttribute('role', 'tab');
      tab.setAttribute('aria-selected', String(selectedTab === key));
      tab.setAttribute('aria-controls', 'sa-detail-panel');
      tab.tabIndex = selectedTab === key ? 0 : -1;
      tab.addEventListener('click', () => { selectedTab = key; paint(undefined, undefined, key); });
      tab.addEventListener('keydown', event => {
        if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
        event.preventDefault();
        const index = choices.findIndex(([name]) => name === key);
        selectedTab = choices[event.key === 'Home' ? 0 : event.key === 'End' ? choices.length - 1 : (index + (event.key === 'ArrowRight' ? 1 : -1) + choices.length) % choices.length][0];
        paint(undefined, undefined, selectedTab);
      });
      tabs.append(tab);
    }
    panel.append(heading, tabs, detailBody());
    return panel;
  }

  function paint(focusKey, control, focusTab) {
    if (!container || !helpers) return;
    const viewport = scrollViewport();
    const scrollTop = viewport === paneViewport && pane.hidden ? retainedPanelScroll : viewport.scrollTop;
    const active = container.contains(document.activeElement) ? document.activeElement : null;
    const rememberedKey = active?.closest('.sa-row')?.dataset.key;
    const rememberedControl = active?.classList.contains('sa-disclosure') ? 'disclosure' : 'select';
    const rememberedTab = active?.getAttribute('role') === 'tab' ? active.id.slice('sa-tab-'.length) : undefined;
    const { el, icon } = helpers;
    const heading = el('div', 'subagents-heading');
    heading.append(icon('agents'), el('span', 'sa-heading-label', '子代理'));
    const counts = new Map();
    model.runs.forEach(value => counts.set(value.state, (counts.get(value.state) || 0) + 1));
    heading.append(el('span', 'sa-fleet-count', [...counts].map(([state, count]) => `${count} 项${STATES[state]?.[0] || state}`).join(' · ')), el('span', 'sa-snapshot-time', `状态快照 ${tick + 1}`));
    const tree = el('ul', 'sa-roots');
    tree.setAttribute('aria-label', '代理运行列表');
    tree.append(...model.runs.map(value => nodeRow(value, [value.id], value.id)));
    container.replaceChildren(heading, tree);
    const omitted = model.omitted;
    if (omitted.runs || omitted.children || omitted.byteLimitExceeded) container.append(notice(`当前快照省略了 ${omitted.runs} 项运行、${omitted.children} 个子节点${omitted.byteLimitExceeded ? '，已达到数据大小上限' : ''}。`, true));
    if (selected) container.append(inspector());
    const raw = el('details', 'sa-raw');
    raw.open = snapshotOpen;
    raw.append(el('summary', '', '查看完整状态快照'), helpers.payload({ label: '状态快照', format: 'json', source: JSON.stringify(model, null, 2) }));
    raw.addEventListener('toggle', () => { snapshotOpen = raw.open; requestAnimationFrame(helpers.updateJump); });
    container.append(raw);
    const key = focusKey || rememberedKey;
    if (key) [...container.querySelectorAll('.sa-row')].find(row => row.dataset.key === key)?.querySelector(`.sa-${control || rememberedControl}`)?.focus({ preventScroll: true });
    const tab = focusTab || rememberedTab;
    if (tab) container.querySelector(`#sa-tab-${tab}`)?.focus({ preventScroll: true });
    if (viewport !== paneViewport || !pane.hidden) viewport.scrollTop = scrollTop;
    if (focusKey && !selected) [...container.querySelectorAll('.sa-row')].find(row => row.dataset.key === focusKey)?.scrollIntoView({ block: 'nearest' });
    updatePanelStatus();
    helpers.syncDisclosure();
    requestAnimationFrame(helpers.updateJump);
  }

  function advance() {
    if (!container?.isConnected) return;
    tick++;
    model.generatedAt += 15000;
    const walk = value => {
      if (value.state === 'running') {
        if (tick >= 3) {
          value.state = 'complete';
          value.endedAt = model.generatedAt;
          delete value.activity?.currentTool;
          delete value.activity?.currentToolStartedAt;
          delete value.activity?.state;
        } else if (value.activity) {
          value.activity.currentTool = tick === 1 ? 'read' : 'bash';
          value.activity.currentToolStartedAt = model.generatedAt - 1200;
          value.activity.lastActivityAt = model.generatedAt;
          value.activity.turnCount = (value.activity.turnCount || 0) + 1;
          value.activity.toolCount = (value.activity.toolCount || 0) + 2;
          delete value.activity.state;
        }
        value.updatedAt = model.generatedAt;
      } else if (value.state === 'queued' && currentCase === 'workflow' && tick >= 2) {
        value.state = tick >= 3 ? 'complete' : 'running';
        value.startedAt = model.generatedAt;
        value.updatedAt = model.generatedAt;
        value.activity = activity('bash', 1, 1);
        if (tick >= 3) { value.endedAt = model.generatedAt; delete value.activity.currentTool; delete value.activity.currentToolStartedAt; delete value.activity.state; }
      }
      value.children?.forEach(child => walk(child));
    };
    model.runs.forEach(value => walk(value));
    document.querySelector('#subagent-demo-note').textContent = tick >= 3 ? '模拟运行已结束，详情仍保留' : `第 ${tick + 1} 份快照 · 展开与选中状态保留`;
    paint();
    helpers.announce(tick >= 3 ? '模拟运行已完成。' : '已更新代理状态快照。');
  }

  picker.value = currentCase;
  stepToggle.checked = showSteps;
  picker.addEventListener('change', () => { currentCase = picker.value; setUrl(); reset(); });
  stepToggle.addEventListener('change', () => { showSteps = stepToggle.checked; setUrl(); paint(); });
  document.querySelector('#subagent-advance').addEventListener('click', advance);
  document.querySelector('#subagent-reset').addEventListener('click', reset);
  layoutPicker.value = layout;
  layoutPicker.addEventListener('change', () => changeLayout(layoutPicker.value));
  launcher.addEventListener('click', () => {
    if (window.WorkspaceLayout.active) { window.WorkspaceLayout.toggleDrawer('agents'); return; }
    if (panelOpen) closePanel(); else openPanel();
  });
  document.querySelector('#sa-panel-close').addEventListener('click', closePanel);
  document.querySelector('#sa-pane-tab').addEventListener('click', () => paneViewport.focus());
  document.querySelector('#sa-maximize').addEventListener('click', () => { maximized = !maximized; applyLayout(); });
  divider.addEventListener('pointerdown', event => {
    if (event.button !== 0) return;
    event.preventDefault();
    divider.setPointerCapture(event.pointerId);
    divider.classList.add('is-dragging');
    const horizontal = frame.classList.contains('sa-compact-dock');
    const start = horizontal ? event.clientY : event.clientX;
    const size = horizontal ? dockHeight : dockSize;
    const move = next => {
      const value = size + start - (horizontal ? next.clientY : next.clientX);
      if (horizontal) dockHeight = value; else dockSize = value;
      updateDivider();
    };
    const stop = () => {
      divider.classList.remove('is-dragging');
      divider.removeEventListener('pointermove', move);
      divider.removeEventListener('pointerup', stop);
      divider.removeEventListener('pointercancel', stop);
      divider.removeEventListener('lostpointercapture', stop);
    };
    divider.addEventListener('pointermove', move);
    divider.addEventListener('pointerup', stop);
    divider.addEventListener('pointercancel', stop);
    divider.addEventListener('lostpointercapture', stop);
  });
  divider.addEventListener('keydown', event => {
    const horizontal = frame.classList.contains('sa-compact-dock');
    const increase = horizontal ? 'ArrowUp' : 'ArrowLeft';
    const decrease = horizontal ? 'ArrowDown' : 'ArrowRight';
    if (![increase, decrease, 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const current = horizontal ? dockHeight : dockSize;
    let value = current + (event.key === increase ? 16 : -16);
    if (event.key === 'Home') value = Number(divider.getAttribute('aria-valuemin'));
    if (event.key === 'End') value = Number(divider.getAttribute('aria-valuemax'));
    if (horizontal) dockHeight = value; else dockSize = value;
    updateDivider();
  });
  new ResizeObserver(() => applyLayout()).observe(main);
  window.SubagentsPreview = {
    showOutput() {
      if (!active || !model?.runs.length) return;
      const value = model.runs[0];
      selected = { key: JSON.stringify([value.id]), path: [value.id], asyncId: value.id, node: value };
      requestSequence++;
      selectedTab = 'output';
      loading = false;
      reply = simulatedReply(selected);
      paint();
    },
    disclosureState() {
      const keys = branchKeys();
      return { available: keys.length > 0, expanded: keys.length > 0 && keys.every(key => expanded.has(key)) };
    },
    setExpanded(open) {
      branchKeys().forEach(key => { if (open) expanded.add(key); else expanded.delete(key); });
      paint();
    },
    mount(shared) {
      helpers = shared;
      if (window.WorkspaceLayout.active && !params.has('subagents')) { currentCase = 'workflow'; picker.value = currentCase; }
      container = shared.el('section', 'stream-item subagents');
      container.setAttribute('aria-label', '子代理运行与详情');
      entry = shared.el('div', 'stream-item sa-stream-entry');
      const status = shared.el('button', 'sa-stream-status');
      status.type = 'button';
      status.setAttribute('aria-label', '查看子代理执行');
      status.append(shared.icon('agents'), shared.el('span', 'sa-stream-summary'), shared.el('span', 'sa-stream-link', '查看子代理'));
      status.addEventListener('click', openPanel);
      const inline = shared.el('div', 'sa-inline-content');
      inline.append(container);
      entry.append(status, inline);
      active = true;
      panelOpen = layout !== 'adaptive' || main.getBoundingClientRect().width >= 960 || params.get('agents-open') === '1';
      maximized = false;
      reset();
      return entry;
    },
    attach() {
      if (!active) return;
      document.querySelector('#sa-panel-session').textContent = document.querySelector('#session-tab-title').textContent;
      applyLayout();
    },
    deactivate() {
      active = false;
      requestSequence++;
      panes.append(pane);
      pane.hidden = true;
      divider.hidden = true;
      launcher.hidden = true;
      frame.classList.remove('sa-dock-open', 'sa-compact-dock', 'sa-sidebar-open', 'sa-maximized');
      paneContent.replaceChildren();
      container = undefined;
      selected = undefined;
      entry = undefined;
    },
  };
})();
