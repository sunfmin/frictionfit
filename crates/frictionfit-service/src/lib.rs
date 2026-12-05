//! `frictionfit`'s effect crate: `handle` answers every command. It reads the
//! world (this host's session records, its factorium's checkouts, git),
//! asks `frictionfit_core` what to do, and does it; the binary calls it
//! in-process.
//!
//! It keeps the tool's store with `agent_cli_runtime::db::Store`, migrated
//! by `frictionfit_core::STEPS` each time it opens it.

use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::db::Store;
use rusqlite::OptionalExtension;
use rusqlite::TransactionBehavior::{Deferred, Immediate};

// Apart from the imports above, so its place does not hang on the name.
use frictionfit_core::origin::origin;
use frictionfit_core::record::{Place, Session, Tool, entry};
use frictionfit_core::{Answer, Request};
use frictionfit_core::{BINARY, Finding, KeyFrictions, Read, STEPS, ToolFrictions, WINDOW_DAYS};

/// Where Claude Code keeps its session records, under the user's home.
pub const RECORDS: &str = ".claude/projects";

/// What the process that runs `handle` was given, on its own machine: where
/// its store is (`--db`; else `frictionfit`'s environment or XDG data
/// directory, as the runtime finds it).
#[derive(Clone, Debug, Default)]
pub struct Process {
    /// `--db`.
    pub db: Option<PathBuf>,
}

/// Answers `request`: the one function every command runs through.
pub fn handle(process: &Process, request: Request) -> Answer {
    match request {
        Request::Init { dry_run } => init(process, dry_run).unwrap_or_else(Answer::from),
        Request::Doctor { since } => doctor(process, since),
        Request::DbExport => export(process).unwrap_or_else(Answer::from),
    }
}

/// `init`: one transaction reads when frictionfit began, the core decides,
/// and the time now is kept unless one is. With `dry_run` the same read and
/// decision, and no write.
fn init(process: &Process, dry_run: bool) -> Result<Answer, Refusal> {
    let mut store = Store::open(BINARY, process.db.as_deref(), STEPS)?;
    let behavior = if dry_run { Deferred } else { Immediate };
    let transaction = store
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
        transaction.commit().map_err(failed)?;
    }
    Ok(answer)
}

/// When `init` began frictionfit, if it did.
fn began(connection: &rusqlite::Connection) -> Result<Option<String>, Refusal> {
    connection
        .query_row("SELECT at FROM started WHERE id = 1", [], |row| row.get(0))
        .optional()
        .map_err(failed)
}

/// `doctor`: scans the session records added since the last scan (from
/// `since`, every one written since then), keeps what it read and found,
/// and answers each tool's frictions of the last `WINDOW_DAYS` days. What
/// stops it is a finding.
fn doctor(process: &Process, since: Option<String>) -> Answer {
    let mut findings = Vec::new();
    let mut read = Read::default();
    let tools = match Store::open(BINARY, process.db.as_deref(), STEPS) {
        Ok(mut store) => {
            if let Err(refusal) = scan(&mut store, since, &mut findings, &mut read) {
                findings.push(finding(&refusal));
            }
            tally(
                &mut store,
                &iso(now().saturating_sub(u64::from(WINDOW_DAYS) * DAY)),
            )
            .unwrap_or_else(|refusal| {
                findings.push(finding(&refusal));
                Vec::new()
            })
        }
        Err(refusal) => {
            findings.push(finding(&refusal));
            Vec::new()
        }
    };
    Answer::Doctor {
        findings,
        read,
        tools,
    }
}

/// A refusal of the runtime's, as a finding.
fn finding(refusal: &Refusal) -> Finding {
    Finding {
        finding: refusal.message(),
        fix: refusal.fix(),
    }
}

/// Scans every session record under the user's home from where the last
/// scan stopped (from the start of each, with `since`), keeping in `store`
/// each friction from the start on, which records it read and how far.
fn scan(
    store: &mut Store,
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
    let tools = tools(findings);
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
/// lines before them only tell the session's help commands and text.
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
    let transaction = store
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
        for tool in &taken.working {
            transaction
                .execute(
                    "INSERT OR IGNORE INTO working (session, tool) VALUES (?1, ?2)",
                    [&entry.session, tool],
                )
                .map_err(failed)?;
        }
        if entry.at.as_str() < scan.start {
            continue;
        }
        for friction in taken.frictions {
            let evidence =
                serde_json::to_string(&friction.evidence).map_err(|error| Refusal::Store {
                    message: error.to_string(),
                })?;
            transaction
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

/// The tools: each checkout `factorium checkout list` answers, by its
/// origin. What stops one being known is a finding.
fn tools(findings: &mut Vec<Finding>) -> Vec<Tool> {
    let fix = "run frictionfit on the host factorium runs, factorium on its PATH";
    let listed = match Command::new("factorium")
        .args(["checkout", "list"])
        .output()
    {
        Ok(output) if output.status.success() => output.stdout,
        Ok(output) => {
            // What it said, on whichever stream it said it.
            let said = [&output.stderr, &output.stdout].map(|said| String::from_utf8_lossy(said));
            findings.push(Finding {
                finding: format!(
                    "factorium checkout list failed: {}",
                    format!("{} {}", said[0].trim(), said[1].trim()).trim()
                ),
                fix: fix.to_owned(),
            });
            return Vec::new();
        }
        Err(error) => {
            findings.push(Finding {
                finding: format!("factorium does not run: {error}"),
                fix: fix.to_owned(),
            });
            return Vec::new();
        }
    };
    let listed: serde_json::Value = serde_json::from_slice(&listed).unwrap_or_default();
    let rows = listed
        .as_array()
        .or_else(|| listed.get("checkouts").and_then(|rows| rows.as_array()));
    let Some(rows) = rows else {
        findings.push(Finding {
            finding: String::from("factorium checkout list answered no list of checkouts"),
            fix: fix.to_owned(),
        });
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

/// What `git -C dir args` prints, trimmed: none when it fails.
fn git(dir: &Path, args: &[&str]) -> Option<String> {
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

/// Each tool's frictions found at `from` or later, but those of a session
/// that works on the tool, by tool and friction key, the most first.
fn tally(store: &mut Store, from: &str) -> Result<Vec<ToolFrictions>, Refusal> {
    let counted = "FROM friction f WHERE at >= ?1 AND NOT EXISTS \
                   (SELECT 1 FROM working w WHERE w.session = f.session AND w.tool = f.tool)";
    let connection = store.connection();
    let mut tools: Vec<ToolFrictions> = Vec::new();
    let mut statement = connection
        .prepare(&format!(
            "SELECT tool, count(*), count(DISTINCT session) {counted} GROUP BY tool ORDER BY tool"
        ))
        .map_err(failed)?;
    let rows = statement
        .query_map([from], |row| {
            Ok(ToolFrictions {
                tool: row.get(0)?,
                frictions: row.get(1)?,
                sessions: row.get(2)?,
                keys: Vec::new(),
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
        .query_map([from], |row| {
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
    Ok(tools)
}

/// `db export`: the whole store, as JSON.
fn export(process: &Process) -> Result<Answer, Refusal> {
    let export = Store::open(BINARY, process.db.as_deref(), STEPS)?.export()?;
    Ok(Answer::Exported {
        version: export["version"].clone(),
        tables: export["tables"].clone(),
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
fn iso(secs: u64) -> String {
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
fn failed(error: rusqlite::Error) -> Refusal {
    Refusal::Store {
        message: error.to_string(),
    }
}
