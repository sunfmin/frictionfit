# frictionfit turns agents' reads of a tool's source into reports to that tool

The owner asked for it (Felix, 2026-12-05, control-center session): 「我觉得可能有时候也是需要让 Agent 读源码的。也不能禁止他读。但最好需要的信息都在 help 里面有体现。」 It is a tool of its own, a fit like docfit, slimfit and truefit, not part of factorium: what it holds a tool to (its help is enough) is the tool's own quality, not scheduling. It was seen first in two worker sessions of a todo app on MBP14: one read agent-xcode.s render runtime through `gh api`, the other slimfit's src/keep.rs; `fixtures/` holds both.

- **Never forbids**: reading source stays allowed; each read becomes a friction, so the tool's help grows to hold what was missing.
- **One host**: it runs on mac-studio only, where the owner's work runs, reads that host's session records and files on that host's checkouts. Nothing crosses hosts.
- **After the fact**: it scans session records; it installs no hook and refuses nothing. First Claude Code's (`~/.claude/projects/*.jsonl`); other engines later, behind a reader of their own.
- **Tools**: only programs whose repository is a checkout on this host, by origin URL (`factorium checkout list`).
- **Not a friction**: a session whose working directory is inside the tool's own repository or worktree.
- **Grouping**: by friction key `<tool>:<file>`, mechanically: frictionfit calls no model. Which part of the help is missing is decided by the worker that takes the report, in the tool's repository.
- **Filing**: on the first friction of a key. It files on the tool's checkout (`factorium issue add <tool>`), the body holding `friction-key: <tool>:<file>`; an open report with that key gets the new evidence as a comment; a key whose report is closed gets a new report naming the closed one. Which keys were filed is known only from the issues themselves; frictionfit keeps on its own only which session records it has scanned.
- **Evidence**: tool calls (secrets masked), the help commands run before them, and up to ~300 characters the agent wrote around them; never tool output or user messages.
- **Start**: it scans sessions from its install on; `--since <date>` scans back by hand.
- **Commands**: `init`, `next --all` (scan and file), `doctor` (read only: frictions of the last 30 days per tool, reports filed, reports open), `help`.
- **Running**: its own checkout's `[idle]` runs `frictionfit next --all` on mac-studio, daily like the other fits.

## Considered Options

- **Inside factorium (a hook in workers, counted by the daemon)**: interactive sessions would be missed, and factorium would hold a rule about tools' help it has no other reason to know.
- **A hook that refuses reading source**: the owner rejected forbidding it.
- **A live hook asking the agent why it read**: an install in every session, Claude Code only; later, if reports often cannot tell what was missing.
- **Grouping by meaning with a model**: not deterministic; the worker that takes a report does that judgment.
