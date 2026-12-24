//! Unquoted delimited records. Delimiters are single ASCII bytes in all
//! callers, so a boundary cannot land inside a UTF-8 continuation sequence.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn scanned(s:Seq<u8>,d:u8,n:nat)->(Seq<Seq<u8>>,int) decreases n {
        if n==0 {(Seq::empty(),0int)} else {
            let (done,start)=scanned(s,d,(n-1) as nat);
            if s[n-1]==d {(done.push(s.subrange(start,n-1)),n as int)} else {(done,start)}
        }
    }
    pub open spec fn fields(s:Seq<u8>,d:u8)->Seq<Seq<u8>> {
        let (done,start)=scanned(s,d,s.len());
        done.push(s.skip(start))
    }
    pub open spec fn contains(a:Seq<Seq<u8>>,x:Seq<u8>)->bool {
        exists |k:int| 0<=k<a.len() && #[trigger] a[k]==x
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.len()==fields(s@,d).len(), r.len()>0,
    forall |k:int| 0<=k<r.len() ==> #[trigger] r@[k]@==fields(s@,d)[k]))]
pub fn split(s: &[u8], d: u8) -> Vec<&[u8]> {
    let mut out: Vec<&[u8]> = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        start<=i<=s.len(), start==scanned(s@,d,i as nat).1,
        out.len()==scanned(s@,d,i as nat).0.len(),
        forall |k:int| 0<=k<out.len() ==> #[trigger] out@[k]@==scanned(s@,d,i as nat).0[k],
        decreases s.len()-i))]
    while i < s.len() {
        if s[i] == d {
            let part = s.split_at(i).0.split_at(start).1;
            #[cfg(verus_keep_ghost)]
            proof! {assert(part@ =~= s@.subrange(start as int,i as int));}
            out.push(part);
            start = i + 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(scanned,2);}
        i += 1;
    }
    out.push(s.split_at(start).1);
    out
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==contains(fields(s@,d),x@)))]
pub fn has(s: &[u8], d: u8, x: &[u8]) -> bool {
    let a = split(s, d);
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=a.len(), a.len()==fields(s@,d).len(),
        forall |k:int| 0<=k<a.len() ==> #[trigger] a@[k]@==fields(s@,d)[k],
        forall |k:int| 0<=k<i ==> #[trigger] fields(s@,d)[k]!=x@,
        decreases a.len()-i))]
    while i < a.len() {
        if super::editing::same_bytes(a[i], x) {
            #[cfg(verus_keep_ghost)]
            proof! {assert(fields(s@,d)[i as int]==x@);}
            return true;
        }
        i += 1;
    }
    false
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn swatch(row:Seq<u8>,x:Seq<u8>)->bool {
        let a=fields(row,44);
        &&& a.len()==6 && a[0].len()>0 && x.len()>0
        &&& a[1]==x || a[2]==x || a[4]==x || contains(fields(a[5],124),x)
    }
    pub open spec fn sole(rows:Seq<&[u8]>,x:Seq<u8>,i:int)->bool {
        &&& 0<=i<rows.len() && swatch(rows[i]@,x)
        &&& forall |k:int| 0<=k<rows.len() && #[trigger] swatch(rows[k]@,x) ==> i==k
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==swatch(row@,x@),
    r.is_some() ==> r.unwrap()@==fields(row@,44)[0]))]
fn swatch_id<'a>(row: &'a [u8], x: &[u8]) -> Option<&'a [u8]> {
    let a = split(row, b',');
    if a.len() != 6 || a[0].is_empty() || x.is_empty() {
        return None;
    }
    if super::editing::same_bytes(a[1], x)
        || super::editing::same_bytes(a[2], x)
        || super::editing::same_bytes(a[4], x)
        || has(a[5], b'|', x)
    {
        Some(a[0])
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(exists |i:int| #[trigger] sole(rows@,x@,i)),
    forall |i:int| #[trigger] sole(rows@,x@,i) ==> r.is_some() && r.unwrap()@==fields(rows[i]@,44)[0]))]
pub fn named<'a>(rows: &[&'a [u8]], x: &[u8]) -> Option<&'a [u8]> {
    let mut hits = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i==hits.len()<=rows.len(),
        forall |k:int| 0<=k<i ==> #[trigger] hits@[k]==swatch(rows[k]@,x@),
        decreases rows.len()-i))]
    while i < rows.len() {
        hits.push(swatch_id(rows[i], x).is_some());
        i += 1;
    }
    let n = super::unique_match(&hits);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |j:int| #[trigger] sole(rows@,x@,j) implies n==Some(j as usize) by {
            assert(hits@[j]);
            assert forall |k:int| 0<=k<hits.len() && hits@[k] implies k==j by {
                assert(swatch(rows[k]@,x@));
            }
        }
        if n.is_some(){
            let j=n.unwrap() as int;
            assert forall |k:int| 0<=k<rows.len() && #[trigger] swatch(rows[k]@,x@) implies k==j by {assert(hits@[k]);}
            assert(sole(rows@,x@,j));
        }
    }
    swatch_id(rows[n?], x)
}

// Unix path spelling before std::path normalizes repeated slashes or inner
// ".". Never discard "..", including at the beginning or end.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn parent(s:Seq<u8>,i:int)->bool {
        &&& (i==0 || s[i-1]==47) && i+1<s.len()
        &&& s[i]==46 && s[i+1]==46 && (i+2==s.len() || s[i+2]==47)
    }
    pub open spec fn confined(s:Seq<u8>)->bool{
        &&& s.len()>0 && s[0]!=47
        &&& !(s[0]==46 && (s.len()==1 || s[1]==47))
        &&& forall |i:int| 0<=i<s.len() ==> #[trigger] s[i]!=0 && !parent(s,i)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==confined(s@)))]
pub fn relative(s: &[u8]) -> bool {
    if s.is_empty() || s[0] == b'/' || (s[0] == b'.' && (s.len() == 1 || s[1] == b'/')) {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        forall |k:int| 0<=k<i ==> #[trigger] s[k]!=0 && !parent(s@,k),
        decreases s.len()-i))]
    while i < s.len() {
        if s[i] == 0
            || ((i == 0 || s[i - 1] == b'/')
                && s.len() - i >= 2
                && s[i] == b'.'
                && s[i + 1] == b'.'
                && (s.len() - i == 2 || s[i + 2] == b'/'))
        {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn ordinary(k:Seq<char>)->bool{
        k=="topic"@ || k=="chapters"@ || k=="beats"@ || k=="marks"@
    }
    pub open spec fn allowed(k:Seq<char>,study:bool)->bool{
        ordinary(k) || (study && (k=="creative_name"@ || k=="study_layout"@ || k=="reactions"@))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(keys.is_some() && forall |i:int| 0<=i<keys.unwrap().len() ==>
        allowed(#[trigger] keys.unwrap()[i]@,study))))]
pub fn story(keys: Option<&[&str]>, study: bool) -> bool {
    let Some(a) = keys else {
        return false;
    };
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),keys==Some(a),
        forall |k:int| 0<=k<i ==> allowed(#[trigger] a[k]@,study),decreases a.len()-i))]
    while i < a.len() {
        let k = a[i];
        if !(k == "topic"
            || k == "chapters"
            || k == "beats"
            || k == "marks"
            || (study && (k == "creative_name" || k == "study_layout" || k == "reactions")))
        {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!allowed(keys.unwrap()[i as int]@,study));}
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(allowed(a[i as int]@,study));}
        i += 1;
    }
    true
}

// None means no request. A present null or non-boolean flag is Some(false).
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r==Some(false))==flag.is_none(),
    (r==Some(true))==(flag==Some(true) && chapters && name.is_some() &&
        name.unwrap()@.len()>0 && (!fixed.is_some() || fixed.unwrap()@!=name.unwrap()@)
        && (!portrait.is_some() || portrait.unwrap()@!=name.unwrap()@))))]
pub fn trial(
    flag: Option<bool>,
    chapters: bool,
    name: Option<&str>,
    fixed: Option<&str>,
    portrait: Option<&str>,
) -> Option<bool> {
    if flag.is_none() {
        return Some(false);
    }
    let n = name?;
    if flag == Some(true) && chapters && !n.is_empty() && fixed != Some(n) && portrait != Some(n) {
        Some(true)
    } else {
        None
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    fn trial_is_local(a:&[&str],i:usize) requires i<a.len(),
        a[i as int]@=="study_layout"@ || a[i as int]@=="creative_name"@ || a[i as int]@=="reactions"@ {
        let replace=story(Some(a),false);
        assert(!ordinary(a[i as int]@));
        assert(!allowed(a[i as int]@,false));
        assert(!replace);
        let trial=story(Some(&[a[i]]),true);
        assert(trial);
    }
}
