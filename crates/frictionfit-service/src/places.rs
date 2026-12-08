//! Where a path out of a session record is: its real path, and the
//! repository it is in. A record names any directory of the host, one that
//! answers nobody among them (a folder macOS asks the user about, a share
//! whose server is gone), so nothing here waits past `BOUND` for one
//! (ADR 0004).

use std::collections::{BTreeMap, HashMap};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::thread;
use std::time::{Duration, Instant};

use frictionfit_core::origin::origin;
use frictionfit_core::record::Place;
use frictionfit_core::{BINARY, Finding};

/// How long a directory may take to answer: git answers in milliseconds, so
/// past it, it is held.
const BOUND: Duration = Duration::from_secs(5);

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
    /// No path asked about yet, for the user whose home is `home`, on the
    /// host whose factorium lists `clones`.
    pub fn new(home: &Path, clones: &[PathBuf], findings: &'a mut Vec<Finding>) -> Places<'a> {
        let home = real(home);
        Places {
            findings,
            guarded: GUARDED.iter().map(|folder| home.join(folder)).collect(),
            clones: clones.iter().map(|clone| real(clone)).collect(),
            located: HashMap::new(),
            held: Vec::new(),
            repos: HashMap::new(),
        }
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

    /// Where `path` is: in the repository of its nearest directory that
    /// exists, its file the rest of it.
    fn place(&mut self, path: &Path) -> Option<Place> {
        let (dir, rest) = self.locate(path)?;
        let (root, origin) = self.repo(&dir)?;
        let mut file = dir.strip_prefix(&root).ok()?.to_owned();
        file.extend(&rest);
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
        if let Some(located) = self.located.get(path) {
            return located.clone();
        }
        let located = if self.held.iter().any(|held| path.starts_with(held)) {
            None
        } else {
            locate(path).unwrap_or_else(|held| {
                let look = format!("ls -ld '{}'", held.display());
                self.findings
                    .push(unanswered("the file system", &held, &look));
                self.held.push(held);
                None
            })
        };
        self.located.insert(path.to_owned(), located.clone());
        located
    }

    /// The root and origin of the repository `dir`, a real path, is in.
    fn repo(&mut self, dir: &Path) -> Option<(PathBuf, String)> {
        if let Some(repo) = self.repos.get(dir) {
            return repo.clone();
        }
        let below = |folders: &[PathBuf]| folders.iter().any(|folder| dir.starts_with(folder));
        let repo = if below(&self.guarded) && !below(&self.clones) {
            None
        } else {
            ask(dir).unwrap_or_else(|held| {
                self.findings.push(held);
                None
            })
        };
        self.repos.insert(dir.to_owned(), repo.clone());
        repo
    }
}

/// The root and origin git answers for `dir`; the finding, when it is held.
fn ask(dir: &Path) -> Result<Option<(PathBuf, String)>, Finding> {
    let Some(root) = git(dir, &["rev-parse", "--show-toplevel"])? else {
        return Ok(None);
    };
    let url = git(dir, &["config", "--get", "remote.origin.url"])?;
    Ok(url
        .and_then(|url| origin(&url))
        .map(|origin| (real(Path::new(&root)), origin)))
}

/// What `git -C dir args` prints, trimmed: none when it fails; the finding,
/// when it does not answer within `BOUND`, git ended.
pub(crate) fn git(dir: &Path, args: &[&str]) -> Result<Option<String>, Finding> {
    let until = Instant::now() + BOUND;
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
    let stdout = child.stdout.take();
    thread::spawn(move || {
        let mut out = Vec::new();
        let read = stdout.map(|mut stdout| stdout.read_to_end(&mut out));
        let _ = said.send(read.and_then(|read| read.ok()).map(|_| out));
    });
    let out = heard.recv_timeout(BOUND);
    if let (Ok(out), Some(status)) = (out, ended(&mut child, until)) {
        let out = out.filter(|_| status.success());
        let out = out.and_then(|out| String::from_utf8(out).ok());
        return Ok(out.map(|out| out.trim().to_owned()));
    }
    let _ = child.kill();
    ended(&mut child, Instant::now() + KILLED);
    let look = format!("git -C '{}' {}", dir.display(), args.join(" "));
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
/// down to it whose file system does not answer within `BOUND`. No call can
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
    heard.recv_timeout(BOUND).map_err(|_| {
        let asked = asked.lock().unwrap_or_else(PoisonError::into_inner);
        asked.clone()
    })
}

/// `who` not answering at `dir`, as a finding; the command `look` shows it.
fn unanswered(who: &str, dir: &Path, look: &str) -> Finding {
    let (dir, bound) = (dir.display(), BOUND.as_secs());
    Finding {
        finding: format!(
            "{who} did not answer within {bound} s at {dir}: taken as in no repository, its frictions are not found"
        ),
        fix: format!(
            "see what holds `{look}`; once it answers, `{BINARY} doctor --since <date>` scans back"
        ),
    }
}
