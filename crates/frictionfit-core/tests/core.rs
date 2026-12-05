//! The pure crate's seams: masking, origins, and what a command line reads.

use frictionfit_core::mask::masked;
use frictionfit_core::origin::{gh_api, origin};
use frictionfit_core::shell::{Help, Simple, reads, simple_commands};

#[test]
fn every_secret_shape_is_masked() {
    let cases = [
        (
            "gh pr list --token ghp_0123456789abcdef",
            "gh pr list --token ***",
        ),
        (
            "x gho_abc ghs_abc ghu_abc github_pat_11AB_cd",
            "x *** *** *** ***",
        ),
        (
            "curl -H 'x-api: sk-proj-abc_DEF-123' u",
            "curl -H 'x-api: ***' u",
        ),
        ("slack xoxb-1-2-abc and xoxp-9", "slack *** and ***"),
        ("aws AKIAIOSFODNN7EXAMPLE ok", "aws *** ok"),
        (
            "export OPENAI_API_KEY=abc123 && run",
            "export OPENAI_API_KEY=*** && run",
        ),
        (
            "DB_PASSWORD='p a s s' MY_SECRET=\"x y\" cmd",
            "DB_PASSWORD=*** MY_SECRET=*** cmd",
        ),
        ("gh_token=lower; next", "gh_token=***; next"),
        (
            "a -----BEGIN RSA PRIVATE KEY-----\nMIIE\n-----END RSA PRIVATE KEY----- b",
            "a *** b",
        ),
    ];
    for (text, expected) in cases {
        assert_eq!(masked(text), expected, "{text}");
    }
}

#[test]
fn what_is_no_secret_is_kept() {
    for text in [
        "risk-free desk-top",
        "PATH=/usr/bin ls",
        "AKIA short",
        "-----BEGIN CERTIFICATE-----",
    ] {
        assert_eq!(masked(text), text);
    }
}

#[test]
fn a_repository_s_url_has_one_form_however_written() {
    for url in [
        "https://github.com/sunfmin/slimfit",
        "https://github.com/sunfmin/slimfit.git",
        "git@github.com:sunfmin/slimfit.git",
        "git@github.com:sunfmin/slimfit",
        "ssh://git@github.com:22/sunfmin/slimfit.git",
        "https://github.com/SunFMin/SlimFit/",
    ] {
        assert_eq!(
            origin(url).as_deref(),
            Some("github.com/sunfmin/slimfit"),
            "{url}"
        );
    }
    assert_eq!(origin("not a url"), None);
}

#[test]
fn gh_api_names_the_repository_and_the_file_it_reads() {
    let cases = [
        (
            "repos/o/r/contents/src/keep.rs?ref=main",
            Some(("github.com/o/r", "src/keep.rs")),
        ),
        ("/repos/o/r/contents", Some(("github.com/o/r", "."))),
        (
            "repos/o/r/git/trees/abc?recursive=1",
            Some(("github.com/o/r", ".")),
        ),
        (
            "https://api.github.com/repos/o/r/git/blobs/abc",
            Some(("github.com/o/r", ".")),
        ),
        ("repos/o/r/pulls", None),
    ];
    for (endpoint, expected) in cases {
        let got = gh_api(endpoint);
        let got = got
            .as_ref()
            .map(|(origin, file)| (origin.as_str(), file.as_str()));
        assert_eq!(got, expected, "{endpoint}");
    }
}

/// The help lines `reads` found.
fn helps(line: &str) -> Vec<String> {
    let helps: Vec<Help> = reads(line, "/w", "/h").helps;
    helps.into_iter().map(|help| help.line).collect()
}

#[test]
fn help_commands_are_found_without_their_redirections() {
    let line = "cd /w; t help render 2>&1 | head -80; echo ----; t inventory --help 2>/dev/null";
    assert_eq!(helps(line), ["t help render", "t inventory --help"]);
}

#[test]
fn a_cd_moves_where_later_paths_are_read_and_patterns_are_not_paths() {
    let line = "cd ~/r && git log -1 && sed -n 100,160p src/keep.rs && grep -rn 'x' --include='*.rs' . | head";
    assert_eq!(reads(line, "/w", "/h").local, ["/h/r/src/keep.rs", "/h/r"]);
}

#[test]
fn a_command_substitution_is_read_and_a_here_document_is_not() {
    let line = "d=$(find ~/r -name '*.swift'); cat > /tmp/b.md <<'EOF'\ncat src/secret.rs\nEOF\nls";
    assert_eq!(reads(line, "/w", "/h").local, ["/h/r", "/w"]);
    // A `)` quoted inside the substitution does not close it.
    let line = "x=$(cat 'a)b.rs' \"c)d.rs\")";
    assert_eq!(reads(line, "/w", "/h").local, ["/w/a)b.rs", "/w/c)d.rs"]);
}

#[test]
fn a_backquoted_substitution_runs_first_and_stays_written_in_its_word() {
    let simple = |words: &[&str]| Simple {
        words: words.iter().map(|word| word.to_string()).collect(),
        discarded: false,
    };
    assert_eq!(
        simple_commands("echo \"x `cat a.rs` y\" `ls b`"),
        [
            simple(&["cat", "a.rs"]),
            simple(&["ls", "b"]),
            simple(&["echo", "x `cat a.rs` y", "`ls b`"]),
        ]
    );
}

#[test]
fn a_part_the_shell_expands_is_cut_off() {
    let line = "for f in a b; do gh api \"repos/o/r/contents/src/$f?ref=x\"; cat lib/*.rs; done";
    let read = reads(line, "/w", "/h");
    assert_eq!(
        read.remote,
        [(String::from("github.com/o/r"), String::from("src"))]
    );
    assert_eq!(read.local, ["/w/lib"]);
}

#[test]
fn clones_name_their_repository() {
    let read = reads(
        "gh repo clone o/r /tmp/r && git clone --depth 1 git@github.com:p/q.git",
        "/w",
        "/h",
    );
    let expected = [("github.com/o/r", "."), ("github.com/p/q", ".")];
    let expected: Vec<(String, String)> = expected
        .iter()
        .map(|(o, f)| (o.to_string(), f.to_string()))
        .collect();
    assert_eq!(read.remote, expected);
}

#[test]
fn a_look_that_shows_nothing_of_the_source_reads_nothing() {
    let line = "ls ~/r >/dev/null 2>&1 && cd ~/r && git fetch -q; ls -d ~/r; sed -i '' s/a/b/ Cargo.toml; cat x 1>/dev/null";
    assert_eq!(reads(line, "/w", "/h").local, Vec::<String>::new());
    let shown = "ls ~/r 2>/dev/null | head; cat a >&2";
    assert_eq!(reads(shown, "/w", "/h").local, ["/h/r", "/w/a"]);
}

#[test]
fn a_report_is_known_by_its_body_s_key_line_alone() {
    use frictionfit_core::report::key_in;
    let body = "Agents read `src/keep.rs`.\n\nfriction-key: slimfit:src/keep.rs\n";
    assert_eq!(key_in(body), Some(String::from("slimfit:src/keep.rs")));
    assert_eq!(key_in("mentions friction-key: x inline\n"), None);
    assert_eq!(key_in("friction-key: \n"), None);
}

#[test]
fn a_key_s_open_report_takes_a_comment_else_a_report_names_its_last_closed_one() {
    use frictionfit_core::report::{Act, Report, act};
    let report = |number, key: &str, open| Report {
        number,
        key: key.to_owned(),
        open,
    };
    let key = "slimfit:src/keep.rs";
    assert_eq!(act(key, &[]), Act::File { before: None });
    let closed = [
        report(3, key, false),
        report(7, key, false),
        report(9, "slimfit:.", true),
    ];
    assert_eq!(act(key, &closed), Act::File { before: Some(7) });
    let open = [
        report(3, key, true),
        report(7, key, false),
        report(5, key, true),
    ];
    assert_eq!(act(key, &open), Act::Comment { issue: 5 });
}

#[test]
fn a_report_counts_its_frictions_and_their_sessions_in_number() {
    use frictionfit_core::record::{Evidence, Friction};
    use frictionfit_core::report::{body, comment};
    let friction = |session: &str| Friction {
        tool: String::from("slimfit"),
        file: String::from("src/keep.rs"),
        session: session.to_owned(),
        at: String::from("2026-12-01T00:00:00Z"),
        evidence: Evidence {
            calls: vec![String::from("cat src/keep.rs")],
            helps: vec![],
            text: None,
        },
    };
    let (a, b, c) = (friction("s1"), friction("s1"), friction("s2"));
    let one = body("slimfit", "src/keep.rs", &[&a], None);
    assert!(one.contains(": 1 friction in 1 session.\n"), "{one}");
    let more = comment(&[&a, &b, &c]);
    assert!(
        more.starts_with("More frictions of this key: 3 frictions in 2 sessions.\n"),
        "{more}"
    );
}
