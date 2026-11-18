use super::*;

#[test]
fn limits_are_nonzero_and_hard_bounded() {
    for (entries, bytes, scan) in [
        (0, 1, 1),
        (513, 1, 1),
        (1, 0, 1),
        (1, 2 * 1024 * 1024 + 1, 1),
        (1, 1, 0),
        (1, 1, 4 * 1024 * 1024 + 1),
    ] {
        assert!(matches!(
            HistoryPageLimits::new(entries, bytes, scan),
            Err(HistoryPageError::InvalidLimits)
        ));
    }
    let defaults = HistoryPageLimits::default();
    assert_eq!(
        (
            defaults.max_entries(),
            defaults.max_bytes(),
            defaults.max_scan_bytes()
        ),
        (512, 512 * 1024, 2 * 1024 * 1024)
    );
    let limits = HistoryPageLimits::new(17, 8192, 16384).unwrap();
    assert_eq!(
        (
            limits.max_entries(),
            limits.max_bytes(),
            limits.max_scan_bytes()
        ),
        (17, 8192, 16384)
    );
    assert!(HistoryOpenLimits::new(0).is_err());
    assert!(HistoryOpenLimits::new(4 * 1024 * 1024 + 1).is_err());
    assert_eq!(HistoryOpenLimits::default().max_read_bytes(), 65537);
}

#[test]
fn continuations_are_bounded_opaque_and_reader_bound() {
    let first = HistoryCursorScope::new();
    let second = HistoryCursorScope::new();
    let cursor = first.continuation(b"private provider cursor").unwrap();
    assert_eq!(
        first.resolve(&cursor.clone()).unwrap(),
        b"private provider cursor"
    );
    assert!(matches!(
        second.resolve(&cursor),
        Err(HistoryPageError::ForeignContinuation)
    ));
    assert_eq!(format!("{cursor:?}"), "HistoryContinuation(..)");
    assert!(matches!(
        first.continuation(&[0; 4097]),
        Err(HistoryPageError::InvalidContinuation)
    ));
    assert_eq!(
        first
            .resolve(&first.continuation(&[0; 4096]).unwrap())
            .unwrap()
            .len(),
        4096
    );
}

#[test]
fn reader_is_object_safe_and_send_without_a_runtime() {
    struct Empty;
    impl HistoryPageSource for Empty {
        fn read(
            &mut self,
            before: Option<&HistoryContinuation>,
            _: HistoryPageLimits,
        ) -> Result<HistoryPage, HistoryPageError> {
            assert!(before.is_none());
            Ok(HistoryPage::new(Vec::new(), None, 0, 0))
        }
    }
    fn send<T: Send>(_: &T) {}
    let mut reader: Box<dyn HistoryPageSource> = Box::new(Empty);
    send(&reader);
    assert!(
        reader
            .read(None, HistoryPageLimits::default())
            .unwrap()
            .next_older
            .is_none()
    );
}

#[test]
fn catalogs_without_bounded_support_refuse_without_hydration() {
    use std::path::{Path, PathBuf};

    use octarium_domain::SessionId;

    use crate::{
        AgentCatalog, CapturedHistory, ModelCatalog, NativeSessionIdentity, NativeSessionRef,
        SavedOpening, SavedSession,
    };
    struct Catalog;
    impl AgentCatalog for Catalog {
        fn storage_root(&self, _: &Path) -> Result<PathBuf, AgentCatalogError> {
            panic!("unexpected discovery")
        }
        fn saved_sessions(
            &self,
            _: &Path,
            _: &Path,
        ) -> Result<Vec<SavedSession>, AgentCatalogError> {
            panic!("unexpected discovery")
        }
        fn open_saved(
            &self,
            _: &Path,
            _: &SessionId,
            _: &NativeSessionRef,
        ) -> Result<SavedOpening, AgentCatalogError> {
            panic!("unbounded hydration is not a fallback")
        }
        fn model_catalog(&self, _: &Path) -> Result<ModelCatalog, AgentCatalogError> {
            panic!("unexpected model read")
        }
        fn read_captured(
            &self,
            _: &Path,
            _: &SessionId,
            _: &NativeSessionRef,
            _: &[u8],
        ) -> Result<CapturedHistory, AgentCatalogError> {
            panic!("unexpected full decode")
        }
    }
    let catalog: &dyn AgentCatalog = &Catalog;
    let identity =
        NativeSessionIdentity::new(SessionId::new("s"), NativeSessionRef::opaque("test", "s"));
    assert!(matches!(
        catalog.open_history_pages(
            Path::new("/workspace"),
            &identity,
            HistoryOpenLimits::default()
        ),
        Err(HistoryPageError::Catalog(AgentCatalogError::Unsupported))
    ));
}
