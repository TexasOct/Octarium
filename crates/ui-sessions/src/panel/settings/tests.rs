use super::grouped_tokens;
#[test]
fn token_counts_are_grouped_in_threes() {
    assert_eq!(grouped_tokens(0), "0");
    assert_eq!(grouped_tokens(999), "999");
    assert_eq!(grouped_tokens(1000), "1,000");
    assert_eq!(grouped_tokens(81635), "81,635");
    assert_eq!(grouped_tokens(1000000), "1,000,000");
}
