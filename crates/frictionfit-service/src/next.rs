//! A director can preview the same tasks repeatedly. The scan advances,
//! but nothing marks a report as filed or starts a worker.

use agent_cli_runtime::db::Store;

use frictionfit_core::report::{Kind, Task};
use frictionfit_core::{Answer, BINARY, Fault, Read, Refusal, STEPS};

use crate::counts::{Which, by_tool, counted};
use crate::host::Host;
use crate::scan::scan;
use crate::{Process, finding, home};

pub(crate) fn next(process: &Process) -> Answer {
    let mut findings = Vec::new();
    let mut read = Read::default();
    let mut tasks = Vec::new();
    match Store::open(BINARY, process.db.as_deref(), STEPS) {
        Ok(mut store) => {
            let host = match Host::discover(process.root.as_deref(), &mut findings) {
                Ok(host) => host,
                Err(why) => {
                    return Answer::refused(vec![Fault {
                        code: Refusal::Checkouts,
                        message: why.finding,
                        fix: why.fix,
                    }]);
                }
            };
            // A scan cut short may not know yet where each session ran: what
            // counts waits until the next run.
            let done = scan(&mut store, &host, home(), None, &mut findings, &mut read)
                .and_then(|()| counted(&mut store, &host, Which::Unreported, &mut findings));
            match done {
                Ok((news, _)) => {
                    for (tool, news) in by_tool(&news) {
                        for kind in [Kind::Read, Kind::Missed] {
                            let group: Vec<_> = news
                                .iter()
                                .map(|new| &new.friction)
                                .filter(|friction| Kind::of(friction) == kind)
                                .collect();
                            if !group.is_empty() {
                                let dir = host.clones[tool].to_string_lossy().into_owned();
                                tasks.push(Task::new(tool, dir, tasks.len() + 1, &group));
                            }
                        }
                    }
                }
                Err(refusal) => findings.push(finding(&refusal)),
            }
        }
        Err(refusal) => findings.push(finding(&refusal)),
    }
    Answer::Next {
        by: format!("{BINARY} {}", process.version),
        tasks,
        findings,
        read,
    }
}
