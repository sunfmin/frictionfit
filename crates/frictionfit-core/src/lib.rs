//! What `frictionfit` decides: each command as data (a `Request`), what it
//! answers (an `Answer`) and why it refuses (a `Refusal`). Pure: no I/O;
//! Flux checks every function, none trusted or ignored.

// Flux's refinements of the standard library: without them a slice has no
// length Flux knows of. Both are empty outside Flux.
extern crate flux_alloc;
extern crate flux_core;

use agent_cli_runtime::Undo;
use agent_cli_runtime::input::{Format, Stamped};
use agent_cli_runtime::{Outcome, Refused};
use serde::{Deserialize, Serialize};

mod evidence;
pub use evidence::{EXCERPT_CHARS, Excerpt};

/// The binary's name, as its messages write it.
pub const BINARY: &str = "frictionfit";

agent_help::binary!(BINARY);

/// The store's schema, as its migration steps: step `n` takes it from
/// version `n - 1` to `n`. Only ever appended: a store past a step never
/// runs it again.
pub const STEPS: &[&str] =
    &["CREATE TABLE entry (id INTEGER PRIMARY KEY, text TEXT NOT NULL UNIQUE)"];

/// A command, as data: what the binary parsed, and the body of its HTTP call.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "command", rename_all = "snake_case")]
pub enum Request {
    /// `frictionfit doctor`.
    Doctor,
    /// `frictionfit db export`.
    DbExport,
    /// `frictionfit add <text>`: a write, only decided with `--dry-run`; `id`,
    /// the id it takes, given by `remove`'s undo.
    Add {
        text: String,
        id: Option<i64>,
        dry_run: bool,
    },
    /// `frictionfit remove <id>`: `add`'s undo, a write.
    Remove { id: i64, dry_run: bool },
    /// `frictionfit get <answer>`: the entry `add` answered.
    Get { id: i64 },
}

/// What a command answers: the one JSON object it prints.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum Answer {
    /// `doctor`'s answer: each finding with its fix.
    Doctor { findings: Vec<Finding> },
    /// `db export`'s answer: the store's version and each table's rows.
    Exported {
        version: serde_json::Value,
        tables: serde_json::Value,
    },
    /// `add`'s answer, with its kind and version: another command reads it.
    Added(Stamped<Added>),
    /// `remove`'s answer, of `add`'s shape, unstamped.
    Removed(Added),
    /// `get`'s answer: the entry, its text none when it is not there.
    Entry { id: i64, text: Option<String> },
    /// A refused command: what went wrong, every fault at once.
    Refused { error: String, faults: Vec<Fault> },
    /// A command the runtime refused, its codes those of the runtime's table.
    Runtime(Refused),
}

/// `add`'s answer: the entry's id, whether the store changed (or, with
/// `--dry-run`, would), and, when it did, its undo (`agent-cli help
/// state`). `get` reads it (`agent-cli help compose`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Added {
    pub id: i64,
    pub changed: bool,
    #[serde(default, skip_serializing_if = "Undo::is_unchanged")]
    pub undo: Undo,
}

impl Format for Added {
    const KIND: &'static str = "frictionfit.added";
    const VERSION: u32 = 1;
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
    /// Another entry has the id `add --id` asked for: the entry was added again under another id since it was removed, or another took its place. `frictionfit db export` shows which; remove that one first, or add without `--id`.
    IdTaken,
}

impl Refusal {
    /// The exit code a command refused for this reason exits with.
    pub fn exit_code(self) -> ExitCode {
        match self {
            Refusal::Usage => ExitCode::new(2),
            Refusal::IdTaken => ExitCode::new(1),
        }
    }

    /// The HTTP status a server answers a command refused for this reason
    /// with.
    pub fn http_status(self) -> u16 {
        // Each is the caller's to fix.
        400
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

    /// What `add` answers, decided from what the store holds: the id of the
    /// entry with its text, `existing`; else the id it takes, `wanted`
    /// (`--id`) or the store's `next`, refused when another entry has it,
    /// `taken`. Its undo removes the entry it adds. A write and its dry run
    /// answer it alike.
    pub fn added(existing: Option<i64>, next: i64, wanted: Option<i64>, taken: bool) -> Answer {
        let added = match (existing, wanted) {
            (Some(id), _) => Added {
                id,
                changed: false,
                undo: Undo::Unchanged,
            },
            (None, Some(id)) if taken => return Answer::id_taken(id),
            (None, wanted) => {
                let id = wanted.unwrap_or(next);
                Added {
                    id,
                    changed: true,
                    undo: Undo::Lines(vec![format!("{BINARY} remove {id}")]),
                }
            }
        };
        Answer::Added(Stamped(added))
    }

    /// What `remove` answers, decided from what the store holds of entry
    /// `id`: its `text`, none when it is not there. Its undo adds the entry
    /// back, its id and text as they were. A write and its dry run answer it
    /// alike.
    pub fn removed(id: i64, text: Option<&str>) -> Answer {
        let undo = match text {
            Some(text) => Undo::Lines(vec![format!("{BINARY} add --id {id} -- {}", quoted(text))]),
            None => Undo::Unchanged,
        };
        let changed = text.is_some();
        Answer::Removed(Added { id, changed, undo })
    }

    /// The answer when `add --id` asks for `id`, which another entry has.
    fn id_taken(id: i64) -> Answer {
        let fault = Fault {
            code: Refusal::IdTaken,
            message: format!("entry {id} is another entry's"),
            fix: format!(
                "run `{BINARY} db export` to see it; remove it first, or add without --id"
            ),
        };
        Answer::refused(vec![fault])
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

/// `text` as one word of a POSIX shell's command line: in single quotes,
/// each quote of its own written `'\''`.
pub fn quoted(text: &str) -> String {
    format!("'{}'", text.replace('\'', r"'\''"))
}
