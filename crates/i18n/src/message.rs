//! Typed application copy and owned arguments, evaluated only at presentation.

mod key;

macro_rules! messages {
    ($($variant:ident),+ $(,)?) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum MessageId { $($variant),+ }
        impl MessageId {
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            pub const fn key(self) -> &'static str {
                match self {
                    $(Self::$variant => {
                        const NAME: &str = stringify!($variant);
                        const BYTES: [u8; key::len(NAME)] = key::bytes(NAME);
                        match std::str::from_utf8(&BYTES) {
                            Ok(key) => key,
                            Err(_) => panic!("message key must be ASCII"),
                        }
                    }),+
                }
            }
        }
    };
}

messages! {
    LocaleSystemDefault,
    LocaleEnglish,
    LocaleChinese,
    LocaleTooltip,
    LocaleAccessibility,
    SettingsSaveFailed,
    SettingsReadFailed,
    SyntaxHeading,
    SyntaxImport,
    SyntaxReload,
    SyntaxDefault,
    SyntaxLightTheme,
    SyntaxDarkTheme,
    SyntaxLoading,
    SyntaxLanguages,
    SyntaxAccepted,
    SyntaxAutomatic,
    SyntaxLanguage,
    SyntaxPlainText,
    SyntaxMissingTheme,
    CoreUnavailable,
    CoreReadFailed,
    CoreSaveFailed,
    CountQueuedMessages,
    CountdownRemaining,
    TimeJustNow,
    TimeSecondsPast,
    TimeSecondsFuture,
    TimeMinutesPast,
    TimeMinutesFuture,
    TimeHoursPast,
    TimeHoursFuture,
    TimeDaysPast,
    TimeDaysFuture,
    TimeAbsolute,
    TimeAbsoluteUtc,
    TimeUnavailable,
    SizeBytes,
    SizeKib,
    SizeMib,
    SizeGib,
    AppSessionNamePlaceholder,
    SessionRename,
    SessionRenameName,
    SessionRenameHint,
    SessionRenameSave,
    WorkspaceLoading,
    WorkspaceClearSelection,
    AppNewSessionName,
    AppProjectNamePlaceholder,
    AppProjectDescriptionPlaceholder,
    SessionComposerPlaceholder,
    SessionExtensionResponsePlaceholder,
    SessionCommandDisconnected,
    SessionCommandRefused,
    SessionExtensionStale,
    SessionExtensionDisconnected,
    SessionExtensionRefused,
    SessionStopDisconnected,
    SessionEndDisconnected,
    SessionRuntimeCrashNotice,
    SessionRuntimeIdle,
    SessionRuntimeStarting,
    SessionRuntimeReady,
    SessionRuntimeRunning,
    SessionRuntimeWaiting,
    SessionRuntimeRetrying,
    SessionRuntimeCompacting,
    SessionRuntimeStopping,
    SessionRuntimeCrashed,
    SessionPhaseQueued,
    SessionPhaseStreaming,
    SessionPhaseRetrying,
    SessionPhaseCompacting,
    SessionPhaseWaiting,
    SessionPhaseFailed,
    SessionPhaseAborted,
    SessionActivityQueued,
    SessionActivityRunning,
    SessionActivityWaiting,
    SessionActivityDone,
    SessionActivityFailed,
    SessionActivityCancelled,
    SessionActivityInterrupted,
    SessionKindTool,
    SessionKindBackgroundTask,
    SessionKindSubagent,
    SessionKindRetry,
    SessionKindCompaction,
    SessionKindBash,
    SessionRoleSystem,
    SessionRoleUser,
    SessionRoleAssistant,
    SessionRoleToolResult,
    SessionRoleBash,
    SessionRoleBranchSummary,
    SessionRoleCompactionSummary,
    SessionNotificationInfo,
    SessionNotificationWarning,
    SessionNotificationError,
    SessionActivityIdentity,
    SessionStructuredDetailsFor,
    SessionStructuredDetails,
    SessionActivity,
    SessionNoActiveTools,
    SessionQueueSummary,
    SessionModePrompt,
    SessionModeSteer,
    SessionModeFollowUp,
    SessionModelUnavailable,
    SessionModelSelect,
    SessionModelSearch,
    SessionModelsEmpty,
    SessionModelsNoMatch,
    SessionThinkingSelect,
    SessionContextUsage,
    SessionContextDetail,
    SessionThinkingUnavailable,
    SessionThinkingUnsupported,
    SessionSettingsLoading,
    SessionSettingsChanging,
    SessionSettingsSynchronizing,
    SessionSettingsRetry,
    SessionSettingsReadFailed,
    SessionSettingsRejected,
    SessionSettingsSyncFailed,
    SessionSettingsUnknownOutcome,
    SessionSettingsBusy,
    SessionSettingsLastKnown,
    SessionSteer,
    SessionFollowUp,
    SessionMessagePi,
    SessionThinkingOff,
    SessionThinkingMinimal,
    SessionThinkingLow,
    SessionThinkingMedium,
    SessionThinkingHigh,
    SessionThinkingXhigh,
    SessionThinkingMax,
    SessionThinkingUnknown,
    SessionThinkingLevel,
    SessionStop,
    SessionStopAccessibility,
    SessionEnd,
    SessionEndAccessibility,
    SessionSend,
    SessionSendHint,
    SessionQueueAddHint,
    SessionSendAccessibility,
    SessionQueueAdd,
    SessionQueueEdit,
    SessionQueueDelete,
    SessionQueuePriority,
    SessionConfirm,
    SessionDecline,
    SessionSubmit,
    SessionCancel,
    SessionExtensionResponse,
    SessionExtensionEditorResponse,
    SessionExtensionWidgets,
    SessionExtensionSelect,
    SessionExtensionConfirm,
    SessionExtensionInput,
    SessionExtensionEditor,
    SessionExtensionExpires,
    SessionExtensionRequest,
    SessionExtensionMethodRequest,
    SessionExtensionTitle,
    SessionExtensionBelongs,
    SessionExtensionBelongsExpires,
    SessionUnreadActivity,
    SessionConversation,
    SessionJumpLatest,
    SessionSuspended,
    SessionTimelineRow,
    SessionNoConversation,
    SessionWorking,
    SessionWorkingFor,
    SessionWorkedFor,
    SessionThinking,
    SessionInput,
    SessionOutput,
    SessionPayloadJson,
    SessionPayloadIncompleteJson,
    SessionPayloadCode,
    SessionPayloadTerminal,
    SessionCopyPayload,
    SessionToolTitle,
    SessionImageType,
    SessionImageUnknownType,
    SessionImageOpen,
    SessionImagePreview,
    SessionImageClose,
    SessionAttachImages,
    SessionImageClipboard,
    SessionImageLoading,
    SessionImageRemove,
    SessionImageReadFailed,
    SessionImageUnsupported,
    SessionImageInvalid,
    SessionImageTooLarge,
    SessionImageLimit,
    SessionUnknownContentBlock,
    SessionEmptyMessage,
    SessionMessageError,
    SessionExpandRecord,
    SessionExpandActions,
    SessionCollapseActions,
    SessionActionsReading,
    SessionActionsReads,
    SessionActionsEditing,
    SessionActionsEdits,
    SessionActionsWriting,
    SessionActionsWrites,
    SessionActionsSearching,
    SessionActionsSearches,
    SessionActionsExecuting,
    SessionActionsCommands,
    SessionActionsDelegating,
    SessionActionsAgents,
    SessionActionsThinking,
    SessionActionsThoughts,
    SessionActionsWorking,
    SessionActionsRecords,
    SessionActionsSummary,
    SessionActionsSeparator,
    SessionActionsCompleted,
    SessionActionsFailed,
    SessionActionsStopped,
    SessionActionsMore,
    SessionCollapseRecord,
    SessionNotificationUnknown,
    SessionDiagnostic,
    SessionDiagnosticRetry,
    SessionRawRecord,
    SessionMessageRoleSystem,
    SessionMessageRoleUser,
    SessionMessageRoleAssistant,
    SessionMessageRoleToolResult,
    SessionMessageRoleBash,
    SessionMessageRoleBranchSummary,
    SessionMessageRoleCompactionSummary,
    SessionNavigator,
    SessionAppearance,
    SessionNew,
    TerminalNew,
    TerminalTitle,
    TerminalStarting,
    TerminalExited,
    TerminalFailed,
    SessionArchiveBusy,
    SessionArchiveFailed,
    SessionArchived,
    SessionArchiveAgeNow,
    SessionArchiveAgeMinutes,
    SessionArchiveAgeHours,
    SessionArchiveAgeDays,
    ShellHideFiles,
    ShellShowFiles,
    ShellHideSidebar,
    ShellShowSidebar,
    ShellSelectWorkspacePrompt,
    ShellWorkspaceUnavailable,
    ShellEmptyCenter,
    ShellEmptyCenterHint,
    ShellCreateSession,
    NavigatorProjects,
    NavigatorEmptyProjects,
    NavigatorNoWorkspace,
    NavigatorAddProject,
    NavigatorNewWorkspace,
    NavigatorProjectOptions,
    NavigatorWorkspaceOptions,
    NavigatorRename,
    NavigatorSave,
    NavigatorCancel,
    NavigatorRetry,
    NavigatorRenameFailed,
    NavigatorRenameDuplicate,
    NavigatorRenameInvalid,
    NavigatorRemoveProject,
    NavigatorRemoveProjectConfirm,
    NavigatorRemoveWorkspace,
    NavigatorRemoveWorkspaceConfirm,
    NoticeMetadataRecovered,
    NoticeDismiss,
    NoticePiNeedsInput,
    NoticeInputNeeded,
    NoticeBackgroundSessionNeedsInput,
    NoticeOpen,
    NoticeStopActiveWorkAndClose,
    NoticeStopAndClose,
    NoticeCancel,
    AppearanceHeading,
    SettingsTitle,
    SettingsSearch,
    SettingsSearchEmpty,
    SettingsExpand,
    SettingsCollapse,
    SettingsAppearance,
    SettingsThemeColors,
    SettingsCodeHighlighting,
    SettingsFonts,
    SettingsFontsHint,
    SettingsFontUnified,
    SettingsFontUi,
    SettingsFontTerminal,
    SettingsFontFile,
    SettingsFontSystem,
    SettingsFontInherit,
    SettingsFontEffective,
    SettingsFontSample,
    SettingsAppearanceHint,
    SettingsSyntaxHint,
    SettingsSyntaxFollow,
    SettingsSyntaxResources,
    SettingsSyntaxBundled,
    SettingsSyntaxResourcesHint,
    SettingsSyntaxImport,
    SettingsSyntaxReload,
    SettingsLanguageHint,
    SettingsLanguageNote,
    SettingsReset,
    SettingsDone,
    SettingsImmediate,
    SettingsSampleSession,
    SettingsSampleMessage,
    SettingsSampleInput,
    SettingsSyntaxPreview,
    AppearanceColorHeading,
    AppearanceLight,
    AppearanceDark,
    AppearanceSystem,
    AppearanceModeAccessibility,
    AppearanceThemePresetAccessibility,
    ThemePresetTeal,
    ThemePresetCyan,
    ThemePresetBlue,
    ThemePresetIndigo,
    ThemePresetViolet,
    ThemePresetRose,
    ThemePresetAmber,
    ThemePresetGreen,
    FileDraft,
    FileEmptyFolder,
    FileLoading,
    FileFolderNotLoaded,
    FileLoadingFolder,
    FileUnsupportedFilename,
    FileUnsupportedFilenames,
    FileFilenameNotUtf8,
    FileSymbolicLink,
    FileFolder,
    FilePanelHeading,
    FileOpenFile,
    FileAccessDenied,
    FileNotFound,
    FileFolderNotFound,
    FileFolderUnreadable,
    FileCannotOpen,
    FileOutsideWorkspace,
    FileOperationFailed,
    FileActionFailed,
    FileSave,
    FileShowSource,
    FileShowPreview,
    FileClose,
    FileSearchFind,
    FileSearchReplace,
    FileSearchReplaceAll,
    FileSearchMatchCase,
    FileSearchPrev,
    FileSearchNext,
    FileSearchClose,
    FileSearchHint,
    FileStatusSaved,
    FileStatusDirty,
    FileStatusSaving,
    FileStatusConflict,
    FileStatusDeleted,
    FileStatusUnsupported,
    FileStatusFailed,
    FileClosePrompt,
    FileConflictPrompt,
    FileDeletedPrompt,
    FileWaitingForWrite,
    FileSaveAction,
    FileDiscard,
    FileCancel,
    FileReload,
    FileOverwrite,
    FileDiscardAndClose,
    FileRecreate,
    WorkspaceWaitForClose,
    WorkspaceFinishOrCancelFirst,
    WorkspaceUnregistered,
    WorkspaceMissingProject,
    WorkspaceReadyToSwitch,
    WorkspaceUnavailableReason,
    WorkspaceCloseTab,
    WorkspacePanelUnavailable,
    WorkspacePanelOptions,
    WorkspaceZoomIn,
    WorkspaceZoomOut,
    SubagentsTitle,
    SubagentsConversation,
    SubagentsAllConversations,
    SubagentsOwnerUnavailable,
    SubagentsOpenAgent,
    SubagentsStreamUnavailable,
    SubagentsSteer,
    SubagentsSteerPlaceholder,
    SubagentsSteerUnavailable,
    SubagentsSteerPending,
    SubagentsSteerQueued,
    SubagentsSteerDelivered,
    SubagentsSteerRefused,
    SubagentsSteerUnknown,
    SubagentsSteerCheckReceipt,
    SubagentsReadOnlySettings,
    SubagentsEmpty,
    SubagentsTask,
    SubagentsTranscript,
    SubagentsOutput,
    SubagentsRaw,
    SubagentsRefresh,
    SubagentsClose,
    SubagentsCopy,
    SubagentsLoading,
    SubagentsAbsent,
    SubagentsStale,
    SubagentsDisconnected,
    SubagentsLastKnown,
    SubagentsPartialCoverage,
    SubagentsHistoryUnavailable,
    SubagentsTruncated,
    SubagentsUnavailable,
    SubagentsOmitted,
    SubagentsDock,
    SubagentsSidebar,
    SubagentsFiles,
    SubagentsQueued,
    SubagentsRunning,
    SubagentsNeedsAttention,
    SubagentsComplete,
    SubagentsFailed,
    SubagentsPartial,
    SubagentsPaused,
    SubagentsStopped,
    SubagentsRejected,
    SubagentsKindSubagent,
    SubagentsKindWorkflow,
    SubagentsKindStep,
    SubagentsKindHost,
    SubagentsDockLabel,
    SubagentsSidebarLabel,
    SubagentsTurns,
    SubagentsTools,
    SubagentsSnapshotUnavailable,
    SubagentsExpand,
    SubagentsCollapse,
    SubagentsMessage,
    SubagentsToolCall,
    SubagentsToolResult,
    SubagentsToolError,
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
    use super::{MessageId, key};
    use std::collections::{BTreeSet, HashSet};

    // Exercise acronym collisions that ordinary Rust naming conventions avoid.
    #[allow(clippy::upper_case_acronyms)]
    mod conversion_fixture {
        use super::key;
        messages! { HttpURLValue, URL2Value, Utf8, FileFilenameNotUtf8, Http, HTTP }
    }

    #[test]
    fn static_keys_work_in_const_context_and_preserve_acronyms_and_digits() {
        use conversion_fixture::MessageId as Fixture;
        const KEY: &str = MessageId::FileFilenameNotUtf8.key();
        const KEYS: [&str; 4] = [
            Fixture::HttpURLValue.key(),
            Fixture::URL2Value.key(),
            Fixture::Utf8.key(),
            Fixture::FileFilenameNotUtf8.key(),
        ];
        assert_eq!(KEY, "file-filename-not-utf8");
        assert_eq!(KEYS, ["http-url-value", "url2-value", "utf8", KEY]);
        assert_eq!(
            Fixture::ALL,
            &[
                Fixture::HttpURLValue,
                Fixture::URL2Value,
                Fixture::Utf8,
                Fixture::FileFilenameNotUtf8,
                Fixture::Http,
                Fixture::HTTP,
            ]
        );
        assert!(
            validate_keys(&[Fixture::Http.key(), Fixture::HTTP.key()])
                .unwrap_err()
                .contains("duplicate registry key: http")
        );
    }

    #[test]
    fn rejects_identifiers_outside_ascii_pascal_case_policy() {
        for name in [
            "",
            "sample",
            "1Sample",
            "Sample_Key",
            "Sample-Key",
            "Sämple",
            "r#Sample",
        ] {
            assert!(
                std::panic::catch_unwind(|| key::len(name)).is_err(),
                "{name:?}"
            );
        }
        assert!(std::panic::catch_unwind(|| key::bytes::<1>("Sample")).is_err());
    }

    pub(crate) fn validate_keys(keys: &[&str]) -> Result<BTreeSet<String>, String> {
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
