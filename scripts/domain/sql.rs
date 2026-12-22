//! SQL plans for one local submission. Only the final value-to-driver conversion
//! is in ticket.rs. Binding order is part of the contract.
use super::transaction::{Scope, Statement};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Value<'a> {
    Int(i64),
    Text(&'a str),
    Null,
}
use Value::*;
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Plan<'a> {
    pub sql: &'static str,
    pub args: Vec<Value<'a>>,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn optional<'a>(x:Option<&'a str>)->Value<'a>{
        match x{Some(s)=>Text(s),None=>Null}
    }
    pub open spec fn scoped<'a>(args:Seq<Value<'a>>,k:Scope<'a>,extra:Option<&'a str>)->bool{
        let base=seq![Int(k.member),Text(k.live),Text(k.version)];
        args==match extra{Some(s)=>base.push(Text(s)),None=>base}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures v==optional(x)))]
pub(super) fn nullable(x: Option<&str>) -> Value<'_> {
    match x {
        Some(s) => Text(s),
        None => Null,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures p.sql==q.sql,scoped(p.args@,q.scope,q.extra)))]
pub fn bind(q: Statement<'_>) -> Plan<'_> {
    let mut args = vec![
        Int(q.scope.member),
        Text(q.scope.live),
        Text(q.scope.version),
    ];
    if let Some(value) = q.extra {
        args.push(Text(value));
    }
    Plan { sql: q.sql, args }
}
#[cfg_attr(verus_keep_ghost,verus_spec(a=>ensures a@==seq!["progress","outcome","spent","posted"]))]
pub fn columns() -> [&'static str; 4] {
    ["progress", "outcome", "spent", "posted"]
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.0.sql@=="INSERT INTO submission_attempts(attempt,version,uid,started,result) VALUES(?1,?2,?3,?4,'unknown')"@,
    p.0.args@==seq![Text(attempt),Text(version),Text(uid),Int(started)],
    p.1.sql@=="INSERT INTO uploader_permits(attempt,request_hash,consumed) VALUES(?1,?2,0)"@,
    p.1.args@==seq![Text(attempt),Text(hash)]))]
pub fn grant<'a>(
    attempt: &'a str,
    version: &'a str,
    uid: &'a str,
    started: i64,
    hash: &'a str,
) -> (Plan<'a>, Plan<'a>) {
    (
        Plan {
            sql: "INSERT INTO submission_attempts(attempt,version,uid,started,result) VALUES(?1,?2,?3,?4,'unknown')",
            args: vec![Text(attempt), Text(version), Text(uid), Int(started)],
        },
        Plan {
            sql: "INSERT INTO uploader_permits(attempt,request_hash,consumed) VALUES(?1,?2,0)",
            args: vec![Text(attempt), Text(hash)],
        },
    )
}
#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="UPDATE submission_attempts SET result='no_post',evidence=?5,resolved=?1 WHERE attempt=?2 AND version=?3 AND uid=?4 AND result='unknown'"@,
    p.args@==seq![Int(at),Text(attempt),Text(version),Text(uid),Text(if manual{"original_uid_session_and_operator_review"}else{"pre_submit_barrier"})]))]
pub fn withdraw<'a>(
    at: i64,
    attempt: &'a str,
    version: &'a str,
    uid: &'a str,
    manual: bool,
) -> Plan<'a> {
    let evidence = if manual {
        "original_uid_session_and_operator_review"
    } else {
        "pre_submit_barrier"
    };
    Plan {
        sql: "UPDATE submission_attempts SET result='no_post',evidence=?5,resolved=?1 WHERE attempt=?2 AND version=?3 AND uid=?4 AND result='unknown'",
        args: vec![
            Int(at),
            Text(attempt),
            Text(version),
            Text(uid),
            Text(evidence),
        ],
    }
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Post<'a> {
    pub uid: &'a str,
    pub clip: &'a str,
    pub bvid: &'a str,
    pub aid: Option<&'a str>,
    pub title: &'a str,
    pub at: i64,
    pub target: Option<&'a str>,
}
#[cfg_attr(verus_keep_ghost,verus_spec(plans=>ensures
    plans.0.sql@=="INSERT INTO posts(version,uid,member_id,live_id,clip_id,bvid,aid,title,submitted,season_ok,target) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)"@,
    plans.0.args@==seq![Text(k.version),Text(p.uid),Int(k.member),Text(k.live),Text(p.clip),Text(p.bvid),
        optional(p.aid),Text(p.title),Int(p.at),Int(if p.target.is_none(){1i64}else{0i64}),optional(p.target)],
    plans.1.sql@=="UPDATE submission_attempts SET result='recorded',resolved=?1 WHERE version=?2 AND uid=?3 AND result='unknown'"@,
    plans.1.args@==seq![Int(p.at),Text(k.version),Text(p.uid)]))]
pub fn record<'a>(k: Scope<'a>, p: Post<'a>) -> (Plan<'a>, Plan<'a>) {
    (
        Plan {
            sql: "INSERT INTO posts(version,uid,member_id,live_id,clip_id,bvid,aid,title,submitted,season_ok,target) VALUES(?1,?2,?3,?4,?5,?6,?7,?8,?9,?10,?11)",
            args: vec![
                Text(k.version),
                Text(p.uid),
                Int(k.member),
                Text(k.live),
                Text(p.clip),
                Text(p.bvid),
                nullable(p.aid),
                Text(p.title),
                Int(p.at),
                Int(if p.target.is_none() { 1 } else { 0 }),
                nullable(p.target),
            ],
        },
        Plan {
            sql: "UPDATE submission_attempts SET result='recorded',resolved=?1 WHERE version=?2 AND uid=?3 AND result='unknown'",
            args: vec![Int(p.at), Text(k.version), Text(p.uid)],
        },
    )
}
#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="SELECT s.snapshot,u.request_hash,a.uid,c.member_id,c.live_id,c.version,
             coalesce((SELECT epoch FROM binding_epochs WHERE member_id=c.member_id),0) AS binding
         FROM uploader_permits u JOIN submission_attempts a USING(attempt)
         JOIN review_seals s USING(version) JOIN cut_progress c USING(version)
         JOIN member_accounts m ON m.member_id=c.member_id AND m.uid=a.uid
         WHERE u.attempt=?1 AND a.result='unknown' AND u.consumed=0 AND c.phase='submitting'
         AND s.uid=a.uid AND json_extract(s.snapshot,'$.binding_epoch')=
         coalesce((SELECT epoch FROM binding_epochs WHERE member_id=c.member_id),0)
         AND NOT EXISTS(SELECT 1 FROM posts p WHERE p.version=s.version)"@,
    p.args@==seq![Text(attempt)]))]
pub fn claim(attempt: &str) -> Plan<'_> {
    Plan {
        sql: "SELECT s.snapshot,u.request_hash,a.uid,c.member_id,c.live_id,c.version,
             coalesce((SELECT epoch FROM binding_epochs WHERE member_id=c.member_id),0) AS binding
         FROM uploader_permits u JOIN submission_attempts a USING(attempt)
         JOIN review_seals s USING(version) JOIN cut_progress c USING(version)
         JOIN member_accounts m ON m.member_id=c.member_id AND m.uid=a.uid
         WHERE u.attempt=?1 AND a.result='unknown' AND u.consumed=0 AND c.phase='submitting'
         AND s.uid=a.uid AND json_extract(s.snapshot,'$.binding_epoch')=
         coalesce((SELECT epoch FROM binding_epochs WHERE member_id=c.member_id),0)
         AND NOT EXISTS(SELECT 1 FROM posts p WHERE p.version=s.version)",
        args: vec![Text(attempt)],
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(a=>ensures
    a@==seq!["snapshot","request_hash","uid","member_id","live_id","version","binding"]))]
pub fn claim_columns() -> [&'static str; 7] {
    [
        "snapshot",
        "request_hash",
        "uid",
        "member_id",
        "live_id",
        "version",
        "binding",
    ]
}
