//! Sign a candidate in its original map iteration order. Values stay
//! borrowed, including whole nested arrays and objects. Never walk into
//! them looking for another clip_id.
use super::sql::{Plan, Value::Int, Value::Text};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub type Field<'a, T> = (&'a str, &'a T);
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn retained<'a,T>(s:Seq<Field<'a,T>>,n:nat)->Seq<Field<'a,T>>
        decreases n
    {
        if n==0{Seq::empty()}else{
            let prev=retained(s,(n-1) as nat);
            if s[n-1].0@=="clip_id"@{prev}else{prev.push(s[n-1])}
        }
    }
    pub open spec fn present<T>(s:Seq<Field<T>>,key:Seq<char>,v:&T)->bool{
        exists|k:int|0<=k<s.len() && (#[trigger] s[k]).0@==key && s[k].1==v
    }
    // A newly assigned top-level ID can land anywhere in the ordered
    // object. Show equality of the full retained sequence, not just a set.
    pub proof fn inserted_id<'a,T>(before:Seq<Field<'a,T>>,after:Seq<Field<'a,T>>,
        at:int,n:nat)
        requires 0<=at<=n<=before.len(), after.len()==before.len()+1,
            after[at].0@=="clip_id"@,
            forall|j:int| 0<=j<before.len() ==>
                #[trigger] before[j]==after[if j<at {j} else {j+1}]
        ensures retained(after,n+1)==retained(before,n)
        decreases n
    {
        reveal_with_fuel(retained,2);
        if at==n {
            same_prefix(before,after,n);
        } else {
            inserted_id(before,after,at,(n-1) as nat);
            assert(before[n-1]==after[n as int]);
        }
    }
    proof fn same_prefix<T>(a:Seq<Field<T>>,b:Seq<Field<T>>,n:nat)
        requires n<=a.len(),n<=b.len(),forall|j:int| 0<=j<n ==> #[trigger] a[j]==b[j]
        ensures retained(a,n)==retained(b,n)
        decreases n
    {
        if n>0 {
            same_prefix(a,b,(n-1) as nat);
            assert(a[n-1]==b[n-1]);
            reveal_with_fuel(retained,2);
        }
    }
    proof fn preserve<T>(s:Seq<Field<T>>,n:nat,key:Seq<char>,v:&T)
        requires n<=s.len()
        ensures present(retained(s,n),key,v)==
            (key!="clip_id"@ && present(s.take(n as int),key,v))
        decreases n
    {
        if n==0{return}
        let p=(n-1) as nat;
        preserve(s,p,key,v);
        let before=s.take(p as int);
        let after=s.take(n as int);
        assert(after =~= before.push(s[p as int]));
        extend(before,s[p as int],key,v);
        extend(retained(s,p),s[p as int],key,v);
        reveal_with_fuel(retained,2);
    }
    proof fn extend<'a,T>(s:Seq<Field<'a,T>>,x:Field<'a,T>,key:Seq<char>,v:&T)
        ensures present(s.push(x),key,v)==(present(s,key,v) || x.0@==key && x.1==v)
    {
        let a=s.push(x);
        if present(a,key,v){
            let i=choose|i:int|0<=i<a.len() && (#[trigger] a[i]).0@==key && a[i].1==v;
            if i<s.len(){assert(a[i]==s[i]);}
        }
        if present(s,key,v){
            let j=choose|j:int|0<=j<s.len() && (#[trigger] s[j]).0@==key && s[j].1==v;
            assert(s[j]==a[j]);
        }
        assert(a[s.len() as int]==x);
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r@==retained(s@,s@.len()),
    forall|k:Seq<char>,v:&T| #[trigger] present(r@,k,v)==(k!="clip_id"@ && present(s@,k,v))))]
pub fn fields<'a, T>(s: &[Field<'a, T>]) -> Vec<Field<'a, T>> {
    let mut r = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        r@==retained(s@,i as nat),decreases s.len()-i))]
    while i < s.len() {
        if s[i].0 != "clip_id" {
            r.push(s[i]);
        }
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(retained,2);}
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(s@.take(s.len() as int) =~= s@);
        assert forall|k:Seq<char>,v:&T| #[trigger] present(r@,k,v)==(k!="clip_id"@ && present(s@,k,v))
            by{preserve(s@,s@.len(),k,v);}
    }
    r
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn passed<'a,T,E,F:FnOnce(&[Field<'a,T>])->Result<Vec<u8>,E>,H:FnOnce(&[u8])->String>(
        s:Seq<Field<'a,T>>,encode:F,digest:H,a:&[Field<'a,T>],b:Result<Vec<u8>,E>,r:Result<String,E>,
        input:&[u8])->bool{
        &&& a@==retained(s,s.len())
        &&& encode.ensures((a,),b)
        &&& match b{
            Err(e)=>r==Err(e) && input.len()==0,
            Ok(bytes)=>match r{Err(_)=>false,Ok(value)=>input@==bytes@ && digest.ensures((input,),value)},
        }
    }
}
// No correctness axiom for either callback. On success the actual digest
// input must be exactly the byte slice returned by this encoder. Its
// encoding and the observation of distinct digests are A13 and D04.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires
    forall|a:&[Field<'a,T>]| #[trigger] encode.requires((a,)),
    forall|bytes:&[u8]| #[trigger] digest.requires((bytes,)),
    ensures exists|a:&[Field<'a,T>],b:Result<Vec<u8>,E>,v:&[u8]|
        #[trigger] passed(s@,encode,digest,a,b,r,v)))]
pub fn sign<'a, T, E, F, H>(s: &[Field<'a, T>], encode: F, digest: H) -> Result<String, E>
where
    F: FnOnce(&[Field<'a, T>]) -> Result<Vec<u8>, E>,
    H: FnOnce(&[u8]) -> String,
{
    let data = fields(s);
    let selected = data.as_slice();
    let encoded = encode(selected);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(selected@==retained(s@,s@.len()));
        assert(encode.ensures((selected,),encoded));
    }
    match encoded {
        Err(e) => {
            let out = Err(e);
            #[cfg(verus_keep_ghost)]
            proof! {assert(passed(s@,encode,digest,selected,encoded,out,&[]));}
            out
        }
        Ok(bytes) => {
            let input = bytes.as_slice();
            let value = digest(input);
            let out = Ok(value);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(digest.ensures((input,),value));
                assert(input@==bytes@);
                assert(passed(s@,encode,digest,selected,encoded,out,input));
            }
            out
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    // Any change inside the top-level art value survives field selection.
    // In a map the replaced (key, value) pair is absent after the edit.
    fn changed<T>(old:&[Field<T>],new:&[Field<T>],art:&T){
        let a=fields(old);
        let b=fields(new);
        proof{
            reveal_strlit("art");reveal_strlit("clip_id");
            assert(!present(a@,"clip_id"@,art));
            assert(present(a@,"art"@,art)==present(old@,"art"@,art));
            assert(present(b@,"art"@,art)==present(new@,"art"@,art));
            assert(present(old@,"art"@,art) && !present(new@,"art"@,art) ==> a@!=b@);
        }
    }

    fn edited_storyboard<T>(old:&[Field<T>],new:&[Field<T>],board:&T)
        requires present(old@,"storyboard"@,board), !present(new@,"storyboard"@,board)
    {
        let a=fields(old);
        let b=fields(new);
        proof {
            reveal_strlit("storyboard");reveal_strlit("clip_id");
            assert(present(a@,"storyboard"@,board) && !present(b@,"storyboard"@,board));
            assert(a@!=b@);
        }
    }
    pub open spec fn drawing(v:super::tree::Node,i:int)->super::tree::Node{
        super::tree::field(super::tree::at(super::tree::field(v,"chapters"),i),"svg")
    }
    // A JSON object has one value per key. No restriction on the index,
    // the other chapters, or the encoding of either drawing.
    fn edited_drawing<'a>(old:&[Field<super::tree::Node<'a>>],new:&[Field<super::tree::Node<'a>>],
        art:&super::tree::Node<'a>,replacement:&super::tree::Node<'a>,i:int)
        requires present(old@,"art"@,art),present(new@,"art"@,replacement),
            forall|j:int|0<=j<new.len() && (#[trigger] new[j]).0@=="art"@ ==> new[j].1==replacement,
            drawing(*art,i)!=drawing(*replacement,i)
    {
        let a=fields(old);
        let b=fields(new);
        proof{
            reveal_strlit("art");reveal_strlit("clip_id");
            assert(!present(new@,"art"@,art));
            assert(present(a@,"art"@,art) && !present(b@,"art"@,art));
            assert(a@!=b@);
        }
    }
}

// The export and the transactional append use this same read-only check.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Supplement {
    Unavailable,
    Duplicate,
    Allowed,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn eligibility(p:Plan,m:i64,l:&str)->bool {
        &&& p.sql@=="SELECT EXISTS(SELECT 1 FROM recordings WHERE member_id=?1 AND live_id=?2 AND edit_status='done')
         AND NOT EXISTS(SELECT 1 FROM cut_progress WHERE member_id=?1)
         AND NOT EXISTS(SELECT 1 FROM candidates WHERE member_id=?1 AND live_id=?2 AND state='waiting')"@
        &&& p.args@==seq![Int(m),Text(l)]
    }
    pub open spec fn submitted(p:Plan,m:i64,l:&str,s:&str)->bool {
        &&& p.sql@=="SELECT EXISTS(SELECT 1 FROM candidates WHERE member_id=? AND live_id=? AND signature=? AND state='posted')"@
        &&& p.args@==seq![Int(m),Text(l),Text(s)]
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures eligibility(out,member,live)))]
pub fn available(member: i64, live: &str) -> Plan<'_> {
    Plan {
        sql: "SELECT EXISTS(SELECT 1 FROM recordings WHERE member_id=?1 AND live_id=?2 AND edit_status='done')
         AND NOT EXISTS(SELECT 1 FROM cut_progress WHERE member_id=?1)
         AND NOT EXISTS(SELECT 1 FROM candidates WHERE member_id=?1 AND live_id=?2 AND state='waiting')",
        args: vec![Int(member), Text(live)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures submitted(out,member,live,signature)))]
pub fn posted<'a>(member: i64, live: &'a str, signature: &'a str) -> Plan<'a> {
    Plan {
        sql: "SELECT EXISTS(SELECT 1 FROM candidates WHERE member_id=? AND live_id=? AND signature=? AND state='posted')",
        args: vec![Int(member), Text(live), Text(signature)],
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn checked<D,T,E,Q:Fn(&D,Plan,usize)->Result<bool,E>,F:Fn(&T)->Result<String,E>>(
        db:&D,m:i64,l:&str,c:&T,query:Q,sign:F,result:Result<bool,E>)->bool {
        exists|v:Result<String,E>| #[trigger] sign.ensures((c,),v) && match v {
            Err(e)=>result==Err(e),
            Ok(s)=>exists|p:Plan,slice:&str| #[trigger] submitted(p,m,l,slice) &&
                slice@==s@ && #[trigger] query.ensures((db,p,0usize),result),
        }
    }
    #[verifier::prophetic]
    pub open spec fn passed_clips<D,T,E,Q:Fn(&D,Plan,usize)->Result<bool,E>,F:Fn(&T)->Result<String,E>>(
        db:&D,m:i64,l:&str,clips:Seq<T>,n:int,query:Q,sign:F)->bool {
        &&& 0<=n<=clips.len()
        &&& forall|i:int|#![trigger clips[i]] 0<=i<n ==> checked(db,m,l,&clips[i],query,sign,Ok(false))
    }
    #[verifier::prophetic]
    pub open spec fn inspected<D,T,E,Q:Fn(&D,Plan,usize)->Result<bool,E>,F:Fn(&T)->Result<String,E>>(
        db:&D,m:i64,l:&str,clips:Seq<T>,query:Q,sign:F,out:Result<Supplement,E>)->bool {
        match out {
            Ok(Supplement::Unavailable)=>false,
            Ok(Supplement::Allowed)=>passed_clips(db,m,l,clips,clips.len() as int,query,sign),
            _=>exists|i:int| 0<=i<clips.len() && #[trigger] passed_clips(db,m,l,clips,i,query,sign) &&
                checked(db,m,l,&clips[i],query,sign,match out {Err(e)=>Err(e),Ok(_)=>Ok(true)}),
        }
    }
    #[verifier::prophetic]
    pub open spec fn admission<D,T,E,Q:Fn(&D,Plan,usize)->Result<bool,E>,F:Fn(&T)->Result<String,E>>(
        db:&D,m:i64,l:&str,clips:Seq<T>,query:Q,sign:F,out:Result<Supplement,E>)->bool {
        exists|p:Plan,r:Result<bool,E>| eligibility(p,m,l) && #[trigger] query.ensures((db,p,0usize),r)
            && match r {
                Err(e)=>out==Err(e),
                Ok(false)=>out==Ok(Supplement::Unavailable),
                Ok(true)=>inspected(db,m,l,clips,query,sign,out),
            }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    sign.requires((clip,)),
    forall|p:Plan| #[trigger] query.requires((db,p,0usize)),
    ensures checked(db,member,live,clip,*query,*sign,out)))]
fn duplicate<D, T, E, Q, F>(
    db: &D,
    member: i64,
    live: &str,
    clip: &T,
    query: &Q,
    sign: &F,
) -> Result<bool, E>
where
    Q: Fn(&D, Plan, usize) -> Result<bool, E>,
    F: Fn(&T) -> Result<String, E>,
{
    let signed = sign(clip);
    #[cfg(verus_keep_ghost)]
    proof! {assert(sign.ensures((clip,),signed));}
    let key = signed?;
    let value = key.as_str();
    let p = posted(member, live, value);
    let found = query(db, p, 0);
    #[cfg(verus_keep_ghost)]
    proof! {assert(query.ensures((db,p,0usize),found));}
    found
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|clip:&T| #[trigger] sign.requires((clip,)),
    forall|p:Plan| #[trigger] query.requires((db,p,0usize)),
    ensures admission(db,member,live,clips@,query,sign,out)))]
pub fn supplement<D, T, E, Q, F>(
    db: &D,
    member: i64,
    live: &str,
    clips: &[T],
    query: Q,
    sign: F,
) -> Result<Supplement, E>
where
    Q: Fn(&D, Plan, usize) -> Result<bool, E>,
    F: Fn(&T) -> Result<String, E>,
{
    let p = available(member, live);
    let ready = query(db, p, 0);
    #[cfg(verus_keep_ghost)]
    proof! {assert(query.ensures((db,p,0usize),ready));}
    if !ready? {
        return Ok(Supplement::Unavailable);
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        eligibility(p,member,live),query.ensures((db,p,0usize),Ok(true)),
        forall|c:&T| #[trigger] sign.requires((c,)),
        forall|statement:Plan| #[trigger] query.requires((db,statement,0usize)),
        i<=clips.len(),passed_clips(db,member,live,clips@,i as int,query,sign),
        decreases clips.len()-i))]
    while i < clips.len() {
        let result = duplicate(db, member, live, &clips[i], &query, &sign);
        match result {
            Err(e) => {
                #[cfg(verus_keep_ghost)]
                proof! {assert(inspected(db,member,live,clips@,query,sign,Err(e)));}
                return Err(e);
            }
            Ok(true) => {
                #[cfg(verus_keep_ghost)]
                proof! {assert(inspected(db,member,live,clips@,query,sign,Ok(Supplement::Duplicate)));}
                return Ok(Supplement::Duplicate);
            }
            Ok(false) => {}
        }
        i += 1;
    }
    Ok(Supplement::Allowed)
}

#[cfg(verus_keep_ghost)]
verus! {
    // EXISTS uses only these columns. Repetition of an identical projection
    // (including a posted candidate from another batch) cannot alter EXISTS.
    pub type Label=Seq<char>;
    pub type Tables=(Set<(i64,Label,Label)>,Set<i64>,Set<(i64,Label,Label,Label)>);
    pub open spec fn waiting(c:Set<(i64,Label,Label,Label)>,m:i64,l:Label)->bool {
        exists|key:Label| #[trigger] c.contains((m,l,key,"waiting"@))
    }
    pub open spec fn idle(t:Tables,m:i64,l:Label)->bool {
        &&& t.0.contains((m,l,"done"@))
        &&& !t.1.contains(m)
        &&& !waiting(t.2,m,l)
    }
    pub open spec fn seen(t:Tables,m:i64,l:Label,key:Label)->bool {
        t.2.contains((m,l,key,"posted"@))
    }
    // Interpret positional parameters. Both uses of ?1 in the two
    // negative subqueries refer to the same value as ?1 in the first.
    pub open spec fn scalar(t:Tables,p:Plan)->Option<bool> {
        let a=p.args@;
        if a.len()<2 {None} else {match (a[0],a[1]) {
            (Int(owner),Text(live))=>if a.len()==2 {
                Some(t.0.contains((owner,live@,"done"@)) &&
                    !t.1.contains(owner) &&
                    !(exists|s:Label| #[trigger] t.2.contains((owner,live@,s,"waiting"@))))
            } else if a.len()==3 {match a[2] {
                Text(s)=>Some(t.2.contains((owner,live@,s@,"posted"@))),
                _=>None,
            }} else {None},
            _=>None,
        }}
    }
    pub proof fn bound(t:Tables,m:i64,l:&str,s:&str,p:Plan,q:Plan)
        requires eligibility(p,m,l),submitted(q,m,l,s)
        ensures scalar(t,p)==Some(idle(t,m,l@)),scalar(t,q)==Some(seen(t,m,l@,s@))
    {
        assert(p.args@[0]==q.args@[0] && p.args@[1]==q.args@[1]);
        assert(q.args@[2]==Text(s));
    }
    #[verifier::prophetic]
    pub open spec fn answers<D,E,Q:Fn(&D,Plan,usize)->Result<bool,E>>(
        db:&D,m:i64,l:&str,t:Tables,query:Q)->bool {
        &&& forall|p:Plan,r:Result<bool,E>| eligibility(p,m,l) &&
            #[trigger] query.ensures((db,p,0usize),r) ==> r==Ok(scalar(t,p).unwrap())
        &&& forall|p:Plan,s:&str,r:Result<bool,E>| #[trigger] submitted(p,m,l,s) &&
            #[trigger] query.ensures((db,p,0usize),r) ==> r==Ok(scalar(t,p).unwrap())
    }
    #[verifier::prophetic]
    pub open spec fn signed<T,E,F:Fn(&T)->Result<String,E>>(clip:&T,k:Label,sign:F)->bool {
        forall|v:Result<String,E>| #[trigger] sign.ensures((clip,),v) ==>
            match v {Ok(s)=>s@==k,Err(_)=>false}
    }
    pub proof fn one_clip<D,T,E,Q:Fn(&D,Plan,usize)->Result<bool,E>,F:Fn(&T)->Result<String,E>>(
        db:&D,m:i64,l:&str,c:&T,query:Q,sign:F,result:Result<bool,E>,t:Tables,key:Label)
        requires checked(db,m,l,c,query,sign,result),signed(c,key,sign),answers(db,m,l,t,query)
        ensures result==Ok(seen(t,m,l@,key))
    {
        let v=choose|v:Result<String,E>| #[trigger] sign.ensures((c,),v) && match v {
            Err(e)=>result==Err(e),
            Ok(s)=>exists|p:Plan,slice:&str| #[trigger] submitted(p,m,l,slice) &&
                slice@==s@ && #[trigger] query.ensures((db,p,0usize),result),
        };
        assert(v.is_ok());
        if let Ok(s)=v {
            let (p,slice)=choose|p:Plan,slice:&str| #[trigger] submitted(p,m,l,slice) &&
                slice@==s@ && #[trigger] query.ensures((db,p,0usize),result);
            assert(slice@==key);
            assert(scalar(t,p)==Some(seen(t,m,l@,key)));
            assert(result==Ok(scalar(t,p).unwrap()));
        }
    }
    pub open spec fn any_posted(t:Tables,m:i64,l:Label,keys:Seq<Label>)->bool {
        exists|i:int|0<=i<keys.len() && seen(t,m,l,#[trigger] keys[i])
    }
    // A stable view is needed only for this table-level corollary. The
    // production loop above permits errors and changes between queries.
    pub proof fn in_view<D,T,E,Q:Fn(&D,Plan,usize)->Result<bool,E>,F:Fn(&T)->Result<String,E>>(
        db:&D,m:i64,l:&str,clips:Seq<T>,query:Q,sign:F,out:Result<Supplement,E>,
        t:Tables,keys:Seq<Label>)
        requires admission(db,m,l,clips,query,sign,out),answers(db,m,l,t,query),
            idle(t,m,l@) ==> keys.len()==clips.len(),
            idle(t,m,l@) ==> forall|i:int|0<=i<clips.len() ==> #[trigger] signed(&clips[i],keys[i],sign)
        ensures out==Ok(if !idle(t,m,l@) {Supplement::Unavailable}
            else if any_posted(t,m,l@,keys) {Supplement::Duplicate} else {Supplement::Allowed})
    {
        let (p,r)=choose|p:Plan,r:Result<bool,E>| eligibility(p,m,l) && #[trigger] query.ensures((db,p,0usize),r)
            && match r {
                Err(e)=>out==Err(e),
                Ok(false)=>out==Ok(Supplement::Unavailable),
                Ok(true)=>inspected(db,m,l,clips,query,sign,out),
            };
        assert(scalar(t,p)==Some(idle(t,m,l@)));
        assert(r==Ok(idle(t,m,l@)));
        if idle(t,m,l@) {
            assert(inspected(db,m,l,clips,query,sign,out));
            match out {
                Ok(Supplement::Allowed)=>{
                    if any_posted(t,m,l@,keys) {
                        let i=choose|i:int|0<=i<keys.len() && seen(t,m,l@,#[trigger] keys[i]);
                        assert(checked(db,m,l,&clips[i],query,sign,Ok(false)));
                        one_clip(db,m,l,&clips[i],query,sign,Ok(false),t,keys[i]);
                        assert(false);
                    }
                },
                Ok(Supplement::Unavailable)=>assert(false),
                _=>{
                    let i=choose|i:int| 0<=i<clips.len() && #[trigger] passed_clips(db,m,l,clips,i,query,sign) &&
                        checked(db,m,l,&clips[i],query,sign,match out {Err(e)=>Err(e),Ok(_)=>Ok(true)});
                    one_clip(db,m,l,&clips[i],query,sign,match out {Err(e)=>Err(e),Ok(_)=>Ok(true)},t,keys[i]);
                    assert(seen(t,m,l@,keys[i]));
                    assert(any_posted(t,m,l@,keys));
                },
            }
        }
    }

    // Project a single recording, zero or one member progress row and
    // zero or one candidate. No restriction on the status or signature.
    pub open spec fn single(m:i64,l:Label,status:Label,busy:bool,candidate:Option<(Label,Label)>)->Tables {
        (Set::empty().insert((m,l,status)),if busy {Set::empty().insert(m)} else {Set::empty()},
            match candidate {
                Some((k,state))=>Set::empty().insert((m,l,k,state)),
                None=>Set::empty(),
            })
    }
    pub open spec fn blocked(candidate:Option<(Label,Label)>)->bool {
        match candidate {Some((_,state))=>state=="waiting"@,None=>false}
    }
    pub open spec fn matches_post(candidate:Option<(Label,Label)>,key:Label)->bool {
        match candidate {Some((k,state))=>k==key && state=="posted"@,None=>false}
    }
    // Updating a whole column of a table that has one row cannot change
    // the other columns. These relations describe the three projections
    // observed by EXISTS, not additions to the production writing API.
    pub open spec fn projected<A,B>(rows:Set<A>,f:spec_fn(A)->B)->Set<B> {
        rows.map(f)
    }
    proof fn singleton<A,B>(x:A,f:spec_fn(A)->B)
        ensures projected(Set::empty().insert(x),f)==Set::empty().insert(f(x))
    {
        let rows=Set::empty().insert(x);
        assert forall|y:B| #[trigger] projected(rows,f).contains(y) == (y==f(x)) by {
            assert(rows.contains(x));
            if projected(rows,f).contains(y) {
                let old=choose|old:A| #[trigger] rows.contains(old) && y==f(old);
                assert(old==x);
            }
        }
        assert(projected(rows,f) =~= Set::empty().insert(f(x)));
    }
    pub proof fn columns(m:i64,l:Label,old:Label,new:Label,k:Label,s:Label,state:Label,value:Label)
        ensures ({
            let t=single(m,l,old,false,None);
            let r=projected(t.0,|row:(i64,Label,Label)| (row.0,row.1,new));
            (r,t.1.insert(m),t.2)==single(m,l,new,true,None)
        }),({
            let t=single(m,l,new,true,None);
            (t.0,Set::<i64>::empty(),t.2.insert((m,l,k,s)))==single(m,l,new,false,Some((k,s)))
        }),({
            let t=single(m,l,new,false,Some((k,s)));
            let c=projected(t.2,|row:(i64,Label,Label,Label)| (row.0,row.1,row.2,state));
            (t.0,t.1,c)==single(m,l,new,false,Some((k,state)))
        }),({
            let t=single(m,l,new,false,Some((k,state)));
            let c=projected(t.2,|row:(i64,Label,Label,Label)| (row.0,row.1,value,row.3));
            (t.0,t.1,c)==single(m,l,new,false,Some((value,state)))
        })
    {
        singleton((m,l,old),|row:(i64,Label,Label)| (row.0,row.1,new));
        singleton((m,l,k,s),|row:(i64,Label,Label,Label)| (row.0,row.1,row.2,state));
        singleton((m,l,k,state),|row:(i64,Label,Label,Label)| (row.0,row.1,value,row.3));
    }
    pub proof fn one_record(m:i64,l:Label,status:Label,busy:bool,candidate:Option<(Label,Label)>,key:Label)
        ensures
            idle(single(m,l,status,busy,candidate),m,l)==(status=="done"@ && !busy && !blocked(candidate)),
            seen(single(m,l,status,busy,candidate),m,l,key)==matches_post(candidate,key)
    {
        let t=single(m,l,status,busy,candidate);
        if blocked(candidate) {
            let k=candidate.unwrap().0;
            assert(t.2.contains((m,l,k,"waiting"@)));
        } else {
            assert forall|k:Label| !#[trigger] t.2.contains((m,l,k,"waiting"@)) by {}
        }
    }
    pub proof fn single_outcome<D,T,E,Q:Fn(&D,Plan,usize)->Result<bool,E>,F:Fn(&T)->Result<String,E>>(
        db:&D,m:i64,l:&str,clips:Seq<T>,query:Q,sign:F,out:Result<Supplement,E>,
        status:Label,busy:bool,candidate:Option<(Label,Label)>,key:Label)
        requires admission(db,m,l,clips,query,sign,out),clips.len()==1,
            answers(db,m,l,single(m,l@,status,busy,candidate),query),
            status=="done"@ && !busy && !blocked(candidate) ==> signed(&clips[0],key,sign)
        ensures out==Ok(if status!="done"@ || busy || blocked(candidate) {Supplement::Unavailable}
            else if matches_post(candidate,key) {Supplement::Duplicate} else {Supplement::Allowed})
    {
        let t=single(m,l@,status,busy,candidate);
        let keys=seq![key];
        one_record(m,l@,status,busy,candidate,key);
        if idle(t,m,l@) {
            assert forall|i:int|0<=i<clips.len() implies #[trigger] signed(&clips[i],keys[i],sign)
                by {assert(i==0);}
        }
        in_view(db,m,l,clips,query,sign,out,t,keys);
        assert(keys[0]==key);
        assert(any_posted(t,m,l@,keys)==seen(t,m,l@,key));
    }
    pub proof fn posted_outcome<D,T,E,Q:Fn(&D,Plan,usize)->Result<bool,E>,F:Fn(&T)->Result<String,E>>(
        db:&D,m:i64,l:&str,clips:Seq<T>,query:Q,sign:F,out:Result<Supplement,E>,stored:Label,key:Label)
        requires admission(db,m,l,clips,query,sign,out),clips.len()==1,
            answers(db,m,l,single(m,l@,"done"@,false,Some((stored,"posted"@))),query),
            signed(&clips[0],key,sign)
        ensures out==Ok(if key==stored {Supplement::Duplicate} else {Supplement::Allowed})
    {
        reveal_strlit("posted");reveal_strlit("waiting");
        single_outcome(db,m,l,clips,query,sign,out,"done"@,false,Some((stored,"posted"@)),key);
    }

    pub open spec fn labels(c:Option<(&str,&str)>)->Option<(Label,Label)> {
        match c {Some((k,s))=>Some((k@,s@)),None=>None}
    }
    // Construct witnesses for the observation contracts without a
    // precondition on the status, the stored key or the computed key.
    // Both SQL plans are still constructed by the production loop.
    pub fn from_columns<T>(m:i64,l:&str,status:&str,busy:bool,c:Option<(&str,&str)>,clip:T,key:&str)
        ->(out:Result<Supplement,()>)
        ensures out==Ok(if status@!="done"@ || busy || blocked(labels(c)) {Supplement::Unavailable}
            else if matches_post(labels(c),key@) {Supplement::Duplicate} else {Supplement::Allowed})
    {
        let ghost t=single(m,l@,status@,busy,labels(c));
        let query=|_:&(),p:Plan,_:usize| -> (r:Result<bool,()>)
            ensures eligibility(p,m,l) ==> r==Ok(scalar(t,p).unwrap()),
                forall|s:&str| #[trigger] submitted(p,m,l,s) ==> r==Ok(scalar(t,p).unwrap())
        {
            proof {
                one_record(m,l@,status@,busy,labels(c),seq![]);
                assert forall|s:&str| #[trigger] submitted(p,m,l,s) implies
                    scalar(t,p)==Some(matches_post(labels(c),s@)) by {
                    one_record(m,l@,status@,busy,labels(c),s@);
                    assert(p.args@[2]==Text(s));
                }
            }
            if p.args.len()==2 {
                let pending=match c {Some((_,s))=>s=="waiting",None=>false};
                Ok(status=="done" && !busy && !pending)
            } else if p.args.len()==3 {
                Ok(match (p.args[2],c) {
                    (Text(k),Some((stored,state)))=>k==stored && state=="posted",
                    _=>false,
                })
            } else {Err(())}
        };
        let sign=|_:&T| -> (r:Result<String,()>)
            ensures match r {Ok(s)=>s@==key@,Err(_)=>false} {Ok(key.to_owned())};
        let items=[clip];
        let out=supplement(&(),m,l,&items,query,sign);
        proof {
            assert(answers(&(),m,l,t,query));
            assert(signed(&items@[0],key@,sign));
            single_outcome(&(),m,l,items@,query,sign,out,status@,busy,labels(c),key@);
        }
        out
    }

    // A different show can still block via the member's progress.
    // Candidate rows are narrower, even if their signatures coincide.
    pub proof fn isolation(t:Tables,m:i64,l:Label,k:Label,other:i64,show:Label,s:Label,state:Label)
        requires m!=other || l!=show
        ensures
            idle((t.0,t.1,t.2.insert((other,show,s,state))),m,l)==idle(t,m,l),
            seen((t.0,t.1,t.2.insert((other,show,s,state))),m,l,k)==seen(t,m,l,k),
            idle((t.0,t.1.insert(other),t.2),m,l)==(other!=m && idle(t,m,l))
    {
        let after=t.2.insert((other,show,s,state));
        if waiting(after,m,l) {
            let k=choose|k:Label| #[trigger] after.contains((m,l,k,"waiting"@));
            assert(t.2.contains((m,l,k,"waiting"@)));
        }
        if waiting(t.2,m,l) {
            let k=choose|k:Label| #[trigger] t.2.contains((m,l,k,"waiting"@));
            assert(after.contains((m,l,k,"waiting"@)));
        }
        assert(waiting(t.2,m,l)==waiting(after,m,l));
    }

    pub open spec fn rendered(k:Label,d:[u8;32])->bool {
        &&& k.len()==64
        &&& forall|i:int|0<=i<32 ==> #[trigger] super::codec::pair(k,i,d[i])
    }
    pub open spec fn key_of<E>(result:Result<String,E>)->Label {
        match result {Ok(key)=>key@,Err(_)=>Seq::empty()}
    }
    // A13 concerns only the actual retained field stream. D04 applies
    // only after equality of the two byte slices supplied to hash.
    pub proof fn repeated<'a,T,E,F:FnOnce(&[Field<'a,T>])->Result<Vec<u8>,E>,H:FnOnce(&[u8])->String>(
        entries:Seq<Field<'a,T>>,encode:F,hash:H,a:&[Field<'a,T>],b:&[Field<'a,T>],
        x:Vec<u8>,y:Vec<u8>,i:&[u8],j:&[u8],first:Result<String,E>,second:Result<String,E>,
        d:[u8;32],e:[u8;32],prior:Label)
        requires passed(entries,encode,hash,a,Ok(x),first,i),passed(entries,encode,hash,b,Ok(y),second,j),
            a@==b@ ==> x@==y@, i@==j@ ==> d@==e@,
            first.is_ok() ==> rendered(key_of(first),d),
            second.is_ok() ==> rendered(key_of(second),e)
        ensures first.is_ok(),second.is_ok(),i@==j@,key_of(first)==key_of(second),
            key_of(first).len()==64, prior.len()!=64 ==> key_of(first)!=prior
    {
        let u=key_of(first);
        let v=key_of(second);
        assert(i@==x@ && j@==y@);
        assert forall|p:int|0<=p<64 implies #[trigger] u[p]==v[p] by {
            let n=p/2;
            assert(super::codec::pair(u,n,d[n]));
            assert(super::codec::pair(v,n,e[n]));
            assert(p==2*n || p==2*n+1);
        }
        assert(u =~= v);
    }
}
