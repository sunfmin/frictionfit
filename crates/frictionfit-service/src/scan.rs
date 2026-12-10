//! The scan: every session record under the user's home read from where the
//! last scan of it stopped, each friction found kept in the store with how
//! far each record was read. `scan` is its one entry; `doctor` and
//! `next --all` each begin with it.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::db::Store;
use rusqlite::OptionalExtension;

// Apart from the imports above, so its place does not hang on the name.
use frictionfit_core::kept::{Found, Ran, Surveyed, Working};
use frictionfit_core::record::{Checkout, Session, entry};
use frictionfit_core::{BINARY, Finding, Read};

use crate::factorium::Host;
use crate::keep::Keeping;
use crate::places::Places;
use crate::{began, failed, iso};

/// Where Claude Code keeps its session records, under the user's home.
const RECORDS: &str = ".claude/projects";

/// Scans every session record under the user's home for reads of `host`'s tools,
/// from where the last scan stopped (from the start of each, with `since`), keeping in `store`
/// each friction from the start on, which records it read and how far.
pub(crate) fn scan(
    store: &mut Store,
    host: &Host,
    since: Option<String>,
    findings: &mut Vec<Finding>,
    read: &mut Read,
) -> Result<(), Refusal> {
    let rescan = since.is_some();
    let start = match (since, began(store.connection())?) {
        (Some(since), _) => since,
        (None, Some(began)) => began,
        (None, None) => {
            findings.push(Finding {
                finding: String::from("frictionfit has not begun: no scan starts"),
                fix: format!("{BINARY} init"),
            });
            return Ok(());
        }
    };
    let Some(home) = std::env::var_os("HOME").map(PathBuf::from) else {
        findings.push(Finding {
            finding: String::from("HOME is not set: no session records to find"),
            fix: format!("run {BINARY} as the user whose sessions it reads"),
        });
        return Ok(());
    };
    if host.clones.is_empty() {
        return Ok(());
    }
    let records = home.join(RECORDS);
    if !records.is_dir() {
        findings.push(Finding {
            finding: format!("no session records at {}", records.display()),
            fix: String::from("run Claude Code on this host: it keeps its sessions there"),
        });
        return Ok(());
    }
    let mut files = Vec::new();
    jsonl(&records, &mut files);
    files.sort();
    let mut places = Places::new(&home, host, findings);
    let home = home.to_string_lossy().into_owned();
    for file in files {
        scan_record(
            store,
            &file,
            &Scan {
                home: &home,
                checkouts: &host.checkouts,
                start: &start,
                rescan,
            },
            &mut places,
            read,
        )?;
    }
    Ok(())
}

/// What every record's scan reads by.
struct Scan<'a> {
    home: &'a str,
    checkouts: &'a [Checkout],
    start: &'a str,
    rescan: bool,
}

/// Scans one session record: its lines past those already read (every
/// line, with `rescan`) give frictions, each found from the start on; the
/// lines before them only tell the session's help commands and text, where
/// it ran and what it read, which a later read's survey pairs with (ADR
/// 0006); for where it ran alone a record read before that was kept is read
/// again, once. What it keeps, and how far it read, is one transaction a
/// record; how far it read appends no change.
fn scan_record(
    store: &mut Store,
    file: &Path,
    scan: &Scan,
    places: &mut Places,
    read: &mut Read,
) -> Result<(), Refusal> {
    let Ok(meta) = std::fs::metadata(file) else {
        return Ok(());
    };
    let record = file.to_string_lossy().into_owned();
    let mut keeping = Keeping::begin(store)?;
    let (lines, bytes, placed): (i64, i64, bool) = keeping
        .transaction
        .query_row(
            "SELECT lines, bytes, placed FROM scanned WHERE record = ?1",
            [&record],
            |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
        )
        .optional()
        .map_err(failed)?
        .unwrap_or((0, 0, true));
    let size = meta.len();
    if !scan.rescan && placed && size == bytes as u64 {
        return Ok(());
    }
    // A record last written before the start holds nothing from it on.
    let written = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    if placed
        && let Some(written) = written
        && iso(written.as_secs()).as_str() < scan.start
    {
        return Ok(());
    }
    let Ok(content) = std::fs::read(file) else {
        return Ok(());
    };
    // Only whole lines: one being written is read when it ends.
    let whole = match content.iter().rposition(|byte| *byte == b'\n') {
        Some(end) => &content[..=end],
        None => &content[..0],
    };
    let from = if scan.rescan || size < bytes as u64 {
        0
    } else {
        lines
    };
    read.records += 1;
    let mut session = Session::default();
    let mut ran = BTreeSet::new();
    for (index, line) in whole.split(|byte| *byte == b'\n').enumerate() {
        let index = index as i64;
        if index >= from && !line.is_empty() {
            read.lines += 1;
        }
        let Ok(line) = std::str::from_utf8(line) else {
            continue;
        };
        if line.is_empty() {
            continue;
        }
        let Some(entry) = entry(line, scan.home) else {
            continue;
        };
        ran.insert((entry.session.clone(), entry.cwd.clone()));
        // Placed, read before or not: what the session read of the tools it
        // works on and of others decides which of its later reads a survey
        // pairs.
        let taken = session.take(index, &entry, &places.of(&entry.paths()), scan.checkouts);
        if index < from {
            continue;
        }
        for tool in taken.working {
            let session = entry.session.clone();
            keeping.working(&Working { session, tool })?;
        }
        // A line of frictions that read several checkouts: a survey.
        if !taken.frictions.is_empty() && taken.read.len() > 1 && entry.at.as_str() >= scan.start {
            for checkout in taken.read {
                let record = record.clone();
                keeping.surveyed(&Surveyed {
                    record,
                    line: index,
                    checkout,
                })?;
            }
        }
        let frictions = taken
            .frictions
            .into_iter()
            .map(|friction| (index, friction));
        for (line, friction) in frictions.chain(taken.own) {
            if friction.at.as_str() < scan.start {
                continue;
            }
            let record = record.clone();
            keeping.found(&Found {
                record,
                line,
                friction,
            })?;
        }
    }
    for (session, cwd) in ran {
        let dir = places.real(&cwd);
        keeping.ran(&Ran { session, dir })?;
    }
    keeping
        .transaction
        .execute(
            "INSERT INTO scanned (record, lines, bytes, placed) VALUES (?1, ?2, ?3, 1) \
             ON CONFLICT (record) DO UPDATE SET lines = ?2, bytes = ?3, placed = 1",
            rusqlite::params![
                record,
                whole.iter().filter(|byte| **byte == b'\n').count() as i64,
                whole.len() as i64
            ],
        )
        .map_err(failed)?;
    keeping.commit()
}

/// Adds every `.jsonl` file under `dir`, at any depth, to `files`.
fn jsonl(dir: &Path, files: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        match entry.file_type() {
            Ok(kind) if kind.is_dir() => jsonl(&path, files),
            Ok(kind) if kind.is_file() && path.extension().is_some_and(|ext| ext == "jsonl") => {
                files.push(path)
            }
            _ => {}
        }
    }
}
