//! A session record (Claude Code or `agy`), one line at a time, and the
//! frictions a session's lines give.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::kept::Derived;
use crate::mask::masked;
use crate::naming::{mentions, names, said, words};
use crate::shell::{Help, Run, path_of, reads};
use crate::{AgentText, Excerpt};

/// One line of a session record, as far as a scan reads it: an assistant
/// entry's text, tool calls, and edited file paths, never a tool's output;
/// of a person's message, only its words (`naming::said`), which a scan
/// matches against the tools' names and never keeps, as of a subagent's
/// prompt (`told`); of the instructions the harness loaded, the commands they
/// name (`instructed`). `message` is the id of the message it is of, which
/// Claude Code writes as an entry for each block: none where the record names
/// none, the entry then a message of its own.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub session: String,
    pub message: Option<String>,
    pub cwds: Vec<String>,
    pub edits: Vec<String>,
    pub at: String,
    pub parts: Vec<Part>,
    pub said: Option<Vec<String>>,
    pub told: Vec<String>,
    pub instructed: Vec<(String, String)>,
}

/// What an assistant entry holds, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// What the agent wrote.
    Text(String),
    /// A tool call, read.
    Call(Call),
}

/// A tool call, read: its id, by which a later line answers it (none in an
/// `agy` transcript, which has none), what evidence shows of it (secrets masked), the help
/// commands it ran, the local paths it read, the repositories it fetched
/// (origin, file), the local paths it changed (`shell::Reads::edits`), the
/// issues it filed or commented on
/// (`shell::Reads::filings`), the checkouts it registered
/// (`shell::Reads::registrations`), and the programs it ran
/// (`shell::Reads::runs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub id: Option<String>,
    pub shown: String,
    pub helps: Vec<Help>,
    pub local: Vec<String>,
    pub remote: Vec<(String, String)>,
    pub edits: Vec<String>,
    pub filings: Vec<Vec<String>>,
    pub registrations: Vec<String>,
    pub runs: Vec<Run>,
}

/// The entry `line` holds, read for a user whose home is `home`: none for a
/// line that is no entry (no session, time or working directory).
pub fn entry(line: &str, home: &str) -> Option<Entry> {
    let value: Value = serde_json::from_str(line).ok()?;
    let session = text(&value, "sessionId")?;
    let at = text(&value, "timestamp")?;
    let cwd = text(&value, "cwd")?;
    let mut parts = Vec::new();
    let mut edits = Vec::new();
    if value.get("type").and_then(Value::as_str) == Some("assistant")
        && let Some(content) = value.pointer("/message/content").and_then(Value::as_array)
    {
        for item in content {
            match item.get("type").and_then(Value::as_str) {
                Some("text") => {
                    if let Some(said) = text(item, "text") {
                        parts.push(Part::Text(said));
                    }
                }
                Some("tool_use") => {
                    if let (Some(name), Some(input)) = (text(item, "name"), item.get("input")) {
                        if let Some(path) = edit_target(&name, input, &cwd, home) {
                            push_unique(&mut edits, &path);
                        } else if let Some(mut call) = call(&name, input, &cwd, home) {
                            call.id = text(item, "id");
                            parts.push(Part::Call(call));
                        }
                    }
                }
                _ => {}
            }
        }
    }
    let cwds = if cwd.is_empty() {
        Vec::new()
    } else {
        vec![cwd]
    };
    Some(Entry {
        session,
        message: value.get("message").and_then(|said| text(said, "id")),
        cwds,
        edits,
        at,
        parts,
        said: person_said(&value),
        told: told(&value),
        instructed: instructed(&value),
    })
}

/// Some older Claude Code records include a worker listing. Use a recorded
/// landing time (milliseconds since the epoch) only for a matching worktree.
/// Ignore user and assistant text and keep no tool output as evidence.
pub fn past_workers(line: &str) -> Vec<(String, Option<u64>)> {
    let mut workers = Vec::new();
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return workers;
    };
    if value["type"] != "user" {
        return workers;
    }
    for item in value
        .pointer("/message/content")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        if item["type"] != "tool_result" {
            continue;
        }
        let Some(content) = item["content"].as_str() else {
            continue;
        };
        let Ok(answer) = serde_json::from_str::<Value>(content) else {
            continue;
        };
        for worker in answer["workers"].as_array().into_iter().flatten() {
            let Some(path) = worker["worktree"].as_str() else {
                continue;
            };
            let landed = worker["status"] == "ended" && worker["why"] == "landed";
            workers.push((path.to_owned(), worker["since"].as_u64().filter(|_| landed)));
        }
    }
    workers
}

/// A Ringmaster brief in this session's user input. Claude Code names the
/// session on every line. In agy the transcript path identifies it.
/// Keep the task and its own file hints apart from other workers' reports,
/// their assignments and the instructions common to the whole crew.
pub fn task(line: &str, session: &str) -> Option<(crate::issue::Issue, Vec<String>)> {
    let value: Value = serde_json::from_str(line).ok()?;
    let content = match value.get("type")?.as_str()? {
        "user" if value["sessionId"] == session => written(value.pointer("/message/content")?),
        "USER_INPUT" => text(&value, "content")?,
        _ => return None,
    };
    let brief = crate::naming::brief(&content)?;
    let mut files = Vec::new();
    let mut title = String::new();
    let mut body = String::new();
    let mut reading = false;
    for line in brief.lines().skip(1) {
        let line = line.trim();
        if let Some(paths) = line.strip_prefix("MAINLY YOURS, no fence:") {
            for path in paths.split(',') {
                push_unique(&mut files, path.trim());
            }
            break;
        }
        if line.starts_with("DONE BEFORE YOU") {
            reading = false;
        } else if line.starts_with("OTHER WORKERS") || line.starts_with("RULES,") {
            break;
        } else if line == "TASK" {
            reading = true;
        } else if reading {
            if title.is_empty() {
                title = line.to_owned();
            } else {
                body.push_str(line);
                body.push('\n');
            }
        }
    }
    Some((crate::issue::Issue { title, body }, files))
}

/// The commands the instructions an entry loaded into the session name
/// (`CLAUDE.md`, its `instructions` attachment): the program and the
/// subcommand each code span begins with.
fn instructed(value: &Value) -> Vec<(String, String)> {
    let mut commands = Vec::new();
    if value.pointer("/attachment/type").and_then(Value::as_str) != Some("instructions") {
        return commands;
    }
    let files = value.pointer("/attachment/files").and_then(Value::as_array);
    for file in files.into_iter().flatten() {
        for line in text(file, "content").unwrap_or_default().lines() {
            for span in line.split('`').skip(1).step_by(2) {
                let mut words = span.split_whitespace();
                if let (Some(program), Some(sub)) = (words.next(), words.next()) {
                    commands.push((program.to_owned(), sub.to_owned()));
                }
            }
        }
    }
    commands
}

/// The programs the answers on `line` say are not installed, each by the id
/// of the call it answers: what a shell says of one (`zsh: command not
/// found: x`, `bash: x: command not found`). Ignore other output here.
pub fn not_installed(line: &str) -> Vec<(String, String)> {
    let mut absent = Vec::new();
    let Ok(value) = serde_json::from_str::<Value>(line) else {
        return absent;
    };
    let items = value.pointer("/message/content").and_then(Value::as_array);
    for item in items.into_iter().flatten() {
        let (Some(call), Some(content)) = (text(item, "tool_use_id"), item.get("content")) else {
            continue;
        };
        for said in written(content).lines() {
            if let Some((before, after)) = said.split_once("command not found") {
                let program = match after.strip_prefix(": ") {
                    Some(program) => program,
                    None => before
                        .trim_end_matches(": ")
                        .rsplit(": ")
                        .next()
                        .unwrap_or(""),
                };
                absent.push((call.clone(), program.trim().to_owned()));
            }
        }
    }
    absent
}

/// The sessions `line` of a Claude Code record says its session was started
/// from, by a process of theirs or as their fork: none for a line of any
/// other type. A session compacted or resumed names itself, no starter.
pub fn derived(line: &str) -> Option<Vec<Derived>> {
    let value: Value = serde_json::from_str(line).ok()?;
    if value.get("type").and_then(Value::as_str) != Some("derived-from") {
        return None;
    }
    let session = text(&value, "sessionId")?;
    let mut derived = Vec::new();
    for starter in value.get("sessions")?.as_array()? {
        if let Some(starter) = text(starter, "id")
            && starter != session
        {
            let session = session.clone();
            derived.push(Derived { session, starter });
        }
    }
    Some(derived)
}

/// The words of a person's message in a Claude Code record: a `user` entry
/// Claude Code marks as typed by a human (`origin.kind`), not a subagent's
/// prompt; none for any other line (a tool's output, a harness's
/// notification, a program's prompt, a worker's brief).
fn person_said(value: &Value) -> Option<Vec<String>> {
    if value.get("type").and_then(Value::as_str) != Some("user")
        || value.pointer("/origin/kind").and_then(Value::as_str) != Some("human")
        || value.get("isSidechain").and_then(Value::as_bool) == Some(true)
    {
        return None;
    }
    said(&written(value.pointer("/message/content")?))
}

/// The words of what a subagent was told in a Claude Code record: its prompt,
/// and any message sent it later; none for any other line.
fn told(value: &Value) -> Vec<String> {
    let flag = |key: &str| value.get(key).and_then(Value::as_bool) == Some(true);
    if value.get("type").and_then(Value::as_str) != Some("user")
        || !flag("isSidechain")
        || flag("isMeta")
    {
        return Vec::new();
    }
    let content = value.pointer("/message/content").map(written);
    said(&content.unwrap_or_default()).unwrap_or_default()
}

/// Whether the session whose Claude Code record is `main` ran or named `tool`
/// before the time `at`: a call ran it, or the person or the agent wrote its
/// name. A subagent of it that runs the tool then misses none (ADR 0010).
pub fn knew(main: &str, tool: &str, at: &str, home: &str) -> bool {
    let knows = |part: &Part| match part {
        Part::Text(text) => mentions(&words(text), tool),
        Part::Call(call) => call.runs.iter().any(|run| run.name == tool),
    };
    for line in main.lines() {
        if let Some(entry) = entry(line, home)
            && entry.at.as_str() < at
            && (mentions(&entry.said.unwrap_or_default(), tool) || entry.parts.iter().any(knows))
        {
            return true;
        }
    }
    false
}

/// The text of a message's or an answer's `content`: itself, or that of its
/// text blocks, a line each.
fn written(content: &Value) -> String {
    let mut written = content.as_str().unwrap_or_default().to_owned();
    for block in content.as_array().into_iter().flatten() {
        if block.get("type").and_then(Value::as_str) == Some("text") {
            written.push_str(&text(block, "text").unwrap_or_default());
            written.push('\n');
        }
    }
    written
}

/// One line of an `agy` (Antigravity CLI) transcript (`transcript.jsonl`),
/// read for conversation `session` (whose workspaces from
/// `conversation_summaries.db` are `workspaces`) and user home `home`: none
/// when the line has no `created_at`. Only `PLANNER_RESPONSE` entries yield
/// agent text (`content`, never `thinking`) and tool calls (`tool_calls`);
/// user input and tool output are never read.
pub fn agy_entry(line: &str, session: &str, workspaces: &[String], home: &str) -> Option<Entry> {
    let value: Value = serde_json::from_str(line).ok()?;
    let at = text(&value, "created_at")?;
    let mut cwds = Vec::new();
    for dir in workspaces {
        push_unique(&mut cwds, dir);
    }
    let default_cwd = workspaces.first().map(String::as_str).unwrap_or("");
    let mut parts = Vec::new();
    let mut edits = Vec::new();
    let said = match value.get("type").and_then(Value::as_str) {
        Some("USER_INPUT") => said(&text(&value, "content").unwrap_or_default()),
        _ => None,
    };
    if value.get("type").and_then(Value::as_str) == Some("PLANNER_RESPONSE") {
        if let Some(said) = text(&value, "content")
            && !said.is_empty()
        {
            parts.push(Part::Text(said));
        }
        if let Some(calls) = value.get("tool_calls").and_then(Value::as_array) {
            for item in calls {
                let (Some(name), Some(args)) = (text(item, "name"), item.get("args")) else {
                    continue;
                };
                let call_cwd = if name == "run_command" {
                    agy_arg(args, "Cwd").filter(|dir| !dir.is_empty())
                } else {
                    None
                };
                if let Some(dir) = &call_cwd {
                    push_unique(&mut cwds, dir);
                }
                let cwd = call_cwd.as_deref().unwrap_or(default_cwd);
                if let Some(path) = agy_edit_target(&name, args, cwd, home) {
                    push_unique(&mut edits, &path);
                } else if let Some(call) = agy_call(&name, args, cwd, home) {
                    parts.push(Part::Call(call));
                }
            }
        }
    }
    Some(Entry {
        session: session.to_owned(),
        message: None,
        cwds,
        edits,
        at,
        parts,
        said,
        told: Vec::new(),
        instructed: Vec::new(),
    })
}

/// The local directory paths named by `agy`'s `workspace_uris` JSON array
/// (each a `file://` URI, percent-decoded).
pub fn workspace_uris(raw: &str) -> Vec<String> {
    let Ok(Value::Array(items)) = serde_json::from_str::<Value>(raw) else {
        return Vec::new();
    };
    let mut dirs = Vec::new();
    for item in items {
        if let Some(uri) = item.as_str()
            && let Some(path) = file_uri_path(uri)
        {
            push_unique(&mut dirs, &path);
        }
    }
    dirs
}

/// Adds `item` to `items` when non-empty and not already present.
fn push_unique(items: &mut Vec<String>, item: &str) {
    if !item.is_empty() && !items.iter().any(|kept| kept == item) {
        items.push(item.to_owned());
    }
}

/// The local path a `file://` URI names, percent-decoded.
fn file_uri_path(uri: &str) -> Option<String> {
    let raw = uri.strip_prefix("file://")?;
    let path = String::from_utf8(percent_decode(raw)).ok()?;
    let trimmed = if path.len() > 1 {
        path.trim_end_matches('/')
    } else {
        &path
    };
    Some(trimmed.to_owned())
}

/// Percent-decodes `%XX` hex escapes in `raw`.
fn percent_decode(raw: &str) -> Vec<u8> {
    let mut out = Vec::new();
    let mut bytes = raw.bytes();
    while let Some(b) = bytes.next() {
        if b == b'%' {
            let mut look = bytes.clone();
            if let (Some(hi), Some(lo)) = (look.next().and_then(hex), look.next().and_then(hex)) {
                out.push((hi << 4) | lo);
                bytes = look;
                continue;
            }
        }
        out.push(b);
    }
    out
}

/// Hex value of an ASCII hex digit.
fn hex(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

/// The string `value` holds under `key`.
fn text(value: &Value, key: &str) -> Option<String> {
    Some(value.get(key)?.as_str()?.to_owned())
}

/// One string argument of an `agy` tool call: values in `transcript.jsonl`
/// are JSON-encoded strings (e.g. `"\"/abs/path\""`), so unquote when valid
/// JSON, or decode the valid JSON string prefix when `agy` truncated it.
fn agy_arg(args: &Value, key: &str) -> Option<String> {
    let raw = args.get(key)?.as_str()?;
    if let Ok(decoded) = serde_json::from_str::<String>(raw) {
        return Some(decoded);
    }
    if !raw.starts_with('"') {
        return Some(raw.to_owned());
    }
    let mut prefix = raw
        .strip_suffix(" bytes>")
        .and_then(|text| text.rsplit_once("\n<truncated "))
        .filter(|(_, digits)| !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()))
        .map_or(raw, |(before, _)| before);
    for _ in 0..3 {
        if let Ok(decoded) = serde_json::from_str::<String>(&format!("{prefix}\"")) {
            return Some(decoded);
        }
        let Some((before, _)) = prefix.rsplit_once('\\') else {
            break;
        };
        prefix = before;
    }
    Some(raw.to_owned())
}

/// The local path a Claude Code file-editing tool call modifies, run in
/// `cwd`: evidence that the session works on that file's repository, never
/// counted as a read.
fn edit_target(name: &str, input: &Value, cwd: &str, home: &str) -> Option<String> {
    let key = match name {
        "Edit" | "Write" | "MultiEdit" => "file_path",
        "NotebookEdit" => "notebook_path",
        _ => return None,
    };
    path_of(&text(input, key)?, cwd, home)
}

/// The local path an `agy` file-editing tool call modifies, run in `cwd`:
/// evidence that the session works on that file's repository, never counted
/// as a read.
fn agy_edit_target(name: &str, args: &Value, cwd: &str, home: &str) -> Option<String> {
    let key = match name {
        "edit_file" | "write_file" => "Path",
        "write_to_file" | "replace_file_content" | "multi_replace_file_content" => "TargetFile",
        _ => return None,
    };
    path_of(&agy_arg(args, key)?, cwd, home)
}

/// The Claude Code tool call `name` with `input`, run in `cwd`, read: none
/// for a tool that reads no files (`Bash`, `Read`, `Grep` and `Glob` do).
fn call(name: &str, input: &Value, cwd: &str, home: &str) -> Option<Call> {
    let (path, pattern) = match name {
        "Bash" => return Some(shell_call(&text(input, "command")?, cwd, home)),
        "Read" => (text(input, "file_path")?, None),
        "Grep" | "Glob" => (text(input, "path")?, text(input, "pattern")),
        _ => return None,
    };
    Some(path_call(name, &path, pattern.as_deref(), cwd, home))
}

/// The `agy` tool call `name` with `args`, run in `cwd`, read: none for a
/// tool that reads no files.
fn agy_call(name: &str, args: &Value, cwd: &str, home: &str) -> Option<Call> {
    let (path, pattern) = match name {
        "run_command" => return Some(shell_call(&agy_arg(args, "CommandLine")?, cwd, home)),
        "read_file" => (agy_arg(args, "Path")?, None),
        "view_file" => (agy_arg(args, "AbsolutePath")?, None),
        "list_dir" => (agy_arg(args, "DirectoryPath")?, None),
        "grep_search" => (agy_arg(args, "SearchPath")?, agy_arg(args, "Query")),
        "find_by_name" => (agy_arg(args, "SearchDirectory")?, agy_arg(args, "Pattern")),
        _ => return None,
    };
    Some(path_call(name, &path, pattern.as_deref(), cwd, home))
}

/// A shell command call, read in `cwd`.
fn shell_call(command: &str, cwd: &str, home: &str) -> Call {
    let read = reads(command, cwd, home);
    Call {
        id: None,
        shown: masked(command),
        helps: read.helps,
        local: read.local,
        remote: read.remote,
        edits: read.edits,
        filings: read.filings,
        registrations: read.registrations,
        runs: read.runs,
    }
}

/// The tools whose call `path_call` reads, Claude Code's and `agy`'s.
const PATH_CALLS: [&str; 8] = [
    "Read",
    "Grep",
    "Glob",
    "read_file",
    "view_file",
    "list_dir",
    "grep_search",
    "find_by_name",
];

/// The local paths the call evidence shows as `shown` read, by a user whose
/// home is `home`: those written from `/` or the home, or below such a
/// directory the call moved to. Where the call ran is not shown, so a path
/// from there is none of them.
pub fn shown_paths(shown: &str, home: &str) -> Vec<String> {
    if let Some((name, _)) = shown.split_once(' ')
        && PATH_CALLS.contains(&name)
    {
        // Its path is written last, after any pattern.
        let path = shown.rsplit_once(" /").map(|(_, path)| format!("/{path}"));
        return path.into_iter().collect();
    }
    reads(shown, "", home).local
}

/// A path-reading tool call (`Read`, `Grep`, `Glob`, `read_file`, etc.).
fn path_call(name: &str, path: &str, pattern: Option<&str>, cwd: &str, home: &str) -> Call {
    let shown = match pattern {
        Some(pattern) => masked(&format!("{name} {pattern} {path}")),
        None => masked(&format!("{name} {path}")),
    };
    let mut local = Vec::new();
    if let Some(path) = path_of(path, cwd, home) {
        local.push(path);
    }
    Call {
        id: None,
        shown,
        helps: Vec::new(),
        local,
        remote: Vec::new(),
        edits: Vec::new(),
        filings: Vec::new(),
        registrations: Vec::new(),
        runs: Vec::new(),
    }
}

impl Call {
    /// Each run of a tool of `checkouts`, in the order run.
    fn tools(&self, checkouts: &[Checkout]) -> Vec<&Run> {
        let mut tools = Vec::new();
        for run in &self.runs {
            if checkouts.iter().any(|c| c.program && c.name == run.name) {
                tools.push(run);
            }
        }
        tools
    }
}

impl Entry {
    /// The local paths the scan needs to know the repository of: where
    /// the entry ran, each file it edited, each path its calls read or
    /// changed, and where they ran a tool of `checkouts`.
    pub fn paths(&self, checkouts: &[Checkout]) -> Vec<String> {
        let mut paths = Vec::new();
        for path in self.cwds.iter().chain(&self.edits) {
            push_unique(&mut paths, path);
        }
        for part in &self.parts {
            if let Part::Call(call) = part {
                for path in call.local.iter().chain(&call.edits) {
                    push_unique(&mut paths, path);
                }
                for run in call.tools(checkouts) {
                    push_unique(&mut paths, &run.dir);
                }
            }
        }
        paths
    }
}

/// A git checkout: its directory name, its repository's origin in
/// `origin::origin`'s form, whether it has a program, so is a tool
/// (`GLOSSARY.md`), and the steps its gate runs, each a program and its
/// subcommand (`survey::steps`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub name: String,
    pub origin: String,
    pub program: bool,
    pub gate: Vec<(String, String)>,
}

/// Where a local path is: its repository's identity (normalized origin URL,
/// or real root path when it has no origin), and the path in the
/// repository, `.` for its root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub origin: String,
    pub file: String,
}

/// One time an agent read a tool's source, or a missed tool: a session
/// that should have chosen the tool and did not (`GLOSSARY.md`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Friction {
    pub tool: String,
    pub file: String,
    pub session: String,
    pub at: String,
    pub evidence: Evidence,
}

/// How the file of a missed tool's friction ends, after its skill's path:
/// no file a repository holds or `gh api` names is written so (ADR 0008).
const DESCRIPTION: &str = "#description";

/// The file of `tool`'s missed-tool frictions: its skill's description,
/// `skills/<tool>/SKILL.md#description`, the one home of its when-to-use
/// sentence, and what its report says to change (ADR 0008).
pub fn missed_file(tool: &str) -> String {
    format!("{}{DESCRIPTION}", skill(tool))
}

/// Where `tool`'s skill is in its repository, `skills/<tool>/SKILL.md`: its
/// frontmatter's `description` is the tool's when-to-use sentence.
pub fn skill(tool: &str) -> String {
    format!("skills/{tool}/SKILL.md")
}

impl Friction {
    /// Whether it is a missed tool, not a read of the tool's source.
    pub fn missed(&self) -> bool {
        self.file == missed_file(&self.tool)
    }

    /// The other tool of a detour, whose help the session ran first: none of
    /// a friction that is none.
    pub fn detour(&self) -> Option<&str> {
        if !self.missed() || self.evidence.named {
            return None;
        }
        let program = self.evidence.helps.first()?.split_whitespace().next()?;
        program.rsplit('/').next()
    }
}

/// What a friction report quotes of a friction: the tool calls (secrets
/// masked), the help commands the session ran before them, what the agent
/// last wrote before them, at most `EXCERPT_CHARS` characters, and, of a
/// missed tool, whether the person named it (`named`): their message itself
/// is never kept.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Evidence {
    pub calls: Vec<String>,
    pub helps: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<AgentText>,
    #[serde(default, skip_serializing_if = "is_false")]
    pub named: bool,
}

/// Whether `value` is false: a field that is says nothing.
fn is_false(value: &bool) -> bool {
    !*value
}

/// What one session's lines read so far tell of the next: the help
/// commands it ran, what the agent last wrote, the tools it works on (it
/// ran in their repository, changed it, or filed or commented on an issue of theirs), the
/// tools it ran, the request it is on, what it was told as a subagent, the
/// commands its instructions name, the programs a call of it found not
/// installed, and what it read of the tools and of the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    /// The message its latest entry is of: that entry's line, where the
    /// record names none.
    message: String,
    helps: Vec<Help>,
    text: Option<String>,
    working: Vec<String>,
    ran: BTreeSet<String>,
    request: Request,
    told: Vec<String>,
    instructed: BTreeSet<(String, String)>,
    /// Each by the id of the call (`not_installed`).
    absent: BTreeSet<(String, String)>,
    /// The files it read of a tool it does not work on.
    others: BTreeSet<String>,
    /// Its reads of a tool it works on that a survey may yet pair, each by
    /// the record line it was on.
    waiting: Vec<(i64, Friction)>,
    /// Named missed-tool candidates whose only runs so far asked for help or
    /// version: confirmed once the session runs a non-help, non-version
    /// command of the tool, each by the record line of its first run (ADR 0010).
    pending: BTreeMap<String, (i64, Friction)>,
}

/// The request a session is on, from a person's message to their next (the
/// whole session, in one with none): the words of that message, and the
/// search for a tool it may be on.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct Request {
    said: Vec<String>,
    search: Search,
}

/// A request's search for a tool, which a detour is a wrong turn of.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
enum Search {
    /// No tool was run yet.
    #[default]
    Before,
    /// Its latest calls each ran one tool's help, and no other tool: that
    /// tool, the calls as evidence shows them, and the last one's message.
    Reading {
        tool: String,
        calls: Vec<String>,
        message: String,
    },
    /// Over: a tool's command, a second tool or other work came after.
    Over,
}

impl Search {
    /// The search after a call of `message`, shown as `shown`, that ran
    /// `runs` of tools, none of them the worker's protocol.
    fn after(self, runs: &[&Run], shown: &str, message: &str) -> Search {
        let Some(first) = runs.first() else {
            // Work before the first help is no step of the search; after it,
            // it is what the help was read for.
            return match self {
                Search::Before => Search::Before,
                _ => Search::Over,
            };
        };
        for run in runs {
            if !run.help || run.name != first.name {
                return Search::Over;
            }
        }
        let mut read = match self {
            Search::Before => Vec::new(),
            Search::Reading { tool, calls, .. } if tool == first.name => calls,
            _ => return Search::Over,
        };
        push_unique(&mut read, shown);
        Search::Reading {
            tool: first.name.clone(),
            calls: read,
            message: message.to_owned(),
        }
    }
}

impl Request {
    /// Takes a call of `message`, shown as `shown`, that ran `runs` of tools,
    /// or an edit, that ran none.
    fn searched(&mut self, runs: &[&Run], shown: &str, message: &str) {
        self.search = std::mem::take(&mut self.search).after(runs, shown, message);
    }
}

/// A worker asking its director or reporting back did not choose the tool.
/// Older records use the former runner's worker subcommand.
fn protocol(run: &Run) -> bool {
    (run.name == "ringmaster" && matches!(run.sub.as_str(), "ask" | "done"))
        || (run.name == "factorium" && run.sub == "worker")
}

/// Whether `run` is a step of the gate of the checkout it ran in, by
/// `places`: the gate picked the tool, not the agent (ADR 0010).
fn gate_step(run: &Run, places: &BTreeMap<String, Place>, checkouts: &[Checkout]) -> bool {
    let Some(place) = places.get(&run.dir) else {
        return false;
    };
    for checkout in checkouts {
        if checkout.origin == place.origin {
            for (name, sub) in &checkout.gate {
                if !run.help && *name == run.name && *sub == run.sub {
                    return true;
                }
            }
        }
    }
    false
}

/// What one entry gives: its read frictions; its missed-tool frictions
/// (ADR 0008), each by the record line the tool was first run on; the tools
/// whose own repository it ran in or that it filed or commented on an issue of,
/// whose source the session reads, before and after, as their own; the tools
/// its calls ran; the repositories its calls read (registered checkouts by
/// name, tools or not, those it works on among them, and unregistered
/// repositories by their origin or root): reading several, it is a survey;
/// and the session's reads of its own tools a survey pairs with the same file
/// of another tool's (ADR 0006), by the record line each was read on, which
/// never count but show that.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub frictions: Vec<Friction>,
    pub missed: Vec<(i64, Friction)>,
    pub working: Vec<String>,
    pub used: Vec<String>,
    pub read: Vec<String>,
    pub own: Vec<(i64, Friction)>,
}

impl Session {
    /// A session none of whose lines is read yet, in whose record `absent`
    /// was not installed (`not_installed`).
    pub fn new(absent: BTreeSet<(String, String)>) -> Session {
        Session {
            absent,
            ..Session::default()
        }
    }

    /// Marks `tool` as worked on by this session in both `taken` and `self`.
    fn mark_working(&mut self, taken: &mut Taken, tool: &str) {
        push_unique(&mut taken.working, tool);
        push_unique(&mut self.working, tool);
    }

    /// Takes the session's next entry, on the record's line `line`:
    /// `places` holds the place of each of its `paths` that is in a
    /// repository with an origin.
    pub fn take(
        &mut self,
        line: i64,
        entry: &Entry,
        places: &BTreeMap<String, Place>,
        checkouts: &[Checkout],
    ) -> Taken {
        let mut taken = Taken::default();
        self.message = entry.message.clone().unwrap_or_else(|| line.to_string());
        if let Some(said) = &entry.said {
            self.request = Request {
                said: said.clone(),
                search: Search::Before,
            };
            self.text = None;
        }
        self.told.extend(entry.told.iter().cloned());
        for (program, sub) in &entry.instructed {
            self.instructed.insert((program.clone(), sub.clone()));
        }
        if !entry.edits.is_empty() {
            self.request.searched(&[], "", &self.message);
        }
        let changed = entry.parts.iter().flat_map(|part| match part {
            Part::Call(call) => call.edits.as_slice(),
            Part::Text(_) => &[],
        });
        for path in entry.cwds.iter().chain(&entry.edits).chain(changed) {
            if let Some(place) = places.get(path) {
                for tool in checkouts.iter().filter(|checkout| checkout.program) {
                    if tool.origin == place.origin {
                        self.mark_working(&mut taken, &tool.name);
                    }
                }
            }
        }
        for part in &entry.parts {
            match part {
                Part::Text(said) => self.text = Some(around(said)),
                Part::Call(call) => self.call(line, entry, call, places, checkouts, &mut taken),
            }
        }
        taken
    }

    /// Takes one tool call of `entry`, on line `line`, its frictions added
    /// to `taken`.
    fn call(
        &mut self,
        line: i64,
        entry: &Entry,
        call: &Call,
        places: &BTreeMap<String, Place>,
        checkouts: &[Checkout],
        taken: &mut Taken,
    ) {
        for help in &call.helps {
            if !self.helps.contains(help) {
                self.helps.push(help.clone());
            }
        }
        // A tool it files or comments on an issue of, or whose checkout it
        // registers, it was diagnosing or onboarding: its reads of it, before
        // and after, are its own.
        for filing in &call.filings {
            if let Some(checkout) = filed_on(filing, checkouts)
                && checkout.program
            {
                self.mark_working(taken, &checkout.name);
            }
        }
        for name in &call.registrations {
            if checkouts.iter().any(|c| c.program && &c.name == name) {
                self.mark_working(taken, name);
            }
        }
        self.runs(line, entry, call, places, checkouts, taken);
        // What it read, local or fetched: each repository's origin and file.
        let mut read: Vec<(&str, &str)> = Vec::new();
        for path in &call.local {
            if let Some(place) = places.get(path) {
                read.push((&place.origin, &place.file));
            }
        }
        for (origin, file) in &call.remote {
            read.push((origin, file));
        }
        // Each repository read (registered checkouts by name, unregistered
        // repositories by their origin or root), and the friction key of each
        // tool read, its own those it works on.
        let mut keys: Vec<(String, String)> = Vec::new();
        for (origin, file) in read {
            let mut matched = false;
            for checkout in checkouts
                .iter()
                .filter(|checkout| checkout.origin == origin)
            {
                matched = true;
                push_unique(&mut taken.read, &checkout.name);
                let key = (checkout.name.clone(), file.to_owned());
                if checkout.program && !keys.contains(&key) {
                    keys.push(key);
                }
            }
            if !matched {
                push_unique(&mut taken.read, origin);
            }
        }
        for (tool, file) in keys {
            let helps = self.helps_of(&tool);
            let friction = Friction {
                tool,
                file,
                session: entry.session.clone(),
                at: entry.at.clone(),
                evidence: Evidence {
                    calls: vec![call.shown.clone()],
                    helps,
                    text: self.text.clone().map(AgentText),
                    named: false,
                },
            };
            if self.working.contains(&friction.tool) {
                self.own(line, friction, taken);
            } else {
                // Its own reads of the file, waiting, are paired now.
                if self.others.insert(friction.file.clone()) {
                    let waiting = std::mem::take(&mut self.waiting).into_iter();
                    let (paired, waiting): (Vec<_>, _) =
                        waiting.partition(|(_, own)| own.file == friction.file);
                    self.waiting = waiting;
                    taken.own.extend(paired);
                }
                taken.frictions.push(friction);
            }
        }
    }

    /// Takes the tools `call` of `entry` on line `line` runs: one the session
    /// runs for the first time, does not work on and has installed is missed
    /// (ADR 0008) when the person named it in this request, or by a detour,
    /// unless that run was a step of the gate. A named tool whose first run
    /// only asks for its help or version waits until the session executes a
    /// non-help, non-version command of it (ADR 0010).
    fn runs(
        &mut self,
        line: i64,
        entry: &Entry,
        call: &Call,
        places: &BTreeMap<String, Place>,
        checkouts: &[Checkout],
        taken: &mut Taken,
    ) {
        let mut tools = call.tools(checkouts);
        for run in &tools {
            push_unique(&mut taken.used, &run.name);
            if self.ran.insert(run.name.clone()) {
                if !self.working.contains(&run.name)
                    && !self.absent(call, &run.name)
                    && let Some(missed) = self.missed(run, entry, call)
                    && (missed.evidence.named || !gate_step(run, places, checkouts))
                {
                    if missed.evidence.named && run.inspects() {
                        self.pending.insert(run.name.clone(), (line, missed));
                    } else {
                        taken.missed.push((line, missed));
                    }
                }
            } else if !run.inspects()
                && !self.working.contains(&run.name)
                && !self.absent(call, &run.name)
                && let Some((first_line, mut missed)) = self.pending.remove(&run.name)
            {
                push_unique(&mut missed.evidence.calls, &call.shown);
                taken.missed.push((first_line, missed));
            }
        }
        // A worker's read of its protocol's help is no step of a search.
        tools.retain(|run| !(protocol(run) && run.help));
        self.request.searched(&tools, &call.shown, &self.message);
    }

    /// Whether `call` found `tool` not installed.
    fn absent(&self, call: &Call, tool: &str) -> bool {
        match &call.id {
            Some(id) => self.absent.contains(&(id.clone(), tool.to_owned())),
            None => false,
        }
    }

    /// The missed-tool friction of the tool `run`, run first by `call` of
    /// `entry`: none when neither signal shows it. Its evidence, of a detour,
    /// is the other tool's calls and help before it.
    fn missed(&self, run: &Run, entry: &Entry, call: &Call) -> Option<Friction> {
        let tool = &run.name;
        let named = names(&self.request.said, tool);
        let mut calls = Vec::new();
        let mut helps = Vec::new();
        if !named {
            let (other, read) = self.detour(run, call)?;
            calls = read.to_vec();
            helps = self.helps_of(other);
        }
        push_unique(&mut calls, &call.shown);
        Some(Friction {
            tool: tool.clone(),
            file: missed_file(tool),
            session: entry.session.clone(),
            at: entry.at.clone(),
            evidence: Evidence {
                calls,
                helps,
                text: self.text.clone().map(AgentText),
                named,
            },
        })
    }

    /// The detour that ends in `run`, by `call`: the tool whose help alone
    /// was read before it, and those calls. None when something sent the
    /// session to either tool (ADR 0010): the call, or its message,
    /// runs the other too, the person spoke of the other, a subagent's prompt
    /// of either, `run` is a worker's protocol, or the session's instructions name the command run.
    fn detour(&self, run: &Run, call: &Call) -> Option<(&str, &[String])> {
        let Search::Reading {
            tool,
            calls,
            message,
        } = &self.request.search
        else {
            return None;
        };
        let told = call.runs.iter().any(|ran| {
            ran.name == run.name
                && !ran.help
                && (self.instructed).contains(&(ran.name.clone(), ran.sub.clone()))
        });
        let sent = told
            || protocol(run)
            || *message == self.message
            || call.runs.iter().any(|ran| &ran.name == tool)
            || mentions(&self.request.said, tool)
            || mentions(&self.told, tool)
            || mentions(&self.told, &run.name);
        if sent { None } else { Some((tool, calls)) }
    }

    /// Takes a read of a tool the session works on, on line `line`: kept
    /// once a survey pairs it, by a read of the same file of another tool;
    /// else it waits for one. A call that read another checkout too is a
    /// survey by `Taken::read`.
    fn own(&mut self, line: i64, own: Friction, taken: &mut Taken) {
        let waits = |(_, read): &(i64, Friction)| read.tool == own.tool && read.file == own.file;
        if self.others.contains(&own.file) {
            taken.own.push((line, own));
        } else if !self.waiting.iter().any(waits) {
            self.waiting.push((line, own));
        }
    }

    /// The help commands of the tool `name` the session ran so far, masked.
    fn helps_of(&self, name: &str) -> Vec<String> {
        let mut helps = Vec::new();
        for help in &self.helps {
            if help.name == name {
                helps.push(masked(&help.line));
            }
        }
        helps
    }
}

/// The checkout whose issue was filed or commented on: the first of its
/// words that names one (an option's value may come before it).
fn filed_on<'a>(filing: &[String], checkouts: &'a [Checkout]) -> Option<&'a Checkout> {
    for word in filing {
        for checkout in checkouts {
            if &checkout.name == word || &checkout.origin == word {
                return Some(checkout);
            }
        }
    }
    None
}

/// What evidence quotes of what the agent wrote: masked, its excerpt.
fn around(said: &str) -> String {
    Excerpt::of(&masked(said)).text().to_owned()
}
