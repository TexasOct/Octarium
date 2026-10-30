// Process-private, hash-guarded observation. Never writes the installed package.
import { registerHooks } from "node:module";
import {
  readFileSync,
  realpathSync,
  mkdirSync,
  lstatSync,
  openSync,
  writeFileSync,
  closeSync,
  linkSync,
  unlinkSync,
  constants,
} from "node:fs";
import { homedir } from "node:os";
import { createHash, randomUUID } from "node:crypto";
import { dirname, join, relative, isAbsolute } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import {
  hash,
  patchContent,
} from "./patch-pi-subagents-monitoring-current.mjs";

let manifest;
try {
  manifest = JSON.parse(
    readFileSync(
      new URL("./pi-subagents-monitoring-current.patch.json", import.meta.url),
      "utf8",
    ),
  );
} catch {
  throw new Error("MiniPi observation manifest could not be loaded.");
}
const observer = fileURLToPath(
  new URL("./pi-subagents-monitoring.mjs", import.meta.url),
);
const state = { version: 1, packages: new Map(), error: undefined };
globalThis[Symbol.for("minipi.subagents.preload.v1")] = state;
const assetNames = [
  "subagents_preload.mjs",
  "pi-subagents-monitoring.mjs",
  "patch-pi-subagents-monitoring-current.mjs",
  "pi-subagents-monitoring-current.patch.json",
];
let retainedPreload;
function durablePreload() {
  if (retainedPreload) return retainedPreload;
  const content = assetNames.map((name) => [
    name,
    readFileSync(new URL(name, import.meta.url)),
  ]);
  const digest = createHash("sha256");
  for (const [name, bytes] of content) digest.update(name).update(bytes);
  const base =
    process.env.MINIPI_SUBAGENTS_ASSET_ROOT ??
    join(homedir(), ".cache", "minipi", "subagent-observer");
  mkdirSync(base, { recursive: true, mode: 0o700 });
  const directory = join(realpathSync(base), digest.digest("hex"));
  try {
    mkdirSync(directory, { mode: 0o700 });
  } catch (error) {
    if (error.code !== "EEXIST") throw error;
  }
  const stat = lstatSync(directory);
  if (
    !stat.isDirectory() ||
    stat.isSymbolicLink() ||
    (stat.mode & 0o077) !== 0 ||
    (process.getuid && stat.uid !== process.getuid())
  )
    throw new Error("MiniPi observer cache is not private.");
  for (const [name, bytes] of content) {
    const file = join(directory, name);
    const temporary = join(directory, `.publish-${randomUUID()}`);
    let fd;
    try {
      fd = openSync(
        temporary,
        constants.O_WRONLY |
          constants.O_CREAT |
          constants.O_EXCL |
          constants.O_NOFOLLOW,
        0o600,
      );
      writeFileSync(fd, bytes);
      closeSync(fd);
      fd = undefined;
      // Concurrent runtimes may prepare the same address. Publish only complete
      // bytes, without ever overwriting a different existing asset.
      try {
        linkSync(temporary, file);
      } catch (error) {
        if (error.code !== "EEXIST") throw error;
      }
    } finally {
      if (fd !== undefined) closeSync(fd);
      try {
        unlinkSync(temporary);
      } catch (error) {
        if (error.code !== "ENOENT") throw error;
      }
    }
    const stat = lstatSync(file);
    if (
      !stat.isFile() ||
      stat.isSymbolicLink() ||
      (stat.mode & 0o077) !== 0 ||
      hash(readFileSync(file)) !== hash(bytes)
    )
      throw new Error("MiniPi observer cache bytes do not match.");
  }
  // Detached descendants can outlive the Desktop process. Content-addressed
  // assets are immutable and are not removed with the parent's bridge lease.
  retainedPreload = join(directory, "subagents_preload.mjs");
  return retainedPreload;
}
const roots = new Map();
const entries = new Map(manifest.files.map((entry) => [entry.path, entry]));

function packageFor(file) {
  let directory = dirname(file);
  const visited = [];
  while (directory !== dirname(directory)) {
    if (roots.has(directory)) {
      const root = roots.get(directory);
      for (const path of visited) roots.set(path, root);
      return root;
    }
    visited.push(directory);
    try {
      const pkg = JSON.parse(
        readFileSync(join(directory, "package.json"), "utf8"),
      );
      if (pkg.name === "pi-subagents") {
        const root = { directory, version: pkg.version, valid: false };
        roots.set(directory, root);
        for (const path of visited) roots.set(path, root);
        try {
          if (pkg.version !== manifest.version)
            throw new Error(
              `MiniPi observation does not support pi-subagents ${pkg.version}; execution remains unchanged.`,
            );
          if (hash(readFileSync(observer)) !== manifest.moduleSha256)
            throw new Error("MiniPi observer asset hash mismatch.");
          for (const entry of manifest.files) {
            const digest = hash(readFileSync(join(directory, entry.path)));
            if (![entry.sha256, entry.patchedSha256].includes(digest))
              throw new Error(
                `MiniPi observation rejected modified producer file: ${entry.path}`,
              );
          }
          root.valid = true;
        } catch (error) {
          state.error = error.message;
        }
        state.packages.set(directory, {
          version: pkg.version,
          enabled: root.valid,
        });
        return root;
      }
    } catch {
      /* Most ancestor directories have no manifest. */
    }
    directory = dirname(directory);
  }
  for (const path of visited) roots.set(path, undefined);
  return undefined;
}

registerHooks({
  resolve(specifier, context, next) {
    if (
      context.parentURL?.startsWith("file:") &&
      specifier.endsWith("minipi-monitoring.js")
    ) {
      const parent = fileURLToPath(context.parentURL);
      const root = packageFor(parent);
      if (root?.valid && entries.has(relative(root.directory, parent))) {
        return { url: pathToFileURL(observer).href, shortCircuit: true };
      }
    }
    return next(specifier, context);
  },
  load(url, context, next) {
    const loaded = next(url, context);
    if (!url.startsWith("file:")) return loaded;
    const file = fileURLToPath(url);
    const root = packageFor(file);
    if (!root?.valid) return loaded;
    const path = relative(root.directory, file);
    if (isAbsolute(path) || path.startsWith("..") || !entries.has(path))
      return loaded;
    // Recheck the exact bytes at use, not just at package discovery.
    const source = readFileSync(realpathSync(file), "utf8"),
      entry = entries.get(path);
    const digest = hash(source);
    if (![entry.sha256, entry.patchedSha256].includes(digest)) {
      state.error = `MiniPi producer changed during observation load: ${path}`;
      return loaded;
    }
    try {
      let transformed =
        digest === entry.patchedSha256 ? source : patchContent(path, source);
      if (
        path === "src/runs/background/async-execution.js" ||
        path === "bundle/chunk-UUP372DR.js"
      ) {
        // Only the runner loads this observer. Never leak it into every Node tool
        // through NODE_OPTIONS, and never point detached work at ephemeral assets.
        const anchor = "const args = binaryHost";
        if (transformed.split(anchor).length !== 2)
          throw new Error("MiniPi runner preload anchor changed.");
        transformed = transformed.replace(
          anchor,
          `preload.unshift('--import', ${JSON.stringify(durablePreload())});\n        ${anchor}`,
        );
      }
      return { ...loaded, format: "module", source: transformed };
    } catch (error) {
      // Observation setup failure must not break the producer's execution path.
      state.error = `MiniPi observation could not be prepared: ${error.message}`;
      return loaded;
    }
  },
});
