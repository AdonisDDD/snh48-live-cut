//! Rules shared by offline routing, live lookup and post-receipt repair.
use super::fields::Atom;
use super::{
    fields::{self, Fields},
    sql::{
        Plan,
        Value::{Int, Text},
    },
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// A search hint only. Never a binding or a fallback section ID.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==name@+"直播切片"@))]
pub fn suggested_title(name: &str) -> String {
    let mut title = String::new();
    title.push_str(name);
    title.push_str("直播切片");
    title
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn zero(a:Atom)->bool {
        a==Atom::Integer(0) || (fields::string(a).is_some() && fields::string(a).unwrap()@==b"0"@)
    }
    pub open spec fn clear(a:Seq<(&str,Atom)>)->bool {
        &&& (fields::field(a,"season_id")==Atom::Absent || zero(fields::field(a,"season_id")))
        &&& (fields::field(a,"in_season")==Atom::Absent || fields::field(a,"in_season")==Atom::Flag(false))
        &&& fields::field(a,"ugc_season")==Atom::Absent
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==zero(a)))]
fn explicit_zero(a: Atom<'_>) -> bool {
    match a {
        Atom::Integer(0) => true,
        Atom::Text(s) => super::editing::same_bytes(s, b"0"),
        _ => false,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==clear(a@)))]
fn consistent(a: &Fields<'_>) -> bool {
    let id = fields::read(a, "season_id");
    (matches!(id, Atom::Absent) || explicit_zero(id))
        && matches!(
            fields::read(a, "in_season"),
            Atom::Absent | Atom::Flag(false)
        )
        && matches!(fields::read(a, "ugc_season"), Atom::Absent)
}
// Missing IDs are neutral only with a positive creator-side denial. A null,
// malformed field or any contrary observation vetoes both add and waiver.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (clear(detail@) && clear(archive@) && clear(public@) &&
        (fields::field(detail@,"in_season")==Atom::Flag(false) ||
            zero(fields::field(archive@,"season_id")) && zero(fields::field(public@,"season_id"))))))]
pub fn unattached(detail: &Fields<'_>, archive: &Fields<'_>, public: &Fields<'_>) -> bool {
    consistent(detail)
        && consistent(archive)
        && consistent(public)
        && (matches!(fields::read(detail, "in_season"), Atom::Flag(false))
            || explicit_zero(fields::read(archive, "season_id"))
                && explicit_zero(fields::read(public, "season_id")))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (bound && public && !present && free && checked>0 && due>0 && checked>=due)))]
pub fn may_waive(
    bound: bool,
    public: bool,
    present: bool,
    free: bool,
    due: i64,
    checked: i64,
) -> bool {
    bound && public && !present && free && due > 0 && checked >= due
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn identifies(p:Seq<(&str,Atom)>,key:&str,value:&str)->bool {
        let bytes=fields::string(fields::field(p,key));
        bytes.is_some() && spelling(value@,bytes.unwrap()@)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==identifies(p@,key,value)))]
fn matches_field(p: &Fields<'_>, key: &str, value: &str) -> bool {
    match fields::text(fields::read(p, key)) {
        Some(bytes) => same_target(value, bytes),
        None => false,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(identifies(p@,"version",version) && identifies(p@,"bvid",bv) &&
        identifies(p@,"target",target) && identifies(p@,"uid",uid)),
    r.is_some() ==> r.unwrap().sql@=="INSERT INTO season_waiver_checks(version,bvid,target,uid,epoch,checked,missing) VALUES(?,?,?,?,?,?,1)"@ &&
        r.unwrap().args@==seq![Text(version),Text(bv),Text(target),Text(uid),Int(epoch),Int(checked)]))]
pub fn absence<'a>(
    p: &Fields<'_>,
    version: &'a str,
    bv: &'a str,
    target: &'a str,
    uid: &'a str,
    epoch: i64,
    checked: i64,
) -> Option<Plan<'a>> {
    if !matches_field(p, "version", version)
        || !matches_field(p, "bvid", bv)
        || !matches_field(p, "target", target)
        || !matches_field(p, "uid", uid)
    {
        return None;
    }
    Some(Plan {
        sql: "INSERT INTO season_waiver_checks(version,bvid,target,uid,epoch,checked,missing) VALUES(?,?,?,?,?,?,1)",
        args: vec![
            Text(version),
            Text(bv),
            Text(target),
            Text(uid),
            Int(epoch),
            Int(checked),
        ],
    })
}

#[cfg(verus_keep_ghost)]
verus! {
    fn conflicting_membership(detail:&Fields, archive:&Fields, public:&Fields, seen:bool, due:i64, now:i64) {
        let free=unattached(detail,archive,public);
        let write=add(true,seen,free,false,true,true);
        let cancel=may_waive(true,true,seen,free,due,now);
        if write || cancel {
            assert(!seen && clear(detail@) && clear(archive@) && clear(public@));
            assert(fields::field(archive@,"season_id")!=Atom::Null);
            assert(fields::field(detail@,"in_season")!=Atom::Flag(true));
            assert(fields::field(detail@,"in_season")==Atom::Absent ==>
                zero(fields::field(archive@,"season_id")) && zero(fields::field(public@,"season_id")));
        }
        if cancel {assert(0<due<=now);}
    }
}

// Only new receipts whose seal explicitly carries the delay may create work.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<at<=i64::MAX-600), r.is_some() ==> r.unwrap()==at+600))]
pub fn deadline(at: i64) -> Option<i64> {
    if at <= 0 || at > i64::MAX - 600 {
        None
    } else {
        Some(at + 600)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.0.sql@=="INSERT INTO season_tasks(bvid,target,status,reason) VALUES(?1,?2,'pending','wait_10_minutes')"@,
    r.0.args@==seq![Text(bv),Text(target)],
    r.1.sql@=="INSERT INTO season_wakes(version,bvid,next_at) SELECT version,bvid,?3 FROM posts WHERE bvid=?1 AND target=?2 AND season_ok=0"@,
    r.1.args@==seq![Text(bv),Text(target),Int(due)]))]
pub fn schedule<'a>(bv: &'a str, target: &'a str, due: i64) -> (Plan<'a>, Plan<'a>) {
    (
        Plan {
            sql: "INSERT INTO season_tasks(bvid,target,status,reason) VALUES(?1,?2,'pending','wait_10_minutes')",
            args: vec![Text(bv), Text(target)],
        },
        Plan {
            sql: "INSERT INTO season_wakes(version,bvid,next_at) SELECT version,bvid,?3 FROM posts WHERE bvid=?1 AND target=?2 AND season_ok=0",
            args: vec![Text(bv), Text(target), Int(due)],
        },
    )
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(fields::number(fields::field(seal@,"title_format"))==Some(1i64) &&
       fields::number(fields::field(seal@,"season_delay"))==Some(600i64) &&
       fields::string(fields::field(seal@,"target")).is_some() &&
       fields::string(fields::field(seal@,"target")).unwrap()@==target@ &&
       super::edition::destination(target@).is_some())))]
pub fn timed(seal: &Fields<'_>, target: &[u8]) -> bool {
    let Some(t) = fields::text(fields::read(seal, "target")) else {
        return false;
    };
    fields::integer(fields::read(seal, "title_format")) == Some(1)
        && fields::integer(fields::read(seal, "season_delay")) == Some(600)
        && super::editing::same_bytes(t, target)
        && super::edition::target(target).is_some()
}

// Section IDs consist of ASCII digits and one slash. Relate the exact
// SQL text to the bytes read from the seal even for conflicting inputs.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn spelling(s:Seq<char>,b:Seq<u8>)->bool {
        s.len()==b.len() && forall|i:int| 0<=i<b.len() ==>
            #[trigger] b[i]<128 && s[i]==b[i] as char
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==spelling(text@,bytes@)))]
fn same_target(text: &str, bytes: &[u8]) -> bool {
    let chars: Vec<char> = text.chars().collect();
    if chars.len() != bytes.len() {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=bytes.len(),chars@==text@,chars.len()==bytes.len(),
        forall|j:int| 0<=j<i ==> #[trigger] bytes[j]<128 && chars[j]==bytes[j] as char,
        decreases bytes.len()-i))]
    while i < bytes.len() {
        if bytes[i] >= 128 || chars[i] != bytes[i] as char {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<at<=i64::MAX-600 && bv@.len()>0 && spelling(target@,raw@) &&
        fields::number(fields::field(seal@,"title_format"))==Some(1i64) &&
        fields::number(fields::field(seal@,"season_delay"))==Some(600i64) &&
        fields::string(fields::field(seal@,"target")).is_some() &&
        fields::string(fields::field(seal@,"target")).unwrap()@==raw@ &&
        super::edition::destination(raw@).is_some()),
    r.is_some() ==> r.unwrap().0==at+600 &&
        r.unwrap().1.sql@=="INSERT INTO season_tasks(bvid,target,status,reason) VALUES(?1,?2,'pending','wait_10_minutes')"@ &&
        r.unwrap().1.args@==seq![Text(bv),Text(target)] &&
        r.unwrap().2.sql@=="INSERT INTO season_wakes(version,bvid,next_at) SELECT version,bvid,?3 FROM posts WHERE bvid=?1 AND target=?2 AND season_ok=0"@ &&
        r.unwrap().2.args@==seq![Text(bv),Text(target),Int(r.unwrap().0)]))]
pub fn enqueue<'a>(
    seal: &Fields<'_>,
    bv: &'a str,
    target: &'a str,
    raw: &[u8],
    at: i64,
) -> Option<(i64, Plan<'a>, Plan<'a>)> {
    if bv.is_empty() || !same_target(target, raw) || !timed(seal, raw) {
        return None;
    }
    let due = deadline(at)?;
    let (task, wake) = schedule(bv, target, due);
    Some((due, task, wake))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(tasks==1 && timers==1 && next==due && due>0)))]
pub fn registered(tasks: usize, timers: usize, next: i64, due: i64) -> bool {
    tasks == 1 && timers == 1 && next == due && due > 0
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn paired(a:Seq<(&str,Atom)>,b:Seq<(&str,Atom)>,k:&str)->bool {
        let x=fields::string(fields::field(a,k));
        let y=fields::string(fields::field(b,k));
        x.is_some() && y.is_some() && x.unwrap()@.len()>0 && x.unwrap()@==y.unwrap()@
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==paired(a@,b@,k)))]
fn pair(a: &Fields<'_>, b: &Fields<'_>, k: &str) -> bool {
    if let (Some(x), Some(y)) = (
        fields::text(fields::read(a, k)),
        fields::text(fields::read(b, k)),
    ) {
        !x.is_empty() && super::editing::same_bytes(x, y)
    } else {
        false
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==({
    let submitted=fields::number(fields::field(post@,"submitted"));
    let uid=fields::string(fields::field(post@,"uid"));
    &&& submitted.is_some() && 0<submitted.unwrap() && submitted.unwrap()+600<=wake<=now
    &&& member>0 && epoch>=0 && fields::number(fields::field(post@,"member_id"))==Some(member)
    &&& fields::number(fields::field(seal@,"member_id"))==Some(member)
    &&& fields::number(fields::field(seal@,"binding_epoch"))==Some(epoch)
    &&& uid.is_some() && uid.unwrap()@==owner@
    &&& paired(post@,seal@,"uid") && paired(post@,seal@,"version") && paired(post@,seal@,"live_id")
    &&& paired(post@,seal@,"clip_id") && paired(post@,seal@,"title") && paired(post@,seal@,"target")
    &&& fields::number(fields::field(post@,"season_ok"))==Some(0i64)
})))]
pub fn current(
    post: &Fields<'_>,
    seal: &Fields<'_>,
    member: i64,
    owner: &[u8],
    epoch: i64,
    wake: i64,
    now: i64,
) -> bool {
    let Some(at) = fields::integer(fields::read(post, "submitted")) else {
        return false;
    };
    let Some(first) = deadline(at) else {
        return false;
    };
    first <= wake && wake <= now && bound_snapshot(post, seal, member, owner, epoch)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==({
    let uid=fields::string(fields::field(post@,"uid"));
    &&& member>0 && epoch>=0 && fields::number(fields::field(post@,"member_id"))==Some(member)
    &&& fields::number(fields::field(seal@,"member_id"))==Some(member)
    &&& fields::number(fields::field(seal@,"binding_epoch"))==Some(epoch)
    &&& uid.is_some() && uid.unwrap()@==owner@
    &&& paired(post@,seal@,"uid") && paired(post@,seal@,"version") && paired(post@,seal@,"live_id")
    &&& paired(post@,seal@,"clip_id") && paired(post@,seal@,"title") && paired(post@,seal@,"target")
    &&& fields::number(fields::field(post@,"season_ok"))==Some(0i64)
})))]
pub fn bound_snapshot(
    post: &Fields<'_>,
    seal: &Fields<'_>,
    member: i64,
    owner: &[u8],
    epoch: i64,
) -> bool {
    let Some(uid) = fields::text(fields::read(post, "uid")) else {
        return false;
    };
    member > 0
        && epoch >= 0
        && fields::integer(fields::read(post, "member_id")) == Some(member)
        && fields::integer(fields::read(seal, "member_id")) == Some(member)
        && fields::integer(fields::read(seal, "binding_epoch")) == Some(epoch)
        && super::editing::same_bytes(uid, owner)
        && pair(post, seal, "uid")
        && pair(post, seal, "version")
        && pair(post, seal, "live_id")
        && pair(post, seal, "clip_id")
        && pair(post, seal, "title")
        && pair(post, seal, "target")
        && fields::integer(fields::read(post, "season_ok")) == Some(0)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(timed && current && pending && !waived && !edited && !rejected)))]
pub fn wake_allowed(
    timed: bool,
    current: bool,
    pending: bool,
    waived: bool,
    edited: bool,
    rejected: bool,
) -> bool {
    timed && current && pending && !waived && !edited && !rejected
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(requested && (!timed || (due && visible && !pending)))))]
pub fn permit(requested: bool, timed: bool, due: bool, visible: bool, pending: bool) -> bool {
    requested && (!timed || (due && visible && !pending))
}

// The final observation is a separate read inside the intent transaction.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(paired(post@,prior@,"bvid") && paired(post@,prior@,"uid") &&
        paired(post@,prior@,"snapshot") && paired(post@,prior@,"version") &&
        paired(post@,prior@,"target") && paired(post@,prior@,"title") &&
        fields::string(fields::field(post@,"state")).is_some() &&
        fields::string(fields::field(post@,"state")).unwrap()@==b"public"@ &&
        fields::string(fields::field(post@,"aid")).is_some() &&
        fields::string(fields::field(post@,"aid")).unwrap()@==aid@ && aid.len()>0 &&
        fields::number(fields::field(post@,"public_ok"))==Some(1i64) &&
        fields::number(fields::field(post@,"zone_ok"))==Some(1i64) &&
        fields::number(fields::field(post@,"statement_ok"))==Some(1i64))))]
pub fn ready(post: &Fields<'_>, prior: &Fields<'_>, aid: &[u8]) -> bool {
    let Some(id) = fields::text(fields::read(post, "aid")) else {
        return false;
    };
    let Some(status) = fields::text(fields::read(post, "state")) else {
        return false;
    };
    pair(post, prior, "bvid")
        && pair(post, prior, "uid")
        && pair(post, prior, "snapshot")
        && pair(post, prior, "version")
        && pair(post, prior, "target")
        && pair(post, prior, "title")
        && !aid.is_empty()
        && super::editing::same_bytes(id, aid)
        && super::editing::same_bytes(status, b"public")
        && fields::integer(fields::read(post, "public_ok")) == Some(1)
        && fields::integer(fields::read(post, "zone_ok")) == Some(1)
        && fields::integer(fields::read(post, "statement_ok")) == Some(1)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(preferred.is_some() || cached.len()==1),
    preferred.is_some() ==> r==preferred,
    preferred.is_none() && cached.len()==1 ==> r==Some(cached[0])))]
pub fn default_route<'a>(preferred: Option<&'a str>, cached: &[&'a str]) -> Option<&'a str> {
    if preferred.is_some() {
        preferred
    } else if cached.len() == 1 {
        Some(cached[0])
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(saved==1 && changed==1 && deleted==1 && confirmed)))]
pub fn waived(saved: usize, changed: usize, deleted: usize, confirmed: bool) -> bool {
    saved == 1 && changed == 1 && deleted == 1 && confirmed
}

#[cfg(verus_keep_ghost)]
verus! {
    fn waiver_evidence(p:&Fields,s:&Fields,member:i64,uid:&str,epoch:i64,target:&str,bv:&str,version:&str,
        detail:&Fields,archive:&Fields,public:&Fields,visible:bool,present:bool,due:i64,checked:i64,
        saved:usize,changed:usize,deleted:usize,read_back:bool) {
        let owner=fields::text(fields::read(p,"uid"));
        if let Some(owner)=owner {
            let bound=bound_snapshot(p,s,member,owner,epoch);
            let free=unattached(detail,archive,public);
            if may_waive(bound,visible,present,free,due,checked) && waived(saved,changed,deleted,read_back) {
                let Some(q)=absence(p,version,bv,target,uid,epoch,checked) else { return; };
                assert(spelling(uid@,owner@) && identifies(p@,"bvid",bv));
                assert(identifies(p@,"version",version) && identifies(p@,"target",target));
                assert(q.args@==seq![Text(version),Text(bv),Text(target),Text(uid),Int(epoch),Int(checked)]);
                assert(0<due<=checked && visible && !present && free && clear(public@) && clear(archive@));
                assert(paired(p@,s@,"uid") && paired(p@,s@,"version") && paired(p@,s@,"target"));
                assert(fields::number(fields::field(s@,"binding_epoch"))==Some(epoch));
                assert(saved==1 && changed==1 && deleted==1 && read_back);
            }
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==if timeout{"season_add_timeout"@}
    else if exited{"season_add_command_failed"@}else{"season_add_unconfirmed"@}))]
pub fn failure(timeout: bool, exited: bool) -> &'static str {
    if timeout {
        "season_add_timeout"
    } else if exited {
        "season_add_command_failed"
    } else {
        "season_add_unconfirmed"
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    fn write_order(seal:&Fields,bv:&str,target:&str,raw:&[u8],at:i64,
                   tasks:usize,timers:usize,read:i64,committed:bool)
    {
        if let Some((due,task,wake))=enqueue(seal,bv,target,raw,at){
            if registered(tasks,timers,read,due) && committed {
                assert(task.args[0]==wake.args[0] && task.args[1]==wake.args[1]);
                assert(wake.args[2]==Int(read));
                assert(read==at+600 && tasks==1 && timers==1);
                assert(fields::number(fields::field(seal@,"title_format"))==Some(1i64));
                assert(fields::string(fields::field(seal@,"target")).unwrap()@==raw@);
                assert(spelling(target@,fields::string(fields::field(seal@,"target")).unwrap()@));
                assert(task.args[1]==Text(target) && wake.args[0]==Text(bv));
            }
        }
    }
    // Compose the actual timer checks with moderation and the one-write gate.
    // No relationship between two observations of the account is presumed.
    fn timer_safety(post:&Fields,seal:&Fields,member:i64,owner:&[u8],epoch:i64,target:&[u8],
        wake:i64,now:i64,waiting:bool,waiver:bool,edit:bool,identity:bool,reviewing:bool,
        published:bool,rejected:bool,public:bool,zone:bool,statement:bool,seen:bool,
        free:bool,busy:bool,original:bool){
        let current=current(post,seal,member,owner,epoch,wake,now);
        let scheduled=timed(seal,target);
        let eligible=wake_allowed(scheduled,current,waiting,waiver,edit,rejected);
        let (visible,_,pending)=super::audit_result(identity,reviewing,published,rejected,public,zone,statement);
        let allowed=permit(eligible,scheduled,true,visible,pending);
        if add(allowed,seen,free,busy,original,identity){
            assert(fields::number(fields::field(post@,"submitted")).unwrap()+600<=now);
            assert(fields::number(fields::field(seal@,"binding_epoch"))==Some(epoch));
            assert(fields::number(fields::field(seal@,"season_delay"))==Some(600i64));
            assert(paired(post@,seal@,"target") && paired(post@,seal@,"title"));
            assert(identity && published && public && zone && statement && original && !reviewing);
            assert(!rejected && !waiver && !edit && !busy && !seen && free && waiting);
        }
    }
    fn waiver_atomic(rows:&[(usize,usize,usize,bool)],commit:bool){
        let mut i=0usize;
        while i<rows.len()
            invariant i<=rows.len(),forall|j:int|0<=j<i ==> #[trigger] rows[j]==(1usize,1usize,1usize,true)
            decreases rows.len()-i
        {
            let (a,b,c,d)=rows[i];
            if !waived(a,b,c,d){return}
            i+=1;
        }
        if commit {assert forall|k:int|0<=k<rows.len() implies #[trigger] rows[k].3 by {}}
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Route<'a> {
    pub member: i64,
    pub uid: &'a str,
    pub epoch: i64,
    pub season: &'a str,
    pub part: &'a str,
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(confirmed && named && a.member>0 &&
    a.member==b.member && a.uid@==b.uid@ && a.uid@.len()>0 && a.epoch>=0 && a.epoch==b.epoch &&
    a.season@==b.season@ && a.part@==b.part@ && a.season@.len()>0 && a.part@.len()>0)))]
pub fn reuse(a: Route, b: Route, confirmed: bool, named: bool) -> bool {
    confirmed
        && named
        && a.member > 0
        && a.member == b.member
        && !a.uid.is_empty()
        && a.uid == b.uid
        && a.epoch >= 0
        && a.epoch == b.epoch
        && !a.season.is_empty()
        && a.season == b.season
        && !a.part.is_empty()
        && a.part == b.part
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(owner && season && named && matches==1 && episodes && parent)))]
pub fn verified(
    owner: bool,
    season: bool,
    named: bool,
    matches: usize,
    episodes: bool,
    parent: bool,
) -> bool {
    owner && season && named && matches == 1 && episodes && parent
}

// A match anywhere else vetoes both a write and an absence receipt.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(selected.is_some() && forall|i:int| 0<=i<others.len() ==> !#[trigger] others@[i]),
    r.is_some() ==> r==selected))]
pub fn placement(selected: Option<bool>, others: &[bool]) -> Option<bool> {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=others.len(),forall|j:int| 0<=j<i ==> !#[trigger] others@[j],
        decreases others.len()-i))]
    while i < others.len() {
        if others[i] {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!(forall|j:int| 0<=j<others.len() ==> !#[trigger] others@[j]));}
            return None;
        }
        i += 1;
    }
    selected
}

#[cfg(verus_keep_ghost)]
verus! {
    fn all_sections(selected:Option<bool>,others:&[bool],detail:&Fields,archive:&Fields,
                    public:&Fields,due:i64,now:i64) {
        let Some(present)=placement(selected,others) else {return;};
        let free=unattached(detail,archive,public);
        let send=add(true,present,free,false,true,true);
        let waive=may_waive(true,true,present,free,due,now);
        if send || waive {
            assert(selected==Some(false) && free);
            assert forall|i:int| 0<=i<others.len() implies !#[trigger] others@[i] by {}
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(!previous && (object!=array) && complete)))]
pub fn payload(previous: bool, object: bool, array: bool, complete: bool) -> bool {
    !previous && (object != array) && complete
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(authorized && !present && unattached && !in_flight && original && identity)))]
pub fn add(
    authorized: bool,
    present: bool,
    unattached: bool,
    in_flight: bool,
    original: bool,
    identity: bool,
) -> bool {
    authorized && !present && unattached && !in_flight && original && identity
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r@=="verified"@)==observed,
    (r@=="uncertain"@)==(!observed && (sent || previously_confirmed)),
    (r@=="pending"@)==(!observed && !sent && !previously_confirmed)))]
pub fn resolve(observed: bool, sent: bool, previously_confirmed: bool) -> &'static str {
    if observed {
        "verified"
    } else if sent || previously_confirmed {
        "uncertain"
    } else {
        "pending"
    }
}

// A terminal episode observation can complete a task even if the CLI failed.
// Any possibly sent add stays locked until a positive observation.
#[cfg(verus_keep_ghost)]
verus! {
    fn retries(events:&[(bool,bool,bool,bool)]){
        let mut i=0usize;
        let mut calls=0usize;
        let mut busy=false;
        let mut verified=false;
        while i<events.len()
            invariant i<=events.len(), calls<=1, calls>0 ==> busy || verified
            decreases events.len()-i
        {
            let (allowed,seen,free,same)=events[i];
            let send=add(allowed,seen,free,busy||verified,same,same);
            if send{calls+=1;}
            let state=resolve(seen,busy || send,verified);
            busy=state=="uncertain";
            verified=state=="verified";
            i+=1;
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let b=bv.is_some() && bv.unwrap()@==wanted@;
    let a=aid.is_some() && aid.unwrap()@==expected@;
    &&& r.is_some()==((bv.is_some() || aid.is_some()) && (!(a||b) ||
        (!found && (bv.is_none() || b) && (aid.is_none() || a))))
    &&& r.is_some() ==> r.unwrap()==(found || a || b)
})))]
pub fn membership(
    found: bool,
    bv: Option<&str>,
    aid: Option<&str>,
    wanted: &str,
    expected: &str,
) -> Option<bool> {
    if bv.is_none() && aid.is_none() {
        return None;
    }
    let b = matches!(bv,Some(v) if v==wanted);
    let a = matches!(aid,Some(v) if v==expected);
    if !a && !b {
        return Some(found);
    }
    if found || bv.is_some() && !b || aid.is_some() && !a {
        return None;
    }
    Some(true)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Role {
    Upload,
    Lookup,
    Add,
}
#[cfg_attr(verus_keep_ghost,verus_spec(name=>ensures
    (name@=="upload.json"@)==(role==Role::Upload),
    (name@=="query.json"@)==(role==Role::Lookup),
    (name@=="addition.json"@)==(role==Role::Add)))]
pub fn filename(role: Role) -> &'static str {
    match role {
        Role::Upload => "upload.json",
        Role::Lookup => "query.json",
        Role::Add => "addition.json",
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==frozen@))]
pub fn isolate(frozen: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(frozen);
    bytes
}

#[cfg(verus_keep_ghost)]
verus! {
    fn separate(input:&[u8],other:Role,modified:Vec<u8>)
        requires other!=Role::Upload
    {
        let posting=filename(Role::Upload);
        let auxiliary=filename(other);
        let primary=isolate(input);
        let mut copy=isolate(input);
        proof{assert(primary@==copy@);}
        copy=modified;
        proof{assert(posting@!=auxiliary@ && primary@==input@ && copy@==modified@);}
    }
}
