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
    /// Whether it moves its checkout's pin of `tool`, by the title factorium
    /// files such an issue with.
    pub fn bumps(&self, tool: &str) -> bool {
        self.title.starts_with(&format!("Bump {tool} to "))
    }

    /// Whether it speaks of `tool` (`naming::mentions`).
    pub fn mentions(&self, tool: &str) -> bool {
        let mentioned = |text: &str| naming::mentions(&naming::words(text), tool);
        mentioned(&self.title) || mentioned(&self.body)
    }

    /// Whether a line of it names `file` as `tool`'s: below the tool's name
    /// (`~/Developments/<tool>/<file>`), or right after it
    /// (`<tool>'s <file>:77`), where a word with no `/` or `.` is a command's,
    /// not a file, and one with a `/` may be only the end of the file's path
    /// (`common/alignment.md`).
    pub fn names(&self, tool: &str, file: &str) -> bool {
        let below = format!("{tool}/{file}");
        let path = file.contains('/') || file.contains('.');
        for line in self.title.lines().chain(self.body.lines()) {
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

    /// Whether it writes the path `file` whole, whoever's it is: one below a
    /// directory, as a name at the root is every repository's.
    pub fn writes(&self, file: &str) -> bool {
        let mut words = self.title.split(apart).chain(self.body.split(apart));
        file.contains('/') && words.any(|word| word.trim_end_matches(['/', '.']) == file)
    }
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
