//! Keeping things in the store, each once, its change with it (ADR 0002): a
//! thing not kept before is added and its change appended in the same
//! transaction; one kept already changes nothing and appends nothing.

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::{Edit, Log};
use agent_cli_runtime::db::Store;
use rusqlite::TransactionBehavior::Immediate;
use rusqlite::{Params, Transaction, params};

use frictionfit_core::kept::{Derived, Found, Ran, Reported, Surveyed, Working};

use crate::failed;

/// One transaction's things, kept once `commit` answers.
pub(crate) struct Keeping<'a> {
    /// For what is no thing a follower acts on: how far a scan read.
    pub transaction: Transaction<'a>,
    edits: Vec<Edit>,
}

impl Keeping<'_> {
    pub fn begin(store: &mut Store) -> Result<Keeping<'_>, Refusal> {
        let connection = store.connection();
        let transaction = connection.transaction_with_behavior(Immediate);
        Ok(Keeping {
            transaction: transaction.map_err(failed)?,
            edits: Vec::new(),
        })
    }

    pub fn working(&mut self, working: &Working) -> Result<(), Refusal> {
        self.add(
            "INSERT OR IGNORE INTO working (session, tool) VALUES (?1, ?2)",
            [&working.session, &working.tool],
            || Edit::of(Working::KIND, working.id(), None, Some(working)),
        )
    }

    pub fn ran(&mut self, ran: &Ran) -> Result<(), Refusal> {
        self.add(
            "INSERT OR IGNORE INTO ran (session, dir) VALUES (?1, ?2)",
            [&ran.session, &ran.dir],
            || Edit::of(Ran::KIND, ran.id(), None, Some(ran)),
        )
    }

    pub fn derived(&mut self, derived: &Derived) -> Result<(), Refusal> {
        self.add(
            "INSERT OR IGNORE INTO derived (session, starter) VALUES (?1, ?2)",
            [&derived.session, &derived.starter],
            || Edit::of(Derived::KIND, derived.id(), None, Some(derived)),
        )
    }

    pub fn found(&mut self, found: &Found) -> Result<(), Refusal> {
        let (record, line, friction) = (&found.record, found.line, &found.friction);
        let evidence =
            serde_json::to_string(&friction.evidence).expect("Evidence serializes as JSON");
        let (tool, file) = (&friction.tool, &friction.file);
        self.add(
            "INSERT OR IGNORE INTO friction (record, line, tool, file, session, at, evidence) \
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
            params![
                record,
                line,
                tool,
                file,
                friction.session,
                friction.at,
                evidence
            ],
            || Edit::of(Found::KIND, found.id(), None, Some(found)),
        )
    }

    pub fn surveyed(&mut self, surveyed: &Surveyed) -> Result<(), Refusal> {
        self.add(
            "INSERT OR IGNORE INTO surveyed (record, line, checkout) VALUES (?1, ?2, ?3)",
            params![surveyed.record, surveyed.line, surveyed.checkout],
            || Edit::of(Surveyed::KIND, surveyed.id(), None, Some(surveyed)),
        )
    }

    pub fn reported(&mut self, reported: &Reported) -> Result<(), Refusal> {
        let (record, line, issue) = (&reported.record, reported.line, reported.issue as i64);
        self.add(
            "INSERT OR IGNORE INTO reported (record, line, tool, file, issue) \
             VALUES (?1, ?2, ?3, ?4, ?5)",
            params![record, line, reported.tool, reported.file, issue],
            || Edit::of(Reported::KIND, reported.id(), None, Some(reported)),
        )
    }

    /// Runs `insert`, which adds one row or, kept already, none: `edit` is
    /// the change of the one it added.
    fn add(
        &mut self,
        insert: &str,
        row: impl Params,
        edit: impl FnOnce() -> Result<Edit, Refusal>,
    ) -> Result<(), Refusal> {
        if self.transaction.execute(insert, row).map_err(failed)? > 0 {
            self.edits.push(edit()?);
        }
        Ok(())
    }

    pub fn commit(mut self) -> Result<(), Refusal> {
        if !self.edits.is_empty() {
            self.transaction.append(&self.edits)?;
        }
        self.transaction.commit().map_err(failed)
    }
}
