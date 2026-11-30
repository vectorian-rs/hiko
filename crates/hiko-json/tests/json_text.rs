use hiko_json::{ErrorKind, Limits, OwnedReader, Reader, Scratch};

#[test]
fn both_frontends_preserve_selected_source_and_trim_only_outer_whitespace() {
    for selected in [
        "null",
        "true",
        "-0",
        "1.00",
        "1e99999",
        "184467440737095516160",
        r#""\u0061🙂""#,
        "[]",
        "{}",
        r#"{ "\u006b": [1.00, -0, 184467440737095516160], "k":2,"k":3 }"#,
    ] {
        let input = format!(" \t\r\n{selected} \n\t");
        let mut scratch = Scratch::default();
        let mut lending = Reader::new(input.as_bytes(), &mut scratch, Limits::default()).unwrap();
        let copy = lending.root().unwrap().json_text().unwrap();
        assert_eq!(copy, selected);
        lending.finish().unwrap();
        assert_eq!(copy, selected); // Input borrow is independent of the guard.
        let mut owned = OwnedReader::new(input.clone().into(), Limits::default()).unwrap();
        let caps = owned.capacities();
        assert_eq!(owned.read_json_text().unwrap(), selected);
        owned.finish().unwrap();
        assert_eq!(owned.capacities(), caps);
        assert_eq!(owned.stats().float_conversions, 0);
    }
}

#[test]
fn nested_values_resume_once_and_cached_array_peek_delimits_the_token() {
    let mut r = OwnedReader::new(
        r#"[  {"a":1,"a":2} , "\u0062", 1.00 ]"#.into(),
        Limits::default(),
    )
    .unwrap();
    r.begin_array().unwrap();
    for expected in [r#"{"a":1,"a":2}"#, r#""\u0062""#, "1.00"] {
        assert!(r.next_item().unwrap());
        assert_eq!(r.read_json_text().unwrap(), expected);
    }
    assert!(!r.next_item().unwrap());
    r.finish().unwrap();
    let mut scratch = Scratch::default();
    let mut r = Reader::new(
        br#"{"key": [1, 2], "tail":null}"#,
        &mut scratch,
        Limits::default(),
    )
    .unwrap();
    let mut object = r.root().unwrap().object().unwrap();
    let mut field = object.next_field().unwrap().unwrap();
    assert_eq!(field.key(), "key");
    assert_eq!(field.value().unwrap().json_text().unwrap(), "[1, 2]");
    drop(field);
    object.finish().unwrap();
    r.finish().unwrap();
}

#[test]
fn selected_validation_depth_and_unread_suffix_remain_distinct() {
    for text in ["[1,]", "{\"x\":}", r#""\uD800""#, r#""\x""#] {
        let mut r = OwnedReader::new(text.into(), Limits::default()).unwrap();
        assert!(r.read_json_text().is_err(), "{text}");
        assert_eq!(r.kind().unwrap_err().kind, ErrorKind::Poisoned);
    }
    for n in [127, 128, 129] {
        let text = format!("{}0{}", "[".repeat(n), "]".repeat(n));
        let mut r = OwnedReader::new(text.clone().into(), Limits::default()).unwrap();
        assert_eq!(r.read_json_text().is_ok(), n <= 128);
    }
    let mut r = OwnedReader::new(" 1 false".into(), Limits::default()).unwrap();
    assert_eq!(r.read_json_text().unwrap(), "1");
    assert_eq!(r.finish().unwrap_err().offset, 3);
    let mut r = OwnedReader::new("null".into(), Limits::default()).unwrap();
    assert_eq!(r.read_json_text().unwrap(), "null");
    assert_eq!(r.read_json_text().unwrap_err().kind, ErrorKind::Consumed);
}
