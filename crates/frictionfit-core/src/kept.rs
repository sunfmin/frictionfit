//! What the store keeps, as a change holds it (`frictionfit changes`):
//! each kind of thing a write appends a change of, its JSON before and
//! after, and its id as the change names it (ADR 0002). How far a scan
//! read each record, the table `scanned`, is no kind: it is the scan's own
//! place, which no change of it tells a follower anything of.

use serde::{Deserialize, Serialize};

use crate::record::Friction;

/// When `init` began frictionfit, the table `started`'s one row.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Began {
    pub at: String,
}

impl Began {
    /// The kind of thing a beginning is, as its changes name it.
    pub const KIND: &'static str = "started";
    /// Its id: the table holds one row, its id 1.
    pub const ID: i64 = 1;
}

/// A friction kept, a row of the table `friction`: the record line it was
/// found on and the friction, its fields beside them, whose evidence's
/// agent's text a change keeps masked.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Found {
    pub record: String,
    pub line: i64,
    #[serde(flatten)]
    pub friction: Friction,
}

impl Found {
    /// The kind of thing a friction is, as its changes name it.
    pub const KIND: &'static str = "friction";

    /// Its id: `<record>:<line>:<tool>:<file>`, the table's key.
    pub fn id(&self) -> String {
        id(
            &self.record,
            self.line,
            &self.friction.tool,
            &self.friction.file,
        )
    }
}

/// A session that ran in a tool's own repository, edited a file in it or
/// committed to it, filed or commented on an issue of it, or registered its checkout, a row
/// of the table `working`: its reads of that tool are no frictions, so
/// doctor counts them no more.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Working {
    pub session: String,
    pub tool: String,
}

impl Working {
    /// The kind of thing a working session is, as its changes name it.
    pub const KIND: &'static str = "working";

    /// Its id: `<session>:<tool>`, the table's key.
    pub fn id(&self) -> String {
        format!("{}:{}", self.session, self.tool)
    }
}

/// A directory a session ran in, by its real path, a row of the table
/// `ran`: while factorium says the control center is that directory or one
/// above it, doctor counts none of the session's frictions; where it says a
/// worker's worktree is, the session is that worker's, and where it says the
/// watch runs, the watch's.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Ran {
    pub session: String,
    pub dir: String,
}

impl Ran {
    /// The kind of thing a directory ran in is, as its changes name it.
    pub const KIND: &'static str = "ran";

    /// Its id: `<session>:<dir>`, the table's key.
    pub fn id(&self) -> String {
        format!("{}:{}", self.session, self.dir)
    }
}

/// A tool a session ran, its help or any command, a row of the table `used`:
/// its reads of that tool, before and after, are no glance (ADR 0009).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Used {
    pub session: String,
    pub tool: String,
}

impl Used {
    /// The kind of thing a tool run is, as its changes name it.
    pub const KIND: &'static str = "used";

    /// Its id: `<session>:<tool>`, the table's key.
    pub fn id(&self) -> String {
        format!("{}:{}", self.session, self.tool)
    }
}

/// A session started from another, its `starter`, as its record names it
/// (`record::derived`), a row of the table `derived`: it counts as its
/// starter's, as a subagent does (ADR 0011).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Derived {
    pub session: String,
    pub starter: String,
}

impl Derived {
    /// The kind of thing a started session is, as its changes name it.
    pub const KIND: &'static str = "derived";

    /// Its id: `<session>:<starter>`, the table's key.
    pub fn id(&self) -> String {
        format!("{}:{}", self.session, self.starter)
    }
}

/// A checkout a record line of frictions read, a row of the table
/// `surveyed`: a line that read several is a survey, so doctor counts none
/// of its frictions (ADR 0006). Only lines that kept a friction and read
/// several checkouts, tools or libraries, have rows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Surveyed {
    pub record: String,
    pub line: i64,
    pub checkout: String,
}

impl Surveyed {
    /// The kind of thing a checkout surveyed is, as its changes name it.
    pub const KIND: &'static str = "surveyed";

    /// Its id: `<record>:<line>:<checkout>`, the table's key.
    pub fn id(&self) -> String {
        format!("{}:{}:{}", self.record, self.line, self.checkout)
    }
}

/// A friction `next --all` filed or commented, a row of the table
/// `reported`: the friction, by its key, and the report it went into.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(not(flux), derive(schemars::JsonSchema))]
pub struct Reported {
    pub record: String,
    pub line: i64,
    pub tool: String,
    pub file: String,
    pub issue: u64,
}

impl Reported {
    /// The kind of thing a friction reported is, as its changes name it.
    pub const KIND: &'static str = "reported";

    /// Its id: the friction's, `<record>:<line>:<tool>:<file>`.
    pub fn id(&self) -> String {
        id(&self.record, self.line, &self.tool, &self.file)
    }
}

/// The id of the friction of `record`'s line `line` that read `tool`'s
/// `file`.
fn id(record: &str, line: i64, tool: &str, file: &str) -> String {
    format!("{record}:{line}:{tool}:{file}")
}
