//! Observations from adapters. Never infer missing evidence from the requested operation.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const READ_VERSION: &str = "PRAGMA user_version";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const MEMBERS: &str = "data/members.sqlite3";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const ADD_PROFILE: &str = "INSERT INTO members(source_row, profile) VALUES (?,?)";

// The snapshot ordinal is one-based. Only the document supplies the ID.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires index<usize::MAX,
    ensures r.0==index+1,r.1==document))]
pub fn profile_row<T>(index: usize, document: T) -> (usize, T) {
    (index + 1, document)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.sql@=="SELECT id,owner_name,group_name,team FROM members
   WHERE CASE WHEN ?1 IS NULL THEN owner_name=?2 ELSE id=?1 END"@,
    r.args@==seq![match id {Some(n)=>super::sql::Value::Int(n),None=>super::sql::Value::Null},
        super::sql::Value::Text(key)]))]
pub fn member_query(key: &str, id: Option<i64>) -> super::sql::Plan<'_> {
    use super::sql::{Plan, Value};
    let selector = match id {
        Some(n) => Value::Int(n),
        None => Value::Null,
    };
    Plan {
        sql: "SELECT id,owner_name,group_name,team FROM members
   WHERE CASE WHEN ?1 IS NULL THEN owner_name=?2 ELSE id=?1 END",
        args: vec![selector, Value::Text(key)],
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    use super::sql::{Plan,Value};
    pub proof fn independent_files()
        ensures MEMBERS@=="data/members.sqlite3"@, MEMBERS@!="data/recordings.sqlite3"@,
            ADD_PROFILE@=="INSERT INTO members(source_row, profile) VALUES (?,?)"@
    {
        reveal_strlit("data/members.sqlite3");
        reveal_strlit("data/recordings.sqlite3");
    }

    pub enum Property { Id(i64), Label(Seq<char>), InGroup(bool), Null }
    pub type Document=Map<Seq<char>,Property>;
    pub type Person=(i64,Seq<char>,Seq<char>,Option<Seq<char>>);
    pub open spec fn value(doc:Document,name:Seq<char>)->Property {
        if doc.contains_key(name) {doc[name]} else {Property::Null}
    }
    pub open spec fn label(s:Seq<char>)->bool {
        (exists|i:int|0<=i<s.len() && #[trigger] s[i]!=' ') &&
            (forall|i:int|0<=i<s.len() ==> #[trigger] s[i]!='\0')
    }
    pub open spec fn generated(doc:Document)->Option<(Person,i64)> {
        let id=value(doc,"id"@);
        let name=value(doc,"ownerName"@);
        let group=value(doc,"groupName"@);
        let team=value(doc,"team"@);
        let active=value(doc,"isInGroup"@);
        match (id,name,group,active) {
            (Property::Id(n),Property::Label(a),Property::Label(g),Property::InGroup(b))=>
                if label(a) && label(g) {
                    let flag=if b {1i64} else {0i64};
                    match team {
                        Property::Null=>Some(((n,a,g,None),flag)),
                        Property::Label(t)=>Some(((n,a,g,Some(t)),flag)),
                        _=>None,
                    }
                } else {None},
            _=>None,
        }
    }
    pub open spec fn matches_member(p:Plan,r:Person)->bool {
        p.args@.len()==2 && match (p.args@[0],p.args@[1]) {
            (Value::Int(n),Value::Text(_))=>n==r.0,
            (Value::Null,Value::Text(name))=>name@==r.1,
            _=>false,
        }
    }
    // Model the ID-bearing rows consumed by resolve_in. Optional team
    // and an omitted team select the same nullable SQL column.
    pub proof fn initial_profile(doc:Document,n:i64,a:Seq<char>,g:Seq<char>,b:bool,
        team:Option<Seq<char>>,key:&str,p:Plan)
        requires n>0,label(a),label(g),value(doc,"id"@)==Property::Id(n),
            value(doc,"ownerName"@)==Property::Label(a),value(doc,"groupName"@)==Property::Label(g),
            value(doc,"isInGroup"@)==Property::InGroup(b),
            value(doc,"team"@)==match team {Some(t)=>Property::Label(t),None=>Property::Null},
            p.sql@=="SELECT id,owner_name,group_name,team FROM members
   WHERE CASE WHEN ?1 IS NULL THEN owner_name=?2 ELSE id=?1 END"@,
            p.args@==seq![Value::Int(n),Value::Text(key)]
        ensures generated(doc)==Some(((n,a,g,team),if b {1i64} else {0i64})),
            matches_member(p,generated(doc).unwrap().0),
            forall|other:Person| other.0!=n ==> !#[trigger] matches_member(p,other)
    {
        match team { Some(_)=>{},None=>{} }
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const RECORDINGS: &str = "CREATE TABLE IF NOT EXISTS recordings(
        live_id TEXT PRIMARY KEY NOT NULL, member_id INTEGER NOT NULL, member TEXT NOT NULL,
        started_at TEXT NOT NULL, kind TEXT NOT NULL, title TEXT NOT NULL,
        duration_sec INTEGER, filename TEXT NOT NULL,
        status TEXT NOT NULL DEFAULT 'missing' CHECK(status IN ('missing','downloaded','invalid','failed')),
        source_path TEXT, checked_at TEXT,
        CHECK((status='downloaded')=(source_path IS NOT NULL))
    );
    CREATE TABLE IF NOT EXISTS verified_media(
        live_id TEXT PRIMARY KEY REFERENCES recordings(live_id),
        size_bytes INTEGER NOT NULL, duration_ms INTEGER NOT NULL,
        playlist_ms INTEGER NOT NULL, segments INTEGER NOT NULL);
    CREATE INDEX IF NOT EXISTS by_member ON recordings(member,started_at);";

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn connected<R,T,E,M:FnOnce(R,&str)->Result<(),E>,O:FnOnce(R,&str)->Result<T,E>>(
        root:R,mkdir:M,open:O,out:Result<T,E>)->bool {
        exists|dir:Result<(),E>| #[trigger] mkdir.ensures((root,"data"),dir) &&
            match dir {
                Err(e)=>out==Err(e),
                Ok(())=>open.ensures((root,"data/recordings.sqlite3"),out),
            }
    }

    #[verifier::prophetic]
    pub open spec fn initialized<T,E,Q:FnOnce(&T,&str,usize)->Result<i64,E>,B:FnOnce()->E,
        X:FnOnce(&T,&str)->Result<(),E>,F:FnOnce(&T)->Result<(),E>>(
        db:&T,read:Q,unsupported:B,create:X,migrate:F,out:Result<(),E>)->bool {
        exists|v:Result<i64,E>| #[trigger] read.ensures((db,READ_VERSION,0usize),v) &&
            match v {
                Err(e)=>out==Err(e),
                Ok(n)=>if 0<=n<=2 {
                    exists|ddl:Result<(),E>| #[trigger] create.ensures((db,RECORDINGS),ddl) &&
                        match ddl {
                            Err(e)=>out==Err(e),
                            Ok(())=>migrate.ensures((db,),out),
                        }
                } else {
                    out.is_err() && unsupported.ensures((),out.unwrap_err())
                },
            }
    }
}

// A fresh directory does not imply that opening its database succeeds.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    mkdir.requires((root,"data")),open.requires((root,"data/recordings.sqlite3")),
    ensures connected(root,mkdir,open,out),
        out.is_ok() ==> mkdir.ensures((root,"data"),Ok(())) &&
            open.ensures((root,"data/recordings.sqlite3"),out),
        (forall|r:Result<(),E>| #[trigger] mkdir.ensures((root,"data"),r) ==> r.is_ok()) ==>
            open.ensures((root,"data/recordings.sqlite3"),out)))]
pub fn connect_recordings<R: Copy, T, E, M, O>(root: R, mkdir: M, open: O) -> Result<T, E>
where
    M: FnOnce(R, &str) -> Result<(), E>,
    O: FnOnce(R, &str) -> Result<T, E>,
{
    let dir = mkdir(root, "data");
    #[cfg(verus_keep_ghost)]
    proof! {assert(mkdir.ensures((root,"data"),dir));}
    dir?;
    open(root, "data/recordings.sqlite3")
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    read.requires((db,READ_VERSION,0usize)),unsupported.requires(()),
    create.requires((db,RECORDINGS)),migrate.requires((db,)),
    ensures initialized(db,read,unsupported,create,migrate,out),
        out.is_ok() ==> (exists|v:i64| 0<=v<=2 &&
            #[trigger] read.ensures((db,READ_VERSION,0usize),Ok(v))) &&
            create.ensures((db,RECORDINGS),Ok(())) && migrate.ensures((db,),Ok(()))))]
pub fn initialize_recordings<T, E, Q, B, X, F>(
    db: &T,
    read: Q,
    unsupported: B,
    create: X,
    migrate: F,
) -> Result<(), E>
where
    Q: FnOnce(&T, &str, usize) -> Result<i64, E>,
    B: FnOnce() -> E,
    X: FnOnce(&T, &str) -> Result<(), E>,
    F: FnOnce(&T) -> Result<(), E>,
{
    let observed = read(db, READ_VERSION, 0);
    #[cfg(verus_keep_ghost)]
    proof! {assert(read.ensures((db,READ_VERSION,0usize),observed));}
    let version = observed?;
    if !super::readable_schema(version) {
        return Err(unsupported());
    }
    let ddl = create(db, RECORDINGS);
    #[cfg(verus_keep_ghost)]
    proof! {assert(create.ensures((db,RECORDINGS),ddl));}
    ddl?;
    let result = migrate(db);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(read.ensures((db,READ_VERSION,0usize),Ok(version)));
        assert(ddl =~= Ok(()));
        assert(migrate.ensures((db,),result));
        if let Ok(value)=result {
            assert(value =~= ());
            assert(migrate.ensures((db,),Ok(())));
        }
    }
    result
}

#[cfg(verus_keep_ghost)]
verus! {
    // Constrain only the new file and its base schema. The caller still
    // has to establish the outcome of the subsequent work transaction.
    #[verifier::prophetic]
    pub open spec fn fresh_file<R,T,E,M:FnOnce(R,&str)->Result<(),E>,O:FnOnce(R,&str)->Result<T,E>,
        Q:FnOnce(&T,&str,usize)->Result<i64,E>,X:FnOnce(&T,&str)->Result<(),E>>(
        root:R,db:T,mkdir:M,open:O,read:Q,create:X)->bool {
        &&& forall|r:Result<(),E>| #[trigger] mkdir.ensures((root,"data"),r) ==> r==Ok(())
        &&& forall|r:Result<T,E>| #[trigger] open.ensures((root,"data/recordings.sqlite3"),r) ==> r==Ok(db)
        &&& forall|r:Result<i64,E>| #[trigger] read.ensures((&db,READ_VERSION,0usize),r) ==> r==Ok(0)
        &&& forall|r:Result<(),E>| #[trigger] create.ensures((&db,RECORDINGS),r) ==> r==Ok(())
    }
}

// Keep the connection local until all initialization on that connection
// has succeeded. Each effect is consumed at most once.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    mkdir.requires((root,"data")),open.requires((root,"data/recordings.sqlite3")),
    forall|db:&T| #[trigger] read.requires((db,READ_VERSION,0usize)),
    unsupported.requires(()),
    forall|db:&T| #[trigger] create.requires((db,RECORDINGS)),
    forall|db:&T| #[trigger] migrate.requires((db,)),
    ensures (exists|conn:Result<T,E>| #[trigger] connected(root,mkdir,open,conn) &&
        match conn {
            Err(e)=>out==Err(e),
            Ok(db)=>match out {
                Err(e)=>initialized(&db,read,unsupported,create,migrate,Err(e)),
                Ok(returned)=>returned==db && initialized(&db,read,unsupported,create,migrate,Ok(())),
            }
        }),
        (forall|db:T| #[trigger] fresh_file(root,db,mkdir,open,read,create) ==>
            mkdir.ensures((root,"data"),Ok(())) &&
            open.ensures((root,"data/recordings.sqlite3"),Ok(db)) &&
            read.ensures((&db,READ_VERSION,0usize),Ok(0)) &&
            create.ensures((&db,RECORDINGS),Ok(())) &&
            match out {
                Ok(d)=>d==db && migrate.ensures((&db,),Ok(())),
                Err(e)=>migrate.ensures((&db,),Err(e)),
            }),
        if let Ok(db)=out {
            &&& mkdir.ensures((root,"data"),Ok(()))
            &&& open.ensures((root,"data/recordings.sqlite3"),Ok(db))
            &&& exists|v:i64| 0<=v<=2 && #[trigger] read.ensures((&db,READ_VERSION,0usize),Ok(v))
            &&& create.ensures((&db,RECORDINGS),Ok(()))
            &&& migrate.ensures((&db,),Ok(()))
        } else { true }))]
pub fn open_recordings<R: Copy, T, E, M, O, Q, B, X, F>(
    root: R,
    mkdir: M,
    open: O,
    read: Q,
    unsupported: B,
    create: X,
    migrate: F,
) -> Result<T, E>
where
    M: FnOnce(R, &str) -> Result<(), E>,
    O: FnOnce(R, &str) -> Result<T, E>,
    Q: FnOnce(&T, &str, usize) -> Result<i64, E>,
    B: FnOnce() -> E,
    X: FnOnce(&T, &str) -> Result<(), E>,
    F: FnOnce(&T) -> Result<(), E>,
{
    let conn = connect_recordings(root, mkdir, open);
    #[cfg(verus_keep_ghost)]
    proof! {assert(connected(root,mkdir,open,conn));}
    let db = conn?;
    let setup = initialize_recordings(&db, read, unsupported, create, migrate);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(initialized(&db,read,unsupported,create,migrate,setup));
        assert forall|d:T| #[trigger] fresh_file(root,d,mkdir,open,read,create) implies
            d==db && read.ensures((&d,READ_VERSION,0usize),Ok(0)) &&
            create.ensures((&d,RECORDINGS),Ok(())) && migrate.ensures((&d,),setup) by {
            assert(open.ensures((root,"data/recordings.sqlite3"),Ok(db)));
            assert(d==db);
            assert(read.ensures((&db,READ_VERSION,0usize),Ok(0)));
        }
    }
    setup?;
    Ok(db)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (d.len()>0 && (forall |i:int| 0<=i<d.len() ==> #[trigger] super::editing::task_byte(d@,i))
        && !(d.len()==1 && d[0]==46) && !(d.len()==2 && d[0]==46 && d[1]==46))))]
pub fn component(d: &[u8]) -> bool {
    super::editing::task_name(d)
        && !(d.len() == 1 && d[0] == 46)
        && !(d.len() == 2 && d[0] == 46 && d[1] == 46)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some() == (s.len()>0 && (forall |i:int| 0<=i<s.len() ==> 33 <= #[trigger] s[i] <=126)),
    r.is_some() ==> r.unwrap()@==s@))]
pub fn credential(s: &[u8]) -> Option<&[u8]> {
    if super::credential_text(s) {
        Some(s)
    } else {
        None
    }
}

// Seven ordered fields in topic_evidence, with the legacy JSON order
// preserved. Check the values themselves, independently of the lookup hash.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(
    saved.len()==7 && current.len()==7 &&
    (forall |i:int| 0<=i<7 ==> #[trigger] saved[i]@==current[i]@))))]
pub fn review_fields(saved: &[&[u8]], current: &[&[u8]]) -> bool {
    use super::editing::same_bytes;
    if saved.len() != 7 || current.len() != 7 {
        return false;
    }
    let ok = super::review_current(
        same_bytes(saved[0], current[0]),
        same_bytes(saved[1], current[1]),
        same_bytes(saved[2], current[2]),
        same_bytes(saved[3], current[3]),
        same_bytes(saved[4], current[4]),
        same_bytes(saved[5], current[5]),
        same_bytes(saved[6], current[6]),
    );
    #[cfg(verus_keep_ghost)]
    proof! {
        if ok {
            assert forall |i:int| 0<=i<7 implies #[trigger] saved[i]@==current[i]@ by {
                assert(i==0 || i==1 || i==2 || i==3 || i==4 || i==5 || i==6);
            }
        }
    }
    ok
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (host>0 && (host==id || exists |k:int| 0<=k<ids.len() && ids[k]==id) && id>0)))]
pub fn declared_speaker(host: i64, id: i64, ids: &[i64]) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=ids.len(),
        forall |j:int| 0<=j<i ==> ids[j]!=id, decreases ids.len()-i))]
    while i < ids.len() {
        if ids[i] == id {
            #[cfg(verus_keep_ghost)]
            proof! {assert(exists |k:int| 0<=k<ids.len() && ids[k]==id);}
            return host > 0 && super::speaker_known(id, host, true);
        }
        i += 1;
    }
    host > 0 && super::speaker_known(id, host, false)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Archive {
    pub state: Option<i64>,
    pub tid: Option<i64>,
    pub category: Option<i64>,
    pub copyright: Option<i64>,
    pub private: Option<i64>,
    pub declaration: Option<i64>,
    pub tagged: bool,
    pub parts: Option<usize>,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn compliant(a:Archive) -> bool {
        &&& a.state == Some(0i64) && a.tid == Some(137i64)
        &&& a.category == Some(1002i64) && a.copyright == Some(1i64)
        &&& a.private == Some(0i64) && a.declaration == Some(1i64)
        &&& a.tagged && a.parts == Some(1usize)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures r == compliant(a)))]
pub fn archive_ok(a: Archive) -> bool {
    a.state == Some(0)
        && a.tid == Some(137)
        && a.category == Some(1002)
        && a.copyright == Some(1)
        && a.private == Some(0)
        && a.declaration == Some(1)
        && a.tagged
        && a.parts == Some(1)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures r == (allowed && title && compliant(a))))]
pub fn can_replace(a: Archive, allowed: bool, title: bool) -> bool {
    allowed && title && archive_ok(a)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Edition {
    pub old: u64,
    pub new: u64,
    pub creator: u64,
    pub viewer: u64,
    pub pages: Option<usize>,
    pub page_cid: Option<u64>,
    pub collection: bool,
    pub episode_cid: Option<u64>,
    pub metadata: bool,
    pub archive: Archive,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (compliant(e.archive) && e.metadata && e.old > 0 && e.new > 0 && e.old != e.new
        && e.creator == e.new && e.viewer == e.new && e.pages == Some(1usize)
        && e.page_cid == Some(e.new) && (!e.collection || e.episode_cid == Some(e.new))),
    r ==> e.archive.tagged && e.page_cid == Some(e.creator) && e.viewer != e.old))]
pub fn public_edition(e: Edition) -> bool {
    super::editing::replacement_visible(
        e.old,
        e.new,
        e.creator,
        e.viewer,
        e.collection,
        e.episode_cid,
        e.metadata && archive_ok(e.archive) && e.pages == Some(1) && e.page_cid == Some(e.viewer),
    )
}

// A first observation can establish an authorized new membership only.
// Existing membership requires an independent positive identity.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (actual > 0 && (planned == Some(actual) || (adding && planned.is_none()))),
    !adding && planned.is_none() ==> !r))]
pub fn episode_verified(planned: Option<u64>, actual: u64, adding: bool) -> bool {
    (adding || planned.is_some()) && super::editing::episode_identity(planned, actual)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Moderation {
    Rejected,
    Public,
    Pending,
    Unknown,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    (r == Moderation::Rejected) == rejected,
    (r == Moderation::Public) == (!rejected && public),
    (r == Moderation::Pending) == (!rejected && !public && pending),
    (r == Moderation::Unknown) == (!rejected && !public && !pending)))]
pub fn moderation(rejected: bool, public: bool, pending: bool) -> Moderation {
    if rejected {
        Moderation::Rejected
    } else if public {
        Moderation::Public
    } else if pending {
        Moderation::Pending
    } else {
        Moderation::Unknown
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(
    exists |i:int| #![trigger words[i]] 0<=i<words.len() &&
        if exact {s@==words[i]@} else {exists |p:int| #[trigger] super::names::matches_at(s@,words[i]@,p)})))]
pub fn listed(s: &[u8], words: &[&[u8]], exact: bool) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=words.len(),
        forall |j:int| #![trigger words[j]] 0<=j<i ==>
            !(if exact {s@==words[j]@} else {exists |p:int| #[trigger] super::names::matches_at(s@,words[j]@,p)}),
        decreases words.len()-i))]
    while i < words.len() {
        let hit = if exact {
            super::editing::same_bytes(s, words[i])
        } else {
            super::names::title_hit(s, words[i])
        };
        if hit {
            return true;
        }
        i += 1;
    }
    false
}

use super::{Rate, editing::Part};
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, PartialEq, Clone, Copy)]
pub struct SampleClock {
    pub total: usize,
    pub frame: usize,
    pub part: usize,
    pub local: usize,
    pub at: i64,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn prefix(a:Seq<Part>, n:nat) -> int decreases n {
        if n==0 { 0 } else { prefix(a,(n-1) as nat) + a[n-1].frames }
    }
    pub open spec fn includes(p:Part,t:i64) -> bool { p.start_ns <= t < p.end_ns }
    pub open spec fn unique(a:Seq<Part>, t:i64, i:int, n:int) -> bool {
        &&& 0 <= i < n && includes(a[i],t)
        &&& forall |j:int| 0 <= j < n && j!=i ==> !includes(#[trigger] a[j],t)
    }
    pub open spec fn measured(p:Part,t:i64,rate:Rate,local:usize,at:i64) -> bool {
        let q=(t-p.start_ns)*rate.0/(rate.1*1000000000);
        let mid=(local*2+1)*500000000*rate.1/(rate.0 as int);
        &&& rate.0>0 && rate.1>0 && local<p.frames
        &&& local == (if q < p.frames {q} else {p.frames-1})
        &&& p.start_ns <= at < p.end_ns
        &&& at == (if p.start_ns+mid<p.end_ns {p.start_ns+mid} else {p.end_ns-1})
    }
    pub open spec fn fits(a:Seq<Part>,r:Rate,t:i64,k:int)->bool {
        let p=a[k];
        let q=(t-p.start_ns)*r.0/(r.1*1000000000);
        let local=if q<p.frames {q} else {p.frames-1};
        let mid=(local*2+1)*500000000*r.1/(r.0 as int);
        &&& unique(a,t,k,a.len() as int) && p.start_ns>=0
        &&& r.0>0 && r.1>0 && q<=usize::MAX && 0<=mid<=i64::MAX
        &&& forall |j:int| 0<=j<a.len() ==> (#[trigger] a[j]).frames>0 && prefix(a,j as nat)+a[j].frames<=usize::MAX
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    forall |k:int| #[trigger] fits(parts@,rate,ns,k) ==> r.is_some() && r.unwrap().part==k,
    r.is_some() ==> ({
    let c=r.unwrap();
    &&& unique(parts@,ns,c.part as int,parts.len() as int)
    &&& c.total == prefix(parts@,parts.len() as nat)
    &&& c.frame == prefix(parts@,c.part as nat)+c.local && c.frame<c.total
    &&& measured(parts[c.part as int],ns,rate,c.local,c.at)
})))]
pub fn sample_clock(parts: &[Part], rate: Rate, ns: i64) -> Option<SampleClock> {
    let mut total = 0usize;
    let mut hit: Option<(usize, usize)> = None;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=parts.len(), total==prefix(parts@,i as nat),
            forall |k:int| #[trigger] fits(parts@,rate,ns,k) ==> ((k<i)==hit.is_some() && (k<i ==> hit.unwrap().0==k)),
            hit.is_none() ==> forall |j:int| 0<=j<i ==> !includes(#[trigger] parts[j],ns),
            hit.is_some() ==> ({
                let (k,b)=hit.unwrap();
                &&& unique(parts@,ns,k as int,i as int)
                &&& b==prefix(parts@,k as nat) && b+parts[k as int].frames<=total
            }),
        decreases parts.len()-i))]
    while i < parts.len() {
        let p = &parts[i];
        if p.start_ns <= ns && ns < p.end_ns {
            if hit.is_some() {
                return None;
            }
            hit = Some((i, total));
        }
        total = super::extend(total, p.frames)?;
        #[cfg(verus_keep_ghost)]
        proof! { assert(prefix(parts@,(i+1) as nat)==prefix(parts@,i as nat)+p.frames); }
        i += 1;
    }
    let (part, base) = hit?;
    let p = &parts[part];
    if p.start_ns < 0 {
        return None;
    }
    let local = super::preview_index(ns - p.start_ns, rate.0, rate.1, p.frames)?;
    let frame = super::frame(base, p.frames, local)?;
    let at = super::frame_time(p.start_ns, p.end_ns, local, p.frames, rate.0, rate.1)?;
    Some(SampleClock {
        total,
        frame,
        part,
        local,
        at,
    })
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some() == (w>0 && h>0 && rotation%90==0),
    r.is_some() ==> r.unwrap() == (if rotation%180==0 {w>=h} else {h>=w})))]
pub fn orientation(w: u64, h: u64, rotation: i64) -> Option<bool> {
    if w == 0 || h == 0 || rotation % 90 != 0 {
        None
    } else {
        Some(if rotation % 180 == 0 { w >= h } else { h >= w })
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn ordinal(days:Seq<i32>,i:int)->int decreases i {
        if i<=0 || days[i]!=days[i-1] {1} else {1+ordinal(days,i-1)}
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==((kind==0 && !seen.0 && value) || (kind==1 && !seen.1 && value) || (kind==2 && !seen.2)),
    r.is_some() ==> r.unwrap()==(seen.0||kind==0,seen.1||kind==1,seen.2||kind==2)))]
pub fn query_option(seen: (bool, bool, bool), kind: u8, value: bool) -> Option<(bool, bool, bool)> {
    match kind {
        0 if !seen.0 && value => Some((true, seen.1, seen.2)),
        1 if !seen.1 && value => Some((seen.0, true, seen.2)),
        2 if !seen.2 => Some((seen.0, seen.1, true)),
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==if ok {0int} else if arguments || member {2int} else {3int}))]
pub fn query_exit(ok: bool, arguments: bool, member: bool) -> i32 {
    super::exit_code(ok, !(arguments || member), arguments || member)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(forall |k:int| 0<=k<seen.len() ==> #[trigger] seen[k]@!=cursor@)))]
pub fn fresh(seen: &[Vec<u8>], cursor: &[u8]) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=seen.len(),
        forall |k:int| 0<=k<i ==> #[trigger] seen[k]@!=cursor@, decreases seen.len()-i))]
    while i < seen.len() {
        if super::editing::same_bytes(&seen[i], cursor) {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ReceiptKeys<'a> {
    pub member: i64,
    pub live: &'a [u8],
    pub clip: &'a [u8],
    pub version: &'a [u8],
    pub owner: &'a [u8],
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(phase==super::Phase::Submitting && !duplicate &&
        saved.member==current.member && current.member>0 &&
        super::codec::canonical(current.live@) && saved.live@==current.live@ &&
        current.clip.len()>0 && saved.clip@==current.clip@ &&
        current.owner.len()>0 && saved.owner@==current.owner@ &&
        current.version.len()>0 && saved.version@==current.version@ && requested@==current.version@)))]
pub fn accept_receipt(
    phase: super::Phase,
    saved: ReceiptKeys<'_>,
    current: ReceiptKeys<'_>,
    requested: &[u8],
    duplicate: bool,
) -> bool {
    use super::editing::same_bytes;
    super::can_record(
        phase,
        super::ReceiptEvidence {
            member: current.member,
            sealed_member: saved.member,
            live: super::codec::positive(current.live).is_some()
                && same_bytes(current.live, saved.live),
            clip: !current.clip.is_empty() && same_bytes(current.clip, saved.clip),
            sealed_version: !requested.is_empty() && same_bytes(requested, saved.version),
            current_version: same_bytes(requested, current.version),
            duplicate,
            pending: !current.owner.is_empty(),
            owner: same_bytes(current.owner, saved.owner),
        },
    )
}

// Seek ten microseconds before the requested frame, as expected by FFmpeg.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let t=i*rate.1*1000000000/(rate.0 as int);
    &&& r.is_some()==(rate.0>0 && rate.1>0 && t<=i64::MAX)
    &&& r.is_some() ==> r.unwrap()==(if t<10000 {0int} else {t-10000})
})))]
pub fn seek(i: usize, rate: Rate) -> Option<i64> {
    if rate.0 == 0 || rate.1 == 0 {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(i*rate.1<=79228162514264337593543950336) by(nonlinear_arith)
            requires i<=18446744073709551615,rate.1<=4294967295;
    }
    let t = i as u128 * rate.1 as u128 * 1_000_000_000 / rate.0 as u128;
    if t > i64::MAX as u128 {
        None
    } else if t < 10000 {
        Some(0)
    } else {
        Some(t as i64 - 10000)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    -60 <= r.0 <= 40, end-start<1000000000 ==> r.0<=0,
    r.0==super::audio::gain(lufs as int,peak as int,end-start),
    r.1 == (peak+r.0>=-15 && end-start>=100000000)))]
pub fn level(start: i64, end: i64, lufs: i32, peak: i32) -> (i32, bool) {
    let span = end as i128 - start as i128;
    let gain = super::motion::trim_db(lufs, peak, span >= 1_000_000_000);
    (
        gain,
        peak as i64 + gain as i64 >= -15 && span >= 100_000_000,
    )
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (1<=level<=3 && retained && !occupied && line.0<=at<line.1 &&
        (previous.is_none() || previous.unwrap()<at))))]
pub fn beat(
    line: (i64, i64),
    at: i64,
    level: u64,
    previous: Option<i64>,
    retained: bool,
    occupied: bool,
) -> bool {
    (1..=3).contains(&level)
        && retained
        && !occupied
        && super::subtitle(line.0, line.1, at)
        && match previous {
            None => true,
            Some(t) => t < at,
        }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let end=if explicit.is_some() {explicit.unwrap() as int} else if line.1<cut.1 {line.1 as int} else {cut.1 as int};
    &&& r.is_some() == (line.0<=start<end<=line.1 && cut.0<=start && end<=cut.1 && last<=start)
    &&& r.is_some() ==> r.unwrap()==end
})))]
pub fn mark_end(
    line: (i64, i64),
    cut: (i64, i64),
    last: i64,
    start: i64,
    explicit: Option<i64>,
) -> Option<i64> {
    let end = match explicit {
        Some(t) => t,
        None => {
            if line.1 < cut.1 {
                line.1
            } else {
                cut.1
            }
        }
    };
    if super::editing::mark_window(line.0, line.1, cut.0, cut.1, last, start, end) {
        Some(end)
    } else {
        None
    }
}
