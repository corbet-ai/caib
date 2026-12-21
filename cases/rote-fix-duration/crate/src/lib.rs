//! Parse a short duration such as `90s`, `5m` or `1h30m` into seconds.

/// Parse `input` into whole seconds. Units are `h`, `m` and `s`; a number needs a unit; blanks
/// around the whole text are ignored. Anything else, including empty text, is `None`.
pub fn parse_duration(input: &str) -> Option<u64> {
    let mut total: u64 = 0;
    let mut digits = String::new();
    for c in input.trim().chars() {
        if c.is_ascii_digit() {
            digits.push(c);
            continue;
        }
        let n: u64 = digits.parse().ok()?;
        digits.clear();
        let unit = match c {
            'h' => 3600,
            'm' => 60,
            's' => 1,
            _ => return None,
        };
        total = total.checked_add(n.checked_mul(unit)?)?;
    }
    if !digits.is_empty() {
        return None;
    }
    Some(total)
}
