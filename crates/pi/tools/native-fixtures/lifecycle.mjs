import childProcess from "node:child_process";
import { syncBuiltinESMExports } from "node:module";
import { installOwnership } from "./ownership.mjs";
installOwnership(childProcess);
syncBuiltinESMExports();
