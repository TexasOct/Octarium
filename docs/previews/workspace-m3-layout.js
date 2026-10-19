/* Fictional Moss Notes workspace. All messages, files and terminal output are
   authored demo content. No shell commands, project reads or network calls. */
(() => {
  'use strict';
  const frame = document.querySelector('.window');
  const reviewContent = document.querySelector('#review-content');
  const reviewViewport = document.querySelector('.review-viewport');
  const reviewForm = document.querySelector('.review-form');
  const reviewInput = document.querySelector('#review-input');
  const reviewSend = document.querySelector('#review-send');
  const drawer = document.querySelector('#workspace-drawer');
  const drawerTabs = [...document.querySelectorAll('.drawer-tab')];
  const viewTabs = [...document.querySelectorAll('.workspace-view-tabs [role="tab"]')];
  const terminal = document.querySelector('#terminal-output');
  const FILES = {
    'README.md': '# Moss Notes\n\nA fictional local-first notebook for the MiniPi demo.\n\n## Development\n\nnpm run dev\nnpm run verify\n',
    'src/search.ts': 'import { matchesTag } from "./tags";\n\nexport function searchNotes(notes, query, tag) {\n  const text = query.trim().toLowerCase();\n  return notes.filter(note =>\n    note.title.toLowerCase().includes(text) &&\n    matchesTag(note, tag)\n  );\n}\n',
    'src/tags.ts': 'export const tags = ["全部", "灵感", "工作", "阅读"];\n\nexport function matchesTag(note, tag) {\n  return tag === "全部" || note.tags.includes(tag);\n}\n',
    'tests/search.test.ts': 'describe("note search", () => {\n  it("combines text and tag filters", () => {\n    expect(searchNotes(notes, "design", "工作"))\n      .toEqual([notes[0]]);\n  });\n});\n',
  };
  const REVIEW = [
    { kind: 'user', source: '检查标签筛选的键盘操作。左右键切换标签，Tab 进入笔记列表，保留当前搜索内容。' },
    { kind: 'assistant', source: '我会检查焦点顺序、筛选状态和空结果提示，并把检查结果放回对应任务。' },
    { kind: 'tool', title: 'read', icon: 'file', summary: 'src/tags.ts', state: 'succeeded', sections: [
      { label: '输入', format: 'json', source: '{\n  "path": "src/tags.ts"\n}' },
      { label: '输出', format: 'code', source: FILES['src/tags.ts'] },
    ] },
    { kind: 'assistant', source: '### 已覆盖的交互\n\n- 左右键切换标签，焦点留在筛选栏。\n- Tab 进入结果列表，搜索词保持不变。\n- 空结果给出清除筛选的入口。', blocks: [
      { type: 'h3', text: '已覆盖的交互' },
      { type: 'list', items: ['左右键切换标签，焦点留在筛选栏。', 'Tab 进入结果列表，搜索词保持不变。', '空结果给出清除筛选的入口。'] },
    ] },
  ];
  const TERMINAL = [
    ['terminal-prompt', '❯ '], ['terminal-command', 'npm run verify\n'],
    ['terminal-muted', '> moss-notes · typecheck && test\n\n'],
    ['terminal-success', '✓ TypeScript · no errors\n'],
    ['terminal-success', '✓ search.test.ts · text + tag filters\n'],
    ['terminal-success', '✓ keyboard.test.ts · arrows + Tab\n'],
    ['terminal-success', '✓ empty-state.test.ts · clear filters\n'],
    ['terminal-command', '\nAll checks passed.\n'],
    ['terminal-prompt', '\n❯ '],
  ];
  let helpers;
  let active = false;
  let initialized = false;
  let drawerOpen;
  let drawerTab = 'agents';
  let returnFocus;
  let terminalTimer;

  function updateDrawer() {
    if (!active) return;
    const open = drawerOpen ?? innerWidth >= 1440;
    const drawerHadFocus = drawer.contains(document.activeElement);
    frame.classList.toggle('is-drawer-open', open);
    drawerTabs.forEach(tab => {
      const selected = tab.id === `drawer-tab-${drawerTab}`;
      tab.setAttribute('aria-selected', String(selected)); tab.tabIndex = selected ? 0 : -1;
    });
    document.querySelector('#drawer-files').hidden = drawerTab !== 'files';
    document.querySelector('#drawer-agents').hidden = drawerTab !== 'agents';
    document.querySelector('#sa-launcher').setAttribute('aria-expanded', String(open && drawerTab === 'agents'));
    document.querySelector('#native-files-toggle').classList.toggle('selected', open && drawerTab === 'files');
    document.querySelector('#native-files-toggle').setAttribute('aria-expanded', String(open && drawerTab === 'files'));
    document.querySelector('#files-toggle').setAttribute('aria-pressed', String(open && drawerTab === 'files'));
    if (!open && drawerHadFocus) {
      const canReturn = returnFocus?.isConnected && !drawer.contains(returnFocus) && returnFocus.getClientRects().length > 0;
      (canReturn ? returnFocus : document.querySelector('#sa-launcher')).focus();
    }
  }
  function openDrawer(tab) {
    returnFocus = document.activeElement;
    drawerTab = tab; drawerOpen = true; updateDrawer();
    document.querySelector(`#drawer-tab-${tab}`).focus();
  }
  function closeDrawer() {
    drawerOpen = false; updateDrawer();
  }
  function toggleDrawer(tab) {
    if (frame.classList.contains('is-drawer-open') && drawerTab === tab) closeDrawer();
    else openDrawer(tab);
  }
  function setMobileView(view) {
    if (view === 'review') {
      frame.classList.remove('secondary-hidden');
      document.querySelector('#split-toggle').setAttribute('aria-pressed', 'true');
    }
    frame.dataset.mobileView = view;
    viewTabs.forEach(tab => {
      const selected = tab.id === `workspace-view-${view}`;
      tab.setAttribute('aria-selected', String(selected)); tab.tabIndex = selected ? 0 : -1;
    });
  }
  function selectPrimaryTab(file) {
    const showingFile = Boolean(file);
    document.querySelector('#workspace-file-view').hidden = !showingFile;
    document.querySelector('.pane-session > .stream-layout').hidden = showingFile;
    document.querySelector('.pane-session > .composer-spacing').hidden = showingFile;
    document.querySelector('#session-tab').setAttribute('aria-selected', String(!showingFile));
    document.querySelector('#file-tab').setAttribute('aria-selected', String(showingFile));
    if (showingFile) {
      document.querySelector('#workspace-file-path').textContent = `moss-notes / ${file}`;
      document.querySelector('#workspace-file-name').textContent = file;
      document.querySelector('#workspace-file-source').textContent = FILES[file];
    }
  }
  function openFile(file) {
    if (!active) return false;
    const name = Object.hasOwn(FILES, file) ? file : 'README.md';
    selectPrimaryTab(name); setMobileView('primary');
    document.querySelectorAll('[data-demo-file]').forEach(button => button.classList.toggle('active', button.dataset.demoFile === name));
    if (innerWidth < 1440) closeDrawer();
    document.querySelector('#file-tab').focus();
    return true;
  }
  function paintTerminal() {
    terminal.replaceChildren(...TERMINAL.map(([tone, text]) => helpers.el('span', tone, text)));
  }
  function updateReviewSend() { reviewSend.disabled = !reviewInput.value.trim(); }
  function sendReview(event) {
    event?.preventDefault();
    if (!reviewInput.value.trim()) return;
    reviewContent.append(helpers.render({ kind: 'user', source: reviewInput.value }));
    reviewInput.value = ''; updateReviewSend();
    reviewContent.append(helpers.render({ kind: 'assistant', source: '演示消息已收到。这里会继续跟进标签筛选的交互检查。' }));
    reviewViewport.scrollTop = reviewViewport.scrollHeight;
    reviewInput.focus();
    helpers.announce('检查会话已收到演示消息。');
  }
  function bindTabs(tabs, select) {
    tabs.forEach((tab, index) => tab.addEventListener('keydown', event => {
      if (!['ArrowLeft', 'ArrowRight', 'Home', 'End'].includes(event.key)) return;
      event.preventDefault();
      let next = (index + (event.key === 'ArrowLeft' ? -1 : 1) + tabs.length) % tabs.length;
      if (event.key === 'Home') next = 0;
      if (event.key === 'End') next = tabs.length - 1;
      select(tabs[next]); tabs[next].focus();
    }));
  }
  function bindDivider(divider, axis, property, initial) {
    let value = initial;
    const set = next => {
      const min = Number(divider.getAttribute('aria-valuemin'));
      const max = Number(divider.getAttribute('aria-valuemax'));
      value = Math.max(min, Math.min(max, next));
      frame.style.setProperty(property, `${value}%`);
      divider.setAttribute('aria-valuenow', String(Math.round(value)));
    };
    divider.addEventListener('pointerdown', event => {
      if (event.button !== 0) return;
      event.preventDefault(); divider.setPointerCapture(event.pointerId); divider.classList.add('is-dragging');
      const start = axis === 'x' ? event.clientX : event.clientY;
      const initialValue = value;
      const bounds = divider.parentElement.getBoundingClientRect();
      const size = axis === 'x' ? bounds.width : bounds.height;
      const move = next => set(initialValue + ((axis === 'x' ? next.clientX : next.clientY) - start) / size * 100);
      const stop = () => {
        divider.classList.remove('is-dragging');
        for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) divider.removeEventListener(type, stop);
        divider.removeEventListener('pointermove', move);
      };
      divider.addEventListener('pointermove', move);
      for (const type of ['pointerup', 'pointercancel', 'lostpointercapture']) divider.addEventListener(type, stop);
    });
    divider.addEventListener('keydown', event => {
      const decrease = axis === 'x' ? 'ArrowLeft' : 'ArrowUp';
      const increase = axis === 'x' ? 'ArrowRight' : 'ArrowDown';
      if (![decrease, increase, 'Home', 'End'].includes(event.key)) return;
      event.preventDefault();
      if (event.key === 'Home') set(Number(divider.getAttribute('aria-valuemin')));
      else if (event.key === 'End') set(Number(divider.getAttribute('aria-valuemax')));
      else set(value + (event.key === increase ? 2 : -2));
    });
  }
  drawerTabs.forEach(tab => tab.addEventListener('click', () => { drawerTab = tab.id.replace('drawer-tab-', ''); updateDrawer(); }));
  bindTabs(drawerTabs, tab => { drawerTab = tab.id.replace('drawer-tab-', ''); updateDrawer(); });
  viewTabs.forEach(tab => tab.addEventListener('click', () => setMobileView(tab.id.replace('workspace-view-', ''))));
  bindTabs(viewTabs, tab => setMobileView(tab.id.replace('workspace-view-', '')));
  document.querySelector('#drawer-close').addEventListener('click', closeDrawer);
  document.querySelectorAll('[data-demo-file]').forEach(button => button.addEventListener('click', () => openFile(button.dataset.demoFile)));
  document.querySelector('#session-tab').addEventListener('click', () => { if (active) selectPrimaryTab(); });
  document.querySelector('#review-tab').addEventListener('click', () => reviewViewport.focus());
  document.querySelector('#review-new').addEventListener('click', () => {
    reviewContent.replaceChildren(helpers.render({ kind: 'assistant', source: '开始新的检查会话。可以在这里输入对标签筛选的补充要求。' }));
    reviewInput.focus();
  });
  document.querySelector('#terminal-toggle').addEventListener('click', event => {
    const hidden = frame.classList.toggle('terminal-hidden');
    event.currentTarget.setAttribute('aria-expanded', String(!hidden));
    event.currentTarget.setAttribute('aria-label', hidden ? '显示终端' : '收起终端');
  });
  document.querySelector('#terminal-copy').addEventListener('click', async () => {
    try { await navigator.clipboard.writeText(terminal.textContent); helpers.announce('已复制终端演示输出。'); }
    catch { helpers.announce('复制不可用，请选择终端文本后复制。'); }
  });
  document.querySelector('#terminal-replay').addEventListener('click', () => {
    clearTimeout(terminalTimer);
    terminal.textContent = '❯ npm run verify\n\n正在播放验证演示…\n';
    terminalTimer = setTimeout(() => { paintTerminal(); helpers.announce('终端演示已完成。'); }, 600);
  });
  reviewForm.addEventListener('submit', sendReview);
  reviewInput.addEventListener('input', updateReviewSend);
  reviewInput.addEventListener('keydown', event => {
    if (event.key === 'Enter' && !event.shiftKey && !event.isComposing) { event.preventDefault(); sendReview(); }
  });
  document.addEventListener('keydown', event => {
    if (active && event.key === 'Escape' && !document.querySelector('dialog[open]')) closeDrawer();
  });
  window.addEventListener('resize', updateDrawer);
  bindDivider(document.querySelector('.workspace-column-divider'), 'x', '--workspace-left', 51);
  bindDivider(document.querySelector('.workspace-row-divider'), 'y', '--workspace-top', 61);
  window.WorkspaceLayout = {
    get active() { return active; },
    openDrawer, closeDrawer, toggleDrawer, openFile,
    mount(name, shared) {
      helpers = shared; active = name === 'workspace';
      frame.classList.toggle('workspace-composition', active);
      if (!active) {
        frame.classList.remove('is-drawer-open');
        selectPrimaryTab();
        document.querySelector('#drawer-files').hidden = false;
        document.querySelector('#drawer-agents').hidden = true;
        return;
      }
      if (!initialized) {
        reviewContent.replaceChildren(...REVIEW.map(helpers.render));
        paintTerminal(); setMobileView('primary'); initialized = true;
      }
      updateDrawer();
    },
    toggleSecondary() {
      const hidden = frame.classList.toggle('secondary-hidden');
      if (hidden) setMobileView('primary');
      document.querySelector('#split-toggle').setAttribute('aria-pressed', String(!hidden));
    },
  };
})();
