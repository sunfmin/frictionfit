# A session that changes a tool's repository works on it

A session outside a tool's repository that edits a file in it works on the tool: the source is what it changes, and no help could spare its reads. An edit tool names the file. A session that changed the tool only from the shell (`cd <tool> && git commit …`) was not seen as one, and all its reads were reported.

So, as with ADR 0005's rules, a shell command that changes the tool's repository counts as an edit of a file in it. Two are taken: a `git commit` run in the repository, after any `cd` or with `-C`, and a `sed -i` of a file in it. The scan keeps the session in `working`, so its reads before the change, and its subagents', are spared too.

One that only shows what it would commit (`--dry-run` and the options that imply it) changes nothing. One run where only the shell knows (`cd $(mktemp -d) && git commit`) is taken as nowhere, not where the command before it ran: a commit in another repository spares no read.

## Considered Options

- **Every shell command that may write (a script given the file, a redirection, `git push`)**: what a script does cannot be read from the call, and a push may carry no change of the session's own. A command taken wrongly hides what the help lacks; one missed costs a report.
- **Only a commit that succeeded**: a scan reads no tool output, and a refused commit was work on the tool as much.
