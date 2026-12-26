# A survey is no friction

Some sessions read many repositories alike: one repo's `factorium.toml` beside another's, or one grep over several repos' manifests or gate scripts. They read each repo as data, which no help could spare without drifting.

So, as with ADR 0005's rules, a read of a tool is no friction when it is a survey:

- **The same file of several checkouts, in one session**: the store holds the same file under two tools.
- **Several repositories in one tool call**, a library, the session's own checkout, or an unregistered git repository among them: the scan expands comma-separated brace lists (`{a,b,…}`, skipping `${…}`, bounded, with no shell) before cutting globs, identifies each git repo (by origin URL, or real root when it has none), and keeps each in `surveyed` when a line of frictions read several (backfilled once on migration). A brace list within one repository still counts.
- **A checkout's configuration**, wherever read from: `CONFIG` in `crates/frictionfit-core/src/survey.rs` and each script its gate or cut runs, in turn too. A directory is configuration when the checkout tracks files below it and every one of them is. The skill a tool publishes (`skills/<tool>/`) counts.

The checkout the session works on is one of the several: reading another tool's file beside its own reads it as a pattern, not to learn that tool.

So the store keeps a session's read of a tool it works on once the same file of another tool, before or after, pairs it. Those reads never count, the session works on that tool; they are kept only for the survey to see, a few a session. A path in a removed worker worktree stays in its checkout's repo.

A read of one checkout's other files counts, whether its help ran first or not.

## Considered Options

- **A survey only by a worker of another checkout**: a survey reads as data whoever runs it; a session in the tool's repo makes no friction already.
- **Only registered checkouts in a single-call survey**: reading a tool beside an unregistered sibling git repo compares repos as data too.
- **`cd` into another repo without a direct reader on it**: `cd` alone sets cwd (heredocs and build commands are not source reads) and would spare `cd <own> && cat <tool>/src/…`; only repositories directly read in the call count.
- **Every read of a tool the session works on kept**: tens of thousands of rows a week for the few a survey pairs.
- **A file read by a worker whose own repo has the same file, read or not**: spares reading another tool's src/cli.rs to learn its flags.
- **A call's glob expanded**: globs stay cut without a shell; only literal brace lists expand so single-repo globs still err to counting.
- **The cut's scripts counted**: `agent-cli help release` covers what any cut does.
- **Help repeating each repo's configuration**: a second home that drifts.
