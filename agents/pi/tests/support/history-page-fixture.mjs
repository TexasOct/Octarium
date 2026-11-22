// Explicit, offline native-format acceptance. Never opens an existing session.
// Usage: node history-page-fixture.mjs ABS/session-manager.js NEW_EMPTY_ROOT
import assert from 'node:assert/strict';
import { mkdir, readdir, readFile, writeFile } from 'node:fs/promises';
import { resolve, join } from 'node:path';
import { pathToFileURL } from 'node:url';
const root = resolve(process.argv[3]);
await mkdir(root, { recursive: true });
assert.deepEqual(await readdir(root), [], 'fixture root must be empty');
const { SessionManager } = await import(pathToFileURL(resolve(process.argv[2])).href);
const session = SessionManager.create(root, join(root, 'sessions'));
const first = session.appendMessage({ role: 'user', content: 'root 🦀', timestamp: 1 });
for (let i = 0; i < 1000; i++) {
  session.appendMessage({ role: 'user', content: `fixture ${i} 中文\n${'x'.repeat(i % 512)}`, timestamp: i + 2 });
}
session.branch(first);
session.appendMessage({ role: 'user', content: 'active branch', timestamp: 1002 });
const file = session.getSessionFile();
const bytes = await readFile(file);
const records = bytes.toString('utf8').trimEnd().split('\n').map(line => JSON.parse(line));
assert.equal(records[0].type, 'session');
assert.deepEqual(records.slice(1), session.getEntries());
assert.equal(records.at(-1).parentId, first);
await writeFile(join(root, 'fixture.json'), JSON.stringify({ file, workspace: root, session: records[0].id, entries: session.getEntries() }));
assert.deepEqual(await readFile(file), bytes);
console.log(JSON.stringify({ records: records.length - 1, bytes: bytes.length, fixture: join(root, 'fixture.json') }));
