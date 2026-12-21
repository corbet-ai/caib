//! Plain-data mirrors of the harness error types and the catalog offer view, so that this
//! crate stays free of those dependencies while the `cai` root keeps the real types on the
//! production path and passes them across a plain-data seam.

use std::fmt;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

use crate::gate::RunOutcome;

/// Confidential data zone (mirror of `m/src/data.rs::Zone`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Zone {
    Public,
    Private,
    Confidential,
}

impl Zone {
    pub fn as_str(self) -> &'static str {
        match self {
            Zone::Public => "public",
            Zone::Private => "private",
            Zone::Confidential => "confidential",
        }
    }
}

impl fmt::Display for Zone {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// How the brief is passed to a subprocess (mirror of `m/src/data.rs::BriefVia`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum BriefVia {
    #[default]
    Stdin,
    FileArg,
}

/// Harness stdout format (mirror of `h/src/harness.rs::Output`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum OutputFormat {
    /// Plain text on stdout; no token counts.
    #[default]
    Text,
    /// Claude Code `--output-format json`: `result` and `usage`.
    ClaudeJson,
    /// `agy --output-format json`: `response` and `usage`.
    AgyJson,
    /// `opencode run --format json`: JSON event lines; usage/cost read when reported.
    OpencodeJson,
}

impl OutputFormat {
    pub fn as_str(self) -> &'static str {
        match self {
            OutputFormat::Text => "text",
            OutputFormat::ClaudeJson => "claude-json",
            OutputFormat::AgyJson => "agy-json",
            OutputFormat::OpencodeJson => "opencode-json",
        }
    }
}

impl fmt::Display for OutputFormat {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// The only `Offer` fields `eval` reads, copied into a plain-data view.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OfferView {
    pub account: String,
    pub model: String,
    pub access_id: String,
    pub runnable: bool,
    pub argv: Vec<String>,
    pub output: String,
    pub timeout_secs: u64,
    pub brief_via: BriefVia,
    pub zones: Vec<Zone>,
}

/// The only `Parsed` fields `eval` reads; `cost`/`reset_at_epoch` are never used here.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ParsedView {
    pub response: String,
    pub tokens_in: Option<u64>,
    pub tokens_out: Option<u64>,
    pub tokens_cached: Option<u64>,
    pub error: Option<ErrorInfo>,
}

/// Closed set of error categories recorded in JSONL logs, observation caches, and stdout.
/// Copied field-for-field from `h/src/error.rs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorKind {
    StartFailed,
    TimedOut,
    NonZeroExit,
    KilledBySignal,
    RateLimit,
    PaymentRequired,
    QuotaExceeded,
    AuthError,
    NetworkError,
    HarnessError,
    Unparsable,
    GateFailed,
    GateTimedOut,
    GateStartFailed,
    ObserverMissingBinary,
    ObserverMisconfigured,
    ObserverTaskFailed,
    ObserverProviderMissing,
    ObserverGroupMissing,
    ObserverProviderError,
    ObserverRefreshFailed,
}

impl ErrorKind {
    pub fn as_str(self) -> &'static str {
        match self {
            ErrorKind::StartFailed => "start_failed",
            ErrorKind::TimedOut => "timed_out",
            ErrorKind::NonZeroExit => "non_zero_exit",
            ErrorKind::KilledBySignal => "killed_by_signal",
            ErrorKind::RateLimit => "rate_limit",
            ErrorKind::PaymentRequired => "payment_required",
            ErrorKind::QuotaExceeded => "quota_exceeded",
            ErrorKind::AuthError => "auth_error",
            ErrorKind::NetworkError => "network_error",
            ErrorKind::HarnessError => "harness_error",
            ErrorKind::Unparsable => "unparsable",
            ErrorKind::GateFailed => "gate_failed",
            ErrorKind::GateTimedOut => "gate_timed_out",
            ErrorKind::GateStartFailed => "gate_start_failed",
            ErrorKind::ObserverMissingBinary => "observer_missing_binary",
            ErrorKind::ObserverMisconfigured => "observer_misconfigured",
            ErrorKind::ObserverTaskFailed => "observer_task_failed",
            ErrorKind::ObserverProviderMissing => "observer_provider_missing",
            ErrorKind::ObserverGroupMissing => "observer_group_missing",
            ErrorKind::ObserverProviderError => "observer_provider_error",
            ErrorKind::ObserverRefreshFailed => "observer_refresh_failed",
        }
    }

    pub fn is_specific(self) -> bool {
        matches!(
            self,
            ErrorKind::RateLimit
                | ErrorKind::PaymentRequired
                | ErrorKind::QuotaExceeded
                | ErrorKind::AuthError
                | ErrorKind::NetworkError
        )
    }

    /// True when the source reported that this offer is exhausted or rate-limited right now.
    pub fn is_exhaustion(self) -> bool {
        matches!(
            self,
            ErrorKind::QuotaExceeded | ErrorKind::RateLimit | ErrorKind::PaymentRequired
        )
    }
}

impl fmt::Display for ErrorKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Structured error record: enum kind plus optional process exit code or unparsable byte length.
/// Contains no string fields by construction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct ErrorInfo {
    pub kind: ErrorKind,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exit_code: Option<i32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<usize>,
}

impl ErrorInfo {
    pub const fn new(kind: ErrorKind) -> Self {
        Self {
            kind,
            exit_code: None,
            length: None,
        }
    }

    pub const fn with_exit_code(kind: ErrorKind, exit_code: Option<i32>) -> Self {
        Self {
            kind,
            exit_code,
            length: None,
        }
    }

    pub const fn unparsable(length: usize) -> Self {
        Self {
            kind: ErrorKind::Unparsable,
            exit_code: None,
            length: Some(length),
        }
    }
}

impl fmt::Display for ErrorInfo {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.kind.as_str())?;
        if let Some(code) = self.exit_code {
            write!(f, " (exit {code})")?;
        }
        if let Some(len) = self.length {
            write!(f, " (len={len})")?;
        }
        Ok(())
    }
}

/// Map a numeric status/error code to a specific `ErrorKind` when recognized.
pub fn classify_http_code(code: u64) -> Option<ErrorKind> {
    match code {
        429 => Some(ErrorKind::RateLimit),
        402 => Some(ErrorKind::PaymentRequired),
        401 | 403 => Some(ErrorKind::AuthError),
        _ => None,
    }
}

/// Inspect raw text ONLY to classify it into a fixed `ErrorKind`. Never returns any slice of
/// `text`.
pub fn classify_text_kind(text: &str) -> Option<ErrorKind> {
    let lower = text.to_ascii_lowercase();
    if lower.contains("connection refused")
        || lower.contains("timed out")
        || lower.contains("timeout")
        || lower.contains("dns")
        || lower.contains("network")
    {
        Some(ErrorKind::NetworkError)
    } else if lower.contains("429")
        || lower.contains("rate limit")
        || lower.contains("rate_limit")
        || lower.contains("too many requests")
        || lower.contains("overloaded")
    {
        Some(ErrorKind::RateLimit)
    } else if lower.contains("402")
        || lower.contains("payment required")
        || lower.contains("insufficient balance")
        || lower.contains("no balance")
    {
        Some(ErrorKind::PaymentRequired)
    } else if lower.contains("provider.quota")
        || lower.contains("quota")
        || lower.contains("usage limit")
        || lower.contains("limit reached")
        || lower.contains("resource_exhausted")
        || lower.contains("insufficient_quota")
        || lower.contains("out of credits")
        || lower.contains("credit limit")
        || lower.contains("daily limit")
        || lower.contains("weekly limit")
        || lower.contains("5-hour limit")
        || lower.contains("five-hour limit")
        || lower.contains("exhausted")
        || lower.contains("refused")
    {
        Some(ErrorKind::QuotaExceeded)
    } else if lower.contains("401")
        || lower.contains("403")
        || lower.contains("unauthorized")
        || lower.contains("forbidden")
        || lower.contains("invalid api key")
        || lower.contains("authentication")
    {
        Some(ErrorKind::AuthError)
    } else {
        None
    }
}

/// Classify a non-zero exit (or signal kill) + stderr into a fixed `ErrorInfo`.
pub fn classify_exit(code: Option<i32>, stderr: &str) -> ErrorInfo {
    if let Some(kind) = classify_text_kind(stderr) {
        return ErrorInfo::with_exit_code(kind, code);
    }
    match code {
        Some(c) => ErrorInfo::with_exit_code(ErrorKind::NonZeroExit, Some(c)),
        None => ErrorInfo::new(ErrorKind::KilledBySignal),
    }
}

/// Combine subprocess outcome and parsed harness error into a single structured `ErrorInfo`.
pub fn classify_outcome(out: &RunOutcome, parsed_error: Option<ErrorInfo>) -> Option<ErrorInfo> {
    if out.timed_out {
        return Some(ErrorInfo::new(ErrorKind::TimedOut));
    }
    if out.code != Some(0) {
        let exit_err = classify_exit(out.code, &out.stderr);
        if exit_err.kind.is_specific() {
            return Some(exit_err);
        }
        if let Some(pe) = parsed_error
            && pe.kind.is_specific()
        {
            return Some(ErrorInfo::with_exit_code(pe.kind, out.code));
        }
        if let Some(stdout_kind) = classify_text_kind(&out.stdout) {
            return Some(ErrorInfo::with_exit_code(stdout_kind, out.code));
        }
        return Some(exit_err);
    }
    parsed_error
}

/// Single-pass expansion of `{model}` and `{brief_file}` (never brief contents); forbids `{brief}`.
pub fn expand_argv_model_and_file(
    argv: &[String],
    model: &str,
    brief_file: Option<&str>,
) -> Result<Vec<String>> {
    let mut out = Vec::with_capacity(argv.len());
    for arg in argv {
        let mut buf = String::with_capacity(arg.len());
        let mut rest = arg.as_str();
        while let Some(i) = rest.find('{') {
            buf.push_str(&rest[..i]);
            let after = &rest[i + 1..];
            if let Some(m) = after.strip_prefix("model}") {
                buf.push_str(model);
                rest = m;
            } else if let Some(bf) = after.strip_prefix("brief_file}") {
                match brief_file {
                    Some(path) => buf.push_str(path),
                    None => buf.push_str("{brief_file}"),
                }
                rest = bf;
            } else if after.starts_with("brief}") {
                bail!("forbidden placeholder {{brief}} in argv");
            } else {
                buf.push('{');
                rest = after;
            }
        }
        buf.push_str(rest);
        out.push(buf);
    }
    Ok(out)
}

/// Parse a harness output format string (same mapping as `eval.rs` today).
pub fn parse_output_format(s: &str) -> OutputFormat {
    match s {
        "claude-json" => OutputFormat::ClaudeJson,
        "agy-json" => OutputFormat::AgyJson,
        "opencode-json" => OutputFormat::OpencodeJson,
        _ => OutputFormat::Text,
    }
}
