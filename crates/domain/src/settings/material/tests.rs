use super::*;

#[test]
fn material_percentages_roundtrip_and_reject_invalid_intensity() {
    for enabled in [false, true] {
        for percent in 0..=100 {
            let intensity = MaterialIntensity::new(percent).unwrap();
            let value = MaterialPreferences { enabled, intensity };
            let json = serde_json::to_value(value).unwrap();
            assert_eq!(json["intensity"], percent);
            assert_eq!(
                serde_json::from_value::<MaterialPreferences>(json).unwrap(),
                value
            );
        }
    }
    assert!(MaterialPreferences::default().enabled);
    assert_eq!(MaterialPreferences::default().intensity.percent(), 72);
    assert!(MaterialIntensity::new(101).is_none());
    for invalid in ["101", "255", "256", "-1", "72.5", "null", r#""unknown""#] {
        let json = format!(r#"{{"enabled":true,"intensity":{invalid}}}"#);
        assert!(
            serde_json::from_str::<MaterialPreferences>(&json).is_err(),
            "{json}"
        );
    }
}
