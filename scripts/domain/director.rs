//! Direction and finished-cut observations share the original clock. Each
//! shot ends at the next onset in its cut, or at that cut's exclusive end.
use super::{codec::nanos, fields, story::Text, tree::Node};
#[cfg(verus_keep_ghost)]
use super::{
    json::moment,
    tree::{field, items},
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
type Span = (i64, i64);

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn nonblank(s:Seq<char>)->bool {
        exists|j:int|0<=j<s.len() && !fields::space(#[trigger] s[j] as int)
    }
    pub open spec fn written(x:Text)->bool {
        match x {
            Node::Text(s)=>nonblank(s@),
            _=>false
        }
    }
    pub open spec fn onset(x:Text)->int {moment(field(x,"at"))}
    pub open spec fn directed(s:Seq<Text>,p:Span,i:int)->bool {
        &&& 0<=p.0<=onset(s[i])<p.1
        &&& if i==0 {onset(s[i])==p.0} else {onset(s[i-1])<onset(s[i])}
        &&& written(field(s[i],"source"))
        &&& written(field(s[i],"purpose"))
        &&& written(field(s[i],"treatment"))
    }
    pub open spec fn observed(s:Seq<Text>,o:Seq<Text>,i:int)->bool {
        onset(o[i])==onset(s[i]) && written(field(o[i],"observation"))
    }
    pub open spec fn group(s:Seq<Text>,p:Span,o:Seq<Text>,review:bool)->bool {
        &&& s.len()>0
        &&& review ==> o.len()==s.len()
        &&& forall|i:int|0<=i<s.len() ==> #[trigger] directed(s,p,i)
        &&& review ==> forall|i:int|0<=i<s.len() ==> #[trigger] observed(s,o,i)
    }
    // A point in a kept part has exactly one owner, even at a shot boundary.
    pub open spec fn owns(s:Seq<Text>,p:Span,i:int,t:int)->bool {
        0<=i<s.len() && onset(s[i])<=t && t<p.1 && (i+1==s.len() || t<onset(s[i+1]))
    }
    proof fn increasing(s:Seq<Text>,p:Span,i:int,j:int)
        requires group(s,p,Seq::empty(),false),0<=i<=j<s.len()
        ensures onset(s[i])<=onset(s[j])
        decreases j-i
    {
        if i<j {
            increasing(s,p,i,j-1);
            assert(directed(s,p,j));
        }
    }
    proof fn locate(s:Seq<Text>,p:Span,t:int,i:int) -> (j:int)
        requires group(s,p,Seq::empty(),false),0<=i<s.len(),onset(s[i])<=t<p.1
        ensures owns(s,p,j,t)
        decreases s.len()-i
    {
        if i+1<s.len() && onset(s[i+1])<=t {locate(s,p,t,i+1)} else {i}
    }
    pub proof fn coverage(s:Seq<Text>,p:Span,t:int)
        requires group(s,p,Seq::empty(),false),p.0<=t<p.1
        ensures exists|i:int|#[trigger] owns(s,p,i,t) && (forall|j:int|#[trigger] owns(s,p,j,t) ==> i==j)
    {
        assert(directed(s,p,0));
        let i=locate(s,p,t,0);
        assert(owns(s,p,i,t));
        assert forall|j:int|#[trigger] owns(s,p,j,t) implies i==j by {
            if j<i {increasing(s,p,j+1,i);}
            if i<j {increasing(s,p,i+1,j);}
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==written(*x)))]
fn written_text(x: &Text) -> bool {
    match x {
        Node::Text(s) => has_chars(s),
        _ => false,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==nonblank(s@)))]
fn has_chars(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=chars.len(),chars@==s@,
        forall|j:int|0<=j<i ==> fields::space(#[trigger] chars@[j] as int),decreases chars.len()-i))]
    while i < chars.len() {
        if !fields::whitespace(chars[i]) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(!fields::space(s@[i as int] as int));
                assert(exists|j:int|0<=j<s@.len() && !fields::space(#[trigger] s@[j] as int));
            }
            return true;
        }
        i += 1;
    }
    false
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==group(s@,p,o@,review)))]
fn check_group(s: &[Text], p: Span, o: &[Text], review: bool) -> bool {
    if s.is_empty() || p.0 < 0 || (review && o.len() != s.len()) {
        #[cfg(verus_keep_ghost)]
        proof! {if s.len()>0 && p.0<0 {assert(!directed(s@,p,0));}}
        return false;
    }
    let mut i = 0usize;
    let mut prev = 0i64;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),0<s.len(),0<=p.0,
        review ==> o.len()==s.len(),i>0 ==> prev==onset(s[i-1]),
        forall|j:int|0<=j<i ==> #[trigger] directed(s@,p,j),
        review ==> forall|j:int|0<=j<i ==> #[trigger] observed(s@,o@,j),
        decreases s.len()-i))]
    while i < s.len() {
        let x = &s[i];
        let Some(t) = nanos(x.key("at").number()) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!directed(s@,p,i as int));}
            return false;
        };
        if t < p.0
            || t >= p.1
            || (if i == 0 { t != p.0 } else { t <= prev })
            || !written_text(x.key("source"))
            || !written_text(x.key("purpose"))
            || !written_text(x.key("treatment"))
        {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!directed(s@,p,i as int));}
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(directed(s@,p,i as int));}
        if review
            && (nanos(o[i].key("at").number()) != Some(t) || !written_text(o[i].key("observation")))
        {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!observed(s@,o@,i as int));}
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(review ==> observed(s@,o@,i as int));}
        prev = t;
        i += 1;
    }
    true
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn rows<'a>(x:Text<'a>)->Seq<Text<'a>>{items(field(x,"parts"))}
    pub open spec fn matches_group(b:Text,c:Seq<Span>,r:Text,review:bool,i:int)->bool {
        group(items(rows(b)[i]),c[i],if review {items(rows(r)[i])} else {Seq::empty()},review)
    }
    pub open spec fn complete(b:Text,c:Seq<Span>,r:Text,review:bool)->bool {
        &&& written(field(b,"intent"))
        &&& c.len()>0 && rows(b).len()==c.len()
        &&& review ==> rows(r).len()==c.len()
        &&& forall|i:int|0<=i<c.len() ==> #[trigger] matches_group(b,c,r,review,i)
    }
}

// Zero denotes a malformed header, other errors are one-based cut numbers.
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures v.is_none()==complete(*b,c@,*r,review)))]
pub fn check(b: &Text, c: &[Span], r: &Text, review: bool) -> Option<usize> {
    let s = b.key("parts").rows();
    let o = r.key("parts").rows();
    if !written_text(b.key("intent"))
        || c.is_empty()
        || s.len() != c.len()
        || (review && o.len() != c.len())
    {
        return Some(0);
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=c.len(),s@==rows(*b),o@==rows(*r),
        written(field(*b,"intent")),0<c.len(),s.len()==c.len(),review ==> o.len()==c.len(),
        forall|j:int|0<=j<i ==> #[trigger] matches_group(*b,c@,*r,review,j),decreases c.len()-i))]
    while i < c.len() {
        let notes = if review { o[i].rows() } else { &[] };
        if !check_group(s[i].rows(), c[i], notes, review) {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!matches_group(*b,c@,*r,review,i as int));}
            return Some(i + 1);
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(matches_group(*b,c@,*r,review,i as int));}
        i += 1;
    }
    None
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn equals(x:Text,t:&str)->bool {
        match x {Node::Text(s)=>s@==t@,_=>false}
    }
    pub open spec fn approved(b:Text,c:Seq<Span>,r:Text,key:&str)->bool {
        &&& key@.len()>0 && equals(field(r,"binding"),key)
        &&& equals(field(r,"verdict"),"pass")
        &&& written(field(r,"story")) && written(field(r,"rhythm")) && written(field(r,"presentation"))
        &&& complete(b,c,r,true)
    }
    pub proof fn reviewed_coverage(b:Text,c:Seq<Span>,r:Text,key:&str,k:int,t:int)
        requires approved(b,c,r,key),0<=k<c.len(),c[k].0<=t<c[k].1
        ensures complete(b,c,r,false), {
            let s=items(rows(b)[k]);
            let o=items(rows(r)[k]);
            exists|i:int|#[trigger] owns(s,c[k],i,t) && observed(s,o,i)
                && (forall|j:int|#[trigger] owns(s,c[k],j,t) ==> j==i)
        },
    {
        assert forall|i:int|0<=i<c.len() implies #[trigger] matches_group(b,c,r,false,i) by {
            assert(matches_group(b,c,r,true,i));
        }
        assert(matches_group(b,c,r,true,k));
        let s=items(rows(b)[k]);
        coverage(s,c[k],t);
        let i=choose|i:int|#[trigger] owns(s,c[k],i,t)
            && (forall|j:int|#[trigger] owns(s,c[k],j,t) ==> i==j);
        assert(observed(s,items(rows(r)[k]),i));
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==equals(*x,t)))]
fn same(x: &Text, t: &str) -> bool {
    matches!(x,Node::Text(s) if *s==t)
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==approved(*b,c@,*r,key)))]
pub fn accept(b: &Text, c: &[Span], r: &Text, key: &str) -> bool {
    !key.is_empty()
        && same(r.key("binding"), key)
        && same(r.key("verdict"), "pass")
        && written_text(r.key("story"))
        && written_text(r.key("rhythm"))
        && written_text(r.key("presentation"))
        && check(b, c, r, true).is_none()
}

// A new direct seal is allowed only for an unsubmitted render recorded by
// that same authorized run. A previously sealed retry uses resume_direct.
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok==(pending.is_some() && pending.unwrap()@==version@ && version@.len()>0
        && phase@=="review"@ && unchanged && !sealed && !attempt && !posted)))]
pub fn pending_review(
    pending: Option<&str>,
    version: &str,
    phase: &str,
    unchanged: bool,
    sealed: bool,
    attempt: bool,
    posted: bool,
) -> bool {
    let Some(v) = pending else { return false };
    !version.is_empty()
        && v == version
        && phase == "review"
        && unchanged
        && !sealed
        && !attempt
        && !posted
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(first<end<=frames),
    r.is_some() ==> first<=r.unwrap()<end && r.unwrap()==first+(end-first)/2))]
pub fn sample(first: usize, end: usize, frames: usize) -> Option<usize> {
    if first < end && end <= frames {
        Some(first + (end - first) / 2)
    } else {
        None
    }
}

// Point cues (beat, mark onset, chapter change) belong to the later shot
// at a boundary. Speech and expression spans may cross multiple shots.
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok==(0<=a<b && 0<=start && start<b && match end {
        Some(e)=>start<e && a<e, None=>a<=start
    }),
    start==b || end==Some(a) ==> !ok))]
pub fn in_shot(a: i64, b: i64, start: i64, end: Option<i64>) -> bool {
    match end {
        Some(e) => super::keyword_overlap(a, b, start, e),
        None => 0 <= a && a <= start && start < b,
    }
}
