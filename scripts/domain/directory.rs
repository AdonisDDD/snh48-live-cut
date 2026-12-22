//! A snapshot has one source ordinal per row. Only non-null member
//! identifiers participate in uniqueness and authorization checks.
use super::fields;
use std::collections::{HashMap, HashSet};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
use vstd::std_specs::hash::{hash_map_inv, hash_set_inv};

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Offline<'a> {
    Embedded(&'a [u8]),
    Project(&'static str),
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures match bundled {
    Some(bytes)=>out==Offline::Embedded(bytes),
    None=>out==Offline::Project("live/resources/members.json"),
}))]
pub fn offline(bundled: Option<&[u8]>) -> Offline<'_> {
    match bundled {
        Some(bytes) => Offline::Embedded(bytes),
        None => Offline::Project("live/resources/members.json"),
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const LIMIT: usize = 16 * 1024 * 1024;

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(0<n<=16777216)))]
pub fn within_limit(n: usize) -> bool {
    n > 0 && n <= LIMIT
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn digits(raw:Seq<u8>)->Seq<u8>{
        if raw.len()>0 && (raw[0]==45 || raw[0]==43) {raw.skip(1)} else {raw}
    }
    pub open spec fn signed_key(raw:Seq<u8>)->Option<i64>{
        let tail=digits(raw);
        let n=super::tree::natural(tail,tail.len());
        let value=if raw.len()>0 && raw[0]==45 {-n} else {n};
        if tail.len()>0 && n>=0 && i64::MIN<=value<=i64::MAX {Some(value as i64)}else{None}
    }
    proof fn nondigit(s:Seq<u8>,i:int,n:nat)
        requires 0<=i<n<=s.len(),s[i]<48 || s[i]>57
        ensures super::tree::natural(s,n)<0
        decreases n
    {
        if i<n-1 {nondigit(s,i,(n-1) as nat);}
        reveal_with_fuel(super::tree::natural,2);
    }
}

// An optional sign followed by a nonempty ASCII decimal magnitude.
// Preserve signed i64 bounds, including the extra unit on the negative side.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out==signed_key(raw@)))]
pub fn parse_id(raw: &[u8]) -> Option<i64> {
    let negative = !raw.is_empty() && raw[0] == b'-';
    let tail = if negative || (!raw.is_empty() && raw[0] == b'+') {
        raw.split_at(1).1
    } else {
        raw
    };
    let n = super::tree::Node::<&[u8]>::Num(tail).uint()? as i128;
    let value = if negative { -n } else { n };
    if value < i64::MIN as i128 || value > i64::MAX as i128 {
        return None;
    }
    Some(value as i64)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub fn by_name<'a>(key:&'a str,raw:&[u8],pos:usize)->(plan:super::sql::Plan<'a>)
        requires pos<raw.len(),raw[pos as int]<48 || raw[pos as int]>57,
            pos==0 ==> raw[0]!=43 && raw[0]!=45
        ensures plan.args@==seq![super::sql::Value::Null,super::sql::Value::Text(key)],
            plan.sql@=="SELECT id,owner_name,group_name,team FROM members
   WHERE CASE WHEN ?1 IS NULL THEN owner_name=?2 ELSE id=?1 END"@
    {
        proof {
            let offset=if raw[0]==43 || raw[0]==45 {1int} else {0int};
            let tail=digits(raw@);
            assert(tail[pos-offset]==raw[pos as int]);
            nondigit(tail,pos-offset,tail.len());
            assert(signed_key(raw@).is_none());
        }
        super::boundary::member_query(key,parse_id(raw))
    }
}

// The caller has already read one row. Check the next row even when
// the first has no ID. In particular, never filter NULLs out of a name.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out.is_ok()==(!more && id.is_some() && id.unwrap()>0),
    out.is_ok() ==> Some(out.unwrap())==id,
    more ==> out==Err("姓名重复，请用 members find 姓名 --team 队伍 --generation 期数 核实后指定成员 ID")))]
pub fn unique_id(id: Option<i64>, more: bool) -> Result<i64, &'static str> {
    if more {
        return Err(
            "姓名重复，请用 members find 姓名 --team 队伍 --generation 期数 核实后指定成员 ID",
        );
    }
    match id {
        Some(n) if n > 0 => Ok(n),
        _ => Err("缺少稳定成员 ID，保留资料但无法安全绑定"),
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Candidate {
    pub id: Option<i64>,
    pub team: Option<String>,
    pub generation: Option<String>,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn known(v:Option<String>)->bool {
        v.is_some() && clean(v.unwrap()@)
    }
    pub open spec fn possible(r:Candidate,t:Seq<char>,g:Seq<char>)->bool {
        &&& !known(r.team) || r.team.unwrap()@==t
        &&& !known(r.generation) || r.generation.unwrap()@==g
    }
    pub open spec fn exact_person(r:Candidate,t:Seq<char>,g:Seq<char>)->bool {
        &&& known(r.team) && r.team.unwrap()@==t
        &&& known(r.generation) && r.generation.unwrap()@==g
        &&& r.id.is_some() && r.id.unwrap()>0
    }
    pub open spec fn single(rows:Seq<Candidate>,t:Seq<char>,g:Seq<char>,i:int)->bool {
        &&& 0<=i<rows.len() && exact_person(rows[i],t,g)
        &&& forall|k:int|0<=k<rows.len() && k!=i ==> !#[trigger] possible(rows[k],t,g)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==clean(s@)))]
fn defined(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    !chars.is_empty()
        && !fields::whitespace(chars[0])
        && !fields::whitespace(chars[chars.len() - 1])
}

// Unknown data cannot exclude a namesake. A different known field can.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out==if known(*value) {
    Some(value.unwrap()@==wanted@)
} else {None}))]
fn agrees(value: &Option<String>, wanted: &str) -> Option<bool> {
    match value {
        Some(s) if defined(s.as_str()) => Some(s.as_str() == wanted),
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out.is_some()==(exists|i:int| #[trigger] single(rows@,team@,generation@,i)),
    match out {
        Some((i,n))=>single(rows@,team@,generation@,i as int) && rows@[i as int].id==Some(n) && n>0,
        None=>true,
    }))]
pub fn qualify(rows: &[Candidate], team: &str, generation: &str) -> Option<(usize, i64)> {
    let mut hit: Option<(usize, i64)> = None;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=rows.len(),
        hit.is_some() ==> hit.unwrap().0<i &&
            exact_person(rows@[hit.unwrap().0 as int],team@,generation@) &&
            rows@[hit.unwrap().0 as int].id==Some(hit.unwrap().1),
        forall|k:int|0<=k<i ==> #[trigger] possible(rows@[k],team@,generation@)==
            (hit.is_some() && hit.unwrap().0==k),
        decreases rows.len()-i))]
    while i < rows.len() {
        let row = &rows[i];
        let t = agrees(&row.team, team);
        let g = agrees(&row.generation, generation);
        if t != Some(false) && g != Some(false) {
            if hit.is_some() || t.is_none() || g.is_none() || row.id.unwrap_or(0) <= 0 {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(possible(*row,team@,generation@));
                    if hit.is_some() {
                        assert(possible(rows@[hit.unwrap().0 as int],team@,generation@));
                    }
                    assert forall|j:int| !#[trigger] single(rows@,team@,generation@,j) by {
                        if single(rows@,team@,generation@,j) {assert(j==i);}
                    }
                }
                return None;
            }
            hit = Some((i, row.id?));
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        if hit.is_some() {
            assert(single(rows@,team@,generation@,hit.unwrap().0 as int));
        } else {
            assert forall|j:int| !#[trigger] single(rows@,team@,generation@,j) by {
                if single(rows@,team@,generation@,j) {
                    assert(possible(rows@[j],team@,generation@));
                }
            }
        }
    }
    hit
}

#[cfg_attr(verus_keep_ghost,verus_spec(fresh=>requires hash_set_inv(old(ids)),ensures
    hash_set_inv(final(ids)),
    fresh==(!old(ids)@.contains(n)),final(ids)@==old(ids)@.insert(n)))]
fn register(ids: &mut HashSet<i64>, n: i64) -> bool {
    ids.insert(n)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn blank(s:Seq<char>)->bool {
        forall|i:int|0<=i<s.len() ==> #[trigger] fields::space(s[i] as int)
    }
    pub open spec fn clean(s:Seq<char>)->bool {
        s.len()>0 && !fields::space(s[0] as int) && !fields::space(s[s.len()-1] as int)
    }
    pub open spec fn edges(s:Seq<char>,result:Seq<char>)->bool {
        exists|i:int,j:int| 0<=i<j<=s.len() && result==#[trigger] s.subrange(i,j) &&
            clean(result) && (forall|k:int| 0<=k<i || j<=k<s.len() ==> #[trigger] fields::space(s[k] as int))
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out.is_none()==blank(s@),
    match out {Some(text)=>edges(s@,text@) && (clean(s@) ==> text@==s@),None=>!clean(s@)}))]
fn label(s: &str) -> Option<String> {
    let chars: Vec<char> = s.chars().collect();
    let mut first = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant chars@==s@,first<=chars.len(),
        forall|i:int|0<=i<first ==> #[trigger] fields::space(s@[i] as int),
        decreases chars.len()-first))]
    while first < chars.len() && fields::whitespace(chars[first]) {
        first += 1;
    }
    if first == chars.len() {
        return None;
    }
    let mut end = chars.len();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant chars@==s@,first<end<=chars.len(),
        !fields::space(s@[first as int] as int),
        forall|i:int|0<=i<first || end<=i<s@.len() ==> #[trigger] fields::space(s@[i] as int),
        decreases end-first))]
    while end > first && fields::whitespace(chars[end - 1]) {
        end -= 1;
    }
    let mut text = String::new();
    let mut i = first;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant chars@==s@,first<=i<=end<=chars.len(),
        text@==s@.subrange(first as int,i as int),decreases end-i))]
    while i < end {
        text.push(chars[i]);
        #[cfg(verus_keep_ghost)]
        proof! {assert(text@ =~= s@.subrange(first as int,i+1));}
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(text@[0]==s@[first as int] && text@[text@.len()-1]==s@[end-1]);
        assert(edges(s@,text@));
        if clean(s@) {
            assert(first==0 && end==chars.len());
            assert(text@ =~= s@);
        }
    }
    Some(text)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Column<T> {
    Null,
    Value(T),
    Invalid,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Raw<'a> {
    pub id: Column<i64>,
    pub name: &'a str,
    pub group: &'a str,
    pub team: Column<&'a str>,
    pub generation: Column<&'a str>,
    pub active: Option<bool>,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Profile<'a> {
    pub id: Option<i64>,
    pub name: String,
    pub group: String,
    pub team: Option<&'a str>,
    pub generation: Option<&'a str>,
    pub active: bool,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Issue {
    Id,
    Duplicate,
    Active,
    Team,
    Generation,
    Name,
    Group,
    NoId,
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out==match value {
    Some(n) if n>0=>Some(n),_=>None
}))]
pub fn timestamp(value: Option<i64>) -> Option<i64> {
    match value {
        Some(n) if n > 0 => Some(n),
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out@==seq!["roomId","members","retired"]))]
pub fn groups() -> [&'static str; 3] {
    ["roomId", "members", "retired"]
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|v:&'a T| #[trigger] read.requires((v,)),
    ensures out.len()==rows.len(),forall|i:int|0<=i<rows.len()==>
        #[trigger] read.ensures((&rows@[i],),out@[i])))]
pub fn project<'a, T, V, F>(rows: &'a [T], read: F) -> Vec<V>
where
    F: Fn(&'a T) -> V,
{
    let mut out = Vec::with_capacity(rows.len());
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        out.len()<=rows.len(),forall|v:&'a T| #[trigger] read.requires((v,)),
        forall|i:int|0<=i<out.len() ==> #[trigger] read.ensures((&rows@[i],),out@[i]),
        decreases rows.len()-out.len()))]
    while out.len() < rows.len() {
        let i = out.len();
        let value = read(&rows[i]);
        #[cfg(verus_keep_ghost)]
        proof! {assert(read.ensures((&rows@[i as int],),value));}
        out.push(value);
    }
    out
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out==match flag {
    Some(b)=>Some(b),None=>if n==Some(0i64){Some(false)}else if n==Some(1i64){Some(true)}else{None}
}))]
pub fn membership(flag: Option<bool>, n: Option<i64>) -> Option<bool> {
    match flag {
        Some(b) => Some(b),
        None => match n {
            Some(v @ 0..=1) => Some(v == 1),
            _ => None,
        },
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn optional<T>(c:Column<T>)->Option<T> {
        match c {Column::Value(x)=>Some(x),_=>None}
    }
    pub open spec fn issue(row:Raw,dup:bool)->Option<Issue> {
        if row.id==Column::Invalid || (row.id is Value && optional(row.id).unwrap()<=0) {Some(Issue::Id)}
        else if dup {Some(Issue::Duplicate)}
        else if row.active.is_none() {Some(Issue::Active)}
        else if row.team==Column::Invalid {Some(Issue::Team)}
        else if row.generation==Column::Invalid {Some(Issue::Generation)}
        else if blank(row.name@) {Some(Issue::Name)}
        else if blank(row.group@) {Some(Issue::Group)}
        else {None}
    }
    pub open spec fn normalized(row:Raw,p:Profile)->bool {
        &&& p.id==optional(row.id)
        &&& p.team==optional(row.team)
        &&& p.generation==optional(row.generation)
        &&& Some(p.active)==row.active
        &&& edges(row.name@,p.name@) && edges(row.group@,p.group@)
        &&& clean(row.name@) ==> p.name@==row.name@
        &&& clean(row.group@) ==> p.group@==row.group@
    }
    pub open spec fn duplicate(ids:Set<i64>,id:Column<i64>)->bool {
        match id {Column::Value(n)=>ids.contains(n),_=>false}
    }
    pub open spec fn found(raw:Seq<Raw>,i:int,n:i64)->bool {
        exists|j:int|0<=j<i && (#[trigger] raw[j]).id==Column::Value(n)
    }
    pub open spec fn fault(raw:Seq<Raw>,i:int)->Option<Issue> {
        issue(raw[i],match raw[i].id {Column::Value(n)=>found(raw,i,n),_=>false})
    }
    pub open spec fn usable(raw:Seq<Raw>)->bool {
        (forall|i:int|0<=i<raw.len() ==> #[trigger] fault(raw,i).is_none()) &&
        exists|n:i64| #[trigger] found(raw,raw.len() as int,n)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires hash_set_inv(old(ids)),
    ensures match out {
        Err(e)=>issue(row,duplicate(old(ids)@,row.id))==Some(e),
        Ok(p)=>issue(row,duplicate(old(ids)@,row.id)).is_none() && normalized(row,p) &&
            hash_set_inv(final(ids)) && final(ids)@==match row.id {
                Column::Value(n)=>old(ids)@.insert(n),_=>old(ids)@
            },
    }))]
fn profile<'a>(row: Raw<'a>, ids: &mut HashSet<i64>) -> Result<Profile<'a>, Issue> {
    let id = match row.id {
        Column::Null => None,
        Column::Value(n) if n > 0 => {
            if !register(ids, n) {
                return Err(Issue::Duplicate);
            }
            Some(n)
        }
        _ => return Err(Issue::Id),
    };
    let Some(active) = row.active else {
        return Err(Issue::Active);
    };
    let team = match row.team {
        Column::Null => None,
        Column::Value(s) => Some(s),
        Column::Invalid => return Err(Issue::Team),
    };
    let generation = match row.generation {
        Column::Null => None,
        Column::Value(s) => Some(s),
        Column::Invalid => return Err(Issue::Generation),
    };
    let Some(name) = label(row.name) else {
        return Err(Issue::Name);
    };
    let Some(group) = label(row.group) else {
        return Err(Issue::Group);
    };
    Ok(Profile {
        id,
        name,
        group,
        team,
        generation,
        active,
    })
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out.is_ok()==usable(raw@),
    match out {
        Err((n,e))=>if n==0 {e==Issue::NoId &&
            (forall|id:i64| !#[trigger] found(raw@,raw.len() as int,id)) &&
            (forall|i:int|0<=i<raw.len() ==> #[trigger] fault(raw@,i).is_none())}
            else {n<=raw.len() && fault(raw@,n-1)==Some(e) &&
                forall|i:int|0<=i<n-1 ==> #[trigger] fault(raw@,i).is_none()},
        Ok(rows)=>rows.len()==raw.len() && forall|i:int|0<=i<raw.len() ==>
            #[trigger] normalized(raw@[i],rows@[i]),
    }))]
pub fn profiles<'a>(raw: &[Raw<'a>]) -> Result<Vec<Profile<'a>>, (usize, Issue)> {
    let mut ids = HashSet::new();
    let mut rows = Vec::new();
    let mut any = false;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=raw.len(),rows.len()==i,hash_set_inv(&ids),
        any==(exists|n:i64| #[trigger] ids@.contains(n)),
        forall|n:i64| #[trigger] ids@.contains(n)==found(raw@,i as int,n),
        forall|j:int|0<=j<i ==> #[trigger] fault(raw@,j).is_none(),
        forall|j:int|0<=j<i ==> #[trigger] normalized(raw@[j],rows@[j]),
        decreases raw.len()-i))]
    while i < raw.len() {
        #[cfg(verus_keep_ghost)]
        let prior: Ghost<Set<i64>> = verus_exec_expr!(Ghost(ids@));
        let row = raw[i];
        let p = match profile(row, &mut ids) {
            Err(e) => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(fault(raw@,i as int)==Some(e));
                    if usable(raw@) {assert(fault(raw@,i as int).is_none());}
                    assert(!usable(raw@));
                }
                return Err((i + 1, e));
            }
            Ok(p) => p,
        };
        any = any || p.id.is_some();
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(fault(raw@,i as int).is_none());
            assert forall|n:i64| #[trigger] ids@.contains(n)==found(raw@,i+1,n) by {
                if found(raw@,i+1,n) {
                    let j=choose|j:int|0<=j<i+1 && (#[trigger] raw@[j]).id==Column::Value(n);
                    if j<i {assert(found(raw@,i as int,n));}
                }
                if prior@.contains(n) {
                    let j=choose|j:int|0<=j<i && (#[trigger] raw@[j]).id==Column::Value(n);
                    assert(found(raw@,i+1,n));
                }
            }
            if let Some(n)=p.id {assert(ids@.contains(n));}
        }
        rows.push(p);
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        if any {
            let n=choose|n:i64| #[trigger] ids@.contains(n);
            assert(found(raw@,raw.len() as int,n));
            assert(usable(raw@));
        } else {
            assert forall|n:i64| !#[trigger] found(raw@,raw.len() as int,n) by {
                assert(!ids@.contains(n));
            }
            assert(!usable(raw@));
        }
    }
    if any { Ok(rows) } else { Err((0, Issue::NoId)) }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub fn empty_input<'a>(raw:&[Raw<'a>])->(out:Result<Vec<Profile<'a>>,(usize,Issue)>)
        requires raw.len()==0
        ensures out==Err((0usize,Issue::NoId)),!usable(raw@)
    {
        proof {
            assert forall|id:i64| !#[trigger] found(raw@,raw.len() as int,id) by {}
        }
        profiles(raw)
    }

    // Removing ownerName leaves the identifier and all earlier rows intact.
    // Hence the first error remains local even when some rows lack an ID.
    pub open spec fn lost_name<'a>(before:Seq<Raw<'a>>,after:Seq<Raw<'a>>,pos:int)->bool {
        &&& usable(before)
        &&& 0<=pos<before.len()==after.len()
        &&& forall|i:int|0<=i<before.len() && i!=pos ==> #[trigger] after[i]==before[i]
        &&& after[pos].name@.len()==0
        &&& after[pos].id==before[pos].id && after[pos].active==before[pos].active
        &&& after[pos].team==before[pos].team && after[pos].group==before[pos].group
        &&& after[pos].generation==before[pos].generation
    }
    pub fn missing_owner<'a>(Ghost(before):Ghost<Seq<Raw<'a>>>,after:&[Raw<'a>],pos:usize)
        ->(out:Result<Vec<Profile<'a>>,(usize,Issue)>)
        requires lost_name(before,after@,pos as int)
        ensures out==Err(((pos+1) as usize,Issue::Name)), !usable(after@)
    {
        proof {
            assert forall|i:int,id:i64|0<=i<=pos implies
                #[trigger] found(after@,i,id)==found(before,i,id) by {
                if found(after@,i,id) {
                    let j=choose|j:int|0<=j<i && (#[trigger] after@[j]).id==Column::Value(id);
                    assert(after@[j]==before[j]);
                    assert(found(before,i,id));
                }
                if found(before,i,id) {
                    let j=choose|j:int|0<=j<i && (#[trigger] before[j]).id==Column::Value(id);
                    assert(after@[j]==before[j]);
                    assert(found(after@,i,id));
                }
            }
            assert forall|i:int|0<=i<pos implies #[trigger] fault(after@,i).is_none() by {
                assert(fault(before,i).is_none());
                assert(after@[i]==before[i]);
            }
            assert(fault(before,pos as int).is_none());
            assert(blank(after@[pos as int].name@));
            assert(fault(after@,pos as int)==Some(Issue::Name));
            if usable(after@) {assert(fault(after@,pos as int).is_none());}
            assert(!usable(after@));
        }
        let out=profiles(after);
        proof {
            if let Err((n,_))=&out {
                if *n==0 || *n>pos+1 {assert(fault(after@,pos as int).is_none());}
                if 0<*n<=pos {assert(fault(after@,*n-1).is_none());}
            }
        }
        out
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const POPULATED: &str = "SELECT EXISTS(SELECT 1 FROM members)";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const HEADER: &str = "SELECT updated_ms, row_count FROM member_snapshot WHERE singleton=1";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const COUNT: &str = "SELECT count(*) FROM members";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const IDS: &str = "SELECT id FROM members WHERE id IS NOT NULL";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const CLEAR: &str = "DELETE FROM members";
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const STAMP: &str = "INSERT INTO member_snapshot(singleton,updated_ms,row_count) VALUES(1,?,?)
         ON CONFLICT(singleton) DO UPDATE SET updated_ms=excluded.updated_ms,row_count=excluded.row_count";

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Action {
    Keep,
    Create,
    Reject,
    Refresh,
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    (out==Action::Keep)==(populated && initial),
    (out==Action::Refresh)==(populated && !initial),
    (out==Action::Create)==(!populated && removed.len()==0),
    (out==Action::Reject)==(!populated && removed.len()>0)))]
pub fn action(initial: bool, populated: bool, removed: &[i64]) -> Action {
    if populated {
        if initial {
            Action::Keep
        } else {
            Action::Refresh
        }
    } else if removed.is_empty() {
        Action::Create
    } else {
        Action::Reject
    }
}

// Decide before the count and ID queries. A failed read must not look
// like a successful comparison against an older version.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out==match header {
    Err(e)=>Err(e),
    Ok((previous,count))=>if date<previous {Ok(None)} else {Ok(Some((previous,count)))},
}))]
pub fn version<E>(date: i64, header: Result<(i64, usize), E>) -> Result<Option<(i64, usize)>, E> {
    let (previous, count) = header?;
    if date < previous {
        Ok(None)
    } else {
        Ok(Some((previous, count)))
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub fn empty_setup(removed:&[i64])->(out:(super::RosterAction,super::RosterAction,Action,Action))
        ensures out.0==super::RosterAction::Initialize, out.1==super::RosterAction::Reject,
            out.2==out.3, out.2==if removed.len()==0 {Action::Create} else {Action::Reject}
    {
        let init=super::roster_action(false,false);
        let refresh=super::roster_action(false,true);
        let a=action(true,false,removed);
        let b=action(false,false,removed);
        (init,refresh,a,b)
    }
    pub open spec fn in_rows(next:Seq<Option<i64>>,i:int,key:i64)->bool {
        exists|j:int|0<=j<i && #[trigger] next[j]==Some(key)
    }
    pub open spec fn omitted(old_ids:Seq<i64>,next:Seq<Option<i64>>,n:nat)->Seq<i64>
        decreases n
    {
        if n==0 {seq![]} else {
            let prior=omitted(old_ids,next,(n-1) as nat);
            let key=old_ids[n-1];
            if in_rows(next,next.len() as int,key) {prior} else {prior.push(key)}
        }
    }
    pub proof fn retained_all(old_ids:Seq<i64>,next:Seq<Option<i64>>,n:nat)
        requires n<=old_ids.len()
        ensures (omitted(old_ids,next,n).len()==0)==
            (forall|i:int|0<=i<n ==> in_rows(next,next.len() as int,#[trigger] old_ids[i]))
        decreases n
    {
        if n>0 {
            retained_all(old_ids,next,(n-1) as nat);
            reveal_with_fuel(omitted,2);
            if omitted(old_ids,next,n).len()==0 {
                assert forall|i:int|0<=i<n implies in_rows(next,next.len() as int,#[trigger] old_ids[i])
                    by {if i<n-1 {assert(omitted(old_ids,next,(n-1) as nat).len()==0);}}
            }
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(keys=>ensures hash_set_inv(&keys),
    forall|k:i64| #[trigger] keys@.contains(k)==in_rows(next@,next.len() as int,k)))]
fn index(next: &[Option<i64>]) -> HashSet<i64> {
    let mut keys = HashSet::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=next.len(),hash_set_inv(&keys),
        forall|k:i64| #[trigger] keys@.contains(k)==in_rows(next@,i as int,k),
        decreases next.len()-i))]
    while i < next.len() {
        #[cfg(verus_keep_ghost)]
        let prior: Ghost<Set<i64>> = verus_exec_expr!(Ghost(keys@));
        if let Some(n) = next[i] {
            register(&mut keys, n);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|k:i64| #[trigger] keys@.contains(k)==in_rows(next@,i+1,k) by {
                if in_rows(next@,i+1,k) {
                    let j=choose|j:int|0<=j<i+1 && #[trigger] next@[j]==Some(k);
                    if j<i {assert(in_rows(next@,i as int,k));}
                }
                if prior@.contains(k) {
                    let j=choose|j:int|0<=j<i && #[trigger] next@[j]==Some(k);
                    assert(in_rows(next@,i+1,k));
                }
            }
        }
        i += 1;
    }
    keys
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out@==omitted(old_ids@,next@,old_ids@.len()),
    (out.len()==0)==(forall|j:int|0<=j<old_ids.len()==>
        in_rows(next@,next.len() as int,#[trigger] old_ids@[j]))))]
pub fn missing(old_ids: &[i64], next: &[Option<i64>]) -> Vec<i64> {
    let keys = index(next);
    let mut out = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=old_ids.len(),out.len()<=i,out@==omitted(old_ids@,next@,i as nat),
        hash_set_inv(&keys),forall|k:i64| #[trigger] keys@.contains(k)==in_rows(next@,next.len() as int,k),
        decreases old_ids.len()-i))]
    while i < old_ids.len() {
        let n = old_ids[i];
        if !keys.contains(&n) {
            out.push(n);
        }
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(omitted,2);}
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {retained_all(old_ids@,next@,old_ids@.len());}
    out
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn many(xs:Seq<i64>,k:i64,n:nat)->nat decreases n {
        if n==0 {0} else {many(xs,k,(n-1) as nat)+if xs[n-1]==k {1nat} else {0nat}}
    }
    pub open spec fn amount(m:Map<i64,usize>,k:i64)->nat {
        if m.contains_key(k) {m[k] as nat} else {0}
    }
    proof fn counted(xs:Seq<i64>,k:i64,n:nat)
        requires n<=xs.len()
        ensures many(xs,k,n)<=n,
            (many(xs,k,n)>0)==(exists|i:int|0<=i<n && #[trigger] xs[i]==k)
        decreases n
    {
        if n>0 {
            counted(xs,k,(n-1) as nat);
            reveal_with_fuel(many,2);
            if many(xs,k,n)>0 && xs[n-1]!=k {
                let i=choose|i:int|0<=i<n-1 && #[trigger] xs[i]==k;
                assert(0<=i<n && xs[i]==k);
            }
        }
    }
    pub open spec fn exact(a:Seq<i64>,b:Seq<i64>)->bool {
        a.len()==b.len() &&
        forall|k:i64| #[trigger] many(a,k,a.len())==#[trigger] many(b,k,b.len())
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(n=>requires hash_map_inv(m),ensures n==amount(m@,k)))]
fn amount_of(m: &HashMap<i64, usize>, k: i64) -> usize {
    match m.get(&k) {
        Some(n) => *n,
        None => 0,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures hash_map_inv(&out),
    forall|k:i64| #[trigger] amount(out@,k)==many(xs@,k,xs@.len())))]
fn tally(xs: &[i64]) -> HashMap<i64, usize> {
    let mut out = HashMap::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=xs.len(),hash_map_inv(&out),
        forall|k:i64| #[trigger] amount(out@,k)==many(xs@,k,i as nat),
        decreases xs.len()-i))]
    while i < xs.len() {
        let key = xs[i];
        let n = amount_of(&out, key);
        #[cfg(verus_keep_ghost)]
        let old_counts: Ghost<Map<i64, usize>> = verus_exec_expr!(Ghost(out@));
        #[cfg(verus_keep_ghost)]
        proof! {counted(xs@,key,i as nat);}
        out.insert(key, n + 1);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|k:i64| #[trigger] amount(out@,k)==many(xs@,k,i as nat+1) by {
                assert(amount(old_counts@,k)==many(xs@,k,i as nat));
                reveal_with_fuel(many,2);
            }
        }
        i += 1;
    }
    out
}

// Count occurrences, not only distinct IDs. Repeating an approval cannot
// authorize the omission of another member, regardless of input order.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out==exact(missing@,removed@)))]
pub fn approved(missing: &[i64], removed: &[i64]) -> bool {
    if missing.len() != removed.len() {
        return false;
    }
    let a = tally(missing);
    let b = tally(removed);
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=missing.len()==removed.len(),hash_map_inv(&a),hash_map_inv(&b),
        forall|k:i64| #[trigger] amount(a@,k)==many(missing@,k,missing@.len()),
        forall|k:i64| #[trigger] amount(b@,k)==many(removed@,k,removed@.len()),
        forall|j:int|0<=j<i ==> amount(a@,#[trigger] missing@[j])==amount(b@,missing@[j]),
        forall|j:int|0<=j<i ==> amount(a@,#[trigger] removed@[j])==amount(b@,removed@[j]),
        decreases missing.len()-i))]
    while i < missing.len() {
        let x = missing[i];
        let y = removed[i];
        if amount_of(&a, x) != amount_of(&b, x) || amount_of(&a, y) != amount_of(&b, y) {
            return false;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|k:i64| #[trigger] many(missing@,k,missing@.len())==
            #[trigger] many(removed@,k,removed@.len()) by {
            counted(missing@,k,missing@.len());
            counted(removed@,k,removed@.len());
            if many(missing@,k,missing@.len())>0 {
                let j=choose|j:int|0<=j<missing.len() && #[trigger] missing@[j]==k;
                assert(amount(a@,missing@[j])==amount(b@,missing@[j]));
            } else if many(removed@,k,removed@.len())>0 {
                let j=choose|j:int|0<=j<removed.len() && #[trigger] removed@[j]==k;
                assert(amount(a@,removed@[j])==amount(b@,removed@[j]));
            }
        }
    }
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out.is_ok()==(previous>0 && date>=previous && count>0 && count==actual &&
        exact(omitted(old_ids@,next@,old_ids@.len()),removed@)),
    out.is_ok() ==> out==Ok(()),
    match out {Err(n)=>n==omitted(old_ids@,next@,old_ids@.len()).len(),_=>true},
    removed.len()==0 ==> ((out==Ok(()))==(previous>0 && date>=previous && count>0 && count==actual &&
        forall|i:int|0<=i<old_ids.len() ==> in_rows(next@,next.len() as int,#[trigger] old_ids@[i])))))]
pub fn refresh(
    previous: i64,
    date: i64,
    count: usize,
    actual: usize,
    old_ids: &[i64],
    next: &[Option<i64>],
    removed: &[i64],
) -> Result<(), usize> {
    let absent = missing(old_ids, next);
    let allowed = approved(&absent, removed);
    #[cfg(verus_keep_ghost)]
    proof! {
        if absent.len()==0 && removed.len()==0 {
            assert(absent@ =~= removed@);
            assert(allowed);
        }
    }
    if super::roster_update(previous, date, count, actual, allowed) {
        Ok(())
    } else {
        Err(absent.len())
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    // The same prepared statement passes from one row to the next.
    // A returned error must follow exactly a prefix of successful writes.
    #[verifier::prophetic]
    pub open spec fn prefix<S,V,E,F:Fn(S,(usize,&V))->Result<S,E>>(
        first:S,s:S,rows:Seq<V>,n:nat,f:F)->bool
        decreases n
    {
        if n==0 {first==s} else {
            exists|prev:S| prefix(first,prev,rows,(n-1) as nat,f) &&
                #[trigger] f.ensures((prev,(n as usize,&rows[n-1])),Ok(s))
        }
    }
    #[verifier::prophetic]
    pub open spec fn inserted<S,V,E,F:Fn(S,(usize,&V))->Result<S,E>>(
        first:S,rows:Seq<V>,f:F,out:Result<(),E>)->bool {
        match out {
            Ok(())=>out==Ok(()) && exists|s:S| #[trigger] prefix(first,s,rows,rows.len(),f),
            Err(e)=>exists|s:S,n:nat| n<rows.len() && #[trigger] prefix(first,s,rows,n,f)
                && f.ensures((s,((n+1) as usize,&rows[n as int])),Err(e)),
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|s:S,pair:(usize,&V)| #[trigger] write.requires((s,pair)),
    ensures inserted(first,rows@,write,out)))]
pub fn insert<S, V, E, F>(first: S, rows: &[V], write: F) -> Result<(), E>
where
    F: Fn(S, (usize, &V)) -> Result<S, E>,
{
    let mut stmt = first;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        forall|s:S,pair:(usize,&V)| #[trigger] write.requires((s,pair)),
        i<=rows.len(),prefix(first,stmt,rows@,i as nat,write),decreases rows.len()-i))]
    while i < rows.len() {
        let pair = super::boundary::profile_row(i, &rows[i]);
        let step = write(stmt, pair);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(write.ensures((stmt,((i+1) as usize,&rows@[i as int])),step));
            if let Ok(next)=&step {
                reveal_with_fuel(prefix,2);
                assert(prefix(first,*next,rows@,i as nat+1,write));
            } else {
                if let Err(e)=&step {assert(inserted(first,rows@,write,Err(*e)));}
            }
        }
        stmt = step?;
        i += 1;
    }
    Ok(())
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Batch<'a, V> {
    pub refresh: bool,
    pub date: i64,
    pub rows: &'a [V],
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn finished<T,V,E,X:FnOnce(&T,&str)->Result<(),E>,A:FnOnce(&T,&str,&[V])->Result<(),E>,
        M:FnOnce(&T,&str,(i64,usize))->Result<(),E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,b:Batch<V>,clear:X,append:A,stamp:M,commit:C,out:Result<(),E>)->bool {
        let cleared= !b.refresh || clear.ensures((&tx,CLEAR),Ok(()));
        let inserted=append.ensures((&tx,super::boundary::ADD_PROFILE,b.rows),Ok(()));
        let args=(b.date,b.rows.len());
        let wrote=stamp.ensures((&tx,STAMP,args),Ok(()));
        let submitted=cleared && inserted && wrote && commit.ensures((tx,),out);
        submitted || (out.is_err() && (
            (b.refresh && clear.ensures((&tx,CLEAR),out)) ||
            (cleared && append.ensures((&tx,super::boundary::ADD_PROFILE,b.rows),out)) ||
            (cleared && inserted && stamp.ensures((&tx,STAMP,args),out))))
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    clear.requires((&tx,CLEAR)),append.requires((&tx,super::boundary::ADD_PROFILE,batch.rows)),
    stamp.requires((&tx,STAMP,(batch.date,batch.rows.len()))),commit.requires((tx,)),
    ensures finished(tx,batch,clear,append,stamp,commit,out)))]
pub fn publish<T, V, E, X, A, M, C>(
    tx: T,
    batch: Batch<'_, V>,
    clear: X,
    append: A,
    stamp: M,
    commit: C,
) -> Result<(), E>
where
    X: FnOnce(&T, &str) -> Result<(), E>,
    A: FnOnce(&T, &str, &[V]) -> Result<(), E>,
    M: FnOnce(&T, &str, (i64, usize)) -> Result<(), E>,
    C: FnOnce(T) -> Result<(), E>,
{
    if batch.refresh {
        clear(&tx, CLEAR)?;
    }
    append(&tx, super::boundary::ADD_PROFILE, batch.rows)?;
    stamp(&tx, STAMP, (batch.date, batch.rows.len()))?;
    commit(tx)
}

#[cfg(verus_keep_ghost)]
verus! {
    use super::boundary::{self,Document,Property,value};
    pub type Text=Seq<char>;
    pub struct Record {
        pub id:Option<i64>,
        pub name:Text,
        pub group:Text,
        pub team:Option<Text>,
        pub generation:Option<Text>,
        pub active:bool,
    }
    pub open spec fn record(p:Profile)->Record {
        Record{id:p.id,name:p.name@,group:p.group@,
            generation:match p.generation {Some(g)=>Some(g@),None=>None},
            team:match p.team {Some(t)=>Some(t@),None=>None},active:p.active}
    }
    pub open spec fn fields_of(p:Record)->Document {
        let base=Map::empty()
            .insert("id"@,match p.id {None=>Property::Null,Some(n)=>Property::Id(n)})
            .insert("ownerName"@,Property::Label(p.name))
            .insert("groupName"@,Property::Label(p.group))
            .insert("team"@,match p.team {None=>Property::Null,Some(t)=>Property::Label(t)})
            .insert("isInGroup"@,Property::InGroup(p.active));
        match p.generation {
            Some(g)=>base.insert("generation"@,Property::Label(g)),
            None=>base,
        }
    }
    pub open spec fn field_key(k:Text)->bool {
        k=="id"@ || k=="ownerName"@ || k=="groupName"@ || k=="team"@ || k=="isInGroup"@
    }
    pub proof fn only_profile(p:Record,k:Text)
        ensures fields_of(p).contains_key(k)==(field_key(k) || (p.generation.is_some() && k=="generation"@)),
            p.generation.is_none() ==> fields_of(p).contains_key(k)==field_key(k),
            p.generation.is_none() ==> fields_of(p).remove("team"@).contains_key(k)==(field_key(k) && k!="team"@)
    {}
    // Unlike member lookup, a stored row need not have an ID.
    pub open spec fn columns(doc:Document)->Option<Record> {
        let id=value(doc,"id"@);
        let team=value(doc,"team"@);
        let generation=value(doc,"generation"@);
        match (value(doc,"ownerName"@),value(doc,"groupName"@),value(doc,"isInGroup"@)) {
            (Property::Label(a),Property::Label(g),Property::InGroup(b))=>
                if boundary::label(a) && boundary::label(g) &&
                    (id is Id || id==Property::Null) && (team is Label || team==Property::Null) {
                    Some(Record{
                        id:match id {Property::Id(n)=>Some(n),_=>None},name:a,group:g,
                        generation:match generation {Property::Label(t)=>Some(t),_=>None},
                        team:match team {Property::Label(t)=>Some(t),_=>None},active:b,
                    })
                } else {None},
            _=>None,
        }
    }
    pub proof fn projection(p:Record)
        requires boundary::label(p.name),boundary::label(p.group)
        ensures columns(fields_of(p))==Some(p),
            value(fields_of(p),"id"@)==match p.id {Some(n)=>Property::Id(n),None=>Property::Null},
            value(fields_of(p),"team"@)==match p.team {Some(t)=>Property::Label(t),None=>Property::Null},
            value(fields_of(p),"generation"@)==match p.generation {Some(g)=>Property::Label(g),None=>Property::Null},
            p.id.is_some() ==> boundary::generated(fields_of(p))==
                Some(((p.id.unwrap(),p.name,p.group,p.team),if p.active {1i64} else {0i64}))
    {
        reveal_strlit("id");reveal_strlit("ownerName");reveal_strlit("groupName");
        reveal_strlit("team");reveal_strlit("isInGroup");
        reveal_strlit("generation");
        match p.generation {Some(_)=>{},None=>{}}
        match p.id {Some(_)=>{},None=>{}}
        match p.team {Some(_)=>{},None=>{}}
    }
    pub proof fn observed(x:Raw,p:Profile)
        requires normalized(x,p),clean(x.name@),clean(x.group@),
            boundary::label(x.name@),boundary::label(x.group@)
        ensures columns(fields_of(record(p)))==Some(Record{
            id:optional(x.id),name:x.name@,group:x.group@,
            generation:match x.generation {Column::Value(t)=>Some(t@),_=>None},
            team:match x.team {Column::Value(t)=>Some(t@),_=>None},active:x.active.unwrap()
        })
    {
        projection(record(p));
    }
    pub open spec fn text(v:Option<String>)->Option<Text> {
        match v {Some(s)=>Some(s@),None=>None}
    }
    pub open spec fn candidate_columns(r:Record,c:Candidate)->bool {
        r.id==c.id && r.team==text(c.team) && r.generation==text(c.generation)
    }
    // The SQL WHERE clause selects the entire name group. The order in
    // which SQLite presents its source ordinals is immaterial to qualify.
    pub open spec fn delivered(rows:Seq<Record>,key:Text,q:Seq<Candidate>,src:Seq<int>)->bool {
        &&& src.len()==q.len()
        &&& forall|j:int|0<=j<q.len() ==> {
            let i=#[trigger] src[j];
            &&& 0<=i<rows.len() && rows[i].name==key
            &&& candidate_columns(rows[i],q[j])
            &&& forall|k:int|0<=k<q.len() && k!=j ==> #[trigger] src[k]!=i
        }
        &&& forall|i:int|0<=i<rows.len() && (#[trigger] rows[i]).name==key ==> src.contains(i)
    }
    pub open spec fn excludes(v:Option<Text>,key:Text)->bool {
        v.is_some() && clean(v.unwrap()) && v.unwrap()!=key
    }
    pub open spec fn target(rows:Seq<Record>,key:Text,t:Text,g:Text,i:int)->bool {
        &&& 0<=i<rows.len() && rows[i].name==key
        &&& clean(t) && clean(g) && rows[i].team==Some(t) && rows[i].generation==Some(g)
        &&& rows[i].id.is_some() && rows[i].id.unwrap()>0
        &&& forall|k:int|0<=k<rows.len() && k!=i && (#[trigger] rows[k]).name==key ==>
            excludes(rows[k].team,t) || excludes(rows[k].generation,g)
    }
    proof fn evidence(r:Record,c:Candidate,t:Text,g:Text)
        requires candidate_columns(r,c)
        ensures (!possible(c,t,g))==(excludes(r.team,t) || excludes(r.generation,g)),
            exact_person(c,t,g)==(clean(t) && clean(g) && r.team==Some(t) && r.generation==Some(g)
                && r.id.is_some() && r.id.unwrap()>0)
    {
        match c.team {None=>{},Some(_)=>{}}
        match c.generation {None=>{},Some(_)=>{}}
    }
    pub proof fn from_table(rows:Seq<Record>,key:Text,q:Seq<Candidate>,src:Seq<int>,t:Text,g:Text,j:int)
        requires delivered(rows,key,q,src),0<=j<q.len()
        ensures single(q,t,g,j)==target(rows,key,t,g,src[j]),q[j].id==rows[src[j]].id
    {
        let i=src[j];
        assert(candidate_columns(rows[i],q[j]));
        evidence(rows[i],q[j],t,g);
        if single(q,t,g,j) {
            assert forall|k:int|0<=k<rows.len() && k!=i && (#[trigger] rows[k]).name==key implies
                excludes(rows[k].team,t) || excludes(rows[k].generation,g) by {
                assert(src.contains(k));
                let a=choose|a:int|0<=a<src.len() && src[a]==k;
                assert(a!=j);
                assert(!possible(q[a],t,g));
                evidence(rows[k],q[a],t,g);
            }
        }
        if target(rows,key,t,g,i) {
            assert forall|a:int|0<=a<q.len() && a!=j implies !#[trigger] possible(q[a],t,g) by {
                let k=src[a];
                assert(k!=i && rows[k].name==key);
                evidence(rows[k],q[a],t,g);
            }
        }
    }
    pub fn qualified_lookup(Ghost(rows):Ghost<Seq<Record>>,Ghost(key):Ghost<Text>,
        q:&[Candidate],Ghost(src):Ghost<Seq<int>>,t:&str,g:&str)->(out:Option<(usize,i64)>)
        requires delivered(rows,key,q@,src)
        ensures out.is_some()==(exists|i:int| #[trigger] target(rows,key,t@,g@,i)),
            match out {
                Some((j,id))=>j<q.len() && target(rows,key,t@,g@,src[j as int])
                    && rows[src[j as int]].id==Some(id),
                None=>true,
            }
    {
        let result=qualify(q,t,g);
        proof {
            if let Some((j,_))=result {
                from_table(rows,key,q@,src,t@,g@,j as int);
                assert(exists|i:int| #[trigger] target(rows,key,t@,g@,i));
            } else {
                assert forall|i:int| !#[trigger] target(rows,key,t@,g@,i) by {
                    if target(rows,key,t@,g@,i) {
                        assert(src.contains(i));
                        let j=choose|j:int|0<=j<src.len() && src[j]==i;
                        from_table(rows,key,q@,src,t@,g@,j);
                        assert(single(q@,t@,g@,j));
                    }
                }
            }
        }
        result
    }
    pub open spec fn ordinals(rows:Seq<Record>,n:nat)->Seq<(int,Document)>
        decreases n
    {
        if n==0 {seq![]} else {ordinals(rows,(n-1) as nat).push((n as int,fields_of(rows[n-1])))}
    }
    pub proof fn positions(rows:Seq<Record>,n:nat)
        requires n<=rows.len(),forall|j:int|0<=j<n ==> boundary::label((#[trigger] rows[j]).name)
            && boundary::label(rows[j].group)
        ensures ordinals(rows,n).len()==n,
            forall|j:int|0<=j<n ==> (#[trigger] ordinals(rows,n)[j]).0==j+1 &&
                columns(ordinals(rows,n)[j].1)==Some(rows[j])
        decreases n
    {
        if n>0 {
            positions(rows,(n-1) as nat);
            projection(rows[n-1]);
            reveal_with_fuel(ordinals,2);
            assert forall|j:int|0<=j<n implies (#[trigger] ordinals(rows,n)[j]).0==j+1 &&
                columns(ordinals(rows,n)[j].1)==Some(rows[j]) by {
                if j<n-1 {assert(ordinals(rows,n)[j]==ordinals(rows,(n-1) as nat)[j]);}
            }
        }
    }
    pub open spec fn totals(rows:Seq<Record>,owner:Text,n:nat)->(nat,nat,nat)
        decreases n
    {
        if n==0 {(0,0,0)} else {
            let prior=totals(rows,owner,(n-1) as nat);
            let p=rows[n-1];
            if p.name!=owner {prior} else {
                (prior.0+1,prior.1+if p.id.is_some() {1nat} else {0nat},
                    prior.2+if p.team.is_some() {1nat} else {0nat})
            }
        }
    }
    // There is no ordering requirement on the first returned row.
    proof fn group_counts(rows:Seq<Record>,name:Text,n:nat)
        requires n<=rows.len()
        ensures totals(rows,name,n).1<=totals(rows,name,n).0,
            totals(rows,name,n).1>0 ==> exists|i:int|0<=i<n &&
                (#[trigger] rows[i]).name==name && rows[i].id.is_some(),
            forall|i:int|0<=i<n && (#[trigger] rows[i]).name==name ==>
                totals(rows,name,n).0>0 &&
                (totals(rows,name,n).0==1 ==> (
                    (totals(rows,name,n).1==1)==rows[i].id.is_some() &&
                    forall|j:int|0<=j<n && j!=i ==> (#[trigger] rows[j]).name!=name))
        decreases n
    {
        if n>0 {
            group_counts(rows,name,(n-1) as nat);
            reveal_with_fuel(totals,2);
            if rows[n-1].name==name && rows[n-1].id.is_some() {
                assert(exists|i:int|0<=i<n && (#[trigger] rows[i]).name==name && rows[i].id.is_some());
            }
            assert forall|i:int|0<=i<n && (#[trigger] rows[i]).name==name implies
                totals(rows,name,n).0>0 &&
                (totals(rows,name,n).0==1 ==> (
                    (totals(rows,name,n).1==1)==rows[i].id.is_some() &&
                    forall|j:int|0<=j<n && j!=i ==> (#[trigger] rows[j]).name!=name)) by {
                if i<n-1 {assert(totals(rows,name,(n-1) as nat).0>0);}
                if totals(rows,name,n).0==1 {
                    assert forall|j:int|0<=j<n && j!=i implies (#[trigger] rows[j]).name!=name by {
                        if j<n-1 && rows[j].name==name {assert(totals(rows,name,(n-1) as nat).0>0);}
                    }
                }
            }
        }
    }
    pub proof fn eligible(rows:Seq<Record>,name:Text)
        requires totals(rows,name,rows.len()).1==1
        ensures totals(rows,name,rows.len()).0>=1,
            exists|i:int|0<=i<rows.len() && (#[trigger] rows[i]).name==name && rows[i].id.is_some()
    {
        group_counts(rows,name,rows.len());
    }
    pub fn filtered_name(Ghost(rows):Ghost<Seq<Record>>,Ghost(key):Ghost<Text>,Ghost(i):Ghost<int>,
        name:&str,id:Option<i64>,more:bool)->(out:Result<i64,&'static str>)
        requires totals(rows,key,rows.len()).1==1,0<=i<rows.len(),
            rows[i].name==key,name@==rows[i].name,id==rows[i].id,
            id.is_some() ==> id.unwrap()>0,more==(totals(rows,key,rows.len()).0>1)
        ensures out.is_ok()==(totals(rows,key,rows.len()).0==1),
            out.is_ok() ==> name@==key && rows[i].id==Some(out.unwrap()) &&
                forall|j:int|0<=j<rows.len() && j!=i ==> (#[trigger] rows[j]).name!=key
    {
        proof {group_counts(rows,key,rows.len());}
        unique_id(id,more)
    }
    // No fixed name, ordinal or number of rows. The two non-null
    // columns can even belong to different people.
    pub proof fn namesakes(rows:Seq<Record>,name:Text,id_pos:int,team_pos:int,n:nat)
        requires n<=rows.len(),0<=id_pos<rows.len(),0<=team_pos<rows.len(),
            forall|i:int|0<=i<n ==> (#[trigger] rows[i]).name==name &&
                rows[i].id.is_some()==(i==id_pos) && rows[i].team.is_some()==(i==team_pos)
        ensures totals(rows,name,n)==(n,if id_pos<n {1nat} else {0nat},if team_pos<n {1nat} else {0nat})
        decreases n
    {
        if n>0 {
            namesakes(rows,name,id_pos,team_pos,(n-1) as nat);
            reveal_with_fuel(totals,2);
            assert(rows[n-1].name==name);
        }
    }
    pub open spec fn team_at(rows:Seq<Record>,key:i64,n:nat)->Option<Option<Text>>
        decreases n
    {
        if n==0 {None} else if rows[n-1].id==Some(key) {Some(rows[n-1].team)}
        else {team_at(rows,key,(n-1) as nat)}
    }
    pub proof fn by_id(rows:Seq<Record>,key:i64,pos:int,n:nat)
        requires n<=rows.len(),0<=pos<rows.len(),
            forall|i:int|0<=i<n ==> ((#[trigger] rows[i]).id==Some(key))==(i==pos)
        ensures team_at(rows,key,n)==if pos<n {Some(rows[pos].team)} else {None}
        decreases n
    {
        if n>0 {
            by_id(rows,key,pos,(n-1) as nat);
            reveal_with_fuel(team_at,2);
        }
    }
    pub open spec fn with_team(rows:Seq<Record>,pos:int,t:Text)->Seq<Record> {
        rows.update(pos,Record{team:Some(t),..rows[pos]})
    }
    pub proof fn revised_team(rows:Seq<Record>,key:i64,pos:int,t:Text)
        requires 0<=pos<rows.len(),
            forall|i:int|0<=i<rows.len() ==> ((#[trigger] rows[i]).id==Some(key))==(i==pos)
        ensures with_team(rows,pos,t).len()==rows.len(),
            forall|i:int|0<=i<rows.len() ==> (#[trigger] with_team(rows,pos,t)[i]).id==rows[i].id &&
                (i!=pos ==> with_team(rows,pos,t)[i]==rows[i]),
            team_at(with_team(rows,pos,t),key,rows.len())==Some(Some(t))
    {
        let next=with_team(rows,pos,t);
        assert forall|i:int|0<=i<next.len() implies ((#[trigger] next[i]).id==Some(key))==(i==pos)
            by {assert(next[i].id==rows[i].id);}
        by_id(next,key,pos,next.len());
    }
    pub open spec fn selected(rows:Seq<Record>,keys:Seq<i64>)->bool {
        &&& forall|i:int|0<=i<keys.len() ==> exists|j:int|0<=j<rows.len() &&
            (#[trigger] rows[j]).id==Some(#[trigger] keys[i])
        &&& forall|j:int|0<=j<rows.len() && (#[trigger] rows[j]).id.is_some() ==>
            keys.contains(rows[j].id.unwrap())
    }
    // SQL does not promise the order of the old IDs. Every delivered
    // ID still has the same witness in a repeated or team-only import.
    pub fn retained(Ghost(rows):Ghost<Seq<Record>>,previous:i64,date:i64,actual:usize,
        old:&[i64],next:&[Option<i64>])->(out:Result<(),usize>)
        requires previous>0,date>=previous,actual==rows.len()>0,selected(rows,old@),
            next.len()==rows.len(),forall|i:int|0<=i<rows.len() ==> #[trigger] next@[i]==rows[i].id
        ensures out==Ok(())
    {
        proof {
            assert forall|i:int|0<=i<old.len() implies in_rows(next@,next.len() as int,#[trigger] old@[i]) by {
                let j=choose|j:int|0<=j<rows.len() && (#[trigger] rows[j]).id==Some(old@[i]);
                assert(next@[j]==Some(old@[i]));
            }
        }
        let no_removals:&[i64]=&[];
        let result=refresh(previous,date,actual,actual,old,next,no_removals);
        assert(no_removals.len()==0);
        assert(result==Ok(()));
        result
    }

    // No removal was authorized. A single lost ID suffices, independently
    // of the SELECT order, anonymous rows, and all other additions.
    pub fn lost_identifier(Ghost(rows):Ghost<Seq<Record>>,Ghost(pos):Ghost<int>,
        previous:i64,date:i64,count:usize,old:&[i64],next:&[Option<i64>])->(out:Result<(),usize>)
        requires 0<=pos<rows.len(),rows[pos].id.is_some(),selected(rows,old@),
            forall|i:int|0<=i<next.len() ==> #[trigger] next@[i]!=rows[pos].id
        ensures out.is_err(),out.unwrap_err()>0
    {
        let removed:&[i64]=&[];
        let result=refresh(previous,date,count,count,old,next,removed);
        proof {
            let id=rows[pos].id.unwrap();
            assert(old@.contains(id));
            let i=choose|i:int|0<=i<old.len() && old@[i]==id;
            assert(!in_rows(next@,next.len() as int,old@[i]));
            retained_all(old@,next@,old@.len());
            assert(omitted(old@,next@,old@.len()).len()>0);
            assert(removed.len()==0);
            if result.is_ok() {assert(result==Ok(()));assert(in_rows(next@,next.len() as int,old@[i]));}
        }
        result
    }

    pub open spec fn renamed(rows:Seq<Record>,pos:int,name:Text)->Seq<Record> {
        rows.update(pos,Record{name,..rows[pos]})
    }
    proof fn sole_count(rows:Seq<Record>,pos:int,name:Text,n:nat)
        requires 0<=pos<rows.len(),rows[pos].id.is_some(),n<=rows.len(),
            forall|i:int|0<=i<rows.len() ==> ((#[trigger] rows[i]).name==name)==(i==pos)
        ensures totals(rows,name,n).0==if pos<n {1nat} else {0nat},
            totals(rows,name,n).1==if pos<n {1nat} else {0nat}
        decreases n
    {
        if n>0 {
            sole_count(rows,pos,name,(n-1) as nat);
            assert((rows[n-1].name==name)==(n-1==pos));
            reveal_with_fuel(totals,2);
        }
    }
    pub open spec fn fresh_owner(rows:Seq<Record>,pos:int,name:Text)->bool {
        &&& 0<=pos<rows.len() && rows[pos].id.is_some() && rows[pos].id.unwrap()>0
        &&& forall|i:int|0<=i<rows.len() && i!=pos ==> (#[trigger] rows[i]).name!=name
    }
    pub proof fn first_id(rows:Seq<Record>,n:nat)
        requires n<=rows.len(),exists|i:int|0<=i<n && (#[trigger] rows[i]).id.is_some()
        ensures exists|pos:int|0<=pos<n && (#[trigger] rows[pos]).id.is_some() &&
            forall|j:int|0<=j<pos ==> (#[trigger] rows[j]).id.is_none()
        decreases n
    {
        if exists|i:int|0<=i<n-1 && (#[trigger] rows[i]).id.is_some() {
            first_id(rows,(n-1) as nat);
            let a=choose|a:int|0<=a<n-1 && (#[trigger] rows[a]).id.is_some() &&
                forall|j:int|0<=j<a ==> (#[trigger] rows[j]).id.is_none();
            assert(0<=a<n && rows[a].id.is_some());
        } else {
            let a=choose|a:int|0<=a<n && (#[trigger] rows[a]).id.is_some();
            assert(a==n-1);
            assert forall|j:int|0<=j<a implies (#[trigger] rows[j]).id.is_none() by {}
        }
    }
    pub proof fn rename_fields(rows:Seq<Record>,pos:int,name:Text)
        requires fresh_owner(rows,pos,name)
        ensures ({
            let after=renamed(rows,pos,name);
            &&& after.len()==rows.len()
            &&& after[pos]==Record{name,..rows[pos]}
            &&& forall|i:int|0<=i<rows.len() ==> (#[trigger] after[i]).id==rows[i].id &&
                (i!=pos ==> after[i]==rows[i]) && (after[i].name==name)==(i==pos)
            &&& totals(after,name,after.len()).0==1 && totals(after,name,after.len()).1==1
        })
    {
        let after=renamed(rows,pos,name);
        assert forall|i:int|0<=i<rows.len() implies (#[trigger] after[i]).id==rows[i].id &&
            (i!=pos ==> after[i]==rows[i]) && (after[i].name==name)==(i==pos)
            by {if i!=pos {assert(rows[i].name!=name);}}
        sole_count(after,pos,name,after.len());
    }
    pub fn rename_refresh(Ghost(rows):Ghost<Seq<Record>>,Ghost(pos):Ghost<int>,name:&str,
        previous:i64,count:usize,old:&[i64],next:&[Option<i64>])->(out:Result<(),usize>)
        requires fresh_owner(rows,pos,name@),0<previous<i64::MAX,count==rows.len(),
            selected(rows,old@),next.len()==rows.len(),
            forall|i:int|0<=i<rows.len() ==> #[trigger] next@[i]==renamed(rows,pos,name@)[i].id
        ensures out==Ok(())
    {
        proof {
            rename_fields(rows,pos,name@);
            assert forall|i:int|0<=i<rows.len() implies #[trigger] next@[i]==rows[i].id by {
                assert(renamed(rows,pos,name@)[i].id==rows[i].id);
            }
        }
        retained(Ghost(rows),previous,previous+1,count,old,next)
    }

    pub proof fn statements()
        ensures POPULATED@=="SELECT EXISTS(SELECT 1 FROM members)"@,
            HEADER@=="SELECT updated_ms, row_count FROM member_snapshot WHERE singleton=1"@,
            COUNT@=="SELECT count(*) FROM members"@,
            IDS@=="SELECT id FROM members WHERE id IS NOT NULL"@,CLEAR@=="DELETE FROM members"@,
            boundary::ADD_PROFILE@=="INSERT INTO members(source_row, profile) VALUES (?,?)"@,
            STAMP@=="INSERT INTO member_snapshot(singleton,updated_ms,row_count) VALUES(1,?,?)
         ON CONFLICT(singleton) DO UPDATE SET updated_ms=excluded.updated_ms,row_count=excluded.row_count"@
    {
        boundary::independent_files();
    }

    pub open spec fn snapshot(s:Seq<Raw>)->bool {
        &&& exists|k:i64| #[trigger] found(s,s.len() as int,k)
        &&& forall|i:int|0<=i<s.len() ==> {
            let x=#[trigger] s[i];
            &&& clean(x.name@) && clean(x.group@)
            &&& boundary::label(x.name@) && boundary::label(x.group@)
            &&& x.active.is_some() && x.team!=Column::Invalid && x.generation!=Column::Invalid
            &&& match x.id {
                Column::Null=>true,
                Column::Value(k)=>k>0 && forall|j:int|0<=j<i ==>
                    (#[trigger] s[j]).id!=Column::Value(k),
                Column::Invalid=>false,
            }
        }
    }
    pub open spec fn identified(s:Seq<Record>,n:nat)->nat
        decreases n
    {
        if n==0 {0} else {identified(s,(n-1) as nat)+if s[n-1].id.is_some() {1nat} else {0nat}}
    }
    proof fn counts(s:Seq<Record>,n:nat)
        requires n<=s.len()
        ensures identified(s,n)<=n,
            forall|i:int|0<=i<n && (#[trigger] s[i]).id.is_some() ==> identified(s,n)>0
        decreases n
    {
        if n>0 {
            counts(s,(n-1) as nat);
            reveal_with_fuel(identified,2);
        }
    }
    pub open spec fn projected(rows:Seq<Profile>)->Seq<Record> {
        Seq::new(rows.len(),|i:int|record(rows[i]))
    }
    pub open spec fn installed(x:Raw,row:Record)->bool {
        &&& row.id==optional(x.id)
        &&& row.name==x.name@ && row.group==x.group@
        &&& row.team==match x.team {Column::Value(t)=>Some(t@),_=>None}
        &&& row.generation==match x.generation {Column::Value(t)=>Some(t@),_=>None}
        &&& Some(row.active)==x.active
        &&& boundary::label(row.name) && boundary::label(row.group)
        &&& columns(fields_of(row))==Some(row)
    }
    #[verifier::rlimit(32)]
    proof fn installed_row(x:Raw,p:Profile)
        requires clean(x.name@),clean(x.group@),boundary::label(x.name@),
            boundary::label(x.group@),normalized(x,p)
        ensures installed(x,record(p))
    {
        assert(record(p).name==x.name@ && record(p).group==x.group@);
        projection(record(p));
    }
    // The installer takes a complete directory. It does not filter out
    // unnamed IDs or deduplicate by owner name before counting the rows.
    #[verifier::rlimit(32)]
    pub fn initial_rows<'a>(raw:&[Raw<'a>])->(out:Result<Vec<Profile<'a>>,(usize,Issue)>)
        requires snapshot(raw@),raw.len()<=i64::MAX
        ensures usable(raw@),match out {
            Err(_)=>false,
            Ok(rows)=>{
                let records=projected(rows@);
                &&& rows.len()==raw.len()==records.len()
                &&& 0<identified(records,records.len())<=raw.len()
                &&& forall|i:int|0<=i<records.len() ==> installed(raw@[i],#[trigger] records[i])
            }
        }
    {
        proof {
            assert forall|i:int|0<=i<raw.len() implies #[trigger] fault(raw@,i).is_none() by {
                let x=raw@[i];
                assert(clean(x.name@) && clean(x.group@));
                assert(!fields::space(x.name@[0] as int) && !fields::space(x.group@[0] as int));
                if let Column::Value(k)=x.id {
                    if found(raw@,i,k) {
                        let j=choose|j:int|0<=j<i && (#[trigger] raw@[j]).id==Column::Value(k);
                        assert(raw@[j].id!=Column::Value(k));
                    }
                }
            }
            assert(usable(raw@));
        }
        let out=profiles(raw);
        proof {
            if let Ok(rows)=&out {
                let records=projected(rows@);
                assert forall|i:int|0<=i<records.len() implies installed(raw@[i],#[trigger] records[i]) by {
                    assert(normalized(raw@[i],rows@[i]));
                    assert(records[i]==record(rows@[i]));
                    installed_row(raw@[i],rows@[i]);
                }
                let k=choose|k:i64| #[trigger] found(raw@,raw.len() as int,k);
                let j=choose|j:int|0<=j<raw.len() && (#[trigger] raw@[j]).id==Column::Value(k);
                assert(records[j].id==Some(k));
                counts(records,records.len());
            }
        }
        out
    }

    // Changing an existing name leaves every identifier (including
    // every earlier ID checked for a duplicate) at the same index.
    pub proof fn owner_edit(before:Seq<Raw>,after:Seq<Raw>,pos:int)
        requires snapshot(before),0<=pos<before.len()==after.len(),
            clean(after[pos].name@),boundary::label(after[pos].name@),
            after[pos]==(Raw{name:after[pos].name,..before[pos]}),
            forall|i:int|0<=i<before.len() && i!=pos ==> #[trigger] after[i]==before[i]
        ensures snapshot(after),
            forall|i:int|0<=i<before.len() ==> (#[trigger] after[i]).id==before[i].id
    {
        assert forall|i:int|0<=i<before.len() implies (#[trigger] after[i]).id==before[i].id by {
            if i!=pos {assert(after[i]==before[i]);}
        }
        let k=choose|k:i64| #[trigger] found(before,before.len() as int,k);
        let j=choose|j:int|0<=j<before.len() && (#[trigger] before[j]).id==Column::Value(k);
        assert(after[j].id==Column::Value(k));
        assert(found(after,after.len() as int,k));
        assert forall|i:int|0<=i<after.len() implies {
            let x=#[trigger] after[i];
            &&& clean(x.name@) && clean(x.group@)
            &&& boundary::label(x.name@) && boundary::label(x.group@)
            &&& x.active.is_some() && x.team!=Column::Invalid && x.generation!=Column::Invalid
            &&& match x.id {
                Column::Null=>true,
                Column::Value(n)=>n>0 && forall|p:int|0<=p<i ==>
                    (#[trigger] after[p]).id!=Column::Value(n),
                Column::Invalid=>false,
            }
        } by {
            if i!=pos {assert(after[i]==before[i]);}
            assert(clean(before[i].name@));
            if let Column::Value(n)=after[i].id {
                assert forall|p:int|0<=p<i implies (#[trigger] after[p]).id!=Column::Value(n) by {
                    assert(before[p].id!=Column::Value(n));
                }
            }
        }
    }

    pub open spec fn identifiable(s:Seq<Raw>,pos:int,key:i64)->bool {
        &&& key>0 && 0<=pos<s.len()
        &&& forall|i:int|0<=i<s.len() ==> (#[trigger] s[i]).id==
            (if i==pos {Column::Value(key)} else {Column::Null}) &&
            s[i].active.is_some() && s[i].team!=Column::Invalid && s[i].generation!=Column::Invalid &&
            clean(s[i].name@) && clean(s[i].group@)
    }
    // Even when every owner name coincides, rows without an identifier
    // neither claim a key nor disappear from the output sequence.
    pub fn one_identifier<'a>(raw:&[Raw<'a>],pos:usize,key:i64)
        ->(out:Result<Vec<Profile<'a>>,(usize,Issue)>)
        requires identifiable(raw@,pos as int,key)
        ensures usable(raw@), match out {
            Err(_)=>false,
            Ok(rows)=>rows.len()==raw.len() && forall|i:int|0<=i<rows.len() ==>
                (#[trigger] rows@[i]).id==(if i==pos {Some(key)} else {None}) &&
                normalized(raw@[i],rows@[i]) && rows@[i].name@==raw@[i].name@ &&
                rows@[i].group@==raw@[i].group@,
        }
    {
        proof {
            assert(raw@[pos as int].id==Column::Value(key));
            assert(found(raw@,raw.len() as int,key));
            assert forall|i:int|0<=i<raw.len() implies #[trigger] fault(raw@,i).is_none() by {
                let x=raw@[i];
                assert(x.id==if i==pos {Column::Value(key)} else {Column::Null});
                if i==pos && found(raw@,i,key) {
                    let j=choose|j:int|0<=j<i && (#[trigger] raw@[j]).id==Column::Value(key);
                    assert(raw@[j].id==Column::Null);
                }
                assert(!fields::space(x.name@[0] as int) && !fields::space(x.group@[0] as int));
            }
            assert(usable(raw@));
        }
        let out=profiles(raw);
        proof {
            if let Ok(rows)=&out {
                assert forall|i:int|0<=i<rows.len() implies
                    (#[trigger] rows@[i]).id==(if i==pos {Some(key)} else {None}) &&
                    normalized(raw@[i],rows@[i]) && rows@[i].name@==raw@[i].name@ &&
                    rows@[i].group@==raw@[i].group@ by {
                    assert(normalized(raw@[i],rows@[i]));
                    assert(raw@[i].id==if i==pos {Column::Value(key)} else {Column::Null});
                }
            }
        }
        out
    }

    #[verifier::prophetic]
    pub open spec fn responses<S,V,E,F:Fn(S,(usize,&V))->Result<S,E>>(
        states:Seq<S>,rows:Seq<V>,write:F,failure:Option<E>)->bool {
        &&& 0<states.len()<=rows.len()+1
        &&& failure.is_none()==(states.len()==rows.len()+1)
        &&& forall|i:int|#![trigger states[i]] 0<=i<states.len() && i<rows.len() ==>
            forall|r:Result<S,E>| #[trigger] write.ensures((states[i],((i+1) as usize,&rows[i])),r) ==>
                r==if i+1<states.len() {Ok(states[i+1])} else {Err(failure.unwrap())}
    }
    proof fn written<S,V,E,F:Fn(S,(usize,&V))->Result<S,E>>(
        states:Seq<S>,rows:Seq<V>,write:F,failure:Option<E>,n:nat,s:S)
        requires rows.len()<=usize::MAX,n<=rows.len(),responses(states,rows,write,failure),
            prefix(states[0],s,rows,n,write)
        ensures n<states.len(),s==states[n as int]
        decreases n
    {
        if n>0 {
            let prev=choose|prev:S|prefix(states[0],prev,rows,(n-1) as nat,write) &&
                #[trigger] write.ensures((prev,(n as usize,&rows[n-1])),Ok(s));
            written(states,rows,write,failure,(n-1) as nat,prev);
            assert(write.ensures((states[n-1],(n as usize,&rows[n-1])),Ok(s)));
            assert(n<states.len());
            assert(s==states[n as int]);
        }
    }
    pub proof fn complete<S,V,E,F:Fn(S,(usize,&V))->Result<S,E>>(
        states:Seq<S>,rows:Seq<V>,write:F,failure:Option<E>,out:Result<(),E>)
        requires rows.len()<=usize::MAX,responses(states,rows,write,failure),
            inserted(states[0],rows,write,out)
        ensures out==match failure {None=>Ok(()),Some(e)=>Err(e)}
    {
        match out {
            Ok(())=>{
                let s=choose|s:S| #[trigger] prefix(states[0],s,rows,rows.len(),write);
                written(states,rows,write,failure,rows.len(),s);
                assert(failure.is_none());
                assert(out==Ok(()));
            },
            Err(e)=>{
                let (s,n)=choose|s:S,n:nat| n<rows.len() && #[trigger] prefix(states[0],s,rows,n,write)
                    && write.ensures((s,((n+1) as usize,&rows[n as int])),Err(e));
                written(states,rows,write,failure,n,s);
                assert(write.ensures((states[n as int],((n+1) as usize,&rows[n as int])),Err(e)));
                assert(n+1==states.len());
                assert(failure==Some(e));
            },
        }
    }
    pub open spec fn ending<E>(refresh:bool,x:Result<(),E>,a:Result<(),E>,m:Result<(),E>,c:Result<(),E>)
        ->Result<(),E>
    {
        if refresh && x.is_err() {x} else if a.is_err() {a} else if m.is_err() {m} else {c}
    }
    pub proof fn finish<T,V,E,X:FnOnce(&T,&str)->Result<(),E>,A:FnOnce(&T,&str,&[V])->Result<(),E>,
        M:FnOnce(&T,&str,(i64,usize))->Result<(),E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,b:Batch<V>,clear:X,append:A,stamp:M,commit:C,out:Result<(),E>,
        x:Result<(),E>,a:Result<(),E>,m:Result<(),E>,c:Result<(),E>)
        requires finished(tx,b,clear,append,stamp,commit,out),
            forall|r:Result<(),E>| b.refresh && #[trigger] clear.ensures((&tx,CLEAR),r) ==> r==x,
            forall|r:Result<(),E>| #[trigger] append.ensures((&tx,boundary::ADD_PROFILE,b.rows),r) ==> r==a,
            forall|r:Result<(),E>| #[trigger] stamp.ensures((&tx,STAMP,(b.date,b.rows.len())),r) ==> r==m,
            forall|r:Result<(),E>| #[trigger] commit.ensures((tx,),r) ==> r==c
        ensures out==ending(b.refresh,x,a,m,c),
            out.is_ok()==((!b.refresh || x.is_ok()) && a.is_ok() && m.is_ok() && c.is_ok())
    {
        if out.is_ok() {
            assert(append.ensures((&tx,boundary::ADD_PROFILE,b.rows),Ok(())));
            assert(stamp.ensures((&tx,STAMP,(b.date,b.rows.len())),Ok(())));
            assert(commit.ensures((tx,),out));
        }
    }
    pub type Table=(Seq<(int,Document)>,Option<(i64,nat)>);
    // D02: changes are published together, after a successful commit.
    // D09: the legal INSERTs and the singleton upsert have their declared effects.
    pub open spec fn visible(old:Table,refresh:bool,rows:Seq<Record>,date:i64,out:Result<(),int>)->Table {
        if out.is_err() {old} else {
            let base=if refresh {seq![]} else {old.0};
            (base+ordinals(rows,rows.len()),Some((date,rows.len())))
        }
    }
    pub proof fn replace(old:Table,refresh:bool,rows:Seq<Record>,date:i64,
        x:Result<(),int>,a:Result<(),int>,m:Result<(),int>,c:Result<(),int>)
        requires refresh || old.0.len()==0,
            forall|i:int|0<=i<rows.len() ==> boundary::label((#[trigger] rows[i]).name)
                && boundary::label(rows[i].group)
        ensures ({
            let out=ending(refresh,x,a,m,c);
            let after=visible(old,refresh,rows,date,out);
            if (refresh && x.is_err()) || a.is_err() || m.is_err() || c.is_err() {after==old} else {
                &&& after.1==Some((date,rows.len()))
                &&& after.0.len()==rows.len()
                &&& forall|i:int|0<=i<rows.len() ==> (#[trigger] after.0[i]).0==i+1 &&
                    columns(after.0[i].1)==Some(rows[i])
                &&& visible(after,true,rows,date,Ok(()))==after
            }
        })
    {
        positions(rows,rows.len());
        if !refresh {assert(old.0 =~= seq![]);}
        assert(seq![]+ordinals(rows,rows.len()) =~= ordinals(rows,rows.len()));
    }

    pub enum Stage {
        Invalid,
        Older,
        Count(usize),
    }
    pub open spec fn stage(raw:Seq<Raw>,date:i64,previous:i64,count:usize)->Stage {
        if !usable(raw) {Stage::Invalid}
        else if date<previous {Stage::Older} else {Stage::Count(count)}
    }
    // For an existing snapshot, only a successful parse reaches the
    // transaction. Count is the first query after the timestamp check.
    pub fn refresh_path<E>(raw:&[Raw],date:i64,header:Result<(i64,usize),E>)->(out:Result<Stage,E>)
        requires date>0
        ensures out==match header {
            Ok((previous,count))=>Ok(stage(raw@,date,previous,count)),
            Err(e)=>if usable(raw@) {Err(e)} else {Ok(Stage::Invalid)},
        }
    {
        let fields=profiles(raw);
        if fields.is_err() {return Ok(Stage::Invalid);}
        let decision=action(false,true,&[]);
        assert(decision==Action::Refresh);
        match version(date,header)? {
            Some((_,n))=>Ok(Stage::Count(n)),
            None=>Ok(Stage::Older),
        }
    }

    // Count how often execution can reach the first query after the
    // timestamp check. No restriction on the subsequent effect there.
    pub struct Attempt<'a> {
        pub date:i64,
        pub raw:Seq<Raw<'a>>,
    }
    pub type Later = spec_fn(Table,int)->Table;
    pub open spec fn progress(old:Table,attempts:Seq<Attempt>,n:nat,later:Later)->(Table,nat)
        decreases n
    {
        if n==0 {(old,0)} else {
            let last=progress(old,attempts,(n-1) as nat,later);
            let input=attempts[n-1];
            match last.0.1 {
                Some((date,count)) if count<=usize::MAX &&
                    stage(input.raw,input.date,date,count as usize) is Count =>
                    (later(last.0,n-1),last.1+1),
                _=>last,
            }
        }
    }
    pub proof fn refused(old:Table,previous:i64,attempts:Seq<Attempt>,n:nat,later:Later)
        requires old.0.len()>0,previous>0,old.1==Some((previous,old.0.len())),
            old.0.len()<=usize::MAX,n<=attempts.len(),
            forall|i:int|0<=i<n ==> (#[trigger] attempts[i]).date>0 &&
                (!usable(attempts[i].raw) || attempts[i].date<previous)
        ensures progress(old,attempts,n,later)==(old,0nat)
        decreases n
    {
        if n>0 {
            refused(old,previous,attempts,(n-1) as nat,later);
            let input=attempts[n-1];
            assert(!usable(input.raw) || input.date<previous);
            assert(!(stage(input.raw,input.date,previous,old.0.len() as usize) is Count));
            reveal_with_fuel(progress,2);
        }
    }
    pub proof fn previous_rows(rows:Seq<Record>,date:i64,attempts:Seq<Attempt>,later:Later)
        requires date>0,0<rows.len()<=i64::MAX,rows.len()<=usize::MAX,
            forall|i:int|0<=i<rows.len() ==> boundary::label((#[trigger] rows[i]).name)
                && boundary::label(rows[i].group),
            forall|i:int|0<=i<attempts.len() ==> (#[trigger] attempts[i]).date>0 &&
                (!usable(attempts[i].raw) || attempts[i].date<date)
        ensures ({
            let initial=visible((seq![],None),false,rows,date,Ok(()));
            let after=progress(initial,attempts,attempts.len(),later).0;
            &&& after.0.len()==rows.len()
            &&& after.1==Some((date,rows.len()))
            &&& forall|i:int|0<=i<rows.len() ==> (#[trigger] after.0[i]).0==i+1 &&
                columns(after.0[i].1)==Some(rows[i])
        })
    {
        replace((seq![],None),false,rows,date,Ok(()),Ok(()),Ok(()),Ok(()));
        let initial=visible((seq![],None),false,rows,date,Ok(()));
        refused(initial,date,attempts,attempts.len(),later);
    }
    // A committed complete rewrite, followed by older snapshots.
    // The newly named row and all other rows stay in the same order.
    pub proof fn after_rename(old:Table,rows:Seq<Record>,pos:int,name:Text,
        date:i64,attempts:Seq<Attempt>,later:Later)
        requires 0<date<i64::MAX,rows.len()<=usize::MAX,fresh_owner(rows,pos,name),
            boundary::label(name),
            forall|i:int|0<=i<rows.len() ==> boundary::label((#[trigger] rows[i]).name)
                && boundary::label(rows[i].group),
            forall|i:int|0<=i<attempts.len() ==> 0<(#[trigger] attempts[i]).date<=date
        ensures ({
            let next=renamed(rows,pos,name);
            let written=visible(old,true,next,(date+1) as i64,Ok(()));
            let final_rows=progress(written,attempts,attempts.len(),later);
            &&& final_rows==(written,0nat) && written.1==Some(((date+1) as i64,rows.len()))
            &&& written.0.len()==rows.len()
            &&& forall|i:int|0<=i<rows.len() ==> columns((#[trigger] written.0[i]).1)==
                Some(if i==pos {Record{name,..rows[pos]}} else {rows[i]})
            &&& totals(next,name,next.len()).0==1 && next[pos].id==rows[pos].id
        })
    {
        rename_fields(rows,pos,name);
        let next=renamed(rows,pos,name);
        assert forall|i:int|0<=i<next.len() implies boundary::label((#[trigger] next[i]).name)
            && boundary::label(next[i].group) by {
            assert(boundary::label(rows[i].group));
            if i!=pos {assert(next[i]==rows[i]);}
        }
        let fresh=(date+1) as i64;
        replace(old,true,next,fresh,Ok(()),Ok(()),Ok(()),Ok(()));
        let written=visible(old,true,next,fresh,Ok(()));
        refused(written,fresh,attempts,attempts.len(),later);
        assert forall|i:int|0<=i<rows.len() implies columns((#[trigger] written.0[i]).1)==
            Some(if i==pos {Record{name,..rows[pos]}} else {rows[i]}) by {
            assert(columns(written.0[i].1)==Some(next[i]));
            if i!=pos {assert(next[i]==rows[i]);}
        }
    }
}
