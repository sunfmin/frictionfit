//! A survey: a session reading many checkouts alike, or a checkout's
//! configuration as data. No help of the tool read could spare it, so it is
//! no friction (ADR 0006).

use crate::shell::{reads, simple_commands};

/// The files and directories of a checkout other tools keep about it, read
/// as data, never to learn the tool: how factorium and its fits run it and
/// what the fits recorded, what agent-cli made it from, and what it installs
/// for the agents that work on it, and git's own configuration of it. The
/// skill it publishes, under `skills/`, is none of them.
pub const CONFIG: [&str; 16] = [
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
    ".git",
    ".gitmodules",
    ".gitattributes",
    ".gitignore",
];

/// Whether `file`, of a checkout that tracks `tracked` and whose gate
/// and cut run `scripts`, is its configuration: one of `CONFIG` or below it,
/// one of those scripts, or a directory with tracked files below it, each of
/// them its configuration.
pub fn is_config(file: &str, scripts: &[String], tracked: &[String]) -> bool {
    let kept = |file: &str| {
        CONFIG
            .iter()
            .any(|kept| file == *kept || is_below(file, kept))
            || scripts.iter().any(|script| script == file)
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

/// Whether `file` is in the directory of `surveyed`, a file (a name with a
/// `.`) the session read in several checkouts: read in one call with it, it
/// is the same survey's. Two at the root are no pair: every repository's
/// README is there.
pub fn beside(file: &str, surveyed: &str) -> bool {
    match (file.rsplit_once('/'), surveyed.rsplit_once('/')) {
        (Some((dir, _)), Some((of, name))) => dir == of && name.contains('.'),
        _ => false,
    }
}

/// The shell commands factorium runs to gate and to cut a checkout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Commands {
    pub gate: Vec<String>,
    pub cut: Vec<String>,
}

/// The commands of a checkout whose `factorium.toml` is `text`: those of
/// `[gate]`, and the `steps` of `[cut]`.
pub fn factorium_commands(text: &str) -> Commands {
    let mut found = Commands::default();
    let mut table = "";
    // Whether the line before left `steps`, an array, open.
    let mut open = false;
    for line in text.lines() {
        let mut value = line.trim();
        if !open {
            if value.starts_with('[') {
                table = value;
                continue;
            }
            let Some((key, assigned)) = value.split_once('=') else {
                continue;
            };
            value = assigned.trim();
            let array = value.starts_with('[');
            let commands = match table {
                // Its arrays name files and resources, no command.
                "[gate]" => !array,
                "[cut]" => key.trim() == "steps",
                _ => false,
            };
            if !commands {
                continue;
            }
            open = array;
        }
        let (commands, closed) = strings(value);
        open &= !closed;
        let of = match table {
            "[gate]" => &mut found.gate,
            _ => &mut found.cut,
        };
        of.extend(commands);
    }
    found
}

/// The steps the shell commands `text` (a command line, or a whole script)
/// run, each a program and its subcommand: a program run without one, or
/// asked for its help, is no step that tells the tool's work.
pub fn steps(text: &str) -> Vec<(String, String)> {
    let mut steps = Vec::new();
    for run in reads(text, "", "").runs {
        if !run.help && !run.sub.is_empty() {
            steps.push((run.name, run.sub));
        }
    }
    steps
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

/// The strings of one line of a TOML value, up to its comment, and whether
/// the line closes the array they are in.
fn strings(line: &str) -> (Vec<String>, bool) {
    let mut strings = Vec::new();
    let mut chars = line.chars();
    while let Some(quote) = chars.next() {
        match quote {
            '#' => break,
            ']' => return (strings, true),
            '"' | '\'' => {
                let mut string = String::new();
                while let Some(c) = chars.next().filter(|c| *c != quote) {
                    // In "…", a backslash keeps the character after it.
                    let escaped = c == '\\' && quote == '"';
                    string.extend(if escaped { chars.next() } else { Some(c) });
                }
                strings.push(string);
            }
            _ => {}
        }
    }
    (strings, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn factorium_s_commands_are_gate_s_and_cut_s_steps() {
        let single_line = "[gate]\nfast = \"./gate.sh\"\nslow = 'FAST=0 scripts/slow.sh --all && cargo test; bash ci/run.sh'\nfast_limit = 600\nregenerated = [\"docs/made.md\"]\n[cut]\nformula = \"me/tap/web\"\nsteps = [\"packaging/release.sh cut $FACTORIUM_VERSION\", 'cut/next.sh']\n[idle]\nsteps = [\"./soak.sh\"]\n";
        let multi_line = "[cut]\nsteps = [ # in order\n  \"git commit -am \\\"Release [$V]\\\" && ./tag.sh\",\n  # \"./old.sh\",\n  'cut/install'\n]\nformula = \"me/tap/web\"\n[idle]\ntasks = \"./idle.sh\"\n";
        for (case, text, expected) in [
            (
                "single-line",
                single_line,
                Commands {
                    gate: vec![
                        "./gate.sh".into(),
                        "FAST=0 scripts/slow.sh --all && cargo test; bash ci/run.sh".into(),
                    ],
                    cut: vec![
                        "packaging/release.sh cut $FACTORIUM_VERSION".into(),
                        "cut/next.sh".into(),
                    ],
                },
            ),
            (
                "multi-line cut steps",
                multi_line,
                Commands {
                    gate: vec![],
                    cut: vec![
                        "git commit -am \"Release [$V]\" && ./tag.sh".into(),
                        "cut/install".into(),
                    ],
                },
            ),
        ] {
            assert_eq!(factorium_commands(text), expected, "{case}");
        }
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
    fn configuration_is_the_fits_files_the_agent_setup_and_the_scripts_factorium_runs() {
        let scripts = vec![String::from("scripts/slow.sh")];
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
            ".gitmodules",
            ".gitattributes",
            ".git/config",
        ] {
            assert!(is_config(file, &scripts, &[]), "{file}");
        }
        for file in [
            "src/gate.sh",
            "packaging/release.sh",
            "README.md",
            "skills/slimfit/SKILL.md",
            ".claude/skills-old/SKILL.md",
            ".claude/settings.json",
            ".github/workflows/gate.yml",
            "src/.gitmodules",
        ] {
            assert!(!is_config(file, &scripts, &[]), "{file}");
        }
    }
}
