//! A survey: a session reading many checkouts alike, or a checkout's
//! configuration as data. No help of the tool read could spare it, so it is
//! no friction (ADR 0006).

use crate::shell::simple_commands;

/// The files and directories of a checkout other tools keep about it, read
/// as data, never to learn the tool: how factorium and its fits run it and
/// what the fits recorded, what agent-cli made it from, and what it installs
/// for the agents that work on it. The skill it publishes, under `skills/`,
/// is none of them.
pub const CONFIG: [&str; 12] = [
    "factorium.toml",
    "truefit.toml",
    "slimfit.toml",
    "docfit.toml",
    "gate.sh",
    ".truefit",
    ".slimfit",
    ".docfit",
    "agent-cli.toml",
    "rolesmith.toml",
    ".claude/skills",
    ".agents/skills",
];

/// Whether `file`, of a checkout that tracks `tracked` and whose gate runs
/// the scripts `gates`, is its configuration: one of `CONFIG` or below it,
/// one of those scripts, or a directory with tracked files below it, each of
/// them its configuration.
pub fn is_config(file: &str, gates: &[String], tracked: &[String]) -> bool {
    let kept = |file: &str| {
        CONFIG
            .iter()
            .any(|kept| file == *kept || is_below(file, kept))
            || gates.iter().any(|gate| gate == file)
    };
    let below = |one: &str| is_below(one, file);
    kept(file)
        || (tracked.iter().any(|one| below(one))
            && !tracked.iter().any(|one| below(one) && !kept(one)))
}

/// Whether the path `file` is below the directory `dir`.
fn is_below(file: &str, dir: &str) -> bool {
    file.strip_prefix(dir)
        .is_some_and(|below| below.starts_with('/'))
}

/// The scripts the commands of `[gate]` in the `factorium.toml` `text`
/// run, as `runs` reads each command, a script run twice named twice.
pub fn gate_scripts(text: &str) -> Vec<String> {
    let mut scripts = Vec::new();
    let mut in_gate = false;
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_gate = line == "[gate]";
            continue;
        }
        if in_gate && let Some(command) = quoted(line) {
            scripts.extend(runs(command));
        }
    }
    scripts
}

/// The scripts of the repository the shell commands `text` (a command
/// line, or a whole script) run, as paths in it: each command's program
/// written as a relative path (`./gate.sh`, `models/margin.sh`), the
/// script a shell is given (`bash gate.sh`, `sh -n release.sh`), or the
/// script it sources (`. scripts/moon-path`, `source env.sh`). A path
/// from `/` or through a variable is none of the repository's.
pub fn runs(text: &str) -> Vec<String> {
    let mut scripts = Vec::new();
    for simple in simple_commands(text) {
        let mut words = simple.words.iter().filter(|word| !word.contains('='));
        let script = match words.next() {
            Some(shell) if matches!(shell.as_str(), "sh" | "bash" | "zsh" | "." | "source") => {
                // Its first word that is no flag (`sh -n release.sh`).
                let mut script = words.next();
                while script.is_some_and(|word| word.starts_with('-')) {
                    script = words.next();
                }
                script
            }
            program => program.filter(|program| program.contains('/')),
        };
        if let Some(script) = script.map(|script| script.trim_start_matches("./"))
            && !script.is_empty()
            && !script.starts_with('/')
            && !script.contains('$')
        {
            scripts.push(script.to_owned());
        }
    }
    scripts
}

/// The string `key = "value"` assigns, between its first quote and its
/// last.
fn quoted(line: &str) -> Option<&str> {
    let (_, value) = line.split_once('=')?;
    let value = value.trim();
    let quote = value.chars().next().filter(|c| *c == '"' || *c == '\'')?;
    value.strip_prefix(quote)?.strip_suffix(quote)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gate_scripts_are_the_programs_of_gate_s_commands_written_as_paths() {
        let text = "[gate]\nfast = \"./gate.sh\"\nslow = 'FAST=0 scripts/slow.sh --all && cargo test; bash ci/run.sh'\nfast_limit = 600\n[cut]\nsteps = [\"packaging/release.sh cut\"]\n";
        assert_eq!(
            gate_scripts(text),
            ["gate.sh", "scripts/slow.sh", "ci/run.sh"]
        );
        assert_eq!(
            gate_scripts("[idle]\ntasks = \"./gate.sh\"\n"),
            Vec::<String>::new()
        );
    }

    #[test]
    fn a_script_runs_the_relative_paths_it_calls_gives_a_shell_or_sources() {
        let script = "#!/bin/sh\n# (./slow.sh) runs the rest.\nset -eu\ncd \"$(dirname \"$0\")\"\n./checks.sh\nsh -n packaging/release.sh\nmodels/margin.sh --names\nV=$(./verify.sh --toolchain)\n/usr/bin/env true; $HOME/x.sh; cat models/margin.json\n";
        assert_eq!(
            runs(script),
            [
                "checks.sh",
                "packaging/release.sh",
                "models/margin.sh",
                "verify.sh"
            ],
            "programs and shell commands"
        );
        assert_eq!(
            runs(". scripts/moon-path\nsource ./env.sh; . \"$HOME/.cargo/env\"\n"),
            ["scripts/moon-path", "env.sh"],
            "sourced scripts"
        );
    }

    #[test]
    fn configuration_is_the_fits_files_the_agent_setup_and_the_gate_s_scripts() {
        let gates = vec![String::from("scripts/slow.sh")];
        for file in [
            "factorium.toml",
            "docfit.toml",
            "gate.sh",
            "scripts/slow.sh",
            "agent-cli.toml",
            "rolesmith.toml",
            ".claude/skills",
            ".agents/skills/tdd/SKILL.md",
            ".slimfit/baseline.json",
            ".truefit",
            ".docfit/baseline.json",
        ] {
            assert!(is_config(file, &gates, &[]), "{file}");
        }
        for file in [
            "src/gate.sh",
            "packaging/release.sh",
            "README.md",
            "skills/slimfit/SKILL.md",
            ".claude/skills-old/SKILL.md",
            ".claude/settings.json",
        ] {
            assert!(!is_config(file, &gates, &[]), "{file}");
        }
    }
}
