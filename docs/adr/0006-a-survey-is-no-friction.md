# A survey is no friction

Some sessions read many checkouts alike: one repo's `factorium.toml` beside another's, one grep over ten repos' gate scripts to find a tool's callers. They read each checkout as data. No help of the checkouts read could spare it, since the file is where those facts live, and a copy in help would be a second home that drifts: a checkout filed such a report, grew its help with unrelated facts, and the report came back.

So, as with ADR 0005's rules, a read of a tool is no friction when it is a survey:

- **The same file of several checkouts, in one session**: the store holds the same file under two tools.
- **Several checkouts in one tool call**, a library among them or the checkout the session works on: the scan keeps, in `surveyed`, each checkout a record line of frictions read when it read several.
- **A checkout's configuration**, wherever it is read from: `factorium.toml`, `truefit.toml`, `slimfit.toml`, `docfit.toml`, the fits' records (all of `.truefit`, `.slimfit`, `.docfit`), `agent-cli.toml`, the agent setup (`rolesmith.toml`, all of `.claude/skills` and `.agents/skills`), `gate.sh`, each script its `factorium.toml`'s `[gate]` commands run, and each script of the checkout those run or source in turn (trot-cli sources `. scripts/moon-path`): they say how the repo is kept, not used. The skill a tool publishes (`skills/<tool>/`) counts.

The checkout the session works on is one of the several. A worker of one tool that reads another's src/cli.rs beside its own reads it as a pattern for its own code, not to learn the other tool: a stablehand worker read slimfit's help topics to add one to stablehand.

So the store keeps a session's read of a tool it works on once the same file of another tool, read in the session before or after, pairs it. Those reads never count, the session works on that tool; they are kept only for the survey to see, a few a session. A path in a worker's worktree is placed in its checkout's repository even after the worktree is removed, as factorium still names it: most records are scanned after.

A read of one checkout's other files counts, whether its help ran first or not, a script no gate runs among them.

## Considered Options

- **A survey only by a worker of another checkout**: a survey reads as data whoever runs it, and a session in the tool's own repository makes no friction already.
- **The checkouts of one call counted from the tools' frictions alone**: the store keeps no friction of a library, nor of a tool the session works on, so a call over one of them and one tool looked like a read of that tool.
- **Every read of a tool the session works on kept**: a worker reads its own repository in most of its calls, tens of thousands of rows a week, each a change, for the few a survey pairs.
- **A file of another tool read by a worker whose own repository has the same file, read or not**: spares a worker that reads another tool's src/cli.rs to learn its flags, a friction.
- **Help that says what each repo's configuration holds**: the second home that drifts.
