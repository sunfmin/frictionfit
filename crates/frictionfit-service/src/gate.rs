//! Follow the checkout's gate and release scripts without executing them.

use std::path::Path;

use frictionfit_core::survey::{runs, steps};

/// A read of a gate or release script is a read of configuration.
pub(crate) fn configuration_scripts(clone: &Path) -> Vec<String> {
    scripts(clone, &["gate.sh", "packaging/release.sh"], |_| {})
}

/// A program first used as a step of the checkout's gate was prescribed.
pub(crate) fn gate_steps(clone: &Path) -> Vec<(String, String)> {
    let mut found = Vec::new();
    scripts(clone, &["gate.sh"], |text| found.extend(steps(text)));
    found
}

/// Follow local scripts once, including scripts sourced by other steps.
fn scripts(clone: &Path, roots: &[&str], mut visit: impl FnMut(&str)) -> Vec<String> {
    let mut scripts: Vec<_> = roots.iter().map(|root| root.to_string()).collect();
    let mut next = 0;
    while let Some(script) = scripts.get(next) {
        next += 1;
        let Ok(text) = std::fs::read_to_string(clone.join(script)) else {
            continue;
        };
        visit(&text);
        for run in runs(&text) {
            if !scripts.contains(&run)
                && !run.split('/').any(|part| part == "..")
                && clone.join(&run).is_file()
            {
                scripts.push(run);
            }
        }
    }
    scripts
}
