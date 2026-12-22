//! Source time. A beat is attached to one original utterance before rendering.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
type Span = (i64, i64);
type Event = (i64, u64);
type Cue = Option<(i64, u8)>;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn inside(a:Seq<Span>,t:i64)->bool{
        exists |i:int| 0<=i<a.len() && (#[trigger] a[i]).0<=t<a[i].1
    }
    pub open spec fn line(a:Seq<Span>,t:i64,i:int)->bool{
        &&& 0<=i<a.len() && a[i].0<=t<a[i].1
        &&& forall |k:int| 0<=k<i ==> (#[trigger] a[k]).1<=t
    }
    pub open spec fn valid(a:Seq<Span>,c:Seq<Span>,e:Seq<Event>,j:int)->bool{
        let (t,v)=e[j];
        &&& 1<=v<=3 && (j==0 || e[j-1].0<t)
        &&& inside(c,t)
        &&& exists |i:int| #[trigger] line(a,t,i) &&
            forall |k:int| 0<=k<j ==> !#[trigger] line(a,e[k].0,i)
    }
    pub open spec fn assigned(a:Seq<Span>,e:Seq<Event>,n:int,i:int,x:Cue)->bool{
        &&& x.is_some()==(exists |j:int| 0<=j<n && #[trigger] line(a,e[j].0,i))
        &&& forall |j:int| 0<=j<n && #[trigger] line(a,e[j].0,i)
            ==> x==Some((e[j].0,e[j].1 as u8))
    }
    proof fn unique(a:Seq<Span>,t:i64,i:int,j:int)
        requires line(a,t,i),line(a,t,j)
        ensures i==j
    {
        if i<j {assert(a[i].1<=t);}
        if j<i {assert(a[j].1<=t);}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==inside(a@,t)))]
pub fn retained(a: &[Span], t: i64) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),
        forall |k:int| 0<=k<i ==> !((#[trigger] a[k]).0<=t<a[k].1), decreases a.len()-i))]
    while i < a.len() {
        if super::subtitle(a[i].0, a[i].1, t) {
            return true;
        }
        i += 1;
    }
    false
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(exists |i:int| #[trigger] line(a@,t,i)),
    r.is_some() ==> line(a@,t,r.unwrap() as int)))]
fn position(a: &[Span], t: i64) -> Option<usize> {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),
        forall |k:int| 0<=k<i ==> (#[trigger] a[k]).1<=t,decreases a.len()-i))]
    while i < a.len() && a[i].1 <= t {
        i += 1;
    }
    if i < a.len() && a[i].0 <= t {
        #[cfg(verus_keep_ghost)]
        proof! {assert(line(a@,t,i as int));}
        return Some(i);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |k:int| !#[trigger] line(a@,t,k) by {
            if line(a@,t,k) && k>i {assert(a[i as int].1<=t);}
        }
    }
    None
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(forall |j:int| 0<=j<e.len() ==> #[trigger] valid(a@,c@,e@,j)),
    r.is_some() ==> r.unwrap()@.len()==a.len() && (forall |i:int| 0<=i<a.len()
        ==> #[trigger] assigned(a@,e@,e.len() as int,i,r.unwrap()@[i]))))]
pub fn beats(a: &[Span], c: &[Span], e: &[Event]) -> Option<Vec<Cue>> {
    let mut out: Vec<Cue> = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant out.len()<=a.len(),
        forall |i:int| 0<=i<out.len() ==> (#[trigger] out@[i]).is_none(),
        decreases a.len()-out.len()))]
    while out.len() < a.len() {
        out.push(None);
    }
    let mut j = 0usize;
    let mut previous = None;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        j<=e.len(),out.len()==a.len(),
        previous==(if j==0 {None}else{Some(e[j-1].0)}),
        forall |k:int| 0<=k<j ==> #[trigger] valid(a@,c@,e@,k),
        forall |i:int| 0<=i<a.len() ==> #[trigger] assigned(a@,e@,j as int,i,out@[i]),
        decreases e.len()-j))]
    while j < e.len() {
        let (t, v) = e[j];
        let Some(i) = position(a, t) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!valid(a@,c@,e@,j as int));}
            return None;
        };
        let ok = super::boundary::beat(a[i], t, v, previous, retained(c, t), out[i].is_some());
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(assigned(a@,e@,j as int,i as int,out@[i as int]));
            assert(ok==valid(a@,c@,e@,j as int)) by {
                if valid(a@,c@,e@,j as int){
                    let r=choose |r:int| #[trigger] line(a@,t,r) &&
                        forall |k:int| 0<=k<j ==> !#[trigger] line(a@,e[k].0,r);
                    unique(a@,t,r,i as int);
                }
            }
        }
        if !ok {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let after=out@.update(i as int,Some((t,v as u8)));
            assert forall |r:int| 0<=r<a.len() implies #[trigger] assigned(a@,e@,j+1,r,after[r]) by {
                assert(assigned(a@,e@,j as int,r,out@[r]));
                if line(a@,t,r){unique(a@,t,r,i as int);}
                if r==i {assert(line(a@,e[j as int].0,r));}
            }
        }
        out[i] = Some((t, v as u8));
        previous = Some(t);
        j += 1;
    }
    Some(out)
}

// Every cut gets the same source interval as its whole maximal run. Compute
// from the original immutable cuts so a repeated or reversed edit stays local.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn run(a:Seq<Span>,lo:int,hi:int)->bool{
        &&& 0<=lo<hi<=a.len()
        &&& lo==0 || a[lo-1].1!=a[lo].0
        &&& hi==a.len() || a[hi-1].1!=a[hi].0
        &&& forall |k:int| lo<k<hi ==> a[k-1].1==(#[trigger] a[k]).0
    }
    pub open spec fn window(a:Seq<Span>,i:int,s:Span)->bool{
        exists |lo:int,hi:int| #[trigger] run(a,lo,hi) && lo<=i<hi && s==(a[lo].0,a[hi-1].1)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r@.len()==a.len(), forall |k:int| 0<=k<a.len() ==> #[trigger] window(a@,k,r@[k])))]
pub fn windows(a: &[Span]) -> Vec<Span> {
    let mut out = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        out.len()==i,i<=a.len(),i==0 || i==a.len() || a[i-1].1!=a[i as int].0,
        forall |k:int| 0<=k<i ==> #[trigger] window(a@,k,out@[k]), decreases a.len()-i))]
    while i < a.len() {
        let end = super::motion::run_end(a, i);
        let span = (a[i].0, a[end - 1].1);
        #[cfg(verus_keep_ghost)]
        proof! {assert(run(a@,i as int,end as int));}
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant
            i<=out.len()<=end,run(a@,i as int,end as int),span==(a[i as int].0,a[end-1].1),
            forall |k:int| 0<=k<out.len() ==> #[trigger] window(a@,k,out@[k]),
            decreases end-out.len()))]
        while out.len() < end {
            #[cfg(verus_keep_ghost)]
            proof! {assert(window(a@,out@.len() as int,span));}
            out.push(span);
        }
        i = end;
    }
    out
}
