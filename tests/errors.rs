//! The error record is `caih`'s own type, not a copy that can drift from it.

use caib::model::{ErrorInfo, ErrorKind};

#[test]
fn a_record_holds_caihs_error_type() {
    let info: caih::ErrorInfo = ErrorInfo::new(ErrorKind::RateLimit);
    let kind: caih::ErrorKind = info.kind;
    assert_eq!(kind.as_str(), "rate_limit");
}
