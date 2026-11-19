use super::*;

#[test]
fn hostname_discovery_never_publishes_a_failed_or_truncated_prefix() {
    assert_eq!(decode_hostname(-1, b"host\0"), None);
    assert_eq!(decode_hostname(0, b"host"), None);
    assert_eq!(decode_hostname(0, b"\0"), None);
    assert_eq!(decode_hostname(0, b"host\n\0"), None);
    assert_eq!(decode_hostname(0, b" host\0"), None);
    assert_eq!(decode_hostname(0, &[255, 0]), None);
}

#[test]
fn hostname_discovery_keeps_complete_utf8_and_exact_byte_bounds() {
    assert_eq!(
        decode_hostname(0, "工作机\0".as_bytes()),
        Some("工作机".into())
    );
    let mut limit = vec![b'a'; 255];
    limit.push(0);
    assert_eq!(decode_hostname(0, &limit), Some("a".repeat(255)));
    limit.insert(0, b'a');
    assert_eq!(decode_hostname(0, &limit), None);
}
