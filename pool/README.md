# pool: probe a FreeLLMAPI pool

Probes for a [FreeLLMAPI](https://github.com/tashfeenahmed/freellmapi) pool — a pool of
free model accounts behind an OpenAI-style address. Nothing here is part of the `caib`
crate; the folder sits beside the crate and is not built by it.

- `poolprobe [--jobs N] [--model ID[,ID...]] [--out FILE.jsonl] [--base URL]` — N tiny
  tool round trips started at the same moment (default 4), plus `/api/ping` sampled
  during the run. Prints one summary line with ok counts and latencies, and one JSON
  line per job in the `--out` file. Exit 0 whenever the probe ran; judge from the table.
- `poolcache [MODEL ...]` — for each model, two identical chat calls with a synthetic
  ~5,000-token prefix; prints prompt tokens, cached tokens of the second call, and the
  share. Models default to `$POOLRUN_MODELS`, else `poolrun.models` beside the script.
- `poolprobe.py` — the worker `poolprobe` calls; never run it by hand. It reads the pool
  key from the `POOLPROBE_KEY` environment variable.

Each run fetches the pool key at start by logging in as an admin user; the key is never
printed or written to disk. Both probes spend free pool calls (two per model for
`poolcache`); they send nothing private.

Requires `curl` and `python3` on PATH.

## Settings

Set a variable, or `<variable>_COMMAND` to a command that prints the value, in the
environment or in the shell settings file named by `POOL_SETTINGS`
(default `~/.config/cai/pool.sh`). Write `: "${NAME:=value}"` so the environment wins.

| Variable | Meaning |
|---|---|
| `FLA_BASE_URL` | pool address, e.g. `https://freellmapi.example.com` (or `--base`) |
| `CLAUDE_FLA_EMAIL`, `CLAUDE_FLA_PASSWORD` | admin login used to fetch the pool key |
| `POOLRUN_MODELS` | default models file (else `poolrun.models` beside the script) |
| `POOL_SCRATCH_DIR` | scratch root for the default `--out` file (default `/tmp/claude-<uid>`) |
