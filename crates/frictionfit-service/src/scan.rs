//! The scan: every session record under the user's home read from where the
//! last scan of it stopped, each friction found kept in the store with how
//! far each record was read. `scan` is its one entry; `doctor` and
//! `next --all` each begin with it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::{Edit, Log};
use agent_cli_runtime::db::Store;
use rusqlite::OptionalExtension;
use rusqlite::TransactionBehavior::Immediate;

// Apart from the imports above, so its place does not hang on the name.
use frictionfit_core::kept::{Found, Working};
use frictionfit_core::origin::origin;
use frictionfit_core::record::{Place, Session, Tool, entry};
use frictionfit_core::{BINARY, Finding, Read};

use crate::{began, factorium, failed, git, iso};

/// Where Claude Code keeps its session records, under the user's home.
const RECORDS: &str = ".claude/projects";

/// What stopped a scan: the store refusing, or factorium not listing the
/// tools, why as a sentence.
pub(crate) enum Stop {
    Store(Refusal),
    Unlisted(String),
}

impl From<Refusal> for Stop {
    fn from(refusal: Refusal) -> Stop {
        Stop::Store(refusal)
    }
}

/// Scans every session record under the user's home from where the last
/// scan stopped (from the start of each, with `since`), keeping in `store`
/// each friction from the start on, which records it read and how far.
pub(crate) fn scan(
    store: &mut Store,
    since: Option<String>,
    findings: &mut Vec<Finding>,
    read: &mut Read,
) -> Result<(), Stop> {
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
    let tools = factorium::tools(findings).map_err(Stop::Unlisted)?;
    if tools.is_empty() {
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
    let home = home.to_string_lossy().into_owned();
    let mut places = Places::default();
    for file in files {
        scan_record(
            store,
            &file,
            &Scan {
                home: &home,
                tools: &tools,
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
    tools: &'a [Tool],
    start: &'a str,
    rescan: bool,
}

/// Scans one session record: its lines past those already read (every
/// line, with `rescan`) give frictions, each found from the start on; the
/// lines before them only tell the session's help commands and text. Each
/// friction and working session it keeps that was not kept before appends
/// its change, in the record's transaction; how far it read appends none.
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
    let mut transaction = store
        .connection()
        .transaction_with_behavior(Immediate)
        .map_err(failed)?;
    let (lines, bytes): (i64, i64) = transaction
        .query_row(
            "SELECT lines, bytes FROM scanned WHERE record = ?1",
            [&record],
            |row| Ok((row.get(0)?, row.get(1)?)),
        )
        .optional()
        .map_err(failed)?
        .unwrap_or((0, 0));
    let size = meta.len();
    if !scan.rescan && size == bytes as u64 {
        return Ok(());
    }
    // A record last written before the start holds nothing from it on.
    let written = meta
        .modified()
        .ok()
        .and_then(|at| at.duration_since(UNIX_EPOCH).ok());
    if let Some(written) = written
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
    let mut edits = Vec::new();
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
        if index < from {
            session.take(&entry, &BTreeMap::new(), scan.tools);
            continue;
        }
        let taken = session.take(&entry, &places.of(&entry.paths()), scan.tools);
        for tool in taken.working {
            let added = transaction
                .execute(
                    "INSERT OR IGNORE INTO working (session, tool) VALUES (?1, ?2)",
                    [&entry.session, &tool],
                )
                .map_err(failed)?;
            if added > 0 {
                let working = Working {
                    session: entry.session.clone(),
                    tool,
                };
                edits.push(Edit::of(Working::KIND, working.id(), None, Some(&working))?);
            }
        }
        if entry.at.as_str() < scan.start {
            continue;
        }
        for friction in taken.frictions {
            let evidence =
                serde_json::to_string(&friction.evidence).map_err(|error| Refusal::Store {
                    message: error.to_string(),
                })?;
            let added = transaction
                .execute(
                    "INSERT OR IGNORE INTO friction \
                     (record, line, tool, file, session, at, evidence) \
                     VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                    rusqlite::params![
                        record,
                        index,
                        friction.tool,
                        friction.file,
                        friction.session,
                        friction.at,
                        evidence
                    ],
                )
                .map_err(failed)?;
            if added > 0 {
                let found = Found {
                    record: record.clone(),
                    line: index,
                    tool: friction.tool,
                    file: friction.file,
                    session: friction.session,
                    at: friction.at,
                    evidence: friction.evidence,
                };
                edits.push(Edit::of(Found::KIND, found.id(), None, Some(&found))?);
            }
        }
    }
    transaction
        .execute(
            "INSERT INTO scanned (record, lines, bytes) VALUES (?1, ?2, ?3) \
             ON CONFLICT (record) DO UPDATE SET lines = ?2, bytes = ?3",
            rusqlite::params![
                record,
                whole.iter().filter(|byte| **byte == b'\n').count() as i64,
                whole.len() as i64
            ],
        )
        .map_err(failed)?;
    if !edits.is_empty() {
        transaction.append(&edits)?;
    }
    transaction.commit().map_err(failed)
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

/// The repository of each directory asked about, its root and origin, as
/// git answers: asked once each.
#[derive(Default)]
struct Places {
    repos: HashMap<PathBuf, Option<(PathBuf, String)>>,
}

impl Places {
    /// The place of each of `paths` that is in a repository with an origin.
    fn of(&mut self, paths: &[String]) -> BTreeMap<String, Place> {
        let mut places = BTreeMap::new();
        for path in paths {
            if let Some(place) = self.place(Path::new(path)) {
                places.insert(path.clone(), place);
            }
        }
        places
    }

    /// Where `path` is: in the repository of its nearest directory that
    /// exists, its file the rest of it.
    fn place(&mut self, path: &Path) -> Option<Place> {
        let mut existing = path;
        while !existing.exists() {
            existing = existing.parent()?;
        }
        let rest = path.strip_prefix(existing).ok()?;
        let (dir, name) = if existing.is_dir() {
            (existing, None)
        } else {
            (existing.parent()?, existing.file_name())
        };
        let dir = dir.canonicalize().ok()?;
        let (root, origin) = self.repo(&dir)?;
        let mut full = dir;
        if let Some(name) = name {
            full.push(name);
        }
        full.push(rest);
        let file = full
            .strip_prefix(&root)
            .ok()?
            .to_str()?
            .trim_end_matches('/');
        let file = if file.is_empty() { "." } else { file };
        Some(Place {
            origin,
            file: file.to_owned(),
        })
    }

    /// The root and origin of the repository `dir` is in.
    fn repo(&mut self, dir: &Path) -> Option<(PathBuf, String)> {
        self.repos
            .entry(dir.to_owned())
            .or_insert_with(|| {
                let root = git(dir, &["rev-parse", "--show-toplevel"])?;
                let root = Path::new(&root).canonicalize().ok()?;
                let origin = origin(&git(dir, &["config", "--get", "remote.origin.url"])?)?;
                Some((root, origin))
            })
            .clone()
    }
}
