# A survey is no friction

Some sessions read many checkouts alike: one repo's `factorium.toml` beside another's, one grep over ten repos' gate scripts to find a tool's callers. They read each checkout as data. No help of the checkouts read could spare it, since the file is where those facts live, and a copy in help would be a second home that drifts: a checkout that grew its help so got the report again.

So, as with ADR 0005's rules, a read of a tool is no friction when it is a survey:

- **The same file of several checkouts, in one session**: the store holds the same file under two tools.
- **Several checkouts in one tool call**, a library among them or the checkout the session works on: the scan keeps, in `surveyed`, each checkout a record line of frictions read when it read several.
- **A checkout's configuration**, wherever read from: what `CONFIG` names in `crates/frictionfit-core/src/survey.rs` and each script its gate or cut runs, in turn too: how the repo is kept and cut, not used. A directory is configuration when the checkout tracks files below it and every one of them is. The skill a tool publishes (`skills/<tool>/`) counts.

The checkout the session works on is one of the several. A worker that reads another tool's file beside its own reads it as a pattern, not to learn that tool.

So the store keeps a session's read of a tool it works on once the same file of another tool, read in the session before or after, pairs it. Those reads never count, the session works on that tool; they are kept only for the survey to see, a few a session. A path in a worker's worktree is placed in its checkout's repository even once the worktree is removed, as factorium still names it.

A read of one checkout's other files counts, whether its help ran first or not, a script neither its gate nor its cut runs among them.

## Considered Options

- **A survey only by a worker of another checkout**: a survey reads as data whoever runs it, and a session in the tool's own repository makes no friction already.
- **The checkouts of one call counted from the tools' frictions alone**: the store keeps no friction of a library, nor of a tool the session works on, so a call over one of them and one tool looked like a read of that tool.
- **Every read of a tool the session works on kept**: a worker reads its own repository in most of its calls, tens of thousands of rows a week, each a change, for the few a survey pairs.
- **A file of another tool read by a worker whose own repository has the same file, read or not**: spares a worker that reads another tool's src/cli.rs to learn its flags, a friction.
- **A call's glob kept, and expanded**: the store's rows hold the path cut before it (`packaging` of `packaging/*`); judging the directory errs only to counting.
- **The cut's scripts counted**: no help of wxread could spare the read of its `packaging/release.sh` for the step that pushes the tag; `agent-cli help release` says what any cut does.
- **Help that says what each repo's configuration holds**: the second home that drifts.
