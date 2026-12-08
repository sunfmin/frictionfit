//! `next --all`: files each tool's new frictions as one friction report on
//! its checkout, or comments them on its open one, whatever files they read
//! (ADR 0001, Filing). Which frictions went into which report is kept, so
//! none is filed twice; which tools have reports is read from the issues.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::{Edit, Log};
use agent_cli_runtime::db::Store;

use frictionfit_core::kept::Reported;
use frictionfit_core::record::Friction;
use frictionfit_core::report::{self, Act, Report};
use frictionfit_core::{Answer, BINARY, Commented, Filed, Finding, Read, STEPS};

use crate::counts::{Kept, Which, counted};
use crate::factorium::Host;
use crate::scan::scan;
use crate::{Process, factorium, failed, finding};

/// `next --all`: scans as `doctor` does, then files or comments each tool's
/// new frictions, keeping which went where; with `dry_run`, the same plan,
/// filing, commenting and keeping nothing. What stops a tool is a finding;
/// the other tools go on.
pub(crate) fn next(process: &Process, dry_run: bool) -> Answer {
    let mut findings = Vec::new();
    let mut read = Read::default();
    let mut filed = Vec::new();
    let mut commented = Vec::new();
    match Store::open(BINARY, process.db.as_deref(), STEPS) {
        Ok(mut store) => {
            let host = match factorium::host(&mut findings) {
                Ok(host) => host,
                // Not knowing the tools, or which frictions count, it has nothing
                // to file: refused, so a run that files nothing is not read
                // as done.
                Err(why) => return factorium::refused(why),
            };
            // A scan cut short may not know yet where each session ran: what
            // counts is filed by the next run.
            let done = scan(&mut store, &host, None, &mut findings, &mut read).and_then(|()| {
                Plan {
                    store: &mut store,
                    host: &host,
                    dry_run,
                    findings: &mut findings,
                    filed: &mut filed,
                    commented: &mut commented,
                }
                .run()
            });
            if let Err(refusal) = done {
                findings.push(finding(&refusal));
            }
        }
        Err(refusal) => findings.push(finding(&refusal)),
    }
    Answer::Next {
        by: format!("{BINARY} {}", process.version),
        tasks: [],
        findings,
        read,
        filed,
        commented,
    }
}

/// One run's filing: where it keeps what it did, and what it answers.
struct Plan<'a> {
    store: &'a mut Store,
    host: &'a Host,
    dry_run: bool,
    findings: &'a mut Vec<Finding>,
    filed: &'a mut Vec<Filed>,
    commented: &'a mut Vec<Commented>,
}

impl Plan<'_> {
    /// Each tool's new frictions, filed or commented.
    fn run(&mut self) -> Result<(), Refusal> {
        let (news, _) = counted(self.store, self.host, Which::Unreported, self.findings)?;
        for news in news.chunk_by(|one, next| one.friction.tool == next.friction.tool) {
            let tool = &news[0].friction.tool;
            let reports = match factorium::reports(tool) {
                Ok(reports) => reports,
                Err(why) => {
                    self.findings.push(factorium::finding(why));
                    continue;
                }
            };
            self.tool(tool, news, &reports)?;
        }
        Ok(())
    }

    /// Files or comments one tool's new frictions, `news`, whatever files
    /// they read, and keeps them as reported in the issue that holds them,
    /// each kept for the first time appending its change in that
    /// transaction.
    fn tool(&mut self, tool: &str, news: &[Kept], reports: &[Report]) -> Result<(), Refusal> {
        let frictions: Vec<&Friction> = news.iter().map(|new| &new.friction).collect();
        let files = report::files(&frictions);
        let keys: Vec<String> = files.iter().map(|file| report::key(tool, file)).collect();
        let count = frictions.len() as u64;
        let dry = self.dry_run;
        // The issue that now holds them: none in a dry run.
        let held = match report::act(reports) {
            Act::Comment { issue } => {
                let done = dry
                    || factorium::comment(tool, issue, &report::comment(tool, &frictions))
                        .map_err(|why| self.findings.push(factorium::finding(why)))
                        .is_ok();
                if !done {
                    return Ok(());
                }
                self.commented.push(Commented {
                    tool: tool.to_owned(),
                    keys,
                    issue,
                    frictions: count,
                });
                (!dry).then_some(issue)
            }
            Act::File { before } => {
                let issue = if dry {
                    None
                } else {
                    let body = report::body(tool, &frictions, before);
                    match factorium::file(tool, &report::title(tool, files.len()), &body) {
                        Ok(number) => Some(number),
                        Err(why) => {
                            self.findings.push(factorium::finding(why));
                            return Ok(());
                        }
                    }
                };
                self.filed.push(Filed {
                    tool: tool.to_owned(),
                    keys,
                    frictions: count,
                    before,
                    issue,
                });
                issue
            }
        };
        let Some(issue) = held else {
            return Ok(());
        };
        let mut transaction = self.store.connection().transaction().map_err(failed)?;
        let mut edits = Vec::new();
        for new in news {
            let added = transaction
                .execute(
                    "INSERT OR IGNORE INTO reported (record, line, tool, file, issue) \
                     VALUES (?1, ?2, ?3, ?4, ?5)",
                    rusqlite::params![new.record, new.line, tool, new.friction.file, issue as i64],
                )
                .map_err(failed)?;
            if added > 0 {
                let reported = Reported {
                    record: new.record.clone(),
                    line: new.line,
                    tool: tool.to_owned(),
                    file: new.friction.file.clone(),
                    issue,
                };
                edits.push(Edit::of(
                    Reported::KIND,
                    reported.id(),
                    None,
                    Some(&reported),
                )?);
            }
        }
        if !edits.is_empty() {
            transaction.append(&edits)?;
        }
        transaction.commit().map_err(failed)
    }
}
