# Glossary

The words frictionfit uses, each once.

- **Tool**: a program whose repository is a checkout on this host's factorium, known by its origin URL. A checkout with no program (a library, an app) is not a tool: it has no help. Any other program (git, xcodebuild, a third party's) is not a tool here.
- **Help**: what a tool says about itself through its own commands (`<tool> --help`, `<tool> help <topic>`): its only manual.
- **Friction**: one time an agent read a tool's source to learn what the tool's help should have said: a local file in a clone of the tool's repository (its README, docs and ADRs included), or the repository fetched through `gh api …/contents|git/trees|git/blobs`, `gh repo clone` or `git clone`. _Avoid_: help gap.

  Reading a tool's source from a session whose working directory is inside that tool's own repository or worktree, or that edits or writes a file in it (`sed -i` too) or commits to it, is not a friction: that session is working on the tool, as is a worker of the tool's checkout whose worktree is gone. A session another started (a process of its own, a fork) counts as its starter's, as a subagent does.

  Nor is any read of a session that files an issue on the tool's checkout, comments on one there or registers it (`factorium checkout add`), before or after: it was diagnosing or onboarding the tool.

  Nor is any read from a session in the control center, of a file the tool's repository ignores, of a directory of the tool by a worker whose issue bumps it (or holds a task that moves its pin of it), of a file the worker's own issue names as the tool's (or by its path alone, where no other checkout it mentions, nor its own, holds it; or in a sentence beside a thing of the tool's, the file below it; and the root, read by a session that reads nothing else of the tool's but such files), or of any tool but factorium by factorium's watch, which repairs the checkouts.

  Nor is a glance: a session that never runs the tool reads only its root or README, in the call that asks the help of another program, no tool here, whose name is a part of the tool's (`rex`, of factorium-rex).

  Nor is a read at a pinned reference: by a worker whose checkout pins the tool (a file at its root naming the tool and holding a commit of it), in a call that names that commit or reads that file.

  Nor is a look at unlanded work: a read in the worktree of a worker of the tool before its work landed.

  Nor is a directory only listed (`ls`) by a call whose other reads of the tool are each spared, its configuration or a file the issue names among them.

  Nor is a survey: the same file of several checkouts and what one call reads beside it in its directory (or a later call alone, after three checkouts), several repositories read in one call (a library, the session's own checkout, or an unregistered git repo, reached via `cd`, paths, or brace lists expanded without a shell; `cd` alone reads none), another tool's skill read by a missed-tool report's worker, or a checkout's configuration (`factorium.toml`, fits' files and records, `agent-cli.toml`, its agent setup, git's files (`.gitmodules`, `.git/…`), and gate/cut scripts and those they run).
- **Missed tool**: a friction of a tool that should have been chosen and was not: a session ran the tool for the first time after the person named it in their message, or, for one request, after only another tool's help (a detour). Its key is `<tool>:skills/<tool>/SKILL.md#description`, the tool's when-to-use sentence, which its report (`friction report <tool>: missed …`) says to change. _Avoid_: routing miss.

  Not one of a session working on the tool, filing on it or in the control center, nor of a tool the session ran before, was sent to (by its request, its issue, its instructions, its worker's protocol or its repository's gate), ran for a later step, found not installed, or (when named) only asked for its help or version (`--help`, `-h`, `help`, `--version`, `-V`) without running a command of it.
- **Control center**: the directory the owner's own sessions run the projects from, the one factorium's setting `owner_chat_dir` names; none while that is unset. A session whose working directory is in it or below it, its subagents with it, makes no frictions, of any tool.
- **Friction key**: `<tool>:<file>`, the name of what a friction read: the tool and the file of its repository. A friction report holds one `friction-key:` line per file it covers.
- **Friction report**: the issue filed on a tool's checkout for that tool's frictions, at most one open per tool and kind (reads, missed tools): its body holds one line `friction-key: <tool>:<file>` per file read, and the evidence grouped by session; later frictions are added as comments while it is open.
- **Evidence**: what a friction report quotes of a friction: the tool calls (command, path, URL, secrets masked), the help commands the session ran before them, and up to ~300 characters the agent wrote around them. Never a tool's output, never a user's message: of a missed tool, only whether the person named it.
- **Session record**: an engine's record of one session, read after the fact; Claude Code's `~/.claude/projects/**/*.jsonl` and `agy`'s `~/.gemini/antigravity-cli/brain/*/.system_generated/logs/transcript.jsonl`.
- **Guarded folder**: a folder of the home macOS opens to a program only once the user allowed it (`~/Downloads`, other apps' data). No scan starts git in one, but in a checkout factorium lists there.
- **Held**: said of a directory the file system or git does not answer about in time. A scan takes it as in no repository, names it in a finding and goes on.
- **Scan**: reading every session record from where the last scan of it stopped (from the start, with `--since`), keeping each friction found and how far each record was read; `doctor` and `next --all` each begin with one.
