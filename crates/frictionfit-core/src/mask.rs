//! Secrets masked out of what evidence quotes.

/// What a masked secret is written as.
pub const MASK: &str = "***";

/// The names an environment variable whose value is a secret holds one
/// of, uppercase.
const SECRET_NAMES: [&str; 4] = ["TOKEN", "SECRET", "PASSWORD", "KEY"];

/// `text` with every secret in it written `***`: GitHub's tokens
/// (`gh[opsu]_…`, `github_pat_…`), `sk-…` keys, Slack's `xox[bp]-…`, AWS's
/// `AKIA…`, a `-----BEGIN … KEY-----` block whole, and the value of an
/// environment variable whose name holds `TOKEN`, `SECRET`, `PASSWORD` or
/// `KEY` (`NAME=value`).
pub fn masked(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    // Whether the character before `rest` ends a word: a secret starts a
    // word.
    let mut boundary = true;
    while let Some(c) = rest.chars().next() {
        if boundary {
            if let Some(after) = secret(rest) {
                out.push_str(MASK);
                rest = after;
                boundary = false;
                continue;
            }
            if let Some((name, after)) = secret_assignment(rest) {
                out.push_str(name);
                out.push('=');
                out.push_str(MASK);
                rest = after;
                boundary = false;
                continue;
            }
        }
        out.push(c);
        boundary = !word_char(c);
        rest = advanced(rest);
    }
    out
}

/// `text` past its first character.
fn advanced(text: &str) -> &str {
    let mut chars = text.chars();
    chars.next();
    chars.as_str()
}

/// A character a token or a name is written in.
fn word_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

/// A character of a token after its prefix.
fn token_char(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_' || c == '-'
}

/// What follows the secret `text` starts with, if it starts with one.
fn secret(text: &str) -> Option<&str> {
    for prefix in [
        "ghp_",
        "gho_",
        "ghs_",
        "ghu_",
        "github_pat_",
        "sk-",
        "xoxb-",
        "xoxp-",
    ] {
        if let Some(after) = text.strip_prefix(prefix) {
            let rest = after.trim_start_matches(token_char);
            if rest.len() < after.len() {
                return Some(rest);
            }
        }
    }
    if let Some(after) = text.strip_prefix("AKIA") {
        let rest = after.trim_start_matches(aws_char);
        if after.len().saturating_sub(rest.len()) >= 12 {
            return Some(rest);
        }
    }
    private_key(text)
}

/// A character of an AWS access key's id.
fn aws_char(c: char) -> bool {
    c.is_ascii_uppercase() || c.is_ascii_digit()
}

/// What follows the private key block `text` starts with, through its
/// `-----END … KEY-----`, or nothing when it has no end.
fn private_key(text: &str) -> Option<&str> {
    let after = text.strip_prefix("-----BEGIN ")?;
    let (header, body) = after.split_once("-----")?;
    if !header.ends_with("KEY") {
        return None;
    }
    let Some((_, end)) = body.split_once("-----END ") else {
        return Some("");
    };
    match end.split_once("KEY-----") {
        Some((_, after)) => Some(after),
        None => Some(""),
    }
}

/// The name of the secret variable `text` assigns, `NAME=value`, and what
/// follows its value: a quoted value through its closing quote, else up to
/// a space or the shell's next operator.
fn secret_assignment(text: &str) -> Option<(&str, &str)> {
    let (name, value) = assignment(text)?;
    if !secret_name(name) {
        return None;
    }
    let after = match value.chars().next() {
        Some(quote @ ('"' | '\'')) => match advanced(value).split_once(quote) {
            Some((_, after)) => after,
            None => "",
        },
        _ => value.trim_start_matches(value_char),
    };
    Some((name, after))
}

/// The name and the value `text` starts by assigning, `NAME=value`, as a
/// shell does: none when it starts otherwise.
pub(crate) fn assignment(text: &str) -> Option<(&str, &str)> {
    match text.chars().next() {
        Some(c) if c.is_ascii_alphabetic() || c == '_' => {}
        _ => return None,
    }
    let value = text.trim_start_matches(word_char).strip_prefix('=')?;
    let (name, _) = text.split_once('=')?;
    Some((name, value))
}

/// A character of an unquoted value.
fn value_char(c: char) -> bool {
    !(c.is_whitespace() || matches!(c, ';' | '&' | '|' | ')' | '"' | '\'' | ','))
}

/// Whether the variable `name` holds a secret.
fn secret_name(name: &str) -> bool {
    let name = name.to_ascii_uppercase();
    for secret in SECRET_NAMES {
        if name.contains(secret) {
            return true;
        }
    }
    false
}
