//! Gates: decide mechanically whether a run passed.

use std::path::Path;
use std::time::Duration;

use anyhow::Result;

use crate::case::{Finding, Gate};

/// Settings of one gate run.
#[derive(Debug, Clone)]
pub struct RunSpec<'a> {
    pub argv: &'a [String],
    pub cwd: Option<&'a Path>,
    pub timeout: Duration,
    pub env: &'a [(String, String)],
    pub env_unset: &'a [String],
    pub stdin_file: Option<&'a Path>,
}

/// What a finished (or killed) gate command left behind.
#[derive(Debug, Clone)]
pub struct RunOutcome {
    pub code: Option<i32>,
    pub stdout: String,
    pub stderr: String,
    pub timed_out: bool,
    pub seconds: f64,
}

impl RunOutcome {
    pub fn success(&self) -> bool {
        !self.timed_out && self.code == Some(0)
    }
}

/// Outcome of a guarded gate run.
#[derive(Debug, Clone)]
pub enum RunCompletion {
    Completed(RunOutcome),
    Interrupted { signal: i32, seconds: f64 },
}

/// Execution seam for gate commands: callers inject how a command is run.
pub trait GateRunner {
    fn run(&self, spec: &RunSpec<'_>) -> Result<RunOutcome>;
    fn run_guarded(&self, spec: &RunSpec<'_>) -> Result<RunCompletion>;
    fn pending_signal(&self) -> i32 {
        0
    }
}

/// Verdict of one gate.
#[derive(Debug, Clone, PartialEq)]
pub struct Verdict {
    pub pass: bool,
    pub detail: String,
}

/// Verdict of a shell command gate.
#[derive(Debug, Clone, PartialEq)]
pub struct CommandVerdict {
    pub pass: bool,
    pub exit_code: Option<i32>,
    pub timed_out: bool,
    pub detail: String,
}

/// Run a shell command gate in `work`.
pub fn grade_command(
    runner: &dyn GateRunner,
    command: &str,
    timeout_secs: u64,
    work: &Path,
    isolate_cargo_target: bool,
) -> Result<CommandVerdict> {
    let argv = vec!["sh".to_string(), "-c".into(), command.to_owned()];
    let owned_env = if isolate_cargo_target {
        let target = work.join(".cai-target").to_string_lossy().into_owned();
        vec![("CARGO_TARGET_DIR".to_string(), target)]
    } else {
        Vec::new()
    };
    let out = runner.run(&RunSpec {
        argv: &argv,
        cwd: Some(work),
        timeout: Duration::from_secs(timeout_secs),
        env: &owned_env,
        env_unset: &[],
        stdin_file: None,
    })?;
    let detail = if out.timed_out {
        format!("gate timed out after {timeout_secs}s")
    } else {
        match out.code {
            Some(c) => format!("exit {c}"),
            None => "gate killed by a signal".to_string(),
        }
    };
    Ok(CommandVerdict {
        pass: out.success(),
        exit_code: out.code,
        timed_out: out.timed_out,
        detail,
    })
}

/// Like [`grade_command`], but runs the gate under `SignalGuard` + `ActivePgidGuard` so
/// `SIGINT`/`SIGTERM` mid-gate is forwarded immediately to the gate's process group, kills
/// the gate promptly instead of waiting out `timeout_secs`, and reports the interrupting
/// signal so `cai run` journals the attempt and settles reservations unknown.
pub fn grade_command_guarded(
    runner: &dyn GateRunner,
    command: &str,
    timeout_secs: u64,
    work: &Path,
    isolate_cargo_target: bool,
) -> Result<(Option<i32>, CommandVerdict)> {
    let argv = vec!["sh".to_string(), "-c".into(), command.to_owned()];
    let owned_env = if isolate_cargo_target {
        let target = work.join(".cai-target").to_string_lossy().into_owned();
        vec![("CARGO_TARGET_DIR".to_string(), target)]
    } else {
        Vec::new()
    };
    let spec = RunSpec {
        argv: &argv,
        cwd: Some(work),
        timeout: Duration::from_secs(timeout_secs),
        env: &owned_env,
        env_unset: &[],
        stdin_file: None,
    };
    match runner.run_guarded(&spec)? {
        RunCompletion::Interrupted { signal, .. } => Ok((
            Some(signal),
            CommandVerdict {
                pass: false,
                exit_code: None,
                timed_out: false,
                detail: format!("gate interrupted by signal {signal}"),
            },
        )),
        RunCompletion::Completed(out) => {
            let detail = if out.timed_out {
                format!("gate timed out after {timeout_secs}s")
            } else {
                match out.code {
                    Some(c) => format!("exit {c}"),
                    None => "gate killed by a signal".to_string(),
                }
            };
            let pending = runner.pending_signal();
            let verdict = CommandVerdict {
                pass: out.success(),
                exit_code: out.code,
                timed_out: out.timed_out,
                detail,
            };
            Ok(((pending != 0).then_some(pending), verdict))
        }
    }
}

/// Apply `gate` to the model's `response` text and working directory `work`.
pub fn grade(runner: &dyn GateRunner, gate: &Gate, response: &str, work: &Path) -> Result<Verdict> {
    Ok(match gate {
        Gate::Command {
            command,
            timeout_secs,
        } => {
            let v = grade_command(runner, command, *timeout_secs, work, true)?;
            Verdict {
                pass: v.pass,
                detail: v.detail,
            }
        }
        Gate::Findings { finding, min_named } => {
            let named = finding.iter().filter(|f| names(response, f)).count();
            let need = min_named.unwrap_or(finding.len());
            Verdict {
                pass: named >= need,
                detail: format!("{named}/{} named", finding.len()),
            }
        }
        Gate::Answers { min_right, key } => {
            let given = parse_answers(response);
            let right = key
                .iter()
                .filter(|(id, want)| {
                    given
                        .get(id.as_str())
                        .is_some_and(|g| g.eq_ignore_ascii_case(want))
                })
                .count();
            Verdict {
                pass: right >= *min_right,
                detail: format!("{right}/{} right", key.len()),
            }
        }
    })
}

pub fn names(response: &str, f: &Finding) -> bool {
    let file = f.file.to_lowercase();
    let lines: Vec<String> = response.lines().map(str::to_lowercase).collect();
    for (i, line) in lines.iter().enumerate() {
        if !line.contains(&file) {
            continue;
        }
        let lo = i.saturating_sub(2);
        let hi = (i + 3).min(lines.len());
        let window = lines[lo..hi].join("\n");
        if f.any.iter().any(|k| window.contains(&k.to_lowercase())) {
            return true;
        }
    }
    false
}

pub fn parse_answers(text: &str) -> std::collections::BTreeMap<String, String> {
    let mut out = std::collections::BTreeMap::new();
    for line in text.lines() {
        let s = line.trim_start_matches(|c: char| " \t|*-#`>".contains(c));
        let digits: String = s.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            continue;
        }
        let rest = &s[digits.len()..];
        let mut seps = 0;
        let rest = rest.trim_start_matches(|c: char| {
            let sep = " \t:.)|-=>*`".contains(c);
            if sep {
                seps += 1;
            }
            sep
        });
        if seps == 0 {
            continue;
        }
        let mut chars = rest.chars();
        let Some(letter) = chars.next().filter(char::is_ascii_alphabetic) else {
            continue;
        };
        if chars.next().is_some_and(|c| c.is_alphanumeric()) {
            continue;
        }
        let trimmed = digits.trim_start_matches('0');
        let key = if trimmed.is_empty() { "0" } else { trimmed };
        out.entry(key.to_string())
            .or_insert_with(|| letter.to_ascii_uppercase().to_string());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::process::Command;
    use std::time::Instant;

    struct TestRunner;

    impl GateRunner for TestRunner {
        fn run(&self, spec: &RunSpec<'_>) -> Result<RunOutcome> {
            let start = Instant::now();
            let Some((program, args)) = spec.argv.split_first() else {
                anyhow::bail!("empty command");
            };
            let mut cmd = Command::new(program);
            cmd.args(args).env_clear();
            for (k, v) in spec.env {
                cmd.env(k, v);
            }
            if let Some(dir) = spec.cwd {
                cmd.current_dir(dir);
            }
            let out = cmd.output()?;
            Ok(RunOutcome {
                code: out.status.code(),
                stdout: String::from_utf8_lossy(&out.stdout).into_owned(),
                stderr: String::from_utf8_lossy(&out.stderr).into_owned(),
                timed_out: false,
                seconds: start.elapsed().as_secs_f64(),
            })
        }

        fn run_guarded(&self, spec: &RunSpec<'_>) -> Result<RunCompletion> {
            Ok(RunCompletion::Completed(self.run(spec)?))
        }
    }

    #[test]
    fn cargo_target_isolation_sets_var_only_when_requested() {
        let dir = tempfile::tempdir().unwrap();
        let want = dir.path().join(".cai-target");
        let isolated = grade_command(
            &TestRunner,
            &format!("test \"$CARGO_TARGET_DIR\" = \"{}\"", want.display()),
            10,
            dir.path(),
            true,
        )
        .unwrap();
        assert!(isolated.pass, "expected CARGO_TARGET_DIR to be isolated");

        let unisolated = grade_command(
            &TestRunner,
            "test -z \"${CARGO_TARGET_DIR:-}\"",
            10,
            dir.path(),
            false,
        )
        .unwrap();
        assert!(unisolated.pass, "expected CARGO_TARGET_DIR not inherited");
    }

    #[test]
    fn findings_and_answers_gates_work() {
        let f = Finding {
            file: "host.rs".into(),
            any: vec!["fails open".into()],
            label: String::new(),
        };
        assert!(names("host.rs: ownership fails open", &f));
        let got = parse_answers("1: A\n2. b\n| 3 | C |\n");
        assert_eq!(got.get("1").map(String::as_str), Some("A"));
        assert_eq!(got.get("2").map(String::as_str), Some("B"));
        assert_eq!(got.get("3").map(String::as_str), Some("C"));
    }
}
