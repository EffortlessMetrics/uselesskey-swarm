// Cucumber's {string} accepts empty strings and escaped quotes, but passes
// escape sequences through verbatim. Preserve literal whitespace too.
pub(super) fn from_step(label: String) -> String {
    if label.contains('\\') {
        serde_json::from_str(&format!(r#""{label}""#)).unwrap_or(label)
    } else {
        label
    }
}

#[test]
fn step_labels_preserve_empty_strings_whitespace_and_escapes() {
    for raw in ["", " ", "\t", "  tab\t", "ключ-тест", "🔑"] {
        assert_eq!(from_step(raw.to_owned()), raw);
    }
    assert_eq!(from_step(r#"a\"b"#.to_owned()), "a\"b");
    assert_eq!(from_step(r"line1\nline2".to_owned()), "line1\nline2");
    assert_eq!(from_step(r"literal\\n".to_owned()), r"literal\n");
}
