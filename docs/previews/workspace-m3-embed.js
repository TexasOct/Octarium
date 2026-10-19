/* Only the containing showcase can set this embedded demo's appearance.
   postMessage also supports direct file:// previews without DOM access. */
(() => {
  'use strict';
  if (document.documentElement.dataset.embed !== 'true') return;
  const appearance = window.WorkspaceAppearance;
  const parentOrigin = location.protocol === 'file:' ? '*' : location.origin;
  const report = type => parent.postMessage({ type, ...appearance.getState() }, parentOrigin);
  window.addEventListener('message', event => {
    const trustedOrigin = location.protocol === 'file:' ? event.origin === 'null' : event.origin === location.origin;
    if (event.source !== parent || !trustedOrigin || event.data?.type !== 'minipi-preview-appearance') return;
    const { mode, preset } = event.data;
    if (!['system', 'light', 'dark'].includes(mode) || !appearance.presets.some(([name]) => name === preset)) return;
    const current = appearance.getState();
    if (current.mode !== mode) appearance.setTheme(mode);
    if (current.preset !== preset) appearance.setPreset(preset);
    report('minipi-preview-applied');
  });
  if (new URLSearchParams(location.search).get('inspect') === 'output') window.SubagentsPreview.showOutput();
  document.addEventListener('pointerdown', () => report('minipi-preview-interaction'));
  document.addEventListener('focusin', () => report('minipi-preview-interaction'));
  report('minipi-preview-ready');
})();
