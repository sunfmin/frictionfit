//! Which of the frictions the store keeps count: those `doctor` counts and
//! `next --all` files. A scan keeps every read of a tool's source; whether
//! the session was hunting for help is decided here, each time, by what
//! factorium says then (ADR 0003, ADR 0005, ADR 0006).

use std::collections::{BTreeMap, BTreeSet};

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use agent_cli_runtime::db::Store;

use frictionfit_core::Finding;
use frictionfit_core::issue::Issue;
use frictionfit_core::record::Friction;
use frictionfit_core::survey::{gate_scripts, is_config};

use crate::factorium::{Host, PROGRAM, Worker, finding};
use crate::failed;
use crate::places::{ignored, is_dir};

/// A friction, and the record line it is kept by.
pub(crate) struct Kept {
    pub record: String,
    pub line: i64,
    pub friction: Friction,
}

/// Which frictions are asked for.
pub(crate) enum Which<'a> {
    /// Those found at this time or later.
    From(&'a str),
    /// Those no report holds yet.
    Unreported,
}

/// The frictions `which` asks for that count on `host`, by tool, each tool's
/// in the order they happened; and the cursor of the store's changes as they
/// were read. One not known to count, factorium or git not answering, is left
/// out, and why is a finding.
pub(crate) fn counted(
    store: &mut Store,
    host: &Host,
    which: Which,
    findings: &mut Vec<Finding>,
) -> Result<(Vec<Kept>, String), Refusal> {
    let Stored {
        mut kept,
        ran,
        surveys,
        cursor,
    } = stored(store, host, which)?;
    // The workers each session was: those in whose worktree it ran; and the
    // sessions of the watch.
    let mut workers: BTreeMap<&str, Vec<&Worker>> = BTreeMap::new();
    let mut watch: BTreeSet<&str> = BTreeSet::new();
    for (session, dir) in &ran {
        if host.is_watch(dir) {
            watch.insert(session);
        }
        if let Some(worker) = host.worker(dir) {
            workers.entry(session).or_default().push(worker);
        }
    }
    // What each tool's repository ignores of the files read: none for what is
    // no tool (no longer listed, or with no program), or while git is held.
    let mut ignores: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    for (tool, reads) in by_tool(&kept) {
        let Some(clone) = host.clones.get(tool) else {
            continue;
        };
        let files: BTreeSet<&str> = reads.iter().map(|r| r.friction.file.as_str()).collect();
        match ignored(clone, &Vec::from_iter(files)) {
            Ok(ignored) => drop(ignores.insert(tool.to_owned(), ignored)),
            Err(held) => findings.push(held),
        }
    }
    // The scripts each tool's gate runs, as its checkout's factorium.toml
    // names them: none when it has none.
    let gates: BTreeMap<&str, Vec<String>> = (host.clones.iter())
        .map(|(tool, clone)| {
            let text = std::fs::read_to_string(clone.join("factorium.toml"));
            let scripts = text.as_deref().map(gate_scripts).unwrap_or_default();
            (tool.as_str(), scripts)
        })
        .collect();
    let mut issues: BTreeMap<(&str, u64), Option<Issue>> = BTreeMap::new();
    kept.retain(
        |Kept {
             record,
             line,
             friction,
         }| {
            let (tool, file) = (&friction.tool, &friction.file);
            if ignores.get(tool).is_none_or(|files| files.contains(file)) {
                return false;
            }
            // A survey: its configuration, or a read of several checkouts alike.
            let gates = gates
                .get(tool.as_str())
                .map(Vec::as_slice)
                .unwrap_or_default();
            if is_config(file, gates) || surveys.surveyed(record, *line, friction) {
                return false;
            }
            // The watch repairs every checkout, and uses only factorium.
            if tool != PROGRAM && watch.contains(friction.session.as_str()) {
                return false;
            }
            let mut workers = workers.get(friction.session.as_str()).into_iter().flatten();
            // Not one of them was on the tool, or sent by its issue to what it read.
            workers.all(|worker| {
                if worker.checkout == *tool {
                    return false;
                }
                let issue = issues.entry((&worker.checkout, worker.number));
                let issue = issue.or_insert_with(|| {
                    let issue = worker.issue();
                    issue.map_err(|why| findings.push(finding(why))).ok()
                });
                issue.as_ref().is_some_and(|issue| {
                    let looks = || issue.bumps(tool) && is_dir(&host.clones[tool].join(file));
                    !issue.names(tool, file) && !looks()
                })
            })
        },
    );
    Ok((kept, cursor))
}

/// Each tool and its frictions, of `kept` as `counted` orders them.
pub(crate) fn by_tool(kept: &[Kept]) -> impl Iterator<Item = (&str, &[Kept])> {
    let groups = kept.chunk_by(|one, next| one.friction.tool == next.friction.tool);
    groups.map(|group| (group[0].friction.tool.as_str(), group))
}

/// What the store holds that `counted` decides by, read in one transaction.
struct Stored {
    /// The frictions asked for, but those of a session that ran in the
    /// tool's own repository or in the control center.
    kept: Vec<Kept>,
    /// Each session and a directory it ran in.
    ran: Vec<(String, String)>,
    /// The checkouts each record line and each session's file were read in.
    surveys: Surveys,
    /// The cursor of the store's changes, read first: `changes --since` it
    /// answers every write after what was read, once.
    cursor: String,
}

/// Reads what `which` asks for.
fn stored(store: &mut Store, host: &Host, which: Which) -> Result<Stored, Refusal> {
    let mut connection = store.connection().transaction().map_err(failed)?;
    let cursor = connection.cursor()?;
    let mut statement = connection
        .prepare("SELECT session, dir FROM ran")
        .map_err(failed)?;
    let ran = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(failed)?
        .collect::<Result<_, _>>()
        .map_err(failed)?;
    // Every friction kept, those already reported or left out too: a survey
    // is one whichever of its reads counts.
    let mut surveys = Surveys::default();
    let mut statement = connection
        .prepare("SELECT record, line, tool, file, session FROM friction")
        .map_err(failed)?;
    let mut rows = statement.query([]).map_err(failed)?;
    while let Some(row) = rows.next().map_err(failed)? {
        let get = |i| row.get::<_, String>(i).map_err(failed);
        let (record, line) = (get(0)?, row.get(1).map_err(failed)?);
        let (tool, file, session) = (get(2)?, get(3)?, get(4)?);
        surveys
            .calls
            .entry((record, line))
            .or_default()
            .insert(tool.clone());
        surveys
            .files
            .entry((session, file))
            .or_default()
            .insert(tool);
    }
    drop(rows);
    let mut statement = connection
        .prepare(
            "SELECT record, line, tool, file, session, at, evidence FROM friction f \
             WHERE NOT EXISTS (SELECT 1 FROM working w \
               WHERE w.session = f.session AND w.tool = f.tool) \
             AND NOT EXISTS (SELECT 1 FROM ran r \
               WHERE r.session = f.session AND substr(r.dir || '/', 1, length(?1)) = ?1) \
             AND CASE WHEN ?2 IS NOT NULL THEN at >= ?2 \
               ELSE NOT EXISTS (SELECT 1 FROM reported r WHERE r.record = f.record \
                 AND r.line = f.line AND r.tool = f.tool AND r.file = f.file) END \
             ORDER BY tool, at, record, line, file",
        )
        .map_err(failed)?;
    let from = match which {
        Which::From(from) => Some(from),
        Which::Unreported => None,
    };
    let rows = statement
        .query_map((&host.control_center, from), |row| {
            let evidence: String = row.get(6)?;
            let evidence = serde_json::from_str(&evidence)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))?;
            Ok(Kept {
                record: row.get(0)?,
                line: row.get(1)?,
                friction: Friction {
                    tool: row.get(2)?,
                    file: row.get(3)?,
                    session: row.get(4)?,
                    at: row.get(5)?,
                    evidence,
                },
            })
        })
        .map_err(failed)?;
    let kept = rows.collect::<Result<_, _>>().map_err(failed)?;
    Ok(Stored {
        kept,
        ran,
        surveys,
        cursor,
    })
}

/// Which checkouts the frictions kept read, by record line (one tool call)
/// and by session and file.
#[derive(Default)]
struct Surveys {
    calls: BTreeMap<(String, i64), BTreeSet<String>>,
    files: BTreeMap<(String, String), BTreeSet<String>>,
}

impl Surveys {
    /// Whether `friction`, kept by line `line` of `record`, is of a survey:
    /// its call read another checkout too, or its session read the same
    /// file of another.
    fn surveyed(&self, record: &str, line: i64, friction: &Friction) -> bool {
        let several = |tools: Option<&BTreeSet<String>>| tools.is_some_and(|tools| tools.len() > 1);
        let call = (record.to_owned(), line);
        let file = (friction.session.clone(), friction.file.clone());
        several(self.calls.get(&call)) || several(self.files.get(&file))
    }
}
