//! Rule names need a unique row, even across global and member-specific scopes.
use super::{Keyword, graph, sql};
use sql::Value::{Int, Text};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
type Rule<'a> = (&'a str, &'a str);

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.sql@=="SELECT owner,term,rule FROM keyword_rules WHERE owner IN (0,?1) ORDER BY owner,term"@,
    r.args@==seq![Int(member)]))]
pub fn query(member: i64) -> sql::Plan<'static> {
    sql::Plan {
        sql: "SELECT owner,term,rule FROM keyword_rules WHERE owner IN (0,?1) ORDER BY owner,term",
        args: vec![Int(member)],
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==seq!["owner","term","rule"]))]
pub fn columns() -> [&'static str; 3] {
    ["owner", "term", "rule"]
}

#[cfg_attr(verus_keep_ghost,verus_spec(id=>ensures
    match id {None=>owner<=0,Some(v)=>owner>0 && v@==graph::dec(owner as int)}))]
pub fn member_id(owner: i64) -> Option<String> {
    if owner > 0 {
        Some(graph::decimal(owner as u128, 0))
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(
    (owner==0 || owner==member && owner>0) && stored@==derived@)))]
pub fn belongs(member: i64, owner: i64, stored: &str, derived: &str) -> bool {
    super::keyword_scope(owner, member) && stored == derived
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(owner==scope && id>0 && person==Some(id))))]
pub fn same_person(owner: i64, id: i64, scope: i64, person: Option<i64>) -> bool {
    owner == scope && id > 0 && person == Some(id)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn unused(keys:Seq<String>,key:Seq<char>)->bool{
        forall|j:int|0<=j<keys.len() ==> #[trigger] keys[j]@!=key
    }
}
// A normalized key is used for comparison only. Retain the first original
// spelling and preserve every previously saved alias, in order.
#[cfg_attr(verus_keep_ghost,verus_spec(ensures
    final(values)@==if term@!=key@ && unused(old(keys)@,key@){old(values)@.push(raw)}else{old(values)@},
    final(keys)@==if term@!=key@ && unused(old(keys)@,key@){old(keys)@.push(key)}else{old(keys)@},
    old(values).len()==old(keys).len() ==> final(values).len()==final(keys).len()))]
pub fn merge_alias(
    values: &mut Vec<String>,
    keys: &mut Vec<String>,
    term: &str,
    key: String,
    raw: String,
) {
    if key.as_str() == term {
        return;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=keys.len(),
        forall|j:int|0<=j<i ==> #[trigger] keys@[j]@!=key@,
        decreases keys.len()-i))]
    while i < keys.len() {
        if keys[i].as_str() == key.as_str() {
            return;
        }
        i += 1;
    }
    values.push(raw);
    keys.push(key);
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Change<'a> {
    Remove,
    Add(&'a str),
    Update(&'a str),
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures match operation{
    Change::Remove=>r.sql@=="DELETE FROM keyword_rules WHERE owner=?1 AND term=?2"@ &&
        r.args@==seq![Int(owner),Text(term)],
    Change::Add(body)=>r.sql@=="INSERT INTO keyword_rules(owner,term,rule) VALUES(?1,?2,?3) ON CONFLICT(owner,term) DO NOTHING"@ &&
        r.args@==seq![Int(owner),Text(term),Text(body)],
    Change::Update(body)=>r.sql@=="INSERT INTO keyword_rules(owner,term,rule) VALUES(?1,?2,?3) ON CONFLICT(owner,term) DO UPDATE SET rule=excluded.rule"@ &&
        r.args@==seq![Int(owner),Text(term),Text(body)],
}))]
pub fn mutation<'a>(owner: i64, term: &'a str, operation: Change<'a>) -> sql::Plan<'a> {
    let mut args = vec![Int(owner), Text(term)];
    let sql = match operation {
        Change::Remove => "DELETE FROM keyword_rules WHERE owner=?1 AND term=?2",
        Change::Add(body) => {
            args.push(Text(body));
            "INSERT INTO keyword_rules(owner,term,rule) VALUES(?1,?2,?3) ON CONFLICT(owner,term) DO NOTHING"
        }
        Change::Update(body) => {
            args.push(Text(body));
            "INSERT INTO keyword_rules(owner,term,rule) VALUES(?1,?2,?3) ON CONFLICT(owner,term) DO UPDATE SET rule=excluded.rule"
        }
    };
    sql::Plan { sql, args }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(n==1 || (n==0 && operation is Add))))]
pub fn affected(operation: Change, n: usize) -> bool {
    n == 1 || (n == 0 && matches!(operation, Change::Add(_)))
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Selector {
    Bare,
    Term,
    Person,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Candidate {
    pub owner: i64,
    pub person: Option<i64>,
    pub normalized: String,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn writable(name:Seq<char>,id:Option<i64>)->bool{
        name.len()>0 && (id.is_none() || id.unwrap()>0)
    }
    pub open spec fn stored(name:Seq<char>,id:Option<i64>)->Seq<char>{
        match id{None=>name,Some(n)=>"person:"@+graph::dec(n as int)}
    }
    pub open spec fn scope(owner:i64,key:Seq<char>)->Seq<char>{
        let n=if owner<0{seq!['-']+graph::dec(-(owner as int))}else{graph::dec(owner as int)};
        n+seq!['/']+key
    }
    pub open spec fn kind(s:Seq<char>)->Selector{
        if s.len()>=7 && s.take(7)=="person:"@{Selector::Person}
        else if s.len()>=5 && s.take(5)=="term:"@{Selector::Term}
        else{Selector::Bare}
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==writable(name@,person),r.is_some() ==> r.unwrap()@==stored(name@,person)))]
pub fn key(name: &str, person: Option<i64>) -> Option<String> {
    if name.is_empty() {
        return None;
    }
    match person {
        None => Some(name.to_owned()),
        Some(id) if id > 0 => {
            let mut s = "person:".to_owned();
            s.push_str(&graph::decimal(id as u128, 0));
            Some(s)
        }
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==scope(owner,key@)))]
pub fn scoped(owner: i64, key: &str) -> String {
    let mut id = graph::integer(owner);
    id.push('/');
    id.push_str(key);
    #[cfg(verus_keep_ghost)]
    proof! {assert(id@ =~= scope(owner,key@));}
    id
}

// Prefixes are literal. A person key is matched byte-for-byte against
// its canonical decimal spelling. Only text and bare names are normalized.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.0==kind(input@),
    r.1@==if r.0==Selector::Term{input@.skip(5)}else{input@}))]
pub fn selector(input: &str) -> (Selector, String) {
    let s: Vec<char> = input.chars().collect();
    let person = s.len() >= 7
        && s[0] == 'p'
        && s[1] == 'e'
        && s[2] == 'r'
        && s[3] == 's'
        && s[4] == 'o'
        && s[5] == 'n'
        && s[6] == ':';
    let term =
        s.len() >= 5 && s[0] == 't' && s[1] == 'e' && s[2] == 'r' && s[3] == 'm' && s[4] == ':';
    #[cfg(verus_keep_ghost)]
    proof! {
        reveal_strlit("person:");reveal_strlit("term:");
        if s.len()>=7{
            assert(s@.take(7) =~= seq![s@[0],s@[1],s@[2],s@[3],s@[4],s@[5],s@[6]]);
            assert(person==(s@.take(7)=="person:"@)) by{
                if person{assert(s@.take(7) =~= "person:"@);}
            }
        }
        if s.len()>=5{
            assert(s@.take(5) =~= seq![s@[0],s@[1],s@[2],s@[3],s@[4]]);
            assert(term==(s@.take(5)=="term:"@)) by{
                if term{assert(s@.take(5) =~= "term:"@);}
            }
        }
    }
    if person {
        return (Selector::Person, input.to_owned());
    }
    if !term {
        return (Selector::Bare, input.to_owned());
    }
    let mut text = String::new();
    let mut i = 5usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant 5<=i<=s.len(),
        text@==s@.subrange(5,i as int),decreases s.len()-i))]
    while i < s.len() {
        text.push(s[i]);
        #[cfg(verus_keep_ghost)]
        proof! {assert(text@ =~= s@.subrange(5,i+1));}
        i += 1;
    }
    (Selector::Term, text)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn candidate(x:Candidate,owner:i64,mode:Selector,name:Seq<char>)->bool{
        x.owner==owner && writable(x.normalized@,x.person) && match mode{
            Selector::Person=>x.person.is_some() && stored(x.normalized@,x.person)==name,
            Selector::Term=>x.person.is_none() && x.normalized@==name,
            Selector::Bare=>x.normalized@==name,
        }
    }
    pub open spec fn only(a:Seq<Candidate>,owner:i64,mode:Selector,name:Seq<char>,i:int)->bool{
        &&& 0<=i<a.len() && candidate(a[i],owner,mode,name)
        &&& forall|j:int|0<=j<a.len() && #[trigger] candidate(a[j],owner,mode,name) ==> i==j
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==candidate(*x,owner,mode,name@)))]
fn matches(x: &Candidate, owner: i64, mode: Selector, name: &str) -> bool {
    if x.owner != owner {
        return false;
    }
    let Some(storage) = key(&x.normalized, x.person) else {
        return false;
    };
    match mode {
        Selector::Person => x.person.is_some() && storage.as_str() == name,
        Selector::Term => x.person.is_none() && x.normalized.as_str() == name,
        Selector::Bare => x.normalized.as_str() == name,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(exists|i:int| #[trigger] only(a@,owner,mode,name@,i)),
    r.is_some() ==> ({
        let i=r.unwrap().0 as int;
        only(a@,owner,mode,name@,i) && r.unwrap().1@==stored(a[i].normalized@,a[i].person)
    })))]
pub fn removal(a: &[Candidate], owner: i64, mode: Selector, name: &str) -> Option<(usize, String)> {
    let mut hits = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant hits.len()<=a.len(),
        forall|i:int|0<=i<hits.len() ==> #[trigger] hits@[i]==candidate(a[i],owner,mode,name@),
        decreases a.len()-hits.len()))]
    while hits.len() < a.len() {
        hits.push(matches(&a[hits.len()], owner, mode, name));
    }
    let found = super::unique_match(&hits);
    #[cfg(verus_keep_ghost)]
    proof! {
        if found.is_some(){
            let i=found.unwrap() as int;
            assert(hits@[i]);
            assert forall|j:int|0<=j<a.len() && #[trigger] candidate(a[j],owner,mode,name@)
                implies i==j by{assert(hits@[j]);}
            assert(only(a@,owner,mode,name@,i));
        }
        if exists|i:int| #[trigger] only(a@,owner,mode,name@,i){
            let i=choose|i:int| #[trigger] only(a@,owner,mode,name@,i);
            assert(hits@[i]);
            assert forall|j:int|0<=j<hits.len() && hits@[j] implies j==i by{
                assert(candidate(a[j],owner,mode,name@));
            }
            assert(found.is_some());
        }
    }
    let i = found?;
    let x = &a[i];
    Some((i, key(&x.normalized, x.person)?))
}
#[cfg(verus_keep_ghost)]
verus! {
    fn scoped_delete(a:&[Candidate],owner:i64,mode:Selector,name:&str){
        let key=removal(a,owner,mode,name);
        if let Some((index,term))=key{
            let target=term.as_str();
            let q=mutation(owner,target,Change::Remove);
            proof{
                let i=index as int;
                assert(a[i].owner==owner);
                assert(q.args@==seq![Int(a[i].owner),Text(target)]);
                assert(mode==Selector::Person ==> a[i].person.is_some() && term@==name@);
                assert(mode==Selector::Term ==> a[i].person.is_none() && term@==name@);
                assert forall|j:int|0<=j<a.len() && j!=i implies
                    !#[trigger] candidate(a[j],owner,mode,name@) by{}
            }
        }
    }
    fn homonyms(a:&[Candidate],owner:i64,name:&str,i:usize,j:usize)
        requires i<j<a.len(),candidate(a[i as int],owner,Selector::Bare,name@),
            candidate(a[j as int],owner,Selector::Bare,name@)
    {
        let rejected=removal(a,owner,Selector::Bare,name);
        proof{
            if rejected.is_some(){
                let k=choose|k:int| #[trigger] only(a@,owner,Selector::Bare,name@,k);
                assert(k==i && k==j);
            }
            assert(rejected.is_none());
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn hit(row:Rule,name:&str)->bool {
        row.0@==name@ || row.1@==name@
    }
    pub open spec fn sole(r:Seq<Rule>,s:&str,i:int)->bool{
        &&& 0<=i<r.len() && hit(r[i],s)
        &&& forall |j:int| 0<=j<r.len() && #[trigger] hit(r[j],s) ==> j==i
    }
    pub open spec fn resolved(r:Seq<Rule>,t:Seq<&str>,k:int)->bool{
        exists |i:int| #[trigger] sole(r,t[k],i) &&
            (forall |j:int| 0<=j<k ==> !#[trigger] hit(r[i],t[j]))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures
    v.is_some()==(exists |i:int| #[trigger] sole(r@,name,i)),
    v.is_some() ==> sole(r@,name,v.unwrap() as int)))]
fn lookup(r: &[Rule<'_>], name: &str) -> Option<usize> {
    let mut hits = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        hits.len()<=r.len(),
        forall |k:int| 0<=k<hits.len() ==> #[trigger] hits@[k]==hit(r[k],name),
        decreases r.len()-hits.len()))]
    while hits.len() < r.len() {
        let (term, key) = r[hits.len()];
        hits.push(term == name || key == name);
    }
    let index = super::unique_match(&hits);
    #[cfg(verus_keep_ghost)]
    proof! {
        if index.is_some(){
            let i=index.unwrap() as int;
            assert(hits@[i]);
            assert forall |j:int| 0<=j<r.len() && #[trigger] hit(r[j],name) implies j==i by {
                assert(hits@[j]);
            }
            assert(sole(r@,name,i));
        }
        if exists |i:int| #[trigger] sole(r@,name,i){
            let i=choose |i:int| #[trigger] sole(r@,name,i);
            assert(hits@[i]);
            assert forall |j:int| 0<=j<hits.len() && hits@[j] implies j==i by {assert(hit(r[j],name));}
            assert(index.is_some());
        }
    }
    index
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures v==
    (reason && ((verdict@=="unrelated"@ && t.len()==0) ||
        ((verdict@=="uncertain"@ || verdict@=="related"@) && t.len()>0)) &&
        (forall |k:int| 0<=k<t.len() ==> #[trigger] resolved(r@,t@,k)))))]
pub fn validate(r: &[Rule<'_>], t: &[&str], verdict: &str, reason: bool) -> bool {
    let mut seen = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        seen.len()<=r.len(),
        forall |i:int| 0<=i<seen.len() ==> !(#[trigger] seen@[i]),
        decreases r.len()-seen.len()))]
    while seen.len() < r.len() {
        seen.push(false);
    }
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        k<=t.len(),seen.len()==r.len(),
        forall |j:int| 0<=j<k ==> #[trigger] resolved(r@,t@,j),
        forall |i:int| 0<=i<r.len() ==> #[trigger] seen@[i]==(exists |j:int| 0<=j<k && #[trigger] hit(r[i],t[j])),
        decreases t.len()-k))]
    while k < t.len() {
        let Some(i) = lookup(r, t[k]) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!resolved(r@,t@,k as int));}
            return false;
        };
        if seen[i] {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall |j:int| #[trigger] sole(r@,t[k as int],j) implies j==i by {
                    assert(hit(r[i as int],t[k as int]));
                }
                assert(!resolved(r@,t@,k as int));
            }
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(resolved(r@,t@,k as int));
            assert forall |p:int| 0<=p<r.len() implies
                #[trigger] seen@.update(i as int,true)[p]==(exists |j:int| 0<=j<=k && #[trigger] hit(r[p],t[j])) by {
                if p==i {assert(hit(r[p],t[k as int]));}
                else {assert(!hit(r[p],t[k as int]));}
            }
        }
        seen[i] = true;
        k += 1;
    }
    super::review_decision(
        verdict == "unrelated",
        verdict == "related" || verdict == "uncertain",
        t.len(),
        true,
        reason,
    )
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Evidence<T> {
    pub transcript: T,
    pub source: T,
    pub rules: T,
    pub clip: T,
    pub visual: T,
    pub title: T,
    pub cast: T,
}
// The persisted JSON tuple predates named fields. Pin each index separately.
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures v@==seq![
    e.transcript,e.source,e.rules,e.clip,e.visual,e.title,e.cast]))]
pub fn ordered<T>(e: Evidence<T>) -> [T; 7] {
    [
        e.transcript,
        e.source,
        e.rules,
        e.clip,
        e.visual,
        e.title,
        e.cast,
    ]
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn collected<T,E,A:FnOnce()->Result<T,E>,B:FnOnce()->Result<T,E>,
        C:FnOnce()->Result<T,E>,D:FnOnce()->Result<T,E>>(
        stable:(T,T,T),clip:A,visual:B,title:C,cast:D,out:Result<[T;7],E>)->bool {
        exists|a:Result<T,E>| #[trigger] clip.ensures((),a) && match a {
            Err(e)=>out==Err(e),
            Ok(signed)=>exists|b:Result<T,E>| #[trigger] visual.ensures((),b) && match b {
                Err(e)=>out==Err(e),
                Ok(scene)=>exists|c:Result<T,E>| #[trigger] title.ensures((),c) && match c {
                    Err(e)=>out==Err(e),
                    Ok(full)=>exists|d:Result<T,E>| #[trigger] cast.ensures((),d) && match d {
                        Err(e)=>out==Err(e),
                        Ok(people)=>match out {
                            Err(_)=>false,
                            Ok(fields)=>fields@==seq![stable.0,stable.1,stable.2,signed,scene,full,people],
                        },
                    },
                },
            },
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    clip.requires(()),visual.requires(()),title.requires(()),cast.requires(()),
    ensures collected(stable,clip,visual,title,cast,out)))]
pub fn collect<T, E, A, B, C, D>(
    stable: (T, T, T),
    clip: A,
    visual: B,
    title: C,
    cast: D,
) -> Result<[T; 7], E>
where
    A: FnOnce() -> Result<T, E>,
    B: FnOnce() -> Result<T, E>,
    C: FnOnce() -> Result<T, E>,
    D: FnOnce() -> Result<T, E>,
{
    let a = clip();
    #[cfg(verus_keep_ghost)]
    proof! {assert(clip.ensures((),a));}
    let signed = a?;
    let b = visual();
    #[cfg(verus_keep_ghost)]
    proof! {assert(visual.ensures((),b));}
    let scene = b?;
    let c = title();
    #[cfg(verus_keep_ghost)]
    proof! {assert(title.ensures((),c));}
    let full = c?;
    let d = cast();
    #[cfg(verus_keep_ghost)]
    proof! {assert(cast.ensures((),d));}
    Ok(ordered(Evidence {
        transcript: stable.0,
        source: stable.1,
        rules: stable.2,
        clip: signed,
        visual: scene,
        title: full,
        cast: d?,
    }))
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct ReviewKey<'a> {
    pub member: i64,
    pub live: &'a str,
    pub basis: &'a str,
}

pub type Opinion = (String, String, String);

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn key_args<'a>(k:ReviewKey<'a>)->Seq<sql::Value<'a>> {
        seq![Int(k.member),Text(k.live),Text(k.basis)]
    }
    pub open spec fn opinion_query(k:ReviewKey,p:sql::Plan)->bool {
        &&& p.sql@=="SELECT verdict,topics,reason FROM keyword_reviews WHERE member_id=? AND live_id=? AND basis=?"@
        &&& p.args@==key_args(k)
    }
    pub open spec fn evidence_query(k:ReviewKey,p:sql::Plan)->bool {
        &&& p.sql@=="SELECT evidence FROM topic_evidence WHERE member_id=? AND live_id=? AND basis=?"@
        &&& p.args@==key_args(k)
    }
    pub open spec fn save_evidence(k:ReviewKey,raw:&str,p:sql::Plan)->bool {
        &&& p.sql@=="INSERT OR REPLACE INTO topic_evidence VALUES(?,?,?,?)"@
        &&& p.args@==key_args(k).push(Text(raw))
    }
    pub open spec fn save_opinion(k:ReviewKey,v:&str,t:&str,r:&str,p:sql::Plan)->bool {
        &&& p.sql@=="INSERT INTO keyword_reviews VALUES(?,?,?,?,?,?) ON CONFLICT(member_id,live_id,basis) DO UPDATE SET verdict=excluded.verdict,topics=excluded.topics,reason=excluded.reason"@
        &&& p.args@==key_args(k)+seq![Text(v),Text(t),Text(r)]
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures opinion_query(k,p)))]
pub fn opinion(k: ReviewKey<'_>) -> sql::Plan<'_> {
    sql::Plan {
        sql: "SELECT verdict,topics,reason FROM keyword_reviews WHERE member_id=? AND live_id=? AND basis=?",
        args: vec![Int(k.member), Text(k.live), Text(k.basis)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures evidence_query(k,p)))]
pub fn evidence(k: ReviewKey<'_>) -> sql::Plan<'_> {
    sql::Plan {
        sql: "SELECT evidence FROM topic_evidence WHERE member_id=? AND live_id=? AND basis=?",
        args: vec![Int(k.member), Text(k.live), Text(k.basis)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures save_evidence(k,raw,p)))]
pub fn record<'a>(k: ReviewKey<'a>, raw: &'a str) -> sql::Plan<'a> {
    let args = vec![Int(k.member), Text(k.live), Text(k.basis), Text(raw)];
    #[cfg(verus_keep_ghost)]
    proof! {assert(args@ =~= key_args(k).push(Text(raw)));}
    sql::Plan {
        sql: "INSERT OR REPLACE INTO topic_evidence VALUES(?,?,?,?)",
        args,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures save_opinion(k,verdict,topics,reason,p)))]
pub fn judge<'a>(
    k: ReviewKey<'a>,
    verdict: &'a str,
    topics: &'a str,
    reason: &'a str,
) -> sql::Plan<'a> {
    let args = vec![
        Int(k.member),
        Text(k.live),
        Text(k.basis),
        Text(verdict),
        Text(topics),
        Text(reason),
    ];
    #[cfg(verus_keep_ghost)]
    proof! {assert(args@ =~= key_args(k)+seq![Text(verdict),Text(topics),Text(reason)]);}
    sql::Plan {
        sql: "INSERT INTO keyword_reviews VALUES(?,?,?,?,?,?) ON CONFLICT(member_id,live_id,basis) DO UPDATE SET verdict=excluded.verdict,topics=excluded.topics,reason=excluded.reason",
        args,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Pending<'a> {
    pub key: ReviewKey<'a>,
    pub raw: &'a str,
    pub verdict: &'a str,
    pub reason: &'a str,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub type Address=(i64,Seq<char>,Seq<char>);
    pub type Entry=(Seq<char>,Seq<char>,Seq<char>);
    pub type Books=(Map<Address,Seq<char>>,Map<Address,Entry>);
    pub open spec fn address(k:ReviewKey)->Address {(k.member,k.live@,k.basis@)}
    pub open spec fn bound(p:sql::Plan)->Option<Address> {
        if p.args@.len()<3 {None} else {match (p.args@[0],p.args@[1],p.args@[2]) {
            (Int(m),Text(l),Text(b))=>Some((m,l@,b@)),_=>None,
        }}
    }
    pub open spec fn fetch<T>(table:Map<Address,T>,p:sql::Plan)->Option<T> {
        if p.args@.len()!=3 || bound(p).is_none() || !table.contains_key(bound(p).unwrap()) {
            None
        } else {Some(table[bound(p).unwrap()])}
    }
    pub open spec fn replace(s:Books,p:sql::Plan)->Option<Books> {
        if p.args@.len()!=4 || bound(p).is_none() {None} else {match p.args@[3] {
            Text(raw)=>Some((s.0.insert(bound(p).unwrap(),raw@),s.1)),
            _=>None,
        }}
    }
    pub open spec fn revise(s:Books,p:sql::Plan)->Option<Books> {
        if p.args@.len()!=6 || bound(p).is_none() {None} else {
            match (p.args@[3],p.args@[4],p.args@[5]) {
                (Text(v),Text(t),Text(r))=>Some((s.0,s.1.insert(bound(p).unwrap(),(v@,t@,r@)))),
                _=>None,
            }
        }
    }
    pub proof fn paired_columns(s:Books,k:ReviewKey,raw:&str,v:&str,t:&str,r:&str,
        p:sql::Plan,q:sql::Plan,read:sql::Plan,check:sql::Plan)
        requires save_evidence(k,raw,p), save_opinion(k,v,t,r,q),
            opinion_query(k,read), evidence_query(k,check)
        ensures ({
            let id=address(k);
            let first=replace(s,p).unwrap();
            let second=revise(first,q).unwrap();
            &&& replace(s,p).is_some() && revise(first,q).is_some()
            &&& bound(p)==Some(id) && bound(q)==Some(id)
            &&& bound(read)==Some(id) && bound(check)==Some(id)
            &&& first==(s.0.insert(id,raw@),s.1)
            &&& !s.1.contains_key(id) ==> fetch(first.1,read).is_none()
            &&& second==(first.0,s.1.insert(id,(v@,t@,r@)))
            &&& fetch(second.0,check)==Some(raw@)
            &&& fetch(second.1,read)==Some((v@,t@,r@))
            &&& replace(second,p)==Some(second) && revise(second,q)==Some(second)
            &&& forall|other:sql::Plan| bound(other)!=Some(id) ==>
                #[trigger] fetch(second.0,other)==fetch(s.0,other)
                && #[trigger] fetch(second.1,other)==fetch(s.1,other)
        })
    {
        let id=address(k);
        assert(bound(p)==Some(id) && bound(q)==Some(id));
        assert(bound(read)==Some(id) && bound(check)==Some(id));
        assert(q.args@[3]==Text(v) && q.args@[4]==Text(t) && q.args@[5]==Text(r));
        let first=replace(s,p).unwrap();
        let second=revise(first,q).unwrap();
        assert(second.0.insert(id,raw@) =~= second.0);
        assert(second.1.insert(id,(v@,t@,r@)) =~= second.1);
        assert forall|other:sql::Plan| bound(other)!=Some(id) implies
            #[trigger] fetch(second.0,other)==fetch(s.0,other)
            && #[trigger] fetch(second.1,other)==fetch(s.1,other) by {
            if bound(other).is_some() {assert(bound(other).unwrap()!=id);}
        }
    }

    #[verifier::prophetic]
    pub open spec fn persisted<'a,B,E,
        X:FnOnce(&B,sql::Plan<'a>)->Result<usize,E>,F:FnOnce()->Result<String,E>,
        Y:FnOnce(&B,sql::Plan)->Result<usize,E>>(
        db:&B,item:Pending<'a>,first:X,encode:F,last:Y,out:Result<(),E>)->bool {
        exists|p:sql::Plan<'a>,a:Result<usize,E>| save_evidence(item.key,item.raw,p) &&
            #[trigger] first.ensures((db,p),a) && match a {
                Err(e)=>out==Err(e),
                Ok(_)=>exists|b:Result<String,E>| #[trigger] encode.ensures((),b) && match b {
                    Err(e)=>out==Err(e),
                    Ok(encoded)=>exists|q:sql::Plan,c:Result<usize,E>| #[trigger] last.ensures((db,q),c) &&
                        (exists|s:&str| s@==encoded@ && #[trigger] save_opinion(item.key,item.verdict,s,item.reason,q)) &&
                        out==match c {Err(e)=>Err(e),Ok(_)=>Ok(())},
                },
            }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|p:sql::Plan<'a>| save_evidence(item.key,item.raw,p) ==> #[trigger] first.requires((db,p)),
    encode.requires(()),
    forall|p:sql::Plan| #[trigger] last.requires((db,p)),
    ensures persisted(db,item,first,encode,last,out)))]
pub fn persist<'a, B, E, X, F, Y>(
    db: &B,
    item: Pending<'a>,
    first: X,
    encode: F,
    last: Y,
) -> Result<(), E>
where
    X: FnOnce(&B, sql::Plan<'a>) -> Result<usize, E>,
    F: FnOnce() -> Result<String, E>,
    Y: FnOnce(&B, sql::Plan<'_>) -> Result<usize, E>,
{
    let p = record(item.key, item.raw);
    let a = first(db, p);
    #[cfg(verus_keep_ghost)]
    proof! {assert(first.ensures((db,p),a));}
    a?;
    let b = encode();
    #[cfg(verus_keep_ghost)]
    proof! {assert(encode.ensures((),b));}
    let encoded = b?;
    let text = encoded.as_str();
    let q = judge(item.key, item.verdict, text, item.reason);
    let c = last(db, q);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(last.ensures((db,q),c));
        assert(save_opinion(item.key,item.verdict,text,item.reason,q));
    }
    c?;
    Ok(())
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn recovered<'a,B,V,E,
        Q:FnOnce(&B,sql::Plan<'a>)->Result<Option<Opinion>,E>,
        R:FnOnce(&B,sql::Plan<'a>)->Result<Option<Vec<u8>>,E>,
        M:FnOnce()->E,F:FnOnce(&'a str,Opinion)->Result<V,E>>(
        db:&B,k:ReviewKey<'a>,now:&[&[u8]],query:Q,read:R,malformed:M,validate:F,
        out:Result<Option<V>,E>)->bool {
        exists|p:sql::Plan<'a>,row:Result<Option<Opinion>,E>|
            opinion_query(k,p) && #[trigger] query.ensures((db,p),row) && match row {
                Err(e)=>out==Err(e),
                Ok(None)=>out==Ok(None),
                Ok(Some(data))=>exists|q:sql::Plan<'a>,raw:Result<Option<Vec<u8>>,E>|
                    evidence_query(k,q) && #[trigger] read.ensures((db,q),raw) && match raw {
                        Err(e)=>out==Err(e),
                        Ok(None)=>out==Ok(None),
                        Ok(Some(bytes))=>match super::raw::parsed(bytes@) {
                            None=>match out {Err(e)=>malformed.ensures((),e),_=>false},
                            Some(fields)=>if now.len()!=7 || fields!=super::raw::values(now@) {
                                out==Ok(None)
                            } else {
                                exists|v:Result<V,E>| #[trigger] validate.ensures((k.basis,data),v) &&
                                    out==match v {Err(e)=>Err(e),Ok(ok)=>Ok(Some(ok))}
                            },
                        },
                    },
            }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|p:sql::Plan<'a>| opinion_query(k,p) ==> #[trigger] query.requires((db,p)),
    forall|p:sql::Plan<'a>| evidence_query(k,p) ==> #[trigger] read.requires((db,p)),
    malformed.requires(()),
    forall|row:Opinion| #[trigger] validate.requires((k.basis,row)),
    ensures recovered(db,k,now,query,read,malformed,validate,out)))]
pub fn recover<'a, B, V, E, Q, R, M, F>(
    db: &B,
    k: ReviewKey<'a>,
    now: &[&[u8]],
    query: Q,
    read: R,
    malformed: M,
    validate: F,
) -> Result<Option<V>, E>
where
    Q: FnOnce(&B, sql::Plan<'a>) -> Result<Option<Opinion>, E>,
    R: FnOnce(&B, sql::Plan<'a>) -> Result<Option<Vec<u8>>, E>,
    M: FnOnce() -> E,
    F: FnOnce(&'a str, Opinion) -> Result<V, E>,
{
    let p = opinion(k);
    let row = query(db, p);
    #[cfg(verus_keep_ghost)]
    proof! {assert(query.ensures((db,p),row));}
    let Some(data) = row? else { return Ok(None) };
    let q = evidence(k);
    let raw = read(db, q);
    #[cfg(verus_keep_ghost)]
    proof! {assert(read.ensures((db,q),raw));}
    let Some(bytes) = raw? else { return Ok(None) };
    match super::raw::review(&bytes, now) {
        None => Err(malformed()),
        Some(false) => Ok(None),
        Some(true) => {
            let checked = validate(k.basis, data);
            #[cfg(verus_keep_ghost)]
            proof! {assert(validate.ensures((k.basis,data),checked));}
            Ok(Some(checked?))
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r.0==Keyword::Clear)==(!enabled || (complete && verdict.is_some() && verdict.unwrap()@=="unrelated"@)),
    (r.0==Keyword::Collect)==(direct && enabled && (!complete || verdict.is_none())),
    (r.0==Keyword::Skip)==(direct && enabled && complete && verdict.is_some() && verdict.unwrap()@!="unrelated"@),
    (r.0==Keyword::Warn)==(!direct && enabled && !(complete && verdict.is_some() && verdict.unwrap()@=="unrelated"@)),
    r.1@==(match r.0 {
        Keyword::Clear=>"clear"@,Keyword::Warn=>"warn"@,Keyword::Skip=>"skip"@,
        Keyword::Collect=> if complete {"review_required"@}else{"analyze_required"@}
    })))]
pub fn action(
    enabled: bool,
    direct: bool,
    verdict: Option<&str>,
    complete: bool,
) -> (Keyword, &'static str) {
    let unrelated = match verdict {
        Some(s) => s == "unrelated",
        None => false,
    };
    let k = super::keyword_action(enabled, direct, verdict.is_some(), unrelated, complete);
    let label = match k {
        Keyword::Clear => "clear",
        Keyword::Warn => "warn",
        Keyword::Skip => "skip",
        Keyword::Collect => {
            if complete {
                "review_required"
            } else {
                "analyze_required"
            }
        }
    };
    (k, label)
}

#[cfg(verus_keep_ghost)]
verus! {
    // Combine both write plans with the two subsequent SELECT statements.
    pub fn written_pair<'a>(Ghost(s):Ghost<Books>,item:Pending<'a>,topics:&'a str)
        ->(plans:(sql::Plan<'a>,sql::Plan<'a>,sql::Plan<'a>,sql::Plan<'a>))
        ensures ({
            let (p,q,read,check)=plans;
            let k=item.key;
            let id=address(k);
            let first=replace(s,p).unwrap();
            let both=revise(first,q).unwrap();
            &&& replace(s,p).is_some() && revise(first,q).is_some()
            &&& !s.1.contains_key(id) ==> fetch(first.1,read).is_none()
            &&& fetch(both.1,read)==Some((item.verdict@,topics@,item.reason@))
            &&& fetch(both.0,check)==Some(item.raw@)
            &&& replace(both,p)==Some(both) && revise(both,q)==Some(both)
            &&& forall|other:sql::Plan| bound(other)!=Some(id) ==>
                #[trigger] fetch(both.0,other)==fetch(s.0,other)
                && #[trigger] fetch(both.1,other)==fetch(s.1,other)
        })
    {
        let p=record(item.key,item.raw);
        let q=judge(item.key,item.verdict,topics,item.reason);
        let read=opinion(item.key);
        let check=evidence(item.key);
        proof {paired_columns(s,item.key,item.raw,item.verdict,topics,item.reason,p,q,read,check);}
        (p,q,read,check)
    }

    // Isolate one stored decision. Missing or different lookup keys do
    // not carry it forward. Equal keys still require raw field comparison.
    pub fn previous(prior:&[&[u8]],current:&[&[u8]],old:ReviewKey,now:ReviewKey,
        valid:Option<&str>,complete:bool,direct:bool)->(label:&'static str)
        requires prior.len()==7,current.len()==7
        ensures ({
            let usable=address(old)==address(now) &&
                super::raw::values(prior@)==super::raw::values(current@) && valid.is_some();
            let pass=usable && complete && valid.unwrap()@=="unrelated"@;
            &&& label@==if pass {"clear"@} else if !direct {"warn"@}
                    else if !complete {"analyze_required"@}
                    else if !usable {"review_required"@} else {"skip"@}
            &&& complete && direct ==> forall|i:int| 0<=i<7 &&
                #[trigger] prior@[i]@!=current@[i]@ ==> label@=="review_required"@
        })
    {
        let verdict=if old.member==now.member && old.live==now.live && old.basis==now.basis {
            if super::raw::evidence_pair(prior,current)==Some(true) {valid} else {None}
        } else {None};
        let (_,label)=action(true,direct,verdict,complete);
        proof {
            assert forall|i:int| 0<=i<7 && #[trigger] prior@[i]@!=current@[i]@
                implies super::raw::values(prior@)!=super::raw::values(current@) by {
                assert(super::raw::values(prior@)[i]!=super::raw::values(current@)[i]);
            }
        }
        label
    }
}
