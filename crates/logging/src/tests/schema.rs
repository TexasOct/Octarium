use crate::{
    EventSpec, FieldKind, FieldSpec, Level, LogContext,
    event::{EventFields, MAX_RECORD_BYTES},
    record::render,
};

#[test]
fn schema_rejects_ambiguous_fields_controls_and_error_suppression() {
    static DUPLICATES: EventSpec = EventSpec::new(
        "octarium::app",
        Level::Info,
        "app.ready",
        "Application ready",
        &[
            FieldSpec::new("count", FieldKind::Unsigned),
            FieldSpec::new("count", FieldKind::Boolean),
        ],
    );
    assert!(DUPLICATES.validate().is_err());
    let injection = EventSpec::new(
        "octarium::app",
        Level::Info,
        "app.ready",
        "Application\nSECRET",
        &[],
    );
    assert!(injection.validate().is_err());
    let error = EventSpec::new(
        "octarium::app",
        Level::Error,
        "app.failed",
        "Application failed",
        &[],
    )
    .with_advisory_limit();
    assert!(error.validate().is_err());
    let event = EventSpec::new(
        "octarium::app",
        Level::Info,
        "app.ready",
        "Application ready",
        &[],
    );
    assert!(crate::validate_inventory(&[&event]).is_ok());
    assert_eq!(
        crate::validate_inventory(&[&event, &event]),
        Err(crate::SchemaError::DuplicateEvent)
    );
}

#[test]
fn serde_writer_respects_exact_buffer_limits_before_allocating_past_them() {
    use std::io::Write;

    use crate::record::BoundedBuffer;

    let mut exact = BoundedBuffer::with_limit(5);
    serde_json::to_writer(&mut exact, "abc").unwrap();
    assert!(exact.write_all(b"\n").is_err());
    assert_eq!(exact.into_inner(), b"\"abc\"");
    let mut short = BoundedBuffer::with_limit(4);
    assert!(serde_json::to_writer(&mut short, "abc").is_err());
    assert!(short.into_inner().len() <= 4);
}

#[test]
fn serialization_rejects_oversize_without_invalid_partial_json() {
    const NAME: &str = "xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx";
    static LARGE: EventSpec = EventSpec::new(
        NAME,
        Level::Info,
        NAME,
        NAME,
        &[
            FieldSpec::new("a", FieldKind::Label(&[NAME])),
            FieldSpec::new("b", FieldKind::Label(&[NAME])),
            FieldSpec::new("c", FieldKind::Label(&[NAME])),
            FieldSpec::new("d", FieldKind::Label(&[NAME])),
            FieldSpec::new("e", FieldKind::Label(&[NAME])),
            FieldSpec::new("f", FieldKind::Label(&[NAME])),
            FieldSpec::new("g", FieldKind::Label(&[NAME])),
            FieldSpec::new("h", FieldKind::Label(&[NAME])),
            FieldSpec::new("i", FieldKind::Label(&[NAME])),
            FieldSpec::new("j", FieldKind::Label(&[NAME])),
            FieldSpec::new("k", FieldKind::Label(&[NAME])),
            FieldSpec::new("l", FieldKind::Label(&[NAME])),
            FieldSpec::new("m", FieldKind::Label(&[NAME])),
            FieldSpec::new("n", FieldKind::Label(&[NAME])),
            FieldSpec::new("o", FieldKind::Label(&[NAME])),
            FieldSpec::new("p", FieldKind::Label(&[NAME])),
            FieldSpec::new("q", FieldKind::Label(&[NAME])),
            FieldSpec::new("r", FieldKind::Label(&[NAME])),
            FieldSpec::new("s", FieldKind::Label(&[NAME])),
            FieldSpec::new("t", FieldKind::Label(&[NAME])),
            FieldSpec::new("u", FieldKind::Label(&[NAME])),
            FieldSpec::new("v", FieldKind::Label(&[NAME])),
            FieldSpec::new("w", FieldKind::Label(&[NAME])),
            FieldSpec::new("x", FieldKind::Label(&[NAME])),
        ],
    );
    assert!(LARGE.validate().is_ok());
    let mut fields = EventFields::new(&LARGE);
    for field in LARGE.fields() {
        fields.label(field.name(), NAME);
    }
    let record = render(
        &LARGE,
        &fields,
        &LogContext::new(),
        1,
        "run-0-1-00000000000000000000000000000000",
        0,
        crate::ProcessRole::Client,
    );
    if let Some(record) = record {
        assert!(record.json.len() <= MAX_RECORD_BYTES);
        serde_json::from_slice::<serde_json::Value>(&record.json).unwrap();
    }
    // A maximal safe context pushes the same schema over the 4 KiB envelope limit.
    let ids = crate::identity::Identities::new([1; 32]);
    let reference = ids
        .reference(crate::IdentityKind::Session, None, "secret")
        .unwrap();
    let mut context = LogContext::new();
    for kind in [
        crate::IdentityKind::Service,
        crate::IdentityKind::Workspace,
        crate::IdentityKind::Session,
        crate::IdentityKind::RuntimeOwner,
        crate::IdentityKind::Operation,
        crate::IdentityKind::Request,
        crate::IdentityKind::RpcRequest,
    ] {
        context = context.with_reference(kind, reference.clone());
    }
    context = context.with_generation(u64::MAX).with_observation(
        reference,
        u64::MAX,
        crate::EventSource::Supervisor,
    );
    assert!(
        render(
            &LARGE,
            &fields,
            &context,
            1,
            "run-0-1-00000000000000000000000000000000",
            0,
            crate::ProcessRole::Client,
        )
        .is_none()
    );
}

#[test]
fn shared_version_shape_validation_keeps_existing_grammar_and_bounds() {
    for version in ["unknown", "v22.1.0", "1.4.2", "2.0.0-rc.1+build_2"] {
        assert!(crate::is_valid_version(version));
    }
    for version in [
        "",
        "v",
        "PRIVATE_VERSION",
        "1.2\nPRIVATE",
        "\u{1b}[31m1.2",
        "1/2",
        "1 2",
    ] {
        assert!(!crate::is_valid_version(version));
    }
    assert!(crate::is_valid_version(&format!("1{}", "a".repeat(62))));
    assert!(!crate::is_valid_version(&format!("1{}", "a".repeat(63))));
}
