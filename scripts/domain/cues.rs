//! Project source times and levels out of a single document. No zip,
//! truncation or missing-value defaults for elements of a present array.
use super::{codec::nanos, dialogue, tree::Node};
#[cfg(verus_keep_ghost)]
use super::{codec::time, tree::*};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
type Span = (i64, i64);
type Event = (i64, u64);
type Cue = Option<(i64, u8)>;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn value(x:Node)->int {time(numeric(x))}
    pub open spec fn interval(x:Node)->bool {value(at(x,0))>=0 && value(at(x,1))>=0}
    pub open spec fn spans(s:Seq<Node>)->Seq<Span>{
        Seq::new(s.len(),|i:int|(value(at(s[i],0)) as i64,value(at(s[i],1)) as i64))
    }
    pub open spec fn readable(s:Seq<Node>)->bool{
        forall |i:int| 0<=i<s.len() ==> #[trigger] interval(s[i])
    }
    pub open spec fn event(x:Node)->bool{value(field(x,"at"))>=0 && unsigned(field(x,"level"))>=0}
    pub open spec fn events(b:Node)->Seq<Event>{
        Seq::new(items(b).len(),|i:int|(value(field(items(b)[i],"at")) as i64,
            unsigned(field(items(b)[i],"level")) as u64))
    }
    pub open spec fn typed(b:Node)->bool{
        &&& b is Absent || list(b)
        &&& forall |i:int| 0<=i<items(b).len() ==> #[trigger] event(items(b)[i])
    }
    pub open spec fn lines<'a>(x:Node<'a>)->Seq<Node<'a>>{items(field(x,"lines"))}
    pub open spec fn cuts<'a>(x:Node<'a>)->Seq<Node<'a>>{items(field(x,"parts"))}
    pub open spec fn beats<'a>(x:Node<'a>)->Node<'a>{field(field(x,"art"),"beats")}
    pub open spec fn valid(x:Node)->bool{
        let e=events(beats(x));
        &&& readable(lines(x)) && readable(cuts(x)) && typed(beats(x))
        &&& forall |j:int| 0<=j<e.len() ==> #[trigger] dialogue::valid(spans(lines(x)),spans(cuts(x)),e,j)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==readable(s@),
    r.is_some() ==> r.unwrap()@==spans(s@)))]
fn intervals(s: &[Node]) -> Option<Vec<Span>> {
    let mut v = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant v.len()<=s.len(),
        forall |i:int| 0<=i<v.len() ==> #[trigger] interval(s[i]),
        forall |i:int| 0<=i<v.len() ==> #[trigger] v@[i]==spans(s@)[i],
        decreases s.len()-v.len()))]
    while v.len() < s.len() {
        let i = v.len();
        let row = &s[i];
        let (Some(a), Some(b)) = (nanos(row.slot(0).number()), nanos(row.slot(1).number())) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!interval(s[i as int]));}
            return None;
        };
        #[cfg(verus_keep_ghost)]
        proof! {assert(interval(s[i as int]));assert(spans(s@)[i as int]==(a,b));}
        v.push((a, b));
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(v@ =~= spans(s@));}
    Some(v)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==typed(*b),
    r.is_some() ==> r.unwrap()@==events(*b)))]
fn read(b: &Node) -> Option<Vec<Event>> {
    if !matches!(b, Node::Absent | Node::Array(_)) {
        return None;
    }
    let s = b.rows();
    let mut v = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant v.len()<=s.len(),s@==items(*b),
        forall |i:int| 0<=i<v.len() ==> #[trigger] event(s[i]),
        forall |i:int| 0<=i<v.len() ==> #[trigger] v@[i]==events(*b)[i],
        decreases s.len()-v.len()))]
    while v.len() < s.len() {
        let i = v.len();
        let row = &s[i];
        let (Some(t), Some(level)) = (nanos(row.key("at").number()), row.key("level").uint())
        else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!event(s[i as int]));assert(!event(items(*b)[i as int]));}
            return None;
        };
        #[cfg(verus_keep_ghost)]
        proof! {assert(event(s[i as int]));assert(events(*b)[i as int]==(t,level));}
        v.push((t, level));
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(v@ =~= events(*b));}
    Some(v)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==readable(items(*x)),
    r.is_some() ==> r.unwrap()@==spans(items(*x))))]
pub fn ranges(x: &Node) -> Option<Vec<Span>> {
    intervals(x.rows())
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==valid(*x),
    r.is_some() ==> r.unwrap().len()==lines(*x).len() &&
        forall |i:int| 0<=i<lines(*x).len() ==> #[trigger] dialogue::assigned(
            spans(lines(*x)),events(beats(*x)),items(beats(*x)).len() as int,i,r.unwrap()@[i])))]
pub fn assign(x: &Node) -> Option<Vec<Cue>> {
    let a = ranges(x.key("lines"))?;
    let p = ranges(x.key("parts"))?;
    let e = read(x.key("art").key("beats"))?;
    #[cfg(verus_keep_ghost)]
    proof! {assert(e@.len()==items(beats(*x)).len());assert(a@.len()==lines(*x).len());}
    let (lines_in, beats_in) = (a.as_slice(), e.as_slice());
    let out = dialogue::beats(lines_in, &p, beats_in)?;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |i:int| 0<=i<lines(*x).len() implies #[trigger] dialogue::assigned(
            spans(lines(*x)),events(beats(*x)),items(beats(*x)).len() as int,i,out@[i]) by {
            assert(dialogue::assigned(lines_in@,beats_in@,beats_in.len() as int,i,out@[i]));
        }
    }
    Some(out)
}
