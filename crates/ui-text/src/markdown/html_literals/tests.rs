//! Toolkit-free semantic assertions retained from the original renderer tests.

#[test]
fn inline_code_mapping_uses_maintained_container_value() {
    let source = "> **before** <b>raw</b> `first\r\n> 中文\r\n> second` *tail*";
    let root = ::markdown::to_mdast(source, &::markdown::ParseOptions::gfm()).unwrap();
    let paragraph = &root.children().unwrap()[0].children().unwrap()[0];
    let mut projection = super::Projection {
        source,
        origin: paragraph.position().unwrap().start.offset,
        text: String::new(),
        pieces: Vec::new(),
        syntax: Vec::new(),
        runs: Vec::new(),
        references: Vec::new(),
    };
    for node in paragraph.children().unwrap() {
        assert!(
            projection.node(node, &super::Marks::default()).is_some(),
            "mapping node {node:?}"
        );
    }
    assert_eq!(
        projection.text,
        "before <b>raw</b> first\r\n中文\r\nsecond tail"
    );
}
