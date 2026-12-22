//! Work columns, manual sources and the cut ledger share one transaction.
#[cfg(verus_keep_ghost)]
use super::schema;
use super::{boundary::READ_VERSION, readable_schema};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const HAS_STATUS: &str =
    "SELECT count(*) FROM pragma_table_info('recordings') WHERE name='edit_status'";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const HAS_HASH: &str =
    "SELECT EXISTS(SELECT 1 FROM pragma_table_info('recordings') WHERE name='file_hash')";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const ADD_STATUS: &str =
    "ALTER TABLE recordings ADD COLUMN edit_status TEXT NOT NULL DEFAULT 'pending'
 CHECK(edit_status IN ('pending','review','editing','done','skipped','failed'));
 ALTER TABLE recordings ADD COLUMN edited_at TEXT;
 ALTER TABLE recordings ADD COLUMN output_dir TEXT;
 CREATE INDEX member_work ON recordings(member_id,edit_status);";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const KEEP_HASH: &str =
    "CREATE TABLE IF NOT EXISTS legacy_recording_identity(live_id TEXT PRIMARY KEY,file_hash TEXT,size_bytes INTEGER,mtime_ns INTEGER);
            INSERT INTO legacy_recording_identity SELECT live_id,file_hash,size_bytes,mtime_ns FROM recordings;
            DROP INDEX IF EXISTS recording_hash;
            ALTER TABLE recordings DROP COLUMN file_hash;
            ALTER TABLE recordings DROP COLUMN size_bytes;
            ALTER TABLE recordings DROP COLUMN mtime_ns;";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MANUAL: &str = "CREATE TABLE IF NOT EXISTS manual_sources(
        live_id TEXT PRIMARY KEY REFERENCES recordings(live_id), filename TEXT NOT NULL
    );";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const SET_VERSION: &str = "PRAGMA user_version=2";

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Step {
    Sql(&'static str),
    Ledger,
}
use Step::*;

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn checked<T,E,Q:Fn(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Step)->Result<(),E>>(
        tx:&T,query:&str,when:bool,sql:&'static str,probe:Q,run:X,out:Result<(),E>)->bool {
        exists|r:Result<bool,E>| #[trigger] probe.ensures((tx,query,0usize),r) &&
            match r {
                Err(e)=>out==Err(e),
                Ok(found)=>if found==when {run.ensures((tx,Sql(sql)),out)} else {out==Ok(())},
            }
    }

    #[verifier::prophetic]
    pub open spec fn installed<T,E,X:Fn(&T,Step)->Result<(),E>>(
        tx:&T,version:i64,run:X,out:Result<(),E>)->bool {
        exists|manual:Result<(),E>| #[trigger] run.ensures((tx,Sql(MANUAL)),manual) &&
            match manual {
                Err(e)=>out==Err(e),
                Ok(())=>exists|ledger:Result<(),E>| #[trigger] run.ensures((tx,Ledger),ledger) &&
                    match ledger {
                        Err(e)=>out==Err(e),
                        Ok(())=>if version==2 {out==Ok(())}
                            else {run.ensures((tx,Sql(SET_VERSION)),out)},
                    }
            }
    }

    #[verifier::prophetic]
    pub open spec fn prepared<T,E,Q:Fn(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Step)->Result<(),E>>(
        tx:&T,version:i64,probe:Q,run:X,out:Result<(),E>)->bool {
        exists|edit:Result<(),E>| #[trigger] checked(tx,HAS_STATUS,false,ADD_STATUS,probe,run,edit) &&
            match edit {
                Err(e)=>out==Err(e),
                Ok(())=>exists|hash:Result<(),E>| #[trigger] checked(tx,HAS_HASH,true,KEEP_HASH,probe,run,hash) &&
                    match hash {
                        Err(e)=>out==Err(e),
                        Ok(())=>installed(tx,version,run,out),
                    }
            }
    }

    #[verifier::prophetic]
    pub open spec fn updated<T,E,V:FnOnce(&T,&str,usize)->Result<i64,E>,B:FnOnce()->E,
        Q:Fn(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Step)->Result<(),E>>(
        tx:&T,read:V,unsupported:B,probe:Q,run:X,out:Result<(),E>)->bool {
        exists|r:Result<i64,E>| #[trigger] read.ensures((tx,READ_VERSION,0usize),r) &&
            match r {
                Err(e)=>out==Err(e),
                Ok(v)=>if 0<=v<=2 {prepared(tx,v,probe,run,out)}
                    else {out.is_err() && unsupported.ensures((),out.unwrap_err())},
            }
    }

    #[verifier::prophetic]
    pub open spec fn finished<T,E,V:FnOnce(&T,&str,usize)->Result<i64,E>,B:FnOnce()->E,
        Q:Fn(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Step)->Result<(),E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,read:V,unsupported:B,probe:Q,run:X,commit:C,out:Result<(),E>)->bool {
        exists|setup:Result<(),E>| #[trigger] updated(&tx,read,unsupported,probe,run,setup) &&
            match setup {
                Err(e)=>out==Err(e),
                Ok(())=>commit.ensures((tx,),out),
            }
    }

    // Only the observations up to the borrowed ledger call. No premise
    // about copying old identities, the result of the ledger or commit.
    #[verifier::prophetic]
    pub open spec fn fresh<T,E,V:FnOnce(&T,&str,usize)->Result<i64,E>,
        Q:Fn(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Step)->Result<(),E>>(
        tx:&T,read:V,probe:Q,run:X)->bool {
        &&& forall|r:Result<i64,E>| #[trigger] read.ensures((tx,READ_VERSION,0usize),r) ==> r==Ok(0)
        &&& forall|r:Result<bool,E>| #[trigger] probe.ensures((tx,HAS_STATUS,0usize),r) ==> r==Ok(false)
        &&& forall|r:Result<(),E>| #[trigger] run.ensures((tx,Sql(ADD_STATUS)),r) ==> r==Ok(())
        &&& forall|r:Result<bool,E>| #[trigger] probe.ensures((tx,HAS_HASH,0usize),r) ==> r==Ok(false)
        &&& forall|r:Result<(),E>| #[trigger] run.ensures((tx,Sql(MANUAL)),r) ==> r==Ok(())
    }

    #[verifier::prophetic]
    pub open spec fn through_manual<T,E,V:FnOnce(&T,&str,usize)->Result<i64,E>,
        Q:Fn(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Step)->Result<(),E>>(
        tx:&T,read:V,probe:Q,run:X)->bool {
        &&& read.ensures((tx,READ_VERSION,0usize),Ok(0))
        &&& probe.ensures((tx,HAS_STATUS,0usize),Ok(false))
        &&& run.ensures((tx,Sql(ADD_STATUS)),Ok(()))
        &&& probe.ensures((tx,HAS_HASH,0usize),Ok(false))
        &&& run.ensures((tx,Sql(MANUAL)),Ok(()))
    }

    pub proof fn first_update<T,E,V:FnOnce(&T,&str,usize)->Result<i64,E>,B:FnOnce()->E,
        Q:Fn(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Step)->Result<(),E>>(
        tx:&T,read:V,unsupported:B,probe:Q,run:X,setup:Result<(),E>)
        requires updated(tx,read,unsupported,probe,run,setup),fresh(tx,read,probe,run)
        ensures through_manual(tx,read,probe,run),
            (exists|ledger:Result<(),E>| #[trigger] run.ensures((tx,Ledger),ledger) &&
                match ledger {
                    Err(e)=>setup==Err(e),
                    Ok(())=>run.ensures((tx,Sql(SET_VERSION)),setup),
                })
    {
        assert(prepared(tx,0,probe,run,setup));
        assert(checked(tx,HAS_STATUS,false,ADD_STATUS,probe,run,Ok(())));
        assert(checked(tx,HAS_HASH,true,KEEP_HASH,probe,run,Ok(())));
        assert(installed(tx,0,run,setup));
    }

    // Expand both error exits before commit. A failed stamp must not be
    // mistaken for a successful migration of the cut ledger.
    pub proof fn first_finish<T,E,V:FnOnce(&T,&str,usize)->Result<i64,E>,B:FnOnce()->E,
        Q:Fn(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Step)->Result<(),E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,read:V,unsupported:B,probe:Q,run:X,commit:C,out:Result<(),E>,
        ledger:Result<(),E>,stamp:Result<(),E>)
        requires finished(tx,read,unsupported,probe,run,commit,out),fresh(&tx,read,probe,run),
            forall|r:Result<(),E>| #[trigger] run.ensures((&tx,Ledger),r) ==> r==ledger,
            ledger.is_ok() ==> (forall|r:Result<(),E>|
                #[trigger] run.ensures((&tx,Sql(SET_VERSION)),r) ==> r==stamp)
        ensures through_manual(&tx,read,probe,run),run.ensures((&tx,Ledger),ledger),
            ledger.is_ok() ==> run.ensures((&tx,Sql(SET_VERSION)),stamp),
            if ledger.is_err() {out==ledger}
            else if stamp.is_err() {out==stamp}
            else {commit.ensures((tx,),out)}
    {
        let setup=choose|r:Result<(),E>| #[trigger] updated(&tx,read,unsupported,probe,run,r) &&
            match r {
                Err(e)=>out==Err(e),
                Ok(())=>commit.ensures((tx,),out),
            };
        first_update(&tx,read,unsupported,probe,run,setup);
        if let Err(e)=ledger {assert(setup==Err(e));}
        else {assert(run.ensures((&tx,Sql(SET_VERSION)),setup));}
    }

    // The live adapter dereferences this transaction to its connection.
    // route(false) supplies applied, not an unconditional ledger success.
    pub proof fn first_transaction<D,T,E,V:FnOnce(&T,&str,usize)->Result<i64,E>,B:FnOnce()->E,
        Q:Fn(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Step)->Result<(),E>,C:FnOnce(T)->Result<(),E>,
        P:FnOnce(&D,&str,usize)->Result<bool,E>,L:Fn(&D,schema::Task)->Result<(),E>>(
        db:&D,tx:T,read:V,unsupported:B,probe:Q,run:X,commit:C,out:Result<(),E>,index:P,exec:L)
        requires finished(tx,read,unsupported,probe,run,commit,out),fresh(&tx,read,probe,run),
            forall|r:Result<(),E>| #[trigger] run.ensures((&tx,Ledger),r) ==>
                schema::applied(db,index,exec,r),
            forall|p:Result<bool,E>| #[trigger] index.ensures((db,
                "SELECT EXISTS(SELECT 1 FROM pragma_index_list('submission_attempts') WHERE origin='u')",0usize),p)
                ==> p==Ok(false),
            forall|r:Result<(),E>| #[trigger] exec.ensures((db,schema::Task::Sql(schema::LEDGER)),r) ==> r==Ok(()),
            forall|r:Result<(),E>| #[trigger] exec.ensures((db,schema::Task::Sql(schema::WATCH)),r) ==> r==Ok(()),
            forall|r:Result<(),E>| #[trigger] exec.ensures((db,schema::Task::Sql(schema::PROGRESS)),r) ==> r==Ok(()),
            forall|r:Result<(),E>| #[trigger] run.ensures((&tx,Sql(SET_VERSION)),r) ==> r==Ok(())
        ensures through_manual(&tx,read,probe,run),run.ensures((&tx,Ledger),Ok(())),
            exec.ensures((db,schema::Task::Sql(schema::LEDGER)),Ok(())),
            exec.ensures((db,schema::Task::Sql(schema::WATCH)),Ok(())),
            exec.ensures((db,schema::Task::Sql(schema::PROGRESS)),Ok(())),
            run.ensures((&tx,Sql(SET_VERSION)),Ok(())),commit.ensures((tx,),out)
    {
        assert forall|r:Result<(),E>| #[trigger] run.ensures((&tx,Ledger),r) implies r==Ok(()) by {
            schema::borrowed_first(db,index,exec,r);
        }
        first_finish(tx,read,unsupported,probe,run,commit,out,Ok(()),Ok(()));
        schema::borrowed_first(db,index,exec,Ok(()));
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    probe.requires((tx,query,0usize)),run.requires((tx,Sql(sql))),
    ensures checked(tx,query,when,sql,*probe,*run,out)))]
fn column<T, E, Q, X>(
    tx: &T,
    query: &str,
    when: bool,
    sql: &'static str,
    probe: &Q,
    run: &X,
) -> Result<(), E>
where
    Q: Fn(&T, &str, usize) -> Result<bool, E>,
    X: Fn(&T, Step) -> Result<(), E>,
{
    let observed = probe(tx, query, 0);
    #[cfg(verus_keep_ghost)]
    proof! {assert(probe.ensures((tx,query,0usize),observed));}
    if observed? == when {
        run(tx, Sql(sql))
    } else {
        Ok(())
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|step:Step| #[trigger] run.requires((tx,step)),
    ensures installed(tx,version,*run,out)))]
fn install<T, E, X: Fn(&T, Step) -> Result<(), E>>(tx: &T, version: i64, run: &X) -> Result<(), E> {
    let manual = run(tx, Sql(MANUAL));
    #[cfg(verus_keep_ghost)]
    proof! {assert(run.ensures((tx,Sql(MANUAL)),manual));}
    manual?;
    let ledger = run(tx, Ledger);
    #[cfg(verus_keep_ghost)]
    proof! {assert(run.ensures((tx,Ledger),ledger));}
    ledger?;
    if version != 2 {
        run(tx, Sql(SET_VERSION))
    } else {
        Ok(())
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    read.requires((tx,READ_VERSION,0usize)),unsupported.requires(()),
    forall|s:&str| #[trigger] probe.requires((tx,s,0usize)),
    forall|step:Step| #[trigger] run.requires((tx,step)),
    ensures updated(tx,read,unsupported,probe,run,out)))]
fn update<T, E, V, B, Q, X>(tx: &T, read: V, unsupported: B, probe: Q, run: X) -> Result<(), E>
where
    V: FnOnce(&T, &str, usize) -> Result<i64, E>,
    B: FnOnce() -> E,
    Q: Fn(&T, &str, usize) -> Result<bool, E>,
    X: Fn(&T, Step) -> Result<(), E>,
{
    let observed = read(tx, READ_VERSION, 0);
    #[cfg(verus_keep_ghost)]
    proof! {assert(read.ensures((tx,READ_VERSION,0usize),observed));}
    let version = observed?;
    if !readable_schema(version) {
        return Err(unsupported());
    }
    let status = column(tx, HAS_STATUS, false, ADD_STATUS, &probe, &run);
    #[cfg(verus_keep_ghost)]
    proof! {assert(checked(tx,HAS_STATUS,false,ADD_STATUS,probe,run,status));}
    status?;
    let hash = column(tx, HAS_HASH, true, KEEP_HASH, &probe, &run);
    #[cfg(verus_keep_ghost)]
    proof! {assert(checked(tx,HAS_HASH,true,KEEP_HASH,probe,run,hash));}
    hash?;
    install(tx, version, &run)
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    begin.requires((db,)),unsupported.requires(()),
    forall|t:&T| #[trigger] read.requires((t,READ_VERSION,0usize)),
    forall|t:&T,s:&str| #[trigger] probe.requires((t,s,0usize)),
    forall|t:&T,step:Step| #[trigger] run.requires((t,step)),
    forall|t:T| #[trigger] commit.requires((t,)),
    ensures (exists|opened:Result<T,E>| #[trigger] begin.ensures((db,),opened) &&
        match opened {
            Err(e)=>out==Err(e),
            Ok(tx)=>finished(tx,read,unsupported,probe,run,commit,out),
        })))]
pub fn migrate<'a, D, T, E, A, V, B, Q, X, C>(
    db: &'a D,
    begin: A,
    read: V,
    unsupported: B,
    probe: Q,
    run: X,
    commit: C,
) -> Result<(), E>
where
    A: FnOnce(&'a D) -> Result<T, E>,
    V: FnOnce(&T, &str, usize) -> Result<i64, E>,
    B: FnOnce() -> E,
    Q: Fn(&T, &str, usize) -> Result<bool, E>,
    X: Fn(&T, Step) -> Result<(), E>,
    C: FnOnce(T) -> Result<(), E>,
{
    let opened = begin(db);
    #[cfg(verus_keep_ghost)]
    proof! {assert(begin.ensures((db,),opened));}
    let tx = opened?;
    let setup = update(&tx, read, unsupported, probe, run);
    #[cfg(verus_keep_ghost)]
    proof! {assert(updated(&tx,read,unsupported,probe,run,setup));}
    setup?;
    commit(tx)
}
