# frictionfit turns agents' reads of a tool's source into reports to that tool

The owner asked for it (Felix, 2026-12-05, control-center session): 「我觉得可能有时候也是需要让 Agent 读源码的。也不能禁止他读。但最好需要的信息都在 help 里面有体现。」 It is a tool of its own, a fit like docfit, slimfit and truefit, not part of factorium: what it holds a tool to (its help is enough) is the tool's own quality, not scheduling. It was seen first in two worker sessions of a todo app on MBP14: one read agent-xcode.s render runtime through `gh api`, the other slimfit's src/keep.rs; `fixtures/` holds both.

- **Never forbids**: reading source stays allowed; each read becomes a friction, so the tool's help grows to hold what was missing.
- **One host**: it runs on mac-studio only, where the owner's work runs, reads that host's session records and files on that host's checkouts. Nothing crosses hosts.
- **After the fact**: it scans session records; it installs no hook and refuses nothing. First Claude Code's (`~/.claude/projects/*.jsonl`); other engines later, each behind its reader.
- **Tools**: only programs whose repository is a checkout on this host, by origin URL (`factorium checkout list`).
- **Not a friction**: a session whose working directory is in the tool's own repository or worktree; of any tool, one in the owner's control center (ADR 0003).
- **Grouping**: by tool, mechanically: frictionfit calls no model. A tool has at most one open report, its frictions grouped by session: an agent hunting one fact reads several files. Its worker decides, in the tool's repository, what the help lacks.
- **Filing**: on a tool's checkout (`factorium issue add <tool>`), one `friction-key: <tool>:<file>` line per file; while open, new frictions go to it as a comment, else a new report names the last closed one. An open per-key report from before counts too. Which tools have reports is read from the issues alone; the store keeps what was scanned and which report took each friction.
- **Evidence**: tool calls (secrets masked), the help commands run before them, and up to ~300 characters the agent wrote around them; never tool output or user messages.
- **Start**: it scans sessions from its install on; `--since <date>` scans back by hand.
- **Commands**: `init`, `next --all` (scan and file), `doctor` (read only: frictions of the last 30 days per tool, reports filed, reports open), `help`.
- **Running**: its own checkout's `[idle]` runs `frictionfit next --all` daily.

## Considered Options

- **Inside factorium (a hook in workers, counted by the daemon)**: interactive sessions would be missed, and factorium would hold a rule about tools' help it has no other reason to know.
- **A hook that refuses reading source**: the owner rejected forbidding it.
- **A live hook asking the agent why it read**: an install in every session, Claude Code only; later, if reports often cannot tell what was missing.
- **Grouping by meaning with a model**: not deterministic; the worker that takes a report judges.
