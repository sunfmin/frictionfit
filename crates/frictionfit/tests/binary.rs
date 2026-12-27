//! The real binary: what it prints on stdout and how it exits, run against
//! a home of its own with session records and checkouts the real git reads.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// The binary cargo built for these tests.
const BINARY: &str = env!("CARGO_BIN_EXE_frictionfit");

/// The environment variable that says where the store is.
const DB: &str = "FRICTIONFIT_DB";

/// How many seconds the binary waits for a directory to answer
/// (`FRICTIONFIT_BOUND`): long, so a healthy git answers within it however
/// loaded the host is, and only one that never answers reaches it.
const BOUND: u64 = 20;

/// The fixtures' own directory.
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

/// The fixture for a held file system.
const FAKES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fakes");

/// Where the fixtures' sessions made their scratch files: the world's
/// `outside` when replayed, never the host's.
const FIXTURE_TMP: &str = "/private/tmp/";

/// The homes the fixtures' sessions ran under, and their date.
const FIXTURE_HOMES: [&str; 2] = ["/Users/sunfmin", "/Users/felix"];
const FIXTURE_DATE: &str = "2026-12-05T";

/// The help agent-xcode's fixture ran before it read the source.
const AGENT_XCODE_HELP: [&str; 3] = [
    "agent-xcode help render",
    "agent-xcode help l10n",
    "agent-xcode inventory --help",
];

/// One test's world, in a directory removed when it ends: a home whose
/// session records the binary reads, clones of the tools and a store.
struct World(PathBuf);

impl World {
    fn new(test: &str) -> World {
        let name = format!("{}-{test}-{}", env!("CARGO_PKG_NAME"), std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home/.claude/projects/-work")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        std::fs::create_dir_all(dir.join("home/checkouts")).unwrap();
        std::fs::create_dir_all(dir.join("briefs")).unwrap();
        std::fs::create_dir_all(dir.join("outside")).unwrap();
        World(dir)
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    /// A directory in no repository, where a session runs that works on
    /// none: the world's own, not `/tmp`, where every process of the host
    /// makes its files (88914 of them, `ls /private/tmp | wc -l` on
    /// 2026-12-14) and git did not answer within the bound at a load of 143.
    fn outside(&self) -> PathBuf {
        self.0.join("outside")
    }

    /// `outside`, as a record writes it.
    fn outside_str(&self) -> String {
        self.outside().to_str().unwrap().to_owned()
    }

    /// A git repository at `path` under the home, its origin `origin`: the
    /// files `git init` and `git remote add` would write that git needs, so
    /// no process is run for each.
    fn repo(&self, path: &str, origin: &str) -> PathBuf {
        let repo = self.home().join(path);
        let git = repo.join(".git");
        for dir in [repo.join("src"), git.join("objects"), git.join("refs")] {
            std::fs::create_dir_all(dir).unwrap();
        }
        let config = format!(
            "[core]\n\trepositoryformatversion = 0\n\tbare = false\n[remote \"origin\"]\n\turl = {origin}\n"
        );
        for (file, text) in [
            ("src/keep.rs", "fn keep() {}\n"),
            (".git/HEAD", "ref: refs/heads/main\n"),
            (".git/config", &config),
        ] {
            std::fs::write(repo.join(file), text).unwrap();
        }
        repo
    }

    /// The real git, kept from the enclosing repository and the user's
    /// config.
    fn git(&self) -> Command {
        let mut git = Command::new("git");
        git.env("GIT_CEILING_DIRECTORIES", &self.0)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        git
    }

    /// A directory under the home, made.
    fn dir(&self, path: &str) -> PathBuf {
        let dir = self.home().join(path);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn control_center(&self, dir: &str) {
        std::fs::write(self.0.join("center"), dir).unwrap();
    }

    /// Older fixtures run in removed worktrees. Give their sessions a
    /// Ringmaster brief so the rules about a worker's task also run on them.
    fn worker(&self, checkout: &str, title: &str, body: &str) -> PathBuf {
        let briefs = self.0.join("briefs");
        let mut number = 1;
        while briefs.join(format!("{checkout}-{number}-1")).exists() {
            number += 1;
        }
        let id = format!("{checkout}-{number}-1");
        std::fs::write(briefs.join(&id), brief(checkout, title, body)).unwrap();
        self.dir(&format!("orca/workspaces/{checkout}")).join(id)
    }

    /// Find the session brief of a fixture that has just one worker.
    fn brief_path(&self, checkout: &str, number: u64) -> PathBuf {
        let prefix = format!("brief-{checkout}-{number}-1-");
        std::fs::read_dir(self.home().join(".claude/projects/-work"))
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .find(|path| {
                path.file_name()
                    .unwrap()
                    .to_string_lossy()
                    .starts_with(&prefix)
            })
            .expect("worker session brief")
    }

    fn task_body(&self, checkout: &str, number: u64, body: &str) {
        let path = self.brief_path(checkout, number);
        let mut line: Value = serde_json::from_slice(&std::fs::read(&path).unwrap()).unwrap();
        line["message"]["content"] = json!(brief(checkout, "Check the files", body));
        std::fs::write(path, format!("{line}\n")).unwrap();
    }

    /// An executable `name` first on the binary's PATH.
    fn program(&self, name: &str, script: &str) {
        let path = self.0.join("bin").join(name);
        std::fs::write(&path, script).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let executable = std::fs::Permissions::from_mode(0o755);
            std::fs::set_permissions(&path, executable).unwrap();
        }
    }

    /// A `git` that never answers in a directory named `held`, its pid kept,
    /// and is the real one in any other, each directory asked about kept, and
    /// each held pid not reaped by then (`kill -0` finds a zombie too).
    /// The real one's answer is whole a moment before its process ends.
    fn watched_git(&self) {
        let (world, path) = (self.0.display(), std::env::var("PATH").unwrap());
        self.program("git", &format!(
            "#!/bin/sh\necho \"$2\" >> '{world}/asked'\ncase \"$2\" in */held) echo $$ >> '{world}/pids'; exec /bin/sleep 600;; esac\nfor pid in $(cat '{world}/pids' 2>/dev/null); do kill -0 $pid 2>/dev/null && echo $pid >> '{world}/unreaped'; done\nPATH='{path}' git \"$@\"\ncode=$?\nexec >&-\n/bin/sleep 0.1\nexit $code\n"
        ));
    }

    /// The lines of the file `name` `watched_git` keeps.
    fn kept(&self, name: &str) -> Vec<String> {
        let text = std::fs::read_to_string(self.0.join(name)).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// Give each checkout a program. No tool is invoked for discovery.
    fn checkouts(&self, checkouts: &[(&str, &Path)]) {
        for (name, path) in checkouts {
            assert!(path.join(".git").exists(), "{}", path.display());
            self.program(name, "#!/bin/sh\nexit 79\n");
        }
    }

    /// The tools of the fixtures: agent-xcode and slimfit, each a checkout
    /// of its own and a clone under `~/Developments`, the two with origins
    /// written two ways.
    fn tools(&self) {
        let agent_xcode = self.repo(
            "checkouts/agent-xcode",
            "https://github.com/sunfmin/agent-xcode.git",
        );
        let slimfit = self.repo("checkouts/slimfit", "git@github.com:sunfmin/slimfit.git");
        self.repo(
            "Developments/agent-xcode",
            "git@github.com:sunfmin/agent-xcode.git",
        );
        self.repo("Developments/slimfit", "https://github.com/sunfmin/slimfit");
        self.checkouts(&[("agent-xcode", &agent_xcode), ("slimfit", &slimfit)]);
    }

    /// The fixture `name` as this home's session record, its sessions run
    /// under this home on `date`.
    fn record(&self, name: &str, date: &str) {
        self.write_record(name, &self.fixture(name, date));
    }

    /// The fixture `name`, its sessions run under this home on `date`, their
    /// scratch files in `outside`.
    fn fixture(&self, name: &str, date: &str) -> String {
        let mut text = std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap();
        // Both are marked before either is written: this world may itself be
        // under one of the fixtures' homes, or their scratch directory.
        for fixture_home in FIXTURE_HOMES {
            text = text.replace(fixture_home, "<HOME>");
        }
        text = text
            .replace(FIXTURE_TMP, "<OUTSIDE>/")
            .replace("<HOME>", self.home().to_str().unwrap())
            .replace("<OUTSIDE>", &self.outside_str());
        text.replace(FIXTURE_DATE, &format!("{date}T"))
    }

    fn write_record(&self, name: &str, text: &str) {
        let path = self.home().join(".claude/projects/-work").join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, text).unwrap();
        for line in text
            .lines()
            .filter_map(|line| serde_json::from_str::<Value>(line).ok())
        {
            let Some(cwd) = line["cwd"].as_str() else {
                continue;
            };
            for part in Path::new(cwd).ancestors().filter_map(Path::file_name) {
                let Ok(prompt) = std::fs::read_to_string(self.0.join("briefs").join(part)) else {
                    continue;
                };
                let message = json!({
                    "type": "user", "cwd": cwd, "sessionId": line["sessionId"],
                    "timestamp": line["timestamp"], "origin": {"kind": "human"},
                    "message": {"role": "user", "content": prompt}
                });
                // Several sessions can run in one old worktree. Each must
                // keep its own original prompt when another is added.
                let session = line["sessionId"].as_str().unwrap();
                let name = format!("brief-{}-{session}.jsonl", part.to_string_lossy());
                std::fs::write(path.with_file_name(name), format!("{message}\n")).unwrap();
                return;
            }
        }
    }

    /// Writes an `agy` transcript for `conversation_id`, creating its brain
    /// directory tree, optionally registering `workspaces` and `parent` in
    /// `conversation_summaries.db`.
    fn write_agy(
        &self,
        conversation_id: &str,
        text: &str,
        workspaces: &[&Path],
        parent: Option<&str>,
    ) -> PathBuf {
        let logs = self
            .home()
            .join(".gemini/antigravity-cli/brain")
            .join(conversation_id)
            .join(".system_generated/logs");
        std::fs::create_dir_all(&logs).unwrap();
        let path = logs.join("transcript.jsonl");
        std::fs::write(&path, text).unwrap();
        if !workspaces.is_empty() || parent.is_some() {
            let db = self
                .home()
                .join(".gemini/antigravity-cli/conversation_summaries.db");
            let uris: Vec<String> = workspaces
                .iter()
                .map(|dir| format!("file://{}", dir.display()))
                .collect();
            let uris = serde_json::to_string(&uris).unwrap();
            let parent = parent.unwrap_or("");
            let sql = format!(
                "CREATE TABLE IF NOT EXISTS conversation_summaries (\
                   conversation_id TEXT PRIMARY KEY, \
                   workspace_uris TEXT NOT NULL DEFAULT '', \
                   parent_conversation_id TEXT NOT NULL DEFAULT ''); \
                 INSERT OR REPLACE INTO conversation_summaries \
                   (conversation_id, workspace_uris, parent_conversation_id) \
                 VALUES ('{conversation_id}', '{}', '{parent}');",
                uris.replace('\'', "''")
            );
            let status = Command::new("sqlite3").arg(&db).arg(&sql).status().unwrap();
            assert!(status.success(), "sqlite3 failed");
        }
        path
    }

    /// The `agy` fixture `name` written as `conversation_id`'s transcript on
    /// `date`.
    fn agy_record(
        &self,
        conversation_id: &str,
        name: &str,
        date: &str,
        workspaces: &[&Path],
    ) -> PathBuf {
        let text = self.fixture(name, date);
        self.write_agy(conversation_id, &text, workspaces, None)
    }

    /// The binary, to run with `args` in this world.
    fn binary(&self, args: &[&str]) -> Command {
        let mut command = Command::new(BINARY);
        let path = format!(
            "{}:{}",
            self.0.join("bin").display(),
            std::env::var("PATH").unwrap()
        );
        command
            .args(args)
            .env(DB, self.0.join("store.db"))
            .env("FRICTIONFIT_BOUND", BOUND.to_string())
            .env("HOME", self.home())
            .env("PATH", path)
            .env("FRICTIONFIT_ROOT", self.home().join("checkouts"))
            .env(
                "FRICTIONFIT_CONTROL_CENTER",
                std::fs::read_to_string(self.0.join("center")).unwrap_or_default(),
            )
            .env("GIT_CEILING_DIRECTORIES", &self.0)
            .env("GIT_CONFIG_GLOBAL", "/dev/null")
            .env("GIT_CONFIG_NOSYSTEM", "1");
        command
    }

    /// Runs the binary with `args`: its stdout, as JSON, and its exit code.
    fn run(&self, args: &[&str]) -> (Value, i32) {
        let output = self.binary(args).output().expect("the binary runs");
        let stdout = String::from_utf8(output.stdout).expect("stdout is UTF-8");
        let answer = serde_json::from_str(&stdout).expect("one JSON object");
        (answer, output.status.code().expect("the binary exits"))
    }

    /// `doctor`'s answer, which exits 0.
    fn doctor(&self, args: &[&str]) -> Value {
        let (answer, code) = self.run(&[&["doctor"][..], args].concat());
        assert_eq!(code, 0, "{answer}");
        answer
    }

    /// The frictions the store keeps, each its row with its evidence read.
    fn frictions(&self) -> Vec<Value> {
        let (export, code) = self.run(&["db", "export"]);
        assert_eq!(code, 0, "{export}");
        let mut rows = export["tables"]["friction"].as_array().unwrap().clone();
        for row in &mut rows {
            row["evidence"] = serde_json::from_str(row["evidence"].as_str().unwrap()).unwrap();
        }
        rows
    }
}

fn brief(checkout: &str, title: &str, body: &str) -> String {
    format!(
        "ringmaster run 31-1798371572822: you are the worker \"tester\" (49) of a crew. The director, another AI, gave you this task and waits for your report.\n\nTASK\n{title}\n{body}\n\nMAINLY YOURS, no fence: {checkout}\nOTHER WORKERS, editing this same directory right now: elsewhere\n\nRULES, all of them for speed"
    )
}

impl Drop for World {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// The UTC date `days` from today, `YYYY-MM-DD`: worked from the epoch by
/// the civil calendar.
fn date(days: i64) -> String {
    let now = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64;
    let z = now.div_euclid(86_400) + days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    format!("{year:04}-{month:02}-{day:02}")
}

/// A world begun now, its tools in place, holding the fixture `name` run
/// tomorrow: after `init`, within the last 30 days. The record is written
/// after `init`, so it is never last written before the scan's start.
fn begun(test: &str, name: &str) -> World {
    let world = World::new(test);
    world.tools();
    let (started, code) = world.run(&["init"]);
    assert_eq!(
        (started["changed"].clone(), code),
        (json!(true), 0),
        "{started}"
    );
    world.record(name, &date(1));
    world
}

#[test]
fn evidence_masks_a_token_and_quotes_no_tool_output_nor_user_message() {
    let world = World::new("mask");
    world.tools();
    let at = format!("{}T01:00:00.000Z", date(1));
    let tmp = world.outside();
    let lines = [
        json!({ "type": "user", "cwd": tmp, "sessionId": "s-mask", "timestamp": at,
                "message": { "role": "user", "content": "USER-SAID-THIS read slimfit's keep" } }),
        json!({ "type": "assistant", "cwd": tmp, "sessionId": "s-mask", "timestamp": at,
                "message": { "role": "assistant", "content": [
                    { "type": "tool_use", "id": "t1", "name": "Bash", "input": {
                        "command": "GH_TOKEN=ghp_abcdef0123456789 gh api repos/sunfmin/slimfit/contents/src/keep.rs -H 'Authorization: token gho_SECRETSECRET'" } } ] } }),
        json!({ "type": "user", "cwd": tmp, "sessionId": "s-mask", "timestamp": at,
                "message": { "role": "user", "content": [
                    { "type": "tool_result", "tool_use_id": "t1", "content": "TOOL-OUTPUT-HERE" } ] } }),
    ];
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    world.write_record("mask.jsonl", &text);
    world.run(&["init"]);
    let answer = world.doctor(&["--since", &date(0)]);
    assert_eq!(
        answer["tools"][0]["keys"][0]["key"], "slimfit:src/keep.rs",
        "{answer}"
    );
    let (export, _) = world.run(&["db", "export"]);
    let export = export.to_string();
    for never in [
        "ghp_abcdef0123456789",
        "gho_SECRETSECRET",
        "USER-SAID-THIS",
        "TOOL-OUTPUT-HERE",
    ] {
        assert!(!export.contains(never), "{never} in {export}");
    }
    let frictions = world.frictions();
    assert_eq!(
        frictions[0]["evidence"]["calls"],
        json!([
            "GH_TOKEN=*** gh api repos/sunfmin/slimfit/contents/src/keep.rs -H 'Authorization: token ***'"
        ])
    );
}

/// agent-xcode's runtime read by `ls`, `find` and `gh api`, and slimfit's
/// keep read in a clone, are frictions each with its tool's help before;
/// a second scan of the same records reads nothing new and answers the same.
#[test]
fn each_tool_s_frictions_carry_its_help_and_a_second_scan_reads_nothing_new() {
    let world = both("again");
    // Only a `.jsonl` is a session record: a copy under another name is not read.
    let keep = world
        .home()
        .join(".claude/projects/-work/slimfit-keep-source.jsonl");
    std::fs::copy(&keep, keep.with_extension("txt")).unwrap();
    let first = world.doctor(&[]);
    assert_eq!(first["read"]["records"], 2, "{first}");
    let runtime = "agent-xcode:swift/AgentXcodeRuntime/Sources/AgentXcodeRenderTesting";
    let expected = json!([{
        "tool": "agent-xcode", "frictions": 3, "sessions": 1,
        "keys": [
            { "key": "agent-xcode:.", "frictions": 2, "sessions": 1 },
            { "key": runtime, "frictions": 1, "sessions": 1 },
        ],
    }, {
        "tool": "slimfit", "frictions": 3, "sessions": 1,
        "keys": [
            { "key": "slimfit:.", "frictions": 2, "sessions": 1 },
            { "key": "slimfit:src/keep.rs", "frictions": 1, "sessions": 1 },
        ],
    }]);
    assert_eq!(first["tools"], expected, "{first}");
    assert_eq!(first["findings"], json!([]), "{first}");
    let frictions = world.frictions();
    let agent_xcode: Vec<&Value> = frictions
        .iter()
        .filter(|row| row["tool"] == "agent-xcode")
        .collect();
    let calls: Vec<&str> = agent_xcode
        .iter()
        .map(|row| row["evidence"]["calls"][0].as_str().unwrap())
        .collect();
    assert_eq!(calls.len(), 3, "{calls:?}");
    assert!(
        calls[0].starts_with("ls ~/Developments/agent-xcode"),
        "{calls:?}"
    );
    assert!(
        calls[1].starts_with("gh api \"repos/sunfmin/agent-xcode/git/trees/"),
        "{calls:?}"
    );
    assert!(
        calls[2].contains("gh api \"repos/sunfmin/agent-xcode/contents/"),
        "{calls:?}"
    );
    for row in &agent_xcode {
        assert_eq!(row["evidence"]["helps"], json!(AGENT_XCODE_HELP), "{row}");
    }
    let keep = frictions
        .iter()
        .find(|row| row["file"] == "src/keep.rs")
        .unwrap();
    assert_eq!(keep["tool"], "slimfit", "{keep}");
    let helps = keep["evidence"]["helps"].as_array().unwrap();
    for help in ["slimfit keep --help", "slimfit help"] {
        assert!(helps.contains(&json!(help)), "{keep}");
    }
    let said =
        "slimfit's `keep` won't record a Swift test, so I'm looking for where slimfit refuses it.";
    assert_eq!(keep["evidence"]["text"], said, "{keep}");
    let second = world.doctor(&[]);
    assert_eq!(
        second["read"],
        json!({ "records": 0, "lines": 0 }),
        "{second}"
    );
    assert_eq!(second["tools"], first["tools"]);
    assert_eq!(world.frictions().len(), 6);
    // A line added is the one line read next, its friction added.
    let at = format!("{}T09:00:00.000Z", date(1));
    let line = json!({ "type": "assistant", "cwd": world.outside(), "sessionId": "s-more", "timestamp": at,
        "message": { "role": "assistant", "content": [
            { "type": "tool_use", "id": "t9", "name": "Read", "input": {
                "file_path": world.home().join("Developments/slimfit/src/keep.rs") } } ] } });
    let path = world
        .home()
        .join(".claude/projects/-work/slimfit-keep-source.jsonl");
    let mut text = std::fs::read_to_string(&path).unwrap();
    text.push_str(&format!("{line}\n"));
    std::fs::write(&path, text).unwrap();
    let third = world.doctor(&[]);
    assert_eq!(
        third["read"],
        json!({ "records": 1, "lines": 1 }),
        "{third}"
    );
    assert_eq!(
        third["tools"][1]["keys"][1],
        json!({ "key": "slimfit:src/keep.rs", "frictions": 2, "sessions": 2 }),
        "{third}"
    );
    // A record written anew, shorter than read, is read from its start.
    std::fs::write(&path, format!("{line}\n")).unwrap();
    let fourth = world.doctor(&[]);
    assert_eq!(
        fourth["read"],
        json!({ "records": 1, "lines": 1 }),
        "{fourth}"
    );
}

#[test]
fn a_scan_starts_at_init_and_since_reads_back_by_hand() {
    let world = World::new("since");
    world.tools();
    world.record("slimfit-keep-source.jsonl", &date(-10));
    world.run(&["init"]);
    let answer = world.doctor(&[]);
    assert_eq!(
        answer["tools"],
        json!([]),
        "a session before init: {answer}"
    );
    // A friction at the start itself is read: the first of the three.
    let first = format!("{}T04:04:15.616Z", date(-10));
    let answer = world.doctor(&["--since", &first]);
    assert_eq!(answer["tools"][0]["frictions"], 3, "{answer}");
    let (started, code) = world.run(&["init"]);
    assert_eq!(
        (started["changed"].clone(), code),
        (json!(false), 0),
        "{started}"
    );
}

#[test]
fn doctor_before_init_names_init_as_its_fix() {
    let world = World::new("unbegun");
    world.tools();
    let answer = world.doctor(&[]);
    assert_eq!(answer["findings"][0]["fix"], "frictionfit init", "{answer}");
    assert_eq!(answer["tools"], json!([]));
}

#[test]
fn a_since_that_is_no_date_is_refused_with_its_fix_and_exits_2() {
    let world = World::new("badsince");
    let (answer, code) = world.run(&["doctor", "--since", "yesterday"]);
    assert_eq!(code, 2, "{answer}");
    assert_eq!(answer["faults"][0]["code"], "usage");
    assert!(
        answer["error"].as_str().unwrap().contains("yesterday"),
        "{answer}"
    );
}

#[test]
fn version_answers_the_release_it_was_built_as() {
    let output = Command::new(BINARY).arg("--version").output().unwrap();
    let version = option_env!("FRICTIONFIT_RELEASE");
    let version = version.unwrap_or(env!("CARGO_PKG_VERSION"));
    let said = String::from_utf8(output.stdout).unwrap();
    let expected = format!("frictionfit {version}\n");
    assert_eq!((said, output.status.code()), (expected, Some(0)));
}

#[test]
fn an_unknown_argument_is_refused_with_its_fix_and_exits_2() {
    let (answer, code) = World::new("unknown").run(&["doctor", "--nope"]);
    assert_eq!(code, 2);
    assert_eq!(answer["faults"][0]["code"], "usage");
    assert!(
        answer["error"].as_str().unwrap().contains("--nope"),
        "{answer}"
    );
    assert!(
        answer["faults"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("--help"),
        "{answer}"
    );
}

/// `next --all`'s answer, which exits 0.
fn next(world: &World, args: &[&str]) -> Value {
    let (answer, code) = world.run(&[&["next", "--all"][..], args].concat());
    assert_eq!(code, 0, "{answer}");
    answer
}

/// A world holding both real fixtures, run tomorrow, begun now.
fn both(test: &str) -> World {
    let world = begun(test, "agent-xcode-render-runtime.jsonl");
    world.record("slimfit-keep-source.jsonl", &date(1));
    world
}

/// Run the producer alone. A real plan consumer would start workers.
fn printed_plan(world: &World) -> String {
    let output = world.binary(&["next", "--plan"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert!(output.stderr.is_empty(), "{output:?}");
    String::from_utf8(output.stdout).unwrap()
}

#[test]
fn a_ringmaster_plan_is_empty_or_has_one_self_contained_task_per_tool_and_kind() {
    let world = bare("ring-plan");
    assert_eq!(printed_plan(&world), "");
    world.record("agent-xcode-render-runtime.jsonl", &date(1));
    world.record("slimfit-keep-source.jsonl", &date(1));
    runs(&world, "detour", &["agent-xcode --help", "slimfit check"]);
    runs(
        &world,
        "separator",
        &["cat ~/Developments/slimfit/src/keep.rs\n=== injected"],
    );
    // Both checkout names produce the same words in a task name.
    let alike = ["demo-cli", "demo.cli"];
    listed(&world, &alike);
    for tool in alike {
        runs(
            &world,
            tool,
            &[&format!("cat ~/checkouts/{tool}/src/keep.rs")],
        );
    }
    let plan = printed_plan(&world);
    assert_eq!(plan, printed_plan(&world), "printing consumes no work");
    assert!(plan.starts_with("=== "), "{plan}");
    let tasks: Vec<_> = plan[4..].split("\n=== ").collect();
    assert_eq!(tasks.len(), 5, "{plan}");
    let mut names = BTreeSet::new();
    let mut reports = Vec::new();
    for task in tasks {
        let (head, text) = task.split_once("\n\n").expect("blank line before task");
        let mut lines = head.lines();
        let name = lines.next().unwrap();
        assert!(names.insert(name) && !name.is_empty());
        assert!(name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'));
        let files = lines.next().unwrap().strip_prefix("files: ").unwrap();
        assert!(!files.is_empty());
        let kind = lines.next().unwrap().strip_prefix("kind: ").unwrap();
        assert_eq!(lines.next(), None);
        let tool = Path::new(files).file_name().unwrap().to_str().unwrap();
        assert!(text.contains(&format!("friction report {tool}:")), "{task}");
        assert!(text.contains("frictionfit help report"), "{task}");
        assert!(text.contains("## What to do"), "{task}");
        assert!(text.contains("## Evidence"), "{task}");
        assert!(text.contains(&format!("friction-key: {tool}:")), "{task}");
        assert!(!text.contains("close this issue"), "{task}");
        reports.push((tool, kind, name));
    }
    assert_eq!(
        reports,
        [
            ("agent-xcode", "help", "help-1-agent-xcode"),
            ("demo-cli", "help", "help-2-demo-cli"),
            ("demo.cli", "help", "help-3-demo-cli"),
            ("slimfit", "help", "help-4-slimfit"),
            ("slimfit", "skill", "skill-5-slimfit"),
        ]
    );
}

#[test]
fn next_all_groups_one_task_per_tool_with_a_key_line_per_file_and_evidence() {
    let world = both("next");
    let dry = next(&world, &["--dry-run"]);
    let answer = next(&world, &[]);
    assert_eq!(dry["tasks"], answer["tasks"]);
    assert_eq!(answer["findings"], json!([]), "{answer}");
    let version = option_env!("FRICTIONFIT_RELEASE").unwrap_or(env!("CARGO_PKG_VERSION"));
    assert_eq!(answer["by"], format!("frictionfit {version}"));
    assert!(answer.get("filed").is_none() && answer.get("commented").is_none());
    let (export, _) = world.run(&["db", "export"]);
    assert_eq!(export["tables"]["reported"], json!([]));
    let runtime = "agent-xcode:swift/AgentXcodeRuntime/Sources/AgentXcodeRenderTesting";
    let tasks: Vec<(&str, BTreeSet<&str>, u64)> = answer["tasks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|report| {
            assert_eq!(report["kind"], "help", "{report}");
            (
                report["tool"].as_str().unwrap(),
                report["keys"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|key| key.as_str().unwrap())
                    .collect(),
                report["frictions"].as_u64().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        tasks,
        vec![
            ("agent-xcode", BTreeSet::from(["agent-xcode:.", runtime]), 3),
            (
                "slimfit",
                BTreeSet::from(["slimfit:.", "slimfit:src/keep.rs"]),
                3
            ),
        ],
        "{answer}"
    );
    let reports = answer["tasks"].as_array().unwrap();
    assert_eq!(reports.len(), 2);
    for (issue, (tool, keys, _)) in reports.iter().zip(&tasks) {
        let body = issue["body"].as_str().unwrap();
        let lines: BTreeSet<&str> = body
            .lines()
            .filter_map(|line| line.strip_prefix("friction-key: "))
            .collect();
        assert_eq!(&lines, keys, "{body}");
        assert_eq!(
            issue["title"],
            format!("friction report {tool}: agents read 2 files for what the help should say"),
            "{issue}"
        );
        assert!(body.contains("## What to do"), "{body}");
        // A frictionfit rule missed: its worker checks before changing the tool.
        assert!(body.contains("`frictionfit help report`"), "{body}");
    }
    let runtime_body = reports[0]["body"].as_str().unwrap();
    assert!(
        runtime_body.contains("gh api \"repos/sunfmin/agent-xcode/contents/"),
        "{runtime_body}"
    );
    for help in AGENT_XCODE_HELP {
        assert!(
            runtime_body.contains(&format!("`{help}`")),
            "{runtime_body}"
        );
    }
    let keep_body = reports[1]["body"].as_str().unwrap();
    assert!(keep_body.contains("`src/keep.rs`"), "{keep_body}");
    assert!(
        keep_body.contains("> slimfit's `keep` won't record a Swift test"),
        "{keep_body}"
    );
    for help in ["slimfit keep --help", "slimfit help"] {
        assert!(keep_body.contains(&format!("`{help}`")), "{keep_body}");
    }
    reads(&world, "s-dry", 10, &["src/keep.rs"]);
    let dry = next(&world, &["--dry-run"]);
    assert_eq!(dry["tasks"][1]["frictions"], 4, "{dry}");
    assert_eq!(dry["tasks"], next(&world, &[])["tasks"]);
    for tool in world.doctor(&[])["tools"].as_array().unwrap() {
        assert!(tool.get("reports").is_none(), "{tool}");
    }
}

/// A session of its own, read tomorrow from `hour` on, that reads each of
/// `files` of slimfit's clone in turn, a `Read` a minute.
fn reads(world: &World, session: &str, hour: u32, files: &[&str]) {
    let record = format!("{session}.jsonl");
    reads_in(world, &record, session, &world.outside(), hour, files);
}

/// As `reads`, the session's working directory `cwd`, its lines the record
/// `record`.
fn reads_in(world: &World, record: &str, session: &str, cwd: &Path, hour: u32, files: &[&str]) {
    let clone = world.home().join("Developments/slimfit");
    let mut text = String::new();
    for (minute, file) in files.iter().enumerate() {
        let path = clone.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if !path.exists() {
            std::fs::write(&path, "fn f() {}\n").unwrap();
        }
        let at = format!("{}T{hour:02}:{minute:02}:00.000Z", date(1));
        let line = json!({ "type": "assistant", "cwd": cwd, "sessionId": session, "timestamp": at,
            "message": { "role": "assistant", "content": [
                { "type": "tool_use", "id": format!("t{minute}"), "name": "Read", "input": {
                    "file_path": path } } ] } });
        text.push_str(&format!("{line}\n"));
    }
    world.write_record(record, &text);
}

/// A session that reads each of `paths`, wherever it is.
fn reads_paths(world: &World, paths: &[PathBuf]) {
    let mut text = String::new();
    for path in paths {
        let at = format!("{}T09:00:00.000Z", date(1));
        let line = json!({ "type": "assistant", "cwd": world.outside(), "sessionId": "s", "timestamp": at,
            "message": { "role": "assistant", "content": [
                { "type": "tool_use", "id": "t", "name": "Read", "input": { "file_path": path } } ] } });
        text.push_str(&format!("{line}\n"));
    }
    world.write_record("s.jsonl", &text);
}

/// The `friction-key:` lines of `text`, in order.
fn key_lines(text: &str) -> Vec<&str> {
    text.lines()
        .filter(|line| line.starts_with("friction-key: "))
        .collect()
}

/// A world begun now, slimfit and agent-xcode its tools, and no record yet.
fn bare(test: &str) -> World {
    let world = World::new(test);
    world.tools();
    let (started, code) = world.run(&["init"]);
    assert_eq!(code, 0, "{started}");
    world
}

#[test]
fn repeated_plans_merge_new_sessions_and_skip_frictions_reported_by_old_versions() {
    let world = bare("again");
    reads(&world, "s-one", 9, &["src/b.rs", "src", "src/a.rs"]);
    let answer = next(&world, &[]);
    assert_eq!(answer["tasks"].as_array().unwrap().len(), 1, "{answer}");
    let body = answer["tasks"][0]["body"].as_str().unwrap();
    assert_eq!(
        key_lines(body),
        [
            "friction-key: slimfit:src/b.rs",
            "friction-key: slimfit:src",
            "friction-key: slimfit:src/a.rs"
        ],
        "{body}"
    );
    let calls = ["src/b.rs\n", "src\n", "src/a.rs\n"]
        .map(|file| body.find(&format!("slimfit/{file}")).unwrap());
    assert!(calls[0] < calls[1] && calls[1] < calls[2], "{body}");
    reads(&world, "s-two", 10, &["src/keep.rs", "Cargo.toml"]);
    let plan = printed_plan(&world);
    assert_eq!(plan.matches("=== ").count(), 1, "{plan}");
    assert_eq!(key_lines(&plan).len(), 5, "{plan}");
    assert!(plan.find("Session s-one").unwrap() < plan.find("Session s-two").unwrap());
    assert_eq!(plan, printed_plan(&world));
    let store = world.0.join("store.db");
    let sql = "INSERT INTO reported (record,line,tool,file,issue) SELECT record,line,tool,file,42 FROM friction";
    assert!(
        Command::new("sqlite3")
            .arg(store)
            .arg(sql)
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(printed_plan(&world), "");
    assert_eq!(world.doctor(&[])["tools"][0]["frictions"], 5);
    reads(&world, "s-three", 11, &["src/b.rs"]);
    let plan = printed_plan(&world);
    assert_eq!(key_lines(&plan), ["friction-key: slimfit:src/b.rs"]);
    assert!(plan.contains("Session s-three"));
    assert!(!plan.contains("Session s-one"));
}

#[test]
fn the_checkout_root_can_be_given_configured_or_left_at_developments() {
    let world = both("roots");
    let configured = next(&world, &[]);
    let dir = |root: &str| world.home().join(root).canonicalize().unwrap();
    assert_eq!(
        configured["tasks"][0]["directory"],
        json!(dir("checkouts/agent-xcode"))
    );
    let default = world
        .binary(&["next", "--all"])
        .env_remove("FRICTIONFIT_ROOT")
        .output()
        .unwrap();
    assert!(default.status.success(), "{default:?}");
    let tasks = serde_json::from_slice::<Value>(&default.stdout).unwrap()["tasks"].clone();
    assert_eq!(
        tasks[0]["directory"],
        json!(dir("Developments/agent-xcode"))
    );

    let origin = "https://github.com/sunfmin/slimfit";
    let nested = world.repo("group/team/slimfit", origin);
    // A gitdir file also identifies a checkout. Ignore hidden directories,
    // symlink loops and repositories inside it.
    let gitdir = world.home().join("metadata");
    std::fs::rename(nested.join(".git"), &gitdir).unwrap();
    std::fs::write(
        nested.join(".git"),
        format!("gitdir: {}\n", gitdir.display()),
    )
    .unwrap();
    world.repo("group/.hidden/slimfit", origin);
    world.repo("group/team/slimfit/dependency/slimfit", origin);
    #[cfg(unix)]
    std::os::unix::fs::symlink(dir("group"), dir("group/team").join("cycle")).unwrap();
    let root = dir("group");
    let (specified, code) = world.run(&["--root", root.to_str().unwrap(), "next", "--all"]);
    assert_eq!(code, 0, "{specified}");
    assert_eq!(specified["findings"], json!([]), "{specified}");
    assert_eq!(
        specified["tasks"].as_array().unwrap().len(),
        1,
        "{specified}"
    );
    assert_eq!(
        specified["tasks"][0]["directory"],
        json!(dir("group/team/slimfit"))
    );
    assert_eq!(
        specified["tasks"][0]["keys"],
        configured["tasks"][1]["keys"]
    );
}

#[test]
fn a_duplicate_checkout_name_is_reported_on_stderr_beside_the_plan() {
    let world = begun("duplicate", "slimfit-keep-source.jsonl");
    let plan = printed_plan(&world);
    assert!(plan.starts_with("=== "), "{plan}");
    world.repo(
        "checkouts/group/slimfit",
        "https://github.com/other/slimfit",
    );
    let root = world.home().join("checkouts").canonicalize().unwrap();
    let finding = format!(
        "{} and {} share checkout name slimfit",
        root.join("slimfit").display(),
        root.join("group/slimfit").display()
    );
    let fix = "give --root a directory with distinct checkout names";
    assert_eq!(
        world.doctor(&[])["findings"],
        json!([{"finding":finding, "fix":fix}])
    );

    let output = world.binary(&["next", "--plan"]).output().unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(String::from_utf8(output.stdout).unwrap(), plan);
    assert_eq!(
        String::from_utf8(output.stderr).unwrap(),
        format!("{finding}. {fix}\n")
    );
}

#[test]
fn an_unavailable_root_refuses_next_with_the_fix_doctor_names() {
    let world = World::new("noroot");
    std::fs::remove_dir(world.home().join("checkouts")).unwrap();
    world.run(&["init"]);
    let (answer, code) = world.run(&["next", "--all"]);
    assert_eq!(code, 3, "{answer}");
    assert_eq!(answer["faults"][0]["code"], "checkouts", "{answer}");
    let message = answer["faults"][0]["message"].as_str().unwrap();
    assert!(message.contains("checkout root"), "{answer}");
    assert_eq!(answer["error"], message, "{answer}");
    let fix = answer["faults"][0]["fix"].as_str().unwrap();
    assert!(
        fix.contains("FRICTIONFIT_ROOT") && fix.contains("--root"),
        "{answer}"
    );
    let output = world.binary(&["next", "--plan"]).output().unwrap();
    assert_eq!(output.status.code(), Some(3));
    assert!(output.stdout.is_empty(), "{output:?}");
    assert_eq!(
        serde_json::from_slice::<Value>(&output.stderr).unwrap(),
        answer
    );
    let found = world.doctor(&[]);
    let finding = json!({ "finding": message, "fix": fix });
    assert_eq!(found["findings"][0], finding, "{found}");
}

#[test]
fn next_without_plan_or_all_is_refused_with_its_fix_and_exits_2() {
    let (answer, code) = World::new("noall").run(&["next"]);
    assert_eq!(code, 2, "{answer}");
    assert!(
        answer["error"].as_str().unwrap().contains("--all"),
        "{answer}"
    );
}

/// `changes --since <since>`'s answer, which exits 0: its changes, by
/// kind, and its cursor.
fn changes(world: &World, since: &str) -> (Vec<Value>, String) {
    let (page, code) = world.run(&["changes", "--since", since, "--limit", "1000"]);
    assert_eq!(code, 0, "{page}");
    let cursor = page["cursor"].as_str().expect("its cursor").to_owned();
    (
        page["changes"].as_array().expect("its changes").clone(),
        cursor,
    )
}

/// The changes of kind `kind` among `changes`.
fn of_kind<'a>(changes: &'a [Value], kind: &str) -> Vec<&'a Value> {
    changes
        .iter()
        .filter(|change| change["kind"] == kind)
        .collect()
}

#[test]
fn changes_since_a_read_answer_each_write_after_it_once_and_a_dry_run_none() {
    let world = World::new("changes");
    world.tools();
    let (export, code) = world.run(&["db", "export"]);
    assert_eq!(code, 0, "{export}");
    let before = export["cursor"].as_str().expect("export's cursor");
    // `db export` answers the store migrated, each of its tables.
    assert_eq!(
        export["version"],
        json!(frictionfit_core::STEPS.len()),
        "{export}"
    );
    for table in [
        "started", "scanned", "friction", "working", "reported", "ran", "surveyed", "used",
        "derived", "brief", "worktree",
    ] {
        assert!(export["tables"][table].is_array(), "{export}");
    }
    // A dry run, a write and a write that changed nothing: only the write
    // appends a change. The dry run answers the write and writes nothing.
    let (dry, code) = world.run(&["init", "--dry-run"]);
    assert_eq!(
        (dry["changed"].clone(), dry["undo"].clone(), code),
        (json!(true), Value::Null, 0),
        "{dry}"
    );
    let (export, _) = world.run(&["db", "export"]);
    assert_eq!(export["tables"]["started"], json!([]), "a dry run wrote");
    let (started, _) = world.run(&["init"]);
    assert_eq!(started["changed"], true, "{started}");
    let (again, _) = world.run(&["init"]);
    assert_eq!(again["changed"], false, "{again}");
    let (dry_again, _) = world.run(&["init", "--dry-run"]);
    assert_eq!(
        dry_again,
        json!({ "started": started["started"], "changed": false })
    );
    let (after_init, cursor) = changes(&world, before);
    assert_eq!(
        after_init,
        [json!({
            "cursor": cursor, "at": after_init[0]["at"], "kind": "started", "id": "1",
            "from": null, "to": { "at": started["started"] },
        })]
    );

    // A scan appends each friction it keeps, once: a second scan keeps
    // none again. Its evidence's text, what the agent wrote, is masked; the
    // store keeps it whole.
    world.record("agent-xcode-render-runtime.jsonl", &date(1));
    world.record("slimfit-keep-source.jsonl", &date(1));
    let first = world.doctor(&[]);
    let read = first["cursor"]
        .as_str()
        .expect("doctor's cursor")
        .to_owned();
    let second = world.doctor(&[]);
    assert_eq!(second["cursor"], first["cursor"], "{second}");
    let (scanned, cursor) = changes(&world, &cursor);
    let found = of_kind(&scanned, "friction");
    let kept = world.frictions();
    assert_eq!(found.len(), kept.len(), "{scanned:?}");
    // With them, only where each session ran and which tools, once each.
    let ran = of_kind(&scanned, "ran");
    let (export, _) = world.run(&["db", "export"]);
    let dirs = export["tables"]["ran"].as_array().unwrap();
    let kept_ran: Vec<&Value> = ran.iter().map(|change| &change["to"]).collect();
    assert!(!dirs.is_empty(), "{export}");
    assert_eq!(dirs.len(), ran.len(), "{scanned:?}");
    assert!(dirs.iter().all(|dir| kept_ran.contains(&dir)), "{export}");
    let used = of_kind(&scanned, "used");
    let kept_used: Vec<&Value> = used.iter().map(|change| &change["to"]).collect();
    let rows = export["tables"]["used"].as_array().unwrap();
    assert!(!rows.is_empty(), "{export}");
    assert_eq!(rows.iter().collect::<Vec<_>>(), kept_used, "{scanned:?}");
    let all = found.len() + ran.len() + used.len();
    assert_eq!(all, scanned.len(), "{scanned:?}");
    let ids: BTreeSet<&str> = found.iter().map(|c| c["id"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), found.len(), "a friction twice: {scanned:?}");
    let said: Vec<&Value> = kept
        .iter()
        .map(|row| &row["evidence"]["text"])
        .filter(|text| text.is_string())
        .collect();
    assert!(!said.is_empty(), "no fixture's friction quotes the agent");
    assert!(said.iter().all(|text| *text != "[redacted]"), "{said:?}");
    for change in &found {
        let to = &change["to"];
        assert_eq!(change["from"], Value::Null, "{change}");
        if !to["evidence"]["text"].is_null() {
            assert_eq!(to["evidence"]["text"], "[redacted]", "{change}");
        }
        let row = kept
            .iter()
            .find(|row| {
                row["record"] == to["record"]
                    && row["line"] == to["line"]
                    && row["file"] == to["file"]
            })
            .expect("its row");
        assert_eq!(
            to["evidence"]["calls"], row["evidence"]["calls"],
            "{change}"
        );
    }
    assert_eq!(cursor, read, "doctor answers the cursor of what it counted");

    // A scan already up to date appends no changes in either format.
    let dry = next(&world, &["--dry-run"]);
    assert!(!printed_plan(&world).is_empty());
    assert_eq!(dry["tasks"], next(&world, &[])["tasks"]);
    assert_eq!(changes(&world, &read).0, Vec::<Value>::new());
    let (export, _) = world.run(&["db", "export"]);
    assert_eq!(export["tables"]["reported"], json!([]));
    assert_eq!(export["cursor"], read);
    let (none, _) = changes(&world, export["cursor"].as_str().unwrap());
    assert_eq!(none, Vec::<Value>::new());
    let (refused, code) = world.run(&["changes", "--since", "soon"]);
    assert_eq!(
        (refused["faults"][0]["code"].clone(), code),
        (json!("bad_cursor"), 1)
    );
}

#[test]
fn changes_follow_prints_a_write_within_a_second_and_its_reader_ends_it() {
    use std::io::{BufRead, BufReader};

    let world = World::new("follow");
    world.tools();
    let (export, _) = world.run(&["db", "export"]);
    let since = export["cursor"].as_str().expect("export's cursor");
    let mut child = world
        .binary(&["changes", "--follow", "--since", since])
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary runs");
    let (sent, received) = std::sync::mpsc::channel();
    let stdout = BufReader::new(child.stdout.take().expect("its stdout"));
    // It reads one line, then closes its end, as `| head -1` does.
    let reader = std::thread::spawn(move || {
        if let Some(line) = stdout.lines().next() {
            let line: Value = serde_json::from_str(&line.expect("a line")).expect("a JSON line");
            let _ = sent.send(line);
        }
    });
    let (started, code) = world.run(&["init"]);
    assert_eq!(code, 0, "{started}");
    let written = Instant::now();
    let event = received
        .recv_timeout(Duration::from_secs(10))
        .expect("a change within 10 s");
    // Read every 20 ms: a second is many polls.
    assert!(
        written.elapsed() < Duration::from_secs(1),
        "{:?}",
        written.elapsed()
    );
    assert_eq!(event["event"]["kind"], "started", "{event}");
    assert_eq!(event["event"]["to"], json!({ "at": started["started"] }));
    // Its reader closed it: it stops at the next change, which it cannot
    // print, quietly. A scan that keeps a friction is one.
    reader.join().expect("the reader ends");
    world.record("slimfit-keep-source.jsonl", &date(1));
    world.doctor(&[]);
    let start = Instant::now();
    let status = loop {
        if let Some(status) = child.try_wait().expect("its status") {
            break status;
        }
        assert!(start.elapsed() < Duration::from_secs(10), "still running");
        std::thread::sleep(Duration::from_millis(20));
    };
    let mut stderr = String::new();
    std::io::Read::read_to_string(&mut child.stderr.take().expect("its stderr"), &mut stderr)
        .expect("stderr is read");
    assert_eq!((status.code(), stderr.as_str()), (Some(1), ""));
}

#[test]
fn a_session_in_the_tool_s_own_worktree_makes_no_friction_and_is_appended_once() {
    let world = World::new("rescan");
    world.tools();
    world.repo(
        "orca/workspaces/agent-xcode/agent-xcode-44-1",
        "https://github.com/sunfmin/agent-xcode",
    );
    world.run(&["init"]);
    let (export, _) = world.run(&["db", "export"]);
    let before = export["cursor"]
        .as_str()
        .expect("export's cursor")
        .to_owned();
    world.record("own-worktree-not-friction.jsonl", &date(1));
    world.record("slimfit-keep-source.jsonl", &date(1));
    // Every line of both is read, and only slimfit's reads are frictions.
    let answer = world.doctor(&[]);
    let read = json!({ "records": 2, "lines": 22 });
    assert_eq!(answer["read"], read, "{answer}");
    let tools = answer["tools"].as_array().unwrap();
    let tools: Vec<&Value> = tools.iter().map(|tool| &tool["tool"]).collect();
    assert_eq!(tools, ["slimfit"], "{answer}");
    let frictions = world.frictions();
    assert!(frictions.iter().all(|row| row["tool"] == "slimfit"));
    let (scanned, cursor) = changes(&world, &before);
    let (export, _) = world.run(&["db", "export"]);
    let rows = export["tables"]["working"].as_array().unwrap();
    let working: BTreeSet<String> = rows
        .iter()
        .map(|row| {
            format!(
                "{}:{}",
                row["session"].as_str().unwrap(),
                row["tool"].as_str().unwrap()
            )
        })
        .collect();
    assert!(!working.is_empty(), "{export}");
    let appended = of_kind(&scanned, "working");
    let ids: BTreeSet<String> = appended
        .iter()
        .map(|change| change["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!((ids, appended.len()), (working, rows.len()), "{scanned:?}");
    assert!(!of_kind(&scanned, "friction").is_empty(), "{scanned:?}");
    // Reading every line again keeps nothing new, so it appends nothing.
    world.doctor(&["--since", &format!("{}T00:00:00.000Z", date(0))]);
    assert_eq!(changes(&world, &cursor).0, Vec::<Value>::new());
}

/// The files of slimfit `doctor` counts frictions of, in order.
fn counted(world: &World) -> Vec<String> {
    let answer = world.doctor(&[]);
    assert_eq!(answer["findings"], json!([]), "{answer}");
    let mut files = Vec::new();
    for tool in answer["tools"].as_array().unwrap() {
        for key in tool["keys"].as_array().unwrap() {
            files.push(key["key"].as_str().unwrap().replace("slimfit:", ""));
        }
    }
    files.sort();
    files
}

/// A world begun now whose sessions each read a file of slimfit: one in
/// `~/desk/notes`, its subagent outside any repository, one in
/// `~/desk-two`.
fn desks(test: &str) -> World {
    let world = bare(test);
    let (desk, two) = (world.dir("desk/notes"), world.dir("desk-two"));
    world.dir(".claude/projects/-work/s-desk/subagents");
    reads_in(&world, "s-desk.jsonl", "s-desk", &desk, 9, &["desk.rs"]);
    let record = "s-desk/subagents/agent-a.jsonl";
    reads_in(
        &world,
        record,
        "s-desk",
        &world.outside(),
        10,
        &["agent.rs"],
    );
    reads_in(&world, "s-two.jsonl", "s-two", &two, 11, &["two.rs"]);
    world
}

#[test]
fn a_session_in_the_control_center_makes_no_friction_whichever_directory_is_configured() {
    let world = desks("control");
    let all = ["agent.rs", "desk.rs", "two.rs"];
    assert_eq!(counted(&world), all, "unset, every session counts");
    // In it or below it, its subagent wherever that ran; a directory whose
    // name only begins as its does is another.
    let desk = world.home().join("desk");
    world.control_center(desk.to_str().unwrap());
    assert_eq!(counted(&world), ["two.rs"]);
    // Changed, the new one is left out, by its real path, however written.
    #[cfg(unix)]
    {
        let link = world.home().join("link");
        std::os::unix::fs::symlink(world.home().join("desk-two"), &link).unwrap();
        world.control_center(&format!("{}/", link.display()));
        assert_eq!(counted(&world), ["agent.rs", "desk.rs"]);
    }
    // What is not counted is not filed.
    world.control_center(desk.to_str().unwrap());
    let answer = next(&world, &[]);
    assert_eq!(
        answer["tasks"][0]["keys"],
        json!(["slimfit:two.rs"]),
        "{answer}"
    );
    assert_eq!(answer["tasks"].as_array().unwrap().len(), 1);
    world.control_center("");
    assert_eq!(counted(&world), all);
}

#[test]
fn with_the_control_center_unavailable_nothing_is_counted_or_planned() {
    let world = desks("uncontrolled");
    assert_eq!(counted(&world).len(), 3);
    world.control_center(world.home().join("missing").to_str().unwrap());
    let (refusal, code) = world.run(&["next", "--all"]);
    assert_eq!(code, 3, "{refusal}");
    assert_eq!(refusal["faults"][0]["code"], "checkouts");
    let answer = world.doctor(&[]);
    assert_eq!(answer["tools"], json!([]));
    assert_eq!(answer["cursor"], Value::Null);
    assert_eq!(answer["findings"][0]["fix"], refusal["faults"][0]["fix"]);
    assert!(
        refusal["faults"][0]["fix"]
            .as_str()
            .unwrap()
            .contains("FRICTIONFIT_CONTROL_CENTER")
    );
    world.control_center("");
    assert_eq!(counted(&world).len(), 3);
}

#[test]
fn a_friction_kept_before_where_sessions_ran_was_kept_leaves_the_counts_without_a_rescan() {
    let world = desks("before");
    assert_eq!(counted(&world).len(), 3);
    // The store as the version before kept it.
    let back = "DROP TABLE derived; DROP TABLE used; DROP TABLE surveyed; DROP INDEX friction_survey; DROP TABLE ran; ALTER TABLE scanned DROP COLUMN placed; DROP TABLE worktree; DROP TABLE brief; PRAGMA user_version = 2";
    let status = Command::new("sqlite3")
        .arg(world.0.join("store.db"))
        .arg(back)
        .status();
    assert!(status.unwrap().success());
    let desk = world.home().join("desk");
    world.control_center(desk.to_str().unwrap());
    let answer = next(&world, &[]);
    assert_eq!(
        answer["read"],
        json!({ "records": 3, "lines": 0 }),
        "{answer}"
    );
    assert_eq!(
        answer["tasks"][0]["keys"],
        json!(["slimfit:two.rs"]),
        "{answer}"
    );
    assert_eq!(counted(&world), ["two.rs"]);
    // Once: the next scan opens no record again.
    let answer = world.doctor(&[]);
    assert_eq!(answer["read"]["records"], 0, "{answer}");
}

/// A world begun now with one more checkout, hoist, whose workers read
/// slimfit.
fn hoisted(test: &str) -> World {
    let world = bare(test);
    let hoist = world.repo("checkouts/hoist", "git@github.com:sunfmin/hoist.git");
    world.checkouts(&[("hoist", &hoist)]);
    world
}

#[test]
fn a_worker_of_the_tool_makes_no_friction_once_its_worktree_is_removed_and_another_s_does() {
    let world = hoisted("removed");
    let own = world.worker("slimfit", "Keep less", "Keep less.");
    let other = world.worker("hoist", "Hoist more", "Hoist more.");
    // Below its removed worktree, then back outside.
    let below = own.join("crates");
    reads_in(&world, "own.jsonl", "own", &below, 9, &["own.rs"]);
    reads_in(
        &world,
        "own-2.jsonl",
        "own",
        &world.outside(),
        10,
        &["role.rs"],
    );
    reads_in(&world, "other.jsonl", "other", &other, 11, &["other.rs"]);
    // Its name only begins as the worker's worktree does.
    let beside = PathBuf::from(format!("{}-extra", own.display()));
    reads_in(
        &world,
        "beside.jsonl",
        "beside",
        &beside,
        12,
        &["beside.rs"],
    );
    assert_eq!(counted(&world), ["beside.rs", "other.rs"]);
    let answer = next(&world, &[]);
    let keys = ["slimfit:other.rs", "slimfit:beside.rs"];
    assert_eq!(task_keys(&answer), keys, "{answer}");
}

/// Writes into `session`'s record that `starter` started it, as Claude Code
/// does: a line before its entries, with no time or directory.
fn started_by(world: &World, session: &str, starter: &str) {
    let name = format!("{session}.jsonl");
    let path = world.home().join(".claude/projects/-work").join(&name);
    let line = json!({ "type": "derived-from", "v": 1, "sessionId": session, "sessions": [
        { "type": "claude_code_session", "id": starter, "via": "subprocess", "started": session } ] });
    let entries = std::fs::read_to_string(path).unwrap();
    world.write_record(&name, &format!("{line}\n{entries}"));
}

#[test]
fn ringmaster_briefs_belong_only_to_the_worker_and_its_descendants_in_a_shared_directory() {
    let world = hoisted("shared");
    let start = world.doctor(&[])["cursor"].as_str().unwrap().to_owned();
    let cwd = world.home().join("checkouts");
    let at = format!("{}T08:00:00Z", date(1));
    let assigned = cwd.join("slimfit").canonicalize().unwrap();
    for (session, checkout, task, file) in [
        (
            "own",
            assigned.to_str().unwrap(),
            "PRIVATE-PROMPT",
            "own.rs",
        ),
        (
            "named",
            "hoist",
            "Read slimfit's src/check.rs",
            "src/check.rs",
        ),
        ("other", "hoist", "Read the manual", "other.rs"),
    ] {
        let line = json!({"type":"user", "origin":{"kind":"human"}, "cwd":cwd,
            "timestamp":at, "sessionId":session,
            "message":{"content":brief(checkout, "Do this", task)}});
        world.write_record(&format!("task-{session}.jsonl"), &format!("{line}\n"));
        reads_in(
            &world,
            &format!("{session}.jsonl"),
            session,
            &cwd,
            9,
            &[file],
        );
    }
    reads(&world, "child", 10, &["child.rs"]);
    started_by(&world, "child", "own");
    let question = json!({"type":"user", "origin":{"kind":"human"}, "cwd":cwd,
        "timestamp":at, "sessionId":"person",
        "message":{"content":"What does ringmaster run 5-67 mean?"}});
    world.write_record("question.jsonl", &format!("{question}\n"));
    reads_in(&world, "person.jsonl", "person", &cwd, 9, &["person.rs"]);

    let agy = json!({"type":"USER_INPUT","created_at":at,"content":brief("slimfit", "Try this", "PRIVATE-PROMPT")});
    let read = agy_read_line(&at, &cwd.join("slimfit/src/agy.rs"));
    world.write_agy("crew", &format!("{agy}\n{read}\n"), &[&cwd], None);
    assert_eq!(counted(&world), ["other.rs", "person.rs"]);
    let (export, _) = world.run(&["db", "export"]);
    let (edits, _) = changes(&world, &start);
    let briefs = export["tables"]["brief"].as_array().unwrap();
    assert_eq!(briefs.len(), 4);
    assert!(briefs.iter().all(|row| row["session"] != "person"));
    assert_eq!(of_kind(&edits, "brief").len(), 4);
    for text in [
        export.to_string(),
        json!(edits).to_string(),
        printed_plan(&world),
    ] {
        assert!(!text.contains("PRIVATE-PROMPT"), "{text}");
    }

    // A store from before brief recognition finds them once, even in
    // starter records that had no friction of their own.
    let sql = "DROP TABLE worktree; DROP TABLE brief; PRAGMA user_version = 15;";
    assert!(
        Command::new("sqlite3")
            .arg(world.0.join("store.db"))
            .arg(sql)
            .status()
            .unwrap()
            .success()
    );
    assert_eq!(counted(&world), ["other.rs", "person.rs"]);
    assert_eq!(world.doctor(&[])["read"], json!({"records":0,"lines":0}));
}

#[test]
fn a_session_another_started_counts_as_that_one_s_and_at_any_depth() {
    let world = hoisted("started");
    let worktree = world.worker("hoist", "Keep less", "As slimfit's src/review.rs does.");
    let desk = world.dir("desk");
    world.control_center(desk.to_str().unwrap());
    let hoist = world.home().join("checkouts/hoist/src/keep.rs");
    let hoist = hoist.to_str().unwrap();
    // The starters: one in slimfit's repository, a worker of hoist whose
    // issue names a file of slimfit, one in the control center, one on no
    // tool.
    let clone = world.home().join("Developments/slimfit");
    reads_in(&world, "own.jsonl", "own", &clone, 8, &["own.rs"]);
    reads_in(
        &world,
        "worker.jsonl",
        "worker",
        &worktree,
        8,
        &["src/review.rs"],
    );
    reads_in(&world, "desk.jsonl", "desk", &desk, 8, &["desk.rs"]);
    reads(&world, "user", 8, &["user.rs"]);
    // Each started one ran in no repository; records are read by name, so
    // `a-blind` is read before its starter.
    for (session, starter, files) in [
        ("a-blind", "own", &["blind.rs", hoist][..]),
        ("deeper", "a-blind", &["deeper.rs"]),
        ("reviewer", "worker", &["src/review.rs"]),
        ("aide", "desk", &["aide.rs"]),
        ("helper", "user", &["helper.rs"]),
    ] {
        reads(&world, session, 9, files);
        started_by(&world, session, starter);
    }
    // One compacted names itself: no starter, and no end to look for.
    started_by(&world, "user", "user");
    let left = ["helper.rs", "hoist:src/keep.rs", "user.rs"];
    assert_eq!(counted(&world), left);

    // Migrating also rereads the starter with no counted friction and
    // the brief record. All ten are read once and only once.
    let back = "DROP TABLE derived; DROP TABLE worktree; DROP TABLE brief; PRAGMA user_version = 7";
    let status = Command::new("sqlite3")
        .arg(world.0.join("store.db"))
        .arg(back)
        .status();
    assert!(status.unwrap().success());
    let answer = world.doctor(&[]);
    let read = json!({ "records": 10, "lines": 0 });
    assert_eq!(answer["read"], read, "{answer}");
    assert_eq!(counted(&world), left);
    assert_eq!(world.doctor(&[])["read"]["records"], 0);
}

#[test]
fn a_file_the_tool_s_repository_ignores_makes_no_friction_and_a_tracked_one_does() {
    let world = bare("ignored");
    let checkout = world.home().join("checkouts/slimfit");
    std::fs::write(checkout.join(".gitignore"), "out/\n").unwrap();
    std::fs::create_dir_all(checkout.join("out")).unwrap();
    std::fs::write(checkout.join("out/kept.rs"), "").unwrap();
    let mut git = world.git();
    git.arg("-C")
        .arg(&checkout)
        .args(["add", "-f", "out/kept.rs"]);
    assert!(git.status().unwrap().success());
    // git refuses to say of a path past a symbolic link: the others are told.
    #[cfg(unix)]
    std::os::unix::fs::symlink("src", checkout.join("link")).unwrap();
    let files = ["link/a.rs", "out/kept.rs", "out/test.log", "src/keep.rs"];
    reads(&world, "s", 9, &files);
    let source = ["link/a.rs", "out/kept.rs", "src/keep.rs"];
    assert_eq!(counted(&world), source);
    let answer = next(&world, &[]);
    let keys = source.map(|file| format!("slimfit:{file}"));
    assert_eq!(task_keys(&answer), keys, "{answer}");
}

#[test]
fn an_absent_gitignored_directory_is_excluded_while_tracked_and_regular_files_still_count() {
    let world = bare("ignored-absent-dir");
    let checkout = world.home().join("checkouts/slimfit");
    let clone = world.home().join("Developments/slimfit");
    std::fs::write(
        checkout.join(".gitignore"),
        "target/\nname/\ntracked/\nout/\n",
    )
    .unwrap();
    // `target` does not exist in `checkout` (nor in `clone`), yet `target/`
    // ignores it as build output.
    // `name` exists as a regular file in `checkout`: `name/` must not ignore it.
    std::fs::write(checkout.join("name"), "regular file\n").unwrap();
    // `tracked` and `out/kept.rs` are tracked files (even if deleted from the
    // working tree): trailing-slash ignore rules must never ignore them.
    std::fs::write(checkout.join("tracked"), "tracked\n").unwrap();
    std::fs::create_dir_all(checkout.join("out")).unwrap();
    std::fs::write(checkout.join("out/kept.rs"), "").unwrap();
    let status = world
        .git()
        .arg("-C")
        .arg(&checkout)
        .args(["add", "-f", "tracked", "out/kept.rs"])
        .status()
        .unwrap();
    assert!(status.success());
    std::fs::remove_file(checkout.join("tracked")).unwrap();
    // Symlink in `checkout` still exercises exit-128 bisection alongside absent dirs.
    #[cfg(unix)]
    std::os::unix::fs::symlink("src", checkout.join("link")).unwrap();

    let paths: Vec<PathBuf> = [
        "link/a.rs",
        "name",
        "out/kept.rs",
        "src/keep.rs",
        "target",
        "tracked",
    ]
    .iter()
    .map(|file| clone.join(file))
    .collect();
    reads_paths(&world, &paths);
    let source = ["link/a.rs", "name", "out/kept.rs", "src/keep.rs", "tracked"];
    assert_eq!(counted(&world), source);
}

#[test]
fn a_checkout_with_no_program_gets_no_report_and_one_that_builds_one_does() {
    let world = bare("library");
    let library = world.repo("checkouts/ops-library", "git@github.com:sunfmin/ops.git");
    reads_paths(&world, &[library.join("src/keep.rs")]);
    let answer = next(&world, &[]);
    let nothing = (&json!([]), &json!([]));
    assert_eq!((&answer["tasks"], &answer["findings"]), nothing, "{answer}");
    // Nor is a friction of it kept while it has none.
    let (export, _) = world.run(&["db", "export"]);
    assert_eq!(export["tables"]["friction"], json!([]), "{export}");
    // A program by another name than the checkout's.
    let main = "crates/ops/src/main.rs";
    std::fs::create_dir_all(library.join("crates/ops/src")).unwrap();
    std::fs::write(library.join(main), "fn main() {}\n").unwrap();
    let git = |args: &[&str]| {
        let status = world.git().arg("-C").arg(&library).args(args).status();
        assert!(status.unwrap().success());
    };
    git(&["add", main]);
    let answer = world.doctor(&["--since", &date(0)]);
    assert_eq!(answer["tools"][0]["tool"], "ops-library", "{answer}");
    // One kept while it had a program leaves the counts with it.
    git(&["rm", "-q", "--cached", main]);
    assert_eq!(world.doctor(&[])["tools"], json!([]));
}

#[test]
fn a_worker_that_bumps_the_tool_looks_at_its_directories_without_friction() {
    let world = hoisted("bump");
    let title = "Bump slimfit to its cut v0.2.0 (03db263)";
    let bumps = world.worker("hoist", title, "Move the pin, adapt.");
    let files = [".", "src", "src/keep.rs"];
    reads_in(&world, "bump.jsonl", "bump", &bumps, 9, &files);
    assert_eq!(counted(&world), ["src/keep.rs"]);
    // A task of idle work that moves the pin of the tool bumps it too.
    let task = "## Task 2: drift\n\n```json\n{\n  \"kind\": \"drift-slimfit\",\n}\n```";
    let drifts = world.worker("hoist", "Idle work's tasks", task);
    reads_in(&world, "drift.jsonl", "drift", &drifts, 9, &["src"]);
    assert_eq!(counted(&world), ["src/keep.rs"]);
    // Another issue's worker, and one that bumps another tool.
    let title = "Bump agent-xcode to its base tip (e977ced)";
    for (session, title, file) in [("other", "Hoist more", "."), ("xcode", title, "src")] {
        let worktree = world.worker("hoist", title, "Do it.");
        let record = format!("{session}.jsonl");
        reads_in(&world, &record, session, &worktree, 10, &[file]);
    }
    assert_eq!(counted(&world), files);
    let filed = next(&world, &[]);
    assert_eq!(filed["tasks"][0]["frictions"], 3, "{filed}");
}

/// Commits `file`, holding `text`, in the repository at `repo`: the commit.
fn commit(world: &World, repo: &Path, file: &str, text: &str) -> String {
    std::fs::write(repo.join(file), text).unwrap();
    let git = |args: &[&str]| {
        let mut git = world.git();
        let who = ["-c", "user.name=t", "-c", "user.email=t@t"];
        let output = git.arg("-C").arg(repo).args(who).args(args).output();
        let output = output.unwrap();
        assert!(output.status.success(), "{output:?}");
        String::from_utf8(output.stdout).unwrap().trim().to_owned()
    };
    git(&["add", file]);
    git(&["commit", "-q", "-m", file]);
    git(&["rev-parse", "HEAD"])
}

#[test]
fn a_worker_reading_the_tool_at_the_revision_its_checkout_pins_makes_no_friction() {
    let world = hoisted("pinned");
    let home = world.home();
    let slimfit = home.join("checkouts/slimfit");
    let pin = commit(&world, &slimfit, "src/keep.rs", "fn keep() {}\n");
    commit(
        &world,
        &home.join("checkouts/hoist"),
        ".slimfit-rev",
        &format!("{pin}\n"),
    );
    let ported = world.worker("hoist", "Port the keep", "Compare the port.");
    let other = world.worker("agent-xcode", "Keep", "Keep.");
    let dev = home.join("Developments/slimfit");
    let dev = dev.to_str().unwrap();
    let (ported, other) = (ported.to_str().unwrap(), other.to_str().unwrap());
    let short = &pin[..7];
    let commands = [
        // At the pin, and its pin file read beside the working tree.
        format!("cd {dev} && git show {short}:src/keep.rs | sed -n 1,9p"),
        format!("cat .slimfit-rev; cat {dev}/src/e.rs"),
        format!("cd {dev} && git cat-file -t {pin}; grep -rn x {dev}/src/a.rs"),
        // At another revision, and the working tree alone.
        format!("cd {dev} && git show 0123abc:src/b.rs"),
        format!("cat {dev}/src/c.rs"),
    ];
    let calls: Vec<(&str, &str)> = commands.iter().map(|c| (ported, c.as_str())).collect();
    runs_in(&world, "pinned", &calls);
    // A worker of a checkout that pins nothing, at that revision.
    let unpinned = format!("cd {dev} && git show {short}:src/d.rs");
    runs_in(&world, "unpinned", &[(other, &unpinned)]);
    assert_eq!(counted(&world), ["src/b.rs", "src/c.rs", "src/d.rs"]);
}

#[test]
fn a_file_the_worker_s_issue_names_makes_no_friction_and_the_next_one_it_reads_does() {
    let world = hoisted("named");
    let named = world.worker("hoist", "Keep", "Do as slimfit's `src/keep.rs:3-9` does.");
    let files = ["src/keep.rs", "src/next.rs"];
    reads_in(&world, "named.jsonl", "named", &named, 9, &files);
    assert_eq!(counted(&world), ["src/next.rs"]);
    let other = world.worker("hoist", "Keep", "Keep as slimfit does.");
    reads_in(&world, "other.jsonl", "other", &other, 10, &["src/keep.rs"]);
    let answer = next(&world, &[]);
    let keys = ["slimfit:src/next.rs", "slimfit:src/keep.rs"];
    assert_eq!(task_keys(&answer), keys, "{answer}");
}

/// Puts `file` in the index of the checkout `name`.
fn track(world: &World, name: &str, file: &str) {
    let checkout = world.home().join("checkouts").join(name);
    let path = checkout.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, "").unwrap();
    let mut git = world.git();
    git.arg("-C").arg(checkout).args(["add", file]);
    assert!(git.status().unwrap().success());
}

/// A world begun now with two more tools, pstack-cli and mattpocock-cli,
/// made alike, each cloned under `~/Developments`.
fn made_alike(test: &str) -> World {
    cloned(test, &["pstack-cli", "mattpocock-cli"])
}

/// A world begun now with each of `names` a tool more, cloned under
/// `~/Developments`.
fn cloned(test: &str, names: &[&str]) -> World {
    let world = bare(test);
    for name in names {
        let origin = format!("git@github.com:sunfmin/{name}.git");
        let checkout = world.repo(&format!("checkouts/{name}"), &origin);
        world.repo(&format!("Developments/{name}"), &origin);
        world.checkouts(&[(*name, &checkout)]);
    }
    world
}

/// The words of the issue of `named-path-alone.jsonl`'s worker.
const NAMED_ALONE: &str = "Running pstack-cli's promotion mutants (pstack-cli#9) with slimfit 0.1.186:\n\n2 of 126 tests fail. Both are in `cmd/main/coverage_wbtest.mbt`. Its `test_names()` runs `git rev-parse --show-toplevel`.";

/// The file that issue names, and the two keys its reads make.
const TESTED: &str = "cmd/main/coverage_wbtest.mbt";
const TESTED_KEYS: [&str; 2] = [
    "pstack-cli:cmd/main",
    "pstack-cli:cmd/main/coverage_wbtest.mbt",
];

/// A path an issue names alone is the tool's file only where, of the
/// checkouts it may mean, the one tool it names tracks it; each case on one
/// world and one scan of the record, changing only the issue body and which
/// checkouts track the file.
#[test]
fn a_path_the_issue_names_alone_is_the_one_tool_s_it_names_that_tracks_it() {
    let unnamed = "Both are in `cmd/main/coverage_wbtest.mbt`.";
    let two = format!("{NAMED_ALONE} mattpocock-cli's pass.");
    let library = format!("{NAMED_ALONE} ops-library's pass.");
    let world = made_alike("alone");
    let checkouts = world.home().join("checkouts");
    world.repo("checkouts/ops-library", "git@github.com:sunfmin/ops.git");
    let worktree = world.worker("slimfit", "MoonBit mutants fail the baseline", NAMED_ALONE);
    let ran = ".local/share/factorium-rex/worktrees/slimfit/slimfit-333-1";
    let (both, none) = (&TESTED_KEYS[..], &[][..]);
    // The tool's repository holds no such file: scans the record once.
    assert_eq!(
        replayed_by(&world, "named-path-alone.jsonl", ran, &worktree),
        both,
        "untracked"
    );
    track(&world, "pstack-cli", TESTED);
    for (test, body, extra, keys) in [
        // Neither the file nor the tool; the tool, not the file.
        ("neither", "Keep less.", None, both),
        ("tool", "Keep as pstack-cli does.", None, both),
        ("unnamed", unnamed, None, both),
        // The worker's own file, another tool's, or a library's.
        ("own", NAMED_ALONE, Some("slimfit"), both),
        ("two", &two, Some("mattpocock-cli"), both),
        ("library", &library, Some("ops-library"), both),
        // The one tool it names tracks it: nothing counted, nothing filed,
        // on a store the cases before it counted in.
        ("alone", NAMED_ALONE, None, none),
    ] {
        world.task_body("slimfit", 1, body);
        if let Some(name) = extra {
            track(&world, name, TESTED);
        }
        assert_eq!(counted_keys(&world), keys, "{test}");
        if keys.is_empty() {
            assert_eq!(task_keys(&next(&world, &[])), keys, "{test}");
        }
        if let Some(name) = extra {
            let _ = std::fs::remove_file(checkouts.join(name).join(".git/index"));
        }
    }
}

/// The words of the issue of `named-below-directory.jsonl`'s worker that
/// hold moontractor's name: another session's call, its worktree's path.
const NAMED_BELOW: &str = "Files read: `crates/factorium/src`, `service/factorium.mbt`, `service/named.mbt`\n\nW=/Users/felix/.local/share/factorium-rex/worktrees/moontractor/moontractor-90-1; cd $W; sed -n 30,75p service/factorium.mbt; sed -n 1,80p service/named.mbt";

/// A path an issue names alone is the tool's where only a directory of a
/// path in the issue is the tool's name; another checkout so named may be
/// the one meant, as one named by a word may.
#[test]
fn a_directory_of_the_tool_s_name_in_the_issue_names_the_tool_for_a_path_alone() {
    let world = surveyed("below-directory");
    let origin = "git@github.com:sunfmin/moontractor.git";
    let checkout = world.repo("checkouts/moontractor", origin);
    world.repo("Developments/moontractor", origin);
    world.checkouts(&[("moontractor", &checkout)]);
    let (filing, named) = ("service/factorium.mbt", "service/named.mbt");
    track(&world, "moontractor", filing);
    track(&world, "moontractor", named);
    let worktree = world.worker("factorium", "friction report factorium", NAMED_BELOW);
    let ran = ".local/share/factorium-rex/worktrees/factorium/factorium-1021-1";
    assert_eq!(
        replayed_by(&world, "named-below-directory.jsonl", ran, &worktree),
        Vec::<String>::new()
    );
    // slimfit tracks one of the two: its own only where the issue names it.
    track(&world, "slimfit", named);
    let one = &["moontractor:service/named.mbt"][..];
    for (test, body, keys) in [
        ("unmentioned", NAMED_BELOW.to_owned(), &[][..]),
        ("word", format!("{NAMED_BELOW}\nAs slimfit does."), one),
        (
            "directory",
            format!("{NAMED_BELOW}\ncd ~/Developments/slimfit"),
            one,
        ),
        // A file the issue does not name.
        (
            "unnamed",
            NAMED_BELOW.replace(named, "service/other.mbt"),
            one,
        ),
    ] {
        world.task_body("factorium", 1, &body);
        assert_eq!(counted_keys(&world), keys, "{test}");
    }
}

/// A file an issue names by its name alone, in the sentence of the tool's
/// name, is the tool's only where, of the checkouts it may mean, the tool's
/// alone tracks a file of that name, below whichever directory.
#[test]
fn a_name_the_issue_writes_beside_the_tool_s_is_the_tool_s_alone_file_of_that_name() {
    let named = "- pstack-cli: its mutants fail in `coverage_wbtest.mbt`.";
    let other = "Of pstack-cli. Its mutants fail in `coverage_wbtest.mbt`.";
    let two = format!("{named}\n- mattpocock-cli passes.");
    let world = made_alike("by-name");
    let checkouts = world.home().join("checkouts");
    let worktree = world.worker("slimfit", "MoonBit mutants fail the baseline", named);
    let ran = ".local/share/factorium-rex/worktrees/slimfit/slimfit-333-1";
    let (both, none) = (&TESTED_KEYS[..], &[][..]);
    // The tool tracks no file of that name.
    assert_eq!(
        replayed_by(&world, "named-path-alone.jsonl", ran, &worktree),
        both,
        "untracked"
    );
    track(&world, "pstack-cli", TESTED);
    for (test, body, extra, keys) in [
        ("other-sentence", other, None, both),
        // The worker's own checkout tracks a file of that name, though unmentioned.
        ("own", named, Some("slimfit"), both),
        // Another checkout it does not mention tracks one: not meant, so spared.
        ("unmentioned", named, Some("mattpocock-cli"), none),
        // Another checkout it names tracks a file of that name elsewhere.
        ("two", &two, Some("mattpocock-cli"), both),
    ] {
        world.task_body("slimfit", 1, body);
        if let Some(name) = extra {
            track(&world, name, "src/coverage_wbtest.mbt");
        }
        assert_eq!(counted_keys(&world), keys, "{test}");
        if let Some(name) = extra {
            let _ = std::fs::remove_file(checkouts.join(name).join(".git/index"));
        }
    }
}

/// Replays the fixture `name` as the session of the worker at `worktree`,
/// the fixture's worker having run in `ran`, a path under the home: the
/// keys counted.
fn replayed_by(world: &World, name: &str, ran: &str, worktree: &Path) -> Vec<String> {
    let ran = world.home().join(ran);
    let text = world.fixture(name, &date(1));
    assert!(text.contains(ran.to_str().unwrap()), "{text}");
    let text = text.replace(ran.to_str().unwrap(), worktree.to_str().unwrap());
    world.write_record(name, &text);
    counted_keys(world)
}

/// A world begun now with agent-cli and testopt, agent-cli cloned under
/// `~/Developments` and cutting with `packaging/release.sh`.
fn skeletoned(test: &str) -> World {
    let world = bare(test);
    for name in ["agent-cli", "testopt"] {
        let origin = format!("git@github.com:sunfmin/{name}.git");
        let checkout = world.repo(&format!("checkouts/{name}"), &origin);
        world.checkouts(&[(name, &checkout)]);
    }
    let clone = world.repo(
        "Developments/agent-cli",
        "git@github.com:sunfmin/agent-cli.git",
    );
    for dir in [clone, world.home().join("checkouts/agent-cli")] {
        std::fs::write(dir.join("factorium.toml"), "").unwrap();
    }
    world
}

/// The words of the issue whose worker `named-beside-thing.jsonl` is.
const BESIDE_THING: &str = "In `packaging/release.sh cut` and `factorium.toml`, as agent-cli's skeleton does it (agent-cli#264, #267; its `packaging/release.sh`):";

/// Replays `named-beside-thing.jsonl` as the session of a worker of
/// testopt whose issue's body is `body`: the keys counted.
fn beside_thing(world: &World, body: &str) -> Vec<String> {
    let worktree = world.worker("testopt", "A cut GitHub gave no runner fails", body);
    let ran = ".local/share/factorium-rex/worktrees/testopt/testopt-5-1";
    replayed_by(world, "named-beside-thing.jsonl", ran, &worktree)
}

#[test]
fn a_file_named_beside_the_tool_s_thing_is_the_one_below_it_and_the_root_read_for_it_too() {
    let world = skeletoned("beside-thing");
    assert_eq!(
        beside_thing(&world, BESIDE_THING),
        Vec::<String>::new(),
        "beside-thing"
    );
    let skeleton = "agent-cli:crates/agent-cli-skeleton/templates/factorium.toml";
    for (test, body) in [
        ("thing-only", "Cut as agent-cli's skeleton does it."),
        (
            "other-thing",
            "In `factorium.toml`, as agent-cli's release does it.",
        ),
        (
            "other-sentence",
            "As agent-cli's skeleton does it. In `factorium.toml`.",
        ),
    ] {
        world.task_body("testopt", 1, body);
        assert_eq!(counted_keys(&world), ["agent-cli:.", skeleton], "{test}");
    }
    // Another session's read of the tool leaves the root read for a named
    // file spared.
    world.task_body("testopt", 1, BESIDE_THING);
    let keep = world.home().join("Developments/agent-cli/src/keep.rs");
    reads_paths(&world, &[keep]);
    assert_eq!(
        counted_keys(&world),
        ["agent-cli:src/keep.rs"],
        "other-session"
    );
}

/// The title of the issue whose worker `survey-missed-description.jsonl`
/// is.
const MISSED: &str =
    "friction report tide-cli: missed in 1 session: its when-to-use sentence did not get it chosen";

#[test]
fn a_missed_report_s_worker_reading_another_tool_s_skill_surveys_its_when_to_use_sentence() {
    for (test, title, keys) in [
        ("missed-report", MISSED, &[][..]),
        (
            "missed-other",
            "Shorten the help",
            &["agent-cli:skills/agent-cli/SKILL.md"],
        ),
    ] {
        let world = skeletoned(test);
        let origin = "git@github.com:sunfmin/tide-cli.git";
        let checkout = world.repo("checkouts/tide-cli", origin);
        world.checkouts(&[("tide-cli", &checkout)]);
        let worktree = world.worker("tide-cli", title, "Change the description.");
        let ran = ".local/share/factorium-rex/worktrees/tide-cli/tide-cli-127-1";
        let name = "survey-missed-description.jsonl";
        assert_eq!(replayed_by(&world, name, ran, &worktree), keys, "{test}");
    }
}

#[test]
fn an_unreadable_brief_leaves_just_that_worker_out_until_it_returns() {
    let world = hoisted("unanswered");
    let worker = world.worker("hoist", "Hoist more", "Hoist more.");
    let files = ["src/a.rs", "src/b.rs"];
    reads_in(&world, "worker.jsonl", "worker", &worker, 9, &files);
    reads(&world, "s", 10, &["src/keep.rs"]);
    assert_eq!(counted(&world), ["src/a.rs", "src/b.rs", "src/keep.rs"]);
    let path = world.brief_path("hoist", 1);
    let text = std::fs::read(&path).unwrap();
    std::fs::remove_file(&path).unwrap();
    let answer = next(&world, &[]);
    assert_eq!(task_keys(&answer), ["slimfit:src/keep.rs"], "{answer}");
    let findings = answer["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{answer}");
    let finding = findings[0]["finding"].as_str().unwrap();
    assert!(finding.contains("worker brief"), "{answer}");
    // Even a different session's well-formed brief of the exact same
    // length at the saved line cannot identify this worker.
    let other = std::str::from_utf8(&text)
        .unwrap()
        .replace("\"worker\"", "\"helper\"");
    assert_eq!(other.len(), text.len());
    assert_ne!(other.as_bytes(), text);
    std::fs::write(&path, other).unwrap();
    let other = next(&world, &[]);
    assert_eq!(task_keys(&other), ["slimfit:src/keep.rs"], "{other}");
    assert_eq!(other["findings"], answer["findings"]);
    std::fs::write(&path, text).unwrap();
    let answer = next(&world, &[]);
    assert_eq!(answer["tasks"][0]["frictions"], 3, "{answer}");
    assert_eq!(answer["findings"], json!([]));
}

#[test]
fn old_watch_sessions_make_no_friction_except_with_their_runner() {
    let world = bare("watch");
    let factorium = world.repo(
        "checkouts/factorium",
        "git@github.com:sunfmin/factorium.git",
    );
    world.checkouts(&[("factorium", &factorium)]);
    let watch = world.dir(".local/share/factorium/watch");
    // It ran there, its subagent elsewhere.
    let source = factorium.join("src/keep.rs");
    let files = ["src/repair.rs", source.to_str().unwrap()];
    reads_in(&world, "watch.jsonl", "watch", &watch, 9, &files);
    let tmp = world.outside();
    reads_in(&world, "watch-2.jsonl", "watch", &tmp, 10, &["src/more.rs"]);
    // Its name only begins as the watch's directory does.
    let beside = PathBuf::from(format!("{}er", watch.display()));
    reads_in(&world, "beside.jsonl", "beside", &beside, 11, &["two.rs"]);
    assert_eq!(counted(&world), ["factorium:src/keep.rs", "two.rs"]);
    let answer = next(&world, &[]);
    let filed = answer["tasks"].as_array().unwrap();
    let keys: Vec<&Value> = filed.iter().map(|report| &report["keys"]).collect();
    let others = [
        &json!(["factorium:src/keep.rs"]),
        &json!(["slimfit:two.rs"]),
    ];
    assert_eq!(keys, others, "{answer}");
}

/// The paths of `answer`'s tasks, as friction keys.
fn task_keys(answer: &Value) -> Vec<&str> {
    let filed = answer["tasks"].as_array().unwrap().iter();
    filed
        .flat_map(|report| report["keys"].as_array().unwrap())
        .map(|key| key.as_str().unwrap())
        .collect()
}

/// What `command` answers: killed, and the test failed, when it has not
/// ended well past the bound of one held directory.
fn ends(mut command: Command) -> Value {
    let mut child = command.stdout(Stdio::piped()).spawn().unwrap();
    let start = Instant::now();
    while child.try_wait().unwrap().is_none() {
        if start.elapsed() > Duration::from_secs(3 * BOUND) {
            child.kill().unwrap();
            panic!("still running: {command:?}");
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    let output = child.wait_with_output().unwrap();
    serde_json::from_slice(&output.stdout).unwrap()
}

#[test]
fn a_directory_git_never_answers_in_is_a_finding_and_the_other_frictions_are_planned() {
    let world = bare("held-git");
    let held = world.dir("held").canonicalize().unwrap();
    world.watched_git();
    // Two lines ran in it: it is asked about once.
    reads_in(&world, "s.jsonl", "s", &held, 9, &["src/a.rs", "src/b.rs"]);
    let answer = ends(world.binary(&["next", "--all"]));
    let findings = answer["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{answer}");
    let finding = findings[0]["finding"].as_str().unwrap();
    assert!(finding.contains(held.to_str().unwrap()), "{answer}");
    assert!(finding.contains(&format!("within {BOUND} s")), "{answer}");
    let keys = ["slimfit:src/a.rs", "slimfit:src/b.rs"];
    assert_eq!(task_keys(&answer), keys, "{answer}");
    let pids = world.kept("pids");
    assert_eq!(pids.len(), 1, "{pids:?}");
    let alive = Command::new("kill").args(["-0", &pids[0]]).output();
    assert!(!alive.unwrap().status.success(), "git {pids:?} still runs");
    // Reaped before the scan goes on to the next directory.
    let asked = world.kept("asked");
    assert!(!asked.last().unwrap().ends_with("/held"), "{asked:?}");
    assert_eq!(world.kept("unreaped"), [""; 0], "{asked:?}");
}

/// A checkout whose git never answers is not said to have no origin, as one
/// with none is.
#[test]
fn a_checkout_git_never_answers_in_or_with_no_origin_leaves_out_only_its_tool() {
    let world = bare("held-checkout");
    let held = world.repo("checkouts/held", "https://github.com/sunfmin/held");
    let local = world.repo("checkouts/local", "");
    world.checkouts(&[("held", &held), ("local", &local)]);
    world.watched_git();
    reads(&world, "s", 9, &["src/a.rs"]);
    let answer = ends(world.binary(&["next", "--all"]));
    let findings = answer["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 2, "{answer}");
    let finding = findings[0]["finding"].as_str().unwrap();
    assert!(finding.contains("git did not answer"), "{answer}");
    let finding = findings[1]["finding"].as_str().unwrap();
    assert!(finding.contains("checkout local at "), "{answer}");
    assert!(finding.contains(" has no origin"), "{answer}");
    let local = local.canonicalize().unwrap();
    let fix = format!("git -C {} remote add origin <its URL>", local.display());
    assert_eq!(findings[1]["fix"], fix, "{answer}");
    assert_eq!(task_keys(&answer), ["slimfit:src/a.rs"], "{answer}");
}

/// A zero `FRICTIONFIT_BOUND` is ignored, falling back to the 5 s bound.
#[test]
fn a_zero_bound_falls_back_to_five_seconds() {
    let world = World::new("zero-bound");
    let held = world.repo("checkouts/held", "https://github.com/sunfmin/held");
    world.checkouts(&[("held", &held)]);
    world.program("git", "#!/bin/sh\nexec /bin/sleep 600\n");
    let (started, code) = world.run(&["init"]);
    assert_eq!(code, 0, "{started}");
    let mut command = world.binary(&["doctor"]);
    command.env("FRICTIONFIT_BOUND", "0");
    let answer = ends(command);
    let findings = answer["findings"].as_array().unwrap();
    let finding = findings[0]["finding"].as_str().unwrap();
    assert!(
        finding.contains("git did not answer within 5 s"),
        "{answer}"
    );
}

#[cfg(target_os = "macos")]
#[test]
fn git_is_not_asked_in_a_folder_macos_guards_but_in_a_listed_checkout_there() {
    let world = bare("guarded");
    let unlisted = world.repo("Downloads/slimfit", "git@github.com:sunfmin/slimfit.git");
    let origin = "git@github.com:sunfmin/docfit.git";
    let listed = world.repo("Documents/docfit", origin);
    world.checkouts(&[("docfit", &listed)]);
    // However the path is written: a link to a guarded folder is guarded.
    let link = world.home().join("link");
    std::os::unix::fs::symlink(world.home().join("Downloads"), &link).unwrap();
    world.watched_git();
    let gone = world.home().join("Downloads/gone.rs");
    let paths = [
        unlisted.join("src/keep.rs"),
        link.join("slimfit/src/keep.rs"),
        gone,
        listed.join("src/keep.rs"),
    ];
    reads_paths(&world, &paths);
    let answer = next(
        &world,
        &["--root", world.home().join("Documents").to_str().unwrap()],
    );
    assert_eq!(answer["findings"], json!([]), "{answer}");
    assert_eq!(task_keys(&answer), ["docfit:src/keep.rs"], "{answer}");
    let asked = world.kept("asked");
    assert!(!asked.is_empty());
    assert!(
        !asked.iter().any(|dir| dir.contains("Downloads")),
        "{asked:?}"
    );
}

/// `tests/fakes/held.c` stands in for a file system that stopped answering
/// (a network share whose server is gone): no `stat` at or below a
/// directory named `dead` ever returns.
#[cfg(target_os = "macos")]
#[test]
fn a_directory_whose_file_system_never_answers_is_one_finding_whatever_is_below_it() {
    let world = bare("held-files");
    let dead = world.dir("dead");
    let library = world.0.join("held.dylib");
    let built = Command::new("cc")
        .args(["-dynamiclib", "-o"])
        .arg(&library)
        .arg(format!("{FAKES}/held.c"))
        .status();
    assert!(built.unwrap().success());
    for (name, below) in [("one", "a"), ("two", "b/c")] {
        let record = format!("{name}.jsonl");
        let file = format!("src/{name}.rs");
        reads_in(&world, &record, name, &dead.join(below), 9, &[&file]);
    }
    let mut command = world.binary(&["next", "--all"]);
    command.env("DYLD_INSERT_LIBRARIES", &library);
    let answer = ends(command);
    let findings = answer["findings"].as_array().unwrap();
    assert_eq!(findings.len(), 1, "{answer}");
    let finding = findings[0]["finding"].as_str().unwrap();
    assert!(
        finding.contains(&format!("{}:", dead.display())),
        "{answer}"
    );
    let keys = ["slimfit:src/one.rs", "slimfit:src/two.rs"];
    assert_eq!(task_keys(&answer), keys, "{answer}");
}

/// Each friction key `doctor` counts, of every tool, in order.
fn counted_keys(world: &World) -> Vec<String> {
    let answer = world.doctor(&[]);
    assert_eq!(answer["findings"], json!([]), "{answer}");
    let mut keys = Vec::new();
    for tool in answer["tools"].as_array().unwrap() {
        for key in tool["keys"].as_array().unwrap() {
            keys.push(key["key"].as_str().unwrap().to_owned());
        }
    }
    keys.sort();
    keys
}

/// A world begun now whose checkouts are those the two surveys read:
/// bizkernel and factorium beside slimfit and agent-xcode, each cloned
/// under `~/Developments`, their configuration and a source file in each.
fn surveyed(test: &str) -> World {
    let world = bare(test);
    let mut checkouts = Vec::new();
    for name in ["bizkernel", "factorium"] {
        let origin = format!("git@github.com:sunfmin/{name}.git");
        checkouts.push((name, world.repo(&format!("checkouts/{name}"), &origin)));
        world.repo(&format!("Developments/{name}"), &origin);
    }
    for name in ["bizkernel", "factorium", "slimfit", "agent-xcode"] {
        let clone = world.home().join("Developments").join(name);
        for file in ["factorium.toml", "truefit.toml", "gate.sh"] {
            std::fs::write(clone.join(file), "").unwrap();
        }
    }
    for (name, path) in &checkouts {
        world.checkouts(&[(name, path)]);
    }
    world
}

#[test]
fn replaying_two_surveys_across_the_checkouts_adds_no_friction_to_bizkernel() {
    let world = surveyed("surveys");
    // Measuring cut limits: one repo's factorium.toml beside another's, then
    // factorium's own source, which no survey reads.
    world.record("survey-cut-limits.jsonl", &date(1));
    // Finding lightbox's callers: one grep over many repos' gate scripts.
    world.record("survey-lightbox-callers.jsonl", &date(1));
    assert_eq!(counted_keys(&world), ["factorium:crates"]);
}

/// A session `session`, run tomorrow outside any repository, that runs
/// each of `commands` in turn, a minute apart.
fn runs(world: &World, session: &str, commands: &[&str]) {
    let tmp = world.outside_str();
    let commands: Vec<_> = commands.iter().map(|command| (&*tmp, *command)).collect();
    runs_in(world, session, &commands);
}

/// As `runs`, each command run in the directory beside it.
fn runs_in(world: &World, session: &str, commands: &[(&str, &str)]) {
    let mut text = String::new();
    for (minute, (cwd, command)) in commands.iter().enumerate() {
        let at = format!("{}T09:{minute:02}:00.000Z", date(1));
        let line = json!({ "type": "assistant", "cwd": cwd, "sessionId": session, "timestamp": at,
            "message": { "role": "assistant", "content": [
                { "type": "tool_use", "id": format!("t{minute}"), "name": "Bash", "input": {
                    "command": command } } ] } });
        text.push_str(&format!("{line}\n"));
    }
    world.write_record(&format!("{session}.jsonl"), &text);
}

#[test]
fn a_survey_of_several_checkouts_or_of_their_configuration_is_no_friction() {
    let world = surveyed("survey");
    let checkout = world.home().join("checkouts/slimfit");
    std::fs::create_dir_all(checkout.join("scripts")).unwrap();
    std::fs::write(checkout.join("scripts/slow.sh"), "cargo test\n").unwrap();
    std::fs::write(checkout.join("gate.sh"), "FAST=0 scripts/slow.sh --all\n").unwrap();
    // The same file of two checkouts, a call each.
    runs(
        &world,
        "same",
        &[
            "cat ~/Developments/slimfit/src/keep.rs",
            "cat ~/Developments/agent-xcode/src/keep.rs",
        ],
    );
    // Two checkouts in one call.
    runs(
        &world,
        "one",
        &["cd ~/Developments; grep -n keep slimfit/src/a.rs agent-xcode/src/b.rs"],
    );
    // One checkout's configuration as data, its gate's and its cut's
    // scripts, its agent setup and the fits' records among it; a script
    // neither runs, and the skill it publishes, are frictions.
    let clone = world.home().join("Developments/slimfit");
    let installed = clone.join(".agents/skills/codebase-design");
    std::fs::create_dir_all(&installed).unwrap();
    std::fs::write(installed.join("SKILL.md"), "").unwrap();
    std::fs::create_dir_all(clone.join(".claude/skills")).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        "../../.agents/skills/codebase-design",
        clone.join(".claude/skills/codebase-design"),
    )
    .unwrap();
    runs(
        &world,
        "config",
        &[
            "cat ~/Developments/slimfit/factorium.toml ~/Developments/slimfit/gate.sh",
            "sed -n 1,9p ~/Developments/slimfit/scripts/slow.sh ~/Developments/slimfit/truefit.toml",
            // What a cut pushes, as a worker of factorium asked of wxread's.
            "cd ~/Developments/slimfit && grep -nE \"tag|push|dispatch|workflow run|gh run|watch\" packaging/release.sh | head -30",
            "cat ~/Developments/slimfit/scripts/soak.sh",
            "ls ~/Developments/slimfit/.claude/skills/; head -3 ~/Developments/slimfit/.claude/skills/codebase-design/SKILL.md",
            "cat ~/Developments/slimfit/rolesmith.toml",
            // Its own root listed too, as the worker wiring the fits did.
            "ls -a ~/Developments/agent-xcode",
            "cd ~/Developments/slimfit && cat factorium.toml gate.sh; ls -a; cat truefit.toml docfit.toml slimfit.toml 2>/dev/null; ls .slimfit .truefit 2>/dev/null",
            "cat ~/Developments/slimfit/.slimfit/baseline.json",
            "cd ~/Developments/slimfit && grep -n skeleton agent-cli.toml",
            "cat ~/Developments/slimfit/skills/slimfit/SKILL.md",
        ],
    );
    // One checkout's source, its help read first: a friction, as before.
    runs(
        &world,
        "help",
        &[
            "slimfit keep --help",
            "cat ~/Developments/slimfit/src/next.rs",
        ],
    );
    // A worker of slimfit, in its worktree, reads its own: none, as before.
    let own = world.worker("slimfit", "Keep less", "Keep less.");
    reads_in(&world, "own.jsonl", "own", &own, 10, &["src/own.rs"]);
    let keys = [
        "slimfit:scripts/soak.sh",
        "slimfit:skills/slimfit/SKILL.md",
        "slimfit:src/next.rs",
    ];
    assert_eq!(counted_keys(&world), keys);
    let answer = next(&world, &[]);
    // Filed in the order they happened.
    let filed = [
        "slimfit:src/next.rs",
        "slimfit:scripts/soak.sh",
        "slimfit:skills/slimfit/SKILL.md",
    ];
    assert_eq!(task_keys(&answer), filed, "{answer}");
    let helped = world.frictions();
    let helped = helped
        .iter()
        .find(|row| row["file"] == "src/next.rs")
        .unwrap();
    assert_eq!(helped["evidence"]["helps"], json!(["slimfit keep --help"]));
}

#[test]
fn a_file_read_beside_a_surveyed_one_in_its_directory_and_call_is_surveyed_too() {
    let world = made_alike("beside");
    world.record("survey-beside.jsonl", &date(1));
    assert_eq!(counted_keys(&world), Vec::<String>::new());
    // The same read in a call of its own, of a file surveyed in only two
    // checkouts; and one in the survey's call, of another directory.
    let clone = "cd ~/Developments/pstack-cli";
    runs(
        &world,
        "apart",
        &[
            "cat ~/Developments/mattpocock-cli/core/json.mbt",
            &format!("{clone}; cat core/json.mbt cmd/main/main.mbt"),
            &format!("{clone}; cat core/core.mbt"),
        ],
    );
    let keys = ["pstack-cli:cmd/main/main.mbt", "pstack-cli:core/core.mbt"];
    assert_eq!(counted_keys(&world), keys);
}

/// The surveyed file's directory is a survey's in a later call too, another
/// directory of the checkout is not.
#[test]
fn a_file_read_alone_after_a_surveyed_one_of_its_directory_is_surveyed_too() {
    let names = [
        "tide-xcode",
        "moonlight",
        "dockhand",
        "moontractor",
        "drumbeat",
    ];
    let world = cloned("survey-later", &names);
    let worktree = world.worker("drumbeat", "The ledger", "Read the counts live.");
    let ran = ".local/share/factorium-rex/worktrees/drumbeat/drumbeat-1-1";
    let none = Vec::<String>::new();
    assert_eq!(
        replayed_by(&world, "survey-later.jsonl", ran, &worktree),
        none
    );
    let clones = "cd ~/Developments";
    runs(
        &world,
        "elsewhere",
        &[
            // Read before the survey.
            &format!("{clones}; cat tide-xcode/service/early.mbt"),
            &format!(
                "{clones}; cat tide-xcode/service/a.mbt moonlight/live/b.mbt dockhand/core/c.mbt"
            ),
            &format!("{clones}; cat tide-xcode/core/moon.pkg"),
            // Beside another read of the tool.
            &format!("{clones}; cat tide-xcode/service/more.mbt tide-xcode/live/live.mbt"),
        ],
    );
    let keys = [
        "tide-xcode:core/moon.pkg",
        "tide-xcode:live/live.mbt",
        "tide-xcode:service/early.mbt",
        "tide-xcode:service/more.mbt",
    ];
    assert_eq!(counted_keys(&world), keys);
}

/// Every other read of the call must be spared, and the directory only
/// listed (`ls`).
#[test]
fn a_directory_listed_beside_configuration_or_a_named_file_alone_is_no_friction() {
    let world = cloned("listed", &["tide-xcode", "md2json"]);
    track(&world, "tide-xcode", "packaging/release.sh");
    let named = "tide-xcode's `[cut]` is an example, its test tide-xcode's `src/keep.rs`.";
    let worktree = world.worker("md2json", "Cut on Linux", named);
    let ran = ".local/share/factorium-rex/worktrees/md2json/md2json-15-1";
    let none = Vec::<String>::new();
    assert_eq!(
        replayed_by(&world, "listed-beside-cut.jsonl", ran, &worktree),
        none
    );
    // Beside the file its issue names; and that call by no worker.
    let clone = "cd ~/Developments/tide-xcode";
    let beside_named = format!("{clone}; cat src/keep.rs; ls docs");
    let worktree = worktree.to_str().unwrap();
    runs_in(&world, "named", &[(worktree, &beside_named)]);
    assert_eq!(counted_keys(&world), none);
    runs(
        &world,
        "counted",
        &[
            &beside_named,
            // Beside configuration and a counted read; searched, not only
            // listed; and listed alone.
            &format!("{clone}; cat factorium.toml src/next.rs; ls tests"),
            &format!("{clone}; cat factorium.toml; ls models; grep -rn cut models"),
            &format!("{clone}; ls live"),
        ],
    );
    let keys = [
        "docs",
        "live",
        "models",
        "src/keep.rs",
        "src/next.rs",
        "tests",
    ];
    assert_eq!(
        counted_keys(&world),
        keys.map(|file| format!("tide-xcode:{file}"))
    );
}

/// The words of the issue of `named-directory-later.jsonl`'s worker.
const NAMED_FUNCTION: &str = "tide-xcode now leaves `simhangar reap` out of what it counts, by its command line (`is_simulator_timer`, `project/clean.mbt`), so it does not wait for this.\n\nWrite as tide-xcode's `crates/help` does.";

#[test]
fn a_named_file_s_directory_is_no_friction_once_the_session_read_the_file() {
    let world = cloned("named-later", &["tide-xcode", "simhangar"]);
    track(&world, "tide-xcode", "project/clean.mbt");
    let worktree = world.worker("simhangar", "The reaper stays", NAMED_FUNCTION);
    let ran = ".local/share/factorium-rex/worktrees/simhangar/simhangar-17-1";
    let (name, none) = ("named-directory-later.jsonl", Vec::<String>::new());
    assert_eq!(replayed_by(&world, name, ran, &worktree), none);
    // A session that reads the file only after its directory; and one that
    // read a directory the issue names, then the one above it.
    let worktree = worktree.to_str().unwrap();
    let grep = "grep -rn timer ~/Developments/tide-xcode/project";
    let calls = [grep, "cat ~/Developments/tide-xcode/project/clean.mbt"];
    runs_in(&world, "never", &calls.map(|call| (worktree, call)));
    assert_eq!(counted_keys(&world), ["tide-xcode:project"]);
    let calls = [
        "ls ~/Developments/tide-xcode/crates/help",
        "grep -rn pipe ~/Developments/tide-xcode/crates",
    ];
    runs_in(&world, "above", &calls.map(|call| (worktree, call)));
    let keys = ["tide-xcode:crates", "tide-xcode:project"];
    assert_eq!(counted_keys(&world), keys);
}

/// The calls of a session that asks how to embed `rex`, the program, and
/// looks whether the checkout factorium-rex is its source.
const GLANCE: [&str; 4] = [
    "ls -d ~/Developments/*rex* 2>/dev/null; grep -ril \"rex\" ~/.claude/skills/mac-host/SKILL.md",
    "which rex; rex --version 2>&1 | head -3; rex skill show 2>&1 | head -60; ls ~/Developments | grep -i -E \"rex|dock\"",
    "rex --help 2>&1 | head -40; file -L $(which rex); ls ~/Developments/factorium-rex | head; head -40 ~/Developments/factorium-rex/README* 2>/dev/null",
    "strings $(which rex) | grep -c -i ghostty; otool -L $(which rex) | head",
];

/// A world begun now, factorium-rex a tool beside slimfit and agent-xcode.
fn rexed(test: &str) -> World {
    let world = bare(test);
    let url = "https://github.com/sunfmin/factorium-rex";
    let checkout = world.repo("checkouts/factorium-rex", url);
    world.repo("Developments/factorium-rex", url);
    world.checkouts(&[("factorium-rex", &checkout)]);
    world
}

#[test]
fn a_glance_at_a_checkout_named_after_the_program_studied_is_no_friction() {
    let world = rexed("glance");
    runs(&world, "glance", &GLANCE);
    assert_eq!(counted_keys(&world), Vec::<String>::new());
    assert_eq!(task_keys(&next(&world, &[])), Vec::<&str>::new());
}

#[test]
fn a_root_and_readme_read_before_the_tool_is_run_is_a_friction_even_across_scans() {
    let world = rexed("glance-run");
    runs(&world, "glance", &GLANCE);
    assert_eq!(counted_keys(&world), Vec::<String>::new());
    // The same session goes on, and runs the tool.
    let mut more = GLANCE.to_vec();
    more.push("factorium-rex worktree list");
    runs(&world, "glance", &more);
    assert_eq!(counted_keys(&world), ["factorium-rex:."]);
}

#[test]
fn a_look_that_is_more_than_a_glance_is_a_friction() {
    let look = "ls ~/Developments/factorium-rex; cat ~/Developments/factorium-rex/README.md";
    let keys = ["factorium-rex:.", "factorium-rex:README.md"];
    for (test, commands, keys) in [
        // Its README alone, no other program studied.
        ("glance-alone", vec![look.to_owned()], &keys[..]),
        // A program whose name is no part of the tool's.
        ("glance-other", vec![format!("jq --help; {look}")], &keys),
        // Another tool of the host, whose name is a part of it.
        ("glance-tool", vec![format!("rex --help; {look}")], &keys),
        // Its source, read after.
        (
            "glance-source",
            vec![
                format!("rex --help; {look}"),
                "cat ~/Developments/factorium-rex/src/keep.rs".to_owned(),
            ],
            &[
                "factorium-rex:.",
                "factorium-rex:README.md",
                "factorium-rex:src/keep.rs",
            ],
        ),
    ] {
        let world = rexed(test);
        if test == "glance-tool" {
            let rex = world.repo("checkouts/rex", "https://github.com/sunfmin/rex");
            world.checkouts(&[("rex", &rex)]);
        }
        let commands: Vec<&str> = commands.iter().map(String::as_str).collect();
        runs(&world, test, &commands);
        assert_eq!(counted_keys(&world), keys, "{test}");
    }
}

/// `surveyed`'s world, opcore beside its checkouts: a library, a checkout
/// with no program; and factorium's gate as factorium's own checkout
/// writes it, its fast gate's script running `models/margin.sh`.
fn downstream(test: &str) -> World {
    let world = surveyed(test);
    let origin = "git@github.com:sunfmin/opcore.git";
    world.repo("checkouts/opcore", origin);
    world.repo("Developments/opcore", origin);
    let checkout = world.home().join("checkouts/factorium");
    std::fs::create_dir_all(checkout.join("models")).unwrap();
    for (file, text) in [
        (
            "gate.sh",
            "#!/bin/sh\n# (./slow.sh) runs the rest.\n./checks.sh\nmodels/margin.sh --names\nsh models/margin-test.sh\n",
        ),
        ("slow.sh", "#!/bin/sh\nmodels/margin.sh\n"),
        ("models/margin.sh", "#!/bin/sh\n"),
    ] {
        std::fs::write(checkout.join(file), text).unwrap();
    }
    world
}

#[test]
fn a_call_over_a_library_and_a_tool_is_a_survey_and_one_over_the_tool_alone_counts() {
    let world = downstream("callers");
    // Checking factum's downstream users: opcore, a library, and factorium
    // in each call.
    world.record("survey-library-callers.jsonl", &date(1));
    assert_eq!(counted_keys(&world), Vec::<String>::new());
    // factorium's source alone, in a call of its own.
    runs(
        &world,
        "alone",
        &["grep -rn clock ~/Developments/factorium/crates"],
    );
    assert_eq!(counted_keys(&world), ["factorium:crates"]);
}

#[test]
fn a_script_the_gate_s_script_runs_is_configuration_and_one_no_gate_runs_counts() {
    let world = downstream("gate-script");
    // The watch reading models/margin.sh, which factorium's gate.sh runs.
    world.record("survey-gate-script.jsonl", &date(1));
    assert_eq!(counted_keys(&world), Vec::<String>::new());
    // A script no gate runs, nor any script a gate runs; and one gate.sh
    // names that the checkout does not hold.
    runs(
        &world,
        "other",
        &[
            "cat ~/Developments/factorium/models/heavy.sh",
            "cat ~/Developments/factorium/checks.sh",
        ],
    );
    let keys = ["factorium:checks.sh", "factorium:models/heavy.sh"];
    assert_eq!(counted_keys(&world), keys);
}

#[test]
fn a_directory_is_configuration_when_every_file_tracked_below_it_is() {
    let world = surveyed("gate-directory");
    let origin = "git@github.com:sunfmin/truefit.git";
    let checkout = world.repo("checkouts/truefit", origin);
    world.repo("Developments/truefit", origin);
    world.program("truefit", "#!/bin/sh\n");
    std::fs::create_dir_all(checkout.join("packaging")).unwrap();
    let gate = "DIST=out packaging/release.sh dry\nsh packaging/release-test.sh\n";
    let track = |file: &str, text: &str| {
        std::fs::write(checkout.join(file), text).unwrap();
        let mut git = world.git();
        git.arg("-C").arg(&checkout).args(["add", file]);
        assert!(git.status().unwrap().success());
    };
    track("gate.sh", gate);
    track("packaging/release.sh", "");
    track("packaging/release-test.sh", "");
    // A worker modelling its own repo's cut on truefit's.
    let call = "cd ~/Developments/truefit; grep -n cut -A4 gate.sh; wc -l packaging/*; cat packaging/release.sh";
    runs(&world, "cut", &[call]);
    assert_eq!(counted_keys(&world), Vec::<String>::new());
    // A file no gate runs, not tracked and then tracked.
    std::fs::write(checkout.join("packaging/notes.md"), "").unwrap();
    assert_eq!(counted_keys(&world), Vec::<String>::new());
    track("packaging/notes.md", "");
    assert_eq!(counted_keys(&world), ["truefit:packaging"]);
}

#[test]
fn a_worker_reading_another_tool_s_file_beside_its_own_is_surveying_not_learning_it() {
    // A worker of agent-xcode, its worktree removed since, reads slimfit's
    // code as a pattern for its own, as a stablehand worker read slimfit's
    // help topics to add one.
    let world = surveyed("pattern");
    let worktree = world.worker("agent-xcode", "Add a topic", "Add a help topic.");
    let role = format!("{}/role", world.outside_str());
    let (own, role) = (worktree.to_str().unwrap(), role.as_str());
    let slimfit = world.home().join("Developments/slimfit");
    let slimfit = slimfit.to_str().unwrap();
    let both = format!("cd {slimfit}; cat src/topic.rs; cd {own}; cat src/lib.rs");
    runs_in(
        &world,
        "pattern",
        &[
            // slimfit's src/cli.rs, from the role's directory, then its own
            // src/cli.rs, by a relative path, from its worktree.
            (role, &format!("sed -n 525,572p {slimfit}/src/cli.rs")),
            (role, &format!("head -5 {slimfit}/src/help/costs.md")),
            (own, "grep -n Topic src/cli.rs"),
            // Its own and slimfit's in one call.
            (role, &both),
        ],
    );
    // No rule spares a file of slimfit's alone.
    assert_eq!(counted_keys(&world), ["slimfit:src/help/costs.md"]);
    // Its own file read first, slimfit's in a later scan.
    let read = format!("cat {slimfit}/src/help/build.md");
    runs_in(&world, "later", &[(own, "cat src/help/build.md")]);
    assert_eq!(counted_keys(&world), ["slimfit:src/help/costs.md"]);
    runs_in(
        &world,
        "later",
        &[(own, "cat src/help/build.md"), (role, &read)],
    );
    assert_eq!(counted_keys(&world), ["slimfit:src/help/costs.md"]);
}

#[test]
fn each_own_file_read_waits_for_its_survey_beside_the_others_of_its_tool() {
    // A worker of agent-xcode reads two of its own files, then slimfit's
    // copy of the second.
    let world = surveyed("own-files");
    let worktree = world.worker("agent-xcode", "Add a topic", "Add a help topic.");
    let own = worktree.to_str().unwrap();
    let slimfit = world.home().join("Developments/slimfit");
    let read = format!("cat {}/src/help/build.md", slimfit.display());
    runs_in(
        &world,
        "two",
        &[
            (own, "cat src/lib.rs"),
            (own, "cat src/help/build.md"),
            (&*format!("{}/role", world.outside_str()), &read),
        ],
    );
    assert_eq!(counted_keys(&world), Vec::<String>::new());
}

#[test]
fn a_file_in_a_worker_s_worktree_is_its_own_tool_s_whichever_is_listed_first() {
    // A session can read either kind of removed worktree. A directory
    // elsewhere with the same suffix belongs to neither tool.
    let world = bare("each-tool");
    runs(
        &world,
        "beside",
        &[
            "cat ~/orca/workspaces/agent-xcode/agent-xcode-1-1/src/a.rs",
            "cat ~/orca/workspaces/slimfit/slimfit-1-1/src/b.rs",
            "cat ~/.local/share/factorium-rex/worktrees/slimfit/slimfit-2-1/src/c.rs",
            "cat ~/.local/share/other/worktrees/slimfit/slimfit-2-1/src/d.rs",
        ],
    );
    assert_eq!(
        counted_keys(&world),
        [
            "agent-xcode:src/a.rs",
            "slimfit:src/b.rs",
            "slimfit:src/c.rs"
        ]
    );
}

#[test]
fn a_read_of_a_worker_s_worktree_before_its_work_landed_is_no_friction_and_after_it_is() {
    let world = bare("unlanded");
    let mut rows = Vec::new();
    let mut worker = |status, why, since: u64| {
        let worktree = world.worker("slimfit", "Keep less", "Keep less.");
        rows.push(json!({"checkout":"slimfit", "worktree":worktree, "status":status, "why":why, "since":since}));
        worktree
    };
    // The reads are tomorrow's; a landing in 2100 comes after them.
    let later = 4_102_444_800_000;
    let working = worker("working", Value::Null, 0);
    let lands = worker("ended", json!("landed"), later);
    let stopped = worker("ended", json!("its account is used up"), 0);
    let landed = worker("ended", json!("landed"), 0);
    for path in [
        world.home().join("orca/workspaces/unknown/unknown-1-1"),
        PathBuf::from("orca/workspaces/slimfit/slimfit-5-1"),
        working.join("src"),
    ] {
        rows.push(json!({"worktree":path, "status":"working"}));
    }
    // The former runner's answer can survive as a tool result in a record.
    let result = json!({"workers": rows}).to_string();
    let line = json!({"type":"user", "sessionId":"archive", "cwd":world.outside(),
        "timestamp":format!("{}T10:00:00Z",date(1)),
        "message":{"content":[{"type":"tool_result","content":result}]}});
    world.write_record("archive.jsonl", &format!("{line}\n"));
    let clone = world.home().join("Developments/slimfit");
    let commands = [
        format!("cd {} && grep -rn planted .", working.display()),
        format!("cat {}/src/lands.rs", lands.display()),
        format!("cat {}/src/stopped.rs", stopped.display()),
        format!("cat {}/src/landed.rs", landed.display()),
        // Beside a look at the unlanded work, the clone's file counts.
        format!("ls {}; cat {}/src/a.rs", working.display(), clone.display()),
    ];
    let commands: Vec<_> = commands.iter().map(String::as_str).collect();
    runs(&world, "shell", &commands);
    reads_paths(&world, &[working.join("src/b.rs"), landed.join("src/c.rs")]);
    // A read at the very time the work landed is after it.
    let at_landing = agy_read_line("2100-01-01T00:00:00Z", &lands.join("src/at.rs"));
    world.write_agy("at-landing", &format!("{at_landing}\n"), &[], None);
    let counts = ["src/a.rs", "src/at.rs", "src/c.rs", "src/landed.rs"];
    assert_eq!(counted(&world), counts);
    let (export, _) = world.run(&["db", "export"]);
    let roots: BTreeSet<_> = export["tables"]["worktree"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| PathBuf::from(row["path"].as_str().unwrap()))
        .collect();
    assert_eq!(roots, BTreeSet::from([working, lands, stopped, landed]));
}

/// One `PLANNER_RESPONSE` line of an `agy` transcript reading `path` at `at`.
fn agy_read_line(at: &str, path: &Path) -> String {
    let encoded = serde_json::to_string(path.to_str().unwrap()).unwrap();
    json!({
        "type": "PLANNER_RESPONSE",
        "created_at": at,
        "tool_calls": [{ "name": "read_file", "args": { "Path": encoded } }],
    })
    .to_string()
}

#[test]
fn agy_transcript_records_frictions_incrementally_and_respects_since() {
    let world = bare("agy-scan");
    // Works even on an agy-only host with no ~/.claude/projects directory.
    std::fs::remove_dir_all(world.home().join(".claude")).unwrap();
    let transcript = world.agy_record("conv-agy-1", "agy-slimfit-source.jsonl", &date(1), &[]);
    // Sibling full transcript and chunk files under brain/ must not be double-counted.
    let logs = transcript.parent().unwrap();
    std::fs::copy(&transcript, logs.join("transcript_full.jsonl")).unwrap();
    std::fs::create_dir_all(logs.join("chunks/transcript")).unwrap();
    std::fs::copy(&transcript, logs.join("chunks/transcript/00000000.jsonl")).unwrap();

    let first = world.doctor(&[]);
    assert_eq!(first["findings"], json!([]), "{first}");
    assert_eq!(
        first["read"],
        json!({ "records": 1, "lines": 4 }),
        "{first}"
    );
    assert_eq!(
        first["tools"],
        json!([{
        "tool": "slimfit",
        "frictions": 3,
        "sessions": 1,
        "keys": [
            { "key": "slimfit:.", "frictions": 1, "sessions": 1 },
            // The person named slimfit, and the agent then ran its help.
            { "key": "slimfit:skills/slimfit/SKILL.md#description", "frictions": 1, "sessions": 1 },
            { "key": "slimfit:src/keep.rs", "frictions": 1, "sessions": 1 },
        ],
        }]),
        "{first}"
    );
    let (missed, frictions): (Vec<Value>, Vec<Value>) = (world.frictions().into_iter())
        .partition(|row| row["file"] == "skills/slimfit/SKILL.md#description");
    assert_eq!(
        missed[0]["evidence"],
        json!({ "calls": ["slimfit keep --help && slimfit check"], "helps": [], "named": true,
                "text": "Checking slimfit help first." }),
        "{missed:?}"
    );
    assert_eq!(frictions.len(), 2, "{frictions:?}");
    for row in &frictions {
        assert_eq!(row["session"], "conv-agy-1", "{row}");
        assert_eq!(
            row["evidence"]["helps"],
            json!(["slimfit keep --help"]),
            "{row}"
        );
        assert_eq!(
            row["evidence"]["text"], "Help did not explain Swift tests, reading slimfit source.",
            "{row}"
        );
    }
    let (export, _) = world.run(&["db", "export"]);
    let export = export.to_string();
    for never in [
        "USER-SAID-THIS",
        "TOOL-OUTPUT-HERE",
        "INTERNAL-THINKING",
        "ghp_abcdef0123456789",
    ] {
        assert!(!export.contains(never), "{never} in {export}");
    }

    // Second scan reads nothing new; appending one line reads only that line.
    let second = world.doctor(&[]);
    assert_eq!(
        second["read"],
        json!({ "records": 0, "lines": 0 }),
        "{second}"
    );
    let extra = world.home().join("Developments/slimfit/src/extra.rs");
    std::fs::write(&extra, "fn extra() {}\n").unwrap();
    let mut text = std::fs::read_to_string(&transcript).unwrap();
    text.push_str(&format!(
        "{}\n",
        agy_read_line(&format!("{}T05:00:00Z", date(1)), &extra)
    ));
    std::fs::write(&transcript, text).unwrap();
    let third = world.doctor(&[]);
    assert_eq!(
        third["read"],
        json!({ "records": 1, "lines": 1 }),
        "{third}"
    );
    assert_eq!(third["tools"][0]["frictions"], 4, "{third}");
    let extra_row = world
        .frictions()
        .into_iter()
        .find(|row| row["file"] == "src/extra.rs")
        .expect("extra friction");
    assert_eq!(
        extra_row["evidence"]["helps"],
        json!(["slimfit keep --help"]),
        "{extra_row}"
    );

    // An older agy transcript (before init) and a Claude Code record are both
    // scanned by `doctor --since <date>`.
    std::fs::create_dir_all(world.home().join(".claude/projects/-work")).unwrap();
    world.record("agent-xcode-render-runtime.jsonl", &date(-5));
    let old_file = world.home().join("Developments/slimfit/src/old.rs");
    std::fs::write(&old_file, "fn old() {}\n").unwrap();
    let old_line = format!(
        "{}\n",
        agy_read_line(&format!("{}T04:00:00Z", date(-5)), &old_file)
    );
    world.write_agy("conv-agy-old", &old_line, &[], None);
    // Plain doctor skips pre-init timestamps.
    assert_eq!(world.doctor(&[])["tools"][0]["frictions"], 4);
    let since = world.doctor(&["--since", &date(-6)]);
    let tools: Vec<&str> = since["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| tool["tool"].as_str().unwrap())
        .collect();
    assert_eq!(tools, ["agent-xcode", "slimfit"], "{since}");
    assert_eq!(since["tools"][1]["frictions"], 5, "{since}");
}

#[test]
fn agy_sessions_in_own_repo_worker_watch_control_center_or_ignored_files_are_excluded() {
    let world = hoisted("agy-filter");
    let slimfit_clone = world.home().join("Developments/slimfit");
    let slimfit_checkout = world.home().join("checkouts/slimfit");
    std::fs::write(slimfit_checkout.join(".gitignore"), "ignored/\n").unwrap();
    std::fs::create_dir_all(slimfit_clone.join("ignored")).unwrap();
    let ignored = slimfit_clone.join("ignored/gen.rs");
    std::fs::write(&ignored, "// generated\n").unwrap();

    let at = format!("{}T09:00:00Z", date(1));
    let write_case = |cid: &str, file: &str, workspaces: &[&Path], parent: Option<&str>| {
        let path = slimfit_clone.join(file);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        if !path.exists() {
            std::fs::write(&path, "fn f() {}\n").unwrap();
        }
        let line = format!("{}\n", agy_read_line(&at, &path));
        world.write_agy(cid, &line, workspaces, parent);
    };

    // 1. Inside the tool's own repository -> excluded.
    write_case("conv-own-repo", "src/own_repo.rs", &[&slimfit_clone], None);

    // 2. Worker on slimfit (worktree removed) -> excluded.
    let own_worker = world.worker("slimfit", "Fix slimfit", "Fix slimfit.");
    write_case("conv-own-worker", "src/own_worker.rs", &[&own_worker], None);

    // 3. Worker on another tool (hoist) reading slimfit -> counted.
    let other_worker = world.worker("hoist", "Hoist task", "Hoist task.");
    write_case(
        "conv-other-worker",
        "src/other_worker.rs",
        &[&other_worker],
        None,
    );

    // 4. Watch directory -> excluded for slimfit.
    let watch = world.dir(".local/share/factorium/watch");
    write_case("conv-watch", "src/watch.rs", &[&watch], None);

    // 5. Control center (and its child conversation via parent_conversation_id) -> excluded.
    let control = world.dir("desk");
    world.control_center(control.to_str().unwrap());
    write_case("conv-control", "src/control.rs", &[&control], None);
    write_case(
        "conv-control-child",
        "src/child.rs",
        &[],
        Some("conv-control"),
    );

    // 6. Ignored file -> excluded.
    write_case("conv-ignored", "ignored/gen.rs", &[], None);

    // 7. Older agy session whose cwd comes from run_command's Cwd arg in slimfit repo -> excluded.
    let cwd_cmd = json!({
        "type": "PLANNER_RESPONSE",
        "created_at": at,
        "tool_calls": [{
            "name": "run_command",
            "args": {
                "CommandLine": "\"cat src/keep.rs\"",
                "Cwd": serde_json::to_string(slimfit_clone.to_str().unwrap()).unwrap(),
            }
        }]
    });
    world.write_agy("conv-cwd-arg", &format!("{cwd_cmd}\n"), &[], None);

    assert_eq!(counted(&world), ["src/other_worker.rs"]);
}

#[test]
fn github_issues_identify_a_tool_by_origin_or_current_checkout() {
    let world = bare("github");
    for (session, command) in [
        (
            "file",
            "gh issue create --repo sunfmin/slimfit --title 'bad docs'",
        ),
        (
            "comment",
            "cd ~/Developments/slimfit && gh issue comment 8 --body details",
        ),
        (
            "url",
            "cd ~/Developments/agent-xcode && gh issue comment https://github.com/sunfmin/slimfit/issues/12 --body details",
        ),
        (
            "elsewhere",
            "cd ~/Developments/slimfit && gh issue comment https://github.com/sunfmin/agent-xcode/issues/9 --body details",
        ),
        (
            "other",
            "gh issue create -R other/slimfit --title 'other repo'",
        ),
        ("help", "gh issue comment -R sunfmin/slimfit --help"),
    ] {
        runs(
            &world,
            session,
            &[
                &format!("cat ~/Developments/slimfit/src/{session}.rs"),
                command,
            ],
        );
    }
    assert_eq!(
        counted(&world),
        ["src/elsewhere.rs", "src/help.rs", "src/other.rs"]
    );
}

#[test]
fn a_session_that_files_on_the_tool_was_diagnosing_it_and_one_that_files_elsewhere_was_not() {
    let world = bare("filing");
    let clone = world.home().join("Developments/slimfit");
    std::fs::create_dir_all(clone.join("src")).unwrap();
    for file in ["keep.rs", "lib.rs", "next.rs", "scan.rs"] {
        std::fs::write(clone.join("src").join(file), "fn f() {}\n").unwrap();
    }
    // Reads first, the filing after: the whole session is spared.
    let file = &format!(
        "cd {} && factorium worker file --body-file b.md slimfit 'keep misses root tests'",
        world.outside_str()
    );
    runs(
        &world,
        "worker",
        &["cat ~/Developments/slimfit/src/keep.rs", file],
    );
    let add = "factorium issue add slimfit 'x' --body y";
    runs(
        &world,
        "owner",
        &["cat ~/Developments/slimfit/src/lib.rs", add],
    );
    // Filing on another tool, or asking how to file, spares nothing.
    let elsewhere = "factorium worker file agent-xcode 'x'";
    runs(
        &world,
        "other",
        &["cat ~/Developments/slimfit/src/next.rs", elsewhere],
    );
    let asked = "factorium worker file slimfit --help";
    runs(
        &world,
        "asked",
        &["cat ~/Developments/slimfit/src/scan.rs", asked],
    );
    assert_eq!(counted(&world), ["src/next.rs", "src/scan.rs"]);
}

#[test]
fn a_comment_on_the_tool_s_issue_and_a_filing_in_a_for_loop_spare_its_reads_too() {
    let world = bare("filing-unseen");
    let clone = world.home().join("Developments/slimfit");
    std::fs::create_dir_all(clone.join("skills/slimfit")).unwrap();
    std::fs::create_dir_all(clone.join("src")).unwrap();
    for file in ["skills/slimfit/SKILL.md", "src/keep.rs", "src/lib.rs"] {
        std::fs::write(clone.join(file), "x\n").unwrap();
    }
    runs(
        &world,
        "commented",
        &[
            "cat ~/Developments/slimfit/skills/slimfit/SKILL.md",
            "factorium issue comment slimfit 8 'rewrite its description'",
        ],
    );
    runs(
        &world,
        "looped",
        &[
            "cat ~/Developments/slimfit/src/keep.rs",
            "for r in agent-xcode slimfit; do factorium issue add $r 'x' --body-file b.md; done",
        ],
    );
    runs(
        &world,
        "asked",
        &[
            "cat ~/Developments/slimfit/src/lib.rs",
            "factorium issue comment --help",
        ],
    );
    assert_eq!(counted(&world), ["src/lib.rs"]);
}

#[test]
fn a_shell_change_of_the_tool_s_repository_spares_its_reads_and_one_elsewhere_does_not() {
    let world = bare("shell-edit");
    world.dir(".claude/projects/-work/committed/subagents");
    let subagent = "committed/subagents/agent-a.jsonl";
    let tmp = world.outside();
    reads_in(&world, subagent, "committed", &tmp, 8, &["agent.rs"]);
    let sessions = [
        ("committed", "cd ~/Developments/slimfit && git commit -qm x"),
        ("sed", "sed -i '' 's/a/b/' ~/Developments/slimfit/sed.rs"),
        ("none", "cd ~/Developments/slimfit && git status"),
        ("other", "cd ~/Developments/agent-xcode && git commit -qm x"),
    ];
    let session = |name: &str, change: &str| {
        let read = format!("cat ~/Developments/slimfit/{name}.rs");
        runs(&world, name, &[&read, change]);
    };
    for (name, change) in sessions {
        session(name, change);
    }
    assert_eq!(counted(&world), ["none.rs", "other.rs"]);

    // A store that scanned them before these were taken as changes reads
    // them again, once, by itself.
    let status = Command::new("sqlite3")
        .arg(world.0.join("store.db"))
        .arg(
            "DELETE FROM working; DROP TABLE worktree; DROP TABLE brief; PRAGMA user_version = 14;",
        )
        .status()
        .unwrap();
    assert!(status.success());
    assert_eq!(counted(&world), ["none.rs", "other.rs"]);
}

/// One `PLANNER_RESPONSE` line of an `agy` transcript calling `tool` with
/// JSON-encoded string argument `key = value` at `at`.
fn agy_call_line(at: &str, tool: &str, key: &str, value: &str) -> String {
    let encoded = serde_json::to_string(value).unwrap();
    json!({
        "type": "PLANNER_RESPONSE",
        "created_at": at,
        "tool_calls": [{ "name": tool, "args": { key: encoded } }],
    })
    .to_string()
}

/// Appends one JSONL line to `path`.
fn append_line(path: &Path, line: &str) {
    use std::io::Write;
    let mut file = std::fs::OpenOptions::new().append(true).open(path).unwrap();
    writeln!(file, "{line}").unwrap();
}

#[test]
fn agy_session_editing_a_tool_outside_its_workspace_excludes_only_that_tool_even_across_scans() {
    let world = bare("agy-edit");
    let slimfit = world.home().join("Developments/slimfit");
    let xcode = world.home().join("Developments/agent-xcode");
    let other_ws = world.dir("other-workspace");
    std::fs::create_dir_all(slimfit.join("src")).unwrap();
    std::fs::create_dir_all(xcode.join("src")).unwrap();
    for path in [
        slimfit.join("src/keep.rs"),
        slimfit.join("src/other.rs"),
        slimfit.join("src/third.rs"),
        slimfit.join("src/only_edit.rs"),
        xcode.join("src/run.rs"),
    ] {
        std::fs::write(&path, "fn f() {}\n").unwrap();
    }

    let (at1, at2, at3) = (
        format!("{}T09:00:00Z", date(1)),
        format!("{}T09:01:00Z", date(1)),
        format!("{}T09:02:00Z", date(1)),
    );
    let read_slimfit = agy_read_line(&at1, &slimfit.join("src/keep.rs"));
    let read_xcode = agy_call_line(
        &at2,
        "run_command",
        "CommandLine",
        &format!("cd {} && cat src/run.rs", xcode.display()),
    );

    // Scan 1: session in `other_ws` reads both slimfit and agent-xcode.
    let transcript = world.write_agy(
        "conv-edit-later",
        &format!("{read_slimfit}\n{read_xcode}\n"),
        &[&other_ws],
        None,
    );
    assert_eq!(
        counted_keys(&world),
        ["agent-xcode:src/run.rs", "slimfit:src/keep.rs"]
    );

    // Scan 2: edit_file targets slimfit in a subsequent scan -> slimfit is excluded,
    // agent-xcode still counts.
    append_line(
        &transcript,
        &agy_call_line(
            &at3,
            "edit_file",
            "Path",
            slimfit.join("src/keep.rs").to_str().unwrap(),
        ),
    );
    assert_eq!(counted_keys(&world), ["agent-xcode:src/run.rs"]);

    // Merely reading an absolute path or cd-ing into a checkout to inspect a file
    // is not mistaken for an edit.
    let inspect_only = format!(
        "{}\n{}\n",
        agy_read_line(&at1, &slimfit.join("src/other.rs")),
        agy_call_line(
            &at2,
            "run_command",
            "CommandLine",
            &format!("cd {} && cat src/third.rs", slimfit.display()),
        )
    );
    world.write_agy("conv-inspect-only", &inspect_only, &[&other_ws], None);

    // An edit alone is not counted as a read.
    let edit_only = agy_call_line(
        &at1,
        "edit_file",
        "Path",
        slimfit.join("src/only_edit.rs").to_str().unwrap(),
    );
    world.write_agy(
        "conv-edit-only",
        &format!("{edit_only}\n"),
        &[&other_ws],
        None,
    );

    assert_eq!(
        counted_keys(&world),
        [
            "agent-xcode:src/run.rs",
            "slimfit:src/other.rs",
            "slimfit:src/third.rs",
        ]
    );
}

#[test]
fn a_session_registering_a_checkout_excludes_its_earlier_root_inventory_even_across_scans() {
    let world = bare("checkout-register");
    let wxread = world.repo("Developments/wxread", "git@github.com:sunfmin/wxread.git");
    let checkout = world.repo("checkouts/wxread", "git@github.com:sunfmin/wxread.git");
    world.checkouts(&[("wxread", &checkout)]);
    let slimfit = world.home().join("Developments/slimfit");
    std::fs::create_dir_all(slimfit.join("src")).unwrap();
    std::fs::write(slimfit.join("src/keep.rs"), "fn f() {}\n").unwrap();
    let control = world.dir("control");

    let (at1, at2, at3) = (
        format!("{}T09:00:00Z", date(1)),
        format!("{}T09:01:00Z", date(1)),
        format!("{}T09:02:00Z", date(1)),
    );

    // Scan 1: session inspects wxread root (`cd ... && ls -la`) and reads unrelated slimfit.
    let inventory = agy_call_line(
        &at1,
        "run_command",
        "CommandLine",
        &format!("cd {} && git status -sb && ls -la", wxread.display()),
    );
    let read_slimfit = agy_read_line(&at2, &slimfit.join("src/keep.rs"));
    let transcript = world.write_agy(
        "conv-register",
        &format!("{inventory}\n{read_slimfit}\n"),
        &[&control],
        None,
    );
    assert_eq!(counted_keys(&world), ["slimfit:src/keep.rs", "wxread:."]);

    // Scan 2: registration arrives in a subsequent scan -> wxread:. is excluded,
    // unrelated slimfit read still counts.
    append_line(
        &transcript,
        &agy_call_line(
            &at3,
            "run_command",
            "CommandLine",
            &format!("factorium checkout add wxread {}", wxread.display()),
        ),
    );
    assert_eq!(counted_keys(&world), ["slimfit:src/keep.rs"]);

    // Asking for `factorium checkout add --help` alone must not suppress a read.
    let asked_help = agy_call_line(
        &at2,
        "run_command",
        "CommandLine",
        "factorium checkout add wxread --help",
    );
    world.write_agy(
        "conv-register-help",
        &format!("{inventory}\n{asked_help}\n"),
        &[&control],
        None,
    );
    assert_eq!(counted_keys(&world), ["slimfit:src/keep.rs", "wxread:."]);

    // Control center remains configurable: setting it to `control` excludes both sessions.
    world.control_center(control.to_str().unwrap());
    assert_eq!(counted_keys(&world), Vec::<String>::new());
}

#[test]
fn a_v10_store_migrates_and_backfills_working_on_already_scanned_agy_records_without_since() {
    let world = bare("working-backfill");
    let slimfit = world.home().join("Developments/slimfit");
    let xcode = world.home().join("Developments/agent-xcode");
    let wxread = world.repo("Developments/wxread", "git@github.com:sunfmin/wxread.git");
    let checkout = world.repo("checkouts/wxread", "git@github.com:sunfmin/wxread.git");
    world.checkouts(&[("wxread", &checkout)]);
    let other_ws = world.dir("other-workspace");
    for path in [slimfit.join("src/keep.rs"), xcode.join("src/run.rs")] {
        std::fs::write(&path, "fn f() {}\n").unwrap();
    }

    let (at1, at2, at3) = (
        format!("{}T09:00:00Z", date(1)),
        format!("{}T09:01:00Z", date(1)),
        format!("{}T09:02:00Z", date(1)),
    );
    let read_slimfit = agy_read_line(&at1, &slimfit.join("src/keep.rs"));
    let read_xcode = agy_read_line(&at2, &xcode.join("src/run.rs"));
    let truncated_filing = json!({
        "type": "PLANNER_RESPONSE",
        "created_at": at3,
        "tool_calls": [{
            "name": "run_command",
            "args": {
                "CommandLine": "\"factorium issue add slimfit \\\"bug\\\" --body-file - <<'EOF'\\ndetails\n<truncated 512 bytes>"
            }
        }],
    })
    .to_string();
    let edit_slimfit = agy_call_line(
        &at3,
        "edit_file",
        "Path",
        slimfit.join("src/keep.rs").to_str().unwrap(),
    );
    let inspect_wxread = agy_call_line(
        &at1,
        "run_command",
        "CommandLine",
        &format!("cd {} && ls -la", wxread.display()),
    );
    let register_wxread = agy_call_line(
        &at3,
        "run_command",
        "CommandLine",
        &format!("factorium checkout add wxread {}", wxread.display()),
    );

    world.write_agy(
        "conv-file",
        &format!("{read_slimfit}\n{read_xcode}\n{truncated_filing}\n"),
        &[&other_ws],
        None,
    );
    world.write_agy(
        "conv-edit",
        &format!("{read_slimfit}\n{read_xcode}\n{edit_slimfit}\n"),
        &[&other_ws],
        None,
    );
    world.write_agy(
        "conv-register",
        &format!("{inspect_wxread}\n{read_xcode}\n{register_wxread}\n"),
        &[&other_ws],
        None,
    );

    // Initial scan writes `scanned` (`placed = 1`, `lines = 3`) and `friction`.
    world.doctor(&[]);
    let (before, _) = world.run(&["db", "export"]);
    let frictions_before = before["tables"]["friction"].as_array().unwrap().len();
    assert_eq!(frictions_before, 6, "{before}");

    // Simulate a schema version 10 store scanned before those `working` rows
    // were discovered: `placed = 1`, `lines = 3`, `working` empty.
    let status = Command::new("sqlite3")
        .arg(world.0.join("store.db"))
        .arg(
            "DELETE FROM working; DROP TABLE worktree; DROP TABLE brief; PRAGMA user_version = 10;",
        )
        .status()
        .unwrap();
    assert!(status.success());

    // Next `doctor` without `--since` migrates, reopens all 3 records with
    // `lines = 0`, backfills `working`, and counts only `agent-xcode`.
    let doctor = world.doctor(&[]);
    assert_eq!(
        doctor["read"],
        json!({ "records": 3, "lines": 0 }),
        "{doctor}"
    );
    assert_eq!(counted_keys(&world), ["agent-xcode:src/run.rs"]);
    assert_eq!(doctor["tools"][0]["frictions"], 3, "{doctor}");
    assert_eq!(doctor["tools"][0]["sessions"], 3, "{doctor}");

    let (export, _) = world.run(&["db", "export"]);
    assert_eq!(
        export["version"],
        json!(frictionfit_core::STEPS.len()),
        "{export}"
    );
    assert_eq!(
        export["tables"]["friction"].as_array().unwrap().len(),
        frictions_before,
        "backfill must not duplicate friction rows: {export}"
    );
    let working: BTreeSet<(String, String)> = export["tables"]["working"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            (
                row["session"].as_str().unwrap().to_owned(),
                row["tool"].as_str().unwrap().to_owned(),
            )
        })
        .collect();
    assert_eq!(
        working,
        BTreeSet::from([
            ("conv-edit".into(), "slimfit".into()),
            ("conv-file".into(), "slimfit".into()),
            ("conv-register".into(), "wxread".into()),
        ]),
        "{export}"
    );

    // `next --all` also sees only the unrelated tool, and a follow-up scan
    // reopens 0 records.
    let plan = next(&world, &["--dry-run"]);
    assert_eq!(task_keys(&plan), ["agent-xcode:src/run.rs"], "{plan}");
    assert_eq!(world.doctor(&[])["read"]["records"], 0);
}

/// The key of mattpocock-cli's missed-tool frictions.
const MISSED_KEY: &str = "mattpocock-cli:skills/mattpocock-cli/SKILL.md#description";

/// A world begun now, mattpocock-cli a tool beside slimfit and agent-xcode,
/// holding each fixture of `names` run tomorrow in `outside/desk`.
fn missing(test: &str, names: &[&str]) -> World {
    let world = bare(test);
    let checkout = world.repo(
        "checkouts/mattpocock-cli",
        "https://github.com/sunfmin/mattpocock-cli",
    );
    world.checkouts(&[("mattpocock-cli", &checkout)]);
    std::fs::create_dir_all(world.outside().join("desk")).unwrap();
    for name in names {
        world.record(name, &date(1));
    }
    world
}

#[test]
fn a_tool_named_by_the_person_or_run_after_a_detour_is_missed_but_not_in_the_control_center() {
    let world = missing("missed", &["missed-named.jsonl", "missed-detour.jsonl"]);
    // A tool the session ran before is no missed tool, nor one after a
    // tool's command rather than its help.
    runs(
        &world,
        "s-ran",
        &[
            "mattpocock-cli check",
            "slimfit --help",
            "mattpocock-cli help tdd",
        ],
    );
    runs(
        &world,
        "s-used",
        &["slimfit check", "agent-xcode help render"],
    );
    let answer = world.doctor(&[]);
    assert_eq!(answer["findings"], json!([]), "findings: {answer}");
    assert_eq!(
        answer["tools"],
        json!([{
        "tool": "mattpocock-cli", "frictions": 2, "sessions": 2,
        "keys": [{ "key": MISSED_KEY, "frictions": 2, "sessions": 2 }],
        }]),
        "only s-named and s-detour miss mattpocock-cli: {answer}"
    );
    let (export, code) = world.run(&["db", "export"]);
    assert_eq!(code, 0, "db export failed: {export}");
    assert!(
        !export.to_string().contains("USER-SAID-THIS"),
        "user text kept: {export}"
    );
    let mut frictions = export["tables"]["friction"].as_array().unwrap().clone();
    for row in &mut frictions {
        row["evidence"] = serde_json::from_str(row["evidence"].as_str().unwrap()).unwrap();
    }
    let find = |id: &str| {
        frictions
            .iter()
            .find(|row| row["session"] == id)
            .unwrap_or_else(|| panic!("missing friction for {id}: {frictions:?}"))
    };
    let named = find("s-named");
    assert_eq!(named["tool"], "mattpocock-cli", "named tool: {named}");
    assert_eq!(
        named["evidence"],
        json!({
            "calls": ["mattpocock-cli help upstream", "mattpocock-cli check"],
            "helps": [],
            "text": "Following mattpocock-cli's review steps for this repository.",
            "named": true,
        }),
        "named evidence: {named}"
    );
    let detour = find("s-detour");
    assert_eq!(
        detour["evidence"]["calls"],
        json!(["slimfit --help", "mattpocock-cli help upstream"]),
        "detour calls: {detour}"
    );
    assert_eq!(
        detour["evidence"]["helps"],
        json!(["slimfit --help"]),
        "detour helps: {detour}"
    );
    // The same sessions in the control center miss nothing.
    world.control_center(&world.outside_str());
    assert_eq!(counted_keys(&world), Vec::<String>::new(), "control center");
}

#[test]
fn next_all_groups_missed_tools_in_a_report_of_their_own_naming_the_skill_s_description() {
    let world = missing(
        "missed-next",
        &["missed-named.jsonl", "missed-detour.jsonl"],
    );
    let answer = next(&world, &[]);
    assert_eq!(answer["findings"], json!([]), "{answer}");
    let filed = &answer["tasks"];
    assert_eq!(
        (&filed[0]["tool"], &filed[0]["keys"], &filed[0]["frictions"]),
        (&json!("mattpocock-cli"), &json!([MISSED_KEY]), &json!(2)),
        "{answer}"
    );
    assert_eq!(filed.as_array().unwrap().len(), 1, "{answer}");
    let report = &filed[0];
    assert_eq!(report["kind"], "skill");
    assert_eq!(
        report["title"],
        "friction report mattpocock-cli: missed in 2 sessions: its when-to-use sentence did not get it chosen"
    );
    let body = report["body"].as_str().unwrap();
    for said in [
        "Change the `description` of `skills/mattpocock-cli/SKILL.md`",
        "The person named `mattpocock-cli`",
        "A detour: ",
        "slimfit --help\nmattpocock-cli help upstream\n",
    ] {
        assert!(body.contains(said), "{said}: {body}");
    }
    assert_eq!(key_lines(body), [format!("friction-key: {MISSED_KEY}")]);
    assert!(!body.contains("USER-SAID-THIS"), "{body}");
    assert!(!body.contains("重构"), "{body}");
    // A later session joins the same task.
    let at = format!("{}T11:00:00.000Z", date(1));
    let desk = world.outside().join("desk");
    let lines = [
        json!({ "type": "user", "cwd": desk, "sessionId": "s-later", "timestamp": at,
                "origin": { "kind": "human" },
                "message": { "role": "user", "content": "USER-SAID-LATER try mattpocock-cli" } }),
        json!({ "type": "assistant", "cwd": desk, "sessionId": "s-later", "timestamp": at,
                "message": { "role": "assistant", "content": [
                    { "type": "tool_use", "id": "t1", "name": "Bash", "input": {
                        "command": "mattpocock-cli check" } } ] } }),
    ];
    let text: String = lines.iter().map(|line| format!("{line}\n")).collect();
    world.write_record("s-later.jsonl", &text);
    let answer = next(&world, &[]);
    let task = &answer["tasks"][0];
    assert_eq!(task["keys"], json!([MISSED_KEY]));
    assert_eq!(task["frictions"], 3);
    let body = task["body"].as_str().unwrap();
    assert!(body.contains("Session s-later"), "{body}");
    assert!(!body.contains("USER-SAID-LATER"), "{body}");
}

/// Asserts the store of `world` keeps or counts no missed tool, naming the
/// sessions that miss one.
fn misses_none(world: &World) {
    let answer = world.doctor(&[]);
    assert_eq!(answer["findings"], json!([]), "{answer}");
    let rows = world.frictions();
    let missed = |row: &Value| format!("{} misses {}", row["session"], row["tool"]);
    let kept = Vec::from_iter(rows.iter().map(missed));
    assert_eq!(answer["tools"], json!([]), "{kept:#?}");
}

/// Add tools beside the other discovered checkouts.
fn listed(world: &World, tools: &[&str]) {
    for tool in tools {
        let origin = format!("https://github.com/sunfmin/{tool}");
        let checkout = world.repo(&format!("checkouts/{tool}"), &origin);
        world.checkouts(&[(tool, &checkout)]);
    }
}

#[test]
fn a_session_sent_to_the_tools_it_ran_or_at_another_step_misses_none() {
    let fixtures = [
        "missed-not-person-names-other.jsonl",
        "missed-not-worker-protocol.jsonl",
        "missed-not-one-call.jsonl",
        "missed-not-prescribed.jsonl",
        "missed-not-later-step.jsonl",
        "missed-not-factorium-typed.jsonl",
        "missed-not-starting-prompt.jsonl",
        "missed-not-path.jsonl",
        "missed-not-not-installed.jsonl",
    ];
    let world = missing("missed-not", &fixtures);
    listed(
        &world,
        &[
            "agent-cli",
            "dockhand",
            "factorium",
            "factorium-rex",
            "lightbox",
            "moonlight",
            "ringmaster",
            "rolesmith",
            "truefit",
        ],
    );
    // After another tool's help, the worker's protocol, and a call that runs
    // that other tool too.
    let protocol = ["slimfit --help", "factorium worker done"];
    runs(&world, "s-protocol", &protocol);
    runs(
        &world,
        "worker-ask",
        &["slimfit --help", "ringmaster ask 5"],
    );
    runs(
        &world,
        "worker-done",
        &["slimfit --help", "ringmaster done 5"],
    );
    let both = ["truefit --help", "truefit model --help; moonlight --help"];
    runs(&world, "s-both", &both);
    misses_none(&world);

    runs(&world, "list", &["slimfit --help", "ringmaster list"]);
    runs(&world, "other-done", &["slimfit --help", "moonlight done"]);
    assert_eq!(
        counted_keys(&world),
        [
            "moonlight:skills/moonlight/SKILL.md#description",
            "ringmaster:skills/ringmaster/SKILL.md#description",
        ]
    );
}

#[test]
fn tools_run_by_calls_of_one_message_are_no_detour_but_by_those_of_two_are() {
    let world = missing("missed-message", &["missed-not-one-message.jsonl"]);
    listed(&world, &["tide-cli"]);
    misses_none(&world);
    // The second call in a message of its own.
    let one = world.fixture("missed-not-one-message.jsonl", &date(1));
    let (before, last) = one.trim_end().rsplit_once('\n').unwrap();
    let two = format!("{before}\n{}\n", last.replace("msg_1", "msg_2"));
    assert_ne!(two, one);
    world.write_record("missed-not-one-message.jsonl", &two);
    let store = world.0.join("store.db");
    world.doctor(&["--since", &date(0)]);
    let key = "tide-cli:skills/tide-cli/SKILL.md#description";
    assert_eq!(counted_keys(&world), [key]);
    // One the version before kept is dropped, its record read again, once.
    world.write_record("missed-not-one-message.jsonl", &one);
    let back = "DROP TABLE worktree; DROP TABLE brief; PRAGMA user_version = 11";
    let status = Command::new("sqlite3").arg(store).arg(back).status();
    assert!(status.unwrap().success());
    misses_none(&world);
    // An `agy` entry is one message, whatever calls it holds.
    let at = format!("{}T10:00:00Z", date(1));
    let call = |command: &str| {
        let line = agy_call_line(&at, "run_command", "CommandLine", command);
        serde_json::from_str::<Value>(&line).unwrap()
    };
    let (mut both, tool) = (call("slimfit --help"), call("tide-cli --help"));
    let calls = both["tool_calls"].as_array_mut().unwrap();
    calls.push(tool["tool_calls"][0].clone());
    let desk = world.outside().join("desk");
    world.write_agy("conv-one", &format!("{both}\n"), &[&desk], None);
    misses_none(&world);
    let two = format!("{}\n{tool}\n", call("slimfit --help"));
    world.write_agy("conv-two", &two, &[&desk], None);
    assert_eq!(counted_keys(&world), [key]);
}

#[test]
fn a_worker_whose_issue_names_either_tool_of_a_detour_misses_none() {
    let world = missing("missed-issue", &[]);
    let tools = [
        "factorium",
        "factorium-rex",
        "hoist",
        "rolesmith",
        "tide-cli",
        "truefit",
    ];
    listed(&world, &tools);
    for (title, body) in [
        ("Run rolesmith sync --global after each cut", "Do it."),
        ("Split the package", "Keep `truefit check` green."),
        (
            "Name the needs",
            "Declare them the way factorium.toml does.",
        ),
    ] {
        world.worker("hoist", title, body);
    }
    // One whose issue names neither.
    world.worker("hoist", "Hoist more", "Hoist it.");
    for name in ["tool", "other", "file"] {
        world.record(&format!("missed-not-issue-names-{name}.jsonl"), &date(1));
    }
    misses_none(&world);
    let detour = world.fixture("missed-not-issue-names-other.jsonl", &date(1));
    let detour = detour
        .replace("hoist-2-1", "hoist-4-1")
        .replace("s-issue", "s-none");
    world.write_record("none.jsonl", &detour);
    let key = "factorium-rex:skills/factorium-rex/SKILL.md#description";
    assert_eq!(counted_keys(&world), [key]);
}

#[test]
fn a_tool_first_run_as_a_step_of_the_gate_of_the_repo_it_ran_in_is_not_missed() {
    let world = missing("missed-gate", &[]);
    listed(&world, &["docfit", "hoist", "truefit"]);
    world.worker("hoist", "Record the mutants", "Pick them and record them.");
    let hoist = world.home().join("checkouts/hoist");
    let write = |file: &str, text: &str| std::fs::write(hoist.join(file), text).unwrap();
    write("gate.sh", "#!/bin/sh\n./checks.sh && truefit check\n");
    std::fs::create_dir_all(hoist.join("packaging")).unwrap();
    write("packaging/release.sh", "docfit next\n");
    write(
        "checks.sh",
        "#!/bin/sh\nif ! docfit check; then exit 1; fi\ndocfit restates --help\ndocfit ratchet\n",
    );
    world.record("missed-not-gate-step.jsonl", &date(1));
    misses_none(&world);
    // What the gate does not run, only its cut or for help, and the gate's
    // step run outside the repo, each in a session of its own.
    let own = hoist.to_str().unwrap();
    let desk = world.outside_str();
    let docfit = "docfit:skills/docfit/SKILL.md#description";
    let mut missed = 0;
    for (session, cwd, command) in [
        ("cut", own, "docfit next"),
        ("help", own, "docfit check --help"),
        ("helped", own, "docfit restates README.md"),
        ("outside", &*desk, "docfit check"),
        ("left", own, "cd /; docfit check"),
    ] {
        runs_in(&world, session, &[(cwd, "slimfit --help"), (cwd, command)]);
        missed += 1;
        let answer = world.doctor(&[]);
        let keys = json!([{ "key": docfit, "frictions": missed, "sessions": missed }]);
        assert_eq!(answer["tools"][0]["keys"], keys, "{session}: {answer}");
    }
    // The step run after a `cd` into the repo is one.
    let into = format!("cd {own} && docfit check");
    runs_in(&world, "into", &[(&desk, "slimfit --help"), (&desk, &into)]);
    let answer = world.doctor(&[]);
    assert_eq!(answer["tools"][0]["sessions"], missed, "{answer}");
    // Another tool's command of the same name as a step's is none.
    let other = [(own, "slimfit --help"), (own, "truefit ratchet")];
    runs_in(&world, "other", &other);
    let truefit = "truefit:skills/truefit/SKILL.md#description";
    assert_eq!(counted_keys(&world), [docfit, truefit]);
}

#[test]
fn a_subagent_misses_no_tool_its_main_record_or_its_prompt_ran_or_named_before() {
    let world = missing("missed-subagent", &[]);
    listed(&world, &["docfit", "truefit"]);
    let main = world.fixture("missed-not-main-ran.jsonl", &date(1));
    let sub = world.fixture("missed-not-main-ran-subagent.jsonl", &date(1));
    // Each session of its own: its main record, and its subagent's.
    let write = |id: &str, main: &str, sub: &str| {
        let own = |text: &str| text.replace("s-main", id);
        world.write_record(&format!("{id}.jsonl"), &own(main));
        world.write_record(&format!("{id}/subagents/agent-a1.jsonl"), &own(sub));
    };
    let unrun = main.replace("truefit --help | head -80", "ls");
    let told = |says: &str| sub.replace("exactly.", says);
    write("s-main", &main, &sub);
    let asks = unrun.replace(
        "{\"type\":\"tool_use\",\"id\":\"t1\"",
        "{\"type\":\"text\",\"text\":\"Keep truefit green.\"},{\"type\":\"tool_use\",\"id\":\"t1\"",
    );
    assert_ne!(asks, unrun);
    write("s-wrote", &asks, &sub);
    write("s-told", &unrun, &told("and keep `truefit check` green."));
    write("s-other", &unrun, &told("and cut to docfit's budgets."));
    misses_none(&world);
    // A main record that ran it only after its subagent did, or as it did,
    // sent it nowhere; nor did a line the harness wrote the subagent.
    write("s-after", &main.replace("T10:00:00", "T10:05:00"), &sub);
    write("s-as", &main.replace("T10:00:00", "T10:02:20"), &sub);
    let prompt = told("and keep `truefit check` green.");
    let harness = prompt.lines().next().unwrap();
    let harness = harness.replace("\"isSidechain\"", "\"isMeta\":true,\"isSidechain\"");
    write("s-meta", &unrun, &format!("{harness}\n{sub}"));
    write("s-unrun", &unrun, &sub);
    let key = "truefit:skills/truefit/SKILL.md#description";
    assert_eq!(counted_keys(&world), [key]);
    let sessions = || {
        let rows = world.frictions();
        let session = |row: &Value| row["session"].as_str().unwrap().to_owned();
        Vec::from_iter(rows.iter().map(session))
    };
    assert_eq!(sessions(), ["s-after", "s-as", "s-meta", "s-unrun"]);
    // One the version before kept is dropped, its record read again, once.
    world.write_record("s-after.jsonl", &main.replace("s-main", "s-after"));
    let store = world.0.join("store.db");
    let back = "DROP TABLE worktree; DROP TABLE brief; PRAGMA user_version = 8";
    let status = Command::new("sqlite3").arg(store).arg(back).status();
    assert!(status.unwrap().success());
    assert_eq!(counted_keys(&world), [key]);
    assert_eq!(sessions(), ["s-as", "s-meta", "s-unrun"]);
}

#[test]
fn a_record_read_again_drops_or_rewrites_the_misses_it_shows_otherwise_each_a_change() {
    let world = missing("missed-dropped", &["missed-detour.jsonl"]);
    let fixture = world.fixture("missed-not-not-installed.jsonl", &date(1));
    listed(&world, &["dockhand"]);
    let lines = Vec::from_iter(fixture.split_inclusive('\n'));
    // The call is kept before its answer is written.
    world.write_record("dockhand.jsonl", &lines[..2].concat());
    let dockhand = "dockhand:skills/dockhand/SKILL.md#description";
    assert_eq!(counted_keys(&world), [dockhand, MISSED_KEY]);
    let cursor = world.doctor(&[])["cursor"].as_str().unwrap().to_owned();
    world.write_record("dockhand.jsonl", &fixture);
    assert_eq!(counted_keys(&world), [MISSED_KEY]);
    let (changes, _) = changes(&world, &cursor);
    let [dropped] = &of_kind(&changes, "friction")[..] else {
        panic!("not one change: {changes:?}");
    };
    assert_eq!(dropped["from"]["tool"], "dockhand", "{dropped}");
    assert_eq!(dropped["to"], Value::Null, "{dropped}");
    // One an older release kept as named, its record yet to be read again.
    let kept = world.frictions();
    let sql = "UPDATE friction SET evidence = '{\"calls\":[],\"helps\":[],\"named\":true}'; \
               UPDATE scanned SET placed = 0";
    let store = world.0.join("store.db");
    let status = Command::new("sqlite3").arg(store).arg(sql).status();
    assert!(status.unwrap().success());
    assert_eq!(counted_keys(&world), [MISSED_KEY]);
    assert_eq!(world.frictions(), kept);
}

#[test]
fn a_named_tool_only_asked_for_help_or_version_is_not_missed_and_re_read_drops_it() {
    let world = missing("missed-inspect", &[]);
    listed(&world, &["dockhand"]);
    let desk = world.outside().join("desk");
    let at = |sec: &str| format!("{}T10:00:{sec}.000Z", date(1));
    let user = |session: &str, text: &str| {
        json!({ "type": "user", "cwd": desk, "sessionId": session, "timestamp": at("00"),
                "origin": { "kind": "human" },
                "message": { "role": "user", "content": text } })
    };
    let call = |session: &str, id: &str, sec: &str, cmd: &str| {
        json!({ "type": "assistant", "cwd": desk, "sessionId": session, "timestamp": at(sec),
                "message": { "role": "assistant", "content": [
                    { "type": "tool_use", "id": id, "name": "Bash", "input": { "command": cmd } }
                ] } })
    };

    // Inspecting help and version only: never counted.
    let inspect = [
        user("s-inspect", "Check how dockhand did it"),
        call(
            "s-inspect",
            "t1",
            "10",
            "command -v dockhand; dockhand --version; dockhand --help 2>&1 | head -120",
        ),
        call("s-inspect", "t2", "20", "dockhand $c --help"),
        call("s-inspect", "t3", "30", "dockhand help mac"),
    ];
    let inspect_text: String = inspect.iter().map(|line| format!("{line}\n")).collect();
    world.write_record("inspect.jsonl", &inspect_text);
    misses_none(&world);

    // One an older release kept on line 1 is dropped when the migration
    // re-reads records with a missed tool, once.
    let record = world
        .home()
        .join(".claude/projects/-work/inspect.jsonl")
        .to_string_lossy()
        .into_owned();
    let store = world.0.join("store.db");
    let seed = format!(
        "INSERT INTO friction (record, line, tool, file, session, at, evidence) \
         VALUES ('{record}', 1, 'dockhand', 'skills/dockhand/SKILL.md#description', \
           's-inspect', '{}', '{{\"calls\":[\"dockhand --help\"],\"helps\":[],\"named\":true}}'); \
         DROP TABLE worktree; DROP TABLE brief; PRAGMA user_version = 12;",
        at("10")
    );
    let status = Command::new("sqlite3").arg(&store).arg(&seed).status();
    assert!(status.unwrap().success());
    misses_none(&world);

    // Incremental scan: help first records nothing; once a real command is
    // appended later, the missed tool is recorded at the first run's line.
    let help_only = [
        user("s-used", "Run dockhand"),
        call("s-used", "u1", "10", "dockhand --help"),
    ];
    let help_text: String = help_only.iter().map(|line| format!("{line}\n")).collect();
    world.write_record("used.jsonl", &help_text);
    misses_none(&world);
    let with_real = format!(
        "{help_text}{}\n",
        call("s-used", "u2", "20", "dockhand doctor")
    );
    world.write_record("used.jsonl", &with_real);
    let dockhand = "dockhand:skills/dockhand/SKILL.md#description";
    assert_eq!(counted_keys(&world), [dockhand]);
    let [row] = &world.frictions()[..] else {
        panic!("not one friction: {:?}", world.frictions());
    };
    assert_eq!(row["line"], 1, "{row}");
    assert_eq!(
        row["evidence"]["calls"],
        json!(["dockhand --help", "dockhand doctor"]),
        "{row}"
    );
}

/// The checkouts `export`'s surveys read, sorted, one for each row kept.
fn surveyed_checkouts(export: &Value) -> Vec<&str> {
    let rows = export["tables"]["surveyed"].as_array().unwrap();
    let mut checkouts: Vec<_> = rows
        .iter()
        .map(|row| row["checkout"].as_str().unwrap())
        .collect();
    checkouts.sort();
    checkouts
}

#[test]
fn a_brace_listed_survey_across_unregistered_sibling_repositories_is_no_friction() {
    let world = bare("brace-survey");
    let dockhand_origin = "git@github.com:sunfmin/dockhand.git";
    let checkout = world.repo("checkouts/dockhand", dockhand_origin);
    let dockhand = world.repo("Developments/dockhand", dockhand_origin);
    world.checkouts(&[("dockhand", &checkout)]);
    // Sibling repositories: neither is registered in factorium; moonlight has
    // an origin URL while ringmaster is a local-only git repository.
    let moonlight = world.repo(
        "Developments/moonlight",
        "git@github.com:sunfmin/moonlight.git",
    );
    let ringmaster = world.repo("Developments/ringmaster", "");
    std::fs::write(
        ringmaster.join(".git/config"),
        "[core]\n\trepositoryformatversion = 0\n\tbare = false\n",
    )
    .unwrap();
    // Each repository tracks package manifests (`moon.mod` and `*/moon.pkg`).
    for repo in [&dockhand, &moonlight, &ringmaster] {
        for sub in ["core", "cli"] {
            std::fs::create_dir_all(repo.join(sub)).unwrap();
            std::fs::write(repo.join(sub).join("moon.pkg"), "options(link: {})\n").unwrap();
        }
        std::fs::write(repo.join("moon.mod"), "name = \"example\"\n").unwrap();
        let mut git = world.git();
        git.arg("-C")
            .arg(repo)
            .args(["add", "moon.mod", "core/moon.pkg", "cli/moon.pkg"]);
        assert!(git.status().unwrap().success());
    }
    world.dir("Developments/boltdisplay/BoltDisplay-Receiver/TBReceiverC");

    // 1. Fresh scan of the recorded MoonBit manifest survey call: neither
    // `dockhand:moon.mod` nor `dockhand:.` counts in `doctor` or `next --all`.
    // The line before it is the same call from before the scan's start, which
    // keeps no friction and so is no survey, on either scan.
    let survey = "survey-brace-repositories.jsonl";
    let lines = world.fixture(survey, &date(-1)) + &world.fixture(survey, &date(1));
    world.write_record(survey, &lines);
    let doctor = world.doctor(&[]);
    assert_eq!(doctor["tools"], json!([]), "{doctor}");
    assert_eq!(doctor["findings"], json!([]), "{doctor}");
    let answer = next(&world, &[]);
    assert_eq!(answer["tasks"], json!([]), "{answer}");
    assert_eq!(printed_plan(&world), "");

    let (export, _) = world.run(&["db", "export"]);
    // Each by its origin, the local-only one by its real root.
    let root = ringmaster.canonicalize().unwrap();
    let read = [
        root.to_str().unwrap(),
        "dockhand",
        "github.com/sunfmin/moonlight",
    ];
    assert_eq!(surveyed_checkouts(&export), read, "{export}");
    let frictions_before = export["tables"]["friction"].as_array().unwrap().len();
    assert_eq!(frictions_before, 2, "{export}");

    // 2. Already-recorded case (store migrated from schema v13 where the call
    // was already scanned with `placed = 1`, frictions kept, and `surveyed`
    // empty): running `doctor` and `next --all` without `--since` backfills
    // `surveyed` and reports nothing.
    let status = Command::new("sqlite3")
        .arg(world.0.join("store.db"))
        .arg("DELETE FROM surveyed; DROP TABLE worktree; DROP TABLE brief; PRAGMA user_version = 13;")
        .status()
        .unwrap();
    assert!(status.success());
    let doctor = world.doctor(&[]);
    assert_eq!(
        doctor["read"],
        json!({ "records": 1, "lines": 0 }),
        "{doctor}"
    );
    assert_eq!(doctor["tools"], json!([]), "{doctor}");
    let answer = next(&world, &[]);
    assert_eq!(answer["tasks"], json!([]), "{answer}");
    assert_eq!(printed_plan(&world), "");
    let (export, _) = world.run(&["db", "export"]);
    assert_eq!(
        export["tables"]["friction"].as_array().unwrap().len(),
        frictions_before,
        "backfill must not duplicate friction rows: {export}"
    );
    assert_eq!(surveyed_checkouts(&export), read, "{export}");

    // 3. A separate read of one tool's source still counts, and a brace list
    // of subdirectories within one repository alone does not establish a
    // cross-repository survey.
    runs(
        &world,
        "separate",
        &[
            "cat ~/Developments/dockhand/moon.mod",
            "grep -rln \"exports\" ~/Developments/dockhand/{core,cli}/**/moon.pkg",
        ],
    );
    let expected = ["dockhand:cli", "dockhand:core", "dockhand:moon.mod"];
    assert_eq!(counted_keys(&world), expected);
    let answer = next(&world, &[]);
    let mut filed = task_keys(&answer);
    filed.sort();
    assert_eq!(filed, expected, "{answer}");
}

#[test]
fn a_cd_survey_beside_an_unregistered_sibling_repo_is_no_friction_while_cd_without_a_reader_counts()
{
    let world = bare("cd-survey");
    let rex_origin = "git@github.com:sunfmin/factorium-rex.git";
    let checkout = world.repo("checkouts/factorium-rex", rex_origin);
    let rex = world.repo("Developments/factorium-rex", rex_origin);
    world.checkouts(&[("factorium-rex", &checkout)]);
    // Unregistered sibling git repository on disk.
    let ringmaster = world.repo(
        "Developments/ringmaster",
        "https://github.com/sunfmin/ringmaster.git",
    );
    world.dir("Developments/empty");
    for (repo, files) in [
        (&rex, &["service/service.mbt", "service/moon.pkg"][..]),
        (
            &ringmaster,
            &[
                "core/core.mbt",
                "core/core_test.mbt",
                "cmd/main/main.mbt",
                "service/service.mbt",
            ],
        ),
    ] {
        for file in files {
            let path = repo.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, "// mbt\n").unwrap();
        }
    }

    // 1. Fresh scan of the `cd`-reached survey call (line 519 shape): neither
    // `factorium-rex:service/service.mbt` nor `factorium-rex:service/moon.pkg`
    // is counted by `doctor` or reported by `next --all`.
    world.record("survey-cd-unregistered.jsonl", &date(1));
    let doctor = world.doctor(&[]);
    assert_eq!(doctor["tools"], json!([]), "{doctor}");
    assert_eq!(doctor["findings"], json!([]), "{doctor}");
    let answer = next(&world, &[]);
    assert_eq!(answer["tasks"], json!([]), "{answer}");
    assert_eq!(printed_plan(&world), "");
    let (export, _) = world.run(&["db", "export"]);
    let read = ["factorium-rex", "github.com/sunfmin/ringmaster"];
    assert_eq!(surveyed_checkouts(&export), read, "{export}");
    assert_eq!(
        export["tables"]["friction"].as_array().unwrap().len(),
        2,
        "{export}"
    );

    // 2. `cd` into the unregistered repo without a direct shell reader on it
    // (line 535 shape) and reading the single registered tool alone both still
    // count as frictions and are filed by `next --all`.
    let cd_no_reader = "cd ~/Developments/ringmaster; \
        L=~/.local/share/tide-cli/moon/lib/core/async; \
        grep -n 'stdin' $L/stdio/pkg.generated.mbti; \
        sed -n 225,285p ~/Developments/factorium-rex/service/service.mbt\n\
        cat > /tmp/rm_core.py <<'E'\nopen('core/core.mbt').read()\nE\n\
        uv run -q python /tmp/rm_core.py; rm /tmp/rm_core.py; \
        git diff --stat 2>/dev/null; . scripts/moon-path; moon check --target native core";
    runs(
        &world,
        "solo",
        &[
            cd_no_reader,
            "cd ~/Developments/factorium-rex; grep -n 'idle' -r service/*.mbt | head -60",
        ],
    );
    let expected = ["factorium-rex:service", "factorium-rex:service/service.mbt"];
    assert_eq!(counted_keys(&world), expected);
    let answer = next(&world, &[]);
    let mut filed = task_keys(&answer);
    filed.sort();
    assert_eq!(filed, expected, "{answer}");
}
