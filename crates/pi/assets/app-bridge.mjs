import liveness from "./liveness.mjs";
import subagents from "./subagents_bridge.mjs";

// MiniPi passes this file explicitly to Pi; no ambient extension discovery.
export default function appBridge(pi) {
  liveness(pi);
  subagents(pi);
}
