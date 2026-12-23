//! What the issue a worker is on says of a tool: whether it sent the worker
//! to the tool's source (ADR 0005), or to the tool (ADR 0010).

use crate::naming;

/// An issue of factorium's, as far as it says what its worker was to read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Issue {
    pub title: String,
    pub body: String,
}

impl Issue {
    /// Whether it moves its checkout's pin of `tool`: by the title factorium
    /// files such an issue with, or by a task of idle work whose `kind` is
    /// the tool's drift, `drift-<tool with _>` (`"kind": "drift-agent_cli"`).
    pub fn bumps(&self, tool: &str) -> bool {
        let drift = format!("\"drift-{}\"", tool.replace('-', "_"));
        let kind = |line: &str| {
            let value = line.trim().strip_prefix("\"kind\":");
            value.is_some_and(|value| value.trim().trim_end_matches(',') == drift)
        };
        self.title.starts_with(&format!("Bump {tool} to ")) || self.body.lines().any(kind)
    }

    /// Whether it speaks of `tool` (`naming::mentions`).
    pub fn mentions(&self, tool: &str) -> bool {
        let mentioned = |text: &str| naming::mentions(&naming::words(text), tool);
        mentioned(&self.title) || mentioned(&self.body)
    }

    /// Whether it holds `tool`'s name: it speaks of it, or a directory of a
    /// path it writes is that name. A tool's checkout is meant by either; a
    /// person's words name none by a path.
    pub fn holds(&self, tool: &str) -> bool {
        let below = |text: &str| naming::holds_directory(&naming::words(text), tool);
        self.mentions(tool) || below(&self.title) || below(&self.body)
    }

    /// Whether a line of it names `file` as `tool`'s: below the tool's name
    /// (`~/Developments/<tool>/<file>`), or right after it
    /// (`<tool>'s <file>:77`), where a word with no `/` or `.` is a command's,
    /// not a file, and one with a `/` may be only the end of the file's path
    /// (`common/alignment.md`); or a sentence of it names a thing of the
    /// tool's and, beside it, the file below that thing (`names_beside`).
    pub fn names(&self, tool: &str, file: &str) -> bool {
        let below = format!("{tool}/{file}");
        let path = file.contains('/') || file.contains('.');
        for line in self.title.lines().chain(self.body.lines()) {
            if path && names_beside(line, tool, file) {
                return true;
            }
            let mut after = false;
            for word in line.split(apart) {
                let word = word.trim_end_matches(['/', '.']);
                if word.is_empty() || word == "s" {
                    continue;
                }
                if ends(word, &below)
                    || (after && path && (word == file || (word.contains('/') && ends(file, word))))
                {
                    return true;
                }
                after = ends(word, tool);
            }
        }
        false
    }

    /// The name of `file`, a path below a directory, when a sentence of it
    /// (a list item at most) writes that name alone beside `tool`'s name:
    /// "tide-xcode: … claimed through `Claims.swift`" names
    /// `runtime/Sources/TideHost/Claims.swift`. A name with no `.` is a word.
    /// Whether the name is the tool's alone, of the checkouts the issue
    /// names, is git's to say.
    pub fn names_by_name<'a>(&self, tool: &str, file: &'a str) -> Option<&'a str> {
        let (_, name) = file.rsplit_once('/')?;
        let lines = self.title.lines().chain(self.body.lines());
        let mut sentences = lines.flat_map(|line| line.split(". "));
        let beside = |sentence: &str| {
            let words = sentence
                .split(apart)
                .map(|word| word.trim_end_matches(['/', '.']));
            let (mut tooled, mut named) = (false, false);
            for word in words {
                tooled |= ends(word, tool);
                named |= word == name;
            }
            tooled && named
        };
        (name.contains('.') && sentences.any(beside)).then_some(name)
    }

    /// Whether it writes the path `file` whole, whoever's it is: one below a
    /// directory, as a name at the root is every repository's.
    pub fn writes(&self, file: &str) -> bool {
        let mut words = self.title.split(apart).chain(self.body.split(apart));
        file.contains('/') && words.any(|word| word.trim_end_matches(['/', '.']) == file)
    }
}

/// Whether a sentence of `line` names a thing of `tool`'s, `<tool>'s
/// <thing>` with no `/` or `.` in the thing, and a path `file` ends in,
/// where a directory of `file` holds the thing between its hyphens:
/// "`factorium.toml`, as agent-cli's skeleton does it" names
/// `crates/agent-cli-skeleton/templates/factorium.toml`.
fn names_beside(line: &str, tool: &str, file: &str) -> bool {
    let Some((dirs, _)) = file.rsplit_once('/') else {
        return false;
    };
    for sentence in line.split(". ") {
        let (mut things, mut written, mut after) = (Vec::new(), false, false);
        for word in sentence.split(apart) {
            let word = word.trim_end_matches(['/', '.']);
            if word.is_empty() || word == "s" {
                continue;
            }
            let path = word.contains('/') || word.contains('.');
            if after && !path {
                things.push(word);
            }
            written |= path && ends(file, word);
            after = ends(word, tool);
        }
        if written && dirs.split(['/', '-']).any(|part| things.contains(&part)) {
            return true;
        }
    }
    false
}

/// Whether the path `word` is `end`, or ends in it.
fn ends(word: &str, end: &str) -> bool {
    match word.strip_suffix(end) {
        Some(above) => above.is_empty() || above.ends_with('/'),
        None => false,
    }
}

/// Whether `c` parts two words of a line: no character of a path does.
fn apart(c: char) -> bool {
    !(c.is_ascii_alphanumeric() || matches!(c, '_' | '-' | '.' | '/' | '~' | '+' | '@'))
}
