# A session another started counts as its starter's

A worker may start a session by a process of its own: `slimfit help rethink` has one design blind, in a directory of no repository, then review the tool's code by absolute path. Claude Code gives it a session id and a record of its own, where a subagent shares its starter's. So it ran in no repository of the tool, no rule left its reads out, and a report was filed from a review of the tool's own code, which no help could spare.

Its record names the session that started it, in a line `{"type": "derived-from", "sessions": [{"id": "…", "via": "subprocess"}]}`. The scan keeps the pair in `derived`, and the counts give a session, beside its own, every directory its starter ran in and every tool its starter worked on, at any depth: a worker's, the control center's and the watch's started sessions are theirs, as their subagents are.

It goes one way: what a started session works on says nothing of its starter. As with ADR 0003, the rule is applied when frictions are counted, so it holds whichever record the scan reads first.

## Considered Options

- **The started session kept in `working` with its starter's tools**: the starter's record may be read after it, and a worker whose worktree is gone is never in `working`.
- **The starter told by the directory's path** (its scratch directory holds the starter's id): Claude Code's naming, written a second time here, and only where the process was started there.
- **Only a starter working on the tool**: a reader the control center starts, or one a worker starts to follow its issue, is as much its starter's.
- **`via` `subprocess` alone**: a fork goes on with its starter's work too.
