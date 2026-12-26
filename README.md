# caib — Benchmarks

<!-- ccid:security:begin (rendered by ccid render; do not edit by hand) -->
**Security and dependencies:** watched by Renovate (with OSV vulnerability alerts); an update is merged only when its tests pass. See the [security policy](SECURITY.md).
<!-- ccid:security:end -->

`caib` is the Benchmarks letter (`b`) of `cai`: known-answer cases,
mechanical gates, and the eval runner, extracted as its own library crate
so `corbet-ai/cai` consumes it by Cargo instead of carrying it as a
sub-crate. It ships only as a forge `.crate` package (`publish = false`
toward crates.io); there is no binary. The `pool/` folder holds the probes
that measure a FreeLLMAPI pool under load (`poolprobe`, `poolcache`); see
`pool/README.md`.

## API

- `case`: the case format — `Case`, `FileSpec`, `Finding`, `Gate`, plus
  `load` / `load_all` / `expand_env` over `cases/<id>/case.toml`.
- `gate`: mechanical grading — `GateRunner` (injected process runner),
  `RunSpec` / `RunOutcome`, `grade`, `grade_command`, and answer parsing.
- `eval`: case preparation and grading of an admitted run — `prepare_case`,
  `stage`, `grade_outcome`, `Record`, and append-only `results.jsonl`, written with
  `caih::append_record` (writers take turns on `results.jsonl.lock`; a half line left by a
  dead writer is moved to `results.jsonl.torn`).
- `model`: the zone type of
  [`caiz`](https://git.corbet.ch/corbet-ai/caiz) (`Zone`), the error record of
  [`caih`](https://git.corbet.ch/corbet-ai/caih) (`ErrorInfo`, `ErrorKind`),
  and plain-data views of an offer and of a parsed reply (`OfferView`,
  `ParsedView`), which the root passes across.

## Layout

- `cases/` — the seed cases (`decide-triage-20`,
  `rote-fix-duration`). Case material for private cases is named by env
  var (`${CAI_MATERIAL}`), never inlined.
- `results.jsonl` — historical eval records, append-only; never rewrite
  history rows.
- The `rote-fix-duration/crate/` fixture is standalone and excluded from
  the workspace.

## Checks

```sh
cargo fmt --manifest-path Cargo.toml --all -- --check
cargo test --locked --manifest-path Cargo.toml
cargo clippy --all-targets --locked --manifest-path Cargo.toml -- -D warnings
```

CI and releases are declared in `.ci/ccid.toml` / `.ci/release.toml`
(rendered by `ccid render`); the release build is `.ci/release-pack.sh`.

## Invariants

- No harness is started from `caib` directly; execution happens through
  the admission path in `cai`.
- Briefs are written mode-0600 outside the scratch directory and passed
  via stdin or a `{brief_file}` path, never in argv.
- Failures are structured `ErrorInfo` only — no free text, raw stderr,
  or response text in records.
- `pass` is true only when the gate passes, exit code is 0, there is no
  timeout, and there is no harness error.

## License

LGPL-3.0-only WITH LGPL-3.0-linking-exception. See `LICENSE` and
`LICENSES/`.
