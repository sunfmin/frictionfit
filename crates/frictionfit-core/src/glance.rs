//! A glance: a session studying another program looks whether a tool's
//! checkout, named after that program, is its source. No help of the tool
//! could spare it, so it is no friction (ADR 0009).

use crate::shell::reads;

/// The programs the shell command `shown`, a read of `tool` as its evidence
/// shows it, asks the help of whose name is a part of `tool`'s, between its
/// hyphens (`rex`, of factorium-rex): those the session may be studying.
pub fn namesakes(shown: &str, tool: &str) -> Vec<String> {
    let mut names = Vec::new();
    for help in reads(shown, "/", "/").helps {
        if help.name != tool && tool.split('-').any(|part| part == help.name) {
            names.push(help.name);
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_namesake_is_a_program_whose_help_is_asked_and_whose_name_is_a_whole_part() {
        let none = Vec::<String>::new();
        assert_eq!(namesakes("rex --help; ls ~/x", "factorium-rex"), ["rex"]);
        assert_eq!(namesakes("rex --version; ls ~/x", "factorium-rex"), none);
        assert_eq!(namesakes("rex --help", "factorium-rexes"), none);
        assert_eq!(namesakes("rex --help", "rex"), none);
    }
}
