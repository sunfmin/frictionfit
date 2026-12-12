//! A session record (Claude Code or `agy`), one line at a time, and the
//! frictions a session's lines give.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mask::masked;
use crate::shell::{Help, path_of, reads};
use crate::{AgentText, Excerpt};

/// One line of a session record, as far as a scan reads it: an assistant
/// entry's text, tool calls, and edited file paths, never a tool's output or
/// a user's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub session: String,
    pub cwds: Vec<String>,
    pub edits: Vec<String>,
    pub at: String,
    pub parts: Vec<Part>,
}

/// What an assistant entry holds, in order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Part {
    /// What the agent wrote.
    Text(String),
    /// A tool call, read.
    Call(Call),
}

/// A tool call, read: what evidence shows of it (secrets masked), the help
/// commands it ran, the local paths it read, the repositories it fetched
/// (origin, file), the issues it filed (`shell::Reads::filings`), and the
/// checkouts it registered (`shell::Reads::registrations`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub shown: String,
    pub helps: Vec<Help>,
    pub local: Vec<String>,
    pub remote: Vec<(String, String)>,
    pub filings: Vec<Vec<String>>,
    pub registrations: Vec<String>,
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
                        } else if let Some(call) = call(&name, input, &cwd, home) {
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
        cwds,
        edits,
        at,
        parts,
    })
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
        cwds,
        edits,
        at,
        parts,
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
    match raw.strip_prefix('"') {
        Some(body) => Some(unescape_json_prefix(strip_truncated_marker(body))),
        None => Some(raw.to_owned()),
    }
}

/// Strips a trailing `agy` truncation marker (`\n<truncated N bytes>`), if present.
fn strip_truncated_marker(text: &str) -> &str {
    let Some(before) = text.strip_suffix(" bytes>") else {
        return text;
    };
    let Some((prefix, digits)) = before.rsplit_once("\n<truncated ") else {
        return text;
    };
    if !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit()) {
        prefix
    } else {
        text
    }
}

/// Decodes the valid JSON string prefix of `body` (its opening `"` already
/// stripped), stopping cleanly at a closing `"` or before an incomplete or
/// invalid escape sequence.
fn unescape_json_prefix(body: &str) -> String {
    let mut out = String::new();
    let mut chars = body.chars();
    while let Some(c) = chars.next() {
        match c {
            '"' => break,
            '\\' => match chars.next() {
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some('/') => out.push('/'),
                Some('b') => out.push('\u{0008}'),
                Some('f') => out.push('\u{000C}'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some('t') => out.push('\t'),
                Some('u') => {
                    let Some(code) = take_hex4(&mut chars) else {
                        break;
                    };
                    if (0xD800..=0xDBFF).contains(&code) {
                        let mut look = chars.clone();
                        if look.next() == Some('\\')
                            && look.next() == Some('u')
                            && let Some(low) = take_hex4(&mut look)
                            && (0xDC00..=0xDFFF).contains(&low)
                        {
                            let hi = code.saturating_sub(0xD800) as u32;
                            let lo = low.saturating_sub(0xDC00) as u32;
                            let scalar = 0x10000_u32
                                .saturating_add(hi.saturating_mul(1024))
                                .saturating_add(lo);
                            if let Some(ch) = char::from_u32(scalar) {
                                out.push(ch);
                                chars = look;
                                continue;
                            }
                        }
                        break;
                    }
                    match char::from_u32(code as u32) {
                        Some(ch) => out.push(ch),
                        None => break,
                    }
                }
                _ => break,
            },
            c => out.push(c),
        }
    }
    out
}

/// Reads four ASCII hex digits from `chars` as a 16-bit code unit.
fn take_hex4(chars: &mut std::str::Chars<'_>) -> Option<u16> {
    let mut value: u16 = 0;
    for _ in 0..4 {
        let c = chars.next()?;
        if !c.is_ascii() {
            return None;
        }
        let digit = hex(c as u8)? as u16;
        value = (value << 4) | digit;
    }
    Some(value)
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
        shown: masked(command),
        helps: read.helps,
        local: read.local,
        remote: read.remote,
        filings: read.filings,
        registrations: read.registrations,
    }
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
        shown,
        helps: Vec::new(),
        local,
        remote: Vec::new(),
        filings: Vec::new(),
        registrations: Vec::new(),
    }
}

impl Entry {
    /// The local paths the scan needs to know the repository of: where
    /// the entry ran, each file it edited, and each path its calls read.
    pub fn paths(&self) -> Vec<String> {
        let mut paths = Vec::new();
        for cwd in &self.cwds {
            push_unique(&mut paths, cwd);
        }
        for path in &self.edits {
            push_unique(&mut paths, path);
        }
        for part in &self.parts {
            if let Part::Call(call) = part {
                for path in &call.local {
                    push_unique(&mut paths, path);
                }
            }
        }
        paths
    }
}

/// A checkout of factorium: its name, its repository's origin in
/// `origin::origin`'s form, and whether it has a program, so is a tool
/// (`GLOSSARY.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Checkout {
    pub name: String,
    pub origin: String,
    pub program: bool,
}

/// Where a local path is: its repository's origin, and the path in the
/// repository, `.` for its root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub origin: String,
    pub file: String,
}

/// One time an agent read a tool's source (`GLOSSARY.md`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Friction {
    pub tool: String,
    pub file: String,
    pub session: String,
    pub at: String,
    pub evidence: Evidence,
}

/// What a friction report quotes of a friction: the tool call (secrets
/// masked), the tool's help commands the session ran before it, and what
/// the agent last wrote before it, at most `EXCERPT_CHARS` characters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Evidence {
    pub calls: Vec<String>,
    pub helps: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<AgentText>,
}

/// What one session's lines read so far tell of the next: the help
/// commands it ran, what the agent last wrote, the tools it works on (it
/// ran in their repository, or filed an issue on them), and what it read
/// of them and of the others.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    helps: Vec<Help>,
    text: Option<String>,
    working: Vec<String>,
    /// The files it read of a tool it does not work on.
    others: BTreeSet<String>,
    /// Its reads of a tool it works on that a survey may yet pair, each by
    /// the record line it was on.
    waiting: Vec<(i64, Friction)>,
}

/// What one entry gives: its frictions; the tools whose own repository it
/// ran in or that it filed an issue on, whose source the session reads,
/// before and after, as their own; the checkouts its
/// calls read, tools or not, those it works on among them: reading several,
/// it is a survey; and the session's reads of its own tools a survey pairs
/// with the same file of another tool's (ADR 0006), by the record line each
/// was read on, which never count but show that.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub frictions: Vec<Friction>,
    pub working: Vec<String>,
    pub read: Vec<String>,
    pub own: Vec<(i64, Friction)>,
}

impl Session {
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
        for path in entry.cwds.iter().chain(&entry.edits) {
            if let Some(place) = places.get(path) {
                for tool in checkouts.iter().filter(|checkout| checkout.program) {
                    if tool.origin == place.origin {
                        push_unique(&mut taken.working, &tool.name);
                        push_unique(&mut self.working, &tool.name);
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
        // A tool it files an issue on, or whose checkout it registers, it was
        // diagnosing or onboarding: its reads of it, before and after, are its
        // own.
        for filing in &call.filings {
            if let Some(checkout) = filed_on(filing, checkouts)
                && checkout.program
            {
                push_unique(&mut taken.working, &checkout.name);
                push_unique(&mut self.working, &checkout.name);
            }
        }
        for name in &call.registrations {
            for checkout in checkouts {
                if checkout.program && &checkout.name == name {
                    push_unique(&mut taken.working, &checkout.name);
                    push_unique(&mut self.working, &checkout.name);
                }
            }
        }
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
        // Each checkout read, and the friction key of each tool read, its own
        // those it works on.
        let mut keys: Vec<(String, String)> = Vec::new();
        for (origin, file) in read {
            for checkout in checkouts
                .iter()
                .filter(|checkout| checkout.origin == origin)
            {
                if !taken.read.contains(&checkout.name) {
                    taken.read.push(checkout.name.clone());
                }
                let key = (checkout.name.clone(), file.to_owned());
                if checkout.program && !keys.contains(&key) {
                    keys.push(key);
                }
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

/// The checkout an issue was filed on: the first of its words that names
/// one (an option's value may come before it).
fn filed_on<'a>(filing: &[String], checkouts: &'a [Checkout]) -> Option<&'a Checkout> {
    for word in filing {
        for checkout in checkouts {
            if &checkout.name == word {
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
