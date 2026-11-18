use std::io::{Cursor, Read, Seek, SeekFrom};

use serde_json::{Value, json};

use super::*;

fn record(index: usize) -> Value {
    json!({"type":"message","id":format!("e{index}"),"parentId":index.checked_sub(1).map(|i|format!("e{i}")),"message":{"role":"user","content":format!("记录 {index} 🦀")}})
}
fn write_file(records: &[Value], crlf: bool) -> (tempfile::TempDir, PathBuf) {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("session.jsonl");
    let newline = if crlf { "\r\n" } else { "\n" };
    let mut body = format!(
        "{}{newline}",
        json!({"type":"session","version":3,"id":"s","cwd":"/workspace"})
    );
    for value in records {
        body.push_str(&format!("{value}{newline}"));
    }
    std::fs::write(&path, body).unwrap();
    (dir, path)
}
fn open(path: &Path) -> SavedHistoryPages {
    SavedHistoryPages::open(path, &SessionId::new("s"), Path::new("/workspace")).unwrap()
}
fn ids(page: &HistoryPage) -> Vec<&str> {
    page.entries
        .iter()
        .map(|e| e.meta.id.as_deref().unwrap())
        .collect()
}

#[test]
fn pages_cover_every_record_without_duplicates_and_preserve_raw_and_parents() {
    for crlf in [false, true] {
        let mut records = (0..19).map(record).collect::<Vec<_>>();
        records[4] = json!({"type":"custom","id":"e4","parentId":"e1","data":{"hidden":true}});
        records[12] = json!({"type":"future","id":"e12","parentId":"e4","raw":["未知",false]});
        let (_dir, path) = write_file(&records, crlf);
        let original = std::fs::read(&path).unwrap();
        let mut reader = open(&path);
        let mut cursor = None;
        let mut result = Vec::new();
        loop {
            let page = reader
                .read(
                    cursor.as_ref(),
                    PageLimits {
                        max_entries: 3,
                        ..PageLimits::default()
                    },
                )
                .unwrap();
            assert!(page.entries.len() <= 3);
            assert!(page.source_bytes <= PageLimits::default().max_bytes);
            assert!(page.scanned_bytes <= PageLimits::default().max_scan_bytes);
            result.splice(0..0, page.entries.into_iter().map(|e| e.meta.raw.clone()));
            cursor = page.next_older;
            if cursor.is_none() {
                break;
            }
        }
        assert_eq!(result, records);
        assert_eq!(std::fs::read(&path).unwrap(), original);
    }
}

#[test]
fn byte_boundary_is_exclusive_and_oversized_record_is_not_silently_skipped() {
    let records = (0..5).map(record).collect::<Vec<_>>();
    let bytes = serde_json::to_vec(&records[4]).unwrap().len() + 1;
    let (_dir, path) = write_file(&records, false);
    let mut reader = open(&path);
    let page = reader
        .read(
            None,
            PageLimits {
                max_bytes: bytes,
                ..PageLimits::default()
            },
        )
        .unwrap();
    assert_eq!(ids(&page), ["e4"]);
    assert_eq!(page.source_bytes, bytes);
    let older = reader
        .read(
            page.next_older.as_ref(),
            PageLimits {
                max_bytes: bytes,
                ..PageLimits::default()
            },
        )
        .unwrap();
    assert_eq!(ids(&older), ["e3"]);
    assert!(matches!(
        reader.read(
            None,
            PageLimits {
                max_bytes: bytes - 1,
                ..PageLimits::default()
            }
        ),
        Err(PageError::OversizedRecord)
    ));
}

#[test]
fn empty_file_header_only_and_blank_lines_have_explicit_results() {
    let (_dir, path) = write_file(&[], false);
    let mut reader = open(&path);
    let page = reader.read(None, PageLimits::default()).unwrap();
    assert!(page.entries.is_empty());
    assert!(page.next_older.is_none());
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(b"\n \t\r\n")
        .unwrap();
    let mut reader = open(&path);
    let page = reader.read(None, PageLimits::default()).unwrap();
    assert!(page.entries.is_empty());
    assert!(page.next_older.is_none());
    std::fs::write(&path, []).unwrap();
    assert!(matches!(
        SavedHistoryPages::open(&path, &SessionId::new("s"), Path::new("/workspace")),
        Err(PageError::InvalidHeader)
    ));
}
use std::io::Write;

#[test]
fn cursor_cannot_cross_reader_and_changed_sources_require_new_tail() {
    let (_dir, path) = write_file(&(0..5).map(record).collect::<Vec<_>>(), false);
    let mut reader = open(&path);
    let cursor = reader
        .read(
            None,
            PageLimits {
                max_entries: 1,
                ..PageLimits::default()
            },
        )
        .unwrap()
        .next_older
        .unwrap();
    assert!(matches!(
        open(&path).read(Some(&cursor), PageLimits::default()),
        Err(PageError::ForeignCursor)
    ));
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(format!("{}\n", record(5)).as_bytes())
        .unwrap();
    assert!(matches!(
        reader.read(Some(&cursor), PageLimits::default()),
        Err(PageError::SourceChanged)
    ));
    let mut reader = open(&path);
    std::fs::OpenOptions::new()
        .write(true)
        .open(&path)
        .unwrap()
        .set_len(100)
        .unwrap();
    assert!(matches!(
        reader.read(None, PageLimits::default()),
        Err(PageError::SourceChanged)
    ));
}

#[test]
fn replacement_same_size_rewrite_and_wrong_scope_are_refused() {
    let (dir, path) = write_file(&[record(0)], false);
    assert!(matches!(
        SavedHistoryPages::open(&path, &SessionId::new("other"), Path::new("/workspace")),
        Err(PageError::InvalidHeader)
    ));
    assert!(matches!(
        SavedHistoryPages::open(&path, &SessionId::new("s"), Path::new("/foreign")),
        Err(PageError::InvalidHeader)
    ));
    let mut reader = open(&path);
    let replacement = dir.path().join("replacement");
    std::fs::write(&replacement, std::fs::read(&path).unwrap()).unwrap();
    std::fs::rename(replacement, &path).unwrap();
    assert!(matches!(
        reader.read(None, PageLimits::default()),
        Err(PageError::SourceChanged)
    ));
    let mut reader = open(&path);
    let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    // Change actual bytes without changing file length or identity.
    file.seek(SeekFrom::Start(0)).unwrap();
    file.write_all(b" ").unwrap();
    file.sync_all().unwrap();
    assert!(matches!(
        reader.read(None, PageLimits::default()),
        Err(PageError::SourceChanged)
    ));
}

#[test]
fn invalid_header_legacy_and_unbounded_inputs_are_not_migrated() {
    let (_dir, path) = write_file(&[], false);
    for (header, legacy) in [
        (
            json!({"type":"session","id":"s","cwd":"/workspace","version":2}),
            true,
        ),
        (json!(["session", "s", "/workspace", 3]), false),
    ] {
        let body = format!("{header}\n");
        std::fs::write(&path, &body).unwrap();
        let result = SavedHistoryPages::open(&path, &SessionId::new("s"), Path::new("/workspace"));
        if legacy {
            assert!(matches!(result, Err(PageError::UnsupportedVersion)));
        } else {
            assert!(matches!(result, Err(PageError::InvalidHeader)));
        }
        assert_eq!(std::fs::read(&path).unwrap(), body.as_bytes());
    }
    std::fs::write(&path, vec![b' '; HEADER_LIMIT + 5]).unwrap();
    assert!(matches!(
        SavedHistoryPages::open(&path, &SessionId::new("s"), Path::new("/workspace")),
        Err(PageError::InvalidHeader)
    ));
}

struct Counted {
    data: Cursor<Vec<u8>>,
    read: usize,
}
impl Read for Counted {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        let len = self.data.read(buf)?;
        self.read += len;
        Ok(len)
    }
}
impl Seek for Counted {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        self.data.seek(from)
    }
}
#[test]
fn huge_untouched_prefix_is_not_read_or_parsed_and_scan_is_physically_bounded() {
    let mut body = vec![b'x'; 16 * 1024 * 1024]; // deliberately invalid JSON
    body.push(b'\n');
    body.extend(format!("{}\n", record(0)).as_bytes());
    let end = body.len() as u64;
    let mut source = Counted {
        data: Cursor::new(body),
        read: 0,
    };
    let owner = std::sync::Arc::new(());
    let page = read_page(
        &mut source,
        0,
        end,
        PageLimits {
            max_entries: 1,
            ..PageLimits::default()
        },
        &owner,
    )
    .unwrap();
    assert_eq!(ids(&page), ["e0"]);
    assert_eq!(source.read, BLOCK);
    assert_eq!(page.scanned_bytes, source.read);
    source.read = 0;
    let error = read_page(
        &mut source,
        0,
        page.next_older.unwrap().before,
        PageLimits {
            max_scan_bytes: 128,
            ..PageLimits::default()
        },
        &owner,
    )
    .unwrap_err();
    assert!(matches!(error, PageError::ScanLimit));
    assert_eq!(source.read, 128);
}

#[test]
fn utf8_crosses_blocks_and_final_record_need_not_have_newline() {
    let mut value = record(0);
    value["message"]["content"] = Value::String("中文🦀".repeat(1000));
    let (_dir, path) = write_file(&[value.clone()], false);
    let mut file = std::fs::OpenOptions::new().write(true).open(&path).unwrap();
    let len = file.seek(SeekFrom::End(0)).unwrap();
    file.set_len(len - 1).unwrap();
    let page = open(&path).read(None, PageLimits::default()).unwrap();
    assert_eq!(page.entries[0].meta.raw, value);
    assert!(page.next_older.is_none());
    assert!(page.scanned_bytes > BLOCK);
}

#[test]
fn oversized_older_record_does_not_hide_valid_tail_or_skip_the_oversize() {
    let mut huge = record(0);
    huge["message"]["content"] = Value::String("x".repeat(16384));
    let (_dir, path) = write_file(&[huge, record(1)], false);
    let mut reader = open(&path);
    let limits = PageLimits {
        max_bytes: 1024,
        ..PageLimits::default()
    };
    let page = reader.read(None, limits).unwrap();
    assert_eq!(ids(&page), ["e1"]);
    assert!(matches!(
        reader.read(page.next_older.as_ref(), limits),
        Err(PageError::OversizedRecord)
    ));
    let older = reader
        .read(page.next_older.as_ref(), PageLimits::default())
        .unwrap();
    assert_eq!(ids(&older), ["e0"]);
    assert!(older.next_older.is_none());
}

#[test]
fn duplicate_ids_in_a_page_are_rejected() {
    let (_dir, path) = write_file(&[record(0), record(0)], false);
    assert!(matches!(
        open(&path).read(None, PageLimits::default()),
        Err(PageError::InvalidRecord)
    ));
}

#[test]
fn malformed_record_and_invalid_limits_fail_without_empty_success() {
    let (_dir, path) = write_file(&[json!({"type":"future","id":7,"parentId":null})], false);
    let mut reader = open(&path);
    assert!(matches!(
        reader.read(None, PageLimits::default()),
        Err(PageError::InvalidRecord)
    ));
    assert!(matches!(
        reader.read(
            None,
            PageLimits {
                max_entries: 0,
                ..PageLimits::default()
            }
        ),
        Err(PageError::InvalidLimits)
    ));
    let (_dir, path) = write_file(&[record(0)], false);
    std::fs::OpenOptions::new()
        .append(true)
        .open(&path)
        .unwrap()
        .write_all(b"{unfinished")
        .unwrap();
    assert!(matches!(
        open(&path).read(None, PageLimits::default()),
        Err(PageError::InvalidRecord)
    ));
}

#[test]
fn generic_catalog_port_replays_pages_and_rejects_foreign_or_changed_sources() {
    use octarium_agent_protocol::{
        AgentCatalog, HistoryOpenLimits, HistoryPageError, HistoryPageLimits,
        NativeSessionIdentity, NativeSessionRef,
    };
    let (_dir, path) = write_file(&(0..5).map(record).collect::<Vec<_>>(), false);
    let catalog = crate::agent::catalog::PiCatalog::with_model_reader(std::sync::Arc::new(|_| {
        panic!("no model read")
    }));
    let catalog: &dyn AgentCatalog = &catalog;
    let identity = NativeSessionIdentity::new(SessionId::new("s"), NativeSessionRef::file(&path));
    let workspace = Path::new("/workspace");
    assert!(matches!(
        catalog.open_history_pages(workspace, &identity, HistoryOpenLimits::new(8).unwrap()),
        Err(HistoryPageError::ScanLimit)
    ));
    let mut first = catalog
        .open_history_pages(workspace, &identity, HistoryOpenLimits::default())
        .unwrap();
    let mut second = catalog
        .open_history_pages(workspace, &identity, HistoryOpenLimits::default())
        .unwrap();
    let limits = HistoryPageLimits::new(2, 8192, 16384).unwrap();
    let tail = first.read(None, limits).unwrap();
    assert_eq!(
        tail.entries
            .iter()
            .map(|e| e.meta.id.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["e3", "e4"]
    );
    let cursor = tail.next_older.unwrap();
    assert!(matches!(
        second.read(Some(&cursor), limits),
        Err(HistoryPageError::ForeignContinuation)
    ));
    let page = first.read(Some(&cursor), limits).unwrap();
    let replay = first.read(Some(&cursor), limits).unwrap();
    assert_eq!(page.entries, replay.entries);
    assert_eq!(
        page.entries
            .iter()
            .map(|e| e.meta.id.as_deref().unwrap())
            .collect::<Vec<_>>(),
        ["e1", "e2"]
    );
    use std::io::Write as _;
    writeln!(
        std::fs::OpenOptions::new().append(true).open(path).unwrap(),
        "{}",
        record(5)
    )
    .unwrap();
    assert!(matches!(
        first.read(None, limits),
        Err(HistoryPageError::ResetRequired)
    ));
}

#[cfg(unix)]
#[test]
fn opening_a_fifo_is_rejected_without_waiting_for_a_writer() {
    use std::os::unix::ffi::OsStrExt as _;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("not-a-session");
    let name = std::ffi::CString::new(path.as_os_str().as_bytes()).unwrap();
    // SAFETY: CString is NUL-terminated and lives through the call; new owned path.
    assert_eq!(unsafe { libc::mkfifo(name.as_ptr(), 0o600) }, 0);
    assert!(matches!(
        SavedHistoryPages::open(&path, &SessionId::new("s"), Path::new("/workspace")),
        Err(PageError::InvalidHeader)
    ));
}

#[test]
fn anchored_tail_starts_strictly_before_the_anchor_and_chains_without_gaps() {
    let records = (0..8).map(record).collect::<Vec<_>>();
    let (_dir, path) = write_file(&records, false);
    let mut reader = open(&path);
    let limits = || PageLimits {
        max_entries: 2,
        ..PageLimits::default()
    };
    let mut page = reader.read_before_entry("e6", limits()).unwrap();
    let mut result = Vec::new();
    loop {
        assert!(page.entries.len() <= 2);
        result.splice(0..0, page.entries.iter().map(|e| e.meta.raw.clone()));
        let Some(next) = page.next_older else { break };
        page = reader.read(Some(&next), limits()).unwrap();
    }
    assert_eq!(result, records[..6].to_vec());
}

#[test]
fn anchor_at_first_record_yields_an_exhausted_empty_tail() {
    let records = (0..3).map(record).collect::<Vec<_>>();
    let (_dir, path) = write_file(&records, false);
    let page = open(&path)
        .read_before_entry("e0", PageLimits::default())
        .unwrap();
    assert!(page.entries.is_empty());
    assert!(page.next_older.is_none());
}

#[test]
fn unknown_anchor_and_session_header_are_not_found() {
    let records = (0..3).map(record).collect::<Vec<_>>();
    let (_dir, path) = write_file(&records, false);
    let mut reader = open(&path);
    assert!(matches!(
        reader.read_before_entry("missing", PageLimits::default()),
        Err(PageError::AnchorNotFound)
    ));
    assert!(matches!(
        reader.read_before_entry("s", PageLimits::default()),
        Err(PageError::AnchorNotFound)
    ));
    assert!(matches!(
        reader.read_before_entry("", PageLimits::default()),
        Err(PageError::AnchorNotFound)
    ));
}

#[test]
fn anchor_text_inside_another_record_does_not_match() {
    let mut records = (0..8).map(record).collect::<Vec<_>>();
    records[7]["message"]["content"] = Value::String(r#"{"type":"message","id":"e4"}"#.into());
    let (_dir, path) = write_file(&records, false);
    let page = open(&path)
        .read_before_entry("e4", PageLimits::default())
        .unwrap();
    let raw = page
        .entries
        .iter()
        .map(|e| e.meta.raw.clone())
        .collect::<Vec<_>>();
    assert_eq!(raw, records[..4].to_vec());
}
