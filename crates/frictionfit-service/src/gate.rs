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
    let scripts = scripts(clone, &gate).into_iter();
    scripts.map(|(script, _)| script).collect()
}

/// The steps of the gate of the checkout at `clone`, each a program and its
/// subcommand: those of its factorium.toml's `[gate]` commands, and of every
/// script of the checkout they run, as `factorium_run` follows them.
pub(crate) fn gate_steps(clone: &Path) -> Vec<(String, String)> {
    let Commands { gate, .. } = commands(clone);
    let scripts = scripts(clone, &gate).into_iter();
    let texts = scripts.filter_map(|(_, text)| text);
    gate.into_iter()
        .chain(texts)
        .flat_map(|text| steps(&text))
        .collect()
}

/// The commands the factorium.toml at `clone` holds.
fn commands(clone: &Path) -> Commands {
    let text = std::fs::read_to_string(clone.join("factorium.toml"));
    text.as_deref().map(factorium_commands).unwrap_or_default()
}

/// The scripts `commands` run in `clone`, each with its text (none for one
/// that does not read), and each file of the checkout one of them runs.
fn scripts(clone: &Path, commands: &[String]) -> Vec<(String, Option<String>)> {
    let read = |script: String| {
        let text = std::fs::read_to_string(clone.join(&script)).ok();
        (script, text)
    };
    let named = commands.iter().flat_map(|command| runs(command));
    let mut scripts: Vec<_> = named.map(read).collect();
    let mut next = 0;
    while let Some((_, text)) = scripts.get(next) {
        next += 1;
        for run in text.as_deref().map(runs).unwrap_or_default() {
            if clone.join(&run).is_file() && !scripts.iter().any(|(script, _)| *script == run) {
                scripts.push(read(run));
            }
        }
    }
    scripts
}
