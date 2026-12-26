//! The pure crate's seams: masking, origins, and what a command line reads.

use frictionfit_core::issue::Issue;
use frictionfit_core::mask::masked;
use frictionfit_core::origin::{gh_api, origin};
use frictionfit_core::shell::{Help, Simple, reads, simple_commands};
use frictionfit_core::survey::beside;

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
        // An `@` past the host's `/` is the path's, not a user's.
        "https://github.com/sunfmin/slimfit/blob/main/@scope.md",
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
fn an_issue_filed_is_its_words_that_are_no_option_and_a_help_or_another_command_files_none() {
    let line = "factorium worker file --body-file b.md slimfit 'keep: no root' >/dev/null; \
        ~/bin/factorium issue add hoist T --body x; factorium worker file slimfit --help; \
        factorium issue list slimfit; factorium help worker file";
    let filed = [
        vec!["b.md", "slimfit", "keep: no root"],
        vec!["hoist", "T", "x"],
    ];
    assert_eq!(reads(line, "/w", "/h").filings, filed);
}

#[test]
fn a_comment_files_as_an_issue_does_and_its_help_files_none() {
    let line = "factorium issue comment hoist 8 'Addition'; factorium issue comment --help; \
        factorium worker comment --text hoist";
    assert_eq!(
        reads(line, "/w", "/h").filings,
        [["hoist", "8", "Addition"]]
    );
}

#[test]
fn a_filing_on_a_for_loop_s_variable_is_one_on_each_of_its_literal_words() {
    let filed = |line: &str| reads(line, "/w", "/h").filings;
    let line = "for r in a b; do factorium issue add $r T; done";
    assert_eq!(filed(line), [["a", "T"], ["b", "T"]]);
    let line = "for r in a b\ndo\n factorium issue comment \"${r}\" 8 \"$r: T\"\ndone";
    assert_eq!(filed(line), [["a", "8", "$r: T"], ["b", "8", "$r: T"]]);
    // Of two loops, each its own; a name looped over again, its last words.
    let line = "for r in a b; do for t in x y; do factorium issue add $r $t; done; done";
    let each = [["a", "x"], ["b", "x"], ["a", "y"], ["b", "y"]];
    assert_eq!(filed(line), each);
    let line = "for r in a; do ls; done; for r in b; do factorium issue add $r T; done";
    assert_eq!(filed(line), [["b", "T"]]);
    // What the shell expands stays as written, and names no checkout.
    let line = "for r in $x; do factorium issue add $r T; done; factorium issue add $q T";
    assert_eq!(filed(line), [["$x", "T"], ["$q", "T"]]);
}

#[test]
fn a_checkout_registered_names_its_checkout_and_help_or_other_commands_register_none() {
    let line = "factorium checkout add wxread /h/Developments/wxread; \
        ~/bin/factorium checkout add --base main --proving proving --role /r --db /d slimfit /h/s >/dev/null; \
        factorium checkout add --help; factorium checkout add wxread --help; \
        factorium checkout add -h; factorium help checkout add; factorium checkout list; \
        factorium checkout remove gone";
    assert_eq!(reads(line, "/w", "/h").registrations, ["wxread", "slimfit"]);
}

#[test]
fn a_cd_moves_where_later_paths_are_read_and_patterns_are_not_paths() {
    let line = "cd ~/r && git log -1 && sed -n 100,160p src/keep.rs && grep -rn 'x' --include='*.rs' . | head";
    assert_eq!(reads(line, "/w", "/h").local, ["/h/r/src/keep.rs", "/h/r"]);
}

#[test]
fn a_cd_back_returns_where_the_last_cd_left() {
    let local = |line| reads(line, "/w", "/h").local;
    let line = "cd ~/Developments/agent-cli && git fetch -q origin 2>&1 | tail -2; git diff --stat 882f7a6 ee30b3a; \
        cd - >/dev/null; cat agent-cli.toml; grep -n 'agent-cli' verify.sh gate.sh | head -20";
    let own = ["/w/agent-cli.toml", "/w/verify.sh", "/w/gate.sh"];
    assert_eq!(local(line), own);
    let line =
        "cd ~/Developments/agent-cli 2>/dev/null && git fetch -q origin; cd -; cat agent-cli.toml";
    assert_eq!(local(line), ["/w/agent-cli.toml"]);
    // Back from the last of two, and back again.
    let line = "cd ~/a; cd ~/b; cd -; cat x; cd -; cat y";
    assert_eq!(local(line), ["/h/a/x", "/h/b/y"]);
    // Back from a directory only the shell knows.
    assert_eq!(local("cd ~/a; cd $D; cd -; cat x"), ["/h/a/x"]);
    // With no cd before it in the call, where it goes is not known.
    assert_eq!(local("cd -; cat x"), ["/w/x"]);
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
fn a_comment_reads_nothing_up_to_its_line_s_end_and_a_hash_in_a_word_begins_none() {
    let line = "cat a.rs # then cat b.rs; cat c.rs\ncat d#e.rs f.rs";
    let read = ["/w/a.rs", "/w/d#e.rs", "/w/f.rs"];
    assert_eq!(reads(line, "/w", "/h").local, read);
}

/// A simple command of `words`, its output shown.
fn simple(words: &[&str]) -> Simple {
    Simple {
        words: words.iter().map(|word| word.to_string()).collect(),
        discarded: false,
    }
}

#[test]
fn a_backquoted_substitution_runs_first_and_stays_written_in_its_word() {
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
fn a_here_string_is_no_word_and_a_tab_stripped_here_document_ends_at_its_indented_delimiter() {
    let line = "cat <<< a.rs b.rs\nls c";
    assert_eq!(
        simple_commands(line),
        [simple(&["cat", "b.rs"]), simple(&["ls", "c"])]
    );
    let line = "cat <<-EOF\n\tcat b.rs\n\tEOF\nls c";
    assert_eq!(
        simple_commands(line),
        [simple(&["cat"]), simple(&["ls", "c"])]
    );
}

#[test]
fn a_backslash_keeps_the_next_character_in_its_word_and_joins_a_line_to_the_next() {
    let line = "cat a\\ b.rs \\\nc.rs d\\";
    assert_eq!(
        simple_commands(line),
        [simple(&["cat", "a b.rs", "c.rs", "d"])]
    );
}

#[test]
fn an_ampersand_redirect_throws_both_outputs_away_and_a_lone_ampersand_ends_the_command() {
    let discarded = Simple {
        discarded: true,
        ..simple(&["t", "help", "x"])
    };
    let line = "t help x &>/dev/null & cat a.rs";
    assert_eq!(simple_commands(line), [discarded, simple(&["cat", "a.rs"])]);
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
fn a_tool_s_report_is_known_by_its_title_and_a_key_line_of_the_tool() {
    use frictionfit_core::report::{Kind, keys_in, of_tool};
    let body =
        "Agents read 2 files.\n\nfriction-key: slimfit:src/keep.rs\nfriction-key: slimfit:.\n";
    assert_eq!(keys_in(body), ["slimfit:src/keep.rs", "slimfit:."]);
    assert_eq!(
        keys_in("mentions friction-key: x inline\n"),
        Vec::<String>::new()
    );
    assert_eq!(keys_in("friction-key: \n"), Vec::<String>::new());
    let title = "friction report slimfit: agents read 2 files for what the help should say";
    assert_eq!(of_tool("slimfit", title, body), Some(Kind::Read));
    // One filed per key before is the tool's report too.
    let old = "friction report slimfit:src/keep.rs: agents read it for what the help should say";
    assert_eq!(
        of_tool("slimfit", old, "friction-key: slimfit:src/keep.rs\n"),
        Some(Kind::Read)
    );
    // A missed-tool report is one of its own kind.
    let missed = "friction report slimfit: missed in 1 session: its when-to-use sentence did not get it chosen";
    let key = "friction-key: slimfit:skills/slimfit/SKILL.md#description\n";
    assert_eq!(of_tool("slimfit", missed, key), Some(Kind::Missed));
    // Another tool's key, or no key, is not.
    assert_eq!(of_tool("slim", title, body), None);
    assert_eq!(of_tool("slimfit", title, "friction-key: other:x\n"), None);
    assert_eq!(of_tool("slimfit", "an issue", body), None);
}

#[test]
fn a_tool_s_open_report_takes_a_comment_else_a_report_names_its_last_closed_one() {
    use frictionfit_core::report::{Act, Kind, Report, act};
    let report = |number, open| Report {
        number,
        open,
        kind: Kind::Read,
    };
    assert_eq!(act(&[], Kind::Read), Act::File { before: None });
    let closed = [report(3, false), report(7, false)];
    assert_eq!(act(&closed, Kind::Read), Act::File { before: Some(7) });
    // Old per-key reports still open: the newest takes the comment.
    let open = [report(3, true), report(7, false), report(5, true)];
    assert_eq!(act(&open, Kind::Read), Act::Comment { issue: 5 });
    // A report of the other kind is none of this kind's.
    let missed = Report {
        number: 9,
        open: true,
        kind: Kind::Missed,
    };
    assert_eq!(
        act(std::slice::from_ref(&missed), Kind::Read),
        Act::File { before: None }
    );
    assert_eq!(
        act(&[report(5, true), missed], Kind::Missed),
        Act::Comment { issue: 9 }
    );
}

#[test]
fn a_report_holds_every_file_s_key_line_and_its_evidence_by_session() {
    use frictionfit_core::AgentText;
    use frictionfit_core::record::{Evidence, Friction};
    use frictionfit_core::report::{body, comment, title};
    let friction = |session: &str, file: &str, at: &str| Friction {
        tool: String::from("slimfit"),
        file: file.to_owned(),
        session: session.to_owned(),
        at: format!("2026-12-01T00:00:0{at}Z"),
        evidence: Evidence {
            calls: vec![format!("cat {file}")],
            helps: vec![String::from("slimfit --help")],
            text: Some(AgentText(String::from("looking for keep"))),
            named: false,
        },
    };
    let (a, b, c) = (
        friction("s1", "src", "1"),
        friction("s2", "src/keep.rs", "2"),
        friction("s1", "src/keep.rs", "3"),
    );
    let one = body("slimfit", &[&a, &b, &c], None);
    assert!(
        one.starts_with("Agents read 2 files of `slimfit`'s repository to learn what its help should have said: 3 frictions in 2 sessions.\n"),
        "{one}"
    );
    let keys: Vec<&str> = one
        .lines()
        .filter(|line| line.starts_with("friction-key: "))
        .collect();
    assert_eq!(
        keys,
        [
            "friction-key: slimfit:src",
            "friction-key: slimfit:src/keep.rs"
        ]
    );
    // s1 first, its two calls in order, then s2; each session's help once.
    let s1 = one.find("### Session s1").unwrap();
    let s2 = one.find("### Session s2").unwrap();
    assert!(s1 < s2, "{one}");
    assert!(
        one[s1..s2].contains("```text\ncat src\ncat src/keep.rs\n```"),
        "{one}"
    );
    assert_eq!(one[s1..s2].matches("`slimfit --help`").count(), 1, "{one}");
    assert_eq!(
        one[s1..s2].matches("> looking for keep").count(),
        1,
        "{one}"
    );
    assert_eq!(
        title("slimfit", &[&a, &b, &c]),
        "friction report slimfit: agents read 2 files for what the help should say"
    );
    assert_eq!(
        title("slimfit", &[&b]),
        "friction report slimfit: agents read 1 file for what the help should say"
    );
    let more = comment("slimfit", &[&a, &c]);
    assert!(
        more.starts_with(
            "More frictions of `slimfit`: 2 frictions in 1 session, reading 2 files.\n"
        ),
        "{more}"
    );
    assert!(more.ends_with("friction-key: slimfit:src\nfriction-key: slimfit:src/keep.rs\n"));
}

#[test]
fn a_missed_tool_s_report_names_its_skill_s_description_and_never_what_the_person_said() {
    use frictionfit_core::AgentText;
    use frictionfit_core::record::{Evidence, Friction, missed_file};
    use frictionfit_core::report::{body, comment, title};
    let missed = |session: &str, named: bool, calls: &[&str]| Friction {
        tool: String::from("mattpocock-cli"),
        file: missed_file("mattpocock-cli"),
        session: session.to_owned(),
        at: String::from("2026-12-01T00:00:00Z"),
        evidence: Evidence {
            calls: calls.iter().map(|call| call.to_string()).collect(),
            helps: if named {
                Vec::new()
            } else {
                vec![String::from("slimfit --help")]
            },
            text: Some(AgentText(String::from("the review steps"))),
            named,
        },
    };
    let named = missed("s1", true, &["mattpocock-cli help upstream"]);
    let detour = missed(
        "s2",
        false,
        &["slimfit --help", "mattpocock-cli help upstream"],
    );
    assert!(named.missed() && detour.missed());
    assert_eq!(
        title("mattpocock-cli", &[&named, &detour]),
        "friction report mattpocock-cli: missed in 2 sessions: its when-to-use sentence did not get it chosen"
    );
    let one = body("mattpocock-cli", &[&named, &detour], Some(4));
    for said in [
        "Agents should have chosen `mattpocock-cli` and did not, in 2 sessions",
        "Change the `description` of `skills/mattpocock-cli/SKILL.md`",
        "# agent-when:",
        "Reported before as mattpocock-cli#4",
        "The person named `mattpocock-cli`",
        "A detour: ",
        "```text\nslimfit --help\nmattpocock-cli help upstream\n```",
        "`slimfit --help`",
        "> the review steps",
    ] {
        assert!(one.contains(said), "{said}: {one}");
    }
    assert!(!one.contains("Files read"), "{one}");
    assert!(
        one.ends_with(
            "\nfriction-key: mattpocock-cli:skills/mattpocock-cli/SKILL.md#description\n"
        ),
        "{one}"
    );
    let more = comment("mattpocock-cli", &[&named]);
    assert!(
        more.starts_with("More sessions that missed `mattpocock-cli`: 1 session.\n"),
        "{more}"
    );
}

#[test]
fn a_person_s_words_are_their_own_lowercase_and_leave_out_what_they_pasted() {
    use frictionfit_core::naming::said;
    let words = |text| said(text).expect("a person's");
    assert_eq!(
        words("用Mattpocock-cli帮我 review, slimfit's keep"),
        ["mattpocock-cli", "review", "slimfit", "s", "keep"]
    );
    let pasted = "look <pasted_content id=\"1\">run docfit</pasted_content> here <system-reminder>truefit</system-reminder>";
    assert_eq!(words(pasted), ["look", "here"]);
}

#[test]
fn a_missed_tool_s_evidence_says_named_only_when_the_person_named_it() {
    use frictionfit_core::record::Evidence;
    let evidence = |named| Evidence {
        calls: vec![String::from("mattpocock-cli help upstream")],
        helps: Vec::new(),
        text: None,
        named,
    };
    let value = serde_json::to_value(evidence(false)).unwrap();
    assert_eq!(
        value,
        serde_json::json!({"calls": ["mattpocock-cli help upstream"], "helps": []})
    );
    let value = serde_json::to_value(evidence(true)).unwrap();
    assert_eq!(value["named"], true);
}

#[test]
fn a_kept_thing_s_id_is_its_table_s_key() {
    use frictionfit_core::kept::{Derived, Ran, Reported, Surveyed, Used, Working};
    let working = Working {
        session: String::from("s1"),
        tool: String::from("slimfit"),
    };
    assert_eq!(working.id(), "s1:slimfit");
    let ran = Ran {
        session: String::from("s1"),
        dir: String::from("/w"),
    };
    assert_eq!(ran.id(), "s1:/w");
    let used = Used {
        session: String::from("s1"),
        tool: String::from("slimfit"),
    };
    assert_eq!(used.id(), "s1:slimfit");
    let reported = Reported {
        record: String::from("s1.jsonl"),
        line: 3,
        tool: String::from("slimfit"),
        file: String::from("src/keep.rs"),
        issue: 9,
    };
    assert_eq!(reported.id(), "s1.jsonl:3:slimfit:src/keep.rs");
    let surveyed = Surveyed {
        record: String::from("s1.jsonl"),
        line: 3,
        checkout: String::from("opcore"),
    };
    assert_eq!(surveyed.id(), "s1.jsonl:3:opcore");
    let derived = Derived {
        session: String::from("s2"),
        starter: String::from("s1"),
    };
    assert_eq!(derived.id(), "s2:s1");
}

#[test]
fn an_issue_names_a_tool_s_file_by_the_whole_components_its_path_ends_in() {
    let body = "agent-cli#236 changes the common rule every generator follows (agent-cli's \
        `common/alignment.md`, which tide-cli copies at `.agent-cli-rev`)";
    let names = |body: &str, file| {
        let (title, body) = (String::from("The header"), body.to_owned());
        Issue { title, body }.names("agent-cli", file)
    };
    let file = "crates/agent-cli-rules/src/help/common/alignment.md";
    assert!(names(body, file));
    // Part of a component, a name alone, and another tool's path.
    assert!(!names(body, "src/uncommon/alignment.md"));
    assert!(!names("agent-cli's `alignment.md`", file));
    assert!(!names("tide-cli's `common/alignment.md`", file));
}

#[test]
fn an_issue_names_a_file_by_its_name_alone_in_the_sentence_of_the_tool_s_name() {
    let file = "runtime/Sources/TideHost/Claims.swift";
    let named = |body: &str| {
        let (title, body) = (String::from("Port"), body.to_owned());
        Issue { title, body }.names_by_name("tide-xcode", file)
    };
    let item = "- tide-xcode: the kept simulators of `Simulator.swift`, claimed through `Claims.swift`; 2 slots.";
    assert_eq!(named(item), Some("Claims.swift"));
    // Another sentence, another tool, a part of the name.
    assert_eq!(
        named("Of tide-xcode. Claimed through `Claims.swift`."),
        None
    );
    assert_eq!(
        named("- agent-xcode: claimed through `Claims.swift`."),
        None
    );
    assert_eq!(
        named("- tide-xcode: claimed through `OldClaims.swift`."),
        None
    );
    // A name at the root, and one with no `.`, a word.
    let root = Issue {
        title: String::new(),
        body: String::from("tide-xcode's `Claims.swift` and its Makefile"),
    };
    assert_eq!(root.names_by_name("tide-xcode", "Claims.swift"), None);
    assert_eq!(root.names_by_name("tide-xcode", "build/Makefile"), None);
}

#[test]
fn an_issue_names_a_file_in_the_sentence_of_a_thing_of_the_tool_s_below_that_thing() {
    let file = "crates/agent-cli-skeleton/templates/factorium.toml";
    let names = |body: &str, file| {
        let (title, body) = (String::from("Cut"), body.to_owned());
        Issue { title, body }.names("agent-cli", file)
    };
    let body = "In `factorium.toml`, as agent-cli's skeleton does it (agent-cli#264).";
    assert!(names(body, file));
    assert!(names(
        "As agent-cli's skeleton: `templates/factorium.toml`.",
        file
    ));
    // Another thing, another sentence, another tool's thing, a part of a
    // directory's name, and a file not below the thing.
    assert!(!names(
        "In `factorium.toml`, as agent-cli's release does it.",
        file
    ));
    assert!(!names(
        "As agent-cli's skeleton does. In `factorium.toml`.",
        file
    ));
    assert!(!names(
        "In `factorium.toml`, as tide-cli's skeleton does it.",
        file
    ));
    assert!(!names(
        "In `factorium.toml`, as agent-cli's skel does it.",
        file
    ));
    // Another file beside the thing.
    assert!(!names(
        "In `release.toml`, as agent-cli's skeleton does it.",
        file
    ));
    assert!(!names(body, "factorium.toml"));
}

#[test]
fn an_issue_names_a_file_only_where_it_writes_it_as_the_tool_s() {
    let (gate, keep) = ("apps/gate.sh", "scripts/keep.sh");
    let cases = [
        (
            "imealagent 的 `apps/gate.sh:77-87`，或 rollmind 的 `scripts/keep.sh`。",
            keep,
            true,
        ),
        ("only rollmind（`scripts/keep.sh`）does", keep, true),
        (
            "See `~/Developments/rollmind/gate.sh` lines 14-45:",
            "gate.sh",
            true,
        ),
        ("as rollmind's `scripts/keep.sh keep` does", keep, true),
        ("friction-key: rollmind:scripts/keep.sh", keep, true),
        ("read sunfmin/rollmind, `scripts/`.", "scripts", false),
        ("read rollmind/scripts/.", "scripts", true),
        ("copy it from rollmind/scripts/keep.sh.", keep, true),
        // Another tool's, the worker's own, or another file.
        (
            "imealagent 的 `apps/gate.sh:77-87`，或 rollmind 的 `scripts/keep.sh`。",
            gate,
            false,
        ),
        (
            "rollmind 0.1.58 drift-release: scripts/keep.sh answers no mode",
            keep,
            false,
        ),
        ("rollmind\nscripts/keep.sh", keep, false),
        ("not-rollmind/scripts/keep.sh", keep, false),
        ("rollmind's old/scripts/keep.sh", keep, false),
        ("rollmind's scripts/keep.sh.bak", keep, false),
        // A command's word, and the root.
        ("run `rollmind help tests`", "help", false),
        ("in rollmind. And so on", ".", false),
    ];
    for (text, file, named) in cases {
        let (title, body) = (String::from("Keep"), text.to_owned());
        let issue = Issue { title, body };
        assert_eq!(issue.names("rollmind", file), named, "{file} in {text}");
        let (title, body) = (text.to_owned(), String::from("Keep."));
        let issue = Issue { title, body };
        assert_eq!(
            issue.names("rollmind", file),
            named,
            "{file} in title {text}"
        );
    }
}

#[test]
fn an_issue_writes_a_path_alone_only_whole_and_from_a_directory_on() {
    let file = "cmd/main/a_test.mbt";
    for (text, file, written) in [
        ("Both are in `cmd/main/a_test.mbt:3`.", file, true),
        ("main/a_test.mbt", file, false),
        ("x/cmd/main/a_test.mbt", file, false),
        ("cmd/main/a_test.mbt.bak", file, false),
        // At the root, every repository has one.
        ("Read `README.md`.", "README.md", false),
    ] {
        let (title, body) = (String::from("Keep"), text.to_owned());
        let issue = Issue { title, body };
        assert_eq!(issue.writes(file), written, "{file} in {text}");
    }
}

#[test]
fn an_issue_holds_a_tool_s_name_as_a_word_or_a_whole_directory_of_a_path() {
    for (text, held) in [
        ("as moontractor does", true),
        ("W=/h/worktrees/Moontractor/moontractor-90-1; cd $W", true),
        ("cd ~/Developments/moontractor; ls", true),
        // A part of a directory's name, and no path.
        ("cd /h/worktrees/moontractor-90-1", false),
        ("moontractor-90-1", false),
    ] {
        let (title, body) = (String::from("Keep"), text.to_owned());
        let issue = Issue { title, body };
        assert_eq!(issue.holds("moontractor"), held, "{text}");
    }
}

#[test]
fn a_survey_takes_in_the_files_beside_the_surveyed_one() {
    for (file, surveyed, taken) in [
        ("core/core.mbt", "core/json.mbt", true),
        ("core/a/core.mbt", "core/json.mbt", false),
        ("service/core.mbt", "core/json.mbt", false),
        // A directory surveyed, and the root.
        ("docs/design.md", "docs/adr", false),
        ("README.md", "Cargo.toml", false),
    ] {
        assert_eq!(beside(file, surveyed), taken, "{file} by {surveyed}");
    }
}

#[test]
fn a_path_only_ls_reads_is_listed() {
    let listed = |line: &str| frictionfit_core::shell::reads(line, "", "/h").listed;
    assert_eq!(listed("ls ~/w/a /w/b; cat /w/c"), ["/h/w/a", "/w/b"]);
    for line in [
        "ls /w/a; grep -rn x /w/a",
        "grep -rn x /w/a; ls /w/a",
        "ls -d /w/a",
    ] {
        assert_eq!(listed(line), Vec::<String>::new(), "{line}");
    }
}

/// An assistant line of the record whose message holds `content`.
fn assistant(content: serde_json::Value) -> String {
    serde_json::json!({
        "type": "assistant",
        "sessionId": "s",
        "timestamp": "t",
        "cwd": "/w",
        "message": {"content": content},
    })
    .to_string()
}

#[test]
fn an_entry_keeps_what_the_agent_wrote_and_drops_thinking_and_a_call_without_input() {
    use frictionfit_core::record::{Part, entry};
    let line = assistant(serde_json::json!([
        {"type": "thinking", "thinking": "cat secret.rs"},
        {"type": "tool_use", "name": "Bash"},
        {"type": "text", "text": "done"},
    ]));
    let parts = entry(&line, "/h").expect("an entry").parts;
    assert_eq!(parts, [Part::Text(String::from("done"))]);
}

#[test]
fn a_commit_and_a_sed_in_place_change_files_and_what_only_reads_changes_none() {
    let edits = |line: &str| reads(line, "/w", "/h").edits;
    for (line, changed) in [
        (
            "cd ~/r && git add . && git commit -q -F - >/dev/null",
            "/h/r",
        ),
        (
            "git -c user.name=x -C ~/r commit -m '--dry-run no more'",
            "/h/r",
        ),
        ("sed -i '' -e 's/a/b/' ~/r/a.rs", "/h/r/a.rs"),
        ("cd ~/r; sed -i.bak 's/a/b/' src/*.rs", "/h/r/src"),
        ("cd ~/r; cd $X; sed --in-place s/a/b/ /o/a.rs", "/o/a.rs"),
    ] {
        assert_eq!(edits(line), [changed], "{line}");
    }
    for line in [
        "cd ~/r && git log --grep commit; git show commit",
        "cd ~/r && git commit --dry-run; git commit --short; git commit --help",
        "sed -n -e's/i/j/p' ~/r/a.rs ~/r/b.rs",
        // Where these run is not known.
        "cd ~/r; cd $(mktemp -d) && git commit -m x; cd sub && git commit -m x",
        "cd ~/r; git -C \"$X\" commit -m x",
    ] {
        assert_eq!(edits(line), Vec::<String>::new(), "{line}");
    }
}

#[test]
fn grep_and_glob_read_their_path_and_a_tool_that_reads_no_file_is_no_call() {
    use frictionfit_core::record::{Part, entry};
    let line = assistant(serde_json::json!([
        {"type": "tool_use", "name": "Grep", "input": {"pattern": "fn keep", "path": "src"}},
        {"type": "tool_use", "name": "Glob", "input": {"path": "~/r"}},
        {"type": "tool_use", "name": "Edit", "input": {"file_path": "/w/a.rs"}},
        {"type": "tool_use", "name": "NotebookEdit", "input": {"notebook_path": "/w/n.ipynb"}},
        {"type": "tool_use", "name": "TodoWrite", "input": {"todos": []}},
    ]));
    let entry = entry(&line, "/h").expect("an entry");
    assert_eq!(entry.edits, ["/w/a.rs", "/w/n.ipynb"]);
    let parts = entry.parts;
    let calls: Vec<(String, Vec<String>)> = parts
        .into_iter()
        .map(|part| match part {
            Part::Call(call) => (call.shown, call.local),
            Part::Text(said) => panic!("no text was written: {said}"),
        })
        .collect();
    let expected = [("Grep fn keep src", "/w/src"), ("Glob ~/r", "/h/r")];
    let expected: Vec<(String, Vec<String>)> = expected
        .iter()
        .map(|(shown, local)| (shown.to_string(), vec![local.to_string()]))
        .collect();
    assert_eq!(calls, expected);
}

#[test]
fn the_paths_a_shown_call_read_are_those_written_whole() {
    use frictionfit_core::record::{Part, agy_entry, entry, shown_paths};
    use serde_json::json;
    let paths = |shown: &str| shown_paths(shown, "/home/me");
    let none = Vec::<String>::new();
    for (shown, path) in [
        (
            "cd ~/w/web-1-1 && cat src/a.rs",
            "/home/me/w/web-1-1/src/a.rs",
        ),
        ("Read /w/My Docs/a.rs", "/w/My Docs/a.rs"),
        ("Grep fn /keep /w/src", "/w/src"),
    ] {
        assert_eq!(paths(shown), [path], "{shown}");
    }
    assert_eq!(paths("cat src/a.rs; cd ../web-1-1; ls src"), none);
    // Each engine's calls that read a path, as their evidence shows them.
    let claude = ["Read", "Grep", "Glob"].map(|name| {
        let input = json!({ "file_path": "/w/a", "path": "/w/a", "pattern": "p" });
        entry(
            &assistant(json!([{ "type": "tool_use", "name": name, "input": input }])),
            "/home/me",
        )
    });
    let agy = [
        "read_file",
        "view_file",
        "list_dir",
        "grep_search",
        "find_by_name",
    ]
    .map(|name| {
        let args = json!({ "Path": "/w/a", "AbsolutePath": "/w/a", "DirectoryPath": "/w/a",
            "SearchPath": "/w/a", "SearchDirectory": "/w/a", "Query": "p", "Pattern": "p" });
        let line = json!({ "created_at": "2026-12-01T09:00:00Z", "type": "PLANNER_RESPONSE",
            "tool_calls": [{ "name": name, "args": args }] });
        agy_entry(&line.to_string(), "s", &[], "/home/me")
    });
    for entry in claude.into_iter().chain(agy) {
        let Some(Part::Call(call)) = entry.unwrap().parts.pop() else {
            panic!("no call");
        };
        assert_eq!(paths(&call.shown), ["/w/a"], "{}", call.shown);
    }
}

#[test]
fn timeout_runs_the_program_after_its_duration() {
    let line = "timeout 20 cat a.rs";
    assert_eq!(reads(line, "/w", "/h").local, ["/w/a.rs"]);
}

#[test]
fn agy_entry_unquotes_tool_calls_keeps_content_and_drops_thinking_and_non_reads() {
    use frictionfit_core::record::{Part, agy_entry};
    let line = serde_json::json!({
        "type": "PLANNER_RESPONSE",
        "created_at": "2026-12-11T08:29:12Z",
        "thinking": "internal cat secret.rs",
        "content": "Checking slimfit source.",
        "tool_calls": [
            {
                "name": "read_file",
                "args": { "Path": "\"/h/Developments/slimfit/src/keep.rs\"" }
            },
            {
                "name": "run_command",
                "args": {
                    "CommandLine": "\"slimfit keep --help && cat src/other.rs\"",
                    "Cwd": "\"/h/work\""
                }
            },
            {
                "name": "grep_search",
                "args": { "SearchPath": "\"~/Developments/slimfit\"", "Query": "\"keep\"" }
            },
            {
                "name": "find_by_name",
                "args": { "SearchDirectory": "\"/h/Developments/slimfit/src\"", "Pattern": "\"*.rs\"" }
            },
            {
                "name": "list_dir",
                "args": { "DirectoryPath": "\"/h/Developments/slimfit\"" }
            },
            {
                "name": "view_file",
                "args": { "AbsolutePath": "\"/h/Developments/slimfit/Cargo.toml\"" }
            },
            {
                "name": "edit_file",
                "args": { "Path": "\"/h/Developments/slimfit/src/lib.rs\"" }
            },
            {
                "name": "write_to_file",
                "args": { "TargetFile": "\"/h/Developments/slimfit/src/new.rs\"" }
            }
        ]
    })
    .to_string();
    let entry = agy_entry(&line, "conv-1", &[String::from("/w")], "/h").expect("an agy entry");
    assert_eq!(entry.session, "conv-1");
    assert_eq!(entry.at, "2026-12-11T08:29:12Z");
    assert_eq!(entry.cwds, ["/w", "/h/work"]);
    assert_eq!(
        entry.edits,
        [
            "/h/Developments/slimfit/src/lib.rs",
            "/h/Developments/slimfit/src/new.rs"
        ]
    );
    // A workspace repeated as a command's Cwd is kept once.
    assert_eq!(
        agy_entry(&line, "conv-1", &[String::from("/h/work")], "/h")
            .expect("an agy entry")
            .cwds,
        ["/h/work"]
    );
    assert_eq!(
        entry.parts[0],
        Part::Text(String::from("Checking slimfit source."))
    );
    let calls: Vec<(String, Vec<String>, Vec<String>)> = entry.parts[1..]
        .iter()
        .map(|part| match part {
            Part::Call(call) => (
                call.shown.clone(),
                call.local.clone(),
                call.helps.iter().map(|h| h.line.clone()).collect(),
            ),
            Part::Text(said) => panic!("unexpected text: {said}"),
        })
        .collect();
    assert_eq!(
        calls,
        vec![
            (
                String::from("read_file /h/Developments/slimfit/src/keep.rs"),
                vec![String::from("/h/Developments/slimfit/src/keep.rs")],
                vec![],
            ),
            (
                String::from("slimfit keep --help && cat src/other.rs"),
                vec![String::from("/h/work/src/other.rs")],
                vec![String::from("slimfit keep --help")],
            ),
            (
                String::from("grep_search keep ~/Developments/slimfit"),
                vec![String::from("/h/Developments/slimfit")],
                vec![],
            ),
            (
                String::from("find_by_name *.rs /h/Developments/slimfit/src"),
                vec![String::from("/h/Developments/slimfit/src")],
                vec![],
            ),
            (
                String::from("list_dir /h/Developments/slimfit"),
                vec![String::from("/h/Developments/slimfit")],
                vec![],
            ),
            (
                String::from("view_file /h/Developments/slimfit/Cargo.toml"),
                vec![String::from("/h/Developments/slimfit/Cargo.toml")],
                vec![],
            ),
        ]
    );
}

#[test]
fn agy_tool_calls_that_neither_read_nor_edit_add_nothing() {
    use frictionfit_core::record::{Part, agy_entry};
    let line = serde_json::json!({
        "type": "PLANNER_RESPONSE",
        "created_at": "2026-12-11T08:29:12Z",
        "content": "Opening the page.",
        "tool_calls": [
            { "name": "browser_open", "args": { "Url": "\"https://example.com\"" } },
            { "name": "read_file", "args": {} }
        ]
    })
    .to_string();
    let entry = agy_entry(&line, "conv-1", &[String::from("/w")], "/h").expect("entry");
    assert_eq!(entry.parts, [Part::Text(String::from("Opening the page."))]);
    assert_eq!(entry.edits, Vec::<String>::new());
    let bare = serde_json::json!({
        "type": "PLANNER_RESPONSE",
        "created_at": "2026-12-11T08:29:12Z",
        "content": "Done."
    })
    .to_string();
    let entry = agy_entry(&bare, "conv-1", &[String::from("/w")], "/h").expect("entry");
    assert_eq!(entry.parts, [Part::Text(String::from("Done."))]);
}

#[test]
fn agy_non_planner_entries_drop_user_and_tool_output_and_relative_without_cwd_is_ignored() {
    use frictionfit_core::record::agy_entry;
    for kind in ["USER_INPUT", "GENERIC", "SYSTEM_MESSAGE", "RUN_COMMAND"] {
        let line = serde_json::json!({
            "type": kind,
            "created_at": "2026-12-11T08:29:12Z",
            "content": "USER-OR-TOOL-OUTPUT cat /h/Developments/slimfit/src/keep.rs"
        })
        .to_string();
        let entry = agy_entry(&line, "conv-1", &[], "/h").expect("entry");
        assert!(entry.parts.is_empty(), "{kind}: {:?}", entry.parts);
    }
    let line = serde_json::json!({
        "type": "PLANNER_RESPONSE",
        "created_at": "2026-12-11T08:29:12Z",
        "tool_calls": [
            { "name": "run_command", "args": { "CommandLine": "\"cat src/keep.rs\"" } }
        ]
    })
    .to_string();
    let entry = agy_entry(&line, "conv-1", &[], "/h").expect("entry");
    assert_eq!(entry.cwds, Vec::<String>::new());
    let frictionfit_core::record::Part::Call(call) = &entry.parts[0] else {
        panic!("expected call");
    };
    assert_eq!(call.local, Vec::<String>::new());
}

#[test]
fn workspace_uris_decodes_file_uris_and_percent_escapes() {
    use frictionfit_core::record::workspace_uris;
    assert_eq!(
        workspace_uris(
            r#"["file:///Users/sunfmin/Developments/control/","file:///Users/sunfmin/Developments/control","file://","file:///","file:///Users/sunfmin/Desktop/%E5%AE%A2%e6%9c%8d"]"#
        ),
        [
            "/Users/sunfmin/Developments/control",
            "/",
            "/Users/sunfmin/Desktop/客服"
        ]
    );
    assert_eq!(workspace_uris(""), Vec::<String>::new());
    assert_eq!(workspace_uris("not json"), Vec::<String>::new());
}

fn agy_run_command(at: &str, command_line: &str, truncated: bool) -> String {
    let mut obj = serde_json::json!({
        "type": "PLANNER_RESPONSE",
        "created_at": at,
        "tool_calls": [{ "name": "run_command", "args": { "CommandLine": command_line } }]
    });
    if truncated {
        obj["truncated_fields"] = serde_json::json!(["tool_calls"]);
    }
    obj.to_string()
}

#[test]
fn agy_truncated_run_command_extracts_filing_helps_and_reads_and_marks_session_working() {
    use std::collections::BTreeMap;

    use frictionfit_core::record::{Checkout, Part, Place, Session, agy_entry};

    let checkouts = [Checkout {
        name: String::from("frictionfit"),
        origin: String::from("github.com/sunfmin/frictionfit"),
        program: true,
        gate: Vec::new(),
    }];
    let mut places = BTreeMap::new();
    places.insert(
        String::from("/h/Developments/frictionfit/src/record.rs"),
        Place {
            origin: String::from("github.com/sunfmin/frictionfit"),
            file: String::from("src/record.rs"),
        },
    );
    let parse = |at: &str, cmd: &str, truncated: bool| {
        agy_entry(
            &agy_run_command(at, cmd, truncated),
            "conv-592",
            &[String::from("/h/other")],
            "/h",
        )
        .expect("entry")
    };

    // Prior read: `gh repo clone sunfmin/frictionfit ...` -> `frictionfit:.`.
    let clone_entry = parse(
        "2026-12-12T10:00:00Z",
        "\"ls -ld /h/Developments/frictionfit 2>&1 || gh repo clone sunfmin/frictionfit /h/Developments/frictionfit\"",
        false,
    );
    // Truncated filing line (`"truncated_fields":["tool_calls"]`), no closing quote.
    let truncated_cmd = concat!(
        "\"factorium checkout add frictionfit /h/Developments/frictionfit --base main --proving proving ",
        "&& factorium kit pin frictionfit --harness agy ",
        "&& factorium issue add frictionfit \\\"Scan agy sessions\\\" --body-file - <<'EOF'\\n",
        "Details matching Claude Code's `R\n<truncated 1025 bytes>"
    );
    let filing_entry = parse("2026-12-12T10:01:00Z", truncated_cmd, true);
    let Part::Call(call) = &filing_entry.parts[0] else {
        panic!("expected run_command call");
    };
    assert_eq!(
        call.filings,
        vec![vec![
            String::from("frictionfit"),
            String::from("Scan agy sessions"),
        ]]
    );

    let mut session = Session::default();
    let before = session.take(586, &clone_entry, &places, &checkouts);
    assert_eq!(before.frictions.len(), 1);
    assert_eq!(
        (
            before.frictions[0].tool.as_str(),
            before.frictions[0].file.as_str()
        ),
        ("frictionfit", ".")
    );
    assert!(before.working.is_empty());

    let filing = session.take(592, &filing_entry, &places, &checkouts);
    assert_eq!(filing.working, ["frictionfit"]);
    assert!(filing.frictions.is_empty());

    // A later read in the same session is also excluded because the session is now working.
    let later_entry = parse(
        "2026-12-12T10:02:00Z",
        "\"frictionfit --help && cat /h/Developments/frictionfit/src/record.rs && echo \\\"long\n<truncated 512 bytes>",
        true,
    );
    let Part::Call(later_call) = &later_entry.parts[0] else {
        panic!("expected later call");
    };
    assert_eq!(
        later_call
            .helps
            .iter()
            .map(|h| h.line.as_str())
            .collect::<Vec<_>>(),
        ["frictionfit --help"]
    );
    assert_eq!(
        later_call.local,
        ["/h/Developments/frictionfit/src/record.rs"]
    );
    assert!(
        session
            .take(593, &later_entry, &places, &checkouts)
            .frictions
            .is_empty()
    );
}

#[test]
fn agy_truncated_args_unescape_json_escapes_stop_before_incomplete_and_keep_plain_args() {
    use frictionfit_core::record::{Part, agy_entry};

    let shown_of = |command_line: &str| -> String {
        let line = agy_run_command("2026-12-12T10:00:00Z", command_line, false);
        let entry = agy_entry(&line, "conv-esc", &[String::from("/w")], "/h").expect("entry");
        let Part::Call(call) = &entry.parts[0] else {
            panic!("expected call");
        };
        call.shown.clone()
    };

    // Standard JSON escapes + Unicode BMP + surrogate pair + truncated marker.
    assert_eq!(
        shown_of(
            "\"echo \\\"hi\\\" && printf 'a\\\\b\\/c\\n\\t\\r\\b\\f\\u0041\\u4e2d\\uD83D\\uDE00'\n<truncated 42 bytes>"
        ),
        "echo \"hi\" && printf 'a\\b/c\n\t\r\u{0008}\u{000C}A中😀'"
    );

    // Incomplete trailing escapes stop cleanly without corrupting the prefix.
    assert_eq!(
        shown_of("\"cat a.rs && echo \\\"x\\\"\n<truncated 10 bytes>"),
        "cat a.rs && echo \"x\""
    );
    assert_eq!(shown_of("\"cat a.rs \\\n<truncated 10 bytes>"), "cat a.rs ");
    assert_eq!(
        shown_of("\"cat a.rs \\u00\n<truncated 10 bytes>"),
        "cat a.rs "
    );
    assert_eq!(
        shown_of("\"cat a.rs \\uD83D\n<truncated 10 bytes>"),
        "cat a.rs "
    );
    assert_eq!(
        shown_of("\"cat a.rs \\uD83D\\uDE\n<truncated 10 bytes>"),
        "cat a.rs "
    );
    assert_eq!(shown_of("\"cat a.rs \\"), "cat a.rs ");
    // Unparseable quoted string without escapes falls back unchanged.
    assert_eq!(shown_of("\"echo a\nb"), "\"echo a\nb");
    // A truncation marker whose count is empty or not a number is the
    // command's own text: kept, so the string stays unparseable.
    assert_eq!(
        shown_of("\"cat a.rs\n<truncated many bytes>"),
        "\"cat a.rs\n<truncated many bytes>"
    );
    assert_eq!(
        shown_of("\"cat a.rs\n<truncated  bytes>"),
        "\"cat a.rs\n<truncated  bytes>"
    );

    // Plain (non-quoted) args remain unchanged.
    assert_eq!(
        shown_of("cat /h/Developments/slimfit/src/keep.rs"),
        "cat /h/Developments/slimfit/src/keep.rs"
    );
}

#[test]
fn registering_a_checkout_that_is_no_program_marks_no_tool_worked_on() {
    use std::collections::BTreeMap;

    use frictionfit_core::record::{Checkout, Session, agy_entry};

    let checkouts = [
        Checkout {
            name: String::from("slimfit"),
            origin: String::from("github.com/sunfmin/slimfit"),
            program: true,
            gate: Vec::new(),
        },
        Checkout {
            name: String::from("wxread"),
            origin: String::from("github.com/sunfmin/wxread"),
            program: false,
            gate: Vec::new(),
        },
    ];
    let entry = agy_entry(
        &agy_run_command(
            "2026-12-12T10:00:00Z",
            "factorium checkout add wxread /h/Developments/wxread",
            false,
        ),
        "conv-reg",
        &[String::from("/w")],
        "/h",
    )
    .expect("entry");
    let mut session = Session::default();
    let taken = session.take(1, &entry, &BTreeMap::new(), &checkouts);
    assert!(taken.working.is_empty(), "{:?}", taken.working);
}

#[test]
fn git_show_of_a_revision_s_file_reads_it_where_git_runs() {
    let cases: &[(&str, &[&str])] = &[
        (
            "cd ~/Developments/tide-cli && git show origin/main:scripts/moon-path; git -C ../trot-cli show --stat HEAD~1:src/cli.rs HEAD:./gate.sh; git show HEAD; git log -p a:b",
            &[
                "/h/Developments/tide-cli/scripts/moon-path",
                "/h/Developments/trot-cli/src/cli.rs",
                "/h/Developments/trot-cli/gate.sh",
            ],
        ),
        ("git show origin/main:src/cli.rs >/dev/null", &[]),
        ("git show main:", &["/w"]),
        ("git -c color.ui=false show HEAD:gate.sh", &["/w/gate.sh"]),
        ("git --no-pager show HEAD:gate.sh", &["/w/gate.sh"]),
        (
            "git -c color.ui=false show HEAD:a.rs; git --no-pager show HEAD:b.rs",
            &["/w/a.rs", "/w/b.rs"],
        ),
        ("git grep show HEAD:gate.sh", &[]),
        ("git log -- show HEAD:c.rs", &[]),
    ];
    for (line, expected) in cases {
        assert_eq!(reads(line, "/w", "/h").local, *expected, "{line}");
    }
}

#[test]
fn the_programs_a_command_line_runs_are_told_once_each_in_order_with_their_subcommand() {
    let line = "cd ~/r && command -v slimfit; command -V slimfit; command -pv slimfit; slimfit --version; slimfit -V; slimfit --help; FOO=1 timeout 20 mattpocock-cli help upstream | head; command -p docfit check; command -- truefit check; slimfit check";
    let runs = reads(&format!("{line}; slimfit check"), "/w", "/h").runs;
    let runs = Vec::from_iter(
        runs.iter()
            .map(|run| (&*run.name, &*run.sub, run.help, run.version)),
    );
    assert_eq!(
        runs,
        [
            ("slimfit", "", false, true),
            ("slimfit", "", true, false),
            ("mattpocock-cli", "help", true, false),
            ("head", "", false, false),
            ("docfit", "check", false, false),
            ("truefit", "check", false, false),
            ("slimfit", "check", false, false),
        ]
    );
}

#[test]
fn only_a_human_user_entry_s_text_supplies_a_person_s_words() {
    use frictionfit_core::record::entry;
    let unmarked = serde_json::json!({
        "type": "user",
        "sessionId": "s",
        "timestamp": "t",
        "cwd": "/w",
        "message": {"content": "use slimfit"},
    })
    .to_string();
    assert_eq!(entry(&unmarked, "/h").expect("entry").said, None);

    let blocks = serde_json::json!({
        "type": "user",
        "sessionId": "s",
        "timestamp": "t",
        "cwd": "/w",
        "origin": {"kind": "human"},
        "message": {
            "content": [
                {"type": "image", "text": "docfit"},
                {"type": "text", "text": "use slimfit"},
            ]
        },
    })
    .to_string();
    assert_eq!(
        entry(&blocks, "/h").expect("entry").said,
        Some(vec![String::from("use"), String::from("slimfit")])
    );
}

#[test]
fn a_tool_is_named_as_a_word_and_spoken_of_spelled_apart_or_by_its_file_never_by_a_path() {
    use frictionfit_core::naming::{mentions, names, words};
    let cases = [
        ("Use mattpocock-cli.", "mattpocock-cli", true, true),
        ("用Mattpocock-CLI帮我", "mattpocock-cli", true, true),
        (
            "tell Matt pocock CLI to grill me",
            "mattpocock-cli",
            false,
            true,
        ),
        (
            "a Matt - pocock, then no more",
            "mattpocock-cli",
            false,
            false,
        ),
        ("the way factorium.toml does", "factorium", false, true),
        ("see ~/.config/factorium.toml", "factorium", false, true),
        ("read /h/factorium/briefs/a.md", "factorium", false, false),
        ("slimfit and factorium-rex", "factorium", false, false),
    ];
    for (text, tool, named, mentioned) in cases {
        let words = words(text);
        assert_eq!(names(&words, tool), named, "names {tool}: {text}");
        assert_eq!(mentions(&words, tool), mentioned, "mentions {tool}: {text}");
    }
}

#[test]
fn what_factorium_types_is_said_by_no_person_whatever_it_pastes_it_in() {
    use frictionfit_core::naming::said;
    for typed in [
        "Your task brief is the file /h/factorium/briefs/a-1-1.md — read it now",
        "factorium: your landing was red. run `slimfit check`",
        "factorium (the watch): use slimfit",
        "\n\n<pasted_content id=\"a\">\nfactorium: use slimfit\n</pasted_content>",
    ] {
        assert_eq!(said(typed), None, "{typed}");
    }
    for (person, words) in [
        (
            "factorium (the tool) is slow",
            &["factorium", "the", "tool", "is", "slow"][..],
        ),
        ("factorium runs slimfit", &["factorium", "runs", "slimfit"]),
        (
            "<pasted_content>\nuse slimfit</pasted_content> why",
            &["why"],
        ),
    ] {
        assert_eq!(said(person).expect(person), words, "{person}");
    }
}

#[test]
fn a_program_a_shell_did_not_find_is_told_by_the_call_it_answers() {
    use frictionfit_core::record::not_installed;
    let answer = |content: serde_json::Value| {
        let item =
            serde_json::json!({ "type": "tool_result", "tool_use_id": "t1", "content": content });
        not_installed(&serde_json::json!({ "message": { "content": [item] } }).to_string())
    };
    let slimfit = [(String::from("t1"), String::from("slimfit"))];
    for said in [
        "a\n(eval):1: command not found: slimfit\nb",
        "bash: line 1: slimfit: command not found",
    ] {
        assert_eq!(answer(serde_json::json!(said)), slimfit, "{said}");
        let blocks = serde_json::json!([{ "type": "text", "text": said }]);
        assert_eq!(answer(blocks), slimfit, "{said}");
    }
    assert_eq!(answer(serde_json::json!("slimfit 0.1.0")), []);
}

#[test]
fn a_new_person_request_clears_the_previous_request_s_agent_text() {
    use std::collections::BTreeMap;

    use frictionfit_core::AgentText;
    use frictionfit_core::record::{Checkout, Entry, Place, Session, agy_entry, entry};
    use frictionfit_core::report::body;
    use serde_json::json;

    let checkouts = [Checkout {
        name: String::from("dockhand"),
        origin: String::from("github.com/sunfmin/dockhand"),
        program: true,
        gate: Vec::new(),
    }];
    let path = "/h/Developments/dockhand/src/main.rs";
    let mut places = BTreeMap::new();
    places.insert(
        String::from(path),
        Place {
            origin: String::from("github.com/sunfmin/dockhand"),
            file: String::from("src/main.rs"),
        },
    );

    let check = |entries: [Entry; 5]| {
        let [closing, request, silent_read, explained_read, followup_read] = entries;
        let mut session = Session::default();
        assert!(
            session
                .take(1, &closing, &places, &checkouts)
                .frictions
                .is_empty()
        );
        assert!(request.said.is_some());
        assert!(
            session
                .take(2, &request, &places, &checkouts)
                .frictions
                .is_empty()
        );

        let first = session.take(3, &silent_read, &places, &checkouts);
        assert_eq!(first.frictions.len(), 1);
        assert_eq!(first.frictions[0].evidence.text, None);
        assert!(!body("dockhand", &[&first.frictions[0]], None).contains("The agent wrote:"));

        let second = session.take(4, &explained_read, &places, &checkouts);
        assert_eq!(second.frictions.len(), 1);
        assert_eq!(
            second.frictions[0].evidence.text,
            Some(AgentText(String::from("Checking dockhand source.")))
        );

        let third = session.take(5, &followup_read, &places, &checkouts);
        assert_eq!(third.frictions.len(), 1);
        assert_eq!(
            third.frictions[0].evidence.text,
            Some(AgentText(String::from("Checking dockhand source.")))
        );
    };

    // Claude Code: human `user` entry starts a new request.
    let claude = [
        entry(
            &assistant(json!([{"type": "text", "text": "Fixed the unrelated issue."}])),
            "/h",
        )
        .expect("closing"),
        entry(
            &json!({
                "type": "user",
                "sessionId": "s",
                "timestamp": "t2",
                "cwd": "/w",
                "origin": {"kind": "human"},
                "message": {"content": "Check network slowness"},
            })
            .to_string(),
            "/h",
        )
        .expect("request"),
        entry(
            &assistant(json!([
                {"type": "tool_use", "name": "Read", "input": {"file_path": path}},
            ])),
            "/h",
        )
        .expect("silent read"),
        entry(
            &assistant(json!([
                {"type": "text", "text": "Checking dockhand source."},
                {"type": "tool_use", "name": "Read", "input": {"file_path": path}},
            ])),
            "/h",
        )
        .expect("explained read"),
        entry(
            &assistant(json!([
                {"type": "tool_use", "name": "Read", "input": {"file_path": path}},
            ])),
            "/h",
        )
        .expect("followup read"),
    ];
    check(claude);

    // agy: `USER_INPUT` starts a new request.
    let agy_line = |obj: serde_json::Value| {
        agy_entry(&obj.to_string(), "conv-1", &[String::from("/w")], "/h").expect("agy entry")
    };
    let agy = [
        agy_line(json!({
            "type": "PLANNER_RESPONSE",
            "created_at": "2026-12-15T06:43:43Z",
            "content": "Fixed the unrelated issue.",
        })),
        agy_line(json!({
            "type": "USER_INPUT",
            "created_at": "2026-12-15T08:22:19Z",
            "content": "Check network slowness",
        })),
        agy_line(json!({
            "type": "PLANNER_RESPONSE",
            "created_at": "2026-12-15T08:22:25Z",
            "tool_calls": [{ "name": "read_file", "args": { "Path": format!("\"{path}\"") } }],
        })),
        agy_line(json!({
            "type": "PLANNER_RESPONSE",
            "created_at": "2026-12-15T08:22:30Z",
            "content": "Checking dockhand source.",
            "tool_calls": [{ "name": "read_file", "args": { "Path": format!("\"{path}\"") } }],
        })),
        agy_line(json!({
            "type": "PLANNER_RESPONSE",
            "created_at": "2026-12-15T08:22:35Z",
            "tool_calls": [{ "name": "read_file", "args": { "Path": format!("\"{path}\"") } }],
        })),
    ];
    check(agy);
}

#[test]
fn an_issue_bumps_a_tool_by_its_title_or_a_task_that_drifts_from_its_pin() {
    let task = |kind: &str| {
        format!(
            "## Task 12: drift\n\n```json\n{{\n  \"kind\": \"{kind}\",\n  \"steps\": \"read agent-cli's changes\"\n}}\n```\n"
        )
    };
    for (title, body, bumps) in [
        ("Bump agent-cli to v0.1.110 (6912146a)", String::new(), true),
        ("Idle work", task("drift-agent_cli"), true),
        // Another tool's drift, another kind, and the kind's name in prose.
        ("Idle work", task("drift-agent_xcode"), false),
        ("Idle work", task("drift-release"), false),
        (
            "Idle work",
            String::from("Not a \"drift-agent_cli\" task."),
            false,
        ),
        ("Bump agent-xcode to its base tip", String::new(), false),
    ] {
        let issue = Issue {
            title: title.to_owned(),
            body,
        };
        assert_eq!(issue.bumps("agent-cli"), bumps, "{title}: {}", issue.body);
    }
}

#[test]
fn a_named_tool_only_asked_for_help_or_version_is_no_missed_tool() {
    use std::collections::BTreeMap;

    use frictionfit_core::record::{Checkout, Session, entry};
    use serde_json::json;

    let checkouts = [Checkout {
        name: String::from("dockhand"),
        origin: String::from("github.com/sunfmin/dockhand"),
        program: true,
        gate: Vec::new(),
    }];
    let places = BTreeMap::new();
    let user = entry(
        &json!({
            "type": "user",
            "sessionId": "s-inspect",
            "timestamp": "2026-12-24T02:19:29Z",
            "cwd": "/w",
            "origin": {"kind": "human"},
            "message": {"content": "Check how dockhand automated screen recording"},
        })
        .to_string(),
        "/h",
    )
    .expect("user");
    let bash = |at: &str, cmd: &str| {
        entry(
            &json!({
                "type": "assistant",
                "sessionId": "s-inspect",
                "timestamp": at,
                "cwd": "/w",
                "message": {"content": [
                    {"type": "tool_use", "id": at, "name": "Bash", "input": {"command": cmd}},
                ]},
            })
            .to_string(),
            "/h",
        )
        .expect("bash")
    };

    let mut session = Session::default();
    assert!(
        session
            .take(0, &user, &places, &checkouts)
            .missed
            .is_empty()
    );
    for (line, cmd) in [
        (
            1,
            "command -v dockhand; dockhand --version; dockhand --help 2>&1 | head -120",
        ),
        (2, "dockhand $c --help"),
        (3, "dockhand help mac"),
        (4, "dockhand -h"),
        (5, "dockhand -V"),
    ] {
        let taken = session.take(
            line,
            &bash(&format!("2026-12-24T02:20:0{line}Z"), cmd),
            &places,
            &checkouts,
        );
        assert!(taken.missed.is_empty(), "{cmd}: {:?}", taken.missed);
        assert!(taken.frictions.is_empty(), "{cmd}: {:?}", taken.frictions);
    }
}

#[test]
fn a_named_tool_asked_for_help_first_and_then_run_is_still_missed() {
    use std::collections::BTreeMap;

    use frictionfit_core::record::{Checkout, Place, Session, entry, missed_file};
    use serde_json::json;

    let checkouts = [Checkout {
        name: String::from("dockhand"),
        origin: String::from("github.com/sunfmin/dockhand"),
        program: true,
        gate: Vec::new(),
    }];
    let user = |at: &str, content: &str| {
        entry(
            &json!({
                "type": "user",
                "sessionId": "s-use",
                "timestamp": at,
                "cwd": "/w",
                "origin": {"kind": "human"},
                "message": {"content": content},
            })
            .to_string(),
            "/h",
        )
        .expect("user")
    };
    let bash = |at: &str, cmd: &str| {
        entry(
            &json!({
                "type": "assistant",
                "sessionId": "s-use",
                "timestamp": at,
                "cwd": "/w",
                "message": {"content": [
                    {"type": "tool_use", "id": at, "name": "Bash", "input": {"command": cmd}},
                ]},
            })
            .to_string(),
            "/h",
        )
        .expect("bash")
    };

    // Help first, then a real command in the same request: emits on the real
    // command, keyed by the first run's line and carrying both calls.
    let places = BTreeMap::new();
    let mut session = Session::default();
    session.take(
        0,
        &user("2026-12-24T02:00:00Z", "Run dockhand"),
        &places,
        &checkouts,
    );
    let help = session.take(
        1,
        &bash("2026-12-24T02:00:10Z", "dockhand --help"),
        &places,
        &checkouts,
    );
    assert!(help.missed.is_empty());
    let real = session.take(
        2,
        &bash("2026-12-24T02:00:20Z", "dockhand doctor"),
        &places,
        &checkouts,
    );
    assert_eq!(real.missed.len(), 1);
    let (line, friction) = &real.missed[0];
    assert_eq!(*line, 1);
    assert_eq!(friction.tool, "dockhand");
    assert_eq!(friction.file, missed_file("dockhand"));
    assert_eq!(friction.at, "2026-12-24T02:00:10Z");
    assert!(friction.evidence.named);
    assert_eq!(
        friction.evidence.calls,
        ["dockhand --help", "dockhand doctor"]
    );
    // A further real command emits nothing more.
    assert!(
        session
            .take(
                3,
                &bash("2026-12-24T02:00:30Z", "dockhand status"),
                &places,
                &checkouts,
            )
            .missed
            .is_empty()
    );

    // Version in one request, real command in a later request without re-naming.
    let mut across = Session::default();
    across.take(
        0,
        &user("2026-12-24T03:00:00Z", "Use dockhand"),
        &places,
        &checkouts,
    );
    assert!(
        across
            .take(
                1,
                &bash("2026-12-24T03:00:10Z", "dockhand --version"),
                &places,
                &checkouts,
            )
            .missed
            .is_empty()
    );
    across.take(
        2,
        &user("2026-12-24T03:00:20Z", "Go ahead"),
        &places,
        &checkouts,
    );
    let confirmed = across.take(
        3,
        &bash("2026-12-24T03:00:30Z", "dockhand doctor"),
        &places,
        &checkouts,
    );
    assert_eq!(confirmed.missed.len(), 1);
    assert_eq!(confirmed.missed[0].0, 1);

    // Version and real command in the same tool call: one call kept once.
    let mut same = Session::default();
    same.take(
        0,
        &user("2026-12-24T04:00:00Z", "Use dockhand"),
        &places,
        &checkouts,
    );
    let one = same.take(
        1,
        &bash(
            "2026-12-24T04:00:10Z",
            "dockhand --version; dockhand doctor",
        ),
        &places,
        &checkouts,
    );
    assert_eq!(one.missed.len(), 1);
    assert_eq!(
        one.missed[0].1.evidence.calls,
        ["dockhand --version; dockhand doctor"]
    );

    // Help first, then edits the tool's own repository before running a real command.
    let mut worked = Session::default();
    let mut edit_places = BTreeMap::new();
    edit_places.insert(
        String::from("/h/dockhand/src/main.rs"),
        Place {
            origin: String::from("github.com/sunfmin/dockhand"),
            file: String::from("src/main.rs"),
        },
    );
    worked.take(
        0,
        &user("2026-12-24T05:00:00Z", "Fix dockhand"),
        &edit_places,
        &checkouts,
    );
    assert!(
        worked
            .take(
                1,
                &bash("2026-12-24T05:00:10Z", "dockhand --help"),
                &edit_places,
                &checkouts,
            )
            .missed
            .is_empty()
    );
    let edit = entry(
        &json!({
            "type": "assistant",
            "sessionId": "s-use",
            "timestamp": "2026-12-24T05:00:20Z",
            "cwd": "/w",
            "message": {"content": [
                {"type": "tool_use", "id": "e1", "name": "Edit", "input": {"file_path": "/h/dockhand/src/main.rs"}},
            ]},
        })
        .to_string(),
        "/h",
    )
    .expect("edit");
    worked.take(2, &edit, &edit_places, &checkouts);
    assert!(
        worked
            .take(
                3,
                &bash("2026-12-24T05:00:30Z", "dockhand doctor"),
                &edit_places,
                &checkouts,
            )
            .missed
            .is_empty()
    );
}

#[test]
fn brace_listed_paths_expand_without_running_a_shell() {
    let local = |line| reads(line, "/w", "/h").local;
    assert_eq!(
        local("grep -rln \"exports\" ~/Developments/{dockhand,moonlight,ringmaster}/**/moon.pkg"),
        [
            "/h/Developments/dockhand",
            "/h/Developments/moonlight",
            "/h/Developments/ringmaster",
        ]
    );
    assert_eq!(
        local("cat ${HOME}/Developments/{dockhand,moonlight}/moon.pkg"),
        [
            "/h/Developments/dockhand/moon.pkg",
            "/h/Developments/moonlight/moon.pkg",
        ]
    );
    assert_eq!(
        local("cd ~/Developments; cat {dockhand,moonlight}/{moon.mod,core/moon.pkg}"),
        [
            "/h/Developments/dockhand/moon.mod",
            "/h/Developments/dockhand/core/moon.pkg",
            "/h/Developments/moonlight/moon.mod",
            "/h/Developments/moonlight/core/moon.pkg",
        ]
    );
    assert_eq!(
        local("cat ~/Developments/{dockhand,{moonlight,ringmaster}}/moon.mod"),
        [
            "/h/Developments/dockhand/moon.mod",
            "/h/Developments/moonlight/moon.mod",
            "/h/Developments/ringmaster/moon.mod",
        ]
    );
    assert_eq!(
        local("cat ~/Developments/dockhand/moon.pkg{,.json}"),
        [
            "/h/Developments/dockhand/moon.pkg",
            "/h/Developments/dockhand/moon.pkg.json",
        ]
    );
    // Single-item braces, unclosed braces, variable expansions, and oversized
    // chains fall back to cutting before `{` or `$`.
    assert_eq!(
        local("cat ~/Developments/{dockhand}/moon.pkg"),
        ["/h/Developments"]
    );
    assert_eq!(
        local("cat ~/Developments/{dockhand,moonlight"),
        ["/h/Developments"]
    );
    assert_eq!(
        local("cat ${VAR:-a,b}/moon.pkg ${VAR:-{a,b}}/moon.pkg"),
        Vec::<String>::new()
    );
    assert_eq!(
        local("cat ~/Developments/{a,b}{c,d}{e,f}{g,h}{i,j}{k,l}{m,n}/moon.pkg"),
        ["/h/Developments"]
    );
    // 64 words, the most a chain may expand to, still expand.
    let most = local("cat ~/Developments/{a,b}{c,d}{e,f}{g,h}{i,j}{k,l}/moon.pkg");
    assert_eq!(most.len(), 64);
    assert_eq!(most[0], "/h/Developments/acegik/moon.pkg");
    assert_eq!(most[63], "/h/Developments/bdfhjl/moon.pkg");
    // The braces nested in a variable expansion are the shell's, to its last
    // `}`: they do not count toward the 64.
    assert_eq!(
        local("cat ~/Developments/{a,b}/${V:-{x}{c,d}{e,f}{g,h}{i,j}{k,l}{m,n}}"),
        ["/h/Developments/a", "/h/Developments/b"]
    );
}

#[test]
fn a_call_reading_a_tool_beside_unregistered_repositories_is_a_survey_and_one_repo_s_braces_are_not()
 {
    use frictionfit_core::record::{Checkout, Place, Session, entry};
    use serde_json::json;
    use std::collections::BTreeMap;

    let checkouts = [Checkout {
        name: String::from("dockhand"),
        origin: String::from("github.com/sunfmin/dockhand"),
        program: true,
        gate: Vec::new(),
    }];
    let places: BTreeMap<String, Place> = [
        (
            "/h/Developments/dockhand/moon.mod",
            "github.com/sunfmin/dockhand",
            "moon.mod",
        ),
        (
            "/h/Developments/dockhand",
            "github.com/sunfmin/dockhand",
            ".",
        ),
        (
            "/h/Developments/dockhand/core",
            "github.com/sunfmin/dockhand",
            "core",
        ),
        (
            "/h/Developments/dockhand/cli",
            "github.com/sunfmin/dockhand",
            "cli",
        ),
        (
            "/h/Developments/moonlight",
            "github.com/sunfmin/moonlight",
            ".",
        ),
        (
            "/h/Developments/ringmaster",
            "/h/Developments/ringmaster",
            ".",
        ),
    ]
    .into_iter()
    .map(|(path, origin, file)| {
        (
            path.to_owned(),
            Place {
                origin: origin.to_owned(),
                file: file.to_owned(),
            },
        )
    })
    .collect();
    let bash = |cmd: &str| {
        entry(
            &json!({
                "type": "assistant",
                "sessionId": "s-brace",
                "timestamp": "2026-12-26T02:16:49.789Z",
                "cwd": "/w",
                "message": {"content": [
                    {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": cmd}},
                ]},
            })
            .to_string(),
            "/h",
        )
        .expect("entry")
    };

    let survey_cmd = "cat ~/Developments/dockhand/moon.mod | head -30; \
        f=$(ls ~/Developments/dockhand/*/moon.pkg | head -1); \
        grep -rln \"exports\" ~/Developments/{dockhand,moonlight,ringmaster}/**/moon.pkg 2>/dev/null | head";
    let mut session = Session::default();
    let taken = session.take(0, &bash(survey_cmd), &places, &checkouts);
    assert_eq!(
        taken.read,
        [
            "dockhand",
            "github.com/sunfmin/moonlight",
            "/h/Developments/ringmaster",
        ]
    );
    assert_eq!(taken.frictions.len(), 2);

    // Brace-listed subdirectories inside the single registered tool do not
    // establish a cross-repository survey.
    let single_repo_cmd = "grep -rln \"exports\" ~/Developments/dockhand/{core,cli}/**/moon.pkg";
    let mut single = Session::default();
    let taken = single.take(0, &bash(single_repo_cmd), &places, &checkouts);
    assert_eq!(taken.read, ["dockhand"]);
    assert_eq!(taken.frictions.len(), 2);
}

#[test]
fn a_cd_survey_beside_an_unregistered_repo_spares_the_tool_while_cd_without_a_reader_still_counts()
{
    use frictionfit_core::record::{Checkout, Place, Session, entry};
    use serde_json::json;
    use std::collections::BTreeMap;

    let checkouts = [Checkout {
        name: String::from("factorium-rex"),
        origin: String::from("github.com/sunfmin/factorium-rex"),
        program: true,
        gate: Vec::new(),
    }];
    let places: BTreeMap<String, Place> = [
        (
            "/h/Developments/factorium-rex/service/service.mbt",
            "github.com/sunfmin/factorium-rex",
            "service/service.mbt",
        ),
        (
            "/h/Developments/factorium-rex/service/moon.pkg",
            "github.com/sunfmin/factorium-rex",
            "service/moon.pkg",
        ),
        (
            "/h/Developments/factorium-rex/service",
            "github.com/sunfmin/factorium-rex",
            "service",
        ),
        (
            "/h/Developments/ringmaster",
            "github.com/sunfmin/ringmaster",
            ".",
        ),
        (
            "/h/Developments/ringmaster/core",
            "github.com/sunfmin/ringmaster",
            "core",
        ),
        (
            "/h/Developments/ringmaster/cmd/main/main.mbt",
            "github.com/sunfmin/ringmaster",
            "cmd/main/main.mbt",
        ),
        (
            "/h/Developments/ringmaster/service",
            "github.com/sunfmin/ringmaster",
            "service",
        ),
        (
            "/h/Developments/ringmaster/core/core_test.mbt",
            "github.com/sunfmin/ringmaster",
            "core/core_test.mbt",
        ),
    ]
    .into_iter()
    .map(|(path, origin, file)| {
        (
            path.to_owned(),
            Place {
                origin: origin.to_owned(),
                file: file.to_owned(),
            },
        )
    })
    .collect();
    let bash = |cmd: &str| {
        entry(
            &json!({
                "type": "assistant",
                "sessionId": "s-cd",
                "timestamp": "2026-12-25T01:47:34.993Z",
                "cwd": "/h/Developments/empty",
                "message": {"content": [
                    {"type": "tool_use", "id": "t1", "name": "Bash", "input": {"command": cmd}},
                ]},
            })
            .to_string(),
            "/h",
        )
        .expect("entry")
    };

    // Reading factorium-rex and then `cd ../ringmaster` to read an unregistered
    // sibling git repository records both repositories in `taken.read`.
    let cd_survey = "cd ~/Developments/factorium-rex; \
        grep -n '@process\\|@stdio\\|stdin' service/service.mbt | head -20; \
        cat service/moon.pkg; \
        cd ../ringmaster; \
        grep -n 'Doctor\\|Exported' -r core/*.mbt cmd/main/main.mbt service/*.mbt | head -40; \
        cat core/core_test.mbt | sed -n 1,140p";
    let taken = Session::default().take(0, &bash(cd_survey), &places, &checkouts);
    assert_eq!(
        taken.read,
        ["factorium-rex", "github.com/sunfmin/ringmaster"]
    );
    assert_eq!(taken.frictions.len(), 2);

    // `cd` into an unregistered repository without a direct shell reader on it
    // (edits hidden in a heredoc script plus build/git commands) still reads
    // only the single registered tool.
    let cd_no_reader = "cd ~/Developments/ringmaster; \
        L=/h/.local/share/tide-cli/moon/lib/core/async; \
        grep -n 'stdin' $L/stdio/pkg.generated.mbti; \
        sed -n 225,285p ~/Developments/factorium-rex/service/service.mbt\n\
        cat > /tmp/rm_core.py <<'E'\nopen('core/core.mbt').read()\nE\n\
        uv run -q python /tmp/rm_core.py; rm /tmp/rm_core.py; \
        git diff --stat 2>/dev/null; . scripts/moon-path; moon check --target native core";
    let taken = Session::default().take(1, &bash(cd_no_reader), &places, &checkouts);
    assert_eq!(taken.read, ["factorium-rex"]);
    assert_eq!(taken.frictions.len(), 1);
    assert_eq!(taken.frictions[0].file, "service/service.mbt");

    // Reading a single registered tool alone via `cd` still counts.
    let single_cmd = "cd ~/Developments/factorium-rex; grep -n 'idle' -r service/*.mbt | head -60";
    let taken = Session::default().take(2, &bash(single_cmd), &places, &checkouts);
    assert_eq!(taken.read, ["factorium-rex"]);
    assert_eq!(taken.frictions.len(), 1);
    assert_eq!(taken.frictions[0].file, "service");
}
