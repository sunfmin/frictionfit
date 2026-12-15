//! `frictionfit`'s effect crate: `handle` answers every command. It reads the
//! world (this host's session records, its factorium's checkouts, git),
//! asks `frictionfit_core` what to do, and does it; the binary calls it
//! in-process.
//!
//! It keeps the tool's store with `agent_cli_runtime::db::Store`, migrated
//! by `frictionfit_core::STEPS` each time it opens it.

use std::cmp::Reverse;
use std::collections::{BTreeMap, BTreeSet};
use std::io::BufRead;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::{Changes, Edit, Log};
use agent_cli_runtime::db::Store;
use agent_cli_runtime::stream::Events;
use rusqlite::OptionalExtension;
use rusqlite::TransactionBehavior::{Deferred, Immediate};

mod counts;
mod factorium;
mod gate;
mod keep;
mod next;
mod places;
mod scan;

// Apart from the imports above, so its place does not hang on the name.
use frictionfit_core::kept::Began;
use frictionfit_core::report::key;
use frictionfit_core::{Answer, Request};
use frictionfit_core::{
    BINARY, Finding, KeyFrictions, Read, Reports, STEPS, ToolFrictions, WINDOW_DAYS,
};

use counts::{Kept, Which, by_tool, counted};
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
    // Without factorium's word on the host nothing is counted:
    // which frictions count is not known.
    let scanned = || {
        let mut store =
            Store::open(BINARY, process.db.as_deref(), STEPS).map_err(|e| finding(&e))?;
        let host = factorium::host(&mut findings).map_err(factorium::finding)?;
        if let Err(refusal) = scan(&mut store, &host, home(), since, &mut findings, &mut read) {
            findings.push(finding(&refusal));
        }
        let from = iso(now().saturating_sub(u64::from(WINDOW_DAYS) * DAY));
        counted(&mut store, &host, Which::From(&from), &mut findings).map_err(|e| finding(&e))
    };
    let (mut tools, cursor) = match scanned() {
        Ok((kept, cursor)) => (tally(&kept), Some(cursor)),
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

/// A refusal of the runtime's, as a finding.
pub(crate) fn finding(refusal: &Refusal) -> Finding {
    Finding {
        finding: refusal.message(),
        fix: refusal.fix(),
    }
}

/// Each tool's frictions, `kept`, by tool and friction key, the most first.
fn tally(kept: &[Kept]) -> Vec<ToolFrictions> {
    let sessions = |kept: &[&Kept]| {
        let sessions: BTreeSet<&str> = kept.iter().map(|k| k.friction.session.as_str()).collect();
        sessions.len() as i64
    };
    let tool = |(tool, kept): (&str, &[Kept])| {
        let all = Vec::from_iter(kept);
        let mut files: BTreeMap<&str, Vec<&Kept>> = BTreeMap::new();
        for kept in kept {
            files.entry(&kept.friction.file).or_default().push(kept);
        }
        let key = |(file, kept): (&str, Vec<&Kept>)| KeyFrictions {
            key: key(tool, file),
            frictions: kept.len() as i64,
            sessions: sessions(&kept),
        };
        let mut keys: Vec<KeyFrictions> = files.into_iter().map(key).collect();
        keys.sort_by_key(|key| Reverse(key.frictions));
        ToolFrictions {
            tool: tool.to_owned(),
            frictions: all.len() as i64,
            sessions: sessions(&all),
            keys,
            reports: Reports::default(),
        }
    };
    by_tool(kept).map(tool).collect()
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

/// The user's home, whose session records a scan reads: none while `HOME`
/// is unset.
pub(crate) fn home() -> Option<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_writes_a_time_in_january_and_on_a_leap_day_with_its_time_of_day() {
        let cases = [
            (0, "1970-01-01T00:00:00Z"),
            (1_768_480_445, "2026-01-15T12:34:05Z"),
            (1_709_251_199, "2024-02-29T23:59:59Z"),
        ];
        for (secs, written) in cases {
            assert_eq!(iso(secs), written, "{secs}");
        }
    }
}
