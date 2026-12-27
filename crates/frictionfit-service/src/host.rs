//! The checkouts available to this scan. Discovery reads Git directly.
//! No worker, tracker or director needs to be running.

use std::collections::BTreeMap;
use std::env::{self, consts::EXE_SUFFIX};
use std::path::{Path, PathBuf};

use frictionfit_core::Finding;
use frictionfit_core::origin::origin;
use frictionfit_core::record::Checkout;

use crate::gate::gate_steps;
use crate::places::{git, real};

/// A single scan's snapshot, indexed by origin for reads and name for reports.
#[derive(Default)]
pub struct Host {
    /// Every checkout listed that has an origin, tools and libraries.
    pub checkouts: Vec<Checkout>,
    /// Where each tool's checkout is, by the tool's name.
    pub clones: BTreeMap<String, PathBuf>,
    /// Where each checkout with no program is, by its name.
    pub libraries: BTreeMap<String, PathBuf>,
    /// Its real path ending in `/`, when configured.
    pub control_center: Option<String>,
}

impl Host {
    pub fn discover(root: Option<&Path>, findings: &mut Vec<Finding>) -> Result<Self, Finding> {
        let fix = "give --root <dir> or set FRICTIONFIT_ROOT to the parent of your git checkouts";
        let root = root
            .map(Path::to_owned)
            .or_else(|| env::var_os("FRICTIONFIT_ROOT").map(PathBuf::from))
            .or_else(|| crate::home().map(|home| home.join("Developments")))
            .ok_or_else(|| Finding {
                finding: "no checkout root and HOME is unset".into(),
                fix: fix.into(),
            })?;
        let root = root.canonicalize().map_err(|error| Finding {
            finding: format!("cannot open checkout root {}: {error}", root.display()),
            fix: fix.into(),
        })?;
        let mut host = Host::default();
        if let Some(dir) = env::var_os("FRICTIONFIT_CONTROL_CENTER").filter(|dir| !dir.is_empty()) {
            let dir = Path::new(&dir);
            if !dir.is_dir() {
                return Err(Finding {
                    finding: format!("control center {} is not a directory", dir.display()),
                    fix: "set FRICTIONFIT_CONTROL_CENTER to its directory or unset it".into(),
                });
            }
            let dir = real(dir);
            host.control_center = Some(format!("{}/", dir.to_string_lossy().trim_end_matches('/')));
        }
        // Stop at each checkout. Skip hidden directories and never follow
        // directory symlinks into other trees or back to an ancestor.
        let mut dirs = vec![root];
        while let Some(dir) = dirs.pop() {
            let failure = |error| Finding {
                finding: format!("cannot list checkouts in {}: {error}", dir.display()),
                fix: fix.into(),
            };
            let entries = std::fs::read_dir(&dir).map_err(failure)?;
            let mut paths = Vec::new();
            for entry in entries {
                let entry = entry.map_err(failure)?;
                if entry.file_type().map_err(failure)?.is_dir()
                    && !entry.file_name().to_string_lossy().starts_with('.')
                {
                    paths.push(entry.path());
                }
            }
            paths.sort();
            for path in paths {
                if path.join(".git").exists() {
                    if let Err(finding) = host.add(&path) {
                        findings.push(finding);
                    }
                } else {
                    dirs.push(path);
                }
            }
        }
        Ok(host)
    }

    fn add(&mut self, clone: &Path) -> Result<(), Finding> {
        let name = clone.file_name().unwrap_or_default().to_string_lossy();
        let url = git(clone, &["config", "--get", "remote.origin.url"])?;
        let program = has_program(&name, clone)?;
        let Some(origin) = url.as_deref().and_then(origin) else {
            if !program {
                return Ok(());
            }
            let path = clone.display();
            return Err(Finding {
                finding: format!(
                    "checkout {name} at {path} has no origin: its frictions are not found"
                ),
                fix: format!("git -C {path} remote add origin <its URL>"),
            });
        };
        if let Some(previous) = self.directory(&name) {
            return Err(Finding {
                finding: format!(
                    "{} and {} share checkout name {name}",
                    previous.display(),
                    clone.display()
                ),
                fix: "give --root a directory with distinct checkout names".into(),
            });
        }
        self.checkouts.push(Checkout {
            name: name.to_string(),
            origin,
            program,
            gate: gate_steps(clone),
        });
        let paths = if program {
            &mut self.clones
        } else {
            &mut self.libraries
        };
        paths.insert(name.into_owned(), clone.to_owned());
        Ok(())
    }

    pub fn directory(&self, name: &str) -> Option<&PathBuf> {
        self.clones.get(name).or_else(|| self.libraries.get(name))
    }

    /// Historical worker directories may have disappeared by scan time.
    /// Match complete path components and both numeric suffixes.
    pub fn worktree<'a>(&self, path: &'a Path) -> Option<(&'a Path, &Checkout)> {
        path.ancestors().find_map(|root| {
            let group = root.parent()?;
            let base = group.parent()?;
            if !base.ends_with("orca/workspaces") && !base.ends_with("factorium-rex/worktrees") {
                return None;
            }
            let name = group.file_name()?.to_str()?;
            let suffix = root
                .file_name()?
                .to_str()?
                .strip_prefix(name)?
                .strip_prefix('-')?;
            let (number, attempt) = suffix.split_once('-')?;
            number.parse::<u64>().ok()?;
            attempt.parse::<u64>().ok()?;
            let checkout = self.checkouts.iter().find(|c| c.name == name)?;
            Some((root, checkout))
        })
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
