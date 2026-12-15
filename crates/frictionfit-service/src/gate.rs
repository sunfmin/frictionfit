//! What factorium runs to gate and to cut a checkout, read from its clone:
//! its `factorium.toml` and the scripts its commands run.

use std::path::Path;

use frictionfit_core::survey::{Commands, factorium_commands, runs, steps};

/// The scripts the gate and the cut of the checkout at `clone` run: those
/// its factorium.toml names, and each file of the checkout one of those
/// scripts runs, and so on; none when it has no factorium.toml.
pub(crate) fn factorium_run(clone: &Path) -> Vec<String> {
    let Commands { mut gate, cut } = commands(clone);
    gate.extend(cut);
    scripts(clone, &gate, |_| {})
}

/// The steps of the gate of the checkout at `clone`, each a program and its
/// subcommand: those of its factorium.toml's `[gate]` commands, and of every
/// script of the checkout they run, as `factorium_run` follows them.
pub(crate) fn gate_steps(clone: &Path) -> Vec<(String, String)> {
    let Commands { gate, .. } = commands(clone);
    let mut found: Vec<_> = gate.iter().flat_map(|command| steps(command)).collect();
    scripts(clone, &gate, |text| found.extend(steps(text)));
    found
}

/// The commands the factorium.toml at `clone` holds.
fn commands(clone: &Path) -> Commands {
    let text = std::fs::read_to_string(clone.join("factorium.toml"));
    text.as_deref().map(factorium_commands).unwrap_or_default()
}

/// The scripts `commands` run in `clone`, and each file of the checkout one
/// of them runs, and so on; `visit` is given the text of each that reads.
fn scripts(clone: &Path, commands: &[String], mut visit: impl FnMut(&str)) -> Vec<String> {
    let mut scripts: Vec<String> = commands.iter().flat_map(|command| runs(command)).collect();
    let mut next = 0;
    while let Some(script) = scripts.get(next) {
        next += 1;
        let Ok(text) = std::fs::read_to_string(clone.join(script)) else {
            continue;
        };
        visit(&text);
        for run in runs(&text) {
            if clone.join(&run).is_file() && !scripts.contains(&run) {
                scripts.push(run);
            }
        }
    }
    scripts
}
