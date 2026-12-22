//! Validate the complete projected cookie table before touching the store.
//! Account and permit checks also require a textual owner. A web client may
//! use the session and CSRF pair alone.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub type Pair<'a> = (&'a [u8], &'a [u8]);
pub type Object<'a> = Vec<(&'a str, super::fields::Atom<'a>)>;
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn token(b:u8)->bool{
        48<=b<=57 || 65<=b<=90 || 97<=b<=122 ||
        b==33 || 35<=b<=39 || b==42 || b==43 || b==45 || b==46 ||
        94<=b<=96 || b==124 || b==126
    }
    pub open spec fn chars(s:Seq<u8>,key:bool)->bool{
        (!key || s.len()>0) && forall |j:int| #![trigger s[j]] 0<=j<s.len() ==>
            (if key{token(s[j])}else{33<=s[j]<=126 && s[j]!=59})
    }
    pub open spec fn valid(a:Seq<Pair>,i:int)->bool{
        &&& chars(a[i].0@,true) && chars(a[i].1@,false)
        &&& forall |j:int| 0<=j<i ==> (#[trigger] a[j]).0@!=a[i].0@
    }
    pub open spec fn found(a:Seq<Pair>,k:Seq<u8>,i:int)->bool{
        0<=i<a.len() && a[i].0@==k && a[i].1.len()>0
    }
    pub open spec fn has(a:Seq<Pair>,k:Seq<u8>)->bool{
        exists |i:int| #[trigger] found(a,k,i)
    }
    pub open spec fn session()->Seq<u8>{seq![83u8,69,83,83,68,65,84,65]}
    pub open spec fn csrf()->Seq<u8>{seq![98u8,105,108,105,95,106,99,116]}
    pub open spec fn owner()->Seq<u8>{seq![68u8,101,100,101,85,115,101,114,73,68]}
    pub open spec fn accepted(a:Seq<Pair>)->bool{
        &&& forall |i:int| 0<=i<a.len() ==> #[trigger] valid(a,i)
        &&& has(a,session()) && has(a,csrf())
    }
    pub open spec fn user(a:Seq<Pair>,i:int)->bool{
        let v=a[i].1;
        &&& found(a,owner(),i) && v.len()<=20 && v[0]!=48
        &&& forall |j:int| 0<=j<v.len() ==> 48<=#[trigger] v[j]<=57
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==chars(s@,key)))]
fn bytes(s: &[u8], key: bool) -> bool {
    if key && s.is_empty() {
        return false;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        forall |j:int| #![trigger s[j]] 0<=j<i ==> (if key{token(s[j])}else{33<=s[j]<=126 && s[j]!=59}),
        decreases s.len()-i))]
    while i < s.len() {
        let b = s[i];
        let ok = if key {
            matches!(b,48..=57|65..=90|97..=122|33|35..=39|42|43|45|46|94..=96|124|126)
        } else {
            (33..=126).contains(&b) && b != b';'
        };
        if !ok {
            return false;
        }
        i += 1;
    }
    true
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires i<a.len(),ensures r==valid(a@,i as int)))]
fn row(a: &[Pair<'_>], i: usize) -> bool {
    if !bytes(a[i].0, true) || !bytes(a[i].1, false) {
        return false;
    }
    let mut j = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant j<=i<a.len(),
        forall |k:int| 0<=k<j ==> (#[trigger] a[k]).0@!=a[i as int].0@,decreases i-j))]
    while j < i {
        if super::editing::same_bytes(a[j].0, a[i].0) {
            return false;
        }
        j += 1;
    }
    true
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==has(a@,key@),r.is_some() ==> found(a@,key@,r.unwrap() as int)))]
fn lookup(a: &[Pair<'_>], key: &[u8]) -> Option<usize> {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),
        forall |j:int| j<i ==> !#[trigger] found(a@,key@,j),decreases a.len()-i))]
    while i < a.len() {
        if !a[i].1.is_empty() && super::editing::same_bytes(a[i].0, key) {
            #[cfg(verus_keep_ghost)]
            proof! {assert(found(a@,key@,i as int));}
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==accepted(a@),
    r.is_some() ==> found(a@,session(),r.unwrap() as int)))]
pub fn web(a: &[Pair<'_>]) -> Option<usize> {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),
        forall |k:int| 0<=k<i ==> #[trigger] valid(a@,k),decreases a.len()-i))]
    while i < a.len() {
        if !row(a, i) {
            return None;
        }
        i += 1;
    }
    lookup(a, &[98, 105, 108, 105, 95, 106, 99, 116])?;
    lookup(a, &[83, 69, 83, 83, 68, 65, 84, 65])
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(accepted(a@) && exists |i:int| #[trigger] user(a@,i)),
    r.is_some() ==> user(a@,r.unwrap().0 as int) && found(a@,session(),r.unwrap().1 as int)))]
pub fn identity(a: &[Pair<'_>]) -> Option<(usize, usize)> {
    let s = web(a)?;
    let id = lookup(a, &[68, 101, 100, 101, 85, 115, 101, 114, 73, 68])?;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |i:int| #[trigger] user(a@,i) implies id==i by {
            if i<id{assert(valid(a@,id as int));}
            if i>id{assert(valid(a@,i));}
        }
    }
    if !super::identifier(a[id].1) {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(user(a@,id as int));}
    Some((id, s))
}

#[cfg_attr(verus_keep_ghost,verus_spec(k=>ensures k@=="cookies"@))]
pub fn key() -> &'static str {
    "cookies"
}
#[cfg_attr(verus_keep_ghost,verus_spec(k=>ensures k@=="cookie_info"@))]
pub fn container() -> &'static str {
    "cookie_info"
}
#[cfg(verus_keep_ghost)]
verus! {
    use super::fields::{field,string};
    pub open spec fn complete(row:Object)->bool{
        string(field(row@,"name")).is_some() && string(field(row@,"value")).is_some()
    }
    pub open spec fn pairs<'a>(table:Seq<Object<'a>>)->Seq<Pair<'a>>{
        Seq::new(table.len(),|i:int| (string(field(table[i]@,"name")).unwrap(),
            string(field(table[i]@,"value")).unwrap()))
    }
    pub open spec fn usable(table:Option<&[Object]>)->bool{
        &&& table.is_some()
        &&& forall |i:int|0<=i<table.unwrap().len() ==> #[trigger] complete(table.unwrap()[i])
        &&& accepted(pairs(table.unwrap()@))
    }
    pub open spec fn with_uid(p:Seq<Pair>)->bool{
        accepted(p) && exists |i:int| #[trigger] user(p,i)
    }
    pub open spec fn principal_of(p:Seq<Pair>,v:Pair)->bool{
        &&& exists |i:int| #[trigger] user(p,i) && p[i].1==v.0
        &&& exists |j:int| #[trigger] found(p,session(),j) && p[j].1==v.1
    }
    pub open spec fn encoded(p:Seq<Pair>,n:nat)->Seq<u8> decreases n{
        if n==0{Seq::empty()}else{
            encoded(p,(n-1) as nat)+(if n==1 {seq![]}else{seq![59u8,32]})+
                p[n-1].0@+seq![61u8]+p[n-1].1@
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==usable(input),
    r.is_some() ==> r.unwrap()@==pairs(input.unwrap()@) && accepted(r.unwrap()@)))]
pub fn verified<'a>(input: Option<&[Object<'a>]>) -> Option<Vec<Pair<'a>>> {
    use super::fields::{read, text};
    let table = input?;
    let mut p = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=table.len(),i==p.len(),input==Some(table),
        forall |j:int|0<=j<i ==> #[trigger] complete(table[j]),
        forall |j:int|0<=j<i ==> #[trigger] p[j]==pairs(table@)[j],decreases table.len()-i))]
    while i < table.len() {
        let row = &table[i];
        let (Some(name), Some(value)) = (text(read(row, "name")), text(read(row, "value"))) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!complete(table[i as int]));assert(!complete(input.unwrap()[i as int]));}
            return None;
        };
        #[cfg(verus_keep_ghost)]
        proof! {assert(pairs(table@)[i as int]==(name,value));}
        p.push((name, value));
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(p@ =~= pairs(table@));}
    web(&p)?;
    Some(p)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(usable(input) && with_uid(pairs(input.unwrap()@))),
    r.is_some() ==> principal_of(pairs(input.unwrap()@),r.unwrap())))]
pub fn principal<'a>(input: Option<&[Object<'a>]>) -> Option<Pair<'a>> {
    let p = verified(input)?;
    let (owner, session_index) = identity(&p)?;
    Some((p[owner].1, p[session_index].1))
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==with_uid(p@),
    r.is_some() ==> exists |i:int| #[trigger] user(p@,i) && p[i].1==r.unwrap()))]
fn local_uid<'a>(p: &[Pair<'a>]) -> Option<&'a [u8]> {
    let (i, _) = identity(p)?;
    Some(p[i].1)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==usable(input),r.is_some() ==> ({
        let p=pairs(input.unwrap()@);
        &&& r.unwrap().0@==encoded(p,p.len())
        &&& r.unwrap().1.is_some()==with_uid(p)
        &&& r.unwrap().1.is_some() ==> exists |i:int| #[trigger] user(p,i) && p[i].1==r.unwrap().1.unwrap()
    })))]
pub fn header<'a>(input: Option<&[Object<'a>]>) -> Option<(Vec<u8>, Option<&'a [u8]>)> {
    let p = verified(input)?;
    let owner = local_uid(&p);
    let mut bytes = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=p.len(),bytes@==encoded(p@,i as nat),
        decreases p.len()-i))]
    while i < p.len() {
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(encoded,2);}
        if i > 0 {
            bytes.push(59);
            bytes.push(32);
        }
        bytes.extend_from_slice(p[i].0);
        bytes.push(61);
        bytes.extend_from_slice(p[i].1);
        i += 1;
    }
    Some((bytes, owner))
}
#[cfg(verus_keep_ghost)]
verus! {
    fn duplicate_login<'a>(rows:&[Object<'a>],i:usize,j:usize)->(r:Option<Pair<'a>>)
        ensures j<i<rows.len() && complete(rows[i as int]) && complete(rows[j as int]) &&
            string(field(rows[j as int]@,"name")).unwrap()@==string(field(rows[i as int]@,"name")).unwrap()@
            ==> r.is_none()
    {
        let r=principal(Some(rows));
        proof{
            if r.is_some() && j<i<rows.len(){
                let p=pairs(rows@);
                assert(valid(p,i as int));
                assert(p[j as int].0@!=p[i as int].0@);
            }
        }
        r
    }
    fn rejected(table:Option<&[Object]>,i:usize,j:usize){
        let Some(data)=verified(table) else{return;};
        let rows=table.unwrap();
        assert(rows.len()==data.len());
        if i<rows.len(){
            assert(complete(rows[i as int]));
            assert(valid(data@,i as int));
            assert(data[i as int].1.len()>0 ==> data[i as int].1[0]!=32);
            if j<i{
                assert(complete(rows[j as int]));
                assert(data[j as int].0@!=data[i as int].0@);
                assert(data[i as int]==pairs(rows@)[i as int]);
                assert(data[j as int]==pairs(rows@)[j as int]);
                assert(string(field(rows[j as int]@,"name")).unwrap()@!=string(field(rows[i as int]@,"name")).unwrap()@);
            }
        }
    }
    fn web_pair(session_value:&[u8],csrf_value:&[u8]){
        let s:&[u8]=&[83,69,83,83,68,65,84,65];
        let c:&[u8]=&[98,105,108,105,95,106,99,116];
        let table:&[Pair]=&[(s,session_value),(c,csrf_value)];
        let result=web(table);
        let exact=chars_seen(session_value) && chars_seen(csrf_value);
        proof{
            assert(!(has(table@,owner()))) by{
                assert forall |i:int| !#[trigger] found(table@,owner(),i) by{
                    if 0<=i<2{assert(i==0 || i==1);assert(table@[i].0@[0]!=owner()[0]);}
                }
            }
            assert(chars(session(),true)) by {
                assert forall |j:int| 0<=j<8 implies token(#[trigger] session()[j]) by {
                    assert(j==0 || j==1 || j==2 || j==3 || j==4 || j==5 || j==6 || j==7);
                }
            }
            assert(chars(csrf(),true)) by {
                assert forall |j:int| 0<=j<8 implies token(#[trigger] csrf()[j]) by {
                    assert(j==0 || j==1 || j==2 || j==3 || j==4 || j==5 || j==6 || j==7);
                }
            }
            assert(session()!=csrf()) by {assert(session()[0]!=csrf()[0]);}
            if exact {
                assert(found(table@,session(),0) && found(table@,csrf(),1));
                assert forall |i:int| 0<=i<2 implies #[trigger] valid(table@,i) by {assert(i==0 || i==1);}
            }else if result.is_some(){
                let i=choose |i:int| found(table@,session(),i);
                let j=choose |j:int| found(table@,csrf(),j);
                assert(i==0 && j==1);
                assert(valid(table@,0) && valid(table@,1));
            }
            assert(result.is_some()==exact);
        }
        let only_one=web(&[(s,session_value)]);
        let only_other=web(&[(c,csrf_value)]);
        assert(only_one.is_none() && only_other.is_none());
    }
    fn chars_seen(s:&[u8])->(r:bool)
        ensures r==(s.len()>0 && chars(s@,false))
    { !s.is_empty() && bytes(s,false) }
}
