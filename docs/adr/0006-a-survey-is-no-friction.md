# A survey is no friction

Some sessions read many checkouts alike: one repo's `factorium.toml` beside another's, one grep over ten repos' gate scripts to find a tool's callers. They read each checkout as data. No help of the checkouts read could spare it, since the file is where those facts live, and a copy in help would be a second home that drifts: a checkout filed such a report, grew its help with unrelated facts, and the report came back.

So, as with ADR 0005's rules, a read of a tool is no friction when it is a survey:

- **The same file of several checkouts, in one session**: the store holds the same file under two tools.
- **Several checkouts in one tool call**: the store holds one record line under two tools.
- **A checkout's configuration**, wherever it is read from: `factorium.toml`, `truefit.toml`, `slimfit.toml`, `docfit.toml`, `gate.sh`, and each script the `[gate]` commands of the tool's checkout's `factorium.toml` run.

The checkout the session works on is one of the several. A worker of one tool that reads another's src/cli.rs beside its own reads it as a pattern for its own code, not to learn the other tool: a stablehand worker read slimfit's help topics to add one to stablehand, and three of slimfit's files were filed against slimfit's help.

So the store keeps a session's read of a tool it works on once a survey pairs it: the same file of another tool read in the session, before or after, or another tool read in the same call. Those reads never count, the session works on that tool; they are kept only for the survey to see, a few a session. A path in a worker's worktree is placed in its checkout's repository even after the worktree is removed, as factorium still names it: most records are scanned after.

A read of one checkout's other files counts, whether its help ran first or not.

## Considered Options

- **A survey only by a worker of another checkout**: a survey reads as data whoever runs it, and a session in the tool's own repository makes no friction already.
- **Every read of a tool the session works on kept**: a worker reads its own repository in most of its calls, tens of thousands of rows a week, each a change, for the few a survey pairs.
- **A file of another tool read by a worker whose own repository has the same file, read or not**: spares a worker that reads another tool's src/cli.rs to learn its flags, a friction.
- **Help that says what each repo's configuration holds**: the second home that drifts.
