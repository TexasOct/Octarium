// Test-only host discovery follows offline-settings.mjs; never constructs a session.
import fs from 'node:fs';
import path from 'node:path';
import os from 'node:os';
import { createRequire, registerHooks } from 'node:module';
import { pathToFileURL } from 'node:url';

function packageRoot(input) {
  let directory = fs.statSync(input).isDirectory()
    ? input
    : path.dirname(fs.realpathSync(input));
  for (;;) {
    const manifest = path.join(directory, "package.json");
    if (fs.existsSync(manifest)) {
      const pkg = JSON.parse(fs.readFileSync(manifest, "utf8"));
      if (pkg.name === "@earendil-works/pi-coding-agent") return directory;
    }
    const parent = path.dirname(directory);
    if (parent === directory) break;
    directory = parent;
  }
  throw new Error(
    "Cannot locate installed Pi SDK; set MINIPI_PI_SDK_PATH to its package directory",
  );
}

function managedPackageRoot(install) {
  const version = fs
    .readFileSync(path.join(install, "current-version"), "utf8")
    .replace(/\r?\n$/, "");
  if (
    !/^[A-Za-z0-9._+-]+$/.test(version) ||
    version === "." ||
    version === ".."
  ) {
    throw new Error("Invalid managed Pi current-version");
  }
  return packageRoot(
    path.join(
      install,
      "releases",
      version,
      "node_modules",
      "@earendil-works/pi-coding-agent",
    ),
  );
}

function executablePackageRoot(binary) {
  try {
    return packageRoot(binary);
  } catch {}
  const executable = fs.realpathSync(binary);
  return managedPackageRoot(
    path.resolve(path.dirname(executable), "../install"),
  );
}

function resolveSdk() {
  if (process.env.MINIPI_PI_SDK_PATH)
    return packageRoot(process.env.MINIPI_PI_SDK_PATH);
  if (process.env.PI_PACKAGE_DIR)
    return packageRoot(process.env.PI_PACKAGE_DIR);
  if (process.env.MINIPI_PI_PATH) {
    try {
      return executablePackageRoot(process.env.MINIPI_PI_PATH);
    } catch (error) {
      if (process.argv[1] === "--runtime") throw error;
    }
  }
  for (const directory of (process.env.PATH ?? "").split(path.delimiter)) {
    const binary = path.join(
      directory,
      process.platform === "win32" ? "pi.cmd" : "pi",
    );
    if (!fs.existsSync(binary)) continue;
    try {
      return executablePackageRoot(binary);
    } catch {}
  }
  if (process.env.PI_MANAGED_INSTALL_ROOT) {
    try {
      return managedPackageRoot(process.env.PI_MANAGED_INSTALL_ROOT);
    } catch {}
  }
  const require = createRequire(path.join(process.cwd(), "minipi-offline.cjs"));
  try {
    return packageRoot(require.resolve("@earendil-works/pi-coding-agent"));
  } catch {}
  try {
    return managedPackageRoot(path.join(os.homedir(), ".pi/agent/install"));
  } catch {}
  throw new Error(
    "Pi SDK is unavailable; set MINIPI_PI_SDK_PATH to its installed package directory",
  );
}

// Mirror the installed Pi extension loader's built-Node aliases. Resolve with
// ESM import conditions from the selected host, never the plugin's stale siblings.
export function registerHostSdk() {
  const root = resolveSdk();
  const parentURL = pathToFileURL(path.join(root, 'dist/index.js')).href;
  return registerHooks({resolve(specifier, context, next) {
    if (!specifier.startsWith('@earendil-works/')) return next(specifier, context);
    if (specifier === '@earendil-works/pi-coding-agent')
      return {url: parentURL, shortCircuit: true};
    const target = specifier === '@earendil-works/pi-ai'
      ? '@earendil-works/pi-ai/compat' : specifier;
    return next(target, {...context, parentURL});
  }});
}
