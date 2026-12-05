//! factorium, the one program frictionfit drives, as the `factorium` on the
//! PATH: the checkouts it lists (the tools) and the issues of each, where
//! friction reports are filed. Every call to it is here, so a test stands
//! in for it with a program of that name (`tests/fakes/factorium`, held to
//! the real one by truefit.toml's `[[standin]]`).

use std::io::Write;
use std::path::Path;
use std::process::{Command, Stdio};

use serde_json::Value;

use frictionfit_core::Finding;
use frictionfit_core::origin::origin;
use frictionfit_core::record::Tool;
use frictionfit_core::report::{Report, TITLE, key_in};

use crate::git;

/// The program's name, on the PATH.
const PROGRAM: &str = "factorium";

/// What fixes factorium not answering.
const FIX: &str = "run frictionfit on the host factorium runs, factorium on its PATH";

/// What `factorium args` answered, read as JSON, `stdin` given it: why not,
/// as a sentence, when it does not run, refuses or answers no JSON.
fn run(args: &[&str], stdin: Option<&str>) -> Result<Value, String> {
    let shown = format!("{PROGRAM} {}", args.join(" "));
    let mut child = Command::new(PROGRAM)
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("factorium does not run: {error}"))?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        // A program that stops reading early says why in its answer.
        let _ = pipe.write_all(text.as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("{shown} failed: {error}"))?;
    if !output.status.success() {
        // What it said, on whichever stream it said it.
        let said = [&output.stderr, &output.stdout].map(|said| String::from_utf8_lossy(said));
        let said = format!("{} {}", said[0].trim(), said[1].trim());
        return Err(format!("{} failed: {}", args_head(args), said.trim()));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("{shown} answered no JSON: {error}"))
}

/// A call's first two words, as a message names it: `factorium issue add`.
fn args_head(args: &[&str]) -> String {
    let head: Vec<&str> = args.iter().take(2).copied().collect();
    format!("{PROGRAM} {}", head.join(" "))
}

/// A failed call, as a finding.
pub fn finding(why: String) -> Finding {
    Finding {
        finding: why,
        fix: FIX.to_owned(),
    }
}

/// The tools: each checkout `factorium checkout list` answers, by its
/// origin. What stops one being known is a finding.
pub fn tools(findings: &mut Vec<Finding>) -> Vec<Tool> {
    let listed = match run(&["checkout", "list"], None) {
        Ok(listed) => listed,
        Err(why) => {
            findings.push(finding(why));
            return Vec::new();
        }
    };
    let rows = listed
        .as_array()
        .or_else(|| listed.get("checkouts").and_then(|rows| rows.as_array()));
    let Some(rows) = rows else {
        findings.push(finding(String::from(
            "factorium checkout list answered no list of checkouts",
        )));
        return Vec::new();
    };
    let mut tools = Vec::new();
    for row in rows {
        let (Some(name), Some(path)) = (
            row.get("name").and_then(|name| name.as_str()),
            row.get("path").and_then(|path| path.as_str()),
        ) else {
            continue;
        };
        match git(Path::new(path), &["config", "--get", "remote.origin.url"])
            .as_deref()
            .and_then(origin)
        {
            Some(origin) => tools.push(Tool {
                name: name.to_owned(),
                origin,
            }),
            None => findings.push(Finding {
                finding: format!(
                    "checkout {name} at {path} has no origin: its frictions are not found"
                ),
                fix: format!("git -C {path} remote add origin <its URL>"),
            }),
        }
    }
    tools
}

/// The friction reports `tool`'s checkout holds, open and closed: each
/// issue whose title begins as a report's does and whose body names its
/// key.
pub fn reports(tool: &str) -> Result<Vec<Report>, String> {
    let listed = run(&["issue", "list", tool, "--closed"], None)?;
    let rows = listed
        .as_array()
        .ok_or_else(|| format!("factorium issue list {tool} answered no list of issues"))?;
    let mut reports = Vec::new();
    for row in rows {
        let titled = row
            .get("title")
            .and_then(Value::as_str)
            .is_some_and(|title| title.starts_with(TITLE));
        let Some(number) = row.get("number").and_then(Value::as_u64) else {
            continue;
        };
        if !titled {
            continue;
        }
        let shown = run(&["issue", "show", tool, &number.to_string()], None)?;
        let Some(key) = shown.get("body").and_then(Value::as_str).and_then(key_in) else {
            continue;
        };
        reports.push(Report {
            number,
            key,
            open: shown.get("status").and_then(Value::as_str) != Some("closed"),
        });
    }
    Ok(reports)
}

/// Files a report on `tool`'s checkout: its number.
pub fn file(tool: &str, title: &str, body: &str) -> Result<u64, String> {
    let filed = run(
        &["issue", "add", tool, title, "--body-file", "-"],
        Some(body),
    )?;
    filed
        .get("number")
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("factorium issue add {tool} answered no number"))
}

/// Adds `text` as a comment on issue `number` of `tool`'s checkout.
pub fn comment(tool: &str, number: u64, text: &str) -> Result<(), String> {
    run(&["issue", "comment", tool, &number.to_string(), text], None).map(drop)
}
