//! `handle`, called in this process: what it answers when its store fails,
//! before it asks factorium or git anything.

use std::io;
use std::path::{Path, PathBuf};

use agent_cli_runtime::stream::Events;
use frictionfit_core::{Answer, Finding, Request};
use frictionfit_service::{Process, handle};

/// A directory of the test's own, removed when it ends.
struct Dir(PathBuf);

impl Dir {
    fn new(test: &str) -> Dir {
        let name = format!("{}-{test}-{}", env!("CARGO_PKG_NAME"), std::process::id());
        let dir = std::env::temp_dir().join(name);
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        Dir(dir)
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// What `handle` answers `request`, its store at `db`.
fn answer(db: &Path, request: Request) -> Answer {
    let process = Process {
        db: Some(db.to_owned()),
        version: "0.0.0",
    };
    let output = &mut io::sink();
    handle(&process, request, &mut io::empty(), &mut Events::to(output))
}

#[test]
fn a_store_that_does_not_open_is_doctor_s_and_next_s_one_finding() {
    let dir = Dir::new("unopened");
    // A directory is no SQLite file.
    for request in [
        Request::Doctor { since: None },
        Request::Next { dry_run: false },
    ] {
        let (Answer::Doctor { findings, .. } | Answer::Next { findings, .. }) =
            answer(&dir.0, request)
        else {
            panic!("answered as neither doctor nor next");
        };
        let [Finding { finding, fix }] = &findings[..] else {
            panic!("not one finding: {findings:?}");
        };
        let said = format!("unable to open database file: {}", dir.0.display());
        assert!(finding.contains(&said), "{finding}");
        assert!(fix.contains("the store's path is a file"), "{fix}");
    }
}

#[test]
fn what_sqlite_refuses_is_the_command_s_refusal_in_sqlite_s_words() {
    let dir = Dir::new("refused");
    let db = dir.0.join("store.db");
    let init = || answer(&db, Request::Init { dry_run: false });
    assert!(matches!(init(), Answer::Started(_)));
    let store = rusqlite::Connection::open(&db).unwrap();
    store.execute_batch("DROP TABLE started").unwrap();
    let refused = init();
    assert_eq!(refused.exit_code().get(), 1, "{refused:?}");
    let printed = serde_json::to_value(&refused).unwrap();
    assert_eq!(printed["faults"][0]["code"], "store", "{printed}");
    let error = printed["error"].as_str().unwrap();
    assert!(error.contains("no such table: started"), "{error}");
}
