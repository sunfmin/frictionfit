//! The real binary: what it prints on stdout and how it exits, run against
//! a home of its own (session records, clones made with the real git) and
//! a stand-in for factorium.

use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

/// The binary cargo built for these tests.
const BINARY: &str = env!("CARGO_BIN_EXE_frictionfit");

/// The environment variable that says where the store is.
const DB: &str = "FRICTIONFIT_DB";

/// The fixtures' own directory.
const FIXTURES: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../fixtures");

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
/// session records the binary reads, clones of the tools, a store, and a
/// stand-in `factorium` first on the PATH.
struct World(PathBuf);

impl World {
    fn new(test: &str) -> World {
        let name = format!("{}-{test}-{}", env!("CARGO_PKG_NAME"), std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("home/.claude/projects/-work")).unwrap();
        std::fs::create_dir_all(dir.join("bin")).unwrap();
        let world = World(dir);
        world.checkouts(&[]);
        world
    }

    fn home(&self) -> PathBuf {
        self.0.join("home")
    }

    /// A git repository at `path` under the home, its origin `origin`.
    fn repo(&self, path: &str, origin: &str) -> PathBuf {
        let repo = self.home().join(path);
        std::fs::create_dir_all(repo.join("src")).unwrap();
        std::fs::write(repo.join("src/keep.rs"), "fn keep() {}\n").unwrap();
        for args in [&["init", "-q"][..], &["remote", "add", "origin", origin]] {
            let status = self.git().current_dir(&repo).args(args).status().unwrap();
            assert!(status.success(), "git {args:?}");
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

    /// The stand-in factorium answers `checkout list` with `checkouts`,
    /// each a name and a path, as factorium does.
    fn checkouts(&self, checkouts: &[(&str, &Path)]) {
        let rows: Vec<Value> = checkouts
            .iter()
            .map(|(name, path)| json!({ "name": name, "path": path, "base": "main", "proving": "proving", "role": null, "idle_off": false }))
            .collect();
        let script = format!(
            "#!/bin/sh\n[ \"$1 $2\" = 'checkout list' ] || exit 2\nprintf '%s\\n' '{}'\n",
            Value::Array(rows)
        );
        let path = self.0.join("bin/factorium");
        std::fs::write(&path, script).unwrap();
        let status = Command::new("chmod").arg("+x").arg(&path).status().unwrap();
        assert!(status.success());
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
        let mut text = std::fs::read_to_string(format!("{FIXTURES}/{name}")).unwrap();
        let home = self.home();
        for fixture_home in FIXTURE_HOMES {
            text = text.replace(fixture_home, home.to_str().unwrap());
        }
        text = text.replace(FIXTURE_DATE, &format!("{date}T"));
        self.write_record(name, &text);
    }

    fn write_record(&self, name: &str, text: &str) {
        let path = self.home().join(".claude/projects/-work").join(name);
        std::fs::write(path, text).unwrap();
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
            .env("HOME", self.home())
            .env("PATH", path)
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
/// tomorrow: after `init`, within the last 30 days.
fn begun(test: &str, name: &str) -> World {
    let world = World::new(test);
    world.tools();
    world.record(name, &date(1));
    let (started, code) = world.run(&["init"]);
    assert_eq!(
        (started["changed"].clone(), code),
        (json!(true), 0),
        "{started}"
    );
    world
}

#[test]
fn agent_xcode_s_runtime_read_by_ls_find_and_gh_api_is_frictions_with_its_help_before() {
    let world = begun("agent-xcode", "agent-xcode-render-runtime.jsonl");
    let answer = world.doctor(&[]);
    let runtime = "agent-xcode:swift/AgentXcodeRuntime/Sources/AgentXcodeRenderTesting";
    let expected = json!([{
        "tool": "agent-xcode", "frictions": 3, "sessions": 1,
        "keys": [
            { "key": "agent-xcode:.", "frictions": 2, "sessions": 1 },
            { "key": runtime, "frictions": 1, "sessions": 1 },
        ],
    }]);
    assert_eq!(answer["tools"], expected, "{answer}");
    assert_eq!(answer["findings"], json!([]), "{answer}");
    let frictions = world.frictions();
    let calls: Vec<&str> = frictions
        .iter()
        .map(|row| row["evidence"]["calls"][0].as_str().unwrap())
        .collect();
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
    for row in &frictions {
        assert_eq!(row["evidence"]["helps"], json!(AGENT_XCODE_HELP), "{row}");
        assert_eq!(row["tool"], "agent-xcode");
    }
}

#[test]
fn slimfit_s_keep_read_in_a_clone_is_frictions_with_its_help_before() {
    let world = begun("slimfit", "slimfit-keep-source.jsonl");
    let answer = world.doctor(&[]);
    let expected = json!([{
        "tool": "slimfit", "frictions": 3, "sessions": 1,
        "keys": [
            { "key": "slimfit:.", "frictions": 2, "sessions": 1 },
            { "key": "slimfit:src/keep.rs", "frictions": 1, "sessions": 1 },
        ],
    }]);
    assert_eq!(answer["tools"], expected, "{answer}");
    let frictions = world.frictions();
    let keep = frictions
        .iter()
        .find(|row| row["file"] == "src/keep.rs")
        .unwrap();
    let helps = keep["evidence"]["helps"].as_array().unwrap();
    for help in ["slimfit keep --help", "slimfit help"] {
        assert!(helps.contains(&json!(help)), "{keep}");
    }
    let said =
        "slimfit's `keep` won't record a Swift test, so I'm looking for where slimfit refuses it.";
    assert_eq!(keep["evidence"]["text"], said, "{keep}");
}

#[test]
fn a_session_in_the_tool_s_own_worktree_reads_its_source_without_friction() {
    let world = World::new("own");
    world.tools();
    world.repo(
        "orca/workspaces/agent-xcode/agent-xcode-44-1",
        "https://github.com/sunfmin/agent-xcode",
    );
    world.record("own-worktree-not-friction.jsonl", &date(1));
    world.run(&["init"]);
    let answer = world.doctor(&[]);
    assert_eq!(answer["tools"], json!([]), "{answer}");
    assert_eq!(
        answer["read"],
        json!({ "records": 1, "lines": 2 }),
        "{answer}"
    );
    assert_eq!(world.frictions(), Vec::<Value>::new());
}

#[test]
fn evidence_masks_a_token_and_quotes_no_tool_output_nor_user_message() {
    let world = World::new("mask");
    world.tools();
    let at = format!("{}T01:00:00.000Z", date(1));
    let lines = [
        json!({ "type": "user", "cwd": "/tmp", "sessionId": "s-mask", "timestamp": at,
                "message": { "role": "user", "content": "USER-SAID-THIS read slimfit's keep" } }),
        json!({ "type": "assistant", "cwd": "/tmp", "sessionId": "s-mask", "timestamp": at,
                "message": { "role": "assistant", "content": [
                    { "type": "tool_use", "id": "t1", "name": "Bash", "input": {
                        "command": "GH_TOKEN=ghp_abcdef0123456789 gh api repos/sunfmin/slimfit/contents/src/keep.rs -H 'Authorization: token gho_SECRETSECRET'" } } ] } }),
        json!({ "type": "user", "cwd": "/tmp", "sessionId": "s-mask", "timestamp": at,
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

#[test]
fn a_second_scan_of_the_same_records_reads_nothing_new_and_answers_the_same() {
    let world = begun("again", "agent-xcode-render-runtime.jsonl");
    world.record("slimfit-keep-source.jsonl", &date(1));
    let first = world.doctor(&[]);
    assert_eq!(first["read"]["records"], 2, "{first}");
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
    let line = json!({ "type": "assistant", "cwd": "/tmp", "sessionId": "s-more", "timestamp": at,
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
    let answer = world.doctor(&["--since", &date(-11)]);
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
fn doctor_without_factorium_s_checkouts_names_the_fix() {
    let world = World::new("nofactorium");
    std::fs::write(
        world.0.join("bin/factorium"),
        "#!/bin/sh\necho no >&2\nexit 1\n",
    )
    .unwrap();
    world.run(&["init"]);
    let answer = world.doctor(&[]);
    let finding = answer["findings"][0]["finding"].as_str().unwrap();
    assert!(
        finding.contains("factorium checkout list failed"),
        "{answer}"
    );
}

#[test]
fn init_with_dry_run_answers_the_write_and_writes_nothing() {
    let world = World::new("init");
    let (dry, code) = world.run(&["init", "--dry-run"]);
    assert_eq!(
        (dry["changed"].clone(), dry["undo"].clone(), code),
        (json!(true), Value::Null, 0),
        "{dry}"
    );
    let (export, _) = world.run(&["db", "export"]);
    assert_eq!(export["tables"]["started"], json!([]), "a dry run wrote");
    let (written, _) = world.run(&["init"]);
    assert_eq!(written["changed"], true);
    let (again, _) = world.run(&["init", "--dry-run"]);
    assert_eq!(
        again,
        json!({ "started": written["started"], "changed": false })
    );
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

#[test]
fn db_export_answers_the_store_migrated() {
    let (answer, code) = World::new("export").run(&["db", "export"]);
    assert_eq!(code, 0, "{answer}");
    assert_eq!(answer["version"], 1, "{answer}");
    for table in ["started", "scanned", "friction", "working"] {
        assert!(answer["tables"][table].is_array(), "{answer}");
    }
}
