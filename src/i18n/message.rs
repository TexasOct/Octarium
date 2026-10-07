//! Typed application copy and owned arguments, evaluated only at presentation.

macro_rules! messages {
    ($($variant:ident => $key:literal),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum MessageId { $($variant),+ }
        impl MessageId {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub const fn key(self) -> &'static str {
                match self { $(Self::$variant => $key),+ }
            }
        }
    };
}

messages! {
    LocaleSystemDefault => "locale-system-default",
    LocaleEnglish => "locale-english",
    LocaleChinese => "locale-chinese",
    LocaleTooltip => "locale-tooltip",
    LocaleAccessibility => "locale-accessibility",
    SettingsSaveFailed => "settings-save-failed",
    SettingsReadFailed => "settings-read-failed",
    CoreUnavailable => "core-unavailable",
    CoreReadFailed => "core-read-failed",
    CoreSaveFailed => "core-save-failed",
    CountQueuedMessages => "count-queued-messages",
    CountdownRemaining => "countdown-remaining",
    TimeJustNow => "time-just-now",
    TimeSecondsPast => "time-seconds-past",
    TimeSecondsFuture => "time-seconds-future",
    TimeMinutesPast => "time-minutes-past",
    TimeMinutesFuture => "time-minutes-future",
    TimeHoursPast => "time-hours-past",
    TimeHoursFuture => "time-hours-future",
    TimeDaysPast => "time-days-past",
    TimeDaysFuture => "time-days-future",
    TimeAbsolute => "time-absolute",
    TimeAbsoluteUtc => "time-absolute-utc",
    TimeUnavailable => "time-unavailable",
    SizeBytes => "size-bytes",
    SizeKib => "size-kib",
    SizeMib => "size-mib",
    SizeGib => "size-gib",
    AppSessionNamePlaceholder => "app-session-name-placeholder",
    AppNewSessionName => "app-new-session-name",
    AppProjectNamePlaceholder => "app-project-name-placeholder",
    AppProjectDescriptionPlaceholder => "app-project-description-placeholder",
    SessionComposerPlaceholder => "session-composer-placeholder",
    SessionExtensionResponsePlaceholder => "session-extension-response-placeholder",
    SessionCommandDisconnected => "session-command-disconnected",
    SessionCommandRefused => "session-command-refused",
    SessionExtensionStale => "session-extension-stale",
    SessionExtensionDisconnected => "session-extension-disconnected",
    SessionExtensionRefused => "session-extension-refused",
    SessionStopDisconnected => "session-stop-disconnected",
    SessionEndDisconnected => "session-end-disconnected",
    SessionRuntimeCrashNotice => "session-runtime-crash-notice",
    SessionRuntimeIdle => "session-runtime-idle",
    SessionRuntimeStarting => "session-runtime-starting",
    SessionRuntimeReady => "session-runtime-ready",
    SessionRuntimeRunning => "session-runtime-running",
    SessionRuntimeWaiting => "session-runtime-waiting",
    SessionRuntimeRetrying => "session-runtime-retrying",
    SessionRuntimeCompacting => "session-runtime-compacting",
    SessionRuntimeStopping => "session-runtime-stopping",
    SessionRuntimeCrashed => "session-runtime-crashed",
    SessionPhaseQueued => "session-phase-queued",
    SessionPhaseStreaming => "session-phase-streaming",
    SessionPhaseRetrying => "session-phase-retrying",
    SessionPhaseCompacting => "session-phase-compacting",
    SessionPhaseWaiting => "session-phase-waiting",
    SessionPhaseFailed => "session-phase-failed",
    SessionPhaseAborted => "session-phase-aborted",
    SessionActivityQueued => "session-activity-queued",
    SessionActivityRunning => "session-activity-running",
    SessionActivityWaiting => "session-activity-waiting",
    SessionActivityDone => "session-activity-done",
    SessionActivityFailed => "session-activity-failed",
    SessionActivityCancelled => "session-activity-cancelled",
    SessionActivityInterrupted => "session-activity-interrupted",
    SessionKindTool => "session-kind-tool",
    SessionKindBackgroundTask => "session-kind-background-task",
    SessionKindSubagent => "session-kind-subagent",
    SessionKindRetry => "session-kind-retry",
    SessionKindCompaction => "session-kind-compaction",
    SessionKindBash => "session-kind-bash",
    SessionRoleSystem => "session-role-system",
    SessionRoleUser => "session-role-user",
    SessionRoleAssistant => "session-role-assistant",
    SessionRoleToolResult => "session-role-tool-result",
    SessionRoleBash => "session-role-bash",
    SessionRoleBranchSummary => "session-role-branch-summary",
    SessionRoleCompactionSummary => "session-role-compaction-summary",
    SessionNotificationInfo => "session-notification-info",
    SessionNotificationWarning => "session-notification-warning",
    SessionNotificationError => "session-notification-error",
    SessionActivityIdentity => "session-activity-identity",
    SessionStructuredDetailsFor => "session-structured-details-for",
    SessionStructuredDetails => "session-structured-details",
    SessionActivity => "session-activity",
    SessionNoActiveTools => "session-no-active-tools",
    SessionQueueSummary => "session-queue-summary",
    SessionModePrompt => "session-mode-prompt",
    SessionModeSteer => "session-mode-steer",
    SessionModeFollowUp => "session-mode-follow-up",
    SessionModelUnavailable => "session-model-unavailable",
    SessionModelSelect => "session-model-select",
    SessionModelSearch => "session-model-search",
    SessionModelsEmpty => "session-models-empty",
    SessionModelsNoMatch => "session-models-no-match",
    SessionThinkingSelect => "session-thinking-select",
    SessionThinkingUnavailable => "session-thinking-unavailable",
    SessionThinkingUnsupported => "session-thinking-unsupported",
    SessionSettingsLoading => "session-settings-loading",
    SessionSettingsChanging => "session-settings-changing",
    SessionSettingsSynchronizing => "session-settings-synchronizing",
    SessionSettingsRetry => "session-settings-retry",
    SessionSettingsReadFailed => "session-settings-read-failed",
    SessionSettingsRejected => "session-settings-rejected",
    SessionSettingsSyncFailed => "session-settings-sync-failed",
    SessionSettingsUnknownOutcome => "session-settings-unknown-outcome",
    SessionSettingsBusy => "session-settings-busy",
    SessionSettingsLastKnown => "session-settings-last-known",
    SessionSteer => "session-steer",
    SessionFollowUp => "session-follow-up",
    SessionMessagePi => "session-message-pi",
    SessionThinkingOff => "session-thinking-off",
    SessionThinkingMinimal => "session-thinking-minimal",
    SessionThinkingLow => "session-thinking-low",
    SessionThinkingMedium => "session-thinking-medium",
    SessionThinkingHigh => "session-thinking-high",
    SessionThinkingXhigh => "session-thinking-xhigh",
    SessionThinkingMax => "session-thinking-max",
    SessionThinkingUnknown => "session-thinking-unknown",
    SessionThinkingLevel => "session-thinking-level",
    SessionStop => "session-stop",
    SessionStopAccessibility => "session-stop-accessibility",
    SessionEnd => "session-end",
    SessionEndAccessibility => "session-end-accessibility",
    SessionSend => "session-send",
    SessionSendAccessibility => "session-send-accessibility",
    SessionConfirm => "session-confirm",
    SessionDecline => "session-decline",
    SessionSubmit => "session-submit",
    SessionCancel => "session-cancel",
    SessionExtensionResponse => "session-extension-response",
    SessionExtensionEditorResponse => "session-extension-editor-response",
    SessionExtensionWidgets => "session-extension-widgets",
    SessionExtensionSelect => "session-extension-select",
    SessionExtensionConfirm => "session-extension-confirm",
    SessionExtensionInput => "session-extension-input",
    SessionExtensionEditor => "session-extension-editor",
    SessionExtensionExpires => "session-extension-expires",
    SessionExtensionRequest => "session-extension-request",
    SessionExtensionMethodRequest => "session-extension-method-request",
    SessionExtensionTitle => "session-extension-title",
    SessionExtensionBelongs => "session-extension-belongs",
    SessionExtensionBelongsExpires => "session-extension-belongs-expires",
    SessionUnreadActivity => "session-unread-activity",
    SessionConversation => "session-conversation",
    SessionJumpLatest => "session-jump-latest",
    SessionSuspended => "session-suspended",
    SessionTimelineRow => "session-timeline-row",
    SessionNoConversation => "session-no-conversation",
    SessionThinking => "session-thinking",
    SessionInput => "session-input",
    SessionOutput => "session-output",
    SessionToolTitle => "session-tool-title",
    SessionImageType => "session-image-type",
    SessionImageUnknownType => "session-image-unknown-type",
    SessionUnknownContentBlock => "session-unknown-content-block",
    SessionEmptyMessage => "session-empty-message",
    SessionMessageError => "session-message-error",
    SessionExpandRecord => "session-expand-record",
    SessionCollapseRecord => "session-collapse-record",
    SessionNotificationUnknown => "session-notification-unknown",
    SessionDiagnostic => "session-diagnostic",
    SessionRawRecord => "session-raw-record",
    SessionMessageRoleSystem => "session-message-role-system",
    SessionMessageRoleUser => "session-message-role-user",
    SessionMessageRoleAssistant => "session-message-role-assistant",
    SessionMessageRoleToolResult => "session-message-role-tool-result",
    SessionMessageRoleBash => "session-message-role-bash",
    SessionMessageRoleBranchSummary => "session-message-role-branch-summary",
    SessionMessageRoleCompactionSummary => "session-message-role-compaction-summary",
    SessionNavigator => "session-navigator",
    SessionAppearance => "session-appearance",
    SessionNew => "session-new",
    SessionArchiveBusy => "session-archive-busy",
    SessionArchiveFailed => "session-archive-failed",
    SessionArchived => "session-archived",
    SessionArchiveAgeNow => "session-archive-age-now",
    SessionArchiveAgeMinutes => "session-archive-age-minutes",
    SessionArchiveAgeHours => "session-archive-age-hours",
    SessionArchiveAgeDays => "session-archive-age-days",
    ShellWorkspaceHeading => "shell-workspace-heading",
    ShellHideFiles => "shell-hide-files",
    ShellShowFiles => "shell-show-files",
    ShellRefreshFiles => "shell-refresh-files",
    ShellSelectWorkspacePrompt => "shell-select-workspace-prompt",
    ShellWorkspaceUnavailable => "shell-workspace-unavailable",
    ShellEmptyCenter => "shell-empty-center",
    ShellEmptyCenterHint => "shell-empty-center-hint",
    ShellCreateSession => "shell-create-session",
    NavigatorProjects => "navigator-projects",
    NavigatorEmptyProjects => "navigator-empty-projects",
    NavigatorNoWorkspace => "navigator-no-workspace",
    NavigatorAddProject => "navigator-add-project",
    NavigatorNewWorkspace => "navigator-new-workspace",
    NavigatorProjectOptions => "navigator-project-options",
    NavigatorWorkspaceOptions => "navigator-workspace-options",
    NavigatorRename => "navigator-rename",
    NavigatorSave => "navigator-save",
    NavigatorCancel => "navigator-cancel",
    NavigatorRetry => "navigator-retry",
    NavigatorRenameFailed => "navigator-rename-failed",
    NavigatorRenameDuplicate => "navigator-rename-duplicate",
    NavigatorRenameInvalid => "navigator-rename-invalid",
    NavigatorRemoveProject => "navigator-remove-project",
    NavigatorRemoveProjectConfirm => "navigator-remove-project-confirm",
    NavigatorRemoveWorkspace => "navigator-remove-workspace",
    NoticeMetadataRecovered => "notice-metadata-recovered",
    NoticeDismiss => "notice-dismiss",
    NoticePiNeedsInput => "notice-pi-needs-input",
    NoticeInputNeeded => "notice-input-needed",
    NoticeBackgroundSessionNeedsInput => "notice-background-session-needs-input",
    NoticeOpen => "notice-open",
    NoticeStopActiveWorkAndClose => "notice-stop-active-work-and-close",
    NoticeStopAndClose => "notice-stop-and-close",
    NoticeCancel => "notice-cancel",
    AppearanceHeading => "appearance-heading",
    AppearanceColorHeading => "appearance-color-heading",
    AppearanceLight => "appearance-light",
    AppearanceDark => "appearance-dark",
    AppearanceSystem => "appearance-system",
    AppearanceModeAccessibility => "appearance-mode-accessibility",
    AppearanceThemePresetAccessibility => "appearance-theme-preset-accessibility",
    ThemePresetTeal => "theme-preset-teal",
    ThemePresetCyan => "theme-preset-cyan",
    ThemePresetBlue => "theme-preset-blue",
    ThemePresetIndigo => "theme-preset-indigo",
    ThemePresetViolet => "theme-preset-violet",
    ThemePresetRose => "theme-preset-rose",
    ThemePresetAmber => "theme-preset-amber",
    ThemePresetGreen => "theme-preset-green",
    FileDraft => "file-draft",
    FileEmptyFolder => "file-empty-folder",
    FileLoading => "file-loading",
    FileFolderNotLoaded => "file-folder-not-loaded",
    FileLoadingFolder => "file-loading-folder",
    FileUnsupportedFilename => "file-unsupported-filename",
    FileUnsupportedFilenames => "file-unsupported-filenames",
    FileFilenameNotUtf8 => "file-filename-not-utf8",
    FileSymbolicLink => "file-symbolic-link",
    FileFolder => "file-folder",
    FileOpenFile => "file-open-file",
    FileAccessDenied => "file-access-denied",
    FileNotFound => "file-not-found",
    FileFolderNotFound => "file-folder-not-found",
    FileFolderUnreadable => "file-folder-unreadable",
    FileCannotOpen => "file-cannot-open",
    FileOperationFailed => "file-operation-failed",
    FileActionFailed => "file-action-failed",
    FileSave => "file-save",
    FileClose => "file-close",
    FileStatusSaved => "file-status-saved",
    FileStatusDirty => "file-status-dirty",
    FileStatusSaving => "file-status-saving",
    FileStatusConflict => "file-status-conflict",
    FileStatusDeleted => "file-status-deleted",
    FileStatusUnsupported => "file-status-unsupported",
    FileStatusFailed => "file-status-failed",
    FileClosePrompt => "file-close-prompt",
    FileConflictPrompt => "file-conflict-prompt",
    FileDeletedPrompt => "file-deleted-prompt",
    FileWaitingForWrite => "file-waiting-for-write",
    FileSaveAction => "file-save-action",
    FileDiscard => "file-discard",
    FileCancel => "file-cancel",
    FileReload => "file-reload",
    FileOverwrite => "file-overwrite",
    FileDiscardAndClose => "file-discard-and-close",
    FileRecreate => "file-recreate",
    WorkspaceWaitForClose => "workspace-wait-for-close",
    WorkspaceFinishOrCancelFirst => "workspace-finish-or-cancel-first",
    WorkspaceUnregistered => "workspace-unregistered",
    WorkspaceMissingProject => "workspace-missing-project",
    WorkspaceReadyToSwitch => "workspace-ready-to-switch",
    WorkspaceUnavailableReason => "workspace-unavailable-reason",
    WorkspaceCloseTab => "workspace-close-tab",
    WorkspacePanelUnavailable => "workspace-panel-unavailable",
}

#[derive(Clone, Debug, PartialEq)]
pub enum UiValue {
    /// External content is interpolated unchanged, never treated as a key.
    Text(String),
    Integer(i64),
    Unsigned(u64),
    Decimal(f64),
}

#[derive(Clone, Debug, PartialEq)]
pub enum UiText {
    Message {
        id: MessageId,
        args: Vec<(&'static str, UiValue)>,
    },
    Verbatim(String),
}

impl UiText {
    pub fn message(id: MessageId) -> Self {
        Self::Message {
            id,
            args: Vec::new(),
        }
    }

    pub fn with_arg(mut self, name: &'static str, value: UiValue) -> Self {
        if let Self::Message { args, .. } = &mut self {
            args.push((name, value));
        }
        self
    }

    pub fn verbatim(value: impl Into<String>) -> Self {
        Self::Verbatim(value.into())
    }
}

#[cfg(test)]
pub(super) mod registry_tests {
    use super::MessageId;
    use std::collections::{BTreeSet, HashSet};

    pub(in crate::i18n) fn validate_keys(keys: &[&str]) -> Result<BTreeSet<String>, String> {
        if keys.is_empty() {
            return Err("empty message registry".into());
        }
        let mut unique = BTreeSet::new();
        for key in keys {
            if !key.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
                || !key.split('-').all(|part| {
                    !part.is_empty()
                        && part
                            .bytes()
                            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
                })
            {
                return Err(format!("invalid semantic registry key: {key:?}"));
            }
            if !unique.insert((*key).to_owned()) {
                return Err(format!("duplicate registry key: {key}"));
            }
        }
        Ok(unique)
    }

    #[test]
    fn registry_keys_are_unique_and_semantic() {
        let mut variants = HashSet::new();
        for id in MessageId::ALL {
            assert!(variants.insert(*id), "duplicate enum value: {id:?}");
        }
        validate_keys(&MessageId::ALL.iter().map(|id| id.key()).collect::<Vec<_>>())
            .expect("valid typed registry");
    }

    #[test]
    fn rejects_empty_duplicate_and_invalid_keys() {
        assert!(validate_keys(&[]).is_err());
        assert!(
            validate_keys(&["sample", "sample"])
                .unwrap_err()
                .contains("duplicate")
        );
        for key in [
            "",
            "Sample",
            "sample_key",
            "sample--key",
            "-sample",
            "sample-",
            "1sample",
            "sämple",
        ] {
            assert!(validate_keys(&[key]).is_err(), "{key:?}");
        }
        assert!(validate_keys(&["sample-key2"]).is_ok());
    }
}
