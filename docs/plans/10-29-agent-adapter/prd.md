# Agent adapter: one flow, several agents

## Problem

The product's agent interaction flow is written against Pi: backend decodes Pi
JSONL, builds Pi command payloads and reads Pi session directories. Supporting a
second agent today would mean a second copy of that flow. At the same time the
flow itself — start, prompt, stream, stop, browse history — is not Pi-specific.

## Goal

Express the flow once in agent-neutral terms and let each agent be an
implementation behind it, without weakening what Pi can do.

## Scope

In scope:

- one contract crate (`octarium-agent-protocol`) for identities, capabilities, intents,
  events, refusals and the three runtime ports;
- Pi as the first implementation, capability-honest;
- backend and UI consuming the contract, never an implementation crate;
- recording implementation evidence and leaving future protocol choices unverified.

Out of scope for this effort:

- implementing a second adapter (ACP or native);
- an async variant of the ports (see `design.md`, rejected for now);
- approvals request/reply types (capability bit only);
- session-model discrimination for turn-scoped CLIs (deferred until a real
  adapter needs it).

## Success criteria

1. `backend` and `ui-*` normal/build graphs contain no dependency on `octarium-pi`;
   an architecture test enforces it. Explicit dev adapter fixtures are allowed.
2. Pi's observable behaviour is unchanged: the existing contract suites
   (queue control, first prompt, extension replies, saved opening, subagent
   observation) preserve their substantive behavior assertions. Fixture-only entrance
   changes and newly corrected refusals get explicit regression coverage.
3. Backend/UI production compile against the neutral contract; a non-Pi fake
   proves real Owner/scoped-runtime opening, prompt, stop and release. Desktop
   alone selects Pi.
4. Capability declarations describe implemented features/ports. Unsupported
   intents/optional ports refuse explicitly; static subagent support never
   bypasses fresh per-session discovery.

## Non-goals

Speed of the port, new agent features, or changing any user-visible Pi behaviour.
