//! Only compiled for the project CLI and uploader. SQL projections are
//! connection-local and names are shared by each before/after observation.
use crate::domain::protocol::{self, State};
use crate::domain::sql::{self, Plan, Value};
pub use crate::domain::transaction::Change;
use crate::domain::transaction::{self, Scope};
use rusqlite::{
    Transaction, params_from_iter,
    types::{ToSqlOutput, ValueRef},
};

// No field reordering or coercion at the connection boundary.
pub fn params(values: Vec<Value<'_>>) -> impl rusqlite::Params {
    params_from_iter(values.into_iter().map(|value| {
        ToSqlOutput::Borrowed(match value {
            Value::Int(n) => ValueRef::Integer(n),
            Value::Text(s) => ValueRef::Text(s.as_bytes()),
            Value::Null => ValueRef::Null,
        })
    }))
}

// Compare and swap inside the very transaction that owns the permit.
// After a remote submission the receipt belongs to the sealed account even
// if a local binding subsequently changes.
pub fn advance(
    tx: &Transaction<'_>,
    attempt: &str,
    prior: i64,
    next: i64,
    bv: Option<&str>,
    aid: Option<&str>,
) -> rusqlite::Result<()> {
    use crate::domain::delivery;
    let q = delivery::read(attempt);
    let row = tx.query_one(q.sql, params(q.args), |r| {
        Ok(delivery::Checkpoint {
            stage: r.get("stage")?,
            spent: r.get("consumed")?,
            active: r.get("active")?,
            posted: r.get("posted")?,
            bound: r.get("bound")?,
        })
    })?;
    if !delivery::checkpoint(row, prior, next, bv, aid) {
        return Err(rusqlite::Error::InvalidQuery);
    }
    let plan = delivery::write(attempt, prior, next, bv, aid);
    let n = tx.execute(plan.sql, params(plan.args))?;
    let q = delivery::readback(attempt, bv, aid);
    let confirmed = tx.query_one(q.sql, params(q.args), |r| {
        Ok(delivery::confirmed(
            n,
            r.get("stage")?,
            next,
            r.get("same_bv")?,
            r.get("same_aid")?,
        ))
    })?;
    if !confirmed {
        return Err(rusqlite::Error::StatementChangedRows(n));
    }
    Ok(())
}

pub struct Snapshot<'t, 'db> {
    tx: &'t Transaction<'db>,
    key: Scope<'t>,
    pub state: State,
}
pub fn read<'t, 'db>(
    tx: &'t Transaction<'db>,
    member: i64,
    live: &'t str,
    version: &'t str,
) -> rusqlite::Result<Snapshot<'t, 'db>> {
    let key = Scope {
        member,
        live,
        version,
    };
    Ok(Snapshot {
        tx,
        key,
        state: observe(tx, key)?,
    })
}
pub(crate) fn observe(tx: &rusqlite::Connection, key: Scope<'_>) -> rusqlite::Result<State> {
    let q = sql::bind(transaction::select(key));
    let [progress, outcome, spent, posted] = sql::columns();
    tx.query_one(q.sql, params(q.args), |r| {
        let phase: String = r.get(progress)?;
        let attempt: Option<String> = r.get(outcome)?;
        protocol::read(&phase, attempt.as_deref(), r.get(spent)?, r.get(posted)?)
            .ok_or(rusqlite::Error::InvalidQuery)
    })
}

impl Snapshot<'_, '_> {
    pub fn scope(&self) -> Scope<'_> {
        self.key
    }
    pub fn execute(&self, plan: Plan<'_>) -> rusqlite::Result<usize> {
        self.tx.execute(plan.sql, params(plan.args))
    }
    pub fn apply(self, want: State, change: Change<'_>) -> rusqlite::Result<()> {
        let q = transaction::update(self.scope(), self.state, want, change)
            .ok_or(rusqlite::Error::InvalidQuery)?;
        let rows = self.execute(sql::bind(q))?;
        if !transaction::confirmed(rows, observe(self.tx, self.key)?, want) {
            return Err(rusqlite::Error::StatementChangedRows(rows));
        }
        Ok(())
    }
}
