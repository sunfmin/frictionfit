# A missed tool is a friction of its when-to-use sentence

Agents choose a tool from a list by one sentence each: the `description` of the tool's `skills/<tool>/SKILL.md`, which each release copies into its formula as `# agent-when: …`. A sentence that does not say what people ask makes agents miss the tool. Two fresh agents, given the same five tools and 「帮我对这个仓库做一次重构 review」, ran `slimfit --help` first when mattpocock-cli's sentence read "Runs Matt Pocock's skills as steps", and `mattpocock-cli help upstream` once it named "review code or its architecture, refactor".

A friction counts a help that fell short once the tool was chosen; nothing counted a tool never chosen. The owner asked for a wrong pick to be caught automatically, from real requests, which no fixed list of samples foresees.

So a **missed tool** is a second kind of friction, found in the same session records: a session that runs a tool for the first time, and does not work on it, when

- **the person named it**: their message in the session's current request (Claude Code marks one `origin.kind: human`; agy's `USER_INPUT`) holds the tool's name, which the session had not run, and the agent then runs it; or
- **a detour**: every tool run in the request before it was another one tool's help.

ADR 0010 says which of these the session was sent to, so are none: a step of its repo's gate among them, and how a scan knows one.

A detour asks for help only, not the other tool's commands: a command that ran may be a step of a task that needs both tools, and a scan cannot tell it from a wrong pick. One request runs from a person's message to their next; a session with none (a worker's, a headless one) is one request.

Its key is `<tool>:skills/<tool>/SKILL.md#description`, the thing to change: no file a repository holds is written so. It is kept, counted and filed as a friction is, so ADR 0003, 0005 and 0007 leave it out alike (the control center, the tool's own repository, a session that files on it). A tool has one open report of each kind; a missed-tool report is titled `friction report <tool>: missed …`, says to change that description, and gives each session's signal, calls, help and what the agent wrote.

What the person said is matched against the tools' names and never kept: the evidence says only that they named the tool. What they pasted and what the harness added are not their words.

## Considered Options

- **Only fixed routing samples**: real requests are worded in ways no sample list foresees.
- **Quoting the request that was missed**: frictionfit's evidence never holds a user's message; the first ~100 characters could be allowed by a later decision.
- **A kind column in the store**: a key of its own carries the kind through the store, the counts and the reports as they are, with no migration.
- **One report for both kinds**: the two ask for changes to different homes, help and the skill's description, by different workers' judgement.
