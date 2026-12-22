//! Ledger migration uses the caller's transaction when one already exists.
//! Keep the SQL files shared with the application, including watch-only use.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const LEDGER: &str = include_str!("../../templates/project/live/src/ledger.sql");
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const WATCH: &str = include_str!("../../templates/project/live/src/watch.sql");
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const PROGRESS: &str = "CREATE TABLE IF NOT EXISTS cut_progress(
        live_id TEXT PRIMARY KEY REFERENCES recordings(live_id),
        member_id INTEGER NOT NULL UNIQUE,
        total INTEGER NOT NULL CHECK(total>0),
        ordinal INTEGER NOT NULL CHECK(ordinal BETWEEN 1 AND total),
        published INTEGER NOT NULL DEFAULT 0,
        phase TEXT NOT NULL CHECK(phase IN ('ready','rendering','review','submitting','posted')),
        version TEXT NOT NULL,
        bvid TEXT,
        CHECK((phase='posted')=(bvid IS NOT NULL))
    );";

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Task {
    Rename,
    Sql(&'static str),
    Restore,
}
use Task::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn plan(old:bool)->Seq<Task> {
        let core=seq![Sql(LEDGER),Sql(WATCH)];
        if old {seq![Rename]+core+seq![Restore,Sql(PROGRESS)]}
        else {core.push(Sql(PROGRESS))}
    }

    #[verifier::prophetic]
    pub open spec fn ran<T,E,X:Fn(&T,Task)->Result<(),E>>(db:&T,exec:X,steps:Seq<Task>,n:int)->bool {
        forall|i:int| 0<=i<n ==> exec.ensures((db,#[trigger] steps[i]),Ok(()))
    }

    #[verifier::prophetic]
    pub open spec fn stopped<T,E,X:Fn(&T,Task)->Result<(),E>>(
        db:&T,exec:X,steps:Seq<Task>,out:Result<(),E>)->bool {
        match out {
            Ok(())=>ran(db,exec,steps,steps.len() as int),
            Err(e)=>exists|i:int| 0<=i<steps.len() && ran(db,exec,steps,i)
                && #[trigger] exec.ensures((db,steps[i]),Err(e)),
        }
    }

    #[verifier::prophetic]
    pub open spec fn applied<T,E,Q:FnOnce(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Task)->Result<(),E>>(
        db:&T,probe:Q,exec:X,out:Result<(),E>)->bool {
        exists|observed:Result<bool,E>| #[trigger] probe.ensures((db,
            "SELECT EXISTS(SELECT 1 FROM pragma_index_list('submission_attempts') WHERE origin='u')",0usize),observed)
            && match observed {
                Err(e)=>out==Err(e),
                Ok(old)=>stopped(db,exec,plan(old),out),
            }
    }

    // Expand the non-upgrade path without assigning a successful result to
    // any of the three scripts. Only the prefix through the failure is used.
    pub proof fn current<T,E,X:Fn(&T,Task)->Result<(),E>>(db:&T,exec:X,out:Result<(),E>)
        requires stopped(db,exec,plan(false),out)
        ensures match out {
            Ok(())=>exec.ensures((db,Sql(LEDGER)),Ok(())) &&
                exec.ensures((db,Sql(WATCH)),Ok(())) && exec.ensures((db,Sql(PROGRESS)),Ok(())),
            Err(e)=>exec.ensures((db,Sql(LEDGER)),Err(e)) ||
                exec.ensures((db,Sql(LEDGER)),Ok(())) && (
                    exec.ensures((db,Sql(WATCH)),Err(e)) ||
                    exec.ensures((db,Sql(WATCH)),Ok(())) && exec.ensures((db,Sql(PROGRESS)),Err(e))),
        }
    {
        let p=plan(false);
        assert(p.len()==3 && p[0]==Sql(LEDGER) && p[1]==Sql(WATCH) && p[2]==Sql(PROGRESS));
        if let Err(e)=out {
            let i=choose|i:int| 0<=i<p.len() && ran(db,exec,p,i)
                && #[trigger] exec.ensures((db,p[i]),Err(e));
            assert(i==0 || i==1 || i==2);
        }
    }

    #[verifier::prophetic]
    pub open spec fn finish<T,E,Q:FnOnce(&T,&str,usize)->Result<bool,E>,
        X:Fn(&T,Task)->Result<(),E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,probe:Q,exec:X,commit:C,out:Result<(),E>)->bool {
        exists|setup:Result<(),E>| #[trigger] applied(&tx,probe,exec,setup)
            && match setup {
                Err(e)=>out==Err(e),
                Ok(())=>commit.ensures((tx,),out),
            }
    }

    // Constraints on observations up to, but not including, commit.
    // An implication about a callback alone is not evidence it was reached.
    #[verifier::prophetic]
    pub open spec fn fresh_setup<'a,D,T,E,B:FnOnce(&'a D)->Result<T,E>,
        Q:FnOnce(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Task)->Result<(),E>>(
        db:&'a D,tx:T,begin:B,probe:Q,exec:X)->bool {
        &&& forall|r:Result<T,E>| #[trigger] begin.ensures((db,),r) ==> r==Ok(tx)
        &&& forall|p:Result<bool,E>| #[trigger] probe.ensures((&tx,
            "SELECT EXISTS(SELECT 1 FROM pragma_index_list('submission_attempts') WHERE origin='u')",0usize),p)
            ==> p==Ok(false)
        &&& forall|r:Result<(),E>| #[trigger] exec.ensures((&tx,Sql(LEDGER)),r) ==> r==Ok(())
        &&& forall|r:Result<(),E>| #[trigger] exec.ensures((&tx,Sql(WATCH)),r) ==> r==Ok(())
        &&& forall|r:Result<(),E>| #[trigger] exec.ensures((&tx,Sql(PROGRESS)),r) ==> r==Ok(())
    }

    #[verifier::prophetic]
    pub open spec fn initialized<'a,D,T,E,B:FnOnce(&'a D)->Result<T,E>,
        Q:FnOnce(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Task)->Result<(),E>>(
        db:&'a D,tx:T,begin:B,probe:Q,exec:X)->bool {
        &&& begin.ensures((db,),Ok(tx))
        &&& probe.ensures((&tx,
            "SELECT EXISTS(SELECT 1 FROM pragma_index_list('submission_attempts') WHERE origin='u')",0usize),Ok(false))
        &&& exec.ensures((&tx,Sql(LEDGER)),Ok(()))
        &&& exec.ensures((&tx,Sql(WATCH)),Ok(()))
        &&& exec.ensures((&tx,Sql(PROGRESS)),Ok(()))
    }

    proof fn before_commit<'a,D,T,E,B:FnOnce(&'a D)->Result<T,E>,
        Q:FnOnce(&T,&str,usize)->Result<bool,E>,X:Fn(&T,Task)->Result<(),E>>(
        db:&'a D,tx:T,begin:B,probe:Q,exec:X,setup:Result<(),E>)
        requires fresh_setup(db,tx,begin,probe,exec),begin.ensures((db,),Ok(tx)),
            applied(&tx,probe,exec,setup)
        ensures setup==Ok(()),initialized(db,tx,begin,probe,exec)
    {
        assert(stopped(&tx,exec,plan(false),setup));
        current(&tx,exec,setup);
        if let Ok(u)=setup {assert(u =~= ());}
    }

    // Conditional on the reading of each reached statement, including a
    // failed commit. Later, unreached statements have no required result.
    pub proof fn first_migration<T,E,Q:FnOnce(&T,&str,usize)->Result<bool,E>,
        X:Fn(&T,Task)->Result<(),E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,probe:Q,exec:X,commit:C,out:Result<(),E>,
        ledger:Result<(),E>,watch:Result<(),E>,progress:Result<(),E>,end:Result<(),E>)
        requires finish(tx,probe,exec,commit,out),
            forall|p:Result<bool,E>| #[trigger] probe.ensures((&tx,
                "SELECT EXISTS(SELECT 1 FROM pragma_index_list('submission_attempts') WHERE origin='u')",0usize),p)
                ==> p==Ok(false),
            forall|r:Result<(),E>| #[trigger] exec.ensures((&tx,Sql(LEDGER)),r) ==> r==ledger,
            ledger.is_ok() ==> (forall|r:Result<(),E>|
                #[trigger] exec.ensures((&tx,Sql(WATCH)),r) ==> r==watch),
            ledger.is_ok() && watch.is_ok() ==> (forall|r:Result<(),E>|
                #[trigger] exec.ensures((&tx,Sql(PROGRESS)),r) ==> r==progress),
            ledger.is_ok() && watch.is_ok() && progress.is_ok() ==> (forall|r:Result<(),E>|
                #[trigger] commit.ensures((tx,),r) ==> r==end)
        ensures out==if ledger.is_err() {ledger}
            else if watch.is_err() {watch}
            else if progress.is_err() {progress}
            else {end}
    {
        let setup=choose|setup:Result<(),E>| #[trigger] applied(&tx,probe,exec,setup)
            && match setup {
                Err(e)=>out==Err(e),
                Ok(())=>commit.ensures((tx,),out),
            };
        assert(stopped(&tx,exec,plan(false),setup));
        current(&tx,exec,setup);
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|t:&T,a:Task| #[trigger] exec.requires((t,a)),
    ensures stopped(db,exec,steps@,out)))]
fn batches<T, E, X: Fn(&T, Task) -> Result<(), E>>(
    db: &T,
    steps: &[Task],
    exec: X,
) -> Result<(), E> {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i<=steps.len(),ran(db,exec,steps@,i as int),
            forall|t:&T,a:Task| #[trigger] exec.requires((t,a)),
        decreases steps.len()-i))]
    while i < steps.len() {
        let step = steps[i];
        let result = exec(db, step);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(exec.ensures((db,steps@[i as int]),result));
            if let Ok(value)=result {
                assert(value =~= ());
                assert(exec.ensures((db,steps@[i as int]),Ok(())));
            } else if let Err(e)=&result {
                assert(exec.ensures((db,steps@[i as int]),Err(*e)));
                assert(stopped(db,exec,steps@,Err(*e)));
            }
        }
        result?;
        i += 1;
    }
    Ok(())
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|t:&T,s:&str,i:usize| #[trigger] probe.requires((t,s,i)),
    forall|t:&T,a:Task| #[trigger] exec.requires((t,a)),
    ensures applied(db,probe,exec,out)))]
pub fn install<T, E, Q, X>(db: &T, probe: Q, exec: X) -> Result<(), E>
where
    Q: FnOnce(&T, &str, usize) -> Result<bool, E>,
    X: Fn(&T, Task) -> Result<(), E>,
{
    let sql =
        "SELECT EXISTS(SELECT 1 FROM pragma_index_list('submission_attempts') WHERE origin='u')";
    let observed = probe(db, sql, 0);
    #[cfg(verus_keep_ghost)]
    proof! {assert(probe.ensures((db,sql,0usize),observed));}
    let old = observed?;
    let out = if old {
        let steps = [Rename, Sql(LEDGER), Sql(WATCH), Restore, Sql(PROGRESS)];
        #[cfg(verus_keep_ghost)]
        proof! {assert(steps@ =~= plan(true));}
        batches(db, &steps, exec)
    } else {
        let steps = [Sql(LEDGER), Sql(WATCH), Sql(PROGRESS)];
        #[cfg(verus_keep_ghost)]
        proof! {assert(steps@ =~= plan(false));}
        batches(db, &steps, exec)
    };
    #[cfg(verus_keep_ghost)]
    proof! {assert(stopped(db,exec,plan(old),out));}
    out
}

// On failure the uncommitted handle is dropped by its owner. A borrowed
// transaction never enters this function.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    begin.requires((db,)),
    forall|t:&T,s:&str,i:usize| #[trigger] probe.requires((t,s,i)),
    forall|t:&T,a:Task| #[trigger] exec.requires((t,a)),
    forall|t:T| #[trigger] commit.requires((t,)),
    ensures (exists|opened:Result<T,E>| #[trigger] begin.ensures((db,),opened) &&
        match opened {
            Err(e)=>out==Err(e),
            Ok(tx)=>finish(tx,probe,exec,commit,out),
        }),
        forall|tx:T| #[trigger] fresh_setup(db,tx,begin,probe,exec) ==>
            initialized(db,tx,begin,probe,exec) && commit.ensures((tx,),out)))]
pub fn owned<'a, D, T, E, B, Q, X, C>(
    db: &'a D,
    begin: B,
    probe: Q,
    exec: X,
    commit: C,
) -> Result<(), E>
where
    B: FnOnce(&'a D) -> Result<T, E>,
    Q: FnOnce(&T, &str, usize) -> Result<bool, E>,
    X: Fn(&T, Task) -> Result<(), E>,
    C: FnOnce(T) -> Result<(), E>,
{
    let opened = begin(db);
    #[cfg(verus_keep_ghost)]
    proof! {assert(begin.ensures((db,),opened));}
    let tx = opened?;
    let setup = install(&tx, probe, exec);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(applied(&tx,probe,exec,setup));
        assert forall|t:T| #[trigger] fresh_setup(db,t,begin,probe,exec) implies
            t==tx && initialized(db,t,begin,probe,exec) && setup==Ok(()) by {
            assert(begin.ensures((db,),Ok(tx)));
            assert(t==tx);
            before_commit(db,tx,begin,probe,exec,setup);
        }
    }
    setup?;
    commit(tx)
}

// A caller already holding a transaction owns its commit. Only the
// autocommit branch may use the standalone transaction driver.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    own.requires((db,)),
    forall|t:&T,s:&str,i:usize| #[trigger] probe.requires((t,s,i)),
    forall|t:&T,a:Task| #[trigger] exec.requires((t,a)),
    ensures if autocommit {own.ensures((db,),out)} else {applied(db,probe,exec,out)}))]
pub fn route<T, E, B, Q, X>(db: &T, autocommit: bool, own: B, probe: Q, exec: X) -> Result<(), E>
where
    B: FnOnce(&T) -> Result<(), E>,
    Q: FnOnce(&T, &str, usize) -> Result<bool, E>,
    X: Fn(&T, Task) -> Result<(), E>,
{
    if autocommit {
        own(db)
    } else {
        install(db, probe, exec)
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub proof fn borrowed_first<T,E,Q:FnOnce(&T,&str,usize)->Result<bool,E>,
        X:Fn(&T,Task)->Result<(),E>>(db:&T,probe:Q,exec:X,out:Result<(),E>)
        requires applied(db,probe,exec,out),
            forall|p:Result<bool,E>| #[trigger] probe.ensures((db,
                "SELECT EXISTS(SELECT 1 FROM pragma_index_list('submission_attempts') WHERE origin='u')",0usize),p)
                ==> p==Ok(false),
            forall|r:Result<(),E>| #[trigger] exec.ensures((db,Sql(LEDGER)),r) ==> r==Ok(()),
            forall|r:Result<(),E>| #[trigger] exec.ensures((db,Sql(WATCH)),r) ==> r==Ok(()),
            forall|r:Result<(),E>| #[trigger] exec.ensures((db,Sql(PROGRESS)),r) ==> r==Ok(())
        ensures out==Ok(()),exec.ensures((db,Sql(LEDGER)),Ok(())),
            exec.ensures((db,Sql(WATCH)),Ok(())),exec.ensures((db,Sql(PROGRESS)),Ok(()))
    {
        assert(stopped(db,exec,plan(false),out));
        current(db,exec,out);
        if let Ok(u)=out {assert(u =~= ());}
    }
}
