//! Which of the frictions the store keeps count: those `doctor` counts and
//! `next --all` files. A scan keeps every read of a tool's source; whether
//! the session was hunting for help is decided here, each time, by what
//! factorium says then (ADR 0003, ADR 0005, ADR 0006, ADR 0009, ADR 0010,
//! ADR 0012, ADR 0013, ADR 0014).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::Log;
use agent_cli_runtime::db::Store;

use frictionfit_core::Finding;
use frictionfit_core::glance::namesakes;
use frictionfit_core::issue::Issue;
use frictionfit_core::pin;
use frictionfit_core::record::{Friction, shown_paths, skill};
use frictionfit_core::report::missed_titled;
use frictionfit_core::shell::reads;
use frictionfit_core::survey::{beside, is_config};

use crate::factorium::{Host, PROGRAM, Worker, finding};
use crate::gate::factorium_run;
use crate::keep::friction;
use crate::places::{git, ignored, is_dir, tracked, tracks_name};
use crate::{failed, home};

/// A friction, and the record line it is kept by.
pub(crate) struct Kept {
    pub record: String,
    pub line: i64,
    pub friction: Friction,
    /// Whether the session never ran the tool, and read nothing of it but
    /// its root and its README.
    front: bool,
    /// The tool's other files its session had read by then.
    others: Vec<Other>,
}

/// Another file of a friction's tool, read by the friction's call or before.
struct Other {
    file: String,
    /// How many other checkouts it was surveyed with: the tools whose same
    /// file the session read, or the checkouts its call read too.
    surveyed: u64,
    /// Whether the friction's own call read it.
    with: bool,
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
    // The files read of each tool that its repository ignores, or that are its
    // configuration, read as data (ADR 0006), each with whether it is that:
    // none for what is no tool (no longer listed, or with no program), or
    // while git is held.
    let mut spared: BTreeMap<String, BTreeMap<String, bool>> = BTreeMap::new();
    for (tool, reads) in by_tool(&kept) {
        let Some(clone) = host.clones.get(tool) else {
            continue;
        };
        let mut files: BTreeSet<&str> = reads.iter().map(|r| r.friction.file.as_str()).collect();
        // Those read by one call with them, surveyed and so not kept, too.
        let others = reads.iter().flat_map(|r| &r.others);
        files.extend(others.filter(|o| o.with).map(|o| o.file.as_str()));
        match unlearned(clone, &Vec::from_iter(files)) {
            Ok(files) => drop(spared.insert(tool.to_owned(), files)),
            Err(held) => findings.push(held),
        }
    }
    let home = home().unwrap_or_default();
    let home = home.to_string_lossy();
    let mut issues: BTreeMap<(&str, u64), Option<Issue>> = BTreeMap::new();
    let mut pins: BTreeMap<(&str, String), Option<Vec<Pin>>> = BTreeMap::new();
    let read: Vec<Friction> = kept.iter().map(|kept| kept.friction.clone()).collect();
    kept.retain(|kept| {
        let Kept {
            friction,
            front,
            others,
            ..
        } = kept;
        let (tool, file) = (&friction.tool, &friction.file);
        let Some(unlearned) = spared.get(tool).filter(|files| !files.contains_key(file)) else {
            return false;
        };
        let with = || others.iter().filter(|other| other.with);
        // Beside a surveyed file, in its directory and its call; or alone of
        // the tool in a later one, two other checkouts surveyed: one may be
        // the session's own (ADR 0012).
        let alone = with().next().is_none();
        let surveys = |other: &Other| match other.with {
            true => other.surveyed > 0,
            false => alone && other.surveyed > 1,
        };
        if (others.iter()).any(|other| surveys(other) && beside(file, &other.file)) {
            return false;
        }
        // A directory only listed, by a call whose other reads of the tool
        // are each spared, its configuration among them (ADR 0012); a worker's
        // issue may name those left.
        let end = format!("/{file}");
        let lists = |shown: &String| {
            let listed = reads(shown, "", &home).listed;
            listed.iter().any(|path| path.ends_with(&end))
        };
        let listed = friction.evidence.calls.iter().any(lists);
        let left: Vec<&Other> = with()
            .filter(|other| other.surveyed == 0 && !unlearned.contains_key(&other.file))
            .collect();
        let configured = with().any(|other| unlearned.get(&other.file) == Some(&true));
        if listed && configured && left.is_empty() {
            return false;
        }
        // A glance at a checkout named after the program studied, one that is
        // no tool here (ADR 0009).
        let studied = |shown: &String| {
            let names = namesakes(shown, tool);
            names.iter().any(|name| !host.clones.contains_key(name))
        };
        if *front && friction.evidence.calls.iter().any(studied) {
            return false;
        }
        // A look at work that had not landed, of which no help speaks (ADR
        // 0013).
        let unlanded = |shown: &String| {
            let paths = shown_paths(shown, &home);
            (paths.iter()).any(|path| host.unlanded(path, tool, file, &friction.at))
        };
        if friction.evidence.calls.iter().any(unlanded) {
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
            // It read the tool at the commit its checkout pins (ADR 0014);
            // git held, the read waits.
            let pinned = pins.entry((&worker.checkout, tool.clone()));
            let pinned = pinned.or_insert_with(|| {
                (pinned_by(host, &worker.checkout, tool).map_err(|held| findings.push(held))).ok()
            });
            let Some(pinned) = pinned else {
                return false;
            };
            let calls = &friction.evidence.calls;
            let at_pin =
                |(file, commit): &Pin| calls.iter().any(|call| pin::named(call, file, commit));
            if pinned.iter().any(at_pin) {
                return false;
            }
            let issue = issues.entry((&worker.checkout, worker.number));
            let issue = issue.or_insert_with(|| {
                let issue = worker.issue();
                issue.map_err(|why| findings.push(finding(why))).ok()
            });
            let Some(issue) = issue else {
                return false;
            };
            // It sent the worker to one of a detour's tools (ADR 0010).
            if let Some(other) = friction.detour() {
                return !issue.mentions(tool) && !issue.mentions(other);
            }
            if issue.bumps(tool) && is_dir(&host.clones[tool].join(file)) {
                return false;
            }
            // Another tool's when-to-use sentence, data for its own's.
            if missed_titled(&worker.checkout, &issue.title) && *file == skill(tool) {
                return false;
            }
            let mut names = |file: &str| {
                sent(host, worker, issue, tool, file).unwrap_or_else(|held| {
                    findings.push(held);
                    true
                })
            };
            // The root, read by a session whose other reads of the tool are
            // each a file its issue names, or spared (ADR 0012).
            if file == ROOT {
                let others = (read.iter())
                    .filter(|other| other.session == friction.session && other.tool == *tool)
                    .map(|other| &other.file)
                    .filter(|other| *other != ROOT);
                let unspared = others.filter(|other| !unlearned.contains_key(*other));
                let named: Vec<bool> = unspared.map(|other| names(other)).collect();
                if !named.is_empty() && !named.contains(&false) {
                    return false;
                }
            }
            if listed && !left.is_empty() && left.iter().all(|other| names(&other.file)) {
                return false;
            }
            // The file itself, or the directory of one its call read, or of
            // a file (a name with a `.`) one before did; git held, the read
            // waits.
            let around = others.iter().filter(|other| {
                (other.file.rsplit_once('/'))
                    .is_some_and(|(dir, name)| dir == file && (other.with || name.contains('.')))
            });
            let around = around.map(|other| &other.file);
            !std::iter::once(file).chain(around).any(|file| names(file))
        })
    });
    Ok((kept, cursor))
}

/// A tool's root, as a friction's file names it.
const ROOT: &str = ".";

/// Whether `worker`'s `issue` names `tool`'s `file`: as the tool's; by its
/// path alone, where of the checkouts whose name the issue holds, and the
/// worker's own, only `tool`, its name held, tracks it; or by its name alone
/// beside the tool's, where of those only `tool` tracks a file of that name
/// (ADR 0012). The finding, when git is held in one.
fn sent(
    host: &Host,
    worker: &Worker,
    issue: &Issue,
    tool: &str,
    file: &str,
) -> Result<bool, Finding> {
    if issue.names(tool, file) {
        return Ok(true);
    }
    if issue.writes(file) && issue.holds(tool) {
        // Of a directory, git lists the files below it.
        return only(host, worker, issue, tool, |clone| {
            Ok(tracked(clone, &[file])? == [file])
        });
    }
    match issue.names_by_name(tool, file) {
        Some(name) => only(host, worker, issue, tool, |clone| tracks_name(clone, name)),
        None => Ok(false),
    }
}

/// Whether, of the checkouts whose name `issue` holds and `worker`'s own,
/// `tool`'s alone `tracks`, its name held; the finding, when git is held in one.
fn only(
    host: &Host,
    worker: &Worker,
    issue: &Issue,
    tool: &str,
    mut tracks: impl FnMut(&Path) -> Result<bool, Finding>,
) -> Result<bool, Finding> {
    if !issue.holds(tool) {
        return Ok(false);
    }
    for (name, clone) in host.clones.iter().chain(&host.libraries) {
        let meant = *name == worker.checkout || issue.holds(name);
        if meant && tracks(clone)? != (name == tool) {
            return Ok(false);
        }
    }
    Ok(true)
}

/// A pin of a checkout: its file, and a commit it held.
type Pin = (String, String);

/// The pins of `tool` the checkout `checkout` keeps (ADR 0014): each file at
/// its root that names the tool, with each commit it ever held that is one
/// of the tool's; the finding, when git is held.
fn pinned_by(host: &Host, checkout: &str, tool: &str) -> Result<Vec<Pin>, Finding> {
    let clone = host.clones.get(checkout).or(host.libraries.get(checkout));
    let (Some(clone), Some(tool_clone)) = (clone, host.clones.get(tool)) else {
        return Ok(Vec::new());
    };
    let root = git(clone, &["ls-tree", "-z", "HEAD"])?.unwrap_or_default();
    let mut pins = Vec::new();
    for (kind, file) in root.split('\0').filter_map(|entry| entry.split_once('\t')) {
        if !kind.contains(" blob ") || !pin::names_tool(file, tool) {
            continue;
        }
        let log = git(clone, &["log", "-p", "--format=", "--", file])?;
        for commit in pin::commits(&log.unwrap_or_default()) {
            let object = format!("{commit}^{{commit}}");
            if git(tool_clone, &["cat-file", "-e", &object])?.is_some() {
                pins.push((file.to_owned(), commit));
            }
        }
    }
    Ok(pins)
}

/// Those of `files`, paths in the checkout at `clone`, read to learn nothing
/// of its tool: the ones it ignores (false) and its configuration (true); the
/// finding, when git is held.
fn unlearned(clone: &Path, files: &[&str]) -> Result<BTreeMap<String, bool>, Finding> {
    let ignored = ignored(clone, files)?;
    let mut spared: BTreeMap<_, _> = ignored.into_iter().map(|file| (file, false)).collect();
    let (scripts, tracked) = (factorium_run(clone), tracked(clone, files)?);
    let config = files
        .iter()
        .filter(|file| is_config(file, &scripts, &tracked));
    spared.extend(config.map(|file| ((*file).to_owned(), true)));
    Ok(spared)
}

/// Each tool and its frictions, of `kept` as `counted` orders them.
pub(crate) fn by_tool(kept: &[Kept]) -> impl Iterator<Item = (&str, &[Kept])> {
    let groups = kept.chunk_by(|one, next| one.friction.tool == next.friction.tool);
    groups.map(|group| (group[0].friction.tool.as_str(), group))
}

/// What the store holds that `counted` decides by, read in one transaction.
struct Stored {
    /// The frictions asked for, but those of a session that, itself or one it
    /// was started from (ADR 0011), ran in the tool's own repository or in
    /// the control center, and those of a survey of several checkouts: the
    /// same file of another tool in its session, read or reported, or another
    /// checkout in its call (ADR 0006).
    kept: Vec<Kept>,
    /// Each session and a directory it, or one it was started from, ran in.
    ran: Vec<(String, String)>,
    /// The cursor of the store's changes, read first: `changes --since` it
    /// answers every write after what was read, once.
    cursor: String,
}

/// Each session that ran or read, beside itself and every session it was
/// started from, at any depth (ADR 0011): what those ran in and worked on
/// is its own. `UNION` keeps each pair once, so a loop of starters ends.
const LINEAGE: &str = "WITH RECURSIVE lineage (session, whose) AS ( \
       SELECT session, session FROM ran UNION SELECT session, session FROM friction \
       UNION SELECT l.session, d.starter FROM lineage l JOIN derived d ON d.session = l.whose)";

/// Reads what `which` asks for.
fn stored(store: &mut Store, host: &Host, which: Which) -> Result<Stored, Refusal> {
    let mut connection = store.connection().transaction().map_err(failed)?;
    let cursor = connection.cursor()?;
    let mut statement = connection
        .prepare(&format!(
            "{LINEAGE} SELECT DISTINCT l.session, r.dir FROM lineage l JOIN ran r ON r.session = l.whose"
        ))
        .map_err(failed)?;
    let ran = statement
        .query_map([], |row| Ok((row.get(0)?, row.get(1)?)))
        .map_err(failed)?
        .collect::<Result<_, _>>()
        .map_err(failed)?;
    let mut statement = connection
        .prepare(&format!(
            "{LINEAGE} SELECT record, line, tool, file, session, at, evidence, \
               NOT EXISTS (SELECT 1 FROM used u \
                 WHERE u.session = f.session AND u.tool = f.tool) \
               AND NOT EXISTS (SELECT 1 FROM friction g \
                 WHERE g.session = f.session AND g.tool = f.tool AND g.file <> '.' \
                 AND (g.file NOT GLOB 'README*' OR g.file GLOB '*/*')), \
               (SELECT json_group_array(json_array(o.file, \
                   max((SELECT count(DISTINCT g.tool) FROM friction g WHERE g.tool <> o.tool \
                       AND g.session = o.session AND g.file = o.file), \
                     (SELECT count(*) FROM surveyed s WHERE s.record = o.record \
                       AND s.line = o.line AND s.checkout <> o.tool)), \
                   json(iif(o.record = f.record AND o.line = f.line, 'true', 'false')))) \
                 FROM friction o WHERE o.session = f.session \
                 AND o.tool = f.tool AND o.file <> f.file \
                 AND (o.at < f.at OR (o.record = f.record AND o.line = f.line))) \
             FROM friction f \
             WHERE NOT EXISTS (SELECT 1 FROM lineage l JOIN working w ON w.session = l.whose \
               WHERE l.session = f.session AND w.tool = f.tool) \
             AND NOT EXISTS (SELECT 1 FROM friction g WHERE g.tool <> f.tool \
               AND g.session = f.session AND g.file = f.file) \
             AND NOT EXISTS (SELECT 1 FROM surveyed s \
               WHERE s.record = f.record AND s.line = f.line AND s.checkout <> f.tool) \
             AND NOT EXISTS (SELECT 1 FROM lineage l JOIN ran r ON r.session = l.whose \
               WHERE l.session = f.session AND substr(r.dir || '/', 1, length(?1)) = ?1) \
             AND CASE WHEN ?2 IS NOT NULL THEN at >= ?2 \
               ELSE NOT EXISTS (SELECT 1 FROM reported r WHERE r.record = f.record \
                 AND r.line = f.line AND r.tool = f.tool AND r.file = f.file) END \
             ORDER BY tool, at, record, line, file"
        ))
        .map_err(failed)?;
    let from = match which {
        Which::From(from) => Some(from),
        Which::Unreported => None,
    };
    let rows = statement
        .query_map((&host.control_center, from), |row| {
            let others: String = row.get(8)?;
            let others: Vec<(String, u64, bool)> = serde_json::from_str(&others)
                .map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))?;
            let others = others.into_iter().map(|(file, surveyed, with)| Other {
                file,
                surveyed,
                with,
            });
            Ok(Kept {
                record: row.get(0)?,
                line: row.get(1)?,
                friction: friction(row, 2)?,
                front: row.get(7)?,
                others: others.collect(),
            })
        })
        .map_err(failed)?;
    let kept = rows.collect::<Result<_, _>>().map_err(failed)?;
    Ok(Stored { kept, ran, cursor })
}
