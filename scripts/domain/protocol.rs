//! One attempt on an immutable render version. The same transition is checked before
//! writing and compared with a fresh observation inside the writer transaction.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum State {
    Review,
    Available,
    Used,
    Legacy,
    Posted,
    Retired,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Event {
    Issue,
    Spend,
    Record,
    Reconcile,
}
use super::Phase;
use super::fields::{self, Atom, Fields, same};
use Event::*;
use State::*;

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r==Some(Phase::Ready))==(p@=="ready"@),
    (r==Some(Phase::Rendering))==(p@=="rendering"@),
    (r==Some(Phase::Review))==(p@=="review"@),
    (r==Some(Phase::Submitting))==(p@=="submitting"@),
    (r==Some(Phase::Posted))==(p@=="posted"@)))]
pub fn phase(p: &str) -> Option<Phase> {
    if p == "ready" {
        Some(Phase::Ready)
    } else if p == "rendering" {
        Some(Phase::Rendering)
    } else if p == "review" {
        Some(Phase::Review)
    } else if p == "submitting" {
        Some(Phase::Submitting)
    } else if p == "posted" {
        Some(Phase::Posted)
    } else {
        None
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn is(v:Option<&str>,s:&str)->bool{
        v.is_some() && v.unwrap()@==s@
    }
    pub open spec fn row(p:&str,a:Option<&str>,used:Option<i64>,post:bool)->Option<State>{
        if p@=="review"@ && a.is_none() && used.is_none() && !post {Some(Review)}
        else if p@=="submitting"@ && is(a,"unknown") && !post {
            if used==Some(0i64){Some(Available)} else if used==Some(1i64){Some(Used)}
            else if used.is_none(){Some(Legacy)} else {None}
        }else if used.is_some() && used!=Some(0i64) && used!=Some(1i64) {None}
        else if p@=="posted"@ && is(a,"recorded") && post {Some(Posted)}
        else if p@=="ready"@ && is(a,"no_post") && !post {Some(Retired)}
        else {None}
    }
    pub open spec fn pending(s:State)->bool {s==Available || s==Used || s==Legacy}
    pub open spec fn accepts(s:State,e:Event)->bool {
        (s==Review && e==Issue) || (s==Available && e==Spend) ||
            (pending(s) && (e==Record || e==Reconcile))
    }
    pub open spec fn dest(e:Event)->State {
        match e { Issue=>Available, Spend=>Used, Record=>Posted, Reconcile=>Retired }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==row(p,a,used,post),
    r==Some(Review) ==> a.is_none() && !post && used.is_none(),
    r==Some(Available) ==> is(a,"unknown") && used==Some(0i64) && !post,
    r.is_some() ==> post==(r==Some(Posted))))]
pub fn read(p: &str, a: Option<&str>, used: Option<i64>, post: bool) -> Option<State> {
    if !matches!(used, None | Some(0) | Some(1)) {
        return None;
    }
    if let Some(result) = a {
        if p == "submitting" && result == "unknown" && !post {
            return Some(match used {
                Some(0) => Available,
                Some(_) => Used,
                None => Legacy,
            });
        }
        if p == "posted" && result == "recorded" && post {
            return Some(Posted);
        }
        if p == "ready" && result == "no_post" && !post {
            return Some(Retired);
        }
    } else if p == "review" && used.is_none() && !post {
        return Some(Review);
    }
    None
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(checked && accepts(s,e)),r.is_some() ==> r.unwrap()==dest(e),
    (s==Posted || s==Retired) ==> r.is_none(),
    e==Spend && r.is_some() ==> s==Available && r==Some(Used)))]
pub fn step(s: State, e: Event, checked: bool) -> Option<State> {
    if !checked {
        return None;
    }
    match (s, e) {
        (Review, Issue)
            if super::transition(Phase::Review, Phase::Submitting, false, false, false) =>
        {
            Some(Available)
        }
        (Available, Spend) => Some(Used),
        (Available | Used | Legacy, Record) => {
            if super::transition(Phase::Submitting, Phase::Posted, false, false, false) {
                Some(Posted)
            } else {
                None
            }
        }
        (Available | Used | Legacy, Reconcile) => Some(Retired),
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Upload<'a> {
    pub member: i64,
    pub live: &'a [u8],
    pub version: &'a [u8],
    pub owner: &'a [u8],
    pub session: &'a [u8],
    pub epoch: i64,
    pub video: &'a [u8],
    pub cover: &'a [u8],
    pub request: &'a [u8],
    pub approved: &'a [u8],
    pub submit: bool,
    pub login_flag: &'a str,
    pub submit_flag: &'a str,
}
#[cfg(verus_keep_ghost)]
verus! {
    use super::fields::{field,identical};
    pub open spec fn bound(o:Seq<(&str,Atom)>,f:Seq<(&str,Atom)>,u:Upload)->bool {
        &&& u.submit && u.login_flag@=="--user-cookie"@ && u.submit_flag@=="--submit"@
        &&& u.owner@==u.session@ && u.request.len()>0 && u.request@==u.approved@
        &&& u.member>0 && field(o,"member_id")==Atom::Integer(u.member)
        &&& u.epoch>=0 && field(o,"binding_epoch")==Atom::Integer(u.epoch)
        &&& identical(field(o,"uid"),Atom::Text(u.owner))
        &&& super::codec::canonical(u.live@) && identical(field(o,"live_id"),Atom::Text(u.live))
        &&& identical(field(o,"version"),Atom::Text(u.version))
        &&& identical(field(f,"视频.mp4"),Atom::Text(u.video))
        &&& identical(field(f,"封面.jpg"),Atom::Text(u.cover))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(s==Available && bound(o@,f@,u)),
    r.is_some() ==> r==Some(Used)))]
pub fn spend(s: State, o: &Fields<'_>, f: &Fields<'_>, u: Upload<'_>) -> Option<State> {
    let checked = u.submit
        && u.login_flag == "--user-cookie"
        && u.submit_flag == "--submit"
        && super::editing::same_bytes(u.owner, u.session)
        && !u.request.is_empty()
        && super::editing::same_bytes(u.request, u.approved)
        && u.member > 0
        && fields::integer(fields::read(o, "member_id")) == Some(u.member)
        && u.epoch >= 0
        && fields::integer(fields::read(o, "binding_epoch")) == Some(u.epoch)
        && same(fields::read(o, "uid"), Atom::Text(u.owner))
        && super::codec::positive(u.live).is_some()
        && same(fields::read(o, "live_id"), Atom::Text(u.live))
        && same(fields::read(o, "version"), Atom::Text(u.version))
        && same(fields::read(f, "视频.mp4"), Atom::Text(u.video))
        && same(fields::read(f, "封面.jpg"), Atom::Text(u.cover));
    step(s, Spend, checked)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let l=super::fields::string(field(o@,"live_id"));
    &&& r.is_some()==(pending(s) && p==Phase::Submitting && !duplicate &&
        field(o@,"member_id")==Atom::Integer(k.member) && k.member>0 &&
        l.is_some() && l.unwrap()@==k.live@ && super::codec::canonical(k.live@) &&
        identical(field(o@,"clip_id"),Atom::Text(k.clip)) &&
        identical(field(o@,"version"),Atom::Text(k.version)) && requested@==k.version@ &&
        identical(field(o@,"uid"),Atom::Text(k.owner)))
    &&& r.is_some() ==> r==Some(Posted)
})))]
pub fn record(
    s: State,
    o: &Fields<'_>,
    p: Phase,
    k: super::boundary::ReceiptKeys<'_>,
    requested: &[u8],
    duplicate: bool,
) -> Option<State> {
    step(s, Record, fields::receipt(o, p, k, requested, duplicate))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(s==Review && super::authorization::current(o@,a) &&
        (if run.is_some(){super::authorization::automatic(super::fields::field(o@,"workflow")) &&
            super::authorization::scoped(o@,a,run.unwrap())}
         else {super::fields::field(o@,"workflow")==super::fields::Atom::Absent})),
    r.is_some() ==> r==Some(Available) && !a.receipt && !a.consumed))]
pub fn issue(
    s: State,
    o: &super::fields::Fields<'_>,
    a: super::authorization::Attempt<'_>,
    run: Option<super::authorization::Run<'_>>,
) -> Option<State> {
    step(s, Issue, super::authorization::permit(o, a, run))
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(pending(s) && !recorded && current && same && attempt@.len()>0 &&
        decision@==version@ && version@.len()>0), r.is_some() ==> r==Some(Retired)))]
pub fn retire(
    s: State,
    recorded: bool,
    current: bool,
    same: bool,
    attempt: &str,
    decision: &str,
    version: &str,
) -> Option<State> {
    let ok = super::reconcile_attempt(
        current,
        recorded,
        same,
        !attempt.is_empty(),
        !version.is_empty() && decision == version,
    );
    step(
        s,
        Reconcile,
        super::transition(
            super::Phase::Submitting,
            super::Phase::Ready,
            ok,
            recorded,
            false,
        ),
    )
}
#[cfg(verus_keep_ghost)]
verus! {
    // Arbitrary serialized transactions for one permit generation. A rejected or
    // rolled-back write never counts. At most one process can spend a permit.
    fn history(actions:&[(Event,bool,bool)]) {
        let mut s=Review;
        let mut issued=0usize;
        let mut sent=0usize;
        let mut recorded=0usize;
        let mut retired=0usize;
        let mut i=0usize;
        while i<actions.len()
            invariant i<=actions.len(),s!=Legacy,issued<=1,sent<=issued,
                issued==0 <==> s==Review, s==Available ==> sent==0, s==Used ==> sent==1,
                recorded+retired<=issued, recorded==1 <==> s==Posted, retired==1 <==> s==Retired
            decreases actions.len()-i
        {
            let (e,checked,commit)=actions[i];
            let prior=s;
            let plan=step(s,e,checked);
            if commit {
                if let Some(to)=plan {
                    match e {
                        Issue=>{issued+=1;},Spend=>{sent+=1;},
                        Record=>{recorded+=1;},Reconcile=>{retired+=1;}
                    }
                    s=to;
                }
            }
            assert(!checked || !commit ==> s==prior);
            assert((prior==Posted || prior==Retired) ==> s==prior);
            i+=1;
        }
        assert(sent<=1 && issued<=1 && recorded+retired<=1);
    }
    fn reachable(spent:bool) {
        let a=step(Review,Issue,true).unwrap();
        let b=if spent{step(a,Spend,true).unwrap()}else{a};
        let record=step(b,Record,true);
        let retire=step(b,Reconcile,true);
        let send=step(b,Spend,true);
        assert(record==Some(Posted));
        assert(retire==Some(Retired));
        assert(send.is_some()==!spent);
    }
    // The SQLite adapter supplies the same immutable seal by version. All
    // caller observations below are independent, including receipt keys.
    fn handoff(o:&Fields,f:&Fields,a:super::authorization::Attempt,run:Option<super::authorization::Run>,
        u:Upload,k:super::boundary::ReceiptKeys,version:&[u8],duplicate:bool){
        let Some(first)=issue(Review,o,a,run) else{return;};
        let Some(second)=spend(first,o,f,u) else{return;};
        assert(a.member==u.member && a.active==u.member && a.epoch==u.epoch);
        assert(a.requested@==u.version@ && u.owner@==a.account@ && u.session@==a.account@);
        assert(super::decimal_value(u.live@,u.live@.len())==a.live);
        assert(run.is_some() ==> run.unwrap().requested && run.unwrap().live==a.live &&
            run.unwrap().member==a.member);
        let replay=step(second,Spend,true);
        assert(replay.is_none());
        let Some(done)=record(second,o,Phase::Submitting,k,version,duplicate) else{return;};
        assert(done==Posted && !duplicate && k.member==a.member && k.live@==u.live@);
        assert(k.owner@==u.session@ && version@==u.version@ && k.version@==version@);
    }
}
