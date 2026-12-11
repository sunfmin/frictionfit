# Fixtures

Claude Code session records (`~/.claude/projects/*.jsonl`), cut down to the fields a scan reads: `type`, `cwd`, `sessionId`, `timestamp`, and each assistant entry's `text` and `tool_use` (`name`, `input`). Tool results and user messages are left out.

- `agent-xcode-render-runtime.jsonl`: a real worker session building a todo app (2026-12-05). After `agent-xcode help render` it looks for the render runtime's source, locally (`ls ~/Developments/agent-xcode`, `find ~ -name AgentXcodeRenderTesting`) and then through `gh api repos/sunfmin/agent-xcode/git/trees/…` and `gh api repos/sunfmin/agent-xcode/contents/swift/AgentXcodeRuntime/Sources/AgentXcodeRenderTesting/…`. Expected: frictions for tool `agent-xcode`, the help read before them `agent-xcode help render`, `agent-xcode help l10n`, `agent-xcode inventory --help`.
- `slimfit-keep-source.jsonl`: a real worker session measuring a slow test (2026-12-05), its first 20 entries, cut before it filed on slimfit (which would spare its reads of slimfit). After `slimfit keep` refuses, it reads src/keep.rs in a clone of slimfit (`grep -rn`, `sed -n 100,160p`). Expected: frictions for tool `slimfit`, file src/keep.rs; the help read before them `slimfit keep --help`, `slimfit help`.
- `own-worktree-not-friction.jsonl`: synthetic. A session whose `cwd` is a worktree of agent-xcode itself reads agent-xcode's source. Expected: no friction.
- `survey-cut-limits.jsonl`: a real worker session of agent-cli (05efaa4d, 2026-12-08) measuring whether cut limits fit, its first 18 entries. It reads `~/Developments/factorium/factorium.toml` and `~/Developments/bizkernel/factorium.toml` in one call, then greps factorium's `crates`. Expected: no friction of bizkernel; `factorium:crates` counts.
- `survey-lightbox-callers.jsonl`: a real worker session of lightbox (8486f923, 2026-12-09) finding lightbox's callers, its first 15 entries: from `~/Developments`, one `grep` over about ten repos' gate scripts, bizkernel's gate.sh among them. Expected: no friction.
- `survey-library-callers.jsonl`: a real worker session of factum (4e4e8579, 2026-12-09), its lines 112 and 118: checking factum's downstream users, each call greps opcore, a library, beside factorium (`Cargo.toml`s, `crates`). Expected: no friction.
- `survey-gate-script.jsonl`: a real session of factorium's watch (bdecf7c0, 2026-12-09), its line 2045: it reads factorium's models/margin.sh, which factorium's gate.sh and slow.sh run. Expected: no friction.
- `agy-slimfit-source.jsonl`: synthetic `agy` transcript (`PLANNER_RESPONSE` with JSON-encoded string `args`, `USER_INPUT`, `GENERIC`). After `slimfit keep --help`, it reads slimfit's src/keep.rs via `read_file` and lists slimfit via `run_command`. Expected: frictions for tool `slimfit`, carrying `slimfit keep --help` and agent `content`, with user input, thinking, tool output and tokens excluded.

The real ones were dated 2026-12-05 here, as the tests replace that date.

The real ones ran on a host whose home is `/Users/sunfmin`; the tool's checkouts list maps a repo by its origin URL (`github.com/sunfmin/<tool>`), never by a home path.
