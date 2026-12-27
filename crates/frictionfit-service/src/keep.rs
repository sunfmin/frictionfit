//! Keeping things in the store, each once, its change with it (ADR 0002): a
//! thing not kept before is added and its change appended in the same
//! transaction; one kept already changes nothing and appends nothing.

use std::collections::BTreeMap;

use agent_cli_runtime::Refusal;
use agent_cli_runtime::changes::{Edit, Log};
use agent_cli_runtime::db::Store;
use rusqlite::TransactionBehavior::Immediate;
use rusqlite::{Params, Row, Transaction, params};

use frictionfit_core::kept::{Brief, Derived, Found, Ran, Surveyed, Used, Working, Worktree};
use frictionfit_core::record::{Checkout, Friction};

use crate::failed;

/// The friction whose columns `tool, file, session, at, evidence` begin at
/// `from` in `row`.
pub(crate) fn friction(row: &Row, from: usize) -> rusqlite::Result<Friction> {
    let evidence: String = row.get(from + 4)?;
    let evidence = serde_json::from_str(&evidence)
        .map_err(|error| rusqlite::Error::ToSqlConversionFailure(error.into()))?;
    Ok(Friction {
        tool: row.get(from)?,
        file: row.get(from + 1)?,
        session: row.get(from + 2)?,
        at: row.get(from + 3)?,
        evidence,
    })
}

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
        self.write(
            "INSERT OR IGNORE INTO working (session, tool) VALUES (?1, ?2)",
            [&working.session, &working.tool],
            || Edit::of(Working::KIND, working.id(), None, Some(working)),
        )
    }

    pub fn ran(&mut self, ran: &Ran) -> Result<(), Refusal> {
        self.write(
            "INSERT OR IGNORE INTO ran (session, dir) VALUES (?1, ?2)",
            [&ran.session, &ran.dir],
            || Edit::of(Ran::KIND, ran.id(), None, Some(ran)),
        )
    }

    pub fn used(&mut self, used: &Used) -> Result<(), Refusal> {
        self.write(
            "INSERT OR IGNORE INTO used (session, tool) VALUES (?1, ?2)",
            [&used.session, &used.tool],
            || Edit::of(Used::KIND, used.id(), None, Some(used)),
        )
    }

    pub fn derived(&mut self, derived: &Derived) -> Result<(), Refusal> {
        self.write(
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
        self.write(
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

    /// Makes the missed tools kept of `record` those of `missed`, every one
    /// the record shows now by its line and tool, of each tool among `tools`
    /// (ADR 0010): one it no longer shows is dropped, and one it shows
    /// otherwise rewritten; of one that is no tool now, nothing is known.
    pub fn missed(
        &mut self,
        record: &str,
        missed: &BTreeMap<(i64, String), Friction>,
        tools: &[Checkout],
    ) -> Result<(), Refusal> {
        let kept = {
            let sql = "SELECT line, tool, file, session, at, evidence FROM friction \
                       WHERE record = ?1";
            let mut statement = self.transaction.prepare(sql).map_err(failed)?;
            let rows = statement.query_map([record], |row| {
                Ok(Found {
                    record: record.to_owned(),
                    line: row.get(0)?,
                    friction: friction(row, 1)?,
                })
            });
            let rows = rows.map_err(failed)?.collect::<Result<Vec<_>, _>>();
            rows.map_err(failed)?
        };
        for found in kept {
            let (line, tool, file) = (found.line, &found.friction.tool, &found.friction.file);
            if !found.friction.missed() || !tools.iter().any(|one| one.program && one.name == *tool)
            {
                continue;
            }
            let now = missed.get(&(line, tool.clone()));
            if now == Some(&found.friction) {
                continue;
            }
            self.write(
                "DELETE FROM friction \
                 WHERE record = ?1 AND line = ?2 AND tool = ?3 AND file = ?4",
                params![record, line, tool, file],
                || Edit::of(Found::KIND, found.id(), Some(&found), None),
            )?;
            if let Some(friction) = now {
                self.found(&Found {
                    record: record.to_owned(),
                    line,
                    friction: friction.clone(),
                })?;
            }
        }
        Ok(())
    }

    pub fn surveyed(&mut self, surveyed: &Surveyed) -> Result<(), Refusal> {
        self.write(
            "INSERT OR IGNORE INTO surveyed (record, line, checkout) VALUES (?1, ?2, ?3)",
            params![surveyed.record, surveyed.line, surveyed.checkout],
            || Edit::of(Surveyed::KIND, surveyed.id(), None, Some(surveyed)),
        )
    }

    pub fn worktree(&mut self, tree: &Worktree) -> Result<(), Refusal> {
        self.write(
            "INSERT OR IGNORE INTO worktree (path, landed) VALUES (?1, ?2)",
            params![tree.path, tree.landed],
            || {
                Edit::of(
                    Worktree::KIND,
                    format!("{}:{}", tree.path, tree.landed),
                    None,
                    Some(tree),
                )
            },
        )
    }

    pub fn brief(&mut self, brief: &Brief) -> Result<(), Refusal> {
        self.write(
            "INSERT OR IGNORE INTO brief (session, record, line) VALUES (?1, ?2, ?3)",
            params![brief.session, brief.record, brief.line],
            || Edit::of(Brief::KIND, &brief.session, None, Some(brief)),
        )
    }

    /// Runs `write`, which adds or drops one row or, nothing to change,
    /// none: `edit` is the change of the one it wrote.
    fn write(
        &mut self,
        write: &str,
        row: impl Params,
        edit: impl FnOnce() -> Result<Edit, Refusal>,
    ) -> Result<(), Refusal> {
        if self.transaction.execute(write, row).map_err(failed)? > 0 {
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
