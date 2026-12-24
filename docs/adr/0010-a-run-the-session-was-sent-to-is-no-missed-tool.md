# A run the session was sent to is no missed tool

The first missed-tool reports (ADR 0008) were nearly all wrong: 880 sessions missed factorium, 879 of them its own workers, whose starting prompt holds `factorium` in a path. A report asks for a change of a when-to-use sentence, so a run that sentence had no part in must not count.

**No person named the tool** when factorium typed the message (starting prompt, `factorium: …`, `factorium (<what>): …`), nor does that start a request. A name in a path names a directory, not the tool.

**No detour was taken** when

- `factorium worker …` was the help run first or the tool run: the worker's protocol;
- one call, or the calls of one message, ran both tools;
- the request spoke of the other tool (by name, spelled apart as `Matt pocock CLI`, or by its file `factorium.toml`), or a worker's issue spoke of either;
- a subagent's prompt spoke of either tool, or its main record ran or spoke of the tool before;
- loaded instructions name the command (`rolesmith doctor`), not help: they also list each tool's when-to-use sentence;
- the first run was a step of the repo's gate (`docfit check`): a non-help command from `[gate]` and its scripts in the listed checkout as it is now (no Makefile);
- other work (a non-help call or an edit) came between: the tool is for a later step.

**It was not installed** when the call's answer says `command not found` of it (Claude Code records only): agents choose from installed tools.

**It was only inspected** when the person named the tool and every run of it in the session only asked for its help or version (`--help`, `-h`, `help`, `--version`, `-V`), never executing a command of it (`command -v`/`-V` is no run). Asking for help or version first and executing a command later still counts, on the first run's line.

The issue is read on each count (ADR 0005); the scan decides the rest. So a record read again drops each missed tool it no longer shows, and rewrites one it shows otherwise, its change appended, and a rule change has records read again once without finding anything old.

## Considered Options

- **Telling a subject from a tool to use** ("point the skill at dockhand's commands"): words alone do not say and user messages are never kept. Help/version-only sessions are left out above; one that still runs a command counts, and its worker files it here.
- **Other work between as no bar**: a worker's whole session is one request, so any two steps of its issue would read as one search. A search that looks elsewhere between two tools is lost for it.
- **Every rule at the count**: the store would have to keep what the person said.
