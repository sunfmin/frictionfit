//! The scan: every session record under the user's home read from where the
//! last scan of it stopped, each friction found kept in the store with how
//! far each record was read. `scan` is its one entry; `doctor` and
//! `next --all` each begin with it.

use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::db::Store;
use rusqlite::{OpenFlags, OptionalExtension};

// Apart from the imports above, so its place does not hang on the name.
use frictionfit_core::kept::{Found, Ran, Surveyed, Working};
use frictionfit_core::record::{Checkout, Session, agy_entry, entry, workspace_uris};
use frictionfit_core::{BINARY, Finding, Read};

use crate::factorium::Host;
use crate::keep::Keeping;
use crate::places::Places;
use crate::{began, failed, iso};

/// Where Claude Code keeps its session records, under the user's home.
const CLAUDE_RECORDS: &str = ".claude/projects";
/// Where `agy` (Antigravity CLI) keeps its data and transcripts, under the
/// user's home.
const AGY_ROOT: &str = ".gemini/antigravity-cli";
const AGY_BRAIN: &str = ".gemini/antigravity-cli/brain";
const AGY_TRANSCRIPT: &str = ".system_generated/logs/transcript.jsonl";

/// One session record file to scan and the engine that wrote it.
struct RecordFile {
    path: PathBuf,
    kind: Kind,
}

enum Kind {
    Claude,
    Agy {
        session: String,
        workspaces: Vec<String>,
    },
}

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
    let claude = home.join(CLAUDE_RECORDS);
    let agy = home.join(AGY_BRAIN);
    if !claude.is_dir() && !agy.is_dir() {
        findings.push(Finding {
            finding: format!(
                "no session records at {} or {}",
                claude.display(),
                agy.display()
            ),
            fix: String::from(
                "run Claude Code or agy on this host: they keep their sessions there",
            ),
        });
        return Ok(());
    }
    let files = discover(&home, &claude, &agy);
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
    file: &RecordFile,
    scan: &Scan,
    places: &mut Places,
    read: &mut Read,
) -> Result<(), Refusal> {
    let Ok(meta) = std::fs::metadata(&file.path) else {
        return Ok(());
    };
    let record = file.path.to_string_lossy().into_owned();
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
    let Ok(content) = std::fs::read(&file.path) else {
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
        let parsed = match &file.kind {
            Kind::Claude => entry(line, scan.home),
            Kind::Agy {
                session,
                workspaces,
            } => agy_entry(line, session, workspaces, scan.home),
        };
        let Some(entry) = parsed else {
            continue;
        };
        for cwd in &entry.cwds {
            ran.insert((entry.session.clone(), cwd.clone()));
        }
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
                keeping.surveyed(&Surveyed {
                    record: record.clone(),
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

/// Discovers Claude Code (`~/.claude/projects/**/*.jsonl`) and `agy`
/// (`~/.gemini/antigravity-cli/brain/*/.system_generated/logs/transcript.jsonl`)
/// session records, sorted deterministically.
fn discover(home: &Path, claude: &Path, agy: &Path) -> Vec<RecordFile> {
    let mut records = Vec::new();
    if claude.is_dir() {
        let mut files = Vec::new();
        jsonl(claude, &mut files);
        files.sort();
        records.extend(files.into_iter().map(|path| RecordFile {
            path,
            kind: Kind::Claude,
        }));
    }
    if agy.is_dir() {
        let (own, parents) = agy_summaries(&home.join(AGY_ROOT).join("conversation_summaries.db"));
        let mut transcripts = Vec::new();
        if let Ok(entries) = std::fs::read_dir(agy) {
            for item in entries.flatten() {
                if !item.file_type().is_ok_and(|kind| kind.is_dir()) {
                    continue;
                }
                let path = item.path().join(AGY_TRANSCRIPT);
                if path.is_file() {
                    let session = item.file_name().to_string_lossy().into_owned();
                    transcripts.push((path, session));
                }
            }
        }
        transcripts.sort_by(|a, b| a.0.cmp(&b.0));
        for (path, session) in transcripts {
            let workspaces = inherited_workspaces(&own, &parents, &session);
            records.push(RecordFile {
                path,
                kind: Kind::Agy {
                    session,
                    workspaces,
                },
            });
        }
    }
    records
}

/// Workspace URIs and parent links read from `agy`'s
/// `conversation_summaries.db` beside `brain/`, when present.
fn agy_summaries(db: &Path) -> (HashMap<String, Vec<String>>, HashMap<String, String>) {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let Ok(conn) = rusqlite::Connection::open_with_flags(db, flags) else {
        return (HashMap::new(), HashMap::new());
    };
    let _ = conn.busy_timeout(Duration::from_secs(2));
    let Ok(mut stmt) = conn.prepare(
        "SELECT conversation_id, workspace_uris, parent_conversation_id \
         FROM conversation_summaries",
    ) else {
        return (HashMap::new(), HashMap::new());
    };
    let Ok(rows) = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            row.get::<_, Option<String>>(2)?.unwrap_or_default(),
        ))
    }) else {
        return (HashMap::new(), HashMap::new());
    };
    let (mut own, mut parents) = (HashMap::new(), HashMap::new());
    for (id, uris, parent) in rows.flatten() {
        own.insert(id.clone(), workspace_uris(&uris));
        if !parent.is_empty() {
            parents.insert(id, parent);
        }
    }
    (own, parents)
}

/// All workspace directories of `session` and its ancestor conversations.
fn inherited_workspaces(
    own: &HashMap<String, Vec<String>>,
    parents: &HashMap<String, String>,
    session: &str,
) -> Vec<String> {
    let mut dirs = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current = Some(session);
    while let Some(cid) = current {
        if !seen.insert(cid) {
            break;
        }
        if let Some(ws) = own.get(cid) {
            for dir in ws {
                if !dirs.contains(dir) {
                    dirs.push(dir.clone());
                }
            }
        }
        current = parents.get(cid).map(String::as_str);
    }
    dirs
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
