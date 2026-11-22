# Native supervisor request fixture

Captured from installed `pi-subagents` 0.88.1 `createNativeSupervisorChannel`
(`src/intercom/native-supervisor-channel.js`, sendMessage at line 843) on
2026-11-15. The unmodified producer consumed a private temporary request file;
its actual `sendMessage` payload is retained here, with a fixture-owned Pi
`custom_message` history wrapper (id/parentId/timestamp). No SDK/plugin edits,
provider calls or real supervisor reply were made. The live test adds the SDK
`role: "custom"` wrapper and dispatches message_end through the production codec.

The long bilingual body, JSON, paths, literal control-looking text and whitespace
are intentional. Content and requestBody are exact Copy sources. Details JSON
is serialized from the preserved JSON Value; original transport JSON whitespace
is not available. Producer does not send progress_update into the parent UI
(expectsReply=false is a compatibility/schema control, not a captured event).
