#!/usr/bin/env node
import { readFileSync, writeFileSync, existsSync, mkdirSync } from 'node:fs';
import { resolve, dirname, join } from 'node:path';
import { homedir } from 'node:os';
import { createHash } from 'node:crypto';
const args = process.argv.slice(2);
const root = resolve(args.find(arg => !arg.startsWith('--')) ?? join(homedir(), '.pi/agent/npm/node_modules/pi-subagents'));
const restore = args.includes('--restore');
const hash = text => createHash('sha256').update(text).digest('hex');
const manifest = JSON.parse(readFileSync(new URL('./pi-subagents-full-tree.patch.json', import.meta.url), 'utf8'));
if (JSON.parse(readFileSync(join(root,'package.json'),'utf8')).version !== '0.81.0') throw new Error('Only pi-subagents 0.81.0 is supported');
const backupRoot = join(root,'.minipi-full-tree-backup');
// Validate the entire transaction before touching external files.
const changes = manifest.map(entry => {
 const target = join(root,entry.path), backup = join(backupRoot,entry.path);
 let current = readFileSync(target,'utf8'), digest = hash(current);
 if (digest !== entry.patchedSha256 && [entry.previousPatchedSha256, ...(entry.previousPatchedSha256s ?? [])].includes(digest)) {
  if (!existsSync(backup) || hash(readFileSync(backup)) !== entry.sha256) throw new Error(`Missing or invalid original backup: ${entry.path}`);
  current = readFileSync(backup,'utf8'); digest = hash(current);
  if (restore) return {target,content:current};
 }
 if (![entry.sha256,entry.patchedSha256].includes(digest)) throw new Error(`Unknown file hash: ${entry.path}`);
 if (restore) {
  if (digest === entry.sha256) return;
  const original = readFileSync(backup,'utf8');
  if (hash(original) !== entry.sha256) throw new Error(`Invalid backup: ${entry.path}`);
  return {target,content:original};
 }
 if (digest === entry.patchedSha256) {
  if (!existsSync(backup) || hash(readFileSync(backup)) !== entry.sha256) throw new Error(`Missing or invalid original backup: ${entry.path}`);
  return;
 }
 let content = current;
 for (const {old,new:replacement} of entry.replacements) {
  if (content.split(old).length !== 2) throw new Error(`Replacement count mismatch: ${entry.path}`);
  content = content.replace(old,() => replacement);
 }
 if (hash(content) !== entry.patchedSha256) throw new Error(`Patched hash mismatch: ${entry.path}`);
 if (existsSync(backup) && hash(readFileSync(backup)) !== entry.sha256) throw new Error(`Unknown backup: ${entry.path}`);
 return {target,backup,original:current,content};
}).filter(Boolean);
for (const change of changes) {
 if (change.backup && !existsSync(change.backup)) { mkdirSync(dirname(change.backup),{recursive:true});writeFileSync(change.backup,change.original,{flag:'wx'}); }
 writeFileSync(change.target,change.content);
 console.log(`${restore?'restored':'patched'} ${change.target}`);
}
console.log(`${changes.length} files changed; backups: ${backupRoot}`);
