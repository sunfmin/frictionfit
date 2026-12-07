//! `frictionfit`'s effect crate: `handle` answers every command. It reads the
//! world (this host's session records, its factorium's checkouts, git),
//! asks `frictionfit_core` what to do, and does it; the binary calls it
//! in-process.
//!
//! It keeps the tool's store with `agent_cli_runtime::db::Store`, migrated
//! by `frictionfit_core::STEPS` each time it opens it.

use std::io::BufRead;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::{Changes, Edit, Log};
use agent_cli_runtime::db::Store;
use agent_cli_runtime::stream::Events;
use rusqlite::OptionalExtension;
use rusqlite::TransactionBehavior::{Deferred, Immediate};

mod factorium;
mod next;
mod scan;

// Apart from the imports above, so its place does not hang on the name.
use frictionfit_core::kept::Began;
use frictionfit_core::{Answer, Request};
use frictionfit_core::{
    BINARY, Finding, KeyFrictions, Read, Reports, STEPS, ToolFrictions, WINDOW_DAYS,
};

use scan::scan;

/// What the process that runs `handle` was given, on its own machine: where
/// its store is (`--db`; else `frictionfit`'s environment or XDG data
/// directory, as the runtime finds it).
#[derive(Clone, Debug, Default)]
pub struct Process {
    /// `--db`.
    pub db: Option<PathBuf>,
    /// What `--version` says, the release this binary was built as.
    pub version: &'static str,
}

/// Answers `request`: the one function every command runs through. A
/// stream command reads `input` and emits on `events`; the others do
/// neither.
pub fn handle(
    process: &Process,
    request: Request,
    input: &mut dyn BufRead,
    events: &mut Events<'_>,
) -> Answer {
    // Only a stream command reads its input, and `changes` reads none.
    let _ = input;
    match request {
        Request::Init { dry_run } => init(process, dry_run).unwrap_or_else(Answer::from),
        Request::Doctor { since } => doctor(process, since),
        Request::Next { dry_run } => next::next(process, dry_run),
        Request::DbExport => export(process).unwrap_or_else(Answer::from),
        Request::Changes(command) => match Changes::new(BINARY, process.db.as_deref(), STEPS) {
            Ok(changes) => changes.answer(command, events),
            Err(refusal) => refusal.into(),
        },
    }
}

/// `init`: one transaction reads when frictionfit began, the core decides,
/// and the time now is kept unless one is, the write appending its change,
/// the beginning created, in its transaction. With `dry_run` the same read
/// and decision, and no write.
fn init(process: &Process, dry_run: bool) -> Result<Answer, Refusal> {
    let mut store = Store::open(BINARY, process.db.as_deref(), STEPS)?;
    let behavior = if dry_run { Deferred } else { Immediate };
    let mut transaction = store
        .connection()
        .transaction_with_behavior(behavior)
        .map_err(failed)?;
    let began = began(&transaction)?;
    let answer = Answer::started(began, iso(now()));
    if let (false, Answer::Started(started)) = (dry_run, &answer)
        && started.changed
    {
        transaction
            .execute(
                "INSERT INTO started (id, at) VALUES (1, ?1)",
                [&started.started],
            )
            .map_err(failed)?;
        let began = Began {
            at: started.started.clone(),
        };
        transaction.append(&[Edit::of(Began::KIND, Began::ID, None, Some(&began))?])?;
        transaction.commit().map_err(failed)?;
    }
    Ok(answer)
}

/// When `init` began frictionfit, if it did.
pub(crate) fn began(connection: &rusqlite::Connection) -> Result<Option<String>, Refusal> {
    connection
        .query_row("SELECT at FROM started WHERE id = 1", [], |row| row.get(0))
        .optional()
        .map_err(failed)
}

/// `doctor`: scans the session records added since the last scan (from
/// `since`, every one written since then), keeps what it read and found,
/// and answers each tool's frictions of the last `WINDOW_DAYS` days, with
/// the cursor of the store's changes read in their transaction. What stops
/// it is a finding.
fn doctor(process: &Process, since: Option<String>) -> Answer {
    let mut findings = Vec::new();
    let mut read = Read::default();
    let (mut tools, cursor) = match counted(process, since, &mut findings, &mut read) {
        Ok((tools, cursor)) => (tools, Some(cursor)),
        Err(stopped) => {
            findings.push(stopped);
            (Vec::new(), None)
        }
    };
    for tool in &mut tools {
        match factorium::reports(&tool.tool) {
            Ok(reports) => {
                tool.reports = Reports {
                    filed: reports.len() as u64,
                    open: reports.iter().filter(|report| report.open).count() as u64,
                }
            }
            Err(why) => findings.push(factorium::finding(why)),
        }
    }
    Answer::Doctor {
        findings,
        read,
        tools,
        cursor,
    }
}

/// `doctor`'s scan, then its counts and their cursor; what left nothing
/// counted, as a finding. Without factorium's word on the control center
/// none are: which frictions count is not known.
fn counted(
    process: &Process,
    since: Option<String>,
    findings: &mut Vec<Finding>,
    read: &mut Read,
) -> Result<(Vec<ToolFrictions>, String), Finding> {
    let mut store =
        Store::open(BINARY, process.db.as_deref(), STEPS).map_err(|refusal| finding(&refusal))?;
    let host = factorium::host(findings).map_err(factorium::finding)?;
    if let Err(refusal) = scan(&mut store, &host.tools, since, findings, read) {
        findings.push(finding(&refusal));
    }
    let from = iso(now().saturating_sub(u64::from(WINDOW_DAYS) * DAY));
    tally(&mut store, host.control_center.as_deref(), &from).map_err(|refusal| finding(&refusal))
}

/// A refusal of the runtime's, as a finding.
pub(crate) fn finding(refusal: &Refusal) -> Finding {
    Finding {
        finding: refusal.message(),
        fix: refusal.fix(),
    }
}

/// What `git -C dir args` prints, trimmed: none when it fails.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Option<String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    let out = String::from_utf8(output.stdout).ok()?;
    Some(out.trim().to_owned())
}

/// `path` by its real path: its nearest directory that exists, symbolic
/// links followed, then the rest as written.
pub(crate) fn real(path: &Path) -> String {
    let found = path.ancestors().find_map(|above| {
        let mut found = above.canonicalize().ok()?;
        found.extend(path.strip_prefix(above).ok()?);
        Some(found)
    });
    let real = found.unwrap_or_else(|| path.to_owned());
    real.to_string_lossy().into_owned()
}

/// Which rows `f` of the table `friction` count, SQL: none of a session that
/// works on the tool it read, and none of one that ran in the control
/// center, `?1` (`factorium::Host`; null, there is none), or below it.
pub(crate) const COUNTS: &str = "NOT EXISTS (SELECT 1 FROM working w \
       WHERE w.session = f.session AND w.tool = f.tool) \
     AND NOT EXISTS (SELECT 1 FROM ran r \
       WHERE r.session = f.session AND substr(r.dir || '/', 1, length(?1)) = ?1)";

/// Each tool's frictions found at `from` or later that count (`COUNTS`),
/// by tool and friction key, the most first; and the cursor of the store's
/// changes, read first in the same transaction, whose snapshot the counts
/// read: `changes --since` it answers every write after what it counted,
/// once.
fn tally(
    store: &mut Store,
    control_center: Option<&str>,
    from: &str,
) -> Result<(Vec<ToolFrictions>, String), Refusal> {
    let mut connection = store.connection().transaction().map_err(failed)?;
    let cursor = connection.cursor()?;
    let counted = format!("FROM friction f WHERE {COUNTS} AND at >= ?2");
    let mut tools: Vec<ToolFrictions> = Vec::new();
    let mut statement = connection
        .prepare(&format!(
            "SELECT tool, count(*), count(DISTINCT session) {counted} GROUP BY tool ORDER BY tool"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map((control_center, from), |row| {
            Ok(ToolFrictions {
                tool: row.get(0)?,
                frictions: row.get(1)?,
                sessions: row.get(2)?,
                keys: Vec::new(),
                reports: Reports::default(),
            })
        })
        .map_err(failed)?;
    for row in rows {
        tools.push(row.map_err(failed)?);
    }
    let mut statement = connection
        .prepare(&format!(
            "SELECT tool, file, count(*), count(DISTINCT session) {counted} \
             GROUP BY tool, file ORDER BY tool, count(*) DESC, file"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map((control_center, from), |row| {
            Ok((
                row.get::<_, String>(0)?,
                KeyFrictions {
                    key: format!("{}:{}", row.get::<_, String>(0)?, row.get::<_, String>(1)?),
                    frictions: row.get(2)?,
                    sessions: row.get(3)?,
                },
            ))
        })
        .map_err(failed)?;
    for row in rows {
        let (tool, key) = row.map_err(failed)?;
        if let Some(tool) = tools.iter_mut().find(|counted| counted.tool == tool) {
            tool.keys.push(key);
        }
    }
    Ok((tools, cursor))
}

/// `db export`: the whole store, as JSON, and the cursor of its changes,
/// read with it.
fn export(process: &Process) -> Result<Answer, Refusal> {
    let export = Store::open(BINARY, process.db.as_deref(), STEPS)?.export()?;
    Ok(Answer::Exported {
        version: export["version"].clone(),
        tables: export["tables"].clone(),
        cursor: export["cursor"].as_str().unwrap_or_default().to_owned(),
    })
}

/// A day, in seconds.
const DAY: u64 = 86_400;

/// The time now, in seconds since the epoch.
fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| since.as_secs())
        .unwrap_or(0)
}

/// `secs` since the epoch as a session record writes a time, in UTC:
/// `YYYY-MM-DDThh:mm:ssZ`.
pub(crate) fn iso(secs: u64) -> String {
    let days = (secs / DAY) as i64;
    let of_day = secs % DAY;
    // Howard Hinnant's days-to-civil, from 0000-03-01.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!(
        "{year:04}-{month:02}-{day:02}T{:02}:{:02}:{:02}Z",
        of_day / 3600,
        of_day % 3600 / 60,
        of_day % 60
    )
}

/// What SQLite refused, as the runtime's refusal.
pub(crate) fn failed(error: rusqlite::Error) -> Refusal {
    Refusal::Store {
        message: error.to_string(),
    }
}
