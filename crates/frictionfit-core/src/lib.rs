//! What `frictionfit` decides: each command as data (a `Request`), what it
//! answers (an `Answer`) and why it refuses (a `Refusal`); and how a
//! session record's lines give frictions (`record`). Pure: no I/O; Flux
//! checks every function, none trusted or ignored.

// Flux's refinements of the standard library: without them a slice has no
// length Flux knows of. Both are empty outside Flux.
extern crate flux_alloc;
extern crate flux_core;

pub mod glance;
pub mod issue;
pub mod kept;
pub mod mask;
pub mod naming;
pub mod origin;
pub mod pin;
pub mod record;
pub mod report;
pub mod shell;
pub mod survey;

use agent_cli_runtime::Undo;
use agent_cli_runtime::changes::{self, ChangesCommand};
use agent_cli_runtime::{Outcome, Refused};
use serde::{Deserialize, Serialize};

mod evidence;
pub use evidence::{AgentText, EXCERPT_CHARS, Excerpt};

/// The binary's name, as its messages write it.
pub const BINARY: &str = "frictionfit";

agent_help::binary!(BINARY);

/// The store's schema, as its migration steps: step `n` takes it from
/// version `n - 1` to `n`. Only ever appended: a store past a step never
/// runs it again.
///
/// - `started`: when `init` ran, where a scan starts by default.
/// - `scanned`: each session record, how many of its lines a scan has read
///   and their bytes, so the next reads only what was added.
/// - `friction`: each friction found, by the record line it was found on,
///   its evidence as JSON (`record::Evidence`).
/// - `working`: each session that ran in a tool's own repository, edited a
///   file in it or committed to it, filed or commented on an issue of it, or registered its
///   checkout, whose reads of that tool's source are no frictions.
/// - `reported`: frictions filed by previous versions. They stay out of
///   new plans. Printing a task never marks it reported.
/// - `brief`: the record line holding a worker's task, without its text.
/// - `worktree`: a historical worker path and any recorded landing time.
/// - `ran`: each directory a session ran in, by its real path, so the
///   control center can move. `scanned.placed` is 0 for a record read before
///   this table,
///   `used`, `derived` or a `working` backfill was: the next scan reads
///   where its lines ran, which tools they ran and worked on, and who
///   started it, and nothing else of them again.
/// - `friction_survey`: each session's frictions by file, which a survey's
///   count looks up (ADR 0006).
/// - `surveyed`: each checkout a record line of frictions read, of a line
///   that read several, tools or libraries: a survey (ADR 0006). The lines
///   kept before it are those of several tools' frictions.
/// - `used`: each tool a session ran, whose reads of that tool are no
///   glance (ADR 0009).
/// - `derived`: each session another started, and that one, its `starter`,
///   as whose it counts (ADR 0011). The next scan reads again, once, the
///   records read before it whose frictions may count: `placed` is 0.
pub const STEPS: &[&str] = &[
    "CREATE TABLE started (id INTEGER PRIMARY KEY CHECK (id = 1), \
       at TEXT NOT NULL); \
     CREATE TABLE scanned (record TEXT PRIMARY KEY, lines INTEGER NOT NULL, \
       bytes INTEGER NOT NULL); \
     CREATE TABLE friction (record TEXT NOT NULL, line INTEGER NOT NULL, \
       tool TEXT NOT NULL, file TEXT NOT NULL, session TEXT NOT NULL, \
       at TEXT NOT NULL, evidence TEXT NOT NULL, \
       PRIMARY KEY (record, line, tool, file)); \
     CREATE TABLE working (session TEXT NOT NULL, tool TEXT NOT NULL, \
       PRIMARY KEY (session, tool))",
    "CREATE TABLE reported (record TEXT NOT NULL, line INTEGER NOT NULL, \
       tool TEXT NOT NULL, file TEXT NOT NULL, issue INTEGER NOT NULL, \
       PRIMARY KEY (record, line, tool, file))",
    "CREATE TABLE ran (session TEXT NOT NULL, dir TEXT NOT NULL, \
       PRIMARY KEY (session, dir)); \
     ALTER TABLE scanned ADD COLUMN placed INTEGER NOT NULL DEFAULT 0",
    "CREATE INDEX friction_survey ON friction (session, file)",
    "CREATE TABLE surveyed (record TEXT NOT NULL, line INTEGER NOT NULL, \
       checkout TEXT NOT NULL, PRIMARY KEY (record, line, checkout)); \
     INSERT INTO surveyed SELECT DISTINCT f.record, f.line, f.tool FROM friction f \
       WHERE EXISTS (SELECT 1 FROM friction g WHERE g.record = f.record \
         AND g.line = f.line AND g.tool <> f.tool)",
    "CREATE TABLE used (session TEXT NOT NULL, tool TEXT NOT NULL, \
       PRIMARY KEY (session, tool)); \
     UPDATE scanned SET placed = 0",
    // Each record is read again, once: a missed tool kept in it that the
    // rules no longer find is dropped (ADR 0010).
    "UPDATE scanned SET placed = 0",
    "CREATE TABLE derived (session TEXT NOT NULL, starter TEXT NOT NULL, \
       PRIMARY KEY (session, starter)); \
     UPDATE scanned SET placed = 0 WHERE record IN (SELECT f.record FROM friction f \
       WHERE NOT EXISTS (SELECT 1 FROM working w \
         WHERE w.session = f.session AND w.tool = f.tool))",
    // Each record a missed tool is kept of is read again, once: a subagent's
    // is dropped when its main record or its prompt sent it there (ADR 0010).
    "UPDATE scanned SET placed = 0 WHERE record IN \
       (SELECT record FROM friction WHERE file LIKE '%#description')",
    // Those with a missed tool, once more: one first run as a step of the
    // gate is dropped (ADR 0010).
    "UPDATE scanned SET placed = 0 WHERE record IN (SELECT record FROM friction \
       WHERE file LIKE '%#description')",
    // Each record with an unexcluded friction is read again, once: `working`
    // rows from already-scanned lines (edits, filings, registrations) are
    // backfilled.
    "UPDATE scanned SET placed = 0 WHERE record IN (SELECT f.record FROM friction f \
       WHERE NOT EXISTS (SELECT 1 FROM working w \
         WHERE w.session = f.session AND w.tool = f.tool))",
    // Those with a missed tool, once more: one run by a call of the message
    // that read the other tool's help is dropped (ADR 0010).
    "UPDATE scanned SET placed = 0 WHERE record IN (SELECT record FROM friction \
       WHERE file LIKE '%#description')",
    // Those with a missed tool, once more: a named tool only asked for its
    // help or version is dropped (ADR 0010).
    "UPDATE scanned SET placed = 0 WHERE record IN (SELECT record FROM friction \
       WHERE file LIKE '%#description')",
    // Each record with an unexcluded read friction not yet surveyed is read
    // again, once: `surveyed` rows from brace-listed or unregistered sibling
    // repositories on already-scanned lines are backfilled (ADR 0006).
    "UPDATE scanned SET placed = 0 WHERE record IN (SELECT f.record FROM friction f \
       WHERE f.file NOT LIKE '%#description' \
         AND NOT EXISTS (SELECT 1 FROM working w \
           WHERE w.session = f.session AND w.tool = f.tool) \
         AND NOT EXISTS (SELECT 1 FROM surveyed s \
           WHERE s.record = f.record AND s.line = f.line AND s.checkout <> f.tool))",
    // Each record with an unexcluded friction is read again, once: `working`
    // rows of shell commands that change a repository (`shell::Reads::edits`)
    // are backfilled.
    "UPDATE scanned SET placed = 0 WHERE record IN (SELECT f.record FROM friction f \
       WHERE NOT EXISTS (SELECT 1 FROM working w \
         WHERE w.session = f.session AND w.tool = f.tool))",
    // Backfill the location of each Ringmaster brief, including a starter
    // whose own record had no reads. Refresh the missed tools at the same time.
    "CREATE TABLE brief (session TEXT PRIMARY KEY, record TEXT NOT NULL, line INTEGER NOT NULL); \
     CREATE TABLE worktree (path TEXT NOT NULL, landed TEXT NOT NULL, PRIMARY KEY (path, landed)); \
     UPDATE scanned SET placed = 0",
];

/// How many days back `doctor` counts frictions.
pub const WINDOW_DAYS: u32 = 30;

/// A command, as data: what the binary parsed, and the body of its HTTP call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    /// `frictionfit init`: a write, only decided with `--dry-run`.
    Init { dry_run: bool },
    /// `frictionfit doctor`: scans from `since` (a checked date or time),
    /// else from where the last scan stopped.
    Doctor { since: Option<String> },
    /// `frictionfit next`: scan and prepare tasks, in either output format.
    Next,
    /// `frictionfit db export`.
    DbExport,
    /// `frictionfit changes`: a stream, its events the changes `--follow`
    /// follows.
    Changes(ChangesCommand),
}

/// What a command answers: the one JSON object it prints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Answer {
    /// `doctor`'s answer: each finding with its fix, what the scan read,
    /// each tool's frictions of the last `WINDOW_DAYS` days, and the cursor
    /// of the store's changes, read with them: none when nothing was counted.
    Doctor {
        findings: Vec<Finding>,
        read: Read,
        tools: Vec<ToolFrictions>,
        cursor: Option<String>,
    },
    /// The tasks of `next --all`, rendered as text for `next --plan`.
    Next {
        by: String,
        tasks: Vec<report::Task>,
        findings: Vec<Finding>,
        read: Read,
    },
    /// `db export`'s answer: the store's version, each table's rows, and the
    /// cursor of its changes, read with them.
    Exported {
        version: serde_json::Value,
        tables: serde_json::Value,
        cursor: String,
    },
    /// `changes`'s answer: the changes after its cursor, and the next one.
    Changes(changes::Page),
    /// `init`'s answer.
    Started(Started),
    /// A refused command: what went wrong, every fault at once.
    Refused { error: String, faults: Vec<Fault> },
    /// A command the runtime refused, its codes those of the runtime's table.
    Runtime(Refused),
}

/// `init`'s answer: when frictionfit began, and whether this run began it.
/// A beginning is never taken back: `undo` is `null`, `irreversible` says
/// why.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Started {
    pub started: String,
    pub changed: bool,
    #[serde(default, skip_serializing_if = "Undo::is_unchanged")]
    pub undo: Undo,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub irreversible: Option<String>,
}

/// What a scan read: the session records it opened and the lines new to
/// it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Read {
    pub records: u64,
    pub lines: u64,
}

/// One tool's frictions of the last `WINDOW_DAYS` days: how many, in how
/// many sessions, and each friction key's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ToolFrictions {
    pub tool: String,
    pub frictions: i64,
    pub sessions: i64,
    pub keys: Vec<KeyFrictions>,
}

/// One friction key's frictions: how many, in how many sessions.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyFrictions {
    pub key: String,
    pub frictions: i64,
    pub sessions: i64,
}

/// What `doctor` found, and the line that fixes it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Finding {
    pub finding: String,
    pub fix: String,
}

/// One reason a command was refused: its code, what happened, its fix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Fault {
    pub code: Refusal,
    pub message: String,
    pub fix: String,
}

/// Why `frictionfit` refused a command.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize, agent_help::Help)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    /// The arguments do not parse: the message names what is wrong, and the command's `--help` says what it takes.
    Usage,
    /// The checkout root or configured control center is unavailable. Check `--root`, `FRICTIONFIT_ROOT` and `FRICTIONFIT_CONTROL_CENTER`. `doctor` returns the same finding with a null cursor.
    Checkouts,
}

impl Refusal {
    /// The exit code a command refused for this reason exits with.
    pub fn exit_code(self) -> ExitCode {
        match self {
            Refusal::Usage => ExitCode::new(2),
            Refusal::Checkouts => ExitCode::new(3),
        }
    }

    /// The HTTP status a server answers a command refused for this reason
    /// with.
    pub fn http_status(self) -> u16 {
        match self {
            // The caller's to fix.
            Refusal::Usage => 400,
            // What the server depends on did not answer.
            Refusal::Checkouts => 502,
        }
    }
}

/// An exit code: 0 for an answer, 1 to 125 for a refusal, so it never
/// reads as a signal or a shell's own code.
#[flux_rs::refined_by(code: int)]
#[flux_rs::invariant(code <= 125)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ExitCode {
    #[field(u8[code])]
    code: u8,
}

impl ExitCode {
    /// What every answer that is not a refusal exits with.
    pub const ANSWERED: ExitCode = ExitCode { code: 0 };

    /// The only way to make an exit code: Flux refuses one past 125.
    #[flux_rs::sig(fn(code: u8{code <= 125}) -> ExitCode[code])]
    pub const fn new(code: u8) -> ExitCode {
        ExitCode { code }
    }

    /// The code, for the process to exit with.
    pub fn get(self) -> u8 {
        self.code
    }

    /// The exit code another crate answered, such as the runtime's: past
    /// 125 it is 125.
    pub fn bounded(code: u8) -> ExitCode {
        if code <= 125 {
            ExitCode::new(code)
        } else {
            ExitCode::new(125)
        }
    }
}

/// The shape of a date `--since` takes, `d` a digit.
const DATE: &str = "dddd-dd-dd";

impl Answer {
    /// The answer when the arguments did not parse: `message` says why.
    pub fn usage(message: String) -> Answer {
        let fault = Fault {
            code: Refusal::Usage,
            message,
            fix: format!("run `{BINARY} --help`, then the command with what it takes"),
        };
        Answer::refused(vec![fault])
    }

    /// A refusal naming every fault at once.
    pub fn refused(faults: Vec<Fault>) -> Answer {
        let error = match (faults.len(), faults.first()) {
            (1, Some(fault)) => fault.message.clone(),
            _ => String::from("the command was refused: see each fault"),
        };
        Answer::Refused { error, faults }
    }

    /// What `init` answers, decided from when the store says frictionfit
    /// began, `began`, and the time now, `now`: a beginning already kept
    /// stays, unchanged. A write and its dry run answer it alike.
    pub fn started(began: Option<String>, now: String) -> Answer {
        let started = match began {
            Some(started) => Started {
                started,
                changed: false,
                undo: Undo::Unchanged,
                irreversible: None,
            },
            None => Started {
                started: now,
                changed: true,
                undo: Undo::Irreversible,
                irreversible: Some(String::from(
                    "frictionfit keeps when it began; `doctor --since <date>` scans before it",
                )),
            },
        };
        Answer::Started(started)
    }

    /// `--since`'s value, checked: a date, `YYYY-MM-DD`, or a time from
    /// one, `YYYY-MM-DDThh:mm:ss…Z`, as a session record writes it.
    pub fn since(text: &str) -> Result<String, Answer> {
        let mut shape = DATE.chars();
        let mut rest = text.chars();
        let mut ok = true;
        for expected in shape.by_ref() {
            let got = rest.next();
            ok = ok
                && match (expected, got) {
                    ('d', Some(c)) => c.is_ascii_digit(),
                    ('-', Some('-')) => true,
                    _ => false,
                };
        }
        let after = rest.as_str();
        if ok && (after.is_empty() || after.starts_with('T')) {
            return Ok(text.to_owned());
        }
        Err(Answer::usage(format!(
            "--since {text}: not a date, YYYY-MM-DD, nor a time, YYYY-MM-DDThh:mm:ssZ"
        )))
    }

    /// The exit code: derived here, so a local run and a remote call exit
    /// the same.
    pub fn exit_code(&self) -> ExitCode {
        match self {
            Answer::Refused { faults, .. } => match faults.first() {
                Some(fault) => fault.code.exit_code(),
                None => ExitCode::new(1),
            },
            Answer::Runtime(refused) => ExitCode::bounded(refused.exit_code()),
            _ => ExitCode::ANSWERED,
        }
    }
}

/// What the runtime derives from an answer, derived here: a local run and a
/// served one exit the same.
impl Outcome for Answer {
    fn exit_code(&self) -> u8 {
        Answer::exit_code(self).get()
    }

    fn http_status(&self) -> u16 {
        match self {
            Answer::Refused { faults, .. } => match faults.first() {
                Some(fault) => fault.code.http_status(),
                None => 500,
            },
            Answer::Runtime(refused) => refused.http_status(),
            _ => 200,
        }
    }
}

impl From<agent_cli_runtime::Refusal> for Answer {
    fn from(refusal: agent_cli_runtime::Refusal) -> Answer {
        Answer::Runtime(refusal.into())
    }
}

impl From<Refused> for Answer {
    fn from(refused: Refused) -> Answer {
        Answer::Runtime(refused)
    }
}

impl From<changes::Page> for Answer {
    fn from(page: changes::Page) -> Answer {
        Answer::Changes(page)
    }
}
