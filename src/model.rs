//! The types a run is described and recorded with: the zone of `caiz`, the error record of
//! `caih`, and plain-data views of an offer and of a parsed reply, which the `cai` root
//! passes across.

use std::fmt;

use anyhow::{Result, bail};
use serde::{Deserialize, Serialize};

/// The family's data confidentiality zone, owned by `caiz`.
pub use caiz::Zone;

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

/// The harness error record and its classification, owned by `caih`.
pub use caih::error::{
    ErrorInfo, ErrorKind, classify_exit, classify_http_code, classify_outcome, classify_text_kind,
};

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
