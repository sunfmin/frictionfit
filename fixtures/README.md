# Fixtures

Claude Code session records (`~/.claude/projects/*.jsonl`), cut down to the fields a scan reads: `type`, `cwd`, `sessionId`, `timestamp`, and each assistant entry's `text` and `tool_use` (`name`, `input`). Tool results and user messages are left out.

- `agent-xcode-render-runtime.jsonl`: a real worker session building a todo app (2026-12-05). After `agent-xcode help render` it looks for the render runtime's source, locally (`ls ~/Developments/agent-xcode`, `find ~ -name AgentXcodeRenderTesting`) and then through `gh api repos/sunfmin/agent-xcode/git/trees/…` and `gh api repos/sunfmin/agent-xcode/contents/swift/AgentXcodeRuntime/Sources/AgentXcodeRenderTesting/…`. Expected: frictions for tool `agent-xcode`, the help read before them `agent-xcode help render`, `agent-xcode help l10n`, `agent-xcode inventory --help`.
- `slimfit-keep-source.jsonl`: a real worker session measuring a slow test (2026-12-05). After `slimfit keep` refuses, it reads src/keep.rs in a clone of slimfit (`grep -rn`, `sed -n 100,160p`). Expected: frictions for tool `slimfit`, file src/keep.rs; the help read before them `slimfit keep --help`, `slimfit help`.
- `own-worktree-not-friction.jsonl`: synthetic. A session whose `cwd` is a worktree of agent-xcode itself reads agent-xcode's source. Expected: no friction.

The real ones ran on a host whose home is `/Users/sunfmin`; the tool's checkouts list maps a repo by its origin URL (`github.com/sunfmin/<tool>`), never by a home path.
