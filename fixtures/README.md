# Fixtures

Claude Code session records (`~/.claude/projects/*.jsonl`), cut down to the fields a scan reads: `type`, `cwd`, `sessionId`, `timestamp`, and each assistant entry's `text` and `tool_use` (`name`, `input`); of a person's message (`origin.kind` `human`), its `content`, only in the missed-tool fixtures. Tool results are left out, but in `missed-not-not-installed.jsonl` and `missed-not-one-message.jsonl`.

- `agent-xcode-render-runtime.jsonl`: a real worker building a todo app (2026-12-05). After `agent-xcode help render` it looks for the render runtime's source, locally, then through `gh api repos/sunfmin/agent-xcode/git/trees/…` and `gh api …/contents/…`. Expected: frictions for tool `agent-xcode`, the help read before them `agent-xcode help render`, `agent-xcode help l10n`, `agent-xcode inventory --help`.
- `slimfit-keep-source.jsonl`: a real worker measuring a slow test (2026-12-05), its first 20 entries, cut before it filed on slimfit. After `slimfit keep` refuses, it reads src/keep.rs in a clone of slimfit. Expected: frictions for tool `slimfit`, file src/keep.rs; the help read before them `slimfit keep --help`, `slimfit help`.
- `own-worktree-not-friction.jsonl`: synthetic. A session whose `cwd` is a worktree of agent-xcode itself reads agent-xcode's source. Expected: no friction.
- `survey-cut-limits.jsonl`: a real worker of agent-cli (05efaa4d, 2026-12-08) measuring whether cut limits fit, its first 18 entries. It reads factorium's and bizkernel's `factorium.toml` in one call, then greps factorium's `crates`. Expected: no friction of bizkernel; `factorium:crates` counts.
- `survey-lightbox-callers.jsonl`: one of lightbox (8486f923), its first 15 entries: one `grep` over about ten repos' gate scripts, bizkernel's among them. Expected: no friction.
- `survey-library-callers.jsonl`: one of factum (4e4e8579), lines 112 and 118: each call greps opcore, a library, beside factorium (`Cargo.toml`s, `crates`). Expected: no friction.
- `survey-gate-script.jsonl`: a real session of factorium's watch (bdecf7c0, 2026-12-09), its line 2045: it reads factorium's models/margin.sh, which factorium's gate.sh and slow.sh run. Expected: no friction.
- `named-path-alone.jsonl`: one of slimfit (9ac6cdd8), line 406, its issue naming the path alone. Expected: no friction.
- `named-below-directory.jsonl`: one of factorium (b96cf87a), line 88, its issue holding `moontractor` only in a path. Expected: no friction.
- `survey-beside.jsonl`: one of tide-cli (cf95a447), lines 90 and 324. Expected: no friction.
- `named-beside-thing.jsonl`: one of testopt (924d79a8), lines 83 to 121. Expected: no friction.
- `survey-missed-description.jsonl`: one of tide-cli (3741224a), lines 111 and 128. Expected: no friction.
- `missed-named.jsonl`: synthetic. The person names `mattpocock-cli`, and the agent's next call runs `mattpocock-cli help upstream`. Expected: one missed-tool friction of it; none when it ran in the control center. Its message holds `USER-SAID-THIS`, which no report may quote.
- `missed-detour.jsonl`: synthetic. For one request the agent runs `slimfit --help`, then `mattpocock-cli help upstream`. Expected: one missed-tool friction of the second, none of `slimfit`.
- `missed-not-<shape>.jsonl`: synthetic, real shapes wrongly counted. Expected: no missed tool. The `issue-names-…` ran in hoist's workers' worktrees, 1 to 3, `gate-step` in 1's. `main-ran-subagent` is of `main-ran`'s subagent.
- `agy-slimfit-source.jsonl`: synthetic `agy` transcript (`PLANNER_RESPONSE` with JSON-encoded string `args`, `USER_INPUT`, `GENERIC`). After `slimfit keep --help`, it reads slimfit's src/keep.rs via `read_file` and lists slimfit via `run_command`. Expected: frictions for tool `slimfit`, carrying `slimfit keep --help` and agent `content`, with user input, thinking, tool output and tokens excluded. Its input names slimfit: missed too.

The real ones, dated 2026-12-05 as the tests replace that date, ran on a host whose home is `/Users/sunfmin`; the tool's checkouts list maps a repo by its origin URL (`github.com/sunfmin/<tool>`), never by a home path.
