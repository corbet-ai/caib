//! `cai eval`: prepare a known-answer case in a scratch copy and grade an admitted harness run.
//!
//! Security & integrity invariants:
//! - No harness can be started from `caib` directly: harness execution happens strictly through
//!   the admission-and-reservation path in `cai::run`.
//! - Brief is written to a private temp file (mode 0600) outside the scratch dir and delivered via
//!   stdin or `{brief_file}` path (never in argv).
//! - Errors are structured `ErrorInfo` enums only (no free text, no raw stderr, no response text).
//! - `pass` is true ONLY when the gate passes AND exit code == 0 AND no timeout AND no harness error.

use std::ffi::OsString;
use std::io::{ErrorKind, Write};
use std::os::unix::fs::PermissionsExt;
use std::path::{Component, Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};
use serde::{Deserialize, Serialize};
use walkdir::WalkDir;

use crate::case::{Case, FileSpec, expand_env};
use crate::gate::{self, RunOutcome};
use crate::model::{
    BriefVia, ErrorInfo, OfferView, ParsedView, Zone, classify_outcome, expand_argv_model_and_file,
};

/// One line of `b/results.jsonl`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Record {
    pub ts: u64,
    pub case: String,
    pub bucket: String,
    pub source: String,
    pub model: String,
    pub pass: bool,
    pub seconds: f64,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_in: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_out: Option<u64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tokens_cached: Option<u64>,
    pub detail: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<ErrorInfo>,
}

/// Write `text` to a mode-0600 file inside a fresh temp dir (outside the model's cwd).
pub fn write_brief_file(text: &str) -> Result<(tempfile::TempDir, PathBuf)> {
    let dir = tempfile::tempdir().context("brief temp dir")?;
    let path = dir.path().join("brief.txt");
    let mut f = std::fs::File::create(&path)?;
    let mut perms = f.metadata()?.permissions();
    perms.set_mode(0o600);
    std::fs::set_permissions(&path, perms)?;
    f.write_all(text.as_bytes())?;
    Ok((dir, path))
}

pub use crate::model::parse_output_format;

pub fn stage(spec: &FileSpec, case_dir: &Path, scratch: &Path) -> Result<()> {
    let from = expand_env(&spec.from)?;
    let from = if Path::new(&from).is_absolute() {
        PathBuf::from(from)
    } else {
        case_dir.join(from)
    };
    if spec.to.starts_with('/') || spec.to.split('/').any(|p| p == "..") {
        bail!(
            "files.to must stay inside the scratch directory: {}",
            spec.to
        );
    }
    let to = scratch.join(&spec.to);
    if from.is_file() {
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let dest = if spec.to.ends_with('/') || to.is_dir() {
            std::fs::create_dir_all(&to)?;
            to.join(from.file_name().context("file name")?)
        } else {
            to
        };
        std::fs::copy(&from, &dest).with_context(|| format!("copy {}", from.display()))?;
        return Ok(());
    }
    if !from.is_dir() {
        bail!("case material {} does not exist", from.display());
    }
    std::fs::create_dir_all(&to)?;
    let walker = WalkDir::new(&from)
        .follow_links(false)
        .into_iter()
        .filter_entry(|e| {
            let n = e.file_name().to_str().unwrap_or("");
            !(e.depth() > 0 && e.file_type().is_dir() && (n == "target" || n == "node_modules"))
        });
    for entry in walker {
        let entry = entry?;
        let rel = entry.path().strip_prefix(&from)?;
        let dest = to.join(rel);
        let ft = entry.file_type();
        if ft.is_dir() {
            std::fs::create_dir_all(&dest)?;
        } else if ft.is_symlink() {
            let target = std::fs::read_link(entry.path())?;
            std::os::unix::fs::symlink(target, &dest)?;
        } else {
            std::fs::copy(entry.path(), &dest)?;
        }
    }
    links_stay_inside(scratch)
}

/// Refuse a link that leaves the scratch directory or loops. Targets that do not exist yet
/// stay allowed as long as they resolve strictly inside `scratch` (later `[[files]]` entries
/// may provide them, and `filter_entry` strips `target`/`node_modules`).
fn links_stay_inside(scratch: &Path) -> Result<()> {
    let root = scratch.canonicalize()?;
    for entry in WalkDir::new(&root) {
        let entry = entry?;
        if entry.path_is_symlink() && !link_stays_inside(&root, entry.path())? {
            bail!(
                "case material links outside the scratch directory: {}",
                entry.path().strip_prefix(&root)?.display()
            );
        }
    }
    Ok(())
}

enum Step {
    Parent,
    Name(OsString),
}

fn push_relative(stack: &mut Vec<Step>, path: &Path) -> bool {
    let mut parts = Vec::new();
    for comp in path.components() {
        match comp {
            Component::Prefix(_) | Component::RootDir => return false,
            Component::CurDir => {}
            Component::ParentDir => parts.push(Step::Parent),
            Component::Normal(name) => parts.push(Step::Name(name.to_os_string())),
        }
    }
    stack.extend(parts.into_iter().rev());
    true
}

fn link_stays_inside(root: &Path, link: &Path) -> Result<bool> {
    let mut stack = Vec::new();
    if !push_relative(&mut stack, link.strip_prefix(root)?) {
        return Ok(false);
    }
    let mut cur: Vec<OsString> = Vec::new();
    let mut hops = 0;
    while let Some(step) = stack.pop() {
        match step {
            Step::Parent => {
                if cur.pop().is_none() {
                    return Ok(false);
                }
            }
            Step::Name(name) => {
                cur.push(name);
                let mut disk = root.to_path_buf();
                disk.extend(&cur);
                match std::fs::read_link(&disk) {
                    Ok(target) => {
                        hops += 1;
                        if hops > 40 {
                            return Ok(false);
                        }
                        cur.pop();
                        if !push_relative(&mut stack, &target) {
                            return Ok(false);
                        }
                    }
                    Err(err)
                        if matches!(
                            err.kind(),
                            ErrorKind::InvalidInput
                                | ErrorKind::NotFound
                                | ErrorKind::NotADirectory
                        ) => {}
                    Err(err) => return Err(err.into()),
                }
            }
        }
    }
    Ok(true)
}

/// Validated, staged benchmark case ready for admitted harness execution.
pub struct PreparedCase {
    _scratch: tempfile::TempDir,
    _brief_dir: tempfile::TempDir,
    scratch_path: PathBuf,
    brief_path: PathBuf,
    pub argv: Vec<String>,
    pub use_stdin: bool,
    pub timeout_secs: u64,
}

impl PreparedCase {
    pub fn scratch_path(&self) -> &Path {
        &self.scratch_path
    }

    pub fn stdin_file(&self) -> Option<&Path> {
        self.use_stdin.then_some(self.brief_path.as_path())
    }
}

/// Validate zone/runnability, stage scratch files, write the mode-0600 brief file, and expand
/// argv. Does NOT start any harness.
pub fn prepare_case(
    offer: &OfferView,
    case: &Case,
    timeout_override: Option<u64>,
) -> Result<PreparedCase> {
    if case.private && !offer.zones.contains(&Zone::Private) {
        bail!(
            "case {} is private material and account {} does not allow private zone: refused",
            case.id,
            offer.account
        );
    }
    if !offer.runnable || offer.argv.is_empty() {
        bail!(
            "offer {}/{} ({}) is not runnable",
            offer.account,
            offer.model,
            offer.access_id
        );
    }
    let scratch = tempfile::tempdir().context("scratch directory")?;
    let scratch_path = scratch.path().to_path_buf();
    for f in &case.files {
        stage(f, &case.dir, &scratch_path).with_context(|| format!("case {}", case.id))?;
    }
    let (brief_dir, brief_path) = write_brief_file(&case.prompt_text()?)?;
    let (argv, use_stdin) = match offer.brief_via {
        BriefVia::Stdin => (
            expand_argv_model_and_file(&offer.argv, &offer.model, None)?,
            true,
        ),
        BriefVia::FileArg => (
            expand_argv_model_and_file(
                &offer.argv,
                &offer.model,
                Some(&brief_path.to_string_lossy()),
            )?,
            false,
        ),
    };
    let timeout_secs = timeout_override.unwrap_or(offer.timeout_secs);
    Ok(PreparedCase {
        _scratch: scratch,
        _brief_dir: brief_dir,
        scratch_path,
        brief_path,
        argv,
        use_stdin,
        timeout_secs,
    })
}

/// Parse harness output, classify structured errors, run the case's mechanical gate, and build
/// the JSONL evaluation record.
pub fn grade_outcome(
    runner: &dyn gate::GateRunner,
    offer: &OfferView,
    case: &Case,
    parsed: &ParsedView,
    out: &RunOutcome,
    scratch_path: &Path,
) -> Result<Record> {
    let error = classify_outcome(out, parsed.error);
    let verdict = gate::grade(runner, &case.gate, &parsed.response, scratch_path)?;
    let pass = verdict.pass && !out.timed_out && out.code == Some(0) && error.is_none();
    Ok(Record {
        ts: SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs()),
        case: case.id.clone(),
        bucket: case.bucket.clone(),
        source: offer.account.clone(),
        model: offer.model.clone(),
        pass,
        seconds: (out.seconds * 10.0).round() / 10.0,
        tokens_in: parsed.tokens_in,
        tokens_out: parsed.tokens_out,
        tokens_cached: parsed.tokens_cached,
        detail: verdict.detail,
        error,
    })
}

/// Append `record` as one line of the JSON-lines file at `path`, with
/// [`caih::append_record`]: under the writers' lock on `<path>.lock`, a half line a dead
/// writer left moved to `<path>.torn` first, and fsynced.
pub fn append(path: &Path, record: &Record) -> Result<()> {
    caih::append_record(path, &serde_json::to_string(record)?)
}

#[cfg(test)]
mod tests {
    use super::*;

    struct StubRunner;

    impl gate::GateRunner for StubRunner {
        fn run(&self, _spec: &gate::RunSpec<'_>) -> Result<gate::RunOutcome> {
            Ok(gate::RunOutcome {
                code: Some(0),
                stdout: String::new(),
                stderr: String::new(),
                timed_out: false,
                seconds: 0.0,
            })
        }

        fn run_guarded(&self, spec: &gate::RunSpec<'_>) -> Result<gate::RunCompletion> {
            Ok(gate::RunCompletion::Completed(self.run(spec)?))
        }
    }

    fn fake_offer(argv: Vec<String>, output: &str, zones: Vec<Zone>) -> OfferView {
        OfferView {
            account: "acc".into(),
            model: "m1".into(),
            access_id: "a".into(),
            runnable: true,
            argv,
            output: output.into(),
            timeout_secs: 10,
            brief_via: BriefVia::Stdin,
            zones,
        }
    }

    #[test]
    fn nonzero_exit_or_harness_error_never_records_pass_true_or_free_text() {
        use crate::model::ErrorKind;

        let dir = tempfile::tempdir().unwrap();
        let case = Case::parse(
            "c1",
            dir.path(),
            "bucket = \"rote\"\nprivate = false\nprompt = \"SECRET_BRIEF_999\"\n[gate]\nkind = \"command\"\ncommand = \"true\"\n",
        )
        .unwrap();
        let nonzero = fake_offer(vec!["true".into()], "text", vec![Zone::Public]);
        let r1 = grade_outcome(
            &StubRunner,
            &nonzero,
            &case,
            &ParsedView {
                response: String::new(),
                tokens_in: None,
                tokens_out: None,
                tokens_cached: None,
                error: None,
            },
            &RunOutcome {
                code: Some(1),
                timed_out: false,
                stdout: String::new(),
                stderr: "Authorization: Basic dXNlcjpwYXNz customtok_123456\n".into(),
                seconds: 0.1,
            },
            dir.path(),
        )
        .unwrap();
        assert!(!r1.pass);
        assert_eq!(
            r1.error,
            Some(ErrorInfo::with_exit_code(ErrorKind::NonZeroExit, Some(1)))
        );
        let json1 = serde_json::to_string(&r1).unwrap();
        assert!(!json1.contains("dXNlcjpwYXNz"));
        assert!(!json1.contains("customtok"));

        let obj_err = fake_offer(vec!["true".into()], "claude-json", vec![Zone::Public]);
        let r2 = grade_outcome(
            &StubRunner,
            &obj_err,
            &case,
            &ParsedView {
                response: String::new(),
                tokens_in: None,
                tokens_out: None,
                tokens_cached: None,
                error: Some(ErrorInfo::new(ErrorKind::RateLimit)),
            },
            &RunOutcome {
                code: Some(0),
                timed_out: false,
                stdout: r#"{"error":{"code":429,"message":"SECRET_BRIEF_999 Basic dXNlcjpwYXNz"}}"#
                    .into(),
                stderr: String::new(),
                seconds: 0.1,
            },
            dir.path(),
        )
        .unwrap();
        assert!(!r2.pass);
        assert_eq!(r2.error, Some(ErrorInfo::new(ErrorKind::RateLimit)));
        let json2 = serde_json::to_string(&r2).unwrap();
        assert!(!json2.contains("SECRET_BRIEF_999"));
        assert!(!json2.contains("dXNlcjpwYXNz"));

        // String-valued harness error carrying echoed brief + Basic auth must record only enum kind.
        let str_err = fake_offer(vec!["true".into()], "agy-json", vec![Zone::Public]);
        let r3 = grade_outcome(
            &StubRunner,
            &str_err,
            &case,
            &ParsedView {
                response: String::new(),
                tokens_in: None,
                tokens_out: None,
                tokens_cached: None,
                error: Some(ErrorInfo::new(ErrorKind::HarnessError)),
            },
            &RunOutcome {
                code: Some(0),
                timed_out: false,
                stdout: r#"{"status":"ERROR","error":"SECRET_BRIEF_999 Authorization: Basic dXNlcjpwYXNz"}"#
                    .into(),
                stderr: String::new(),
                seconds: 0.1,
            },
            dir.path(),
        )
        .unwrap();
        assert!(!r3.pass);
        assert_eq!(r3.error, Some(ErrorInfo::new(ErrorKind::HarnessError)));
        let json3 = serde_json::to_string(&r3).unwrap();
        assert!(!json3.contains("SECRET_BRIEF_999"));
        assert!(!json3.contains("dXNlcjpwYXNz"));
    }

    #[test]
    fn a_link_out_of_the_case_material_is_refused_and_one_inside_is_kept() {
        let case = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        let spec = |from: &str| FileSpec {
            from: from.into(),
            to: ".".into(),
        };
        let link = |dir: &str, target: &Path, name: &str| {
            let dir = case.path().join(dir);
            std::fs::create_dir_all(dir.join("sub")).unwrap();
            std::os::unix::fs::symlink(target, dir.join(name)).unwrap();
        };
        link("good", Path::new("sub"), "alias");
        let scratch = tempfile::tempdir().unwrap();
        stage(&spec("good"), case.path(), scratch.path()).unwrap();
        assert!(scratch.path().join("alias").is_dir());

        link("absolute", outside.path(), "out");
        link("escaping_dangling", Path::new("../missing"), "out");
        link("climbing", Path::new("sub/../.."), "out");
        let chain = case.path().join("chained_escape");
        std::fs::create_dir_all(&chain).unwrap();
        std::os::unix::fs::symlink(Path::new(".."), chain.join("sub")).unwrap();
        std::os::unix::fs::symlink(Path::new("sub/x"), chain.join("out")).unwrap();
        let looped = case.path().join("loop");
        std::fs::create_dir_all(&looped).unwrap();
        std::os::unix::fs::symlink(Path::new("b"), looped.join("a")).unwrap();
        std::os::unix::fs::symlink(Path::new("a"), looped.join("b")).unwrap();
        for bad in [
            "absolute",
            "escaping_dangling",
            "climbing",
            "chained_escape",
            "loop",
        ] {
            let scratch = tempfile::tempdir().unwrap();
            assert!(
                stage(&spec(bad), case.path(), scratch.path()).is_err(),
                "{bad}"
            );
        }
    }

    #[test]
    fn cross_entry_and_stripped_dir_relative_links_succeed() {
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(dir.path().join("app")).unwrap();
        std::fs::create_dir_all(dir.path().join("shared")).unwrap();
        std::fs::write(dir.path().join("shared/cfg.toml"), "ok = true\n").unwrap();
        std::fs::write(dir.path().join("shared/b"), "b").unwrap();
        std::fs::write(dir.path().join("app/a"), "a").unwrap();
        std::os::unix::fs::symlink("../shared/cfg.toml", dir.path().join("app/cfg")).unwrap();
        std::os::unix::fs::symlink("../shared/b", dir.path().join("app/to_b")).unwrap();
        std::os::unix::fs::symlink("../app/a", dir.path().join("shared/to_a")).unwrap();

        let case = Case::parse(
            "multi",
            dir.path(),
            "bucket = \"rote\"\nprivate = false\nprompt = \"hi\"\n\
             [[files]]\nfrom = \"app\"\nto = \"app\"\n\
             [[files]]\nfrom = \"shared\"\nto = \"shared\"\n\
             [gate]\nkind = \"command\"\ncommand = \"true\"\n",
        )
        .unwrap();
        let offer = fake_offer(vec!["true".into()], "text", vec![Zone::Public]);
        let prepared = prepare_case(&offer, &case, Some(5)).unwrap();
        assert_eq!(
            std::fs::read_to_string(prepared.scratch_path().join("app/cfg")).unwrap(),
            "ok = true\n"
        );
        assert_eq!(
            std::fs::read_to_string(prepared.scratch_path().join("app/to_b")).unwrap(),
            "b"
        );
        assert_eq!(
            std::fs::read_to_string(prepared.scratch_path().join("shared/to_a")).unwrap(),
            "a"
        );

        // Chained escape across [[files]] entries is still refused.
        let escape_dir = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(escape_dir.path().join("first")).unwrap();
        std::fs::create_dir_all(escape_dir.path().join("second")).unwrap();
        std::os::unix::fs::symlink("../second/hop", escape_dir.path().join("first/in")).unwrap();
        std::os::unix::fs::symlink("../..", escape_dir.path().join("second/hop")).unwrap();
        let bad_case = Case::parse(
            "multi-bad",
            escape_dir.path(),
            "bucket = \"rote\"\nprivate = false\nprompt = \"hi\"\n\
             [[files]]\nfrom = \"first\"\nto = \"first\"\n\
             [[files]]\nfrom = \"second\"\nto = \"second\"\n\
             [gate]\nkind = \"command\"\ncommand = \"true\"\n",
        )
        .unwrap();
        assert!(prepare_case(&offer, &bad_case, Some(5)).is_err());

        // Relative links into stripped node_modules/target stay inside scratch and succeed.
        let proj = dir.path().join("proj");
        std::fs::create_dir_all(proj.join("node_modules/.bin")).unwrap();
        std::fs::write(proj.join("node_modules/.bin/tool"), "x").unwrap();
        std::os::unix::fs::symlink("node_modules/.bin/tool", proj.join("tool")).unwrap();
        std::fs::create_dir_all(proj.join("target/debug")).unwrap();
        std::fs::write(proj.join("target/debug/bin"), "x").unwrap();
        std::os::unix::fs::symlink("target/debug/bin", proj.join("bin")).unwrap();
        let scratch = tempfile::tempdir().unwrap();
        stage(
            &FileSpec {
                from: "proj".into(),
                to: ".".into(),
            },
            dir.path(),
            scratch.path(),
        )
        .unwrap();
        assert!(scratch.path().join("tool").symlink_metadata().is_ok());
        assert!(scratch.path().join("bin").symlink_metadata().is_ok());

        // Single-file staging works standalone.
        std::fs::write(dir.path().join("single.txt"), "hello").unwrap();
        stage(
            &FileSpec {
                from: "single.txt".into(),
                to: "single.txt".into(),
            },
            dir.path(),
            scratch.path(),
        )
        .unwrap();
        assert_eq!(
            std::fs::read_to_string(scratch.path().join("single.txt")).unwrap(),
            "hello"
        );
    }

    #[test]
    fn private_case_refused_for_public_offer() {
        let dir = tempfile::tempdir().unwrap();
        let case = Case::parse(
            "c1",
            dir.path(),
            "bucket = \"rote\"\nprivate = true\nprompt = \"hi\"\n[gate]\nkind = \"command\"\ncommand = \"true\"\n",
        )
        .unwrap();
        let o = fake_offer(vec!["true".into()], "text", vec![Zone::Public]);
        assert!(prepare_case(&o, &case, Some(5)).is_err());
    }

    fn record(case: String) -> Record {
        Record {
            ts: 1,
            case,
            bucket: "rote".into(),
            source: "acc".into(),
            model: "m1".into(),
            pass: true,
            seconds: 0.1,
            tokens_in: None,
            tokens_out: None,
            tokens_cached: None,
            detail: "d".repeat(64 * 1024),
            error: None,
        }
    }

    fn cases_in(path: &Path) -> Vec<String> {
        let text = std::fs::read_to_string(path).unwrap();
        assert!(text.ends_with('\n'));
        text.lines()
            .map(|line| serde_json::from_str::<Record>(line).unwrap().case)
            .collect()
    }

    #[test]
    fn two_writers_at_once_lose_no_line_and_leave_no_half_line() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("results.jsonl");
        std::thread::scope(|scope| {
            for writer in ["a", "b"] {
                let path = &path;
                scope.spawn(move || {
                    for n in 0..50 {
                        append(path, &record(format!("{writer}{n}"))).unwrap();
                    }
                });
            }
        });
        let mut got = cases_in(&path);
        got.sort();
        let mut want: Vec<String> = ["a", "b"]
            .iter()
            .flat_map(|w| (0..50).map(move |n| format!("{w}{n}")))
            .collect();
        want.sort();
        assert_eq!(got, want);
    }

    #[test]
    fn a_half_line_left_by_a_dead_writer_is_set_aside() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("results.jsonl");
        append(&path, &record("first".into())).unwrap();
        let mut text = std::fs::read_to_string(&path).unwrap();
        text.push_str("{\"ts\":2,\"ca");
        std::fs::write(&path, text).unwrap();
        append(&path, &record("second".into())).unwrap();
        assert_eq!(cases_in(&path), ["first", "second"]);
        let torn = std::fs::read_to_string(dir.path().join("results.jsonl.torn")).unwrap();
        assert!(torn.contains("{\"ts\":2,\"ca"));
    }
}
