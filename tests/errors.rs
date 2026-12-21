//! The error record is `caih`'s own type, not a copy that can drift from it.

use caib::model::{ErrorInfo, ErrorKind};

#[test]
fn a_record_holds_caihs_error_type() {
    let info: caih::ErrorInfo = ErrorInfo::new(ErrorKind::RateLimit);
    let kind: caih::ErrorKind = info.kind;
    assert_eq!(kind.as_str(), "rate_limit");
}

/// A record written by a newer program is read, not refused with its whole file, and keeps
/// its numbers when written back.
#[test]
fn a_record_with_a_refusal_or_a_later_kind_is_read() {
    for (name, read, written) in [
        // `caih` writes a refusal under the old name until every reader knows the new one.
        ("unsupported", "unsupported", "harness_error"),
        ("a_later_kind", "other", "a_later_kind"),
    ] {
        let line = format!(
            r#"{{"ts":1,"case":"c","bucket":"rote","source":"s","model":"m","pass":false,
            "seconds":1.0,"detail":"d",
            "error":{{"kind":"{name}","http_status":400,"retry_after_secs":7}}}}"#
        );
        let record: caib::eval::Record = serde_json::from_str(&line).expect("record");
        assert_eq!(record.error.expect("error").kind.as_str(), read);
        let back = serde_json::to_value(&record).expect("serialize");
        assert_eq!(
            back["error"],
            serde_json::json!({"kind": written, "http_status": 400, "retry_after_secs": 7})
        );
    }
}
