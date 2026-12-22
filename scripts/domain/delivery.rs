//! A permit belongs to one attempt. A submission barrier must commit before
//! the only operation capable of creating an archive. Missing evidence fails closed.
use super::{
    Publication,
    protocol::State,
    sql::{
        Plan,
        Value::{Int, Text},
    },
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub const PROBE: &str = "upload-v3+nav+stages";
pub const POSTING_CONTRACT: &str = "sealed-cover+destination";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const ISSUED: i64 = 0;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const CLAIMED: i64 = 1;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const UPLOADING: i64 = 2;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const UPLOADED: i64 = 3;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const SENDING: i64 = 4;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const ACCEPTED: i64 = 5;

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==((action@=="publish"@ && phase@=="review"@) ||
        (action@=="retry"@ && phase@=="submitting"@))))]
pub fn command(action: &str, phase: &str) -> bool {
    (action == "publish" && phase == "review") || (action == "retry" && phase == "submitting")
}

// Local cache freshness depends on the running build. Formal review depends
// on the actual files and content. An older seal can supply a historical
// build witness, but it still has to reproduce both complete digests.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==if cache {build} else {legacy},
    !cache && legacy.is_none() ==> r.is_none()))]
pub fn renderer<'a>(
    cache: bool,
    build: Option<&'a str>,
    legacy: Option<&'a str>,
) -> Option<&'a str> {
    if cache { build } else { legacy }
}

// In a legacy direct scope the first sealed item identifies the evidence
// format for the remaining items. Never override an already sealed document.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==if sealed {stored}else if direct {scope}else{None},
    sealed && stored.is_none() ==> r.is_none(),
    !sealed && r.is_some() ==> direct && r==scope))]
pub fn scope_renderer<'a>(
    sealed: bool,
    stored: Option<&'a str>,
    direct: bool,
    scope: Option<&'a str>,
) -> Option<&'a str> {
    if sealed {
        stored
    } else if direct {
        scope
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(approved@.len()>0 && approved@==rendered@ && approved@==computed@)))]
pub fn witness(approved: &str, rendered: &str, computed: &str) -> bool {
    !approved.is_empty() && approved == rendered && approved == computed
}

// Both comparisons are over the whole document. The byte check also covers
// nested config, arrays of CLI arguments and any fields added in the future.
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok==(typed && original@.len()>0 && original@==actual@),
    ok ==> forall|i:int| 0<=i<original@.len() ==> original@[i]==actual@[i]))]
pub fn unchanged(original: &[u8], actual: &[u8], typed: bool) -> bool {
    typed && !original.is_empty() && super::editing::same_bytes(original, actual)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok==(super::fields::identical(super::fields::field(o@,"uid"),super::fields::Atom::Text(owner)) &&
        super::fields::identical(super::fields::field(o@,"clip_id"),super::fields::Atom::Text(clip)))))]
pub fn prior_owner(o: &super::fields::Fields<'_>, owner: &[u8], clip: &[u8]) -> bool {
    use super::fields::{Atom, read, same};
    same(read(o, "uid"), Atom::Text(owner)) && same(read(o, "clip_id"), Atom::Text(clip))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(args.len()==5 && args[0]@=="cut"@ && args[2]@=="retry"@ && args[4]@=="--check"@),
    r.is_some() ==> r==Some((args[1],args[3]))))]
pub fn inspection<'a>(args: &[&'a str]) -> Option<(&'a str, &'a str)> {
    if args.len() == 5 && args[0] == "cut" && args[2] == "retry" && args[4] == "--check" {
        Some((args[1], args[3]))
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==((phase@=="review"@ && !attempt && !has_post) ||
        (phase@=="submitting"@ && attempt && !has_post && retry))))]
pub fn resumable(phase: &str, attempt: bool, has_post: bool, retry: bool) -> bool {
    !has_post && ((phase == "review" && !attempt) || (phase == "submitting" && attempt && retry))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(ordinal && version && (if reuse {direct && prior@==current@ &&
            (current@=="review"@ || current@=="submitting"@)}
        else {prior@=="rendering"@ && current@=="review"@})),
    r && current@=="submitting"@ ==> direct && reuse && prior@=="submitting"@))]
pub fn handoff(
    reuse: bool,
    direct: bool,
    prior: &str,
    current: &str,
    ordinal: bool,
    version: bool,
) -> bool {
    ordinal
        && version
        && if reuse {
            direct && prior == current && (current == "review" || current == "submitting")
        } else {
            prior == "rendering" && current == "review"
        }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok==(0<=old_stage<5 && new_stage==old_stage+1 && spent && current && !posted && bound),
    ok && new_stage==4 ==> old_stage==3 && current && spent && bound && !posted))]
pub fn advance(
    old_stage: i64,
    new_stage: i64,
    spent: bool,
    current: bool,
    posted: bool,
    bound: bool,
) -> bool {
    (ISSUED..ACCEPTED).contains(&old_stage)
        && new_stage == old_stage + 1
        && spent
        && current
        && !posted
        && bound
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Checkpoint {
    pub stage: i64,
    pub spent: i64,
    pub active: bool,
    pub posted: bool,
    pub bound: bool,
}

#[cfg_attr(verus_keep_ghost,verus_spec(q=>ensures q.args@==seq![Text(attempt)],
    q.sql@=="SELECT d.stage,u.consumed,a.result='unknown' AND c.phase='submitting' AND s.uid=a.uid
           AND json_extract(s.snapshot,'$.uid')=a.uid AND json_extract(s.snapshot,'$.version')=c.version
           AND json_extract(s.snapshot,'$.member_id')=c.member_id AND json_extract(s.snapshot,'$.live_id')=c.live_id AS active,
           EXISTS(SELECT 1 FROM posts WHERE version=a.version) AS posted,
           EXISTS(SELECT 1 FROM member_accounts m WHERE m.member_id=c.member_id AND m.uid=a.uid
             AND coalesce((SELECT epoch FROM binding_epochs WHERE member_id=c.member_id),0)=json_extract(s.snapshot,'$.binding_epoch')) AS bound
         FROM submission_delivery d JOIN submission_attempts a USING(attempt)
         JOIN uploader_permits u USING(attempt) JOIN review_seals s USING(version)
         JOIN cut_progress c USING(version) WHERE d.attempt=?1"@))]
pub fn read(attempt: &str) -> Plan<'_> {
    Plan{sql:"SELECT d.stage,u.consumed,a.result='unknown' AND c.phase='submitting' AND s.uid=a.uid
           AND json_extract(s.snapshot,'$.uid')=a.uid AND json_extract(s.snapshot,'$.version')=c.version
           AND json_extract(s.snapshot,'$.member_id')=c.member_id AND json_extract(s.snapshot,'$.live_id')=c.live_id AS active,
           EXISTS(SELECT 1 FROM posts WHERE version=a.version) AS posted,
           EXISTS(SELECT 1 FROM member_accounts m WHERE m.member_id=c.member_id AND m.uid=a.uid
             AND coalesce((SELECT epoch FROM binding_epochs WHERE member_id=c.member_id),0)=json_extract(s.snapshot,'$.binding_epoch')) AS bound
         FROM submission_delivery d JOIN submission_attempts a USING(attempt)
         JOIN uploader_permits u USING(attempt) JOIN review_seals s USING(version)
         JOIN cut_progress c USING(version) WHERE d.attempt=?1",args:vec![Text(attempt)]}
}

#[cfg_attr(verus_keep_ghost,verus_spec(q=>ensures
    q.args@==seq![Text(attempt),super::sql::optional(bv),super::sql::optional(aid)],
    q.sql@=="SELECT stage,bvid IS ?2 AS same_bv,aid IS ?3 AS same_aid FROM submission_delivery WHERE attempt=?1"@))]
pub fn readback<'a>(attempt: &'a str, bv: Option<&'a str>, aid: Option<&'a str>) -> Plan<'a> {
    Plan {
        sql: "SELECT stage,bvid IS ?2 AS same_bv,aid IS ?3 AS same_aid FROM submission_delivery WHERE attempt=?1",
        args: vec![
            Text(attempt),
            super::sql::nullable(bv),
            super::sql::nullable(aid),
        ],
    }
}
// Receipt storage must survive an account rebind after a remote acceptance.
// No other transition can ignore the binding, even on a stale connection.
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok==(row.stage==prior && 0<=prior<5 && next==prior+1 && row.active && !row.posted && row.spent==1 &&
        (row.bound || prior==4) && (if next==5 {bv.is_some() && bv.unwrap()@.len()>0} else {bv.is_none() && aid.is_none()})),
    ok && next==4 ==> row.stage==3 && row.bound && row.active && !row.posted && row.spent==1,
    ok && !row.bound ==> prior==4 && next==5 && bv.is_some()))]
pub fn checkpoint(
    row: Checkpoint,
    prior: i64,
    next: i64,
    bv: Option<&str>,
    aid: Option<&str>,
) -> bool {
    let fields = if next == ACCEPTED {
        matches!(bv,Some(v) if !v.is_empty())
    } else {
        bv.is_none() && aid.is_none()
    };
    fields
        && advance(
            row.stage,
            next,
            row.spent == 1,
            row.active && row.stage == prior,
            row.posted,
            row.bound || prior == SENDING,
        )
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(rows==1 && observed==expected && bv && aid && 1<=expected<=5)))]
pub fn confirmed(rows: usize, observed: i64, expected: i64, bv: bool, aid: bool) -> bool {
    rows == 1 && observed == expected && bv && aid && (CLAIMED..=ACCEPTED).contains(&observed)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(attempts==7 && permits==3 && custom==0 && unchanged)))]
pub fn migrate(attempts: i64, permits: i64, custom: i64, unchanged: bool) -> bool {
    attempts == 7 && permits == 3 && custom == 0 && unchanged
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="UPDATE submission_delivery SET stage=?1,reason=NULL,bvid=?2,aid=?3 WHERE attempt=?4 AND stage=?5 AND bvid IS NULL AND aid IS NULL"@,
    p.args@==seq![Int(next),super::sql::optional(bv),super::sql::optional(aid),Text(attempt),Int(prior)]))]
pub fn write<'a>(
    attempt: &'a str,
    prior: i64,
    next: i64,
    bv: Option<&'a str>,
    aid: Option<&'a str>,
) -> Plan<'a> {
    Plan {
        sql: "UPDATE submission_delivery SET stage=?1,reason=NULL,bvid=?2,aid=?3 WHERE attempt=?4 AND stage=?5 AND bvid IS NULL AND aid IS NULL",
        args: vec![
            Int(next),
            super::sql::nullable(bv),
            super::sql::nullable(aid),
            Text(attempt),
            Int(prior),
        ],
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Recovery {
    Unstarted,
    Interrupted,
    Media,
    Unknown,
    Receipt,
}
use Recovery::*;
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r==Receipt)==receipt,
    (r==Unstarted)==(!receipt && spent==Some(0i64) && (stage==None || stage==Some(0i64)) ||
        !receipt && spent==Some(1i64) && stage==Some(1i64)),
    (r==Interrupted)==(!receipt && spent==Some(1i64) && stage==Some(2i64)),
    (r==Media)==(!receipt && spent==Some(1i64) && stage==Some(3i64)),
    !receipt && (stage==Some(4i64) || stage==Some(5i64) || spent.is_none()) ==> r==Unknown))]
pub fn recovery(spent: Option<i64>, stage: Option<i64>, receipt: bool) -> Recovery {
    if receipt {
        return Receipt;
    }
    match (spent, stage) {
        (Some(0), None | Some(ISSUED)) | (Some(1), Some(CLAIMED)) => Unstarted,
        (Some(1), Some(UPLOADING)) => Interrupted,
        (Some(1), Some(UPLOADED)) => Media,
        _ => Unknown,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==match state{
    Unstarted=>("not_started","retry_approved_version"),
    Interrupted=>("upload_interrupted","retry_approved_version"),
    Media=>("media_uploaded","retry_approved_version"),
    Unknown=>("submission_unknown","reconcile_original_account"),
    Receipt=>("receipt_saved","recover_receipt"),
}))]
pub fn advice(state: Recovery) -> (&'static str, &'static str) {
    match state {
        Unstarted => ("not_started", "retry_approved_version"),
        Interrupted => ("upload_interrupted", "retry_approved_version"),
        Media => ("media_uploaded", "retry_approved_version"),
        Unknown => ("submission_unknown", "reconcile_original_account"),
        Receipt => ("receipt_saved", "recover_receipt"),
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(step=>ensures
    step@==if state==Unknown {"reconcile_original_account"@}
        else if state==Receipt {"recover_receipt"@}
        else if direct {"resume_direct_version"@}
        else {"retry_approved_version"@}))]
pub fn next(state: Recovery, direct: bool) -> &'static str {
    if direct && matches!(state, Unstarted | Interrupted | Media) {
        "resume_direct_version"
    } else {
        advice(state).1
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(locked && same && !posted && !journal && unresolved &&
        ((state==State::Available && (stage==None || stage==Some(0i64))) ||
         (state==State::Used && (stage==Some(1i64) || stage==Some(2i64) || stage==Some(3i64))))),
    (stage==Some(4i64) || stage==Some(5i64) || state==State::Posted || state==State::Legacy || journal || posted) ==> !r))]
pub fn restorable(
    state: State,
    stage: Option<i64>,
    posted: bool,
    journal: bool,
    locked: bool,
    same: bool,
    unresolved: bool,
) -> bool {
    let spent = match state {
        State::Available => Some(0),
        State::Used => Some(1),
        _ => None,
    };
    locked
        && same
        && unresolved
        && matches!(
            recovery(spent, stage, posted || journal),
            Unstarted | Interrupted | Media
        )
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==(authorized && state==State::Retired && !posted && snapshot && scope),
    r.is_some() ==> r==Some(State::Review)))]
pub fn reopen(
    state: State,
    authorized: bool,
    posted: bool,
    snapshot: bool,
    scope: bool,
) -> Option<State> {
    if authorized && !posted && snapshot && scope && matches!(state, State::Retired) {
        Some(State::Review)
    } else {
        None
    }
}

// The old permit and its journal are observed again under the same writer
// transaction. Missing stage is compatible ONLY with an unspent legacy permit.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Retry<'a> {
    pub expected: &'a str,
    pub observed: &'a str,
    pub spent: Option<i64>,
    pub stage: Option<i64>,
    pub journal: bool,
    pub posted: bool,
    pub bound: bool,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn safe_retry(s:State, e:Retry)->bool {
        &&& e.expected@.len()>0 && e.expected@==e.observed@
        &&& !e.journal && !e.posted && e.bound
        &&& (s==State::Available && e.spent==Some(0i64) && (e.stage==None || e.stage==Some(0i64))) ||
            (s==State::Used && e.spent==Some(1i64) &&
                (e.stage==Some(1i64) || e.stage==Some(2i64) || e.stage==Some(3i64)))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==safe_retry(s,e),
    e.stage==Some(4i64) || e.stage==Some(5i64) || e.spent.is_none() || e.journal || e.posted ==> !ok))]
pub fn retryable(s: State, e: Retry<'_>) -> bool {
    let matches_row = matches!(
        (s, e.spent),
        (State::Available, Some(0)) | (State::Used, Some(1))
    );
    restorable(
        s,
        e.stage,
        e.posted,
        e.journal,
        e.bound,
        !e.expected.is_empty() && e.expected == e.observed,
        matches_row,
    )
}

// Recheck the *actual* submitting phase. Only the fresh attempt is evaluated
// against the approval. There is no SQL transition to ready or review.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(safe_retry(s,e) && withdrawn==1 && a.phase==super::Phase::Submitting &&
        super::session::subject(*login)==a.account@ &&
        super::authorization::current(o@,super::authorization::Attempt{phase:super::Phase::Review,..a}) &&
        (if run.is_some(){super::authorization::automatic(super::fields::field(o@,"workflow")) &&
             super::authorization::scoped(o@,a,run.unwrap())}
         else {super::fields::field(o@,"workflow")==super::fields::Atom::Absent})),
    r.is_some() ==> r==Some(State::Available) && !a.receipt && !a.consumed && a.snapshot && a.sealed &&
        a.active==a.member && a.version@==a.requested@ && e.expected@==e.observed@))]
pub fn reissue<C>(
    login: &super::session::Checked<C>,
    s: State,
    e: Retry<'_>,
    withdrawn: usize,
    o: &super::fields::Fields<'_>,
    mut a: super::authorization::Attempt<'_>,
    run: Option<super::authorization::Run<'_>>,
) -> Option<State> {
    if !matches!(a.phase, super::Phase::Submitting) {
        return None;
    }
    let retired = super::protocol::step(s, super::protocol::Event::Reconcile, retryable(s, e))?;
    let approval = reopen(retired, withdrawn == 1, a.receipt, a.snapshot, a.sealed)?;
    a.phase = super::Phase::Review;
    super::session::issue(login, approval, o, a, run)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok==(old_id@!=fresh@ && fresh@.len()>0 && fresh@==actual@ && writes==(1usize,1usize,1usize) &&
        states==(State::Available,State::Available) && stage==Some(0i64) && !receipt)))]
pub fn renewed(
    old_id: &str,
    fresh: &str,
    actual: &str,
    writes: (usize, usize, usize),
    states: (State, State),
    stage: Option<i64>,
    receipt: bool,
) -> bool {
    let (attempts, permits, stages) = writes;
    let (expected, readback) = states;
    old_id != fresh
        && !fresh.is_empty()
        && actual == fresh
        && attempts == 1
        && permits == 1
        && stages == 1
        && matches!(expected, State::Available)
        && matches!(readback, State::Available)
        && stage == Some(ISSUED)
        && !receipt
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(
    (state==Unknown && bv.is_none() && aid.is_none()) ||
    (state==Receipt && bv.is_some() && bv.unwrap()@==actual@ &&
        (aid.is_none() || av.is_some() && aid.unwrap()@==av.unwrap()@)))))]
pub fn receipt(
    state: Recovery,
    bv: Option<&str>,
    aid: Option<&str>,
    actual: &str,
    av: Option<&str>,
) -> bool {
    match state {
        Unknown => bv.is_none() && aid.is_none(),
        Receipt => {
            matches!(bv,Some(b) if b==actual)
                && match aid {
                    None => true,
                    Some(a) => matches!(av,Some(id) if id==a),
                }
        }
        _ => false,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(q=>ensures
    q.sql@=="UPDATE cut_progress SET phase='review' WHERE member_id=?1 AND live_id=?2 AND version=?3 AND phase='ready' AND bvid IS NULL AND EXISTS(SELECT 1 FROM submission_attempts WHERE version=?3 AND attempt=?4 AND result='no_post') AND NOT EXISTS(SELECT 1 FROM submission_attempts WHERE version=?3 AND result!='no_post') AND NOT EXISTS(SELECT 1 FROM posts WHERE version=?3)"@,
    q.args@==seq![Int(member),Text(live),Text(version),Text(attempt)]))]
pub fn restore<'a>(member: i64, live: &'a str, version: &'a str, attempt: &'a str) -> Plan<'a> {
    Plan {
        sql: "UPDATE cut_progress SET phase='review' WHERE member_id=?1 AND live_id=?2 AND version=?3 AND phase='ready' AND bvid IS NULL AND EXISTS(SELECT 1 FROM submission_attempts WHERE version=?3 AND attempt=?4 AND result='no_post') AND NOT EXISTS(SELECT 1 FROM submission_attempts WHERE version=?3 AND result!='no_post') AND NOT EXISTS(SELECT 1 FROM posts WHERE version=?3)",
        args: vec![Int(member), Text(live), Text(version), Text(attempt)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r@=="login_changed"@)==changed,
    !changed ==> r@==if v@=="permit_rejected"@ || v@=="login_invalid"@ || v@=="media_unreadable"@ ||
        v@=="identity_before_upload"@ || v@=="stage_conflict"@ || v@=="cover_upload_failed"@ ||
        v@=="preupload_failed"@ || v@=="video_upload_failed"@ || v@=="identity_before_submit"@ ||
        v@=="submission_unconfirmed"@ || v@=="receipt_incomplete"@ || v@=="receipt_storage_failed"@ ||
        v@=="invalid_request"@ || v@=="worker_launch_failed"@ {v@}else{"worker_interrupted"@}))]
pub fn reason(v: &str, changed: bool) -> &'static str {
    if changed {
        return "login_changed";
    }
    if v == "permit_rejected" {
        "permit_rejected"
    } else if v == "login_invalid" {
        "login_invalid"
    } else if v == "media_unreadable" {
        "media_unreadable"
    } else if v == "identity_before_upload" {
        "identity_before_upload"
    } else if v == "stage_conflict" {
        "stage_conflict"
    } else if v == "cover_upload_failed" {
        "cover_upload_failed"
    } else if v == "preupload_failed" {
        "preupload_failed"
    } else if v == "video_upload_failed" {
        "video_upload_failed"
    } else if v == "identity_before_submit" {
        "identity_before_submit"
    } else if v == "submission_unconfirmed" {
        "submission_unconfirmed"
    } else if v == "receipt_incomplete" {
        "receipt_incomplete"
    } else if v == "receipt_storage_failed" {
        "receipt_storage_failed"
    } else if v == "invalid_request" {
        "invalid_request"
    } else if v == "worker_launch_failed" {
        "worker_launch_failed"
    } else {
        "worker_interrupted"
    }
}

// Continued production is allowed only after the archive itself checks out.
// Cleanup still uses checked/settled, including confirmed collection membership.
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(p.posted && (p.pending || p.public && p.visible) &&
    p.zone && p.declaration && !p.error && (p.collection || deferred)),
    ok && !p.collection ==> deferred && !p.error && p.zone && p.declaration))]
pub fn progress(p: &Publication, deferred: bool) -> bool {
    super::checked(p)
        || (deferred
            && p.posted
            && (p.pending || p.public && p.visible)
            && p.zone
            && p.declaration
            && !p.error)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r@=="rejected"@)==rejected,
    (r@=="season_pending"@)==(!rejected && verified && !collection),
    (r@=="public"@)==(!rejected && verified && collection && public),
    (r@=="pending"@)==(!rejected && verified && collection && !public),
    (r@=="receipt_saved"@)==(!rejected && !verified)))]
pub fn outcome(verified: bool, public: bool, rejected: bool, collection: bool) -> &'static str {
    if rejected {
        "rejected"
    } else if !verified {
        "receipt_saved"
    } else if !collection {
        "season_pending"
    } else if public {
        "public"
    } else {
        "pending"
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(direct && sealed_direct && version && same_scope && !renewed && review && !posted)))]
pub fn resume_direct(
    direct: bool,
    sealed_direct: bool,
    version: bool,
    same_scope: bool,
    renewed: bool,
    review: bool,
    posted: bool,
) -> bool {
    direct && sealed_direct && version && same_scope && !renewed && review && !posted
}

#[cfg(verus_keep_ghost)]
verus! {
    // Arbitrarily many serialized attempts, aborts and stale worker callbacks.
    // A manual no-post decision is an external reconciliation boundary.
    fn automatic_history(turns:&[(usize,i64,bool,bool)]){
        let mut generation=0usize;
        let mut stage=0i64;
        let mut sent=0usize;
        let mut i=0usize;
        while i<turns.len()
            invariant i<=turns.len(),generation<=i,0<=stage<=5,sent<=1,
                sent==1 <==> stage>=4
            decreases turns.len()-i
        {
            let (who,next,reset,commit)=turns[i];
            if commit && who==generation{
                if reset{
                    let state=if stage==0{State::Available}else{State::Used};
                    if retryable(state,Retry{expected:"current",observed:"current",stage:Some(stage),
                        spent:if stage==0{Some(0)}else{Some(1)},posted:false,journal:stage==5,bound:true}){
                        generation+=1;
                        stage=0;
                    }
                }else if checkpoint(Checkpoint{stage,spent:1,active:true,posted:false,bound:true},stage,next,
                    if next==5{Some("receipt")}else{None},None){
                    stage=next;
                    if stage==4{sent+=1;}
                }
            }
            i+=1;
        }
    }
}
