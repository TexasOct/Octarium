use super::context_usage::compact_tokens;
#[test]
fn token_counts_use_compact_units() {
    assert_eq!(compact_tokens(0), "0");
    assert_eq!(compact_tokens(999), "999");
    assert_eq!(compact_tokens(1_000), "1K");
    assert_eq!(compact_tokens(81_635), "81.6K");
    assert_eq!(compact_tokens(100_000), "100K");
    assert_eq!(compact_tokens(801_254), "801K");
    assert_eq!(compact_tokens(922_000), "922K");
    assert_eq!(compact_tokens(999_999), "1M");
    assert_eq!(compact_tokens(1_000_000), "1M");
    assert_eq!(compact_tokens(1_200_000), "1.2M");
}
