#!/usr/bin/env node
// Repository CLI only. The canonical runtime adapter belongs to minipi-pi.
import { resolve, join } from 'node:path';
import { homedir } from 'node:os';
import { fileURLToPath } from 'node:url';
import { install } from '../crates/pi/assets/patch-pi-subagents-monitoring-current.mjs';
export { install, hash, patchContent } from '../crates/pi/assets/patch-pi-subagents-monitoring-current.mjs';

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const args = process.argv.slice(2);
  const root = resolve(args.find(arg => !arg.startsWith('--')) ?? join(homedir(), '.pi/agent/npm/node_modules/pi-subagents'));
  console.log(`${install(root, args.includes('--restore'))} observation-only files changed; package version unchanged; fresh Pi runtime required`);
}
