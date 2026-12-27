//! Where a path out of a session record is: its real path, and the
//! repository it is in. A record names any directory of the host, one that
//! answers nobody among them (a folder macOS asks the user about, a share
//! whose server is gone), so nothing here waits past `bound` for one
//! (ADR 0004).

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use frictionfit_core::origin::origin;
use frictionfit_core::record::Place;
use frictionfit_core::{BINARY, Finding};

use crate::host::Host;

/// How long a directory may take to answer: git answers in milliseconds, so
/// past it, it is held. `BOUND` seconds, those of `FRICTIONFIT_BOUND` (a
/// whole number above 0) on a host too loaded for that.
fn bound() -> Duration {
    let set = std::env::var("FRICTIONFIT_BOUND").ok();
    let secs = set
        .and_then(|secs| secs.parse().ok())
        .filter(|&secs| secs > 0);
    Duration::from_secs(secs.unwrap_or(BOUND))
}

/// The seconds of `bound` unless the environment sets them.
const BOUND: u64 = 5;

/// How long a killed git may take to end: one held in the kernel may not.
const KILLED: Duration = Duration::from_secs(1);

/// The folders of a home macOS guards, opening one a prompt to the user or a
/// refusal: those of the user's files, of cloud storage, and of other apps'
/// data. None elsewhere.
const GUARDED: &[&str] = if cfg!(target_os = "macos") {
    &[
        "Desktop",
        "Documents",
        "Downloads",
        ".Trash",
        "Library/CloudStorage",
        "Library/Containers",
        "Library/Group Containers",
        "Library/Mobile Documents",
    ]
} else {
    &[]
};

/// A path as found: the real path of its nearest directory that exists, and
/// the rest of it, as written.
type Located = (PathBuf, PathBuf);

/// The places of one scan's paths, each path and directory asked about once;
/// one that does not answer is a finding, and in no repository.
pub(crate) struct Places<'a> {
    findings: &'a mut Vec<Finding>,
    /// Matches removed worktrees from historical records.
    host: &'a Host,
    /// The guarded folders, and the clones in them git is still asked about.
    guarded: Vec<PathBuf>,
    clones: Vec<PathBuf>,
    located: HashMap<PathBuf, Option<Located>>,
    /// The paths whose file system did not answer: nor does any below.
    held: Vec<PathBuf>,
    /// The root and origin of the repository each directory is in.
    repos: HashMap<PathBuf, Option<(PathBuf, String)>>,
}

impl<'a> Places<'a> {
    /// No path asked about yet, for the user whose home is `home`, on
    /// `host`.
    pub fn new(home: &Path, host: &'a Host, findings: &'a mut Vec<Finding>) -> Places<'a> {
        let home = real(home);
        Places {
            findings,
            host,
            guarded: GUARDED.iter().map(|folder| home.join(folder)).collect(),
            clones: host.clones.values().map(|clone| real(clone)).collect(),
            located: HashMap::new(),
            held: Vec::new(),
            repos: HashMap::new(),
        }
    }

    /// Accept only a historical worker root for one of our checkouts.
    pub fn historical(&self, path: &str) -> bool {
        let path = Path::new(path);
        path.is_absolute()
            && self
                .host
                .worktree(path)
                .is_some_and(|(root, _)| root == path)
    }

    /// The place of each of `paths` that is in a repository with an origin.
    pub fn of(&mut self, paths: &[String]) -> BTreeMap<String, Place> {
        let mut places = BTreeMap::new();
        for path in paths {
            if let Some(place) = self.place(Path::new(path)) {
                places.insert(path.clone(), place);
            }
        }
        places
    }

    /// The real path of `cwd`, a directory a session ran in.
    pub fn real(&mut self, cwd: &str) -> String {
        let cwd = Path::new(cwd);
        let real = joined(self.locate(cwd), cwd);
        real.to_string_lossy().into_owned()
    }

    /// Where `path` is: in the worktree of a tool's worker, there or
    /// removed, else in the repository of its nearest directory that exists;
    /// its file the rest of it.
    fn place(&mut self, path: &Path) -> Option<Place> {
        let (dir, rest) = self.locate(path)?;
        let path = dir.join(&rest);
        let (root, origin) = match self.host.worktree(&path) {
            Some((root, checkout)) => (root.to_owned(), checkout.origin.clone()),
            None => self.repo(&dir)?,
        };
        let file = path.strip_prefix(&root).ok()?;
        let file = match file.to_str()? {
            "" => ".",
            file => file,
        };
        Some(Place {
            origin,
            file: file.to_owned(),
        })
    }

    /// `path` as found: none when nothing of it is, or it is held.
    fn locate(&mut self, path: &Path) -> Option<Located> {
        let located = self.located.entry(path.to_owned());
        let find = || {
            if self.held.iter().any(|held| path.starts_with(held)) {
                return None;
            }
            locate(path).unwrap_or_else(|held| {
                let look = format!("ls -ld '{}'", held.display());
                self.findings
                    .push(unanswered("the file system", &held, &look));
                self.held.push(held);
                None
            })
        };
        located.or_insert_with(find).clone()
    }

    /// The root and origin of the repository `dir`, a real path, is in.
    fn repo(&mut self, dir: &Path) -> Option<(PathBuf, String)> {
        let repo = self.repos.entry(dir.to_owned());
        let find = || {
            let below = |folders: &[PathBuf]| folders.iter().any(|folder| dir.starts_with(folder));
            if below(&self.guarded) && !below(&self.clones) {
                return None;
            }
            ask(dir).unwrap_or_else(|held| {
                self.findings.push(held);
                None
            })
        };
        repo.or_insert_with(find).clone()
    }
}

/// The root and repository identity (normalized origin URL, or real root
/// path when it has no origin) git answers for `dir`; the finding, when it
/// is held.
fn ask(dir: &Path) -> Result<Option<(PathBuf, String)>, Finding> {
    let Some(root) = git(dir, &["rev-parse", "--show-toplevel"])? else {
        return Ok(None);
    };
    let root = real(Path::new(&root));
    let url = git(dir, &["config", "--get", "remote.origin.url"])?;
    let id = url
        .and_then(|url| origin(&url))
        .unwrap_or_else(|| root.to_string_lossy().into_owned());
    Ok(Some((root, id)))
}

/// What `git -C dir args` prints, trimmed: none when it fails; the finding,
/// when it does not answer within `bound`, git ended.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<Option<String>, Finding> {
    let answer = answered(dir, args)?;
    Ok(answer.and_then(|(code, out)| (code == Some(0)).then_some(out)))
}

/// Those of `files`, paths in the repository at `clone`, it ignores; the
/// finding, when git is held. A tracked file is never ignored. A non-root
/// path absent on disk in `clone` is also checked in directory form
/// (`<file>/`), so trailing-slash rules (`target/`) still match after build
/// output is removed, while existing regular files and tracked files never
/// match them.
pub(crate) fn ignored(clone: &Path, files: &[&str]) -> Result<BTreeSet<String>, Finding> {
    let mut found = check_ignore(clone, files)?;
    let dirs: Vec<String> = files
        .iter()
        .filter(|&&file| {
            !file.is_empty()
                && file != "."
                && !file.ends_with('/')
                && !found.contains(file)
                && clone.join(file).symlink_metadata().is_err()
        })
        .map(|file| format!("{file}/"))
        .collect();
    let dir_refs: Vec<&str> = dirs.iter().map(String::as_str).collect();
    let dir_ignored = check_ignore(clone, &dir_refs)?;
    if !dir_ignored.is_empty() {
        let matched: Vec<&str> = dir_ignored
            .iter()
            .filter_map(|path| path.strip_suffix('/'))
            .collect();
        let tracked: BTreeSet<String> = tracked(clone, &matched)?.into_iter().collect();
        for file in matched {
            if !tracked.contains(file) {
                found.insert(file.to_owned());
            }
        }
    }
    Ok(found)
}

/// What `git check-ignore` answers for `files` in `clone`, bisecting when
/// one path git refuses (past a symbolic link) fails the batch with 128.
fn check_ignore(clone: &Path, files: &[&str]) -> Result<BTreeSet<String>, Finding> {
    if files.is_empty() {
        return Ok(BTreeSet::new());
    }
    let asked = ["-c", "core.quotePath=false", "check-ignore", "--"];
    match answered(clone, &[&asked, files].concat())? {
        Some((Some(0), out)) => Ok(out.lines().map(str::to_owned).collect()),
        // One path git refuses (past a symbolic link) fails them all: each
        // half is asked about alone.
        Some((Some(128), _)) if files.len() > 1 => {
            let (one, other) = files.split_at(files.len() / 2);
            let mut both = check_ignore(clone, one)?;
            both.extend(check_ignore(clone, other)?);
            Ok(both)
        }
        _ => Ok(BTreeSet::new()),
    }
}

/// The files the repository at `clone` tracks among `files` and below those
/// that are directories; the finding, when git is held.
pub(crate) fn tracked(clone: &Path, files: &[&str]) -> Result<Vec<String>, Finding> {
    let asked = ["--literal-pathspecs", "ls-files", "-z", "--"];
    let files = git(clone, &[&asked, files].concat())?.unwrap_or_default();
    let files = files.split('\0').filter(|file| !file.is_empty());
    Ok(files.map(str::to_owned).collect())
}

/// Whether the repository at `clone` tracks a file named `name`, at its
/// root or below a directory; the finding, when git is held.
pub(crate) fn tracks_name(clone: &Path, name: &str) -> Result<bool, Finding> {
    // Glob magic, each of its special characters escaped in the name.
    let mut escaped = String::new();
    for c in name.chars() {
        if matches!(c, '*' | '?' | '[' | ']' | '\\') {
            escaped.push('\\');
        }
        escaped.push(c);
    }
    let anywhere = format!(":(glob)**/{escaped}");
    let files = git(clone, &["ls-files", "-z", "--", &anywhere])?;
    Ok(files.is_some_and(|files| !files.is_empty()))
}

/// Whether `path` is a directory: not one when its file system is held.
pub(crate) fn is_dir(path: &Path) -> bool {
    matches!(locate(path), Ok(Some((_, rest))) if rest.as_os_str().is_empty())
}

/// How `git -C dir args` exited and what it printed, trimmed: none when it
/// does not run; the finding, when it is held, as `git` says.
fn answered(dir: &Path, args: &[&str]) -> Result<Option<(Option<i32>, String)>, Finding> {
    let bound = bound();
    let until = Instant::now() + bound;
    // `-C`, not this process's `current_dir`: only git enters `dir`.
    let spawned = Command::new("git")
        .arg("-C")
        .arg(dir)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn();
    let Ok(mut child) = spawned else {
        return Ok(None);
    };
    let (said, heard) = mpsc::channel();
    let mut stdout = child.stdout.take().expect("stdout is piped");
    thread::spawn(move || {
        let mut out = Vec::new();
        let read = stdout.read_to_end(&mut out);
        let _ = said.send(read.ok().map(|_| out));
    });
    let out = heard.recv_timeout(bound);
    if let (Ok(out), Some(status)) = (out, ended(&mut child, until)) {
        let out = out.and_then(|out| String::from_utf8(out).ok());
        return Ok(out.map(|out| (status.code(), out.trim().to_owned())));
    }
    let _ = child.kill();
    ended(&mut child, Instant::now() + KILLED);
    // Its first words: never every file asked about.
    let args = args[..args.len().min(3)].join(" ");
    let look = format!("git -C '{}' {args}", dir.display());
    Err(unanswered("git", dir, &look))
}

/// How `child` ended, reaped: none when it has not by `until`.
fn ended(child: &mut Child, until: Instant) -> Option<ExitStatus> {
    loop {
        match child.try_wait() {
            Ok(None) if Instant::now() < until => thread::sleep(Duration::from_millis(1)),
            ended => return ended.ok().flatten(),
        }
    }
}

/// `path` by its real path: its nearest directory that exists, symbolic
/// links followed, then the rest as written; as written whole when its file
/// system does not answer.
pub(crate) fn real(path: &Path) -> PathBuf {
    joined(locate(path).ok().flatten(), path)
}

/// `located` as one path: `path`, as written, when there is none.
fn joined(located: Option<Located>, path: &Path) -> PathBuf {
    match located {
        Some((mut dir, rest)) => {
            dir.extend(&rest);
            dir
        }
        None => path.to_owned(),
    }
}

/// `path` as found, none when nothing of it is; the first path on the way
/// down to it whose file system does not answer within `bound`. No call can
/// be taken back from the kernel, so a thread makes them, left behind when
/// held.
fn locate(path: &Path) -> Result<Option<Located>, PathBuf> {
    let (said, heard) = mpsc::channel();
    let asked = Arc::new(Mutex::new(path.to_owned()));
    let (asking, path) = (Arc::clone(&asked), path.to_owned());
    thread::spawn(move || {
        let mut nearest = None;
        let mut down: Vec<&Path> = path.ancestors().collect();
        down.reverse();
        for above in down {
            above.clone_into(&mut asking.lock().unwrap_or_else(PoisonError::into_inner));
            match above.metadata() {
                Ok(found) if found.is_dir() => nearest = Some(above),
                _ => break,
            }
        }
        let _ = said.send(nearest.and_then(|dir| {
            let rest = path.strip_prefix(dir).ok()?.to_owned();
            Some((dir.canonicalize().ok()?, rest))
        }));
    });
    heard.recv_timeout(bound()).map_err(|_| {
        let asked = asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.clone()
    })
}

/// `who` not answering at `dir`, as a finding; the command `look` shows it.
fn unanswered(who: &str, dir: &Path, look: &str) -> Finding {
    let (dir, bound) = (dir.display(), bound().as_secs());
    Finding {
        finding: format!(
            "{who} did not answer within {bound} s at {dir}: taken as in no repository, its frictions are not found"
        ),
        fix: format!(
            "see what holds `{look}`; once it answers, `{BINARY} doctor --since <date>` scans back"
        ),
    }
}
