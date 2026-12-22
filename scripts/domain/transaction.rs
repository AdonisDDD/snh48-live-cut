//! The adapter binds ?1..3 from one scope for both observations and the
//! conditional update. ?4 is only used for the receipt or one-use permit.
use super::protocol::{self, Event, State};
use Event::*;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Scope<'a> {
    pub member: i64,
    pub live: &'a str,
    pub version: &'a str,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Statement<'a> {
    pub sql: &'static str,
    pub scope: Scope<'a>,
    pub extra: Option<&'a str>,
}
#[cfg_attr(verus_keep_ghost,verus_spec(q=>ensures q.scope==key,q.extra.is_none(),
    q.sql@=="SELECT c.phase AS progress,a.result AS outcome,u.consumed AS spent,
                EXISTS(SELECT 1 FROM posts p WHERE p.version=c.version) AS posted
         FROM cut_progress c
         LEFT JOIN submission_attempts a ON a.version=c.version AND (a.result!='no_post' OR
              (c.phase='ready' AND a.rowid=(SELECT max(rowid) FROM submission_attempts WHERE version=c.version)))
         LEFT JOIN uploader_permits u ON u.attempt=a.attempt
         WHERE c.member_id=?1 AND c.live_id=?2 AND c.version=?3"@))]
pub fn select(key: Scope<'_>) -> Statement<'_> {
    Statement {
        scope: key,
        extra: None,
        sql: "SELECT c.phase AS progress,a.result AS outcome,u.consumed AS spent,
                EXISTS(SELECT 1 FROM posts p WHERE p.version=c.version) AS posted
         FROM cut_progress c
         LEFT JOIN submission_attempts a ON a.version=c.version AND (a.result!='no_post' OR
              (c.phase='ready' AND a.rowid=(SELECT max(rowid) FROM submission_attempts WHERE version=c.version)))
         LEFT JOIN uploader_permits u ON u.attempt=a.attempt
         WHERE c.member_id=?1 AND c.live_id=?2 AND c.version=?3",
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Change<'a> {
    Grant {
        attempts: usize,
        permits: usize,
    },
    Consume {
        attempt: &'a str,
    },
    Posted {
        bvid: &'a str,
        posts: usize,
        resolved: usize,
    },
    Withdraw {
        resolved: usize,
    },
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn event(c:Change)->Event{
        match c{Change::Grant{..}=>Issue,Change::Consume{..}=>Spend,
            Change::Posted{..}=>Record,Change::Withdraw{..}=>Reconcile}
    }
    pub open spec fn prepared(c:Change)->bool{
        match c{
            Change::Grant{attempts,permits}=>attempts==1 && permits==1,
            Change::Consume{attempt}=>attempt@.len()>0,
            Change::Posted{bvid,posts,resolved}=>bvid@.len()>0 && posts==1 && resolved==1,
            Change::Withdraw{resolved}=>resolved==1,
        }
    }
    pub open spec fn bound(q:Statement,c:Change)->bool{
        match c {
            Change::Grant{..}=>q.extra.is_none() && q.sql@=="UPDATE cut_progress SET phase='submitting' WHERE member_id=?1 AND live_id=?2 AND version=?3 AND phase='review'"@,
            Change::Consume{attempt}=>q.extra==Some(attempt) && q.sql@=="UPDATE uploader_permits SET consumed=1 WHERE attempt=?4 AND consumed=0
                AND EXISTS(SELECT 1 FROM submission_attempts a JOIN cut_progress c ON a.version=c.version
                  WHERE c.member_id=?1 AND c.live_id=?2 AND c.version=?3 AND c.phase='submitting'
                    AND a.attempt=?4 AND a.result='unknown')
                AND NOT EXISTS(SELECT 1 FROM posts WHERE version=?3)"@,
            Change::Posted{bvid,..}=>q.extra==Some(bvid) && q.sql@=="UPDATE cut_progress SET phase='posted',bvid=?4 WHERE member_id=?1 AND live_id=?2 AND version=?3 AND phase='submitting'"@,
            Change::Withdraw{..}=>q.extra.is_none() && q.sql@=="UPDATE cut_progress SET phase='ready' WHERE member_id=?1 AND live_id=?2 AND version=?3 AND phase='submitting'"@
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(q=>ensures
    q.is_some()==(prepared(c) && protocol::accepts(from,event(c)) && want==protocol::dest(event(c))),
    q.is_some() ==> q.unwrap().scope==key && bound(q.unwrap(),c)))]
pub fn update<'a>(
    key: Scope<'a>,
    from: State,
    want: State,
    c: Change<'a>,
) -> Option<Statement<'a>> {
    let (e,ok,sql,extra)=match c{
        Change::Grant{attempts,permits}=>(Issue,attempts==1 && permits==1,
            "UPDATE cut_progress SET phase='submitting' WHERE member_id=?1 AND live_id=?2 AND version=?3 AND phase='review'",None),
        Change::Consume{attempt}=>(Spend,!attempt.is_empty(),
            "UPDATE uploader_permits SET consumed=1 WHERE attempt=?4 AND consumed=0
                AND EXISTS(SELECT 1 FROM submission_attempts a JOIN cut_progress c ON a.version=c.version
                  WHERE c.member_id=?1 AND c.live_id=?2 AND c.version=?3 AND c.phase='submitting'
                    AND a.attempt=?4 AND a.result='unknown')
                AND NOT EXISTS(SELECT 1 FROM posts WHERE version=?3)",Some(attempt)),
        Change::Posted{bvid,posts,resolved}=>(Record,!bvid.is_empty() && posts==1 && resolved==1,
            "UPDATE cut_progress SET phase='posted',bvid=?4 WHERE member_id=?1 AND live_id=?2 AND version=?3 AND phase='submitting'",Some(bvid)),
        Change::Withdraw{resolved}=>(Reconcile,resolved==1,
            "UPDATE cut_progress SET phase='ready' WHERE member_id=?1 AND live_id=?2 AND version=?3 AND phase='submitting'",None),
    };
    if !same(protocol::step(from, e, ok)?, want) {
        return None;
    }
    Some(Statement {
        sql,
        scope: key,
        extra,
    })
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(a==b)))]
fn same(a: State, b: State) -> bool {
    use State::*;
    matches!(
        (a, b),
        (Review, Review)
            | (Available, Available)
            | (Used, Used)
            | (Legacy, Legacy)
            | (Posted, Posted)
            | (Retired, Retired)
    )
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(rows==1 && observed==want)))]
pub fn confirmed(rows: usize, observed: State, want: State) -> bool {
    rows == 1 && same(observed, want)
}
#[cfg(verus_keep_ghost)]
verus! {
    // A Begin index identifies a transaction, not a thread. Any number of
    // snapshots can remain open. A finish consumes its own index at most
    // once. SQLite must serialize successful commits on this version.
    enum Turn<'a>{
        Begin,
        Finish(usize,Change<'a>,State,usize,State,bool),
    }
    fn interleavings(key:Scope,turns:&[Turn]){
        let mut snapshots:Vec<Option<State>>=Vec::new();
        let mut state=State::Review;
        let mut grants=0usize;
        let mut spends=0usize;
        let mut closes=0usize;
        let mut i=0usize;
        while i<turns.len()
            invariant i<=turns.len(),snapshots.len()==i,grants<=1,spends<=grants,closes<=grants,
                state!=State::Legacy, state==State::Review <==> grants==0,
                state==State::Available ==> spends==0, state==State::Used ==> spends==1,
                (state==State::Posted || state==State::Retired) <==> closes==1
            decreases turns.len()-i
        {
            match &turns[i]{
                Turn::Begin=>{snapshots.push(Some(state));},
                Turn::Finish(who,c,want,n,seen,commit)=>{
                    let snapshot=if *who<i{
                        let s=snapshots[*who];
                        snapshots.set(*who,None);
                        s
                    }else{None};
                    snapshots.push(None);
                    let old_state=state;
                    if let Some(from)=snapshot{
                        let plan=update(key,from,*want,*c);
                        if let Some(q)=plan{
                            assert(q.scope==key && bound(q,*c));
                            let extra=q.extra;
                            let command=super::sql::bind(q);
                            assert(super::sql::scoped(command.args@,key,extra));
                            if confirmed(*n,*seen,*want) && *commit && same(from,state) {
                                match c {
                                    Change::Consume{..}=>{spends+=1;},
                                    Change::Grant{..}=>{grants+=1;},
                                    _=>{closes+=1;}
                                }
                                state=*seen;
                            }
                        }
                    }
                    assert(snapshot!=Some(old_state) || !*commit || !prepared(*c) ||
                        *n!=1 || *seen!=*want ==> state==old_state);
                    assert(old_state==State::Posted || old_state==State::Retired ==> state==old_state);
                }
            }
            i+=1;
        }
        assert(spends<=1 && grants<=1 && closes<=1);
    }
}
