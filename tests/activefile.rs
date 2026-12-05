use knox_launcher::activefile::{ActiveListError, parse, replace_mods};

#[test]
fn parse_should_round_trip_example() {
    let original = include_str!("fixtures/lists/example.txt");
    let list = parse(original).expect("example parses");

    assert_eq!(list.version, 1);
    assert_eq!(list.mods, ["ZombieBuddy", "CVI"]);
    assert_eq!(list.maps, ["Muldraugh, KY"]);
    assert_eq!(replace_mods(original, &list.mods).expect("rewrite"), original);
}

#[test]
fn replace_mods_should_preserve_maps_and_unknown_block() {
    let original = include_str!("fixtures/lists/unknown_blocks.txt");
    let written =
        replace_mods(original, &["NewMod".to_owned(), "Second".to_owned()]).expect("rewrite");

    assert!(written.contains("custom\n{\n    setting = alpha,\n    other = Muldraugh, KY,\n}\n"));
    assert!(written.contains("maps\n{\n    map = Muldraugh, KY,\n    map = West Point, KY,\n}\n"));
    assert!(written.contains("footer = yes,\n"));
    assert!(!written.contains("mod = Old,"));
}

#[test]
fn parse_should_keep_comma_inside_map_name() {
    let list = parse(include_str!("fixtures/lists/comma_map.txt")).expect("list parses");
    assert_eq!(list.maps, ["Muldraugh, KY"]);
}

#[test]
fn replace_mods_should_keep_crlf() {
    let original = include_str!("fixtures/lists/example_crlf.txt");
    let written = replace_mods(original, &["Only".to_owned()]).expect("rewrite");

    assert!(written.contains("VERSION = 1,\r\n\r\nmods\r\n{\r\n    mod = Only,\r\n}\r\n"));
    assert!(!written.replace("\r\n", "").contains('\n'));
}

#[test]
fn parse_should_reject_missing_version() {
    let err = parse(include_str!("fixtures/lists/missing_version.txt")).expect_err("must fail");
    assert_eq!(err, ActiveListError::MissingVersion);
}

#[test]
fn parse_should_reject_unsupported_version() {
    let err = parse(include_str!("fixtures/lists/unsupported_version.txt")).expect_err("must fail");
    assert_eq!(err, ActiveListError::UnsupportedVersion(2));
}

#[test]
fn parse_should_reject_duplicate_block() {
    let err = parse(include_str!("fixtures/lists/duplicate.txt")).expect_err("must fail");
    assert_eq!(err, ActiveListError::DuplicateBlock("mods".to_owned()));
}

#[test]
fn parse_should_reject_unterminated_block() {
    let err = parse(include_str!("fixtures/lists/unterminated.txt")).expect_err("must fail");
    assert_eq!(err, ActiveListError::UnterminatedBlock("mods".to_owned()));
}

#[test]
fn replace_mods_should_insert_block_before_maps() {
    let original = include_str!("fixtures/lists/no_mods.txt");
    let written = replace_mods(original, &["A".to_owned()]).expect("insert");

    assert_eq!(
        written,
        "VERSION = 1,\n\nmods\n{\n    mod = A,\n}\n\nmaps\n{\n    map = Muldraugh, KY,\n}\n"
    );
}

#[test]
fn replace_mods_should_append_block_when_maps_is_absent() {
    let original = include_str!("fixtures/lists/no_maps.txt");
    let written = replace_mods(original, &["A".to_owned()]).expect("insert");

    assert_eq!(written, "VERSION = 1,\n\nmods\n{\n    mod = A,\n}\n");
}

#[test]
fn replace_mods_with_empty_list_should_leave_empty_block() {
    let original = include_str!("fixtures/lists/example.txt");
    let written = replace_mods(original, &[]).expect("rewrite");

    assert!(written.contains("mods\n{\n}\n"));
    assert!(written.contains("maps\n{\n    map = Muldraugh, KY,\n}\n"));
}

#[test]
fn replace_mods_should_keep_inline_comments_and_dedupe_ids() {
    let original = "VERSION = 1,\n\nmods\n{\n    mod = A, // keep\n    mod = B,\n    mod = A,\n}\n";

    let list = parse(original).expect("list parses");
    assert_eq!(list.mods, ["A", "B"]);

    let written = replace_mods(original, &["B".to_owned(), "A".to_owned()]).expect("rewrite");
    assert_eq!(written, "VERSION = 1,\n\nmods\n{\n    mod = B,\n    mod = A, // keep\n}\n");
}

#[test]
fn replace_mods_should_match_snapshot() {
    let original = include_str!("fixtures/lists/unknown_blocks.txt");
    let written =
        replace_mods(original, &["NewMod".to_owned(), "Second".to_owned()]).expect("rewrite");

    assert_eq!(
        written,
        r#"VERSION = 1,

// kept by hand
custom
{
    setting = alpha,
    other = Muldraugh, KY,
}

mods
{
    mod = NewMod,
    mod = Second,
    // hand note
    tweak = value,
}

maps
{
    map = Muldraugh, KY,
    map = West Point, KY,
}

footer = yes,
"#
    );
}
