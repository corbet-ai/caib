//! `pool/poolcache` against a made-up `curl`.

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::Command;

/// What the probe prints and how many chat calls it made when answered with `first` and `second`.
fn probe(first: &str, second: &str) -> (String, usize) {
    let dir = tempfile::tempdir().unwrap();
    let curl = dir.path().join("curl");
    let calls_file = dir.path().join("calls");
    std::fs::write(
        &curl,
        format!(
            r#"#!/bin/sh
cat >/dev/null # as curl does, else the writer of the pipe fails
case "$*" in
  *auth/login*) echo '{{"token":"t"}}' ;;
  *api-key*) echo '{{"apiKey":"k"}}' ;;
  *) if [ -e "{dir}/called" ]; then echo x >> "{calls}"; echo '{second}'; else : > "{dir}/called"; echo x >> "{calls}"; echo '{first}'; fi ;;
esac
"#,
            dir = dir.path().display(),
            calls = calls_file.display(),
        ),
    )
    .unwrap();
    std::fs::set_permissions(&curl, std::fs::Permissions::from_mode(0o755)).unwrap();
    let path = format!(
        "{}:{}",
        dir.path().display(),
        std::env::var("PATH").unwrap()
    );
    let out = Command::new("bash")
        .arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("pool/poolcache"))
        .arg("m")
        .env("PATH", path)
        .env("POOL_SETTINGS", dir.path().join("none"))
        .env("FLA_BASE_URL", "http://pool.invalid")
        .env("CLAUDE_FLA_EMAIL", "a@example.org")
        .env("CLAUDE_FLA_PASSWORD", "p")
        .output()
        .unwrap();
    assert!(
        out.status.success(),
        "{}",
        String::from_utf8_lossy(&out.stderr)
    );
    let calls = std::fs::read_to_string(&calls_file)
        .map(|s| s.lines().count())
        .unwrap_or(0);
    (String::from_utf8(out.stdout).unwrap(), calls)
}

#[test]
fn a_refused_first_call_gives_no_figure() {
    let ok_second = r#"{"usage":{"prompt_tokens":100,"prompt_tokens_details":{"cached_tokens":50}},"model":"m"}"#;
    let (line, calls) = probe(r#"{"error":"429"}"#, ok_second);
    assert!(line.contains("no answer on call 1"), "{line}");
    assert_eq!(calls, 1, "{line}");

    let (line, calls) = probe("not json", ok_second);
    assert!(line.contains("no answer on call 1"), "{line}");
    assert_eq!(calls, 1, "{line}");

    let (line, calls) = probe(r#"{"usage":{"prompt_tokens":100}}"#, r#"{"error":"429"}"#);
    assert!(line.contains("no answer on call 2"), "{line}");
    assert_eq!(calls, 2, "{line}");

    let (line, calls) = probe(r#"{"usage":{"prompt_tokens":100}}"#, ok_second);
    assert!(line.contains("share=50.0%"), "{line}");
    assert_eq!(calls, 2, "{line}");
}
