/* Shared browser-preview colours. Other presets use the same tint approximation
   as the workspace; these values are not an exact Material HCT calculation. */
(() => {
  'use strict';
  const presets = [
    ['Teal', '#006A6A'], ['Cyan', '#006781'], ['Blue', '#405F91'],
    ['Indigo', '#505F79'], ['Violet', '#6750A4'], ['Rose', '#8C4A60'],
    ['Amber', '#8B5000'], ['Green', '#386A20'],
  ];
  const storageKey = 'minipi-workspace-preview-settings-v1';
  function palette(preset, mode) {
    const dark = mode === 'dark';
    if (preset === 'Rose') return dark
      ? ['#ffb1ca', '#4b1c2d', '#713449', '#ffd9e3']
      : ['#8d495f', '#fff', '#ffd9e3', '#3a071e'];
    if (preset === 'Teal') return dark
      ? ['#4ddad4', '#003735', '#00504d', '#9bf1ec']
      : ['#006b66', '#fff', '#9bf1ec', '#00201e'];
    const hex = presets.find(([name]) => name === preset)?.[1] || '#8C4A60';
    if (dark) return [
      `color-mix(in srgb, ${hex} 42%, white)`,
      `color-mix(in srgb, ${hex} 22%, black)`,
      `color-mix(in srgb, ${hex} 65%, black)`,
      `color-mix(in srgb, ${hex} 30%, white)`,
    ];
    return [hex, '#fff', `color-mix(in srgb, ${hex} 24%, white)`, `color-mix(in srgb, ${hex} 32%, black)`];
  }
  function readSettings() {
    try {
      const value = JSON.parse(localStorage.getItem(storageKey));
      if (value && typeof value === 'object' && !Array.isArray(value)) return value;
    } catch { /* Controls remain usable when storage is restricted. */ }
    return {};
  }
  function saveAppearance(mode, preset) {
    try {
      localStorage.setItem(storageKey, JSON.stringify({ ...readSettings(), mode, preset }));
      return true;
    } catch { return false; }
  }
  window.PreviewAppearance = { presets, palette, storageKey, readSettings, saveAppearance };
})();
