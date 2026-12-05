//! A Claude Code session record, one line at a time, and the frictions a
//! session's lines give.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mask::masked;
use crate::shell::{Help, path_of, reads};

/// How much of what the agent wrote evidence quotes, in characters.
pub const AROUND: usize = 300;

/// One line of a session record, as far as a scan reads it: an assistant
/// entry's text and tool calls, never a tool's output or a user's message.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Entry {
    pub session: String,
    pub cwd: String,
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
/// commands it ran, the local paths it read and the repositories it
/// fetched (origin, file).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Call {
    pub shown: String,
    pub helps: Vec<Help>,
    pub local: Vec<String>,
    pub remote: Vec<(String, String)>,
}

/// The entry `line` holds, read for a user whose home is `home`: none for a
/// line that is no entry (no session, time or working directory).
pub fn entry(line: &str, home: &str) -> Option<Entry> {
    let value: Value = serde_json::from_str(line).ok()?;
    let session = text(&value, "sessionId")?;
    let at = text(&value, "timestamp")?;
    let cwd = text(&value, "cwd")?;
    let mut parts = Vec::new();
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
                    if let (Some(name), Some(input)) = (text(item, "name"), item.get("input"))
                        && let Some(call) = call(&name, input, &cwd, home)
                    {
                        parts.push(Part::Call(call));
                    }
                }
                _ => {}
            }
        }
    }
    Some(Entry {
        session,
        cwd,
        at,
        parts,
    })
}

/// The string `value` holds under `key`.
fn text(value: &Value, key: &str) -> Option<String> {
    Some(value.get(key)?.as_str()?.to_owned())
}

/// The tool call `name` with `input`, run in `cwd`, read: none for a tool
/// that reads no files (`Bash`, `Read`, `Grep` and `Glob` do).
fn call(name: &str, input: &Value, cwd: &str, home: &str) -> Option<Call> {
    let mut call = Call {
        shown: String::new(),
        helps: Vec::new(),
        local: Vec::new(),
        remote: Vec::new(),
    };
    let path = match name {
        "Bash" => {
            let command = text(input, "command")?;
            let read = reads(&command, cwd, home);
            call.shown = masked(&command);
            call.helps = read.helps;
            call.local = read.local;
            call.remote = read.remote;
            return Some(call);
        }
        "Read" => text(input, "file_path")?,
        "Grep" | "Glob" => text(input, "path")?,
        _ => return None,
    };
    call.shown = match text(input, "pattern") {
        Some(pattern) => masked(&format!("{name} {pattern} {path}")),
        None => masked(&format!("{name} {path}")),
    };
    if let Some(path) = path_of(&path, cwd, home) {
        call.local.push(path);
    }
    Some(call)
}

impl Entry {
    /// The local paths the scan needs to know the repository of: where
    /// the entry ran, and each path its calls read.
    pub fn paths(&self) -> Vec<String> {
        let mut paths = vec![self.cwd.clone()];
        for part in &self.parts {
            if let Part::Call(call) = part {
                for path in &call.local {
                    if !paths.contains(path) {
                        paths.push(path.clone());
                    }
                }
            }
        }
        paths
    }
}

/// A tool: a checkout's name and its repository's origin, in
/// `origin::origin`'s form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub name: String,
    pub origin: String,
}

/// Where a local path is: its repository's origin, and the path in the
/// repository, `.` for its root.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Place {
    pub origin: String,
    pub file: String,
}

/// One time an agent read a tool's source (`GLOSSARY.md`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Friction {
    pub tool: String,
    pub file: String,
    pub session: String,
    pub at: String,
    pub evidence: Evidence,
}

impl Friction {
    /// Its friction key, `<tool>:<file>`.
    pub fn key(&self) -> String {
        format!("{}:{}", self.tool, self.file)
    }
}

/// What a friction report quotes of a friction: the tool call (secrets
/// masked), the tool's help commands the session ran before it, and what
/// the agent last wrote before it, at most `AROUND` characters.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    pub calls: Vec<String>,
    pub helps: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub text: Option<String>,
}

/// What one session's lines read so far tell of the next: the help
/// commands it ran, and what the agent last wrote.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Session {
    helps: Vec<Help>,
    text: Option<String>,
}

/// What one entry gives: its frictions, and the tools whose own
/// repository it ran in, whose source the session reads as their own.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Taken {
    pub frictions: Vec<Friction>,
    pub working: Vec<String>,
}

impl Session {
    /// Takes the session's next entry: `places` holds the place of each of
    /// its `paths` that is in a repository with an origin.
    pub fn take(
        &mut self,
        entry: &Entry,
        places: &BTreeMap<String, Place>,
        tools: &[Tool],
    ) -> Taken {
        let mut taken = Taken::default();
        if let Some(place) = places.get(&entry.cwd) {
            for tool in tools {
                if tool.origin == place.origin {
                    taken.working.push(tool.name.clone());
                }
            }
        }
        for part in &entry.parts {
            match part {
                Part::Text(said) => self.text = Some(around(said)),
                Part::Call(call) => self.call(entry, call, places, tools, &mut taken),
            }
        }
        taken
    }

    /// Takes one tool call of `entry`, its frictions added to `taken`.
    fn call(
        &mut self,
        entry: &Entry,
        call: &Call,
        places: &BTreeMap<String, Place>,
        tools: &[Tool],
        taken: &mut Taken,
    ) {
        for help in &call.helps {
            if !self.helps.contains(help) {
                self.helps.push(help.clone());
            }
        }
        let mut keys: Vec<(String, String)> = Vec::new();
        for path in &call.local {
            if let Some(place) = places.get(path) {
                keyed(&mut keys, tools, &taken.working, &place.origin, &place.file);
            }
        }
        for (origin, file) in &call.remote {
            keyed(&mut keys, tools, &taken.working, origin, file);
        }
        for (tool, file) in keys {
            let helps = self.helps_of(&tool);
            taken.frictions.push(Friction {
                tool,
                file,
                session: entry.session.clone(),
                at: entry.at.clone(),
                evidence: Evidence {
                    calls: vec![call.shown.clone()],
                    helps,
                    text: self.text.clone(),
                },
            });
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

/// Adds to `keys` the friction key of each tool of `origin`, but those the
/// session works on, `working`.
fn keyed(
    keys: &mut Vec<(String, String)>,
    tools: &[Tool],
    working: &[String],
    origin: &str,
    file: &str,
) {
    for tool in tools {
        if tool.origin == origin && !working.contains(&tool.name) {
            let key = (tool.name.clone(), file.to_owned());
            if !keys.contains(&key) {
                keys.push(key);
            }
        }
    }
}

/// What evidence quotes of what the agent wrote: masked, its first
/// `AROUND` characters.
fn around(said: &str) -> String {
    let said = masked(said);
    let mut out = String::new();
    let mut count: usize = 0;
    for c in said.chars() {
        if count >= AROUND {
            out.push('…');
            break;
        }
        out.push(c);
        count = count.saturating_add(1);
    }
    out
}
