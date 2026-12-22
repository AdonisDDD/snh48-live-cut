//! Re-read the seal by key at the last gate, inside the writer transaction.
//! The channel supplies database observations, never an aggregate permission.
use super::editing::same_bytes;
use super::fields::{self, Atom, Fields, read, same};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Attempt<'a> {
    pub phase: super::Phase,
    pub member: i64,
    pub active: i64,
    pub live: i64,
    pub version: &'a [u8],
    pub requested: &'a [u8],
    pub account: &'a [u8],
    pub pos: usize,
    pub total: usize,
    pub epoch: i64,
    pub snapshot: bool,
    pub sealed: bool,
    pub consumed: bool,
    pub receipt: bool,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Run<'a> {
    pub member: i64,
    pub live: i64,
    pub first: usize,
    pub inputs: Vec<&'a [u8]>,
    pub topics: Vec<Atom<'a>>,
    pub owner: &'a [u8],
    pub target: &'a [u8],
    pub scope: &'a [u8],
    pub persisted: &'a [u8],
    pub mode: &'a str,
    pub requested: bool,
    pub epoch: i64,
    pub config: bool,
    pub files: bool,
}
#[cfg(verus_keep_ghost)]
verus! {
    use super::fields::{field,identical,string};
    pub open spec fn confirmed(a:Atom,b:Atom)->bool{
        (a==Atom::Absent && b==Atom::Null) || identical(a,b)
    }
    pub open spec fn scoped(o:Seq<(&str,Atom)>,s:Attempt,d:Run)->bool{
        &&& d.member==s.member && d.live==s.live && d.member>0 && d.live>0
        &&& 0<d.first<=s.pos<=s.total && d.inputs@.len()==s.total && d.topics@.len()==s.total
        &&& d.mode@=="direct"@ && d.requested && d.epoch==s.epoch
        &&& d.config && d.files && d.scope.len()>0 && d.persisted@==d.scope@
        &&& identical(field(o,"uid"),Atom::Text(d.owner))
        &&& identical(field(o,"target"),Atom::Text(d.target))
        &&& identical(field(o,"cast_digest"),Atom::Text(d.inputs@[s.pos-1]))
        &&& confirmed(field(o,"keyword_review"),d.topics@[s.pos-1])
        &&& field(o,"revision_of")==Atom::Absent
    }
    pub open spec fn current(o:Seq<(&str,Atom)>,s:Attempt)->bool{
        let l=string(field(o,"live_id"));
        &&& field(o,"member_id")==Atom::Integer(s.member)
        &&& l.is_some() && super::codec::canonical(l.unwrap()@)
        &&& super::decimal_value(l.unwrap()@,l.unwrap().len() as nat)==s.live
        &&& s.phase==super::Phase::Review && s.active==s.member && s.member>0
        &&& s.version@==s.requested@ && identical(field(o,"version"),Atom::Text(s.version))
        &&& identical(field(o,"uid"),Atom::Text(s.account)) && s.snapshot && s.sealed
        &&& s.epoch>=0 && field(o,"binding_epoch")==Atom::Integer(s.epoch)
        &&& !s.consumed && !s.receipt
    }
    pub open spec fn automatic(w:Atom)->bool{
        string(w).is_some() && string(w).unwrap()@==seq![100u8,105,114,101,99,116]
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==confirmed(a,b)))]
fn checked(a: Atom<'_>, b: Atom<'_>) -> bool {
    matches!((a, b), (Atom::Absent, Atom::Null)) || same(a, b)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(current(o@,s) &&
        (if run.is_some(){automatic(field(o@,"workflow")) && scoped(o@,s,run.unwrap())}
         else {field(o@,"workflow")==Atom::Absent})),
    r && run.is_some() ==> run.unwrap().member==s.member && run.unwrap().live==s.live &&
        run.unwrap().requested && !s.consumed && !s.receipt && s.pos>=run.unwrap().first))]
pub fn permit(o: &Fields<'_>, s: Attempt<'_>, run: Option<Run<'_>>) -> bool {
    let workflow = read(o, "workflow");
    let direct = match workflow {
        Atom::Absent => false,
        Atom::Text(w) if same_bytes(w, &[100, 105, 114, 101, 99, 116]) => true, // ASCII "direct"
        _ => return false,
    };
    let Some(live) = fields::text(read(o, "live_id")) else {
        return false;
    };
    if fields::integer(read(o, "member_id")) != Some(s.member)
        || !super::plan_member(live, s.live)
        || !same(read(o, "version"), Atom::Text(s.version))
    {
        return false;
    }
    let Some(approved) = fields::integer(read(o, "binding_epoch")) else {
        return false;
    };
    let submission = super::Submission {
        phase: s.phase,
        member: s.member,
        active: s.active,
        version: same_bytes(s.version, s.requested),
        snapshot: s.snapshot,
        sealed: s.sealed,
        account: same(read(o, "uid"), Atom::Text(s.account)),
        epoch: s.epoch,
        approved,
        consumed: s.consumed,
        receipt: s.receipt,
        direct,
        repair: !matches!(read(o, "revision_of"), Atom::Absent),
    };
    let evidence = if let Some(d) = run {
        let range = super::DirectScope {
            member: d.member,
            live: d.live,
            first: d.first,
            inputs: d.inputs.len(),
            topics: d.topics.len(),
        };
        let Some(i) = super::direct_index(range, s.member, s.live, s.pos, s.total) else {
            return false;
        };
        Some(super::DirectEvidence {
            enabled: d.mode == "direct",
            requested: d.requested,
            epoch: d.epoch,
            owner: same(read(o, "uid"), Atom::Text(d.owner)),
            config: d.config,
            target: same(read(o, "target"), Atom::Text(d.target)),
            persisted: !d.scope.is_empty() && same_bytes(d.scope, d.persisted),
            files: d.files,
            inputs: same(read(o, "cast_digest"), Atom::Text(d.inputs[i])),
            topics: checked(read(o, "keyword_review"), d.topics[i]),
        })
    } else {
        None
    };
    super::can_submit(submission, evidence)
}

#[cfg(verus_keep_ghost)]
verus! {
    // An actual accepting run with independently variable consent, receipt
    // and keyword observations. The sealed evidence is deliberately unordered.
    #[verifier::rlimit(24)]
    fn usable(requested:bool,used:bool,receipt:bool,key:&[u8],observed:&[u8],epoch:i64){
        let uid:&[u8]=&[55u8];
        let version:&[u8]=&[118u8];
        let digest:&[u8]=&[100u8];
        let scope:&[u8]=&[115u8];
        let target:&[u8]=&[116u8];
        let items:&Fields=&[
            ("binding_epoch",Atom::Integer(3)),("cast_digest",Atom::Text(digest)),
            ("live_id",Atom::Text(&[52u8,50])),("version",Atom::Text(version)),
            ("uid",Atom::Text(uid)),("target",Atom::Text(target)),
            ("keyword_review",Atom::Text(observed)),("member_id",Atom::Integer(7)),
            ("workflow",Atom::Text(&[100u8,105,114,101,99,116]))];
        let s=Attempt{phase:super::Phase::Review,member:7,active:7,live:42,version,requested:version,
            account:uid,pos:1,total:1,epoch:3,snapshot:true,sealed:true,consumed:used,receipt};
        let mut inputs=Vec::new();
        inputs.push(digest);
        let mut topics=Vec::new();
        topics.push(Atom::Text(key));
        let d=Run{member:7,live:42,first:1,inputs,topics,owner:uid,target,scope,
            persisted:scope,mode:"direct",requested,epoch,config:true,files:true};
        let granted=super::protocol::issue(super::protocol::State::Review,items,s,Some(d));
        let allowed=granted.is_some();
        proof{
            reveal_strlit("binding_epoch");reveal_strlit("cast_digest");reveal_strlit("live_id");
            reveal_strlit("version");reveal_strlit("uid");reveal_strlit("target");
            reveal_strlit("keyword_review");reveal_strlit("member_id");reveal_strlit("workflow");
            reveal_strlit("revision_of");reveal_with_fuel(fields::get,12);
            reveal_with_fuel(super::decimal_value,4);
            assert(super::codec::canonical(seq![52u8,50]));
            assert(field(items@,"revision_of")==Atom::Absent);
        }
        assert(allowed==(requested && !used && !receipt && epoch==3 && key.len()>0 && key@==observed@));
        if allowed{
            let files:&Fields=&[("视频.mp4",Atom::Text(digest)),("封面.jpg",Atom::Text(scope))];
            let next=super::protocol::spend(granted.unwrap(),items,files,super::protocol::Upload{
                member:7,live:&[52u8,50],version,owner:uid,session:uid,epoch:3,
                video:digest,cover:scope,request:target,approved:target,submit:true,
                login_flag:"--user-cookie",submit_flag:"--submit",
            });
            assert(next==Some(super::protocol::State::Used));
        }
    }
}
