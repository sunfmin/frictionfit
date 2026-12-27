//! The scan: every session record under the user's home read from where the
//! last scan of it stopped, each friction found kept in the store with how
//! far each record was read. `scan` is its one entry; `doctor` and
//! `next` each begin with it.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::time::{Duration, UNIX_EPOCH};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::db::Store;
use rusqlite::{OpenFlags, OptionalExtension};

// Apart from the imports above, so its place does not hang on the name.
use frictionfit_core::kept::{Brief, Found, Ran, Surveyed, Used, Working, Worktree};
use frictionfit_core::record::{
    Checkout, Session, agy_entry, derived, entry, knew, not_installed, past_workers, task,
    workspace_uris,
};
use frictionfit_core::{BINARY, Finding, Read};

use crate::host::Host;
use crate::keep::Keeping;
use crate::places::Places;
use crate::{began, failed, iso};

/// Where Claude Code keeps its session records, under the user's home.
const CLAUDE_RECORDS: &str = ".claude/projects";
/// Where `agy` (Antigravity CLI) keeps its data and transcripts, under the
/// user's home.
const AGY_ROOT: &str = ".gemini/antigravity-cli";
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

/// Scans every session record under the user's `home` (none while `HOME`
/// is unset) for reads of `host`'s tools, from where the last scan stopped
/// (from the start of each, with `since`), keeping in `store` each friction
/// from the start on, which records it read and how far.
pub(crate) fn scan(
    store: &mut Store,
    host: &Host,
    home: Option<PathBuf>,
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
    let Some(home) = home else {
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
    let agy_root = home.join(AGY_ROOT);
    let agy = agy_root.join("brain");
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
    let files = discover(&claude, &agy_root, &agy);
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
/// it ran, the tools it ran and worked on, and what it read, which a later
/// read's survey pairs with (ADR 0006); a record read by an older release is
/// read again, once, for where it ran, the tools it ran and worked on, and
/// who started it. Every missed tool the whole record shows is known then, so
/// one kept that it no longer shows is dropped, one it shows otherwise
/// rewritten (ADR 0010). What it keeps, and how far it read, is one
/// transaction a record; how far it read appends no change.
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
    // What a call found not installed is said on a line after it.
    let lines_of = whole.split(|byte| *byte == b'\n');
    let said = lines_of.filter_map(|line| std::str::from_utf8(line).ok());
    let absent = said.filter(|line| line.contains("command not found"));
    let mut session = Session::new(absent.flat_map(not_installed).collect());
    let mut missed = BTreeMap::new();
    let (mut ran, mut used, mut working) = (BTreeSet::new(), BTreeSet::new(), BTreeSet::new());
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
            // Read before or not: who started a session is kept once.
            for derived in derived(line).into_iter().flatten() {
                keeping.derived(&derived)?;
            }
            continue;
        };
        if line.contains("workers") && line.contains("worktree") {
            for (path, landed) in past_workers(line) {
                if places.historical(&path) {
                    keeping.worktree(&Worktree {
                        path,
                        landed: landed.map(|time| iso(time / 1000)).unwrap_or_default(),
                    })?;
                }
            }
        }
        if line.contains("ringmaster run ") && task(line, &entry.session).is_some() {
            keeping.brief(&Brief {
                session: entry.session.clone(),
                record: record.clone(),
                line: index,
            })?;
        }
        for cwd in &entry.cwds {
            ran.insert((entry.session.clone(), cwd.clone()));
        }
        // Placed, read before or not: what the session read of the tools it
        // works on and of others decides which of its later reads a survey
        // pairs.
        let at = places.of(&entry.paths(scan.checkouts));
        let mut taken = session.take(index, &entry, &at, scan.checkouts);
        taken.missed.retain(|(_, friction)| {
            let main = main_record(&file.path);
            !main.is_some_and(|main| knew(&main, &friction.tool, &friction.at, scan.home))
        });
        for (line, friction) in &taken.missed {
            missed.insert((*line, friction.tool.clone()), friction.clone());
        }
        for tool in &taken.used {
            used.insert((entry.session.clone(), tool.clone()));
        }
        for tool in taken.working {
            working.insert((entry.session.clone(), tool));
        }
        // A line of frictions that read several repositories: a survey.
        // Recorded on new lines from `scan.start` on, and backfilled on
        // already-scanned lines when `placed` is 0 for lines with a kept friction.
        if !taken.frictions.is_empty() && taken.read.len() > 1 {
            let record_survey = if index >= from {
                entry.at.as_str() >= scan.start
            } else {
                !placed
                    && keeping
                        .transaction
                        .query_row(
                            "SELECT EXISTS (SELECT 1 FROM friction WHERE record = ?1 AND line = ?2)",
                            rusqlite::params![record, index],
                            |row| row.get(0),
                        )
                        .map_err(failed)?
            };
            if record_survey {
                for checkout in taken.read {
                    keeping.surveyed(&Surveyed {
                        record: record.clone(),
                        line: index,
                        checkout,
                    })?;
                }
            }
        }
        if index < from {
            continue;
        }
        let frictions = taken
            .frictions
            .into_iter()
            .map(|friction| (index, friction));
        for (line, friction) in frictions.chain(taken.missed).chain(taken.own) {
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
    keeping.missed(&record, &missed, scan.checkouts)?;
    for (session, cwd) in ran {
        let dir = places.real(&cwd);
        keeping.ran(&Ran { session, dir })?;
    }
    for (session, tool) in used {
        keeping.used(&Used { session, tool })?;
    }
    for (session, tool) in working {
        keeping.working(&Working { session, tool })?;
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

/// What the main record of the session of the subagent whose record is `path`
/// (`<session>/subagents/…`, beside `<session>.jsonl`) holds: none for a
/// record of no subagent, or one whose main record cannot be read. Read only
/// for a missed tool, which few subagents show.
fn main_record(path: &Path) -> Option<String> {
    let subagents = path.ancestors().find(|dir| dir.ends_with("subagents"))?;
    let main = subagents.parent()?.with_extension("jsonl");
    let content = std::fs::read(main).ok()?;
    Some(String::from_utf8_lossy(&content).into_owned())
}

/// Discovers Claude Code (`~/.claude/projects/**/*.jsonl`) and `agy`
/// (`~/.gemini/antigravity-cli/brain/*/.system_generated/logs/transcript.jsonl`)
/// session records, sorted deterministically.
fn discover(claude: &Path, agy_root: &Path, agy: &Path) -> Vec<RecordFile> {
    let mut records = Vec::new();
    if claude.is_dir() {
        let mut files = Vec::new();
        jsonl(claude, &mut files);
        records.extend(files.into_iter().map(|path| RecordFile {
            path,
            kind: Kind::Claude,
        }));
    }
    if let Ok(entries) = std::fs::read_dir(agy) {
        let summaries =
            agy_summaries(&agy_root.join("conversation_summaries.db")).unwrap_or_default();
        for item in entries.flatten() {
            let path = item.path().join(AGY_TRANSCRIPT);
            let session = item.file_name().to_string_lossy().into_owned();
            let workspaces = inherited_workspaces(&summaries, &session);
            records.push(RecordFile {
                path,
                kind: Kind::Agy {
                    session,
                    workspaces,
                },
            });
        }
    }
    records.sort_by(|a, b| a.path.cmp(&b.path));
    records
}

/// Workspace URIs and parent links read from `agy`'s
/// `conversation_summaries.db` beside `brain/`, keyed by conversation ID.
fn agy_summaries(db: &Path) -> rusqlite::Result<HashMap<String, (Vec<String>, String)>> {
    let flags = OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX;
    let conn = rusqlite::Connection::open_with_flags(db, flags)?;
    let _ = conn.busy_timeout(Duration::from_secs(2));
    let mut stmt = conn.prepare(
        "SELECT conversation_id, workspace_uris, parent_conversation_id \
         FROM conversation_summaries",
    )?;
    let rows = stmt.query_map([], |row| {
        Ok((
            row.get::<_, String>(0)?,
            row.get::<_, Option<String>>(1)?.unwrap_or_default(),
            row.get::<_, Option<String>>(2)?.unwrap_or_default(),
        ))
    })?;
    let mut summaries = HashMap::new();
    for (id, uris, parent) in rows.flatten() {
        summaries.insert(id, (workspace_uris(&uris), parent));
    }
    Ok(summaries)
}

/// All workspace directories of `session` and its ancestor conversations.
fn inherited_workspaces(
    summaries: &HashMap<String, (Vec<String>, String)>,
    session: &str,
) -> Vec<String> {
    let mut dirs = Vec::new();
    let mut seen = BTreeSet::new();
    let mut current = Some(session);
    while let Some(cid) = current {
        if !seen.insert(cid) {
            break;
        }
        let Some((ws, parent)) = summaries.get(cid) else {
            break;
        };
        for dir in ws {
            if !dirs.contains(dir) {
                dirs.push(dir.clone());
            }
        }
        current = (!parent.is_empty()).then_some(parent.as_str());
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

#[cfg(test)]
mod tests {
    use frictionfit_core::STEPS;

    use super::*;

    /// A directory of the test's own, removed when it ends.
    struct Dir(PathBuf);

    impl Dir {
        fn new(test: &str) -> Dir {
            let name = format!("{}-{test}-{}", env!("CARGO_PKG_NAME"), std::process::id());
            let dir = std::env::temp_dir().join(name);
            let _ = std::fs::remove_dir_all(&dir);
            std::fs::create_dir_all(&dir).unwrap();
            Dir(dir)
        }
    }

    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// What a scan of `home` finds on a begun store in `dir`, one tool
    /// listed, and what it read.
    fn scanned(dir: &Dir, home: Option<PathBuf>) -> (Vec<Finding>, Read) {
        let mut store = Store::open(BINARY, Some(&dir.0.join("store.db")), STEPS).unwrap();
        (store.connection())
            .execute(
                "INSERT INTO started (id, at) VALUES (1, '2026-01-01T00:00:00Z')",
                [],
            )
            .unwrap();
        let mut host = Host::default();
        host.clones.insert("tool".into(), dir.0.join("tool"));
        let (mut findings, mut read) = (Vec::new(), Read::default());
        scan(&mut store, &host, home, None, &mut findings, &mut read).unwrap();
        (findings, read)
    }

    #[test]
    fn a_home_with_neither_engine_s_records_is_a_finding_naming_both_places() {
        let dir = Dir::new("recordless");
        let home = dir.0.join("home");
        std::fs::create_dir_all(&home).unwrap();
        let (findings, read) = scanned(&dir, Some(home.clone()));
        let [Finding { finding, fix }] = &findings[..] else {
            panic!("not one finding: {findings:?}");
        };
        let claude = home.join(".claude/projects");
        let agy = home.join(".gemini/antigravity-cli/brain");
        let said = format!(
            "no session records at {} or {}",
            claude.display(),
            agy.display()
        );
        assert_eq!(finding, &said);
        assert!(fix.contains("Claude Code or agy"), "{fix}");
        assert_eq!(read, Read::default());
    }

    #[test]
    fn with_home_unset_a_scan_is_one_finding_and_reads_nothing() {
        let dir = Dir::new("homeless");
        let (findings, read) = scanned(&dir, None);
        let [Finding { finding, fix }] = &findings[..] else {
            panic!("not one finding: {findings:?}");
        };
        assert_eq!(finding, "HOME is not set: no session records to find");
        assert_eq!(
            fix,
            &format!("run {BINARY} as the user whose sessions it reads")
        );
        assert_eq!(read, Read::default());
    }

    #[test]
    fn agy_brain_entries_without_a_transcript_are_skipped_without_a_finding() {
        let dir = Dir::new("agy-entries");
        let home = dir.0.join("home");
        let brain = home.join(".gemini/antigravity-cli/brain");
        std::fs::create_dir_all(brain.join("empty-conv")).unwrap();
        std::fs::write(brain.join("loose-file"), b"ignored").unwrap();
        let logs = brain.join("conv-1/.system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join("transcript.jsonl"), "{\"type\":\"GENERIC\"}\n").unwrap();
        let (findings, read) = scanned(&dir, Some(home));
        assert!(findings.is_empty(), "{findings:?}");
        assert_eq!(
            read,
            Read {
                records: 1,
                lines: 1
            }
        );
    }
}
