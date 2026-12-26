//! The `frictionfit` binary: it parses a command into a `Request`, carries it
//! to `handle` (in-process, the feature `local`), and prints its `Answer`
//! with the exit code the answer derives.

use std::{
    ffi::OsString,
    io::{self, Write},
    process::ExitCode,
};

use agent_cli_runtime::changes::ChangesCommand;
use agent_cli_runtime::stream;
use agent_help::Help;
use clap::{CommandFactory, FromArgMatches, Parser, Subcommand, error::ErrorKind};

// Apart from the imports above, so its place does not hang on the name.
use frictionfit_core::{Answer, Refusal, Request};

agent_help::binary!(frictionfit_core::BINARY);
#[cfg(feature = "local")]
use frictionfit_service as service;

#[cfg(not(feature = "local"))]
compile_error!("no transport: build with the feature `local`");

/// What `--version` says: the release `packaging/release.sh` stamps,
/// `FRICTIONFIT_RELEASE`, else Cargo.toml's version.
const VERSION: &str = match option_env!("FRICTIONFIT_RELEASE") {
    Some(release) => release,
    None => env!("CARGO_PKG_VERSION"),
};

/// frictionfit: finds where agents read a tool's source to learn what its help should have said.
///
/// A friction report, an issue titled `friction report <tool>: …` on a checkout of factorium, is frictionfit's alone: what counts as a friction, the scan, and the report's text and filing are all here. factorium has no friction code: it only keeps the issues in its tracker and runs `frictionfit next --all` among frictionfit's own `[idle]` tasks. To change what a report counts or says, file on frictionfit's checkout, not factorium's.
///
/// A tool is a checkout of this host's factorium (`factorium checkout list`) that has a program, known by its origin URL: a program of the checkout's name is on the PATH, or the checkout tracks a `src/main.rs`. A library or an app has no help to grow: it makes no frictions and gets no report. A friction is one tool call in this host's Claude Code (`~/.claude/projects`) or `agy` (`~/.gemini/antigravity-cli/brain`) session records that read a tool's source: a `Read`, `Grep` or `Glob` (in `agy`: `read_file`, `view_file`, `list_dir`, `grep_search`, `find_by_name`) of a path in any clone of its repository, a shell command (`Bash` or `agy`'s `run_command`) that reads one (`cat`, `sed`, `grep`, `head`, `tail`, `rg`, `find`, `ls`, after any `cd`, `cd -` going back to where the last `cd` of the call left) or shows one from a revision (`git show <rev>:<path>`, the path from where git runs, after any `cd` or `-C`), `gh api repos/<o>/<r>/contents|git/trees|git/blobs…`, `gh repo clone` or `git clone` of it. A command whose output is thrown away (`>/dev/null`), `ls -d` and `sed -i` read nothing.
///
/// A read no help could spare is no friction:
///
/// - A session that ran in the tool's own repository or one of its worktrees, or that edits or writes a file in the tool's repository (`Edit`, `Write`, `MultiEdit`, `NotebookEdit`, or `agy`'s `edit_file`, `write_file`, `write_to_file`, `replace_file_content`, `multi_replace_file_content`) or changes that repository by a shell command, is working on the tool: its reads of that tool are none, those before the edit among them, its subagents' too, and edits are never counted as reads (reads of other tools still count; reading an absolute path or `cd`-ing to inspect a file is not an edit). The shell commands taken as a change are `git commit` run in the repository (after any `cd`, or with `-C`; not `--dry-run`, `--short`, `--porcelain`, `--long` or `--help`) and `sed -i` of a file in it; another, a script given the file among them, is not seen as one, nor is one run where only the shell knows (`cd $DIR && git commit`). git says so of a directory that exists; of a worktree removed before the scan, factorium does, which still names the worktree and checkout of each worker it started (`factorium workers --all`). A removed worktree that was no worker's is in no repository.
/// - A session another session started counts as that one's, as its subagents do: where the starter ran (a worktree, the control center, the watch's directory) and what it was working on, filed on or registered is the started one's too, so a blind reviewer a worker of the tool starts (`claude -p …`) in no repository makes no friction of that tool; its reads of another tool still count, as do all of one whose starter was not working on the tool. Its Claude Code record names the starter in a line of `type` `derived-from`, and a starter may itself be started. What a started session works on says nothing of its starter.
/// - A session that files an issue on the tool's checkout (`factorium worker file <tool> …`, `factorium issue add <tool> …`), comments on an issue there (`factorium issue comment <tool> …`; asking the `--help` of any of these does neither) or registers the tool's checkout (`factorium checkout add <tool> …`; asking its `--help` registers none) was diagnosing or onboarding the tool: none of its reads of that tool count, those before the filing, comment or registration among them. A filing or comment on the variable of a `for` loop (`for r in a b; do factorium issue add $r …; done`) is one on each of the loop's literal words; one made inside a script of another language is not seen. A session that does none of these on the tool, or only on another checkout, still makes them.
/// - A file the tool's repository ignores (build output), as `git check-ignore` says in the tool's checkout (an untracked non-root path absent on disk there is also checked with a trailing `/`, so directory-only rules like `target/` still match after cleanup), whichever clone was read.
/// - A directory of the tool, its root among them, read by a worker whose issue bumps that tool (titled `Bump <tool> to …`, or holding a task of idle work whose `kind` is `drift-<tool with _>`, which moves its pin of the tool): it looks at what changed. A single file it reads is a friction.
/// - A read of the tool at the commit the worker's checkout pins: a tracked file at the checkout's root whose name holds the tool's between its `.`, `-` or `_` (`.bizkernel-rev`) pins each commit of the tool it ever held, in the checkout's history, that git finds in the tool's checkout. A tool call that names such a commit, by seven or more of its hex digits (`git show 05b05fa:cli/src/abi.rs`, `git grep x 05b05fa`, `git cat-file -t 05b05fa…`), or reads the pin file (`cat .bizkernel-rev; ls ~/Developments/bizkernel/examples`), reads the reference the worker ports or compares with, which no help of the tool carries. Every read of that call is spared; a read of the tool at another commit, or of its working tree in a call that names no pin, is a friction.
/// - A file the worker's own issue names as the tool's, in its title or body as they are now: right after the tool's name (`<tool>'s <file>`) or below it (`~/Developments/<tool>/<file>`). Right after the name, the end of the file's path is enough, from a directory on: `<tool>'s common/alignment.md` names `src/help/common/alignment.md`, `alignment.md` alone only the one at the root. Or by its path alone, apart from the tool's name: the path whole and below a directory (`both are in cmd/main/a_test.mbt`), where the issue also holds the tool's name, as a word or as a directory of a path (`…/worktrees/<tool>/…`, `~/Developments/<tool>`), and, of the checkouts it so names and the worker's own, only the tool's tracks that file (`git ls-files`); a path another of them tracks too may be that one's, and the read counts. Or beside a thing of the tool's, in one sentence: `<tool>'s <thing>` and the end of the file's path, where a directory above that end holds the thing between its hyphens ("`factorium.toml`, as agent-cli's skeleton does it" names `crates/agent-cli-skeleton/templates/factorium.toml`); a thing no directory of the file holds, or a path in another sentence, names none. Or by its name alone, in one sentence or list item with the tool's name: "tide-xcode: … claimed through `Claims.swift`" names `runtime/Sources/TideHost/Claims.swift`, where of the checkouts the issue so names and the worker's own only the tool's tracks a file of that name, below whichever directory (`git ls-files`); a name with no `.` is a word and names none. The directory of a file so named is none either, read by the call that reads the file (`cat cmd/main/a_test.mbt cmd/main/moon.pkg*`) or by a later call of the session (`grep -rn 'fn f' cmd/main`; not the directory above a directory the issue names), nor the tool's root, read by a session whose every other read of the tool is a file its issue names, or spared by another rule, one at least named. Another file it reads is a friction, as is the directory of a file it names in a session that had not read the file.
/// - A directory of the tool, below its root, that a shell command only lists (`ls`), in a tool call that also reads the tool's configuration or a file the worker's issue names, every other read of the tool in that call spared by either or by a survey (`cat factorium.toml; ls packaging tests` counts neither, where `packaging` holds only the cut's scripts): a look at how the checkout is laid out beside them. A directory listed by a call with a read that counts, one searched too (`grep -r`, `find`), or one whose path is written from where the call ran, is a friction.
/// - A read of any tool but factorium by a session of factorium's watch, its subagents with it: it is sent to a checkout to repair it. Its sessions are those that ran in the directory `factorium workers --all` answers as `watch.dir`, or below it. The watch works with factorium itself, so its reads of factorium's source are frictions.
/// - A survey, which reads checkouts as data, not to learn a tool: a read of a file the session also read in another checkout (one repo's `factorium.toml` after another's), a file read by the same call as such a file and in the same directory of the same checkout, not its root (`core/core.mbt` beside `core/json.mbt`, the session having read another checkout's `core/json.mbt` too), a file in the directory of one surveyed so in an earlier call with two other checkouts at least, read by a call that reads nothing else of the tool (`service/moon.pkg` after a call over `service/webdriver.mbt` and two other repos' files; with one other checkout, which may be the session's own, it counts, as does a file of another directory), any read of a tool call that read another git repository too — a registered checkout (with a program or not, the checkout the session works on among them) or an unregistered git repository (identified by its origin URL, or its real root when it has none), whether reached by explicit paths, `cd`, or comma-separated shell brace lists (`{a,b,…}`, skipping `${…}` and bounded) expanded without running a shell before cutting globs (one grep over many repos' scripts, a manifest search across `~/Developments/{dockhand,moonlight,ringmaster}/**/moon.pkg`, reading a tool's source and then `cd ../other` to grep an unregistered sibling repo, a grep of a library and the tool for the library's callers, a worker reading another tool's `src/cli.rs` beside its own, as a pattern; a brace list of subdirectories within one repository alone stays one repository and counts, as does `cd` into another repository without a direct shell reader on it), and a checkout's configuration, wherever it is read from: `factorium.toml`, `truefit.toml`, `slimfit.toml`, `docfit.toml`, the records the fits keep (`.truefit`, `.slimfit`, `.docfit`), `agent-cli.toml`, the agent setup (`rolesmith.toml`, `.claude/skills`, `.agents/skills`), git's own configuration of the checkout (`.git`, `.gitmodules`, `.gitattributes`, `.gitignore`), each directory with everything below it, `gate.sh`, and each script of the checkout its gate or its cut runs: those its `factorium.toml`'s `[gate]` commands and `[cut]` `steps` run (`packaging/release.sh`), and those a script of them runs or sources in turn, written as a path in the checkout (`models/margin.sh`, `. scripts/moon-path` in `gate.sh`). A directory is configuration too when the checkout tracks files below it and every one of them is: `wc -l packaging/*`, kept as `packaging`, where the gate or the cut runs each script there. The file is where those facts live; a copy in help would be a second home. A read of one checkout's other files counts, its help run before it or not, a script neither its gate nor its cut runs and the skill the tool publishes (`skills/<tool>/SKILL.md`) among them, but by a worker of a missed-tool report of its own checkout (`friction report <checkout>: missed …`), which reads another tool's skill for its when-to-use sentence, as data for its own.
/// - A glance, by a session studying another program, at a checkout named after it: the session never runs the tool, before or after, reads nothing of it but its root and its `README*`, and the call that reads asks the help of a program that is no tool here and whose name is a part of the tool's, between its hyphens (`rex --help; ls ~/Developments/factorium-rex`). It looks whether the checkout is that program's source. A root or README read in a call of its own counts, as does one by a session that also runs the tool or reads another file of it.
/// - A look at unlanded work: a read of a path in the worktree of a worker of the tool (`factorium workers --all`), before that worker's work landed: its `status` was not yet `ended` with `why` `landed`, whose `since` is the time. No help speaks of what has not landed. The path is as the tool call wrote it, from `/` or the home, or below such a directory the call moved to (`cd`); one written from where the call ran counts, as does a read in the worktree after the landing, and one of the tool's clone.
/// - Any read of a session that ran in the owner's control center.
///
/// A session that ran in the owner's control center, its subagents with it, makes no frictions of any tool: reading the projects is its job. The control center is the directory factorium's setting `owner_chat_dir` names (`factorium settings owner_chat_dir`), or any below it, read on each scan; unset, there is none.
///
/// Each friction has a key, `<tool>:<file>`, the file the path in the repository (`.` its root, shell brace lists expanded without running a shell and any remaining part the shell expands cut off), and evidence: the tool call, the tool's help commands the session ran before it, and up to 300 characters the agent wrote before it, secrets masked; never a tool's output or a user's message.
///
/// A missed tool is the second kind of friction: a session that should have chosen a tool and did not, so the tool's when-to-use sentence fell short, not its help. Agents choose a tool by that sentence, the `description` of its `skills/<tool>/SKILL.md`, which each release copies into its formula as `# agent-when: …`. A session misses a tool when it runs the tool (a shell command whose program is the tool: `<tool> …`, `<tool> --help`) for the first time in the session, and
///
/// - the person named it: their message in the current request holds the tool's name, as a word, not inside a path (Claude Code's `user` entries marked `origin.kind: human`, not a subagent's prompt; agy's `USER_INPUT`), what they pasted (`<pasted_content>`) and the harness added (`<system-reminder>`) left out; a message factorium typed is no person's: the prompt it starts a worker with (`Your task brief is the file …`), `factorium: …` and `factorium (<what>): …`; or
/// - a detour: every tool run in the request before it was another one tool's help (`slimfit --help`, then `mattpocock-cli help upstream`). A command of the other tool that ran ends the detour: a task may need both.
///
/// It is no detour when the session was sent to either tool, or was at another step:
///
/// - the help run first, or the tool run, was of `factorium worker …`, the worker's protocol: such help is passed over, so a help of another tool before or after it still counts;
/// - one tool call ran both tools, or tool calls of one assistant message did, the other tool's help and then the tool, whatever results came between (in a Claude Code record, entries of one `message.id`; in an `agy` transcript, one entry): neither was picked before the other;
/// - the person's message spoke of the other tool, or a worker's issue, in its title or body as they are now, of either tool: by its name, by words that run together are its name (`Matt pocock CLI`), or by a file of its own (`factorium.toml`);
/// - it was a subagent's, whose prompt, or a message sent it later, spoke of either tool, or whose session's main record ran the tool or spoke of it (the person's message, or what the agent wrote) before the subagent ran it;
/// - the instructions loaded into the session (its `CLAUDE.md` files) name the command run, its program and subcommand, as code (`rolesmith doctor <role>`); a help they name still counts;
/// - the tool's first run was a step of the gate of the repository it ran in (`docfit check`, after any `cd`): a command, not a help, whose program and subcommand the gate runs too, whatever its other words. The gate's steps are read on each scan from the repository's checkout on factorium's list, as it is then: the commands of `[gate]` in its `factorium.toml`, and the shell scripts of the checkout they run, and those run in turn. A command only its cut runs, a program the gate runs with no subcommand, and one it runs by other means (a Makefile) are no such step, nor is any in a repository not on the list;
/// - other work came between the other tool's help and the tool: a tool call that ran no help of the other tool (a file read, a commit), or an edit. The tool was for a later step.
///
/// Named or after a detour, a tool its first call found not installed (the call's answer says `command not found` of it, in a Claude Code record) is not missed: agents choose from the installed tools. A named tool the session only ever asks for its help or version (`--help`, `-h`, `help`, `--version`, `-V`, with `command -v`/`-V` not a run) without executing a command of it anywhere in the session is not missed: it was only inspected as a subject or reference. A session that asks for help or version first and later runs a command of the tool still counts, on the first run's line and carrying both calls. A tool the person named as the subject whose command the session still runs counts: the words alone do not tell it from one named to be used.
///
/// A request runs from a person's message to their next; a session with none is one request. A tool the session ran before is not missed, nor one of a session working on the tool, filing or commenting on its issues or registering it, or in the control center, as for reads. Its key is `<tool>:skills/<tool>/SKILL.md#description`, the thing to change; its evidence the tool calls of the request (of a detour, the other tool's help and then the tool), the help run before, up to 300 characters the agent wrote, and `"named": true` when the person named it: their message is matched against the tools' names and never kept or quoted.
///
/// Every command prints one JSON object on stdout. A refused command prints `{"error": "…", "faults": [{"code", "message", "fix"}]}` and exits non-zero; its codes:
///
/// {table:refusal}
///
/// A command the runtime refused exits 1, its codes:
///
/// {table:runtime_refusal}
///
/// Run `frictionfit <command> --help` before a command's first run; start with `frictionfit init`, then `frictionfit doctor`; `frictionfit next --all` files what it found.
#[derive(Parser)]
#[command(name = "frictionfit", version = VERSION)]
#[command(verbatim_doc_comment, disable_help_subcommand = true)]
struct Cli {
    #[command(flatten)]
    global: Global,
    #[command(subcommand)]
    command: Command,
}

/// The flags every command takes.
#[derive(clap::Args)]
struct Global {
    #[cfg(feature = "local")]
    #[command(flatten)]
    db: agent_help::Db,
}

#[derive(Subcommand)]
enum Command {
    /// Begins frictionfit on this host: scans start from now, a write.
    ///
    /// It keeps the time now in the store, unless it keeps one: `doctor` scans the session records written from then on. It answers `{"started": "<time>", "changed": true, "undo": null, "irreversible": "…"}`, or `"changed": false` and the time it began when it had. A beginning is not taken back: `doctor --since <date>` scans before it. With `--dry-run` it reads the store, writes nothing, and answers what the write would.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Init {
        #[command(flatten)]
        dry_run: agent_help::DryRun,
    },
    /// Finds the frictions in this host's session records and answers each tool's of the last 30 days.
    ///
    /// It reads the machine `handle` runs on: `factorium checkout list`, `factorium settings owner_chat_dir`, `factorium workers --all`, `factorium issue show` of the issue of each worker whose frictions it counts, git in each checkout and in each directory a session read, every `*.jsonl` under `~/.claude/projects`, and every `*/.system_generated/logs/transcript.jsonl` under `~/.gemini/antigravity-cli/brain` (with workspace directories from `~/.gemini/antigravity-cli/conversation_summaries.db` when present). It changes no file but its store, where it keeps the frictions it found, which records it read and up to which line, which sessions ran in a tool's own repository, and the directories each session ran in and the tools it ran: a second run reads only the lines added since, and a record not grown is not opened.
    ///
    /// It answers `{"findings": [{"finding": "…", "fix": "…"}], "read": {"records": <n>, "lines": <n>}, "tools": [{"tool": "<name>", "frictions": <n>, "sessions": <n>, "keys": [{"key": "<tool>:<file>", "frictions": <n>, "sessions": <n>}]}], "cursor": "<cursor>"}`, and exits 0 either way: `read` the records it opened and the lines new to it, `tools` the tools with a friction in the last 30 days, the most-read key first, `cursor` the cursor of the store's changes read with them (`frictionfit changes --since <cursor>` answers every write after, once; `null` when nothing was counted: the store did not open, or factorium failed). Each friction's evidence is in the store: `frictionfit db export`, the table `friction`.
    ///
    /// Each tool in `tools` answers too `"reports": {"filed": <n>, "open": <n>}`: the friction reports `next --all` filed on its checkout and how many of them are still open, read from its issues (`factorium issue list <tool> --closed`, `factorium issue show`). doctor files nothing.
    ///
    /// A finding stops the scan, the frictions already kept still answered: frictionfit not begun (`frictionfit init`), no session records. A checkout with no origin is a finding that leaves only its tool out. A worker's issue factorium does not answer is a finding that leaves out that worker's frictions until it does. A directory git or the file system does not answer about within 5 seconds (`FRICTIONFIT_BOUND` seconds, when set, on a host too loaded for git to answer in 5) is a finding that names it, taken as in no repository, and the scan goes on; once it answers, `--since` scans back. On macOS git is not started in the folders of the home macOS guards (`~/Desktop`, `~/Documents`, `~/Downloads`, `~/.Trash`, and `CloudStorage`, `Containers`, `Group Containers` and `Mobile Documents` of `~/Library`), so no scan raises its prompt: a clone there makes no frictions, unless it is a checkout factorium lists. When `factorium checkout list`, `factorium settings owner_chat_dir` or `factorium workers --all` fails, or answers no workers or no `watch.dir`, which frictions count is not known: `tools` is empty and `cursor` null beside the finding, which says nothing of whether a key counts. A factorium worker's session, refused one of these by factorium (`guarded`), checks a key as `frictionfit help report` says. What counts is decided on each run, so the store (`db export`) keeps reads that are not counted or filed: those of a control-center session while `owner_chat_dir` names its directory, and those of a worker, the watch, a glance, an ignored file or a checkout with no program, as `frictionfit --help` says.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Doctor {
        /// Scans back by hand: every record from its first line, the frictions from this date (`YYYY-MM-DD`) or time (`YYYY-MM-DDThh:mm:ssZ`, UTC) on; else from where the last scan stopped, the frictions from `init`'s time on.
        #[arg(long, verbatim_doc_comment)]
        since: Option<String>,
    },
    /// Scans as `doctor` does, then files each tool's new frictions in its one open friction report on the tool's checkout.
    ///
    /// A tool has at most one open friction report of each kind, reads and missed tools: an agent hunting one fact reads several files, so the report is the tool's, not the file's. For each tool with frictions no report holds yet, it reads the tool's issues (`factorium issue list <tool> --closed`, then `factorium issue show <tool> <n>` of each whose title begins `friction report <tool>`): a report of the tool is one whose body holds a line `friction-key: <tool>:<file>`, one such line per file it covers; one filed per key before (`friction report <tool>:<file>: …`) counts too. With one open (the newest, if several are), it adds all the new frictions, whatever files they read, to it as one comment (`factorium issue comment`), with a `friction-key:` line per file. With none open, it files one report (`factorium issue add <tool> "friction report <tool>: agents read <n> files for what the help should say" --body-file -`): how many files agents read, what to do (put what the agents needed into the tool's help, then close it), the evidence grouped by session (each session's files, its tool calls in order, the help it ran before them, what the agent wrote), and one `friction-key:` line per file; a tool whose reports are all closed gets one that names the last ("reported before as <tool>#<n>"). Missed tools go the same way into a report of their own, titled `friction report <tool>: missed in <n> sessions: its when-to-use sentence did not get it chosen`: what to do (change the `description` of `skills/<tool>/SKILL.md`, its when-to-use sentence, then close it), each session's signal (the person named the tool, or a detour), its tool calls, help and what the agent wrote, never the person's message, and its one `friction-key: <tool>:skills/<tool>/SKILL.md#description` line; a read report's line never takes them, nor theirs a read. The store keeps which frictions went into which issue (`db export`, the table `reported`), so a second run files and comments nothing again; which tools have reports is read from the issues every run.
    ///
    /// It answers `{"by": "frictionfit <version>", "tasks": [], "findings": […], "read": {…}, "filed": [{"tool", "keys": ["<tool>:<file>", …], "frictions": <n>, "before": <n or null>, "issue": <n>}], "commented": [{"tool", "keys": […], "issue": <n>, "frictions": <n>}]}` and exits 0 either way: at most one of `filed` or `commented` per tool and kind, `keys` the files its frictions read (of missed tools, the one missed key). `by` and `tasks` are for factorium's `[idle]` tasks line, which reads each answer as one listing tasks: frictionfit files its own reports, so it lists none. A finding (as doctor's, or factorium refusing a call) stops only its tool's filing, the store refusing the scan every tool's; what it did not file it files on the next run. When `factorium checkout list`, `factorium settings owner_chat_dir` or `factorium workers --all` fails, or answers no workers or no `watch.dir`, so the tools, the control center, the workers or the watch are not known, it is refused instead (code `factorium`, exit 3): a run that scanned nothing is never read as done. With `--dry-run` it scans, keeps what the scan found, and answers the same plan, `issue` null for a report it would file, filing and commenting nothing.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Next {
        /// Every tool's new frictions: the only scope `next` takes, so it is refused without `--all`.
        #[command(flatten)]
        all: agent_help::All,
        #[command(flatten)]
        dry_run: agent_help::DryRun,
    },
    /// Answers what the store's writes changed after a cursor, oldest first, and the cursor to pass next: a stream with `--follow`.
    ///
    /// It answers `{"changes": [{"cursor", "at", "kind", "id", "from", "to"}, …], "cursor": "<cursor>"}`: each change is what one write did to one thing, `from` and `to` its JSON before and after, `null` for one created or deleted, its personal fields masked. The kinds: `started` (`init` began frictionfit: `{"at"}`), `friction` (a scan kept a friction, or, `to` `null`, dropped a missed tool its record, read again, no longer shows, one it shows otherwise dropped and kept anew, two changes: `{"record", "line", "tool", "file", "session", "at", "evidence"}`, the evidence's `text`, what the agent wrote, masked `[redacted]`), `working` (a scan found a session in a tool's own repository, editing a file in it, filing or commenting on an issue of it, or registering its checkout: `{"session", "tool"}`), `ran` (a scan found a directory a session ran in: `{"session", "dir"}`), `derived` (a scan found a session another, its `starter`, started: `{"session", "starter"}`), `used` (a scan found a tool a session ran: `{"session", "tool"}`), `surveyed` (a scan found a record line of frictions that read several repositories, one change each: `{"record", "line", "checkout"}`) and `reported` (`next --all` filed or commented a friction: `{"record", "line", "tool", "file", "issue"}`); how far a scan read each record appends none. `doctor` and `db export` answer the cursor of what they read: `--since` it answers every write after that read, once. A cursor older than the changes the store keeps, 7 days, is refused `cursor_expired`: read the store whole again. With `--follow` it prints each change as `{"event": <change>}` as its write commits, until its reader closes it (`| head -1`) or `--limit` were printed, then the cursor past them (`agent-cli help database`).
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Changes(ChangesCommand),
    /// Works with the store.
    #[command(
        subcommand,
        next_help_heading = "Run by the agent",
        verbatim_doc_comment
    )]
    Db(DbCommand),
    /// Shows one topic of this manual, or all of it.
    ///
    /// `frictionfit help all` shows the whole manual. With no topic it answers what `frictionfit --help` does.
    #[command(next_help_heading = "Run by the agent", verbatim_doc_comment)]
    Help {
        /// The topic, or `all`.
        #[arg(verbatim_doc_comment)]
        topic: Option<String>,
    },
}

#[derive(Subcommand)]
enum DbCommand {
    /// Answers the whole store as JSON.
    ///
    /// It answers `{"version": <n>, "tables": {"<table>": [{"<column>": <value>, …}, …]}, "cursor": "<cursor>"}`: `started` (when `init` ran), `scanned` (each record, the lines and bytes read, and `placed`, 1 once the directories its lines ran in, the tools they ran and worked on, and who started its session are kept), `friction` (each friction: `record`, `line`, `tool`, `file`, `session`, `at`, and `evidence`, JSON of `{"calls": ["…"], "helps": ["…"], "text": "…"}`, and `"named": true` of a missed tool the person named; a missed tool's `file` is `skills/<tool>/SKILL.md#description`), `working` (each session and a tool whose own repository it ran in, edited a file in or committed to, filed or commented on an issue of, or registered), `ran` (each session and each directory, `dir`, it ran in, by its real path), `derived` (each session another started, and that one, its `starter`), `used` (each session and a tool it ran), `surveyed` (each repository — a registered checkout's name, or an unregistered repository's origin or real root — a `record`'s `line` of frictions read, of a line that read several) and `reported` (each friction `next --all` filed or commented, by its `record`, `line`, `tool` and `file`, and the `issue` it went into); and `"cursor": "<cursor>"`: `frictionfit changes --since <cursor>` answers every write after this read.
    #[command(verbatim_doc_comment)]
    Export,
}

// The topic `report`: what a worker handed a friction report needs to
// check it, which session records showed agents reading the source for.
#[derive(agent_help::Topic)]
#[topic(name = "report")]
/// How a worker handed a friction report checks whether its frictions count, and what it does with one that should not.
///
/// ## Where a session ran
///
/// Each line of a Claude Code session record names the directory the session was in at that line, its `cwd`. A shell `cd` moves it into a directory the session may work in; one that leaves them, Claude Code moves back. A factorium worker starts in its role directory (`~/.local/share/factorium/role/issues/<checkout>-<n>-<attempt>`, which is also the name of its records' folder under `~/.claude/projects`), in no repository, and is in its worktree on each line whose `cwd` is there. An `agy` transcript under `~/.gemini/antigravity-cli/brain/<conversation-id>/.system_generated/logs/transcript.jsonl` uses `<conversation-id>` as its `session` and gets its directories from `~/.gemini/antigravity-cli/conversation_summaries.db` (`workspace_uris`, inheriting any parent conversation's) and any `Cwd` on `run_command`. A session ran in every directory any of its lines names, its subagents with it: one line in the tool's repository or worktree makes all of the session's reads of that tool none, those before that line too.
///
/// ## Checking one friction
///
/// `frictionfit db export` holds what the scan kept: the table `friction` each read (its `session`, `record` and `line`), `ran` each directory each session ran in, `working` each session and a tool whose repository git answered it ran in, edited a file in or committed to, or that it filed or commented on an issue of or registered, and `derived` each session another started, with that one, its `starter`: the starter's rows of `ran` and `working`, and its own starter's, are the session's too. `working` is written when the scan reads the line, so a worker whose worktree was removed before the scan is missing from it: whether its reads count is decided on each count, from `ran` and the worktrees `factorium workers --all` names, as are the control center, the watch, ignored files, a bump's directories, the files a worker's issue names, a look at unlanded work and a glance (from `used`, the tools each session ran). A row of `friction` is no proof that it counts: `frictionfit doctor` answers the keys that count now, by tool. When its `cursor` is not `null`, a key it does not answer no longer counts: a rule added since the report was filed leaves it out, its reads are older than 30 days, or a finding names what was left out. When its `cursor` is `null` it counted nothing, and its empty `tools` says nothing of any key: never close a report on it (When doctor counts nothing, below). How the tool's earlier reports were closed, and why: `factorium issue list <tool> --closed`, those titled `friction report <tool>`, and `factorium issue show <tool> <n>` of each, its `reason` and comments.
///
/// ## When doctor counts nothing
///
/// `doctor`'s `cursor` is `null` and its finding says why: in a factorium worker's session, factorium refusing it a read (`guarded`), such as `factorium settings owner_chat_dir`. Then check the key by hand, with reads a worker may run. Take its rows of `friction` in `frictionfit db export` (`tool` and `file` are the key's two parts) whose `at` is in the last 30 days; the key counts when at least one of them is left out by none of these:
///
/// - `working` holds the row's `session`, or a session it was started from (its `starter` in `derived`, that one's in turn), with the tool.
/// - A `dir` that `ran` holds for one of those sessions is, or is below, the `worktree` of a worker whose `checkout` is the tool, or, of any tool but factorium, `watch.dir` (both in `factorium workers --all`).
/// - Such a `dir` is, or is below, the control center: `owner_chat.dir` in `factorium doctor`, where no `dir` means none is set.
/// - The other rules of `frictionfit --help` (an ignored file, a bump's directories, a file the worker's issue names, a survey, a look at unlanded work, by the row's `at` and the workers' `since`, a glance, for which `used` holds the tools each session ran), held against the row's `evidence` and, for a worker's session, its issue (`factorium issue show`).
///
/// The export holds what the last scan kept, which factorium's `[idle]` runs daily: every read a report names is in it.
///
/// ## What to do with the report
///
/// - The agents hunted a fact of how to use the tool: put it into the tool's help, as the report says, and land it.
/// - A friction is a read no help could spare (the agent was working on the tool, repairing it, or following its issue), and no rule of `frictionfit --help` leaves it out, or one should have and did not: that is frictionfit's to fix. File it on frictionfit's checkout with the session, the record and the line, and the directories `ran` holds for it.
/// - Nothing is left for the tool's help: change nothing in the tool, and close the report with `factorium worker done --no-landing "<why each session needed no help>"`.
///
/// ## A missed-tool report
///
/// A report titled `friction report <tool>: missed …` is of sessions that should have chosen the tool and did not (`frictionfit --help`, "A missed tool"). Its record line is the call that ran the tool first; `ran` and `working` say where the session was. Change the `description` of `skills/<tool>/SKILL.md` so it says what those sessions were asked to do, in the words people use: it is the tool's one when-to-use sentence. A session right not to choose the tool (the other tool was the one the task needed, and no rule of `frictionfit --help` says so, or the person named the tool only as the subject of their request and the session still ran a command of it) is frictionfit's to fix: file it on frictionfit's checkout with the session, the record and the line.
struct Report;

/// The manual: every command, the topics, and the refusal codes.
fn help() -> Help {
    Help::new(Cli::command())
        .topic::<Report>()
        .table::<Refusal>("refusal")
        .table::<agent_cli_runtime::Refusal>("runtime_refusal")
}

/// What the binary prints: Markdown help, or one JSON answer.
enum Printed {
    Help(String),
    Answer(Answer),
    /// What a stream printed line by line: its exit code.
    Done(u8),
}

/// Runs `frictionfit` with `args`, its own name first: prints its one answer on
/// stdout and returns its exit code.
pub fn main(args: impl IntoIterator<Item = OsString>) -> ExitCode {
    let (text, code) = match run(args) {
        Printed::Help(markdown) => (markdown, 0),
        Printed::Answer(answer) => (json(&answer), answer.exit_code().get()),
        Printed::Done(code) => (String::new(), code),
    };
    // A reader that closed early (a broken pipe) is a quiet end.
    let _ = write!(io::stdout().lock(), "{text}");
    ExitCode::from(code)
}

/// Parses `args` and answers them.
fn run(args: impl IntoIterator<Item = OsString>) -> Printed {
    let help = help();
    let command = match help.clap() {
        Ok(command) => command,
        Err(error) => return Printed::Answer(Answer::usage(error.to_string())),
    };
    let matches = match command.try_get_matches_from(args) {
        Ok(matches) => matches,
        // `--help` and `-h`, at any depth: clap answers from the manual.
        // `--version` and `-V`: `frictionfit <version>`.
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
            ) =>
        {
            return Printed::Help(error.to_string());
        }
        Err(error) => return usage(error),
    };
    let cli = match Cli::from_arg_matches(&matches) {
        Ok(cli) => cli,
        Err(error) => return usage(error),
    };
    #[cfg(feature = "local")]
    let process = service::Process {
        db: cli.global.db.db.clone(),
        version: VERSION,
    };
    // Carries a request to `handle` in this process.
    #[cfg(feature = "local")]
    let local = |request| {
        let (input, output) = (&mut io::empty(), &mut io::sink());
        service::handle(&process, request, input, &mut stream::Events::to(output))
    };
    let transport = local;
    // Runs a stream command in this process, its lines printed as they come.
    #[cfg(feature = "local")]
    let streamed = |request| {
        let (input, output) = (&mut io::stdin().lock(), &mut io::stdout());
        Printed::Done(stream::here(input, output, |input, events| {
            service::handle(&process, request, input, events)
        }))
    };
    let request = match cli.command {
        Command::Help { topic } => {
            let markdown = match topic {
                None => help.index(),
                Some(topic) => help.topic_help(&topic),
            };
            return match markdown {
                Ok(markdown) => Printed::Help(markdown),
                Err(error) => Printed::Answer(Answer::usage(error.to_string())),
            };
        }
        Command::Init {
            dry_run: agent_help::DryRun { dry_run },
        } => Request::Init { dry_run },
        Command::Doctor { since } => match since.as_deref().map(Answer::since) {
            None => Request::Doctor { since: None },
            Some(Ok(since)) => Request::Doctor { since: Some(since) },
            Some(Err(refused)) => return Printed::Answer(refused),
        },
        Command::Next {
            all: agent_help::All { all },
            dry_run: agent_help::DryRun { dry_run },
        } => {
            if !all {
                return Printed::Answer(Answer::usage(String::from(
                    "next takes --all: it files every tool's new frictions",
                )));
            }
            Request::Next { dry_run }
        }
        Command::Db(DbCommand::Export) => Request::DbExport,
        Command::Changes(command) => return streamed(Request::Changes(command)),
    };
    Printed::Answer(transport(request))
}

/// The answer to arguments clap refused.
fn usage(error: clap::Error) -> Printed {
    Printed::Answer(Answer::usage(error.to_string().trim_end().to_owned()))
}

/// `answer` as one line of JSON.
fn json(answer: &Answer) -> String {
    match serde_json::to_string(answer) {
        Ok(line) => format!("{line}\n"),
        Err(error) => format!("{{\"error\": \"{error}\"}}\n"),
    }
}

#[cfg(test)]
mod tests {
    /// The one test a tool needs for its manual.
    #[test]
    fn the_manual_is_whole() {
        agent_help::check(&super::help()).unwrap();
    }

    /// clap refuses a malformed command tree here, not when a run reaches it.
    #[test]
    fn the_command_tree_is_well_formed() {
        <super::Cli as clap::CommandFactory>::command().debug_assert();
    }

    /// What `frictionfit args` prints, and its exit code.
    fn printed(args: &[&str]) -> (String, u8) {
        let args = ["frictionfit"].iter().chain(args);
        match super::run(args.map(std::ffi::OsString::from)) {
            super::Printed::Help(markdown) => (markdown, 0),
            super::Printed::Answer(answer) => (super::json(&answer), answer.exit_code().get()),
            super::Printed::Done(code) => (String::new(), code),
        }
    }

    /// A report's worker learns from help, not the source, how to check
    /// whether a friction counts, and what to do with one that should not.
    #[test]
    fn help_report_says_how_to_check_a_friction() {
        let (report, code) = printed(&["help", "report"]);
        assert_eq!(code, 0, "{report}");
        let facts = [
            "`cwd`",
            "`ran`",
            "`working`",
            "factorium workers --all",
            "frictionfit doctor",
            "`cursor` is `null`",
            "`owner_chat.dir`",
            "--no-landing",
            "skills/<tool>/SKILL.md",
        ];
        for fact in facts {
            assert!(report.contains(fact), "{fact}: {report}");
        }
        assert!(printed(&["--help"]).0.contains("frictionfit help report"));
        assert!(printed(&["--help"]).0.contains("A missed tool"));
        assert!(
            printed(&["--help"])
                .0
                .contains("~/.gemini/antigravity-cli/brain")
        );
        assert!(
            printed(&["doctor", "--help"])
                .0
                .contains("~/.gemini/antigravity-cli/brain")
        );
    }

    #[test]
    fn help_answers_the_index_the_whole_manual_or_a_refusal_naming_the_topic() {
        let index = printed(&["help"]);
        assert_eq!(index, printed(&["--help"]));
        // Only the whole manual holds a command's own flags.
        let since = "`--since <SINCE>`";
        let (all, code) = printed(&["help", "all"]);
        assert_eq!((all.contains(since), code), (true, 0), "{all}");
        assert!(!index.0.contains(since), "{}", index.0);
        let (refused, code) = printed(&["help", "nope"]);
        assert_eq!(code, 2, "{refused}");
        assert!(refused.contains("\"code\":\"usage\""), "{refused}");
        assert!(refused.contains("nope"), "{refused}");
    }
}
