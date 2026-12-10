//! A Claude Code session record, one line at a time, and the frictions a
//! session's lines give.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mask::masked;
use crate::shell::{Help, path_of, reads};
use crate::{AgentText, Excerpt};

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
/// commands it ran, what the agent last wrote, the tools whose repository
/// it ran in, and what it read of them and of the others.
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
/// ran in, whose source the session reads as their own; the checkouts its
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
        if let Some(place) = places.get(&entry.cwd) {
            for tool in checkouts.iter().filter(|checkout| checkout.program) {
                if tool.origin == place.origin {
                    taken.working.push(tool.name.clone());
                    if !self.working.contains(&tool.name) {
                        self.working.push(tool.name.clone());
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

/// What evidence quotes of what the agent wrote: masked, its excerpt.
fn around(said: &str) -> String {
    Excerpt::of(&masked(said)).text().to_owned()
}
