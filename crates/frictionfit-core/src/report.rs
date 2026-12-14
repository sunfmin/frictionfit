//! Friction reports (`GLOSSARY.md`): a tool has at most one open of each
//! kind, of reads of its source and of missed tools (ADR 0008). `next --all`
//! files one holding a tool's new frictions of a kind, or comments them on
//! its open one, whatever files they read (ADR 0001, Grouping, Filing). A
//! report is known by its title and its `friction-key:` lines, one per file
//! it covers; which tools have reports is read from the issues alone.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::AgentText;
use crate::record::{Friction, skill};

/// The line of a report's body that names one friction key it covers,
/// before the key.
pub const KEY_LINE: &str = "friction-key: ";

/// How a report's title begins, before its tool: the cheap first look at a
/// tool's issues, whose bodies say for sure.
pub const TITLE: &str = "friction report ";

/// A friction key, `<tool>:<file>`.
pub fn key(tool: &str, file: &str) -> String {
    format!("{tool}:{file}")
}

/// The friction keys a report's body names, one per `friction-key:` line,
/// in order.
pub fn keys_in(body: &str) -> Vec<String> {
    let mut keys = Vec::new();
    for line in body.lines() {
        if let Some(key) = line.strip_prefix(KEY_LINE) {
            let key = key.trim();
            if !key.is_empty() {
                keys.push(key.to_owned());
            }
        }
    }
    keys
}

/// Whether an issue titled `title` may be a report of `tool`: the look
/// before its body is read.
pub fn titled(tool: &str, title: &str) -> bool {
    title.starts_with(&format!("{TITLE}{tool}"))
}

/// The kinds of friction, each with reports of its own: reads of a tool's
/// source, and missed tools (ADR 0008).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Read,
    Missed,
}

impl Kind {
    /// The kind of `friction`.
    pub fn of(friction: &Friction) -> Kind {
        if friction.missed() {
            Kind::Missed
        } else {
            Kind::Read
        }
    }
}

/// How a missed-tool report's title goes on after its tool's.
const MISSED_TITLE: &str = ": missed";

/// The kind of report of `tool` an issue titled `title` with `body` is:
/// its title begins as one does, and its body names a key of `tool`; a
/// missed-tool report's title goes on `: missed`. A report filed per key
/// before (`friction report <tool>:<file>: …`) is one of reads. None when it
/// is no report of `tool`.
pub fn of_tool(tool: &str, title: &str, body: &str) -> Option<Kind> {
    let prefix = format!("{tool}:");
    if !(titled(tool, title) && keys_in(body).iter().any(|key| key.starts_with(&prefix))) {
        return None;
    }
    if title.starts_with(&format!("{TITLE}{tool}{MISSED_TITLE}")) {
        Some(Kind::Missed)
    } else {
        Some(Kind::Read)
    }
}

/// A report's title: its tool, and how many files agents read, or, of
/// missed tools, in how many sessions it was missed.
pub fn title(tool: &str, frictions: &[&Friction]) -> String {
    let (files, sessions) = (files(frictions).len(), sessions(frictions));
    match frictions.first().map(|friction| Kind::of(friction)) {
        Some(Kind::Missed) => format!(
            "{TITLE}{tool}{MISSED_TITLE} in {sessions} {}: its when-to-use sentence did not get it chosen",
            plural(sessions, "session", "sessions")
        ),
        _ => format!(
            "{TITLE}{tool}: agents read {files} {} for what the help should say",
            plural(files, "file", "files")
        ),
    }
}

/// A report a tool's checkout holds: its number, whether it is open, and
/// its kind.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub number: u64,
    pub open: bool,
    pub kind: Kind,
}

/// What `next --all` does with a tool's new frictions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Files a new report; `before`, the tool's last closed report.
    File { before: Option<u64> },
    /// Comments the new evidence on the open report `issue`.
    Comment { issue: u64 },
}

/// What to do with a tool's new frictions of `kind`, given its reports: a
/// comment on its open report of that kind (the newest, if several are, as
/// reports filed per key before may be), else a new report naming the last
/// closed one.
pub fn act(reports: &[Report], kind: Kind) -> Act {
    // Open before closed, then the newest: any report is past none.
    let mut best: Option<(bool, u64)> = None;
    for report in reports.iter().filter(|report| report.kind == kind) {
        if best < Some((report.open, report.number)) {
            best = Some((report.open, report.number));
        }
    }
    match best {
        Some((true, issue)) => Act::Comment { issue },
        Some((false, closed)) => Act::File {
            before: Some(closed),
        },
        None => Act::File { before: None },
    }
}

/// The files `frictions` read, each once, in the order first read.
pub fn files<'a>(frictions: &[&'a Friction]) -> Vec<&'a str> {
    let mut files: Vec<&str> = Vec::new();
    for friction in frictions {
        if !files.contains(&friction.file.as_str()) {
            files.push(&friction.file);
        }
    }
    files
}

/// The body of a new report of `tool`, holding all its new `frictions` of
/// one kind: what agents read (or which sessions missed it), what to do,
/// the evidence by session, and one `friction-key:` line per file;
/// `before`, the closed report it follows.
pub fn body(tool: &str, frictions: &[&Friction], before: Option<u64>) -> String {
    if frictions.iter().any(|friction| friction.missed()) {
        return missed_body(tool, frictions, before);
    }
    let files = files(frictions);
    let mut body = format!(
        "Agents read {} {} of `{tool}`'s repository to learn what its help should have said: {}.\n",
        files.len(),
        plural(files.len(), "file", "files"),
        counted(frictions)
    );
    if let Some(before) = before {
        body.push_str(&format!(
            "\nReported before as {tool}#{before}; the help it added was not enough.\n"
        ));
    }
    body.push_str(&format!(
        "\n## What to do\n\nFrom the evidence below, find what the agents were looking for, and put it into `{tool}`'s help (`{tool} --help`, `{tool} help <topic>`): you decide which topic. One session reading several files is most often hunting one fact: its calls, in order, and what it wrote say which. Then close this issue. While it is open, `{tool}`'s new frictions are added to it as comments. Reading the source stays allowed; the help should make it unneeded. A friction that no help could spare (the agent was working on the tool, or following its issue) is frictionfit's to fix, not the tool's: `frictionfit help report` says how to check one.\n\n## Evidence\n"
    ));
    body.push_str(&evidence(frictions));
    body.push_str(&key_lines(tool, &files));
    body
}

/// The body of a new missed-tool report of `tool` (ADR 0008): in how many
/// sessions agents did not choose it, what to change (its skill's
/// description), the evidence by session, and its one `friction-key:` line.
fn missed_body(tool: &str, frictions: &[&Friction], before: Option<u64>) -> String {
    let skill = skill(tool);
    let sessions = sessions(frictions);
    let mut body = format!(
        "Agents should have chosen `{tool}` and did not, in {sessions} {}: its when-to-use sentence did not get it chosen.\n",
        plural(sessions, "session", "sessions")
    );
    if let Some(before) = before {
        body.push_str(&format!(
            "\nReported before as {tool}#{before}; the sentence it changed was not enough.\n"
        ));
    }
    body.push_str(&format!(
        "\n## What to do\n\nChange the `description` of `{skill}`, the one home of `{tool}`'s when-to-use sentence: each release copies it into the formula as `# agent-when: …`, and agents pick a tool from the list by that sentence alone. From the evidence below, see what each session was doing when it should have picked `{tool}`, and make the sentence say it in the words people ask with. Then close this issue. While it is open, `{tool}`'s new missed sessions are added to it as comments. A session that was right not to choose `{tool}` is frictionfit's to fix, not the tool's: `frictionfit help report` says how to check one.\n\n## Evidence\n"
    ));
    body.push_str(&evidence(frictions));
    body.push_str(&key_lines(tool, &files(frictions)));
    body
}

/// A comment adding `tool`'s new `frictions` of one kind to its open
/// report, with a `friction-key:` line per file they read.
pub fn comment(tool: &str, frictions: &[&Friction]) -> String {
    let files = files(frictions);
    if frictions.iter().any(|friction| friction.missed()) {
        let sessions = sessions(frictions);
        return format!(
            "More sessions that missed `{tool}`: {sessions} {}.\n{}{}",
            plural(sessions, "session", "sessions"),
            evidence(frictions),
            key_lines(tool, &files)
        );
    }
    format!(
        "More frictions of `{tool}`: {}, reading {} {}.\n{}{}",
        counted(frictions),
        files.len(),
        plural(files.len(), "file", "files"),
        evidence(frictions),
        key_lines(tool, &files)
    )
}

/// One `friction-key:` line per file, after a blank line.
fn key_lines(tool: &str, files: &[&str]) -> String {
    let mut lines = String::from("\n");
    for file in files {
        lines.push_str(&format!("{KEY_LINE}{}\n", key(tool, file)));
    }
    lines
}

/// How many frictions, in how many sessions.
fn counted(frictions: &[&Friction]) -> String {
    let sessions = sessions(frictions);
    format!(
        "{} {} in {} {}",
        frictions.len(),
        plural(frictions.len(), "friction", "frictions"),
        sessions,
        plural(sessions, "session", "sessions")
    )
}

/// How many sessions `frictions` were found in.
fn sessions(frictions: &[&Friction]) -> usize {
    let sessions: BTreeSet<&str> = frictions.iter().map(|f| f.session.as_str()).collect();
    sessions.len()
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

/// A file as a report shows it: `.` is the repository's file list or root.
fn shown(file: &str) -> String {
    if file == "." {
        String::from("the repository's root (its file list)")
    } else {
        format!("`{file}`")
    }
}

/// The frictions' evidence by session, each session in the order it first
/// read: the files it read, its tool calls in order, the help it ran before
/// them, and what the agent wrote.
fn evidence(frictions: &[&Friction]) -> String {
    let mut sessions: Vec<&str> = Vec::new();
    for friction in frictions {
        if !sessions.contains(&friction.session.as_str()) {
            sessions.push(&friction.session);
        }
    }
    let mut shown_all = String::new();
    for session in sessions {
        let mine: Vec<&Friction> = frictions
            .iter()
            .copied()
            .filter(|f| f.session == session)
            .collect();
        shown_all.push_str(&session_evidence(session, &mine));
    }
    shown_all
}

/// One session's evidence, its frictions in order: the files it read, or,
/// of a missed tool, which signal showed it (never what the person said).
fn session_evidence(session: &str, frictions: &[&Friction]) -> String {
    let at = frictions.first().map_or("", |f| f.at.as_str());
    let files: Vec<String> = files(frictions).into_iter().map(shown).collect();
    let what = match frictions.first() {
        Some(missed) if missed.missed() && missed.evidence.named => format!(
            "The person named `{}`, and the agent then ran it for the first time in the session.",
            missed.tool
        ),
        Some(missed) if missed.missed() => format!(
            "A detour: for the same request the agent first ran another tool's help, then `{}`, for the first time in the session.",
            missed.tool
        ),
        _ => format!("Files read: {}", files.join(", ")),
    };
    let mut helps: Vec<&str> = Vec::new();
    let mut texts: Vec<&str> = Vec::new();
    let mut calls = String::new();
    for friction in frictions {
        for call in &friction.evidence.calls {
            calls.push_str(call);
            calls.push('\n');
        }
        for help in &friction.evidence.helps {
            if !helps.contains(&help.as_str()) {
                helps.push(help);
            }
        }
        if let Some(text) = friction.evidence.text.as_ref().map(AgentText::as_str)
            && !texts.contains(&text)
        {
            texts.push(text);
        }
    }
    let mut shown = format!(
        "\n### Session {session}, from {at}\n\n{what}\n\nTool calls, in order:\n\n```text\n{calls}```\n\nHelp run before: "
    );
    if helps.is_empty() {
        shown.push_str("none");
    } else {
        let helps: Vec<String> = helps.iter().map(|h| format!("`{h}`")).collect();
        shown.push_str(&helps.join(", "));
    }
    shown.push('\n');
    for text in texts {
        shown.push_str("\nThe agent wrote:\n\n");
        for line in text.lines() {
            shown.push_str("> ");
            shown.push_str(line);
            shown.push('\n');
        }
    }
    shown
}
