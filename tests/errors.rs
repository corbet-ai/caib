//! The error record is `caih`'s own type, not a copy that can drift from it.

use caib::model::{ErrorInfo, ErrorKind};

#[test]
fn a_record_holds_caihs_error_type() {
    let info: caih::ErrorInfo = ErrorInfo::new(ErrorKind::RateLimit);
    let kind: caih::ErrorKind = info.kind;
    assert_eq!(kind.as_str(), "rate_limit");
}

/// A record written by a newer program is read, not refused with its whole file.
#[test]
fn a_record_with_a_refusal_or_a_later_kind_is_read() {
    for (name, kind) in [("unsupported", "unsupported"), ("a_later_kind", "other")] {
        let line = format!(
            r#"{{"ts":1,"case":"c","bucket":"rote","source":"s","model":"m","pass":false,
            "seconds":1.0,"detail":"d","error":{{"kind":"{name}","http_status":400}}}}"#
        );
        let record: caib::eval::Record = serde_json::from_str(&line).expect("record");
        assert_eq!(record.error.expect("error").kind.as_str(), kind);
    }
}
