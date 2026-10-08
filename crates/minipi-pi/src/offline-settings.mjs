// Embedded in the Rust binary. Imports the installed SDK without constructing a session.
import fs from "node:fs";
import path from "node:path";
import os from "node:os";
import { createRequire } from "node:module";
import { pathToFileURL } from "node:url";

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
    } catch {}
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

function snapshot(file) {
  try {
    return JSON.parse(fs.readFileSync(file, "utf8").replace(/^\uFEFF/, ""));
  } catch (error) {
    if (error.code === "ENOENT") return {};
    throw error;
  }
}

function checkSettingsErrors(manager, settingsPaths) {
  const errors = manager.drainErrors();
  if (errors.length) {
    throw new Error(
      errors
        .map(
          ({ scope, path: file, error }) =>
            `Could not read Pi ${scope} settings (${file ?? settingsPaths[scope]}): ${error.message}`,
        )
        .join("\n"),
    );
  }
}

try {
  // A catalog read has no reason to contact a provider, including OAuth refresh.
  globalThis.fetch = async () => {
    throw new Error("Network requests are disabled for session-free settings");
  };
  const root = resolveSdk();
  const load = (relative) =>
    import(pathToFileURL(path.join(root, relative)).href);
  if (process.argv[1] === "--history") {
    const records = fs
      .readFileSync(process.argv[2], "utf8")
      .trim()
      .split("\n")
      .filter((line) => line.trim())
      .map((line) => JSON.parse(line));
    if (records[0]?.type !== "session" || records[0]?.id !== process.argv[3]) {
      throw new Error("Pi session header identity mismatch");
    }
    const { migrateSessionEntries } = await load(
      "dist/core/session-manager.js",
    );
    migrateSessionEntries(records);
    process.stdout.write(JSON.stringify({ entries: records.slice(1) }));
    process.exit(0);
  }
  const { ModelRuntime } = await load("dist/core/model-runtime.js");
  const { SettingsManager } = await load("dist/core/settings-manager.js");
  const { AuthStorage } = await load("dist/core/auth-storage.js");
  const { InMemoryCodingAgentModelsStore } = await load(
    "dist/core/models-store.js",
  );
  const { findInitialModel } = await load("dist/core/model-resolver.js");
  const { resolveProjectTrusted } = await load("dist/core/project-trust.js");
  const { canonicalizePath, resolvePath } = await load("dist/utils/paths.js");
  const { getAgentDir } = await load("dist/config.js");
  const require = createRequire(path.join(root, "package.json"));
  const ai = require.resolve
    .paths("@earendil-works/pi-ai")
    .map((directory) => path.join(directory, "@earendil-works/pi-ai"))
    .find((directory) => fs.existsSync(path.join(directory, "package.json")));
  if (!ai) throw new Error("The installed Pi SDK has no pi-ai dependency");
  const { getSupportedThinkingLevels, clampThinkingLevel } = await import(
    pathToFileURL(path.join(ai, "dist/models.js")).href
  );
  const agent = getAgentDir();
  const settingsPaths = {
    global: path.join(agent, "settings.json"),
    project: path.join(process.cwd(), ".pi/settings.json"),
  };
  const manager = SettingsManager.fromStorage(
    {
      withLock(scope, fn) {
        let current;
        try {
          current = fs.readFileSync(settingsPaths[scope], "utf8");
        } catch (error) {
          if (error.code !== "ENOENT") throw error;
        }
        if (fn(current) !== undefined)
          throw new Error("Session-free settings storage is read-only");
      },
    },
    { projectTrusted: false },
  );
  checkSettingsErrors(manager, settingsPaths);
  // ProjectTrustStore.get takes a file lock. Supply the same nearest-ancestor
  // lookup from a read-only snapshot to the SDK's noninteractive resolver.
  const projectTrusted = await resolveProjectTrusted({
    cwd: process.cwd(),
    defaultProjectTrust: manager.getDefaultProjectTrust(),
    projectTrustContext: { hasUI: false },
    trustStore: {
      get(cwd) {
        const file = path.join(agent, "trust.json");
        const trust = snapshot(file);
        if (
          typeof trust !== "object" ||
          trust === null ||
          Array.isArray(trust) ||
          Object.values(trust).some(
            (value) => value !== true && value !== false && value !== null,
          )
        ) {
          throw new Error(`Invalid Pi trust store (${file})`);
        }
        let directory = canonicalizePath(resolvePath(cwd));
        for (;;) {
          if (trust[directory] === true || trust[directory] === false)
            return trust[directory];
          const parent = path.dirname(directory);
          if (parent === directory) return null;
          directory = parent;
        }
      },
    },
  });
  manager.setProjectTrusted(projectTrusted);
  checkSettingsErrors(manager, settingsPaths);
  const settings = manager.getSettings();
  const credentials = AuthStorage.inMemory(
    snapshot(path.join(agent, "auth.json")),
  );
  const modelsStore = new InMemoryCodingAgentModelsStore();
  for (const [provider, entry] of Object.entries(
    snapshot(path.join(agent, "models-store.json")),
  )) {
    await modelsStore.write(provider, entry);
  }
  const runtime = await ModelRuntime.create({
    credentials,
    modelsStore,
    modelsPath: path.join(agent, "models.json"),
    allowModelNetwork: false,
  });
  if (runtime.getError()) throw new Error(runtime.getError());
  const initial = await findInitialModel({
    scopedModels: [],
    isContinuing: false,
    defaultProvider: settings.defaultProvider,
    defaultModelId: settings.defaultModel,
    defaultThinkingLevel: settings.defaultThinkingLevel,
    modelThinkingLevels: settings.modelThinkingLevels,
    modelRuntime: runtime,
  });
  const models = [...runtime.getAvailableSnapshot()];
  const identity = (model) =>
    model ? { provider: model.provider, modelId: model.id } : null;
  const capabilities = runtime
    .getModels()
    .map((model) => ({
      model: identity(model),
      levels: getSupportedThinkingLevels(model),
      isVirtual: model.api === "pi-virtual",
      continuationThinking: clampThinkingLevel(
        model,
        settings.defaultThinkingLevel ?? "medium",
      ),
      defaultThinking: clampThinkingLevel(
        model,
        settings.modelThinkingLevels?.[`${model.provider}/${model.id}`] ??
          settings.defaultThinkingLevel ??
          "medium",
      ),
    }));
  // Only display-safe fields cross the boundary; credentials/base URLs/headers stay in Node.
  process.stdout.write(
    JSON.stringify({
      models: models.map(({ provider, id, name, reasoning }) => ({
        provider,
        id,
        name,
        reasoning,
      })),
      capabilities,
      default: {
        model: identity(initial.model),
        thinking: initial.model
          ? clampThinkingLevel(initial.model, initial.thinkingLevel)
          : null,
      },
    }),
  );
} catch (error) {
  process.stderr.write(String(error?.message ?? error));
  process.exitCode = 1;
}
