/* Settings demonstration only. Preferences belong to this browser preview;
   resource pickers simulate feedback without installing or parsing grammars. */
(() => {
  'use strict';
  const root = document.documentElement;
  const dialog = document.querySelector('#settings-dialog');
  const appearance = window.WorkspaceAppearance;
  const params = new URLSearchParams(location.search);
  const storageKey = 'minipi-workspace-preview-settings-v1';
  const tabs = [...dialog.querySelectorAll('[data-settings-tab]')];
  const triggers = [...document.querySelectorAll('#settings-toggle, #settings-compact-toggle')];
  const smallLayout = matchMedia('(max-width: 600px)');
  let systemLocale = 'en-US';
  for (const tag of navigator.languages || [navigator.language]) {
    if (/^zh(?:$|-(?:CN|SG|Hans)(?:-|$))/i.test(tag)) { systemLocale = 'zh-CN'; break; }
    if (/^en(?:-|$)/i.test(tag)) break;
  }
  const text = {
    settings: ['设置', 'Settings'], description: ['让 MiniPi 更合你的习惯。', 'Make MiniPi feel like yours.'],
    appearance: ['外观', 'Appearance'], syntax: ['代码高亮', 'Code highlighting'], language: ['语言', 'Language'],
    appearanceHint: ['选择界面的明暗与主题配色。', 'Choose your display mode and accent colour.'],
    mode: ['显示模式', 'Display mode'], light: ['浅色', 'Light'], dark: ['深色', 'Dark'], system: ['跟随系统', 'Follow system'],
    colour: ['主题配色', 'Accent colour'], session: ['会话', 'Session'], projects: ['项目', 'Projects'], files: ['文件', 'Files'],
    previewMessage: ['从这里开始新的想法。', 'Start a new idea here.'], previewInput: ['发送消息…', 'Message Pi…'],
    syntaxHint: ['为文件编辑器选择独立的高亮配色。', 'Choose separate highlighting themes for the file editor.'],
    lightSyntax: ['浅色模式', 'In light mode'], darkSyntax: ['深色模式', 'In dark mode'],
    syntaxFollow: ['切换界面明暗时，自动使用对应的高亮主题。', 'Highlighting follows the theme chosen for each display mode.'],
    resources: ['语言与主题资源', 'Languages & themes'], bundled: ['内置资源', 'Built in'],
    resourceHint: ['添加语言规则或高亮主题，已打开的文件也会同步更新。', 'Add language rules or highlighting themes for your open files.'],
    import: ['导入资源', 'Import resources'], reload: ['重新载入', 'Reload resources'],
    languageHint: ['选择 MiniPi 的界面语言。', 'Choose the language used in the MiniPi interface.'],
    interfaceLanguage: ['界面语言', 'Interface language'],
    languageNote: ['选择后立即生效。会话内容与文件内容保持原文。', 'Changes take effect immediately. Conversations and files keep their original text.'],
    reset: ['恢复本页默认', 'Reset this page'], done: ['完成', 'Done'], close: ['关闭设置', 'Close settings'],
    categories: ['设置分类', 'Settings categories'], defaultSyntax: ['跟随默认', 'Use default'],
    instant: ['更改即时生效', 'Changes apply immediately'], saved: ['已保存到本地预览', 'Saved to this preview'],
    unsaved: ['本次预览已应用，无法保存', 'Applied for now; unable to save'],
    systemMode: ['跟随系统明暗，当前为', 'Following system appearance. Currently'],
    selectedMode: ['工作台与设置窗口同步切换。', 'The workspace and settings share the same appearance.'],
    detectedLocale: ['当前系统语言：', 'Current system language: '],
    syntaxPreview: ['Rust 高亮预览', 'Rust highlighting preview'],
    selectedResources: ['本地演示已选择资源：', 'Selected for this local demo: '],
    reloadFeedback: ['已模拟重新载入，当前示例资源保持可用。', 'Reload simulated. Current sample resources remain available.'],
    badResource: ['请选择 .sublime-syntax 或 .tmTheme 文件。', 'Choose .sublime-syntax or .tmTheme files.'],
    bigResource: ['单个资源文件不能超过 2 MB。', 'Each resource file must be 2 MB or smaller.'],
    previewNote: ['本地设置预览 · 明暗、配色与语言即时生效；资源操作为模拟演示。', 'Local settings preview · Appearance and language apply immediately; resource actions are simulated.'],
  };
  const colourNames = { Teal: ['青绿', 'Teal'], Cyan: ['青蓝', 'Cyan'], Blue: ['蓝色', 'Blue'], Indigo: ['靛蓝', 'Indigo'], Violet: ['紫色', 'Violet'], Rose: ['玫瑰', 'Rose'], Amber: ['琥珀', 'Amber'], Green: ['绿色', 'Green'] };
  const themes = [
    { id: 'default', name: null },
    { id: 'builtin:InspiredGitHub', name: 'GitHub' },
    { id: 'builtin:base16-ocean.dark', name: 'Base16 Ocean Dark' },
  ];
  let saved = {};
  try { const value = JSON.parse(localStorage.getItem(storageKey)); if (value && typeof value === 'object' && !Array.isArray(value)) saved = value; } catch { /* A restricted browser can still demonstrate all controls. */ }
  const validLocale = value => ['system', 'zh-CN', 'en-US'].includes(value);
  const validTheme = value => themes.some(theme => theme.id === value);
  let locale = 'system';
  if (validLocale(saved.locale)) locale = saved.locale;
  if (validLocale(params.get('locale'))) locale = params.get('locale');
  let syntaxLight = validTheme(saved.syntaxLight) ? saved.syntaxLight : 'default';
  let syntaxDark = validTheme(saved.syntaxDark) ? saved.syntaxDark : 'default';
  let activeTab = 'appearance';
  let returnFocus;
  let ready = false;
  let saveStatus = 'instant';
  let resourceFeedback = null;
  let priorInstructions = '';
  const resolvedLocale = () => locale === 'system' ? systemLocale : locale;
  const languageIndex = () => resolvedLocale() === 'zh-CN' ? 0 : 1;
  const t = key => text[key][languageIndex()];

  function updateSyntax() {
    const mode = appearance.getState().resolved;
    const choice = mode === 'dark' ? syntaxDark : syntaxLight;
    const github = choice === 'builtin:InspiredGitHub' || (choice === 'default' && mode === 'light');
    const sample = document.querySelector('#syntax-sample');
    sample.dataset.syntaxTheme = github ? 'github' : 'ocean';
    document.querySelector('#syntax-sample-name').textContent = `${t(mode)} · ${github ? 'GitHub' : 'Base16 Ocean Dark'}`;
    sample.querySelector('pre').setAttribute('aria-label', t('syntaxPreview'));
  }

  function updateText() {
    root.lang = resolvedLocale();
    document.querySelectorAll('[data-settings-copy]').forEach(node => { node.textContent = t(node.dataset.settingsCopy); });
    triggers.forEach(button => { button.setAttribute('aria-label', t('settings')); button.title = `${t('settings')} (⌘,)`; });
    const close = document.querySelector('#settings-close');
    close.setAttribute('aria-label', t('close'));
    close.title = t('close');
    dialog.querySelector('.settings-nav').setAttribute('aria-label', t('categories'));
    document.querySelector('#settings-system-locale').textContent = t('detectedLocale') + (systemLocale === 'zh-CN' ? '简体中文' : 'English');
    dialog.querySelectorAll('input[name="settings-locale"]').forEach(input => { input.checked = input.value === locale; });
    dialog.querySelectorAll('.swatch').forEach(button => {
      button.querySelector('strong').textContent = colourNames[button.dataset.preset][languageIndex()];
      button.setAttribute('aria-label', colourNames[button.dataset.preset][languageIndex()]);
      button.title = button.dataset.preset;
    });
    for (const mode of ['light', 'dark']) {
      const select = document.querySelector(`#syntax-${mode}`);
      select.replaceChildren(...themes.map(theme => {
        const option = document.createElement('option');
        option.value = theme.id;
        option.textContent = theme.name || `${t('defaultSyntax')} · ${mode === 'light' ? 'GitHub' : 'Ocean'}`;
        return option;
      }));
      select.value = mode === 'light' ? syntaxLight : syntaxDark;
    }
    const state = appearance.getState();
    let modeHint = t('selectedMode');
    if (state.mode === 'system') modeHint = `${t('systemMode')} ${t(state.resolved)}${languageIndex() === 0 ? '。' : '.'}`;
    document.querySelector('#settings-mode-hint').textContent = modeHint;
    document.querySelector('#settings-save-status').textContent = t(saveStatus);
    document.querySelector('textarea').placeholder = languageIndex() === 0 ? '发送消息，或排队追加指示' : 'Message Pi or queue guidance';
    if (resourceFeedback) {
      document.querySelector('#syntax-resource-feedback').textContent = t(resourceFeedback.key) + (resourceFeedback.names || '');
    }
    if (dialog.open) document.querySelector('#preview-instructions').textContent = t('previewNote');
    updateSyntax();
  }

  function persist() {
    if (!ready || params.get('embed') === '1') return;
    const state = appearance.getState();
    try {
      localStorage.setItem(storageKey, JSON.stringify({ mode: state.mode, preset: state.preset, locale, syntaxLight, syntaxDark }));
      saveStatus = 'saved';
    } catch { saveStatus = 'unsaved'; }
    updateText();
  }

  function selectTab(name, focus = false) {
    if (!tabs.some(tab => tab.dataset.settingsTab === name)) name = 'appearance';
    activeTab = name;
    tabs.forEach(tab => {
      const selected = tab.dataset.settingsTab === name;
      tab.setAttribute('aria-selected', String(selected));
      tab.tabIndex = selected ? 0 : -1;
      document.querySelector(`#${tab.getAttribute('aria-controls')}`).hidden = !selected;
      if (selected && focus) tab.focus();
    });
    document.querySelector('.settings-content').scrollTop = 0;
  }

  function openSettings(origin, section = activeTab) {
    if (dialog.open) return;
    returnFocus = origin || document.activeElement;
    priorInstructions = document.querySelector('#preview-instructions').textContent;
    selectTab(section);
    updateText();
    dialog.showModal();
    triggers.forEach(button => button.setAttribute('aria-expanded', 'true'));
    document.querySelector(`#settings-tab-${activeTab}`).focus();
    document.querySelector('#preview-instructions').textContent = t('previewNote');
  }

  for (const [name, hex] of appearance.presets) {
    const button = document.createElement('button');
    button.className = 'swatch';
    button.dataset.preset = name;
    const dot = document.createElement('span');
    dot.style.background = hex;
    dot.setAttribute('aria-hidden', 'true');
    button.append(dot, document.createElement('strong'));
    button.addEventListener('click', () => appearance.setPreset(name));
    document.querySelector('#swatch-row').append(button);
  }
  document.addEventListener('preview-appearance-change', () => { updateText(); persist(); });
  tabs.forEach(tab => tab.addEventListener('click', () => selectTab(tab.dataset.settingsTab)));
  const updateOrientation = () => dialog.querySelector('.settings-nav').setAttribute('aria-orientation', smallLayout.matches ? 'horizontal' : 'vertical');
  updateOrientation();
  smallLayout.addEventListener('change', updateOrientation);
  dialog.querySelector('.settings-nav').addEventListener('keydown', event => {
    const previous = smallLayout.matches ? 'ArrowLeft' : 'ArrowUp';
    const next = smallLayout.matches ? 'ArrowRight' : 'ArrowDown';
    if (![previous, next, 'Home', 'End'].includes(event.key)) return;
    event.preventDefault();
    const index = tabs.findIndex(tab => tab.dataset.settingsTab === activeTab);
    let newIndex = (index + (event.key === next ? 1 : -1) + tabs.length) % tabs.length;
    if (event.key === 'Home') newIndex = 0;
    if (event.key === 'End') newIndex = tabs.length - 1;
    selectTab(tabs[newIndex].dataset.settingsTab, true);
  });
  dialog.addEventListener('keydown', event => {
    if (event.key !== 'Tab') return;
    const focusable = [...dialog.querySelectorAll('button:not(:disabled), select:not(:disabled), input:not(:disabled), [tabindex="0"]')]
      .filter(node => node.tabIndex >= 0 && node.getClientRects().length > 0);
    const first = focusable[0];
    const last = focusable.at(-1);
    if (event.shiftKey && document.activeElement === first) { event.preventDefault(); last.focus(); }
    else if (!event.shiftKey && document.activeElement === last) { event.preventDefault(); first.focus(); }
  });
  triggers.forEach(button => button.addEventListener('click', () => openSettings(button)));
  document.querySelector('#settings-close').addEventListener('click', () => dialog.close());
  document.querySelector('#settings-done').addEventListener('click', () => dialog.close());
  dialog.addEventListener('close', () => {
    triggers.forEach(button => button.setAttribute('aria-expanded', 'false'));
    document.querySelector('#preview-instructions').textContent = priorInstructions;
    if (returnFocus?.isConnected && returnFocus.getBoundingClientRect().width > 0) returnFocus.focus();
  });
  let backdropDown = false;
  const outsideDialog = event => {
    const r = dialog.getBoundingClientRect();
    return event.target === dialog && (event.clientX < r.left || event.clientX > r.right || event.clientY < r.top || event.clientY > r.bottom);
  };
  dialog.addEventListener('pointerdown', event => { backdropDown = outsideDialog(event); });
  dialog.addEventListener('click', event => { if (backdropDown && outsideDialog(event)) dialog.close(); backdropDown = false; });
  document.addEventListener('keydown', event => {
    if ((event.metaKey || event.ctrlKey) && event.key === ',' && !document.querySelector('dialog[open]')) {
      event.preventDefault();
      openSettings(document.activeElement);
    }
  });
  dialog.querySelectorAll('input[name="settings-locale"]').forEach(input => input.addEventListener('change', () => {
    locale = input.value;
    persist();
  }));
  for (const mode of ['light', 'dark']) document.querySelector(`#syntax-${mode}`).addEventListener('change', event => {
    if (mode === 'light') syntaxLight = event.target.value;
    else syntaxDark = event.target.value;
    persist();
  });
  document.querySelector('#settings-reset').addEventListener('click', () => {
    switch (activeTab) {
      case 'appearance': appearance.setTheme('system'); appearance.setPreset('Teal'); break;
      case 'syntax': syntaxLight = 'default'; syntaxDark = 'default'; resourceFeedback = null; document.querySelector('#syntax-resource-feedback').hidden = true; break;
      case 'language': locale = 'system'; break;
    }
    persist();
  });
  const resourcePicker = document.querySelector('#syntax-resource-picker');
  const showResourceFeedback = (key, error = false, names = '') => {
    resourceFeedback = { key, names };
    const feedback = document.querySelector('#syntax-resource-feedback');
    feedback.hidden = false;
    feedback.dataset.error = String(error);
    feedback.textContent = t(key) + names;
  };
  document.querySelector('#syntax-import').addEventListener('click', () => resourcePicker.click());
  resourcePicker.addEventListener('change', () => {
    const files = [...resourcePicker.files];
    resourcePicker.value = '';
    if (!files.length) return;
    if (files.some(file => !/\.(sublime-syntax|tmTheme)$/i.test(file.name))) return showResourceFeedback('badResource', true);
    if (files.some(file => file.size > 2 * 1024 * 1024)) return showResourceFeedback('bigResource', true);
    showResourceFeedback('selectedResources', false, files.map(file => file.name).join('、'));
  });
  document.querySelector('#syntax-reload').addEventListener('click', () => showResourceFeedback('reloadFeedback'));

  if (!params.has('accent') && appearance.presets.some(([name]) => name === saved.preset)) appearance.setPreset(saved.preset);
  if (!params.has('theme') && ['light', 'dark', 'system'].includes(saved.mode)) appearance.setTheme(saved.mode);
  appearance.setPreset(appearance.getState().preset);
  updateText();
  ready = true;
  if (params.has('settings')) openSettings(null, params.get('settings'));
})();
