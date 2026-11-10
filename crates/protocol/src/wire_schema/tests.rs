use super::*;

#[test]
fn a_window_accepts_every_schema_between_its_bounds() {
    let window = WireSchemaRange::new(8, 9);
    assert!(!window.contains(7));
    assert!(window.contains(8));
    assert!(window.contains(9));
    assert!(!window.contains(10));
}

#[test]
fn zero_and_inverted_ranges_are_rejected() {
    assert!(WireSchemaRange::new(0, 8).validate().is_err());
    assert!(WireSchemaRange::new(9, 8).validate().is_err());
    assert!(WireSchemaRange::new(8, 9).validate().is_ok());
}

#[test]
fn negotiation_picks_the_highest_common_schema() {
    assert_eq!(
        negotiate_wire_schema(WireSchemaRange::new(8, 9), WireSchemaRange::new(8, 10)),
        Some(9)
    );
    assert_eq!(
        negotiate_wire_schema(WireSchemaRange::new(8, 9), WireSchemaRange::new(8, 9)),
        Some(9)
    );
}

#[test]
fn disjoint_ranges_do_not_negotiate() {
    assert_eq!(
        negotiate_wire_schema(WireSchemaRange::new(8, 8), WireSchemaRange::new(9, 9)),
        None
    );
    let refusal = WireSchemaRefusal::new(WireSchemaRange::new(9, 10), WireSchemaRange::new(8, 8));
    assert_eq!(refusal.supported_min, 9);
    assert_eq!(refusal.supported_max, 10);
    assert_eq!(refusal.received_min, 8);
    assert_eq!(refusal.received_max, 8);
}
