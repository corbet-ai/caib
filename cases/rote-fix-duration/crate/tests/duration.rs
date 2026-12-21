use duration_parse::parse_duration;

#[test]
fn seconds() {
    assert_eq!(parse_duration("90s"), Some(90));
}

#[test]
fn minutes_and_hours_add_up() {
    assert_eq!(parse_duration("1h30m"), Some(5400));
    assert_eq!(parse_duration("2m"), Some(120));
}

#[test]
fn surrounding_blanks_are_ignored() {
    assert_eq!(parse_duration("  45s "), Some(45));
}

#[test]
fn a_number_without_a_unit_is_refused() {
    assert_eq!(parse_duration("90"), None);
}

#[test]
fn an_unknown_unit_is_refused() {
    assert_eq!(parse_duration("5x"), None);
}

#[test]
fn empty_text_is_refused() {
    assert_eq!(parse_duration(""), None);
    assert_eq!(parse_duration("   "), None);
}
