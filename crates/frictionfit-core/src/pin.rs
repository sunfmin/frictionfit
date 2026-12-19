//! A pin: a file at a checkout's root that names a tool and holds the
//! commit of it the checkout is held to, its reference. A worker reading the
//! tool at that commit compares with it or ports it, which no help of the
//! tool could carry (ADR 0014).

/// Whether `file`, a name at a checkout's root, names `tool` between its
/// separators: `.bizkernel-rev` names bizkernel, not bizkernel-moonbit.
pub fn names_tool(file: &str, tool: &str) -> bool {
    let parts = format!("-{}-", file.replace(['.', '_'], "-"));
    parts.contains(&format!("-{tool}-"))
}

/// The commits `log`, what `git log -p` printed of a pin file, says were
/// ever written into it: each whole hash on a line it added.
pub fn commits(log: &str) -> Vec<String> {
    let mut commits = Vec::new();
    for line in log.lines() {
        let Some(added) = line.strip_prefix('+') else {
            continue;
        };
        if added.starts_with("++") {
            continue;
        }
        for word in added.split(|c: char| !c.is_ascii_alphanumeric()) {
            let word = word.to_ascii_lowercase();
            if word.len() == 40 && is_hex(&word) && !commits.contains(&word) {
                commits.push(word);
            }
        }
    }
    commits
}

/// Whether the shell command `shown` is about the pin `file` holding
/// `commit`: it names the commit, by seven hex digits of it or more
/// (`git show 05b05fa:src/abi.rs`, `git grep x 05b05fa`), or reads the file.
pub fn named(shown: &str, file: &str, commit: &str) -> bool {
    let apart = |c: char| !(c.is_ascii_alphanumeric() || matches!(c, '.' | '/' | '-' | '_' | '~'));
    let below = format!("/{file}");
    shown.split(apart).any(|word| {
        let hash = word.to_ascii_lowercase();
        let revision = hash.len() >= 7 && is_hex(&hash) && commit.starts_with(&hash);
        revision || word == file || word.ends_with(&below)
    })
}

/// Whether `word` is all hex digits.
fn is_hex(word: &str) -> bool {
    word.chars().all(|c| c.is_ascii_hexdigit())
}

#[cfg(test)]
mod tests {
    use super::*;

    const PIN: &str = "05b05fa85e4ccc813de9693930b0435707b94cbc";

    #[test]
    fn a_pin_file_names_the_tool_as_a_whole_part() {
        assert!(names_tool(".bizkernel-rev", "bizkernel"));
        assert!(names_tool(".agent-cli-rev", "agent-cli"));
        assert!(names_tool("bizkernel.rev", "bizkernel"));
        assert!(!names_tool(".bizkernel-moonbit-rev", "moonbit-cli"));
        assert!(!names_tool("bizkernels.rev", "bizkernel"));
    }

    #[test]
    fn the_commits_are_the_whole_hashes_added() {
        let log = format!(
            "--- a/.x-rev\n+++ b/.x-rev\n-{}\n+{PIN}\n+short 05b05fa\n",
            "a".repeat(40)
        );
        assert_eq!(commits(&log), [PIN]);
    }

    #[test]
    fn a_call_names_the_pin_by_its_commit_or_its_file() {
        let file = ".bizkernel-rev";
        assert!(named(
            "cd ~/d && git show 05b05fa:cli/a.rs | sed -n 1,9p",
            file,
            PIN
        ));
        assert!(named("git grep -n x 05b05fa85e -- examples", file, PIN));
        assert!(named(
            &format!("git cat-file -t {PIN}; grep -rn x ."),
            file,
            PIN
        ));
        assert!(named("cat .bizkernel-rev; ls ~/d/examples", file, PIN));
        assert!(named("cat /w/m/.bizkernel-rev", file, PIN));
        assert!(!named("git show 05b05fb:cli/a.rs", file, PIN));
        assert!(!named("git show 05b05f:cli/a.rs", file, PIN));
        assert!(!named("cat ~/d/cli/a.rs", file, PIN));
        assert!(!named("cat .bizkernel-rev.bak", file, PIN));
    }
}
