/* Homepage appearance shares the workspace presets and browser preferences. */
(() => {
  'use strict';
  const root = document.documentElement;
  const appearance = window.PreviewAppearance;
  const systemTheme = matchMedia('(prefers-color-scheme: dark)');
  const params = new URLSearchParams(location.search);
  const validMode = value => ['system', 'light', 'dark'].includes(value);
  const validPreset = value => appearance.presets.some(([name]) => name === value);
  const saved = appearance.readSettings();
  const previewOrigin = location.protocol === 'file:' ? '*' : location.origin;
  let mode = validMode(params.get('theme')) ? params.get('theme') : saved.mode;
  let preset = validPreset(params.get('accent')) ? params.get('accent') : saved.preset;
  if (!validMode(mode)) mode = 'system';
  if (!validPreset(preset)) preset = 'Rose';

  function syncPreview(frame) {
    frame.contentWindow?.postMessage({ type: 'minipi-preview-appearance', mode, preset }, previewOrigin);
  }

  function paint() {
    let resolved = mode;
    if (mode === 'system') resolved = systemTheme.matches ? 'dark' : 'light';
    root.dataset.theme = resolved;
    root.dataset.accent = preset;
    root.style.colorScheme = resolved;
    const palette = appearance.palette(preset, resolved);
    ['--primary', '--on-primary', '--container', '--on-container'].forEach((name, index) => root.style.setProperty(name, palette[index]));
    document.querySelectorAll('[data-home-mode]').forEach(button => button.setAttribute('aria-pressed', String(button.dataset.homeMode === mode)));
    document.querySelectorAll('[data-home-preset]').forEach(button => button.setAttribute('aria-pressed', String(button.dataset.homePreset === preset)));
    document.querySelectorAll('iframe[data-live-preview]').forEach(syncPreview);
    document.querySelectorAll('a[href*="workspace-m3-prototype.html"]').forEach(link => {
      const target = new URL(link.getAttribute('href'), location.href);
      target.searchParams.set('theme', mode);
      target.searchParams.set('accent', preset);
      link.setAttribute('href', `workspace-m3-prototype.html?${target.searchParams}${target.hash}`);
    });
  }
  function save() {
    document.querySelector('#showcase-theme-status').textContent = appearance.saveAppearance(mode, preset)
      ? '已记住你的选择' : '本页已应用，浏览器未保存';
  }

  // Apply saved appearance before the body renders, then wire the small menu.
  paint();
  window.addEventListener('message', event => {
    const trustedOrigin = location.protocol === 'file:' ? event.origin === 'null' : event.origin === location.origin;
    if (!trustedOrigin) return;
    const frame = [...document.querySelectorAll('iframe[data-live-preview]')].find(value => value.contentWindow === event.source);
    if (!frame) return;
    if (event.data?.type === 'minipi-preview-interaction') document.querySelector('#showcase-appearance').open = false;
    if (event.data?.type === 'minipi-preview-ready') syncPreview(frame);
    if (event.data?.type === 'minipi-preview-applied' && event.data.mode === mode && event.data.preset === preset) {
      frame.parentElement.dataset.ready = 'true';
      frame.parentElement.setAttribute('aria-busy', 'false');
    }
  });
  document.addEventListener('DOMContentLoaded', () => {
    const menu = document.querySelector('#showcase-appearance');
    const trigger = menu.querySelector('summary');
    const names = { Teal: '青绿', Cyan: '青蓝', Blue: '蓝色', Indigo: '靛蓝', Violet: '紫色', Rose: '玫瑰', Amber: '琥珀', Green: '绿色' };
    const swatches = document.querySelector('#showcase-presets');
    for (const [name, seed] of appearance.presets) {
      const button = document.createElement('button');
      button.type = 'button';
      button.dataset.homePreset = name;
      button.style.setProperty('--seed', seed);
      button.setAttribute('aria-label', names[name]);
      button.title = name;
      const dot = document.createElement('span');
      dot.className = 'theme-swatch';
      dot.setAttribute('aria-hidden', 'true');
      button.append(dot, document.createTextNode(names[name]));
      button.addEventListener('click', () => { preset = name; paint(); save(); });
      swatches.append(button);
    }
    document.querySelectorAll('[data-home-mode]').forEach(button => button.addEventListener('click', () => {
      mode = button.dataset.homeMode; paint(); save();
    }));
    document.addEventListener('click', event => { if (!menu.contains(event.target)) menu.open = false; });
    document.addEventListener('keydown', event => {
      if (event.key === 'Escape' && menu.open) {
        event.preventDefault(); menu.open = false; trigger.focus();
      }
    });
    const previewSize = new ResizeObserver(entries => {
      for (const entry of entries) {
        const frame = entry.target.querySelector('iframe');
        frame.style.transform = `scale(${entry.contentRect.width / frame.width})`;
      }
    });
    document.querySelectorAll('iframe[data-live-preview]').forEach(frame => {
      const target = new URL(frame.dataset.previewSrc, location.href);
      target.searchParams.set('theme', mode);
      target.searchParams.set('accent', preset);
      frame.addEventListener('load', () => syncPreview(frame));
      frame.src = target.href;
      previewSize.observe(frame.parentElement);
    });
    paint();
    menu.hidden = false;
  });
  systemTheme.addEventListener('change', () => { if (mode === 'system') paint(); });
  window.addEventListener('storage', event => {
    if (event.key !== appearance.storageKey && event.key !== null) return;
    const current = appearance.readSettings();
    mode = validMode(current.mode) ? current.mode : 'system';
    preset = validPreset(current.preset) ? current.preset : 'Rose';
    paint();
  });
})();
