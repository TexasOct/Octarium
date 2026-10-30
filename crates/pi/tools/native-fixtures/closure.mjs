// Read-only package/source inventory. Does not import the SUT or start sessions.
import { readFileSync, readdirSync, realpathSync, existsSync, statSync, writeFileSync } from "node:fs";
import { join, dirname, resolve } from "node:path";
import { createHash } from "node:crypto";
import { fileURLToPath } from "node:url";
export const sdkRoot = "/Users/texas/.pi/agent/install/releases/1.3.0/node_modules/@earendil-works/pi-coding-agent";
export const producerRoot = "/tmp/minipi-b5-37-dispatch-20261020/F-native-recovery/package";
const peers = new Set(["@earendil-works/pi-coding-agent", "@earendil-works/pi-ai", "@earendil-works/pi-agent-core", "@earendil-works/pi-tui"]);
const installedProducer = "/Users/texas/.pi/agent/npm/node_modules/pi-subagents";
export const hash = bytes => createHash("sha256").update(bytes).digest("hex");
function readManifest(file) {
  try {
    return JSON.parse(readFileSync(file, "utf8"));
  } catch (cause) {
    throw new Error(`Cannot read package manifest: ${file}`, { cause });
  }
}
export function packageRoot(name, from) {
  // Locate the package directory without choosing require-only export conditions
  // for an ESM-only package. Manifest export maps do not hide its own disk path.
  let current = realpathSync(from);
  const self = join(current, "package.json");
  if (existsSync(self) && readManifest(self).name === name) return current;
  for (;;) {
    const candidate = join(current, "node_modules", name);
    const path = join(candidate, "package.json");
    if (existsSync(path) && readManifest(path).name === name) return realpathSync(candidate);
    const parent = dirname(current); if (parent === current) throw new Error(`cannot resolve ${name}`);
    current = parent;
  }
}
export function files(root) {
  const result = [];
  function walk(directory) {
    for (const entry of readdirSync(directory, { withFileTypes: true }).sort((a,b) => a.name.localeCompare(b.name))) {
      if (["node_modules", ".git"].includes(entry.name)) continue;
      const path = join(directory, entry.name);
      if (entry.isDirectory()) walk(path);
      else if (statSync(path).isFile()) {
        const bytes = readFileSync(path);
        result.push({ path: realpathSync(path), bytes: bytes.length, sha256: hash(bytes) });
      }
    }
  }
  walk(root); return result;
}
export function inventory() {
  const queue = [producerRoot, sdkRoot], packages = [], seen = new Set(), missing = [], direct = {};
  while (queue.length) {
    const root = realpathSync(queue.shift()); if (seen.has(root)) continue; seen.add(root);
    const manifest = readManifest(join(root, "package.json"));
    const dependencies = { ...manifest.dependencies, ...manifest.optionalDependencies, ...manifest.peerDependencies };
    const edges = {};
    for (const name of Object.keys(dependencies).sort()) {
      const optional = name in (manifest.optionalDependencies ?? {}) || manifest.peerDependenciesMeta?.[name]?.optional;
      try {
        // The reviewed offline overlay replaces the recovered package's old
        // 0.84.2 SDK peers with the actual installed host release, not globals.
        const target = root === realpathSync(producerRoot) && peers.has(name)
          ? packageRoot(name, sdkRoot) : packageRoot(name, root === realpathSync(producerRoot) ? installedProducer : root);
        const version = readManifest(join(target, "package.json")).version;
        if (/^\d+\.\d+\.\d+$/.test(dependencies[name]) && version !== dependencies[name]) {
          throw new Error(`exact dependency ${name}@${dependencies[name]} resolves to ${version}`);
        }
        edges[name] = target; queue.push(target);
        if (root === realpathSync(producerRoot)) direct[name] = target;
      } catch (error) { missing.push({ from: root, name, optional: Boolean(optional), reason: error.message }); }
    }
    const sources = files(root);
    packages.push({ root, name: manifest.name, version: manifest.version, dependencies: edges,
      digest: hash(JSON.stringify(sources)), sources });
  }
  return { version: 1, sdkRoot: realpathSync(sdkRoot), producerRoot: realpathSync(producerRoot),
    direct, packages, missing, harnessSources: files(dirname(fileURLToPath(import.meta.url))),
    appSources: ["subagents_bridge.mjs", "liveness.mjs"].map(name=>{
      const path=realpathSync(join(dirname(fileURLToPath(import.meta.url)), "../../assets", name));
      const bytes=readFileSync(path); return {path,bytes:bytes.length,sha256:hash(bytes)};
    }) };
}
if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const result = inventory(); writeFileSync(process.argv[2], JSON.stringify(result, null, 2), { flag: "wx" });
  console.log(JSON.stringify({ packages: result.packages.length, files: result.packages.reduce((n,p)=>n+p.sources.length,0),
    missing: result.missing, inventorySha256: hash(readFileSync(process.argv[2])) }));
}
