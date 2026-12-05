//! Friction reports (`GLOSSARY.md`): what `next --all` files on a tool's
//! checkout for a friction key and comments on it after, and how a report
//! is known again, by the `friction-key:` line of its body (ADR 0001,
//! Filing). Which keys have reports is read from the issues alone.

use serde::{Deserialize, Serialize};

use crate::record::Friction;

/// The line of a report's body that names its friction key, before the key.
pub const KEY_LINE: &str = "friction-key: ";

/// How a report's title begins, before its key: the cheap first look at a
/// tool's issues, whose bodies say for sure.
pub const TITLE: &str = "friction report ";

/// A friction key, `<tool>:<file>`.
pub fn key(tool: &str, file: &str) -> String {
    format!("{tool}:{file}")
}

/// The friction key a report's body names on its `friction-key:` line, if
/// one does.
pub fn key_in(body: &str) -> Option<String> {
    for line in body.lines() {
        if let Some(key) = line.strip_prefix(KEY_LINE) {
            let key = key.trim();
            if !key.is_empty() {
                return Some(key.to_owned());
            }
        }
    }
    None
}

/// A report's title: its key, and what was found.
pub fn title(key: &str) -> String {
    format!("{TITLE}{key}: agents read it for what the help should say")
}

/// A report a tool's checkout holds: its number, its key, whether it is
/// open.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Report {
    pub number: u64,
    pub key: String,
    pub open: bool,
}

/// What `next --all` does with a key's new frictions.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Act {
    /// Files a new report; `before`, the last closed report of the key.
    File { before: Option<u64> },
    /// Comments the new evidence on the open report `issue`.
    Comment { issue: u64 },
}

/// What to do with `key`'s new frictions, given the reports of its tool: a
/// comment on its open report (the last one, if several are), else a new
/// report naming the last closed one.
pub fn act(key: &str, reports: &[Report]) -> Act {
    let mut open: Option<u64> = None;
    let mut closed: Option<u64> = None;
    for report in reports {
        if report.key != key {
            continue;
        }
        if report.open {
            open = later(open, report.number);
        } else {
            closed = later(closed, report.number);
        }
    }
    match open {
        Some(issue) => Act::Comment { issue },
        None => Act::File { before: closed },
    }
}

/// The later of `last` and `number`.
fn later(last: Option<u64>, number: u64) -> Option<u64> {
    match last {
        Some(last) if last > number => Some(last),
        _ => Some(number),
    }
}

/// The body of a new report of `tool`'s `file`: what agents read, what to
/// do, each friction's evidence, and its `friction-key:` line; `before`,
/// the closed report it follows.
pub fn body(tool: &str, file: &str, frictions: &[Friction], before: Option<u64>) -> String {
    let shown = if file == "." {
        format!("the repository of {tool} (its file list or its root)")
    } else {
        format!("`{file}` of {tool}'s repository")
    };
    let mut body = format!(
        "Agents read {shown} to learn what `{tool}`'s help should have said: {}.\n",
        counted(frictions)
    );
    if let Some(before) = before {
        body.push_str(&format!(
            "\nReported before as {tool}#{before}; the help it added was not enough.\n"
        ));
    }
    body.push_str(&format!(
        "\n## What to do\n\nFrom the evidence below, find what the agents were looking for in {shown}, and put it into `{tool}`'s help (`{tool} --help`, `{tool} help <topic>`): you decide which topic. Then close this issue. Reading the source stays allowed; the help should make it unneeded.\n\n## Evidence\n"
    ));
    body.push_str(&evidence(frictions));
    body.push_str(&format!("\n{KEY_LINE}{}\n", key(tool, file)));
    body
}

/// A comment adding `frictions` to the open report of their key.
pub fn comment(frictions: &[Friction]) -> String {
    format!(
        "More frictions of this key: {}.\n{}",
        counted(frictions),
        evidence(frictions)
    )
}

/// How many frictions, in how many sessions.
fn counted(frictions: &[Friction]) -> String {
    let mut sessions: Vec<&str> = Vec::new();
    for friction in frictions {
        if !sessions.contains(&friction.session.as_str()) {
            sessions.push(&friction.session);
        }
    }
    format!(
        "{} {} in {} {}",
        frictions.len(),
        plural(frictions.len(), "friction", "frictions"),
        sessions.len(),
        plural(sessions.len(), "session", "sessions")
    )
}

fn plural<'a>(n: usize, one: &'a str, many: &'a str) -> &'a str {
    if n == 1 { one } else { many }
}

/// Each friction's evidence: its session and time, its tool calls, the
/// help run before them, and what the agent wrote.
fn evidence(frictions: &[Friction]) -> String {
    let mut shown = String::new();
    for friction in frictions {
        shown.push_str(&format!(
            "\n### Session {}, {}\n\nTool calls:\n\n```text\n",
            friction.session, friction.at
        ));
        for call in &friction.evidence.calls {
            shown.push_str(call);
            shown.push('\n');
        }
        shown.push_str("```\n\nHelp run before: ");
        if friction.evidence.helps.is_empty() {
            shown.push_str("none");
        } else {
            let mut first = true;
            for help in &friction.evidence.helps {
                if !first {
                    shown.push_str(", ");
                }
                first = false;
                shown.push('`');
                shown.push_str(help);
                shown.push('`');
            }
        }
        shown.push('\n');
        if let Some(text) = &friction.evidence.text {
            shown.push_str("\nThe agent wrote:\n\n");
            for line in text.lines() {
                shown.push_str("> ");
                shown.push_str(line);
                shown.push('\n');
            }
        }
    }
    shown
}
