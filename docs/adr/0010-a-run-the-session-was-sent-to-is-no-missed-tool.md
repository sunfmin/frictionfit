# A run the session was sent to is no missed tool

The first missed-tool reports (ADR 0008) were nearly all wrong: 880 sessions missed factorium, 879 of them its own workers, whose starting prompt holds `factorium` in a path. A report asks for a change of a when-to-use sentence, so a run that sentence had no part in must not count.

**No person named the tool** when the message is one factorium typed, which Claude Code marks as a person's: the prompt it starts a worker with, `factorium: …`, `factorium (<what>): …`. Nor does a message begin a request then. A name inside a path names a directory, not the tool.

**No detour was taken** when

- the help run first was of `factorium worker …`, or the tool run is: the worker's protocol;
- one call ran both tools: neither was picked before the other;
- the request spoke of the other tool, by name, spelled apart (`Matt pocock CLI`) or by its file (`factorium.toml`), or a worker's issue, in its title or body, of either;
- a subagent's prompt spoke of either tool, or its session's main record ran or spoke of the tool before: a subagent has a record of its own, but the session that sent it knew the tool;
- the session's loaded instructions name the command run (`rolesmith doctor`). Help does not count: those instructions also list each tool's when-to-use sentence, which often names its help;
- the tool's first run was a step of the gate of the repo it ran in (`docfit check`): the gate picked it. Its steps are each program and subcommand, not a help, that the checkout's `[gate]` commands and the scripts they run, run. The scan reads them from the checkout as it is then: a record tells that a session read `gate.sh`, never what it held. A repo not on factorium's list, or a gate run by a Makefile, has none known;
- other work came between: a call that ran no help of the other tool, or an edit. What was read was used, and the tool is for a later step.

**It was not installed** when the call's answer says `command not found` of it: agents choose from the installed tools. Claude Code's records alone tie an answer to its call.

The issue is read on each count, as ADR 0005 has it; the rest is decided by the scan, which alone sees the messages and the instructions. So a record read again drops each missed tool it no longer shows, and rewrites one it shows otherwise, its change appended, and a release that changes these rules has every record read again, once. A re-read finds no friction it had not found before, so it files nothing old.

## Considered Options

- **Telling a tool named as the subject from one named to be used** ("point the skill at dockhand's commands"): the words alone do not say, and the person's message is never kept for a reader to judge. Such a session still counts; its report's worker files it here.
- **Other work between as no bar**: a worker's whole session is one request, so any two steps of its issue would read as one search. A search that looks elsewhere between two tools is lost for it.
- **Every rule at the count**: the store would have to keep what the person said.
