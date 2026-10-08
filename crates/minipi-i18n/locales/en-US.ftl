locale-system-default = System default
locale-english = English (United States)
locale-chinese = 简体中文
locale-tooltip = Choose language
locale-accessibility = Language
settings-save-failed = Could not save settings: { $reason }
settings-read-failed = Could not read settings: { $reason }
core-unavailable = Unavailable
core-read-failed = Could not read { $path }: { $reason }
core-save-failed = Could not save { $path }: { $reason }
count-queued-messages = { $count ->
    [one] 1 queued message
   *[other] { $count } queued messages
}
countdown-remaining = { $count ->
    [one] 1 second remaining
   *[other] { $count } seconds remaining
}
time-just-now = Just now
time-seconds-past = { $count ->
    [one] 1 second ago
   *[other] { $count } seconds ago
}
time-seconds-future = { $count ->
    [one] In 1 second
   *[other] In { $count } seconds
}
time-minutes-past = { $count ->
    [one] 1 minute ago
   *[other] { $count } minutes ago
}
time-minutes-future = { $count ->
    [one] In 1 minute
   *[other] In { $count } minutes
}
time-hours-past = { $count ->
    [one] 1 hour ago
   *[other] { $count } hours ago
}
time-hours-future = { $count ->
    [one] In 1 hour
   *[other] In { $count } hours
}
time-days-past = { $count ->
    [one] 1 day ago
   *[other] { $count } days ago
}
time-days-future = { $count ->
    [one] In 1 day
   *[other] In { $count } days
}
time-absolute = { $value }
time-absolute-utc = { $value } (UTC)
time-unavailable = Date unavailable
size-bytes = { $value } B
size-kib = { $value } KiB
size-mib = { $value } MiB
size-gib = { $value } GiB
app-session-name-placeholder = Session name
app-project-name-placeholder = Project name
app-project-description-placeholder = Project description
session-composer-placeholder = Message Pi or queue guidance
session-extension-response-placeholder = Your response
session-command-disconnected = This tab has no command path yet; the draft is kept
session-command-refused = Pi did not accept the command; the draft is kept
session-extension-stale = A newer extension request arrived; the earlier reply was not sent
session-extension-disconnected = This tab has no extension reply path yet; the text is kept
session-extension-refused = Pi did not accept the extension reply; the text is kept
session-stop-disconnected = Stop is not connected yet
session-end-disconnected = End is not connected yet
session-runtime-crash-notice = The session runtime crashed: { $reason }
session-runtime-idle = idle
session-runtime-starting = starting
session-runtime-ready = ready
session-runtime-running = running
session-runtime-waiting = waiting
session-runtime-retrying = retrying
session-runtime-compacting = compacting
session-runtime-stopping = stopping
session-runtime-crashed = crashed
session-phase-queued = queued
session-phase-streaming = streaming
session-phase-retrying = retrying
session-phase-compacting = compacting
session-phase-waiting = waiting for input
session-phase-failed = failed
session-phase-aborted = aborted
session-activity-queued = queued
session-activity-running = running
session-activity-waiting = waiting
session-activity-done = done
session-activity-failed = failed
session-activity-cancelled = cancelled
session-activity-interrupted = interrupted
session-kind-tool = Tool
session-kind-background-task = Background task
session-kind-subagent = Subagent
session-kind-retry = Retry
session-kind-compaction = Compaction
session-kind-bash = Bash
session-role-system = System
session-role-user = You
session-role-assistant = Pi
session-role-tool-result = Tool result
session-role-bash = Bash
session-role-branch-summary = Branch summary
session-role-compaction-summary = Compaction summary
session-notification-info = Info
session-notification-warning = Warning
session-notification-error = Error
session-activity-identity = { $kind } | { $id }
session-structured-details-for = Structured details for { $id }
session-structured-details = Structured details
session-activity = Session activity
session-no-active-tools = No active tools or queued messages.
session-queue-summary = { $steer } steer, { $followup } follow-up
session-mode-prompt = Prompt
session-mode-steer = Steering queue
session-mode-follow-up = Follow-up queue
session-model-unavailable = Model not reported
session-steer = Steer
session-follow-up = Follow-up
session-message-pi = Message Pi
session-thinking-off = Off
session-thinking-minimal = Minimal
session-thinking-low = Low
session-thinking-medium = Medium
session-thinking-high = High
session-thinking-xhigh = Extra high
session-thinking-max = Max
session-thinking-unknown = Unknown thinking level
session-thinking-level = Thinking: { $level }
session-stop = Stop
session-stop-accessibility = Stop active work
session-end = End
session-end-accessibility = End this session
session-send = Send
session-send-accessibility = Send prompt
session-confirm = Confirm
session-decline = Decline
session-submit = Submit
session-cancel = Cancel
session-extension-response = Extension response
session-extension-editor-response = Extension editor response
session-extension-widgets = Extension widgets
session-extension-select = Select
session-extension-confirm = Confirm
session-extension-input = Input
session-extension-editor = Editor
session-extension-expires = Expires in { $count } s.
session-extension-request = Extension request
session-extension-method-request = { $method } extension request
session-extension-title = { $method }: { $title }
session-extension-belongs = This request belongs to this session.
session-extension-belongs-expires = This request belongs to this session. { $expiry }
session-unread-activity = unread activity
session-conversation = Session conversation
session-jump-latest = Jump to latest
session-suspended = Conversation suspended while this tab is inactive
session-timeline-row = Timeline row { $number }
session-no-conversation = No conversation yet
session-thinking = Thinking
session-input = Input
session-output = Output
session-tool-title = Tool: { $name }
session-image-type = Image ({ $type })
session-image-unknown-type = Image (unknown type)
session-unknown-content-block = Unknown content block
session-empty-message = Empty message
session-message-error = error
session-expand-record = Expand full output
session-collapse-record = Collapse full output
session-notification-unknown = Notification ({ $level })
session-diagnostic = Diagnostic
session-raw-record = Raw record
session-message-role-system = System
session-message-role-user = You
session-message-role-assistant = Pi
session-message-role-tool-result = Tool result
session-message-role-bash = Bash
session-message-role-branch-summary = Branch summary
session-message-role-compaction-summary = Compaction summary
session-navigator = Sessions
session-appearance = Appearance
session-new = New session
session-archive-busy = Wait for the session to settle or abort it before archiving
session-archive-failed = Could not archive session
session-archived = Archived
session-archive-age-now = now
session-archive-age-minutes = { $count }m
session-archive-age-hours = { $count }h
session-archive-age-days = { $count }d
shell-workspace-heading = WORKSPACE
shell-hide-files = Hide files
shell-show-files = Show files
shell-refresh-files = Refresh files
shell-select-workspace-prompt = Select or add a workspace to begin
shell-workspace-unavailable = Workspace is unavailable
shell-empty-center = Nothing open in this workspace
shell-empty-center-hint = Open an existing session from the left navigator.
shell-create-session = Create session
navigator-projects = Projects
navigator-empty-projects = Add a project folder to begin
navigator-no-workspace = No workspace selected
navigator-add-project = Add project
navigator-new-workspace = New workspace
navigator-project-options = Project options
navigator-workspace-options = Workspace options
navigator-rename = Rename
navigator-save = Save
navigator-cancel = Cancel
navigator-retry = Retry
navigator-rename-failed = Could not save the name: { $reason }. Check the name or try again.
navigator-rename-duplicate = A workspace with that name already exists in this project. Choose another name.
navigator-rename-invalid = Enter a name between 1 and 256 bytes without control characters.
navigator-remove-project = Remove project
navigator-remove-project-confirm = Remove { $project } and its workspaces from this app? Project files and Pi sessions stay on disk.
navigator-remove-workspace = Remove workspace
notice-metadata-recovered = Metadata recovered
notice-dismiss = Dismiss
notice-pi-needs-input = Pi needs input
notice-input-needed = Input needed
notice-background-session-needs-input = Background session needs input: { $title }
notice-open = Open
notice-stop-active-work-and-close = Stop active work and close { $name }?
notice-stop-and-close = Stop and Close
notice-cancel = Cancel
appearance-heading = APPEARANCE
appearance-color-heading = COLOR
appearance-light = Light
appearance-dark = Dark
appearance-system = System
appearance-mode-accessibility = { $name } appearance
appearance-theme-preset-accessibility = { $name } theme preset
theme-preset-teal = Teal
theme-preset-cyan = Cyan
theme-preset-blue = Blue
theme-preset-indigo = Indigo
theme-preset-violet = Violet
theme-preset-rose = Rose
theme-preset-amber = Amber
theme-preset-green = Green
file-draft = Draft
file-empty-folder = Empty folder
file-loading = Loading
file-folder-not-loaded = Folder not loaded
file-loading-folder = Loading folder
file-unsupported-filename = Unsupported filename
file-unsupported-filenames = Unsupported filenames ({ $count })
file-filename-not-utf8 = Filename is not UTF-8
file-symbolic-link = Symbolic link
file-folder = Folder
file-open-file = Open file
file-access-denied = Access denied
file-not-found = File not found
file-folder-not-found = Folder not found
file-folder-unreadable = { $reason }
file-cannot-open = Cannot open { $path }: { $reason }
file-operation-failed = File operation failed: { $reason }
file-action-failed = File action failed: { $reason }
file-save = Save file
file-close = Close file
workspace-close-tab = Close tab
file-status-saved = Saved
file-status-dirty = Unsaved changes
file-status-saving = Saving
file-status-conflict = Changed on disk
file-status-deleted = File deleted
file-status-unsupported = Unsupported file
file-status-failed = Operation failed
file-close-prompt = Save changes before closing?
file-conflict-prompt = File changed on disk
file-deleted-prompt = Source file was deleted
file-waiting-for-write = Finishing write before closing
file-save-action = Save
file-discard = Discard
file-cancel = Cancel
file-reload = Reload
file-overwrite = Overwrite
file-discard-and-close = Discard and close
file-recreate = Recreate
workspace-wait-for-close = Wait for the outgoing workspace to finish closing
workspace-finish-or-cancel-first = Finish or cancel this workspace switch first
workspace-unregistered = That workspace is no longer registered
workspace-missing-project = The selected workspace has no registered project
workspace-ready-to-switch = Workspace ready. Resolve { $files } file decision(s) and close { $sessions } session(s) in the current workspace, then confirm. Cancel keeps it mounted.
workspace-unavailable-reason = Workspace is unavailable: { $reason }
workspace-panel-unavailable = Unavailable: { $panel }
session-model-select = Choose model: { $model }
session-model-search = Search provider, model ID or name
session-models-empty = Pi has no available models.
session-models-no-match = No matching models.
session-thinking-select = Choose thinking level: { $level }
session-thinking-unavailable = Thinking unavailable
session-thinking-unsupported = This model does not support adjustable thinking.
session-settings-loading = Loading Pi settings…
session-settings-changing = Changing Pi settings…
session-settings-synchronizing = Confirming Pi settings…
session-settings-retry = Retry
session-settings-read-failed = Could not load Pi settings.
session-settings-rejected = Pi rejected the setting change.
session-settings-sync-failed = Pi accepted the change, but its settings could not be confirmed. Retry checks the current state.
session-settings-unknown-outcome = Pi did not confirm the request. Retry checks the current state without repeating the change.
session-settings-busy = Wait until the session settles to change settings.
session-settings-last-known = Last known Pi settings
app-new-session-name = New session
