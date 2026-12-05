//! What a served call answers with: the exit code and HTTP status the
//! runtime reads off an answer through `Outcome`, each the one its kind of
//! answer decides.

use agent_cli_runtime::Outcome;
use frictionfit_core::{Answer, Fault, Refusal};

fn refused(codes: &[Refusal]) -> Answer {
    let faults = codes
        .iter()
        .map(|&code| Fault {
            code,
            message: String::from("m"),
            fix: String::from("f"),
        })
        .collect();
    Answer::Refused {
        error: String::from("e"),
        faults,
    }
}

fn outcome(answer: &Answer) -> (u8, u16) {
    (Outcome::exit_code(answer), answer.http_status())
}

#[test]
fn an_answer_exits_zero_with_200() {
    let answer = Answer::Entry { id: 1, text: None };
    assert_eq!(outcome(&answer), (0, 200));
}

#[test]
fn a_refusal_exits_and_answers_as_its_first_fault() {
    assert_eq!(outcome(&refused(&[Refusal::Usage])), (2, 400));
    assert_eq!(outcome(&refused(&[Refusal::IdTaken])), (1, 400));
    assert_eq!(
        outcome(&refused(&[Refusal::Usage, Refusal::IdTaken])),
        (2, 400)
    );
}

#[test]
fn a_refusal_without_faults_exits_one_with_500() {
    assert_eq!(outcome(&refused(&[])), (1, 500));
}

#[test]
fn a_runtime_refusal_answers_with_its_own_status() {
    let not_ready = Answer::from(agent_cli_runtime::Refusal::NotReady {
        message: String::from("draining"),
    });
    assert_eq!(outcome(&not_ready), (1, 503));
    let no_credential = Answer::from(agent_cli_runtime::Refusal::NoCredential);
    assert_eq!(outcome(&no_credential), (1, 401));
}
