// Run with the absolute installed session-manager.js path and an external evidence directory.
import { readFile, writeFile, mkdir } from 'node:fs/promises';
import { dirname, join, resolve } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import assert from 'node:assert/strict';
const { SessionManager } = await import(pathToFileURL(resolve(process.argv[2])).href);
const root = resolve(process.argv[3]);
await mkdir(root, { recursive: true });
const fixtures = JSON.parse(await readFile(join(dirname(fileURLToPath(import.meta.url)), '../fixtures/pi-session-titles.json'), 'utf8'));
const original = new Map();
for (const fixture of fixtures) {
  const entries = [{ type: 'session', version: 3, id: fixture.id, cwd: root, timestamp: '2025-01-01T00:00:00Z' }];
  let index = 0;
  for (const message of fixture.messages) entries.push({ type: 'message', id: `m${index++}`, parentId: null, timestamp: '2025-01-01T00:00:00Z', message });
  for (const name of fixture.names ?? []) entries.push({ type: 'session_info', id: `n${index++}`, parentId: null, timestamp: '2025-01-01T00:00:00Z', ...(name === null ? {} : { name }) });
  const path = join(root, `${fixture.id}.jsonl`);
  const bytes = entries.map(e => JSON.stringify(e)).join('\n') + '\n';
  original.set(path, bytes);
  await writeFile(path, bytes);
}
const listed = await SessionManager.list(root, root);
const all = await SessionManager.listAll(root);
for (const result of [listed, all]) {
  assert.equal(result.length, fixtures.length);
  for (const fixture of fixtures) {
    const info = result.find(s => s.id === fixture.id);
    assert.equal(info.firstMessage, fixture.firstMessage, fixture.id);
    assert.equal(info.name, fixture.name, fixture.id);
    const display = (info.name ?? info.firstMessage).replace(/[\x00-\x1f\x7f]/g, ' ').trim();
    assert.equal(display, fixture.display ?? '(no messages)', fixture.id);
  }
}
for (const [path, bytes] of original) assert.equal(await readFile(path, 'utf8'), bytes);
console.log(JSON.stringify({ fixtureCount: fixtures.length, list: 'passed', listAll: 'passed', unchangedFiles: original.size, results: listed.map(({ id, name, firstMessage }) => ({ id, name, firstMessage })) }, null, 2));
