//! factorium, the one program frictionfit drives, as the `factorium` on the
//! PATH: the checkouts it lists (the tools), the directory it knows the
//! owner's control center by, the workers it started and where its watch runs,
//! and the issues of each tool, where friction reports are filed. Every call to it is here, so a test stands
//! in for it with a program of that name (`tests/fakes/factorium`, held to
//! the real one by truefit.toml's `[[standin]]`).

use std::collections::{BTreeMap, HashMap};
use std::env::{self, consts::EXE_SUFFIX};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use serde_json::Value;

use frictionfit_core::issue::Issue;
use frictionfit_core::origin::origin;
use frictionfit_core::record::Checkout;
use frictionfit_core::report::{Report, of_tool, titled};
use frictionfit_core::{Answer, Fault, Finding, Refusal};

use crate::gate::gate_steps;
use crate::iso;
use crate::places::{git, real};

/// The program's name, on the PATH.
pub const PROGRAM: &str = "factorium";

/// A call that failed: why, as a sentence, and what fixes it.
pub struct Failed {
    why: String,
    fix: &'static str,
}

/// Factorium not answering, or answering what it should not.
impl From<String> for Failed {
    fn from(why: String) -> Failed {
        let fix = "run frictionfit on the host factorium runs, factorium on its PATH";
        Failed { why, fix }
    }
}

/// What fixes a call factorium refuses a worker's session (`guarded`).
const GUARDED: &str = "this is a factorium worker's session, which factorium refuses this call: no key was counted or dropped here; check a key by hand as `frictionfit help report` says (When doctor counts nothing), and leave `next --all` to factorium's `[idle]`";

/// What `factorium args` answered, read as JSON, `stdin` given it: why not
/// when it does not run, refuses or answers no JSON.
fn run(args: &[&str], stdin: Option<&str>) -> Result<Value, Failed> {
    // Its first two words: never a title or a comment's text.
    let shown = format!("{PROGRAM} {}", args[..args.len().min(2)].join(" "));
    let mut child = Command::new(PROGRAM)
        .args(args)
        .stdin(if stdin.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        })
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|error| format!("factorium does not run: {error}"))?;
    if let (Some(text), Some(mut pipe)) = (stdin, child.stdin.take()) {
        // A program that stops reading early says why in its answer.
        let _ = pipe.write_all(text.as_bytes());
    }
    let output = child
        .wait_with_output()
        .map_err(|error| format!("{shown} failed: {error}"))?;
    if !output.status.success() {
        // What it said, on whichever stream it said it.
        let said = [&output.stderr, &output.stdout].map(|said| String::from_utf8_lossy(said));
        let said = format!("{} {}", said[0].trim(), said[1].trim());
        let mut failed = Failed::from(format!("{shown} failed: {}", said.trim()));
        let refusal: Option<Value> = serde_json::from_slice(&output.stdout).ok();
        if refusal.is_some_and(|said| said["error"]["code"] == "guarded") {
            failed.fix = GUARDED;
        }
        return Err(failed);
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("{shown} answered no JSON: {error}").into())
}

/// A failed call, as a finding.
pub fn finding(failed: Failed) -> Finding {
    Finding {
        finding: failed.why,
        fix: failed.fix.to_owned(),
    }
}

/// A failed call that leaves the command nothing to do, as its refusal.
pub fn refused(failed: Failed) -> Answer {
    Answer::refused(vec![Fault {
        code: Refusal::Factorium,
        message: failed.why,
        fix: failed.fix.to_owned(),
    }])
}

/// What factorium says of this host, read on each scan.
#[cfg_attr(test, derive(Default))]
pub struct Host {
    /// Every checkout listed that has an origin, tools and libraries.
    pub checkouts: Vec<Checkout>,
    /// Where each tool's checkout is, by the tool's name.
    pub clones: BTreeMap<String, PathBuf>,
    /// Where each checkout with no program is, by its name.
    pub libraries: BTreeMap<String, PathBuf>,
    /// The owner's control center, its real path ending in `/`: none while
    /// factorium has none set.
    pub control_center: Option<String>,
    /// Every worker it started, the ended ones too, by its worktree's real
    /// path and as factorium writes it, which it does after it is removed.
    workers: HashMap<PathBuf, Worker>,
    /// The real path of the directory every session of its watch runs in.
    watch: PathBuf,
}

/// A worker factorium started: the checkout and the number of its issue, and
/// when its work landed, as `iso` writes it: none while it has not.
#[derive(Clone)]
pub struct Worker {
    pub checkout: String,
    pub number: u64,
    landed: Option<String>,
}

impl Worker {
    /// The issue it works, as it is now.
    pub fn issue(&self) -> Result<Issue, Failed> {
        let number = self.number.to_string();
        let shown = run(&["issue", "show", &self.checkout, &number], None)?;
        let text = |key| shown.get(key).and_then(Value::as_str).unwrap_or("");
        let (title, body) = (text("title").to_owned(), text("body").to_owned());
        Ok(Issue { title, body })
    }
}

impl Host {
    /// The worker in whose worktree `dir`, a real path, is.
    pub fn worker(&self, dir: &str) -> Option<&Worker> {
        let mut up = Path::new(dir).ancestors();
        up.find_map(|dir| self.workers.get(dir))
    }

    /// The worker's worktree `path`, a real path, is in, and the origin of
    /// its checkout, a tool: none when it is in no worktree of a tool's
    /// worker. factorium names a worktree after it is removed, so a path in
    /// one is placed whether or not it is still there.
    pub fn worktree(&self, path: &Path) -> Option<(&Path, &str)> {
        path.ancestors().find_map(|dir| {
            let (worktree, worker) = self.workers.get_key_value(dir)?;
            let tool = (self.checkouts.iter())
                .find(|checkout| checkout.program && checkout.name == worker.checkout)?;
            Some((worktree.as_path(), tool.origin.as_str()))
        })
    }

    /// Whether `path` is `tool`'s `file` in the worktree of a worker of the
    /// tool whose work had not landed at the time `at`.
    pub fn unlanded(&self, path: &str, tool: &str, file: &str, at: &str) -> bool {
        let path = Path::new(path);
        path.ancestors().any(|dir| {
            self.workers.get(dir).is_some_and(|worker| {
                let landed = worker.landed.as_deref();
                let unlanded = landed.is_none_or(|landed| at < landed);
                unlanded && worker.checkout == tool && dir.join(file) == path
            })
        })
    }

    /// Whether a session that ran in `dir`, a real path, is the watch's.
    pub fn is_watch(&self, dir: &str) -> bool {
        Path::new(dir).starts_with(&self.watch)
    }
}

/// What factorium says of this host; why not, when it does not say all of
/// it: an unknown control center is never read as none, nor are unknown
/// workers or an unknown watch.
pub fn host(findings: &mut Vec<Finding>) -> Result<Host, Failed> {
    let (checkouts, clones, libraries) = checkouts(findings)?;
    let (workers, watch) = workers()?;
    Ok(Host {
        checkouts,
        clones,
        libraries,
        control_center: control_center()?,
        workers,
        watch,
    })
}

/// The workers `factorium workers --all` answers, and the watch's directory,
/// which it answers whether or not a watch is running.
fn workers() -> Result<(HashMap<PathBuf, Worker>, PathBuf), Failed> {
    let answer = run(&["workers", "--all"], None)?;
    let rows = answer.get("workers").and_then(Value::as_array);
    let rows =
        rows.ok_or_else(|| String::from("factorium workers --all answered no list of workers"))?;
    let watch = answer.pointer("/watch/dir").and_then(Value::as_str);
    let watch = watch.filter(|dir| !dir.is_empty()).ok_or_else(|| {
        String::from("factorium workers --all answered no directory of the watch")
    })?;
    // Thousands of worktrees are in a few directories: each is asked about once.
    let mut parents: HashMap<&str, PathBuf> = HashMap::new();
    let mut workers = HashMap::new();
    for row in rows {
        let text = |key| row.get(key).and_then(Value::as_str);
        let number = row.get("number").and_then(Value::as_u64);
        let (Some(checkout), Some(number), Some(worktree)) =
            (text("checkout"), number, text("worktree"))
        else {
            continue;
        };
        let (parent, name) = worktree.rsplit_once('/').unwrap_or(("", worktree));
        let parent = parents
            .entry(parent)
            .or_insert_with(|| real(Path::new(parent)));
        // An ended worker's `since` is when it ended.
        let landed = text("status") == Some("ended") && text("why") == Some("landed");
        let since = row.get("since").and_then(Value::as_u64);
        let worker = Worker {
            checkout: checkout.to_owned(),
            number,
            landed: landed.then(|| iso(since.unwrap_or(0) / 1000)),
        };
        workers.insert(PathBuf::from(worktree), worker.clone());
        workers.insert(parent.join(name), worker);
    }
    Ok((workers, real(Path::new(watch))))
}

/// The directory `factorium settings owner_chat_dir` answers as its `value`.
fn control_center() -> Result<Option<String>, Failed> {
    let setting = run(&["settings", "owner_chat_dir"], None)?;
    match setting.get("value") {
        Some(Value::Null) => Ok(None),
        Some(Value::String(dir)) if dir.is_empty() => Ok(None),
        Some(Value::String(dir)) => {
            let dir = real(Path::new(dir));
            let dir = dir.to_string_lossy();
            Ok(Some(format!("{}/", dir.trim_end_matches('/'))))
        }
        _ => Err(Failed::from(String::from(
            "factorium settings owner_chat_dir answered no directory",
        ))),
    }
}

/// Whether the checkout `name`, at `clone`, has a program, so a help: one of
/// its name is on the PATH, or it tracks a `src/main.rs`, whatever the name
/// of what that builds.
fn has_program(name: &str, clone: &Path) -> Result<bool, Finding> {
    let program = format!("{name}{EXE_SUFFIX}");
    let path = env::var_os("PATH").unwrap_or_default();
    if env::split_paths(&path).any(|dir| dir.join(&program).is_file()) {
        return Ok(true);
    }
    let tracked = git(clone, &["ls-files", "src/main.rs", "*/src/main.rs"])?;
    Ok(tracked.is_some_and(|files| !files.is_empty()))
}

/// Where checkouts are, by their names.
type Clones = BTreeMap<String, PathBuf>;

/// The checkouts `factorium checkout list` answers, by their origins, and
/// where each tool among them is, and each other one; why not, when it lists none. What stops
/// one checkout being known is a finding.
fn checkouts(findings: &mut Vec<Finding>) -> Result<(Vec<Checkout>, Clones, Clones), Failed> {
    let listed = run(&["checkout", "list"], None)?;
    let rows = listed
        .as_array()
        .ok_or_else(|| String::from("factorium checkout list answered no list of checkouts"))?;
    let mut checkouts = Vec::new();
    let (mut clones, mut libraries) = (Clones::new(), Clones::new());
    for row in rows {
        let (Some(name), Some(path)) = (
            row.get("name").and_then(|name| name.as_str()),
            row.get("path").and_then(|path| path.as_str()),
        ) else {
            continue;
        };
        let clone = Path::new(path);
        let url = git(clone, &["config", "--get", "remote.origin.url"]);
        let known = url.and_then(|url| Ok((url, has_program(name, clone)?)));
        match known.map(|(url, program)| (url.as_deref().and_then(origin), program)) {
            Err(held) => findings.push(held),
            Ok((None, false)) => {}
            Ok((Some(origin), program)) => {
                checkouts.push(Checkout {
                    name: name.to_owned(),
                    origin,
                    program,
                    gate: gate_steps(clone),
                });
                let kind = if program { &mut clones } else { &mut libraries };
                kind.insert(name.to_owned(), clone.to_owned());
            }
            Ok((None, true)) => findings.push(Finding {
                finding: format!(
                    "checkout {name} at {path} has no origin: its frictions are not found"
                ),
                fix: format!("git -C {path} remote add origin <its URL>"),
            }),
        }
    }
    Ok((checkouts, clones, libraries))
}

/// The friction reports `tool`'s checkout holds, open and closed: each
/// issue whose title begins `friction report <tool>` and whose body names a
/// friction key of `tool` (`report::of_tool`), reports filed per key before
/// among them.
pub fn reports(tool: &str) -> Result<Vec<Report>, Failed> {
    let listed = run(&["issue", "list", tool, "--closed"], None)?;
    let rows = listed
        .as_array()
        .ok_or_else(|| format!("factorium issue list {tool} answered no list of issues"))?;
    let mut reports = Vec::new();
    for row in rows {
        let Some(title) = row.get("title").and_then(Value::as_str) else {
            continue;
        };
        let Some(number) = row.get("number").and_then(Value::as_u64) else {
            continue;
        };
        if !titled(tool, title) {
            continue;
        }
        let shown = run(&["issue", "show", tool, &number.to_string()], None)?;
        let body = shown.get("body").and_then(Value::as_str).unwrap_or("");
        let Some(kind) = of_tool(tool, title, body) else {
            continue;
        };
        reports.push(Report {
            number,
            open: shown.get("status").and_then(Value::as_str) != Some("closed"),
            kind,
        });
    }
    Ok(reports)
}

/// Files a report on `tool`'s checkout: its number.
pub fn file(tool: &str, title: &str, body: &str) -> Result<u64, Failed> {
    let filed = run(
        &["issue", "add", tool, title, "--body-file", "-"],
        Some(body),
    )?;
    filed
        .get("number")
        .and_then(Value::as_u64)
        .ok_or_else(|| format!("factorium issue add {tool} answered no number").into())
}

/// Adds `text` as a comment on issue `number` of `tool`'s checkout.
pub fn comment(tool: &str, number: u64, text: &str) -> Result<(), Failed> {
    run(&["issue", "comment", tool, &number.to_string(), text], None).map(drop)
}
