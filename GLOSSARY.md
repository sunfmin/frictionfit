# Glossary

The words frictionfit uses, each once.

- A **tool** is a program with a Git checkout below `--root` (`FRICTIONFIT_ROOT` or `~/Developments`), known by its origin URL. A checkout with no program (a library, an app) is not a tool: it has no help. Any other program (git, xcodebuild, a third party's) is not a tool here.
- **Help**: what a tool says about itself through its own commands (`<tool> --help`, `<tool> help <topic>`): its only manual.
- **Friction**: one time an agent read a tool's source to learn what the tool's help should have said: a local file in a clone of the tool's repository (its README, docs and ADRs included), or the repository fetched through `gh api …/contents|git/trees|git/blobs`, `gh repo clone` or `git clone`. _Avoid_: help gap.

  Reading a tool's source from a session whose working directory is inside that tool's own repository or worktree, or that edits or writes a file in it (`sed -i` too) or commits to it, is not a friction: that session is working on the tool, as is a worker of the tool's checkout whose worktree is gone. A session another started (a process of its own, a fork) counts as its starter's, as a subagent does.

  Filing or commenting on a GitHub issue of the tool also means the session was working on it. This includes reads before the filing.

  The control center's sessions, ignored files and directories inspected to update a pin are excluded. A Ringmaster worker's opening brief gives its task and assigned paths. Its own checkout, files the task names and directories read to find those files are excluded. A session it starts inherits that task. Other workers in the same directory have their own briefs.

  A glance is also excluded. A session studying a different program opens only the root or README of a checkout whose name contains the program's name as a whole component (`demo` in `demo-cli`) and never runs that checkout's program.

  Nor is a read at a pinned reference: by a worker whose checkout pins the tool (a file at its root naming the tool and holding a commit of it), in a call that names that commit or reads that file.

  For historical records a saved worker listing can identify reads of unfinished work in an old worktree.

  Nor is a directory only listed (`ls`) by a call whose other reads of the tool are each spared, its configuration or a file the task names among them.

  Nor is a survey: the same file of several checkouts and what one call reads beside it in its directory (or a later call alone, after three checkouts), several repositories read in one call (a library, the session's own checkout, or an unregistered git repo, reached via `cd`, paths, or brace lists expanded without a shell; `cd` alone reads none), another tool's skill read by a missed-tool report's worker, or a checkout's configuration (fits' files and records, `agent-cli.toml`, its agent setup, git's files (`.gitmodules`, `.git/…`), and gate and release scripts and those they run).
- **Missed tool**: a friction of a tool that should have been chosen and was not: a session ran the tool for the first time after the person named it in their message, or, for one request, after only another tool's help (a detour). Its key is `<tool>:skills/<tool>/SKILL.md#description`, the tool's when-to-use sentence, which its report (`friction report <tool>: missed …`) says to change. _Avoid_: routing miss.

  Not one of a session working on the tool, filing on it or in the control center, nor of a tool the session ran before, was sent to (by its request, its brief, its instructions, Ringmaster coordination or its repository's gate), ran for a later step, found not installed, or (when named) only asked for its help or version (`--help`, `-h`, `help`, `--version`, `-V`) without running a command of it.
- The **control center** is the optional directory `FRICTIONFIT_CONTROL_CENTER` names. Its sessions and subagents, including those working in subdirectories, make no frictions.
- **Friction key**: `<tool>:<file>`, the name of what a friction read: the tool and the file of its repository. A friction report holds one `friction-key:` line per file it covers.
- A **friction report** is one task in `frictionfit next --plan`, grouped by tool and kind. Source reads call for better help. Missed tools call for a better skill description. Each task has a `friction-key:` line per file and evidence grouped by session.
- **Evidence**: what a friction report quotes of a friction: the tool calls (command, path, URL, secrets masked), the help commands the session ran before them, and up to ~300 characters the agent wrote around them. Never a tool's output, never a user's message: of a missed tool, only whether the person named it.
- **Session record**: an engine's record of one session, read after the fact; Claude Code's `~/.claude/projects/**/*.jsonl` and `agy`'s `~/.gemini/antigravity-cli/brain/*/.system_generated/logs/transcript.jsonl`.
- **Guarded folder**: a folder of the home macOS opens to a program only once the user allowed it (`~/Downloads`, other apps' data). Git runs there only for discovered tools.
- **Held**: said of a directory the file system or git does not answer about in time. A scan takes it as in no repository, names it in a finding and goes on.
- **Scan**: reading every session record from where the last scan of it stopped (from the start, with `--since`), keeping each friction found and how far each record was read; `doctor` and `next` each begin with one.
