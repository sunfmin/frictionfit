//! A shell command line, read as far as a scan needs: the files it reads,
//! the repositories it fetches, and the help it asks for.

use crate::mask::assignment;
use crate::origin::{gh_api, gh_repo, origin};

/// A simple command: its words, quotes removed (a `$…` or `` `…` `` kept
/// as written), and whether its output is thrown away
/// (`>/dev/null`), so it shows the agent nothing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Simple {
    pub words: Vec<String>,
    pub discarded: bool,
}

/// A help command a command line ran: the program's name and the command
/// as written, its redirections left out.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Help {
    pub name: String,
    pub line: String,
}

/// What a command line reads: its help commands, the local paths it
/// reads (absolute), those of them only `ls` read (`listed`), the
/// repositories it fetches (origin, file), the local paths it changes
/// (`edited`), issues it files or comments on (by GitHub origin or, in old
/// records, checkout name), past registrations, and the programs it runs,
/// each `Run` once in the order first run.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Reads {
    pub helps: Vec<Help>,
    pub local: Vec<String>,
    pub listed: Vec<String>,
    pub remote: Vec<(String, String)>,
    pub edits: Vec<String>,
    pub filings: Vec<Vec<String>>,
    pub registrations: Vec<String>,
    pub runs: Vec<Run>,
}

/// A program a command line runs: its name, its subcommand (its first word,
/// empty when that is an option or it has none), whether it was asked for
/// its help, whether it was asked for its version, and the directory it ran in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Run {
    pub name: String,
    pub sub: String,
    pub help: bool,
    pub version: bool,
    pub dir: String,
}

impl Run {
    /// Whether this run only inspects the program's help or version rather than
    /// executing a command of it.
    pub fn inspects(&self) -> bool {
        self.help || self.version
    }
}

/// What the command line `line` reads, run in `cwd` by a user whose home
/// is `home`: a `cd` moves where the commands after it run, `cd -` back to
/// where the `cd` before it left.
pub fn reads(line: &str, cwd: &str, home: &str) -> Reads {
    let mut reads = Reads::default();
    let mut dir = cwd.to_owned();
    let mut loops = Vec::new();
    // Where the last `cd` left: here, until there is one.
    let mut before = cwd.to_owned();
    // Where a change is made: `dir`, but empty past a `cd` to a directory
    // the shell would expand, so none is taken as made where the call was.
    let mut known = cwd.to_owned();
    for simple in simple_commands(line) {
        let discarded = simple.discarded;
        let words = command_words(simple.words);
        let Some((first, args)) = words.split_first() else {
            continue;
        };
        let name = basename(first);
        if name == "for" {
            if let Some(variable) = args.first() {
                // Past the variable and `in`.
                loops.push((variable.clone(), args.iter().skip(2).cloned().collect()));
            }
            continue;
        }
        if name == "cd" {
            known = cd(args, &known, &before, home).unwrap_or_default();
            let to = match cd(args, &dir, &before, home) {
                Some(to) => to,
                None => dir.clone(),
            };
            before = std::mem::replace(&mut dir, to);
            continue;
        }
        let run = Run {
            name: name.to_owned(),
            sub: subcommand(args),
            help: asks_help(args),
            version: asks_version(args),
            dir: dir.clone(),
        };
        if !reads.runs.contains(&run) {
            reads.runs.push(run);
        }
        if name == "gh" {
            github_issue(args, &known, &loops, &mut reads);
        }
        // Parse historical calls. Commands from records are never executed.
        if name == "factorium" {
            if let Some(filing) = filing(args) {
                reads.filings.extend(each_of(filing, &loops));
            } else if let Some(checkout) = registration(args)
                && !reads.registrations.contains(&checkout)
            {
                reads.registrations.push(checkout);
            }
        }
        for path in edited(name, args, &known, home) {
            if !reads.edits.contains(&path) {
                reads.edits.push(path);
            }
        }
        if discarded {
            continue;
        }
        if asks_help(args) {
            let help = Help {
                name: name.to_owned(),
                line: words.join(" "),
            };
            if !reads.helps.contains(&help) {
                reads.helps.push(help);
            }
        }
        let mut here = dir.clone();
        let words = if name == "gh" || name == "git" {
            remote(name, args, &mut reads.remote);
            if name == "git" {
                let (at, words) = git_command(args);
                if let Some(at) = at.and_then(|at| path_of(&at, &dir, home)) {
                    here = at;
                }
                git_shown(words)
            } else {
                Vec::new()
            }
        } else {
            read_paths(name, args)
        };
        for word in words {
            for expanded in expand_braces(&word) {
                let Some(path) = path_of(&expanded, &here, home) else {
                    continue;
                };
                let known = reads.local.contains(&path);
                if name != "ls" {
                    reads.listed.retain(|listed| *listed != path);
                } else if !known {
                    reads.listed.push(path.clone());
                }
                if !known {
                    reads.local.push(path);
                }
            }
        }
    }
    reads
}

const MAX_BRACES: usize = 64;

/// `text` with comma-separated brace lists (`{a,b,…}`, skipping `${…}`)
/// expanded without a shell; falls back to `[text]` past `MAX_BRACES`.
fn expand_braces(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut work = std::collections::VecDeque::from([text.to_owned()]);
    while let Some(word) = work.pop_front() {
        if let Some((prefix, alts, suffix)) = first_brace(&word) {
            for alt in alts {
                work.push_back(format!("{prefix}{alt}{suffix}"));
            }
            if out.len().saturating_add(work.len()) > MAX_BRACES {
                return vec![text.to_owned()];
            }
        } else {
            out.push(word);
        }
    }
    out
}

/// The first balanced comma-separated brace list in `text` outside `${…}`:
/// `(before, alternatives, after)`.
fn first_brace(text: &str) -> Option<(String, Vec<String>, String)> {
    let (mut prefix, mut chars, mut var) = (String::new(), text.chars(), 0u32);
    let mut prev = None;
    while let Some(c) = chars.next() {
        if var > 0 {
            var = match c {
                '{' => var.saturating_add(1),
                '}' => var.saturating_sub(1),
                _ => var,
            };
        } else if c == '{' && prev == Some('$') {
            var = 1;
        } else if c == '{' {
            let (mut look, mut depth) = (chars.clone(), 0u32);
            let (mut alts, mut cur) = (Vec::new(), String::new());
            for next in look.by_ref() {
                match next {
                    '{' => {
                        depth = depth.saturating_add(1);
                        cur.push(next);
                    }
                    '}' if depth == 0 => {
                        alts.push(cur);
                        if alts.len() > 1 {
                            return Some((prefix, alts, look.as_str().to_owned()));
                        }
                        break;
                    }
                    '}' => {
                        depth = depth.saturating_sub(1);
                        cur.push(next);
                    }
                    ',' if depth == 0 => alts.push(std::mem::take(&mut cur)),
                    _ => cur.push(next),
                }
            }
        }
        prefix.push(c);
        prev = Some(c);
    }
    None
}

/// The path `text` names, run in `dir` by a user whose home is `home`:
/// absolute and normal, cut before its first part a shell expands (`$`,
/// a glob). None when nothing is left of it.
pub fn path_of(text: &str, dir: &str, home: &str) -> Option<String> {
    let text = if text == "~" || text == "$HOME" || text == "${HOME}" {
        home.to_owned()
    } else if let Some(rest) = text.strip_prefix("~/") {
        format!("{home}/{rest}")
    } else if let Some(rest) = text.strip_prefix("$HOME/") {
        format!("{home}/{rest}")
    } else if let Some(rest) = text.strip_prefix("${HOME}/") {
        format!("{home}/{rest}")
    } else {
        text.to_owned()
    };
    let kept = unexpanded(&text)?;
    let joined = if kept.starts_with('/') {
        kept
    } else if dir.is_empty() {
        return None;
    } else {
        format!("{dir}/{kept}")
    };
    Some(normal(&joined))
}

/// `path` cut before its first part a shell expands: none when that is its
/// first part.
pub fn unexpanded(path: &str) -> Option<String> {
    let absolute = path.starts_with('/');
    let mut kept = String::new();
    for part in path.split('/') {
        if expands(part) {
            break;
        }
        if part.is_empty() {
            continue;
        }
        if !kept.is_empty() {
            kept.push('/');
        }
        kept.push_str(part);
    }
    match (absolute, kept.is_empty()) {
        (true, _) => Some(format!("/{kept}")),
        (false, true) => None,
        (false, false) => Some(kept),
    }
}

/// Whether the shell would expand `part`: a variable, a command, a glob.
fn expands(part: &str) -> bool {
    for c in part.chars() {
        if matches!(c, '$' | '`' | '*' | '?' | '[' | '{') {
            return true;
        }
    }
    false
}

/// `path`, absolute, without `.`, `..` or empty parts.
fn normal(path: &str) -> String {
    let mut parts: Vec<&str> = Vec::new();
    for part in path.split('/') {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    let mut out = String::new();
    for part in parts {
        out.push('/');
        out.push_str(part);
    }
    if out.is_empty() {
        out.push('/');
    }
    out
}

/// The last part of a program's path: its name.
fn basename(text: &str) -> &str {
    match text.rsplit_once('/') {
        Some((_, name)) => name,
        None => text,
    }
}

/// The subcommand `args` begin with: empty when they begin with an option.
fn subcommand(args: &[String]) -> String {
    match args.first() {
        Some(first) if !first.starts_with('-') => first.clone(),
        _ => String::new(),
    }
}

/// Whether a program given `args` asks for its help: `help` first, or
/// `--help` or `-h` anywhere.
fn asks_help(args: &[String]) -> bool {
    if let Some(first) = args.first()
        && first == "help"
    {
        return true;
    }
    for arg in args {
        if arg == "--help" || arg == "-h" {
            return true;
        }
    }
    false
}

/// Whether a program given `args` asks for its version: `--version` or `-V`
/// anywhere.
fn asks_version(args: &[String]) -> bool {
    for arg in args {
        if arg == "--version" || arg == "-V" {
            return true;
        }
    }
    false
}

/// `filing` once for each value of each of `loops` (a `for` loop's variable
/// and values) whose variable is one of its words, the last such loop first.
fn each_of(filing: Vec<String>, loops: &[(String, Vec<String>)]) -> Vec<Vec<String>> {
    let mut filings = vec![filing];
    for (variable, values) in loops.iter().rev() {
        let spelled = [format!("${variable}"), format!("${{{variable}}}")];
        let mut each = Vec::new();
        for filing in filings {
            if !filing.iter().any(|word| spelled.contains(word)) {
                each.push(filing);
                continue;
            }
            for value in values {
                let put = |word| if spelled.contains(word) { value } else { word };
                each.push(filing.iter().map(put).cloned().collect());
            }
        }
        filings = each;
    }
    filings
}

/// A GitHub filing concerns the named origin, or the repository the
/// command ran in when no other was given.
fn github_issue(args: &[String], dir: &str, loops: &[(String, Vec<String>)], reads: &mut Reads) {
    let action = nth(args, 1);
    if nth(args, 0) != "issue" || !matches!(action, "create" | "comment") || asks_help(args) {
        return;
    }
    let mut words = args.iter().skip(2);
    let mut repo = None;
    while let Some(word) = words.next() {
        if word == "-R" || word == "--repo" {
            repo = Some(words.next().map_or("", String::as_str));
            break;
        }
        if let Some(name) = word.strip_prefix("--repo=") {
            repo = Some(name);
            break;
        }
        if matches!(word.as_str(), "--body" | "-b" | "--body-file" | "-F") {
            words.next();
        } else if action == "comment" && word.starts_with("https://") && word.contains("/issues/") {
            repo = Some(word);
            break;
        }
    }
    if let Some(repo) = repo {
        for value in each_of(vec![repo.to_owned()], loops) {
            if let Some(origin) = value.first().and_then(|spec| gh_repo(spec)) {
                reads.filings.push(vec![origin]);
            }
        }
    } else if !dir.is_empty() {
        reads.edits.push(dir.to_owned());
    }
}

/// The words of an old issue filing or comment that are
/// no option, its checkout among them: none when it does neither, asking
/// for help included.
fn filing(args: &[String]) -> Option<Vec<String>> {
    let (first, rest) = args.split_first()?;
    let (second, rest) = rest.split_first()?;
    let files = (first == "worker" && second == "file")
        || (first == "issue" && (second == "add" || second == "comment"));
    if !files || asks_help(rest) {
        return None;
    }
    let mut words = Vec::new();
    for word in rest {
        if !word.starts_with('-') {
            words.push(word.clone());
        }
    }
    Some(words)
}

/// The checkout name an old registration names: none when it
/// registers none, asking for help included.
fn registration(args: &[String]) -> Option<String> {
    let (first, rest) = args.split_first()?;
    let (second, rest) = rest.split_first()?;
    if first != "checkout" || second != "add" || asks_help(rest) {
        return None;
    }
    parted(rest, &["--base", "--proving", "--role", "--db"])
        .operands
        .into_iter()
        .next()
}

/// Where `cd args` goes from `dir`: home with no argument, `before` with
/// `-`; none for a directory the shell would expand.
fn cd(args: &[String], dir: &str, before: &str, home: &str) -> Option<String> {
    match args.first() {
        None => Some(home.to_owned()),
        Some(word) if word == "-" => Some(before.to_owned()),
        Some(word) => path_of(word, dir, home),
    }
}

/// The words of a simple command from the program it runs: assignments,
/// keywords and programs that run another (`sudo`, `env`, `timeout 20`,
/// `xargs`) left out. None for a `case` header or `command -v`/`-V`, which
/// queries a name without running it.
fn command_words(words: Vec<String>) -> Vec<String> {
    let mut before: usize = 0;
    // The words a prefix takes before the program it runs.
    let mut skip_operand = false;
    let mut command_builtin = false;
    for text in &words {
        let text = text.as_str();
        let prefix = if skip_operand && !text.starts_with('-') {
            skip_operand = false;
            true
        } else if command_builtin && text.starts_with('-') {
            if text == "--" {
                command_builtin = false;
            } else if !text.starts_with("--") && (text.contains('v') || text.contains('V')) {
                return Vec::new();
            }
            true
        } else {
            command_builtin = false;
            match text {
                "case" | "select" | "function" => return Vec::new(),
                "if" | "then" | "else" | "elif" | "fi" | "do" | "done" | "while" | "until"
                | "!" | "{" | "}" | "time" | "sudo" | "env" | "nohup" | "exec" | "builtin"
                | "nice" | "xargs" => true,
                "command" => {
                    command_builtin = true;
                    true
                }
                "timeout" => {
                    skip_operand = true;
                    true
                }
                _ => text.starts_with('-') || assignment(text).is_some(),
            }
        };
        if !prefix {
            break;
        }
        before = before.saturating_add(1);
    }
    words.into_iter().skip(before).collect()
}

/// A command's operands and flags: `valued` names the flags that take the
/// next word as their value.
struct Args {
    operands: Vec<String>,
    flags: Vec<String>,
}

/// `args` parted into operands and flags, a flag of `valued` taking the
/// next word, every word after `--` an operand.
fn parted(args: &[String], valued: &[&str]) -> Args {
    let mut parted = Args {
        operands: Vec::new(),
        flags: Vec::new(),
    };
    let mut value = false;
    let mut ended = false;
    for arg in args {
        let text = arg.as_str();
        if value {
            value = false;
            continue;
        }
        if ended || !text.starts_with('-') || text == "-" {
            parted.operands.push(text.to_owned());
            continue;
        }
        if text == "--" {
            ended = true;
            continue;
        }
        parted.flags.push(text.to_owned());
        value = valued.contains(&text);
    }
    parted
}

impl Args {
    /// Whether a flag starting with one of `names` was given (`-e`,
    /// `--regexp`, `--regexp=x`).
    fn given(&self, names: &[&str]) -> bool {
        for flag in &self.flags {
            for name in names {
                if flag == name || flag.starts_with(&format!("{name}=")) {
                    return true;
                }
            }
        }
        false
    }

    /// Whether a short flag cluster holds `c` (`-rn` holds `r`).
    fn short(&self, c: char) -> bool {
        for flag in &self.flags {
            if !flag.starts_with("--") && flag.contains(c) {
                return true;
            }
        }
        false
    }

    /// The operands past the first, when no flag of `pattern` gave it.
    fn past_pattern(mut self, pattern: &[&str]) -> Vec<String> {
        if !self.given(pattern) && !self.operands.is_empty() {
            self.operands.remove(0);
        }
        self.operands
    }
}

/// The flags of grep that take a value.
const GREP_VALUED: [&str; 17] = [
    "-e",
    "-f",
    "-m",
    "-A",
    "-B",
    "-C",
    "-d",
    "-D",
    "--regexp",
    "--file",
    "--max-count",
    "--include",
    "--exclude",
    "--exclude-dir",
    "--context",
    "--after-context",
    "--before-context",
];

/// The flags of rg that take a value.
const RG_VALUED: [&str; 18] = [
    "-e",
    "-f",
    "-g",
    "-m",
    "-A",
    "-B",
    "-C",
    "-t",
    "-T",
    "-M",
    "--glob",
    "--iglob",
    "--type",
    "--type-not",
    "--regexp",
    "--file",
    "--max-count",
    "--context",
];

/// The flags that give grep's, rg's or sed's pattern or script.
const PATTERN: [&str; 6] = ["-e", "-f", "--regexp", "--file", "--expression", "--script"];

/// The words of `name args` that name a path it reads: none for a program
/// that reads no source. One that lists or searches a directory and is
/// given none reads the directory it runs in, `.`.
fn read_paths(name: &str, args: &[String]) -> Vec<String> {
    match name {
        "cat" | "less" | "more" | "bat" | "wc" | "nl" => parted(args, &[]).operands,
        "head" | "tail" => parted(args, &["-n", "-c"]).operands,
        "sed" => {
            // In place, it writes the files: an edit, not a read.
            let (in_place, files) = sed_files(args);
            if in_place { Vec::new() } else { files }
        }
        "grep" | "egrep" | "fgrep" => {
            let args = parted(args, &GREP_VALUED);
            let recursive = args.short('r') || args.short('R') || args.given(&["--recursive"]);
            or_here(args.past_pattern(&PATTERN), recursive)
        }
        "rg" => or_here(parted(args, &RG_VALUED).past_pattern(&PATTERN), true),
        "ls" => {
            let args = parted(args, &[]);
            // `-d` lists the directory itself, not what it holds.
            if args.short('d') {
                return Vec::new();
            }
            or_here(args.operands, true)
        }
        "tree" => or_here(parted(args, &["-L", "-I", "-P"]).operands, true),
        "find" => or_here(find_paths(args), true),
        _ => Vec::new(),
    }
}

/// The local paths `name args` changes, run in `dir` (empty when not known)
/// by a user whose home is `home`: where git commits, and the files sed
/// writes in place.
fn edited(name: &str, args: &[String], dir: &str, home: &str) -> Vec<String> {
    let mut paths = Vec::new();
    if name == "git" {
        let (at, words) = git_command(args);
        if commits(words) {
            let at = at.unwrap_or_else(|| String::from("."));
            paths.extend(path_of(&at, dir, home));
        }
    } else if name == "sed" {
        let (in_place, files) = sed_files(args);
        if in_place {
            for file in files {
                for expanded in expand_braces(&file) {
                    paths.extend(path_of(&expanded, dir, home));
                }
            }
        }
    }
    paths
}

/// Whether `git words` makes a commit: not when it asks for help or only
/// shows what it would commit.
fn commits(words: &[String]) -> bool {
    let Some((first, args)) = words.split_first() else {
        return false;
    };
    // Each of the last three implies the first.
    let shows = ["--dry-run", "--short", "--porcelain", "--long"];
    first == "commit" && !asks_help(args) && !args.iter().any(|arg| shows.contains(&arg.as_str()))
}

/// Whether `sed args` writes its files in place, and those files.
fn sed_files(args: &[String]) -> (bool, Vec<String>) {
    let mut args = parted(args, &["-e", "-f", "--expression", "--file"]);
    let mut in_place = args.given(&["--in-place"]);
    for flag in &args.flags {
        if flag.starts_with("--") {
            continue;
        }
        for c in flag.chars() {
            // Past these, the cluster is a script or its file.
            if c == 'e' || c == 'f' {
                break;
            }
            in_place = in_place || c == 'i';
        }
    }
    // BSD's `-i ''`: the suffix of the backup it does not keep.
    if in_place && nth(&args.operands, 0).is_empty() && !args.operands.is_empty() {
        args.operands.remove(0);
    }
    (in_place, args.past_pattern(&PATTERN))
}

/// `paths`, or `.` when there are none and the program then reads where
/// it runs.
fn or_here(mut paths: Vec<String>, here: bool) -> Vec<String> {
    if paths.is_empty() && here {
        paths.push(String::from("."));
    }
    paths
}

/// The paths `find` starts from: the words before its expression.
fn find_paths(args: &[String]) -> Vec<String> {
    let mut paths = Vec::new();
    for arg in args {
        let text = arg.as_str();
        if matches!(text, "-L" | "-H" | "-P" | "-E" | "-X" | "-s" | "-x" | "-d") && paths.is_empty()
        {
            continue;
        }
        if text.starts_with('-') || text == "(" || text == "!" {
            break;
        }
        paths.push(text.to_owned());
    }
    paths
}

/// The directory `-C` moves `git args` to, and its words from the
/// subcommand on.
fn git_command(args: &[String]) -> (Option<String>, &[String]) {
    let mut at = None;
    let mut rest = args.iter();
    loop {
        let words = rest.as_slice();
        match rest.next().map(String::as_str) {
            Some("-C") => at = rest.next().cloned(),
            Some("-c" | "--git-dir" | "--work-tree" | "--namespace") => {
                rest.next();
            }
            Some(flag) if flag.starts_with('-') => {}
            _ => return (at, words),
        }
    }
}

/// The files `git words` shows from a revision (`git show <rev>:<path>`),
/// each as a path from where git runs. `<rev>:` alone shows its root.
fn git_shown(words: &[String]) -> Vec<String> {
    let mut shown = Vec::new();
    let Some((first, args)) = words.split_first() else {
        return shown;
    };
    if first != "show" {
        return shown;
    }
    for arg in args {
        if let Some((rev, file)) = arg.split_once(':')
            && !rev.is_empty()
            && !arg.starts_with('-')
        {
            shown.push(String::from(if file.is_empty() { "." } else { file }));
        }
    }
    shown
}

/// The repositories `gh args` or `git args` fetches, added to `remote`:
/// `gh api` of a repository's source, `gh repo clone`, `git clone`.
fn remote(name: &str, args: &[String], remote: &mut Vec<(String, String)>) {
    let mut fetched = Vec::new();
    if name == "gh" {
        let args = parted(
            args,
            &[
                "-H",
                "--header",
                "-X",
                "--method",
                "-f",
                "-F",
                "--field",
                "--raw-field",
                "-q",
                "--jq",
                "-t",
                "--template",
                "--hostname",
                "--input",
                "-p",
                "--preview",
                "--cache",
            ],
        );
        let (first, second) = (nth(&args.operands, 0), nth(&args.operands, 1));
        if first == "api" {
            for operand in &args.operands {
                if let Some((origin, file)) = gh_api(operand) {
                    let file = match unexpanded(&file) {
                        Some(file) => file,
                        None => String::from("."),
                    };
                    fetched.push((origin, file));
                }
            }
        } else if first == "repo"
            && second == "clone"
            && let Some(origin) = gh_repo(nth(&args.operands, 2))
        {
            fetched.push((origin, String::from(".")));
        }
    } else {
        let args = parted(
            args,
            &[
                "-C",
                "-c",
                "--git-dir",
                "--work-tree",
                "-b",
                "--branch",
                "-o",
                "--origin",
                "--depth",
                "--config",
                "--reference",
                "-j",
                "--jobs",
                "-u",
                "--upload-pack",
                "--template",
                "--separate-git-dir",
            ],
        );
        if nth(&args.operands, 0) == "clone"
            && let Some(origin) = origin(nth(&args.operands, 1))
        {
            fetched.push((origin, String::from(".")));
        }
    }
    for read in fetched {
        if !remote.contains(&read) {
            remote.push(read);
        }
    }
}

/// The `n`th of `operands`, empty when there are fewer.
fn nth(operands: &[String], n: usize) -> &str {
    match operands.get(n) {
        Some(operand) => operand,
        None => "",
    }
}

/// The simple commands of `line`, in the order they run, each its words:
/// a command substitution's before the command it is in; a redirection, a
/// comment and a here-document's body left out.
pub fn simple_commands(line: &str) -> Vec<Simple> {
    let mut lexer = Lexer {
        rest: line,
        commands: Vec::new(),
        current: Vec::new(),
        word: String::new(),
        in_word: false,
        redirect: false,
        stdout: false,
        discarded: false,
        heredoc: None,
        heredocs: Vec::new(),
    };
    lexer.run();
    lexer.commands
}

/// The state of reading a command line.
struct Lexer<'a> {
    /// What is left to read.
    rest: &'a str,
    /// The simple commands read whole.
    commands: Vec<Simple>,
    /// The words of the simple command being read.
    current: Vec<String>,
    /// The word being read.
    word: String,
    /// Whether a word is being read, an empty quoted one too.
    in_word: bool,
    /// The next word is a redirection's target, dropped.
    redirect: bool,
    /// The redirection whose target is the next word is of stdout.
    stdout: bool,
    /// The simple command being read throws its output away.
    discarded: bool,
    /// The next word is a here-document's delimiter: whether its body's
    /// tabs are stripped (`<<-`).
    heredoc: Option<bool>,
    /// The here-documents whose bodies start at the next newline: each
    /// delimiter, and whether its tabs are stripped.
    heredocs: Vec<(String, bool)>,
}

impl Lexer<'_> {
    /// The next character, taken.
    fn take(&mut self) -> Option<char> {
        let mut chars = self.rest.chars();
        let c = chars.next();
        self.rest = chars.as_str();
        c
    }

    /// The next character, left.
    fn peek(&self) -> Option<char> {
        self.rest.chars().next()
    }

    /// Reads the whole line.
    fn run(&mut self) {
        while let Some(c) = self.take() {
            match c {
                '\\' => match self.take() {
                    Some('\n') | None => {}
                    Some(next) => self.push(next),
                },
                '\'' => {
                    self.in_word = true;
                    while let Some(next) = self.take() {
                        if next == '\'' {
                            break;
                        }
                        self.word.push(next);
                    }
                }
                '"' => self.double_quoted(),
                '$' => self.dollar(),
                '`' => self.backquoted(),
                '#' if !self.in_word => {
                    while let Some(next) = self.peek() {
                        if next == '\n' {
                            break;
                        }
                        self.take();
                    }
                }
                ' ' | '\t' => self.end_word(),
                '\n' => {
                    self.end_command();
                    self.skip_heredocs();
                }
                ';' | '|' | '(' | ')' => self.end_command(),
                '&' => {
                    if self.peek() == Some('>') {
                        self.take();
                        self.end_word();
                        self.redirection('>', true);
                    } else {
                        self.end_command();
                    }
                }
                '>' | '<' => {
                    let mut stdout = c == '>';
                    if self.in_word && all_digits(&self.word) {
                        // A file descriptor's number, as `2>`.
                        stdout = stdout && self.word == "1";
                        self.word.clear();
                        self.in_word = false;
                    }
                    self.end_word();
                    self.redirection(c, stdout);
                }
                c => self.push(c),
            }
        }
        self.end_command();
    }

    /// Adds `c` to the word being read.
    fn push(&mut self, c: char) {
        self.word.push(c);
        self.in_word = true;
    }

    /// Reads a double-quoted part of a word, its opening quote taken.
    fn double_quoted(&mut self) {
        self.in_word = true;
        while let Some(c) = self.take() {
            match c {
                '"' => break,
                '\\' => match self.take() {
                    Some(next @ ('"' | '\\' | '$' | '`')) => self.word.push(next),
                    Some('\n') => {}
                    Some(next) => {
                        self.word.push('\\');
                        self.word.push(next);
                    }
                    None => break,
                },
                '$' => self.dollar(),
                '`' => self.backquoted(),
                c => self.word.push(c),
            }
        }
    }

    /// Reads a `$`, its command substitution read as commands of their own.
    fn dollar(&mut self) {
        self.push('$');
        if self.peek() == Some('(') {
            self.take();
            let inner = self.until_close();
            self.word.push('(');
            self.word.push_str(&inner);
            self.word.push(')');
            self.commands.extend(simple_commands(&inner));
        }
    }

    /// Reads a `` `…` `` command substitution, its opening quote taken.
    fn backquoted(&mut self) {
        self.push('`');
        let mut inner = String::new();
        while let Some(c) = self.take() {
            if c == '`' {
                break;
            }
            inner.push(c);
        }
        self.word.push_str(&inner);
        self.word.push('`');
        self.commands.extend(simple_commands(&inner));
    }

    /// What follows up to the `)` that closes a `$(` already taken, taken
    /// with it.
    fn until_close(&mut self) -> String {
        let mut inner = String::new();
        let mut depth: u32 = 1;
        while let Some(c) = self.take() {
            match c {
                '(' => depth = depth.saturating_add(1),
                ')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        break;
                    }
                }
                '\'' | '"' => {
                    inner.push(c);
                    while let Some(next) = self.take() {
                        inner.push(next);
                        if next == c {
                            break;
                        }
                    }
                    continue;
                }
                _ => {}
            }
            inner.push(c);
        }
        inner
    }

    /// Reads a redirection's operator, its first character `c` taken; its
    /// target is the next word, unless it names a descriptor (`>&2`).
    fn redirection(&mut self, c: char, stdout: bool) {
        if c == '<' && self.peek() == Some('<') {
            self.take();
            match self.peek() {
                // A here-string: its word is data.
                Some('<') => {
                    self.take();
                    self.redirect = true;
                }
                Some('-') => {
                    self.take();
                    self.heredoc = Some(true);
                }
                _ => self.heredoc = Some(false),
            }
            return;
        }
        while let Some(next) = self.peek() {
            match next {
                '>' | '|' => {
                    self.take();
                }
                '&' => {
                    self.take();
                    if let Some(d) = self.peek()
                        && (d.is_ascii_digit() || d == '-')
                    {
                        while let Some(d) = self.peek() {
                            if !(d.is_ascii_digit() || d == '-') {
                                break;
                            }
                            self.take();
                        }
                        return;
                    }
                }
                _ => break,
            }
        }
        self.redirect = true;
        self.stdout = stdout;
    }

    /// Ends the word being read: a redirection's target and a
    /// here-document's delimiter are not the command's.
    fn end_word(&mut self) {
        if !self.in_word {
            return;
        }
        let text = std::mem::take(&mut self.word);
        self.in_word = false;
        if let Some(strip) = self.heredoc.take() {
            self.heredocs.push((text, strip));
        } else if self.redirect {
            self.redirect = false;
            if self.stdout && text == "/dev/null" {
                self.discarded = true;
            }
        } else {
            self.current.push(text);
        }
    }

    /// Ends the simple command being read.
    fn end_command(&mut self) {
        self.end_word();
        if !self.current.is_empty() {
            self.commands.push(Simple {
                words: std::mem::take(&mut self.current),
                discarded: self.discarded,
            });
        }
        self.discarded = false;
    }

    /// Skips the bodies of the here-documents begun on the line just
    /// ended, each through its delimiter's line.
    fn skip_heredocs(&mut self) {
        for (delimiter, strip) in std::mem::take(&mut self.heredocs) {
            while !self.rest.is_empty() {
                let line = match self.rest.split_once('\n') {
                    Some((line, after)) => {
                        self.rest = after;
                        line
                    }
                    None => std::mem::take(&mut self.rest),
                };
                let line = if strip {
                    line.trim_start_matches('\t')
                } else {
                    line
                };
                if line == delimiter {
                    break;
                }
            }
        }
    }
}

/// Whether `text` is a number: digits only, at least one.
fn all_digits(text: &str) -> bool {
    let mut any = false;
    for c in text.chars() {
        if !c.is_ascii_digit() {
            return false;
        }
        any = true;
    }
    any
}
