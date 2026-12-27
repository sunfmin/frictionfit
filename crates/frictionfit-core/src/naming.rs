//! Whether a text names a tool: a person's message, or a worker's issue
//! (ADR 0010).

/// Older records contain messages and paths to task briefs typed by the
/// former runner. They have the same human marker as a Ringmaster brief.
const TYPED: [&str; 2] = ["factorium: ", "Your task brief is the file "];

/// The words of what a person said (`words`), what they pasted and what the
/// harness added (`<pasted_content …>…</pasted_content>`,
/// `<system-reminder>…</system-reminder>`) left out, as not their own: none
/// of a worker prompt.
pub fn said(text: &str) -> Option<Vec<String>> {
    if brief(text).is_some() || older_prompt(unpasted(text)) {
        return None;
    }
    let own = without(text, "<pasted_content", "</pasted_content>");
    let own = without(&own, "<system-reminder>", "</system-reminder>");
    Some(words(&own))
}

/// A worker's opening message, possibly wrapped as a paste. A person
/// discussing Ringmaster or asking for its help still starts a request.
pub fn brief(text: &str) -> Option<&str> {
    let text = unpasted(text);
    let header = text.lines().next()?.strip_prefix("ringmaster run ")?;
    let (run, worker) = header.split_once(": you are the worker ")?;
    (!run.is_empty() && worker.contains(" of a crew")).then_some(text)
}

fn unpasted(text: &str) -> &str {
    let text = text.trim_start();
    if let Some(pasted) = text.strip_prefix("<pasted_content")
        && let Some((_, inside)) = pasted.split_once('>')
    {
        return inside.trim_start();
    }
    text
}

fn older_prompt(text: &str) -> bool {
    for opening in TYPED {
        if text.starts_with(opening) {
            return true;
        }
    }
    match text.strip_prefix("factorium (") {
        Some(rest) => match rest.split_once(')') {
            Some((_, after)) => after.starts_with(": "),
            None => false,
        },
        None => false,
    }
}

/// The words of `text`, lowercase, in order: each a run of ASCII letters,
/// digits, `-`, `_`, `.`, `/` and `~`, so a path is one word, and a tool's
/// name inside it none; a sentence's `.` ends no word.
pub fn words(text: &str) -> Vec<String> {
    let apart = |c: char| !(c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | '~'));
    let mut words = Vec::new();
    for word in text.split(apart) {
        let word = word.trim_end_matches('.');
        if !word.is_empty() {
            words.push(word.to_ascii_lowercase());
        }
    }
    words
}

/// Whether `words` name `tool` as a word of its own.
pub fn names(words: &[String], tool: &str) -> bool {
    let tool = tool.to_ascii_lowercase();
    words.contains(&tool)
}

/// Whether `words` speak of `tool` in any way: by its name, by words that
/// run together are its name (`Matt pocock CLI` for `mattpocock-cli`), or by
/// a file of its own (`truefit.toml`).
pub fn mentions(words: &[String], tool: &str) -> bool {
    let name = tool.to_ascii_lowercase();
    let file = format!("{name}.");
    let joined = name.replace('-', "");
    // What is left of the name after each run of words ending here.
    let mut begun: Vec<String> = Vec::new();
    for word in words {
        let last = match word.rsplit_once('/') {
            Some((_, last)) => last,
            None => word,
        };
        if *word == name || last.starts_with(&file) {
            return true;
        }
        let part = word.replace('-', "");
        if part.is_empty() {
            continue;
        }
        begun.push(joined.clone());
        let mut going = Vec::new();
        for left in begun {
            match left.strip_prefix(&part) {
                Some("") => return true,
                Some(left) => going.push(left.to_owned()),
                None => {}
            }
        }
        begun = going;
    }
    false
}

/// Whether a directory of a path among `words` is `tool`'s name
/// (`~/developments/<tool>`, `…/worktrees/<tool>/…`).
pub fn holds_directory(words: &[String], tool: &str) -> bool {
    let tool = tool.to_ascii_lowercase();
    for word in words {
        if word.contains('/') && word.split('/').any(|part| part == tool.as_str()) {
            return true;
        }
    }
    false
}

/// `text` without each block from `open` to `close`; one never closed runs
/// to its end.
fn without(text: &str, open: &str, close: &str) -> String {
    let mut kept = String::new();
    let mut rest = text;
    while let Some((before, after)) = rest.split_once(open) {
        kept.push_str(before);
        rest = match after.split_once(close) {
            Some((_, after)) => after,
            None => "",
        };
    }
    kept.push_str(rest);
    kept
}
