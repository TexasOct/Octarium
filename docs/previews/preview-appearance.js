/* Accent roles copied from crates/minipi-ui/src/theme/palette.rs.
   Keep these explicit values in sync; do not approximate native presets. */
(() => {
  'use strict';
  const presets = [
    ['Teal', '#006A6A'], ['Cyan', '#006781'], ['Blue', '#405F91'],
    ['Indigo', '#505F79'], ['Violet', '#6750A4'], ['Rose', '#8C4A60'],
    ['Amber', '#8B5000'], ['Green', '#386A20'],
  ];
  const storageKey = 'minipi-workspace-preview-settings-v1';
  function palette(preset, mode) {
    const roles = {
      Teal: [['#006A6A','#FFFFFF','#9CF1F0','#002020'], ['#4FD8D8','#003737','#004F50','#9CF1F0']],
      Cyan: [['#006781','#FFFFFF','#B9EAFF','#001F29'], ['#55D6F5','#003543','#004D62','#B9EAFF']],
      Blue: [['#405F91','#FFFFFF','#D6E3FF','#001B3E'], ['#AAC7FF','#0A305F','#284873','#D6E3FF']],
      Indigo: [['#505F79','#FFFFFF','#D9E3F8','#0C1C32'], ['#B9C7E4','#223147','#38475F','#D9E3F8']],
      Violet: [['#6750A4','#FFFFFF','#E9DDFF','#21005D'], ['#CFBCFF','#381E72','#4F378A','#E9DDFF']],
      Rose: [['#8C4A60','#FFFFFF','#FFD9E2','#3A071D'], ['#FFB0CB','#541D32','#713447','#FFD9E2']],
      Amber: [['#8B5000','#FFFFFF','#FFDDB9','#2C1600'], ['#FFB86E','#4A2800','#693C00','#FFDDB9']],
      Green: [['#386A20','#FFFFFF','#BAF398','#0B2000'], ['#9CD67D','#143800','#25520F','#BAF398']],
    };
    return (roles[preset] || roles.Rose)[mode === 'dark' ? 1 : 0];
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
