/* Pi entry design fixtures. No Pi connection or runtime commands.
   All cases are fictional design samples, shared by HTTP and file:// previews.
   Presentation decisions are local to this prototype and exportable as JSON. */
(() => {
  'use strict';
  const controls = document.querySelector('#entry-controls');
  const view = document.querySelector('#entry-view');
  const filter = document.querySelector('#entry-filter');
  const rawToggle = document.querySelector('#entry-raw');
  const counter = document.querySelector('#entry-count');
  const STORAGE_KEY = 'minipi-entry-design-v1';
  const MODES = { hidden: '隐藏', marker: '紧凑标记', content: '展开内容' };
  const PHASES = {
    running: { label: '进行中', glyph: null, tone: 'active', text: '正在处理，尚未生成结果。' },
    waiting: { label: '等待重试', glyph: 'clock', tone: 'warning', text: '本次尝试未完成，等待下一次重试。' },
    retrying: { label: '重试中', glyph: null, tone: 'warning', text: '正在重新尝试，尚未生成结果。' },
    paused: { label: '已暂停', glyph: 'clock', tone: 'warning', text: '处理已暂停，等待继续。' },
    completed: { label: '已完成', glyph: 'check', tone: 'success', text: '' },
    failed: { label: '失败', glyph: 'error', tone: 'error', text: '本次处理失败，原始会话内容仍保留。' },
    cancelled: { label: '已取消', glyph: 'cancelled', tone: 'neutral', text: '处理已取消，没有生成新结果。' },
  };
  const lifecycleStates = new Map();
  const params = new URLSearchParams(location.search);
  let helpers, container, inventory, active = false;
  let policies = {};
  try { policies = JSON.parse(localStorage.getItem(STORAGE_KEY) || '{}') || {}; } catch { /* file previews may restrict storage. */ }
  if (typeof policies !== 'object' || Array.isArray(policies)) policies = {};
  const base = (type, fields) => ({ type, id: `sample-${type}`, parentId: 'sample-previous', timestamp: '2026-10-09T00:00:00.000Z', ...fields });
  const fixture = (type, title, glyph, mode, note, fields) => ({
    key: type, type, title, glyph, mode, note,
    origin: '设计样例', entry: base(type, fields),
  });
  const ENTRIES = [
    fixture('message', '对话消息', 'info', 'content', '用户消息与助手正文使用不同的视觉层级。', {
      message: { role: 'user', content: [{ type: 'text', text: '为 Moss Notes 添加标签筛选，保留搜索内容与键盘操作。' }], timestamp: 1791504000000 },
    }),
    fixture('model_change', '模型已切换', 'bot', 'marker', '完整模型值直接可读；可比较隐藏与紧凑标记。', { provider: 'demo', modelId: 'example-model' }),
    fixture('thinking_level_change', '思考等级已调整', 'thinking', 'marker', '只改变设置时可隐藏；需要回顾变更时使用紧凑标记。', { thinkingLevel: 'off' }),
    fixture('custom_message', '扩展消息', 'info', 'content', '比较显示与隐藏变体；实际可见性由扩展协议决定。', {
      customType: 'demo-message', content: '标签筛选检查已完成，可以继续查看交互结果。', display: true,
    }),
    fixture('context_edit', '上下文已调整', 'edit-entry', 'marker', '比较省略与替换两种操作，说明原始历史仍保留。', {
      targetId: 'sample-message', replacement: null,
    }),
    fixture('compaction', '上下文已压缩', 'archive', 'marker', '建议显示紧凑标记，按需展开摘要。', {
      summary: '## 已确认\n\nMoss Notes 的搜索与标签模块已经找到。\n\n## 下一步\n\n- 检查键盘导航\n- 补充空结果提示\n',
      firstKeptEntryId: 'sample-kept', tokensBefore: 24000, fromHook: false,
    }),
    fixture('branch_summary', '分支摘要', 'branch', 'marker', '与压缩摘要共享折叠阅读方式；保留来源分支的语义。', {
      fromId: 'sample-old-branch', summary: '前一分支完成了标签筛选逻辑，下一步检查键盘操作与空结果提示。', fromHook: false,
    }),
    fixture('usage', '缓存预热', 'usage-entry', 'hidden', '放入用量统计或状态层；不占普通聊天空间。', {
      kind: 'cache_warm', provider: 'demo', model: 'example-model',
      usage: { input: 100, output: 1, cacheRead: 900, cacheWrite: 0, totalTokens: 1001, cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 } },
    }),
    fixture('custom', '目标状态', 'goal-entry', 'hidden', '持久状态优先进入状态层；扩展状态场景用于比较具体样式。', { customType: 'goal-state', data: { goal: null } }),
    fixture('session_info', '会话名称已更新', 'file', 'hidden', '通常只更新 Dock 标题，不增加信息流行。', { name: '为笔记添加标签筛选' }),
    fixture('label', '已添加书签', 'bookmark-entry', 'hidden', '书签附着目标消息或进入书签列表。', { targetId: 'sample-message', label: '筛选交互检查' }),
  ];
  const custom = (key, title, glyph, mode, family, note, data) => ({
    key: `custom:${key}`, type: 'custom', title, glyph, mode, family, note,
    origin: '设计样例', entry: base('custom', { id: `sample-${key}`, customType: key, data }),
  });
  const CUSTOM = [
    custom('goal-state', '目标已暂停', 'goal-entry', 'marker', '目标状态', '没有目标时不显示空气泡；有目标时按需展开。', { goal: { id: 'demo-goal', text: '完成 Moss Notes 标签筛选与交互检查', status: 'paused', iteration: 1, tokensUsed: 0, timeUsedSeconds: 2 } }),
    custom('subagents:record', '子代理记录', 'agents', 'marker', '子代理', '进入子代理状态层，不当作新的助手发言。', { id: 'demo-agent', type: 'reviewer', description: '检查键盘导航', status: 'completed', result: '左右键可切换标签，Tab 可进入结果列表。' }),
    custom('subagent_supervisor_reply', '监督回复已记录', 'agents', 'hidden', '子代理', '控制回复按任务关联，正文只用于展示。', { requestId: 'demo-request', runId: 'demo-run', reason: 'need_decision', agent: 'reviewer', message: '请继续检查空结果时的恢复入口。' }),
    custom('web-search-results', '网页资料已保存', 'globe', 'marker', '检索', '只展示来源元信息，不读取外部缓存。', { id: 'demo-search', type: 'fetch', urlMetadata: [{ url: 'https://example.com/guide', title: '项目开发指南（示例）', error: null, contentLength: 1200 }] }),
    custom('plannotator', '规划状态', 'file', 'hidden', '规划 / 访谈', '空闲快照建议隐藏，不推测为活跃规划。', { phase: 'idle', lastSubmittedPath: null, savedState: null }),
    custom('om.observations.recorded', '观察已记录', 'memory-entry', 'hidden', '记忆', '观察可进入独立记忆面板。', { observations: [{ id: 'demo-observation', content: 'Moss Notes 的验证命令为 npm run verify。', sourceEntryIds: ['sample-message'] }], coversUpToId: 'sample-message' }),
    custom('om.reflections.recorded', '反思已记录', 'memory-entry', 'hidden', '记忆', '反思与关联观察分开呈现。', { reflections: [{ id: 'demo-reflection', content: '新模块需要同步更新开发说明。', supportingObservationIds: ['demo-observation'] }], coversUpToId: 'sample-message' }),
    custom('om.observations.dropped', '观察索引已移除', 'memory-entry', 'hidden', '记忆', '只展示被移除的 ID，不补造正文。', { observationIds: ['demo-observation'], coversUpToId: 'sample-message' }),
    custom('grill-me-state', '需求访谈状态', 'thinking', 'hidden', '规划 / 访谈', '较长的访谈记录按需展开。', { active: true, topic: '确认标签筛选的交互', intent: 'auto', checkpoint: '# 已确认\n\n切换标签保留搜索词，空结果提供清除筛选入口。' }),
    custom('pilens:test-runner-findings', '测试检查提示', 'warning', 'marker', '诊断 / 其他', '区分检查未完成与测试失败。', { content: '部分检查尚未完成，请查看检查详情后再确认结果。', droppedDetailCount: 0, generation: 1, targetCount: 1 }),
    custom('paseo_rewind', '回退引用', 'undo', 'hidden', '诊断 / 其他', '仅展示关联目标，不推断文件已发生回退。', { targetId: 'sample-message' }),
  ];
  const allCases = [...ENTRIES, ...CUSTOM];
  function lifecycle(item) {
    if (['compaction', 'branch_summary'].includes(item.type)) return {
      title: item.type === 'compaction' ? '会话压缩' : '分支摘要',
      stages: ['running', 'waiting', 'retrying', 'completed', 'failed', 'cancelled'], initial: 'completed',
      note: '中间状态由 compaction_* / summarization_retry_* 等生命周期事件驱动，不能从最终 entry 推断；此处切换为模拟状态。',
    };
    if (item.type === 'usage') return {
      title: '缓存预热', stages: ['running', 'completed', 'failed', 'cancelled'], initial: 'completed',
      note: 'usage 只记录已发生的用量。这里的预热过程是设计模拟，不代表 Pi 提供预热进度事件。',
    };
    if (item.key === 'custom:goal-state') return {
      title: '目标执行', stages: ['running', 'paused', 'completed', 'failed', 'cancelled'], initial: 'paused',
      note: '状态切换是样式模拟；原始 custom.data 保持不变，不将模拟值当作扩展协议。',
    };
    if (item.key === 'custom:subagents:record') return {
      title: '子代理', stages: ['running', 'paused', 'completed', 'failed', 'cancelled'], initial: 'completed',
      note: '统一状态样式对照。原始 steered / error / stopped / aborted 等存储值仍保留在 JSON 中。',
    };
    return null;
  }
  const phaseFor = item => lifecycleStates.get(item.key) || lifecycle(item)?.initial;
  const modeFor = item => Object.hasOwn(MODES, policies[item.key]) ? policies[item.key] : item.mode;
  const list = () => inventory === 'custom' ? CUSTOM : ENTRIES;
  const txt = value => typeof value === 'string' ? value : value == null ? '' : JSON.stringify(value, null, 2);
  const dataText = data => {
    if (data?.goal) return txt(data.goal.text);
    if (data?.goal === null) return '没有活动目标';
    if (data?.observations) return data.observations.map(x => txt(x.content)).join('\n\n');
    if (data?.reflections) return data.reflections.map(x => txt(x.content)).join('\n\n');
    if (data?.observationIds) return `移除的观察 ID：${data.observationIds.join('、')}`;
    if (data?.urlMetadata) return data.urlMetadata.map(x => `${x.title || x.url}\n${x.url}\n${x.contentLength ?? '未知'} 字符`).join('\n\n');
    return txt(data?.result ?? data?.message ?? data?.content ?? data?.checkpoint ?? data?.targetId ?? data);
  };
  function valueFor(item) {
    const e = item.entry, d = e.data;
    switch (e.type) {
      case 'message': return e.message.role;
      case 'model_change': return [e.provider, e.modelId].filter(Boolean).join(' / ');
      case 'thinking_level_change': return e.thinkingLevel;
      case 'custom_message': return e.customType;
      case 'compaction': return `${Number(e.tokensBefore).toLocaleString()} tokens · 已生成摘要`;
      case 'branch_summary': return '已保留此前分支的上下文';
      case 'context_edit': return e.replacement === null ? '目标消息已从模型上下文省略' : '目标消息的上下文内容已替换';
      case 'usage': return `${e.kind} · ${Number(e.usage.totalTokens).toLocaleString()} tokens`;
      case 'session_info': return e.name || '恢复默认名称';
      case 'label': return e.label || '已清除书签';
      default:
        if (d?.goal) return `${d.goal.status} · ${d.goal.text}`;
        if (d?.goal === null) return '没有活动目标';
        if (d?.status) return `${d.status} · ${d.description || ''}`;
        if (d?.phase) return d.phase;
        if (d?.observations) return `${d.observations.length} 条观察`;
        if (d?.reflections) return `${d.reflections.length} 条反思`;
        if (d?.observationIds) return `${d.observationIds.length} 个 ID`;
        if (d?.urlMetadata) return `${d.type} · ${d.urlMetadata.length} 个来源`;
        if (d?.active !== undefined) return d.active ? '访谈进行中' : '访谈未启用';
        return e.customType;
    }
  }
  function stateRow(item, withContent) {
    const { el, icon, payload } = helpers;
    const e = item.entry;
    const row = el('article', 'entry-state');
    row.setAttribute('aria-label', item.title);
    const process = lifecycle(item);
    const phase = process && phaseFor(item);
    const descriptor = phase && PHASES[phase];
    if (process) { row.dataset.phase = phase; row.dataset.tone = descriptor.tone; row.setAttribute('aria-label', `${process.title}，${descriptor.label}`); }
    if (['context_edit', 'pilens:test-runner-findings'].includes(e.customType || e.type)) row.dataset.tone = 'warning';
    if (!process && e.data?.status === 'completed') row.dataset.tone = 'success';
    const glyph = process && phase !== 'completed' ? descriptor.glyph : item.glyph;
    const symbol = glyph ? icon(glyph) : el('span', 'progress-indicator entry-progress');
    symbol.setAttribute('aria-hidden', 'true'); row.append(symbol);
    const body = el('div', 'entry-state-copy');
    const line = el('div', 'entry-state-line');
    line.append(el('span', 'entry-state-title', process ? process.title : item.title));
    if (process) {
      const status = el('span', 'entry-phase-label', descriptor.label);
      if (phase === 'completed') status.prepend(icon('check'));
      line.append(status);
    }
    line.append(el('span', 'entry-state-value', process && phase !== 'completed' ? descriptor.text : item.key === 'custom:goal-state' ? txt(e.data?.goal?.text) : valueFor(item)));
    body.append(line);
    if (process && phase !== 'completed') {
      const feedback = el('div', 'entry-process-feedback');
      if (['running', 'retrying'].includes(phase)) {
        const activity = el('div', 'entry-activity-track'); activity.setAttribute('aria-hidden', 'true'); activity.append(el('span')); feedback.append(activity);
      }
      if (phase === 'failed') feedback.append(el('p', 'entry-process-error', item.type === 'compaction' || item.type === 'branch_summary' ? '生成摘要时连接中断。尚未写入新摘要。' : '处理没有完成，请检查原始错误后重试。'));
      if (withContent && ['running', 'waiting', 'retrying'].includes(phase)) feedback.append(el('p', 'entry-rationale', ['compaction', 'branch_summary'].includes(item.type) ? '正在准备摘要。完成后可展开阅读；目前不显示上一份摘要。' : '完成前不显示历史结果或用量。'));
      if (['failed', 'cancelled', 'paused'].includes(phase)) {
        const retry = el('button', 'text-action', phase === 'paused' ? '继续' : '重试'); retry.type = 'button';
        retry.addEventListener('click', () => setPhase(item, phase !== 'paused' && process.stages.includes('retrying') ? 'retrying' : 'running'));
        feedback.append(retry);
      }
      if (['running', 'waiting', 'retrying'].includes(phase)) {
        const cancel = el('button', 'text-action', '取消'); cancel.type = 'button'; cancel.addEventListener('click', () => setPhase(item, 'cancelled')); feedback.append(cancel);
      }
      body.append(feedback); row.append(body); return row;
    }
    if (['compaction', 'branch_summary'].includes(e.type)) {
      const detail = el('details', 'entry-summary');
      detail.open = withContent;
      detail.append(el('summary', '', '查看摘要'), payload({ label: '摘要', format: 'text', source: e.summary }));
      body.append(detail);
    } else if (withContent && e.type === 'context_edit') {
      const note = el('div', 'entry-context-note');
      note.append(el('p', '', `关联消息 · ${e.targetId}`), el('p', '', e.replacement === null ? '原始历史仍保留；模型下一次请求不再包含这条内容。' : '原始历史仍保留；模型使用以下替换内容。'));
      if (e.replacement) note.append(payload({ label: '替换内容', format: 'json', source: JSON.stringify(e.replacement, null, 2) }));
      body.append(note);
    } else if (withContent && e.type === 'usage') {
      const grid = el('dl', 'entry-usage');
      for (const [label, value] of [['输入', e.usage.input], ['输出', e.usage.output], ['缓存读取', e.usage.cacheRead], ['缓存写入', e.usage.cacheWrite], ['费用', e.usage.cost?.total]]) {
        const cell = el('div'); cell.append(el('dt', '', label), el('dd', '', txt(value))); grid.append(cell);
      }
      body.append(grid);
    } else if (withContent && e.type === 'custom') {
      body.append(payload({ label: '状态内容', format: 'text', source: dataText(e.data) }));
    } else if (withContent && e.type === 'label') {
      body.append(el('p', 'entry-rationale', `关联消息 · ${e.targetId}`));
    }
    row.append(body);
    return row;
  }
  function renderSample(item, mode) {
    const e = item.entry;
    if (mode === 'hidden') {
      const node = helpers.el('div', 'entry-hidden');
      node.append(helpers.icon('hidden-entry'), helpers.el('span', '', '会话中隐藏 · 原始记录仍可检查'));
      return node;
    }
    if (mode === 'marker') return stateRow(item, false);
    if (e.type === 'message') {
      const source = typeof e.message.content === 'string' ? e.message.content : e.message.content.filter(x => x.type === 'text').map(x => x.text).join('\n');
      return e.message.role === 'user' ? helpers.userMessage({ source }) : helpers.prose({ source });
    }
    if (e.type === 'custom_message') {
      const source = typeof e.content === 'string' ? e.content : e.content.filter(x => x.type === 'text').map(x => x.text).join('\n');
      return helpers.event({ kind: 'message', title: item.title, icon: item.glyph, source });
    }
    return stateRow(item, true);
  }
  function addVariant(item, sample) {
    const { el, payload } = helpers;
    if (item.type === 'message') {
      const variant = el('details', 'entry-summary');
      variant.append(el('summary', '', '设计对照：较长用户消息与助手正文'));
      variant.append(helpers.userMessage({ source: '帮我整理 Pi 的 entry 类型，并设计它们的展示样式。保留完整原文，长内容允许自然换行。' }), helpers.prose({ source: '已整理全部类型。状态记录使用紧凑标记，摘要按需展开；普通回复保留无背景正文。' }));
      variant.append(el('p', 'entry-rationale', '以上消息均为排版用的虚构样例。'));
      sample.append(variant);
    }
    if (item.type === 'custom_message') {
      const variant = el('details', 'entry-summary');
      variant.append(el('summary', '', '对照：display=false 的消息'));
      const hidden = el('div', 'entry-hidden', '模型仍会收到这段内容，信息流中不显示。');
      variant.append(hidden, payload({ label: '隐藏变体', format: 'json', source: JSON.stringify({ ...item.entry, display: false }, null, 2) }));
      sample.append(variant);
    }
    if (item.type === 'context_edit') {
      const variant = el('details', 'entry-summary');
      variant.append(el('summary', '', '对照：替换上下文内容'));
      const changed = { ...item, entry: { ...item.entry, replacement: { content: [{ type: 'text', text: '保留关键结论，省略重复的工具输出。' }] } } };
      variant.append(stateRow(changed, true));
      sample.append(variant);
    }
  }
  function card(item, index) {
    const { el, payload } = helpers;
    const node = el('section', 'entry-case'); node.dataset.entryKey = item.key;
    const heading = el('header', 'entry-case-head');
    heading.append(el('span', 'entry-index', String(index + 1).padStart(2, '0')), el('h3', '', item.entry.customType && inventory === 'custom' ? item.entry.customType : item.type), el('span', 'entry-evidence', item.origin));
    if (item.family) heading.append(el('span', 'entry-evidence', item.family));
    const process = lifecycle(item);
    const phaseControls = process && el('div', 'entry-lifecycle-controls');
    if (process) {
      const label = el('label', '', '模拟状态');
      const select = el('select'); select.id = `phase-${item.key.replace(/[^a-zA-Z0-9-]/g, '-')}`; label.htmlFor = select.id;
      select.setAttribute('aria-label', `${item.key} 模拟状态`);
      for (const phase of process.stages) { const option = el('option', '', PHASES[phase].label); option.value = phase; select.append(option); }
      select.value = phaseFor(item); select.addEventListener('change', () => setPhase(item, select.value));
      const advance = el('button', 'preview-btn', '模拟下一步'); advance.type = 'button';
      advance.addEventListener('click', () => {
        const index = process.stages.indexOf(phaseFor(item)); setPhase(item, process.stages[(index + 1) % process.stages.length]);
      });
      phaseControls.append(label, select, advance, el('span', 'entry-evidence', '状态模拟'));
    }
    const sample = el('div', 'entry-sample'); sample.append(renderSample(item, modeFor(item)));
    addVariant(item, sample);
    const strategy = el('div', 'entry-strategy');
    const label = el('label', '', '展示方式');
    const select = el('select'); select.id = `policy-${item.key.replace(/[^a-zA-Z0-9-]/g, '-')}`; label.htmlFor = select.id;
    for (const [value, text] of Object.entries(MODES)) { const option = el('option', '', text); option.value = value; select.append(option); }
    select.value = modeFor(item); select.setAttribute('aria-label', `${item.key} 展示方式`);
    select.addEventListener('change', () => {
      policies[item.key] = select.value;
      try { localStorage.setItem(STORAGE_KEY, JSON.stringify(policies)); } catch { helpers.announce('当前浏览器无法保存，仍可导出展示决策。'); }
      sample.replaceChildren(renderSample(item, select.value)); addVariant(item, sample);
      updateCount(); helpers.syncDisclosure(); helpers.updateJump();
    });
    strategy.append(label, select);
    const raw = el('details', 'entry-raw'); raw.open = rawToggle.checked;
    raw.append(el('summary', '', '查看样例 JSON'), payload({ label: 'Entry', format: 'json', source: JSON.stringify(item.entry, null, 2) }));
    node.append(heading);
    if (process) node.append(phaseControls);
    node.append(sample, strategy, el('p', 'entry-rationale', item.note));
    if (process) node.append(el('p', 'entry-rationale', process.note));
    node.append(raw);
    return node;
  }
  function setPhase(item, phase) {
    // Lifecycle controls are demo state only; retain original entry bytes and policy.
    lifecycleStates.set(item.key, phase);
    const node = [...container.querySelectorAll('[data-entry-key]')].find(node => node.dataset.entryKey === item.key);
    if (view.value === 'catalog' && node) {
      node.querySelector('.entry-lifecycle-controls select').value = phase;
      const sample = node.querySelector('.entry-sample'); sample.replaceChildren(renderSample(item, modeFor(item))); addVariant(item, sample);
    }
    // Keep stream identity for successive transitions.
    if (view.value === 'stream') paint();
    helpers.announce(`模拟${lifecycle(item).title}：${PHASES[phase].label}`); helpers.syncDisclosure(); helpers.updateJump();
  }
  function updateCount() {
    const selected = list().filter(item => filter.value === 'all' || item.key === filter.value);
    const hidden = selected.filter(item => modeFor(item) === 'hidden').length;
    counter.textContent = `${selected.length} 种 · ${selected.length - hidden} 显示 / ${hidden} 隐藏`;
  }
  function paint() {
    if (!active) return;
    const { el } = helpers;
    container.dataset.view = view.value;
    const selected = list().filter(item => filter.value === 'all' || item.key === filter.value);
    const nodes = [];
    if (view.value === 'catalog') {
      const intro = el('div', 'entry-intro');
      intro.append(el('h2', '', inventory === 'custom' ? 'Custom · 6 个状态家族' : 'Pi · 11 种 entry'));
      intro.append(el('p', '', '虚构样例用于比较隐藏、紧凑标记和展开内容。状态切换为设计模拟，实际协议支持需单独验证。'));
      nodes.push(intro);
      nodes.push(...selected.map((item, index) => card(item, index)));
    } else {
      nodes.push(...selected.filter(item => modeFor(item) !== 'hidden' && !(item.type === 'custom_message' && item.entry.display === false)).map(item => {
        const node = renderSample(item, modeFor(item)); node.dataset.entryKey = item.key; return node;
      }));
      if (!nodes.length) nodes.push(el('p', 'entry-empty', '所选样例全部隐藏，信息流中不增加内容。'));
    }
    container.replaceChildren(...nodes);
    rawToggle.disabled = view.value === 'stream';
    updateCount(); helpers.syncDisclosure(); requestAnimationFrame(helpers.updateJump);
  }
  function setFilter() {
    filter.replaceChildren();
    const all = helpers.el('option', '', '全部类型'); all.value = 'all'; filter.append(all);
    for (const item of list()) { const option = helpers.el('option', '', inventory === 'custom' ? item.entry.customType : item.type); option.value = item.key; filter.append(option); }
  }
  view.addEventListener('change', paint);
  filter.addEventListener('change', () => { paint(); document.querySelector('#stream-viewport').scrollTop = 0; });
  rawToggle.addEventListener('change', () => {
    container?.querySelectorAll('.entry-raw').forEach(node => { node.open = rawToggle.checked; });
    helpers?.syncDisclosure(); helpers?.updateJump();
  });
  document.querySelector('#entry-reset').addEventListener('click', () => {
    policies = {}; try { localStorage.removeItem(STORAGE_KEY); } catch { /* Decisions remain exportable. */ }
    lifecycleStates.clear();
    paint(); helpers.announce('已恢复全部展示建议。');
  });
  document.querySelector('#entry-export').addEventListener('click', () => {
    const decisions = allCases.map(item => ({ entryType: item.type, ...(item.type === 'custom' ? { customType: item.entry.customType } : {}), presentation: modeFor(item), suggested: item.mode }));
    const blob = new Blob([JSON.stringify({ version: 1, scope: 'html-preview-design', decisions }, null, 2) + '\n'], { type: 'application/json' });
    const url = URL.createObjectURL(blob); const link = document.createElement('a');
    link.href = url; link.download = 'minipi-entry-display-decisions.json'; link.click();
    setTimeout(() => URL.revokeObjectURL(url), 1000); helpers.announce('已导出 entry 与 customType 展示决策。');
  });
  window.EntriesPreview = {
    mount(name, shared) {
      helpers = shared; inventory = name; active = true; controls.hidden = false;
      container = shared.el('section', 'entry-inventory'); container.setAttribute('aria-label', name === 'custom' ? 'Custom 状态家族样式对照' : 'Pi entry 样式对照');
      setFilter();
      if (list().some(item => item.key === params.get('entry'))) filter.value = params.get('entry');
      const selected = list().find(item => item.key === filter.value);
      if (selected && lifecycle(selected)?.stages.includes(params.get('phase'))) lifecycleStates.set(selected.key, params.get('phase'));
      paint(); return container;
    },
    deactivate() { active = false; controls.hidden = true; container = undefined; },
  };
  // Supplementary glyphs follow the same 24 px outlined icon geometry as the shell sprite.
  const sprite = document.querySelector('svg[aria-hidden="true"]');
  const glyphs = {
    'edit-entry': 'M12 20h9 M16.5 3.5a2.12 2.12 0 0 1 3 3L9 17l-4 1 1-4Z',
    'goal-entry': 'M12 3v3 M12 18v3 M3 12h3 M18 12h3',
    'usage-entry': 'M4 20h16 M7 16V9 M12 16V4 M17 16v-5',
    'bookmark-entry': 'M6 21V5a2 2 0 0 1 2-2h8a2 2 0 0 1 2 2v16l-6-4Z',
    'memory-entry': 'M9 3v3 M15 3v3 M9 18v3 M15 18v3 M3 9h3 M3 15h3 M18 9h3 M18 15h3 M7 6h10v12H7Z',
    'hidden-entry': 'M3 3l18 18 M10 10a3 3 0 0 0 4 4 M9 5a12 12 0 0 1 12 7 15 15 0 0 1-3 4 M6 6a15 15 0 0 0-3 6 12 12 0 0 0 12 7',
  };
  for (const [id, d] of Object.entries(glyphs)) {
    const symbol = document.createElementNS('http://www.w3.org/2000/svg', 'symbol'); symbol.id = id; symbol.setAttribute('viewBox', '0 0 24 24');
    const path = document.createElementNS('http://www.w3.org/2000/svg', 'path'); path.setAttribute('d', d); symbol.append(path); sprite.append(symbol);
  }
  document.documentElement.dataset.entryCasesReady = 'true';
})();
