//! A new list is constructed per clip. Speaker references cannot use a
//! preceding clip's declarations, even when both clips share a palette.
use super::fields::{self, Atom};
use super::sql::{Plan, Value::Int};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn member(v:Atom)->int{
        let b=fields::string(v);
        if b.is_some() && super::codec::canonical(b.unwrap()@) {
            super::decimal_value(b.unwrap()@,b.unwrap()@.len())
        }else{-1}
    }
    pub open spec fn increasing(a:Seq<i64>)->bool{
        forall |i:int,j:int| 0<=i<j<a.len() ==> #[trigger] a[i]<#[trigger] a[j]
    }
    pub open spec fn guest(a:Seq<Atom>,host:i64,i:int)->bool{
        &&& member(a[i])>0 && member(a[i])!=host
        &&& forall |j:int| 0<=j<i ==> member(#[trigger] a[j])!=member(a[i])
    }
    pub open spec fn listed(a:Seq<Atom>,n:int,k:int)->bool{
        exists |i:int| 0<=i<n && member(#[trigger] a[i])==k
    }
    pub open spec fn allowed(a:Seq<Atom>,h:i64,s:Atom)->bool{
        member(s)>0 && (member(s)==h || listed(a,a.len() as int,member(s)))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(member(v)>0),r.is_some() ==> r.unwrap()==member(v)))]
fn id(v: Atom<'_>) -> Option<i64> {
    super::codec::positive(fields::text(v)?)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires increasing(old(a)@),old(a)@.len()<usize::MAX,
    ensures r==!old(a)@.contains(v),increasing(final(a)@),
    final(a)@.len()==old(a)@.len()+if r {1int}else{0int},
    forall |k:i64| #[trigger] final(a)@.contains(k)==(old(a)@.contains(k)||k==v)))]
fn add(a: &mut Vec<i64>, v: i64) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=a.len(),a@==old(a)@,increasing(a@),
        forall |j:int| 0<=j<i ==> #[trigger] a@[j]<v,
        decreases a.len()-i))]
    while i < a.len() && a[i] < v {
        i += 1;
    }
    if i < a.len() && a[i] == v {
        #[cfg(verus_keep_ghost)]
        proof! {assert(a@.contains(v));}
        return false;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |j:int| i<=j<a.len() implies #[trigger] a@[j]>v by {
            if j>i {assert(a@[i as int]<a@[j]);}
        }
        assert(!a@.contains(v));
    }
    a.insert(i, v);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |j:int,k:int| 0<=j<k<a.len() implies #[trigger] a@[j]<#[trigger] a@[k] by {
            if j<i && k<i {assert(old(a)@[j]<old(a)@[k]);}
            if j>i {assert(old(a)@[j-1]<old(a)@[k-1]);}
        }
        assert forall |k:i64| #[trigger] a@.contains(k)==(old(a)@.contains(k)||k==v) by {
            if a@.contains(k){
                let j=choose |j:int| 0<=j<a.len() && a@[j]==k;
                if j<i{assert(old(a)@[j]==k);}else if j>i{assert(old(a)@[j-1]==k);}
            }
            if old(a)@.contains(k){
                let j=choose |j:int| 0<=j<old(a)@.len() && old(a)@[j]==k;
                if j<i{assert(a@[j]==k);}else{assert(a@[j+1]==k);}
            }
            if k==v{assert(a@[i as int]==k);}
        }
    }
    true
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(host>0 && declaration==Atom::List(a.len() as usize)
        && (forall |i:int| 0<=i<a.len() ==> #[trigger] guest(a@,host,i))
        && (forall |i:int| 0<=i<speakers.len() ==> #[trigger] allowed(a@,host,speakers[i]))),
    r.is_some() ==> increasing(r.unwrap()@) && r.unwrap()@.len()==a.len() &&
        (forall |k:i64| #[trigger] r.unwrap()@.contains(k)==listed(a@,a.len() as int,k as int))))]
pub fn participants(
    host: i64,
    declaration: Atom<'_>,
    a: &[Atom<'_>],
    speakers: &[Atom<'_>],
) -> Option<Vec<i64>> {
    if host <= 0 || fields::length(declaration) != Some(a.len()) {
        return None;
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),host>0,out@.len()==i,increasing(out@),
        forall |j:int| 0<=j<i ==> #[trigger] guest(a@,host,j),
        forall |k:i64| #[trigger] out@.contains(k)==listed(a@,i as int,k as int),
        decreases a.len()-i))]
    while i < a.len() {
        let Some(v) = id(a[i]) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!guest(a@,host,i as int));}
            return None;
        };
        if v == host || !add(&mut out, v) {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!guest(a@,host,i as int));}
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(guest(a@,host,i as int));
            assert forall |k:i64| #[trigger] out@.contains(k)==listed(a@,i+1,k as int) by {
                if k==v{assert(member(a[i as int])==k);}
                else if listed(a@,i+1,k as int){
                    let j=choose |j:int| 0<=j<=i && member(#[trigger] a[j])==k;
                    assert(j<i);
                }
            }
        }
        i += 1;
    }
    let mut j = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        j<=speakers.len(),host>0,
        forall |k:int| 0<=k<j ==> #[trigger] allowed(a@,host,speakers[k]),
        forall |k:i64| #[trigger] out@.contains(k)==listed(a@,a.len() as int,k as int),
        decreases speakers.len()-j))]
    while j < speakers.len() {
        let Some(v) = id(speakers[j]) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!allowed(a@,host,speakers[j as int]));}
            return None;
        };
        let ok = super::boundary::declared_speaker(host, v, &out);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(out@.contains(v)==listed(a@,a.len() as int,v as int));
            assert(ok==allowed(a@,host,speakers[j as int]));
        }
        if !ok {
            return None;
        }
        j += 1;
    }
    Some(out)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn voices<'a>(lines:Seq<Vec<Atom<'a>>>,n:nat)->Seq<Atom<'a>> decreases n{
        if n==0{Seq::empty()}else{
            let prior=voices(lines,(n-1) as nat);
            if lines[n-1].len()>4{prior.push(lines[n-1][4])}else{prior}
        }
    }
    pub open spec fn legal_line(a:Seq<Atom>,host:i64,line:Vec<Atom>)->bool{
        line.len()<=4 || allowed(a,host,line[4])
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(k=>ensures k.0@=="guests"@,k.1@=="lines"@))]
pub fn keys() -> (&'static str, &'static str) {
    ("guests", "lines")
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(host>0 && declaration==Atom::List(ids.len() as usize)
        && (forall |i:int| 0<=i<ids.len() ==> #[trigger] guest(ids@,host,i))
        && (forall |i:int| 0<=i<lines.len() ==> #[trigger] legal_line(ids@,host,lines[i]))),
    r.is_some() ==> increasing(r.unwrap()@) && r.unwrap()@.len()==ids.len() &&
        (forall |k:i64| #[trigger] r.unwrap()@.contains(k)==listed(ids@,ids.len() as int,k as int))))]
pub fn clip(
    host: i64,
    declaration: Atom<'_>,
    ids: &[Atom<'_>],
    lines: &[Vec<Atom<'_>>],
) -> Option<Vec<i64>> {
    let mut speakers = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=lines.len(),speakers.len()<=i,
        speakers@==voices(lines@,i as nat),
        (forall |k:int|0<=k<i ==> #[trigger] legal_line(ids@,host,lines[k])) ==
        (forall |j:int|0<=j<speakers.len() ==> #[trigger] allowed(ids@,host,speakers[j])),
        decreases lines.len()-i))]
    while i < lines.len() {
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal_with_fuel(voices,2);
            let v=speakers@;
            let w=voices(lines@,(i+1) as nat);
            let ok=forall |k:int|0<=k<i ==> #[trigger] legal_line(ids@,host,lines[k]);
            let current=legal_line(ids@,host,lines[i as int]);
            assert((forall |k:int|0<=k<=i ==> #[trigger] legal_line(ids@,host,lines[k]))==(ok&&current));
            if ok && current {
                assert forall |j:int|0<=j<w.len() implies #[trigger] allowed(ids@,host,w[j]) by{
                    if j<v.len(){assert(w[j]==v[j]);}else{assert(w[j]==lines[i as int][4]);}
                }
            }else if forall |j:int|0<=j<w.len() ==> #[trigger] allowed(ids@,host,w[j]){
                assert forall |j:int|0<=j<v.len() implies #[trigger] allowed(ids@,host,v[j]) by{assert(w[j]==v[j]);}
                if lines[i as int].len()>4{assert(w[v.len() as int]==lines[i as int][4]);}
                assert(false);
            }
        }
        if lines[i].len() > 4 {
            speakers.push(lines[i][4]);
        }
        i += 1;
    }
    participants(host, declaration, ids, &speakers)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(by_name && !by_id)))]
pub fn needs_migration(by_name: bool, by_id: bool) -> bool {
    by_name && !by_id
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="SELECT coalesce(official_hex,on_dark),on_light,on_dark,underline,paper,source FROM support_colors WHERE member_id=?"@,
    p.args@==seq![Int(member)]))]
pub fn palette(member: i64) -> Plan<'static> {
    Plan {
        sql: "SELECT coalesce(official_hex,on_dark),on_light,on_dark,underline,paper,source FROM support_colors WHERE member_id=?",
        args: vec![Int(member)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.0@==if known {"palette_required"@} else {"guests_unconfirmed"@},
    r.1@==if known {"choose_color"@} else {"identify_guests"@}))]
pub fn missing(known: bool) -> (&'static str, &'static str) {
    if known {
        ("palette_required", "choose_color")
    } else {
        ("guests_unconfirmed", "identify_guests")
    }
}

// Keyword evidence can record a reported issue. This does not authorize
// rendering, which still requires the successful cast returned by inspect.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==match (observed,issue) {
    (Ok(value),_)=>Ok(value),
    (Err(_),Some(value))=>Ok(value),
    (Err(e),None)=>Err(e),
}))]
pub fn evidence<V, E>(observed: Result<V, E>, issue: Option<V>) -> Result<V, E> {
    match observed {
        Ok(value) => Ok(value),
        Err(err) => match issue {
            Some(value) => Ok(value),
            None => Err(err),
        },
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn selected<V>(p:Plan,colors:Map<i64,V>)->Option<V> {
        if p.args@.len()!=1 {None} else {match p.args@[0] {
            Int(id)=>if colors.contains_key(id) {Some(colors[id])} else {None},
            _=>None,
        }}
    }

    // A declared solo clip with no available host palette has a known
    // identity. Extra rows for other members do not supply a host color.
    pub fn solo<V,E>(host:i64,ids:&[Atom],lines:&[Vec<Atom>],Ghost(colors):Ghost<Map<i64,V>>,
        report:V,err:E)->(out:Result<V,E>)
        requires host>0,ids.len()==0,lines.len()==0,!colors.contains_key(host)
        ensures out==Ok(report)
    {
        let participants=clip(host,Atom::List(ids.len()),ids,lines);
        let known=participants.is_some();
        assert(known && participants.unwrap()@.len()==0);
        let plan=palette(host);
        assert(selected(plan,colors).is_none());
        let expected=[host];
        let ready=super::same_cast(known,false,&expected,&[]);
        assert(!ready);
        let (error,next)=missing(known);
        assert(error@=="palette_required"@ && next@=="choose_color"@);
        evidence(Err(err),Some(report))
    }
}
