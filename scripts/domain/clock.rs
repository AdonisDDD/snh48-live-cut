//! Integer frame centers. A subtitle needs one retained sample, not just a
//! nonempty intersection with the continuous source interval.
use super::{Rate, editing::Part};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub type Ratio<'a> = Option<&'a [u8]>;
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn value(s:Seq<u8>)->int {
        let d=if s.len()>0 && s[0]==43 {s.skip(1)}else{s};
        super::decimal_value(d,d.len())
    }
    pub open spec fn parsed(x:Ratio)->Option<Rate>{
        if x.is_some(){spelling(x.unwrap()@)}else{None}
    }
    pub open spec fn spelling(s:Seq<u8>)->Option<Rate>{
        let halves=super::wire::fields(s,47);
        let n=value(halves[0]);
        let d=value(halves[1]);
        if halves.len()==2 && 0<n<=u32::MAX && 0<d<=u32::MAX && n<=240*d {
            Some(Rate(n as u32,d as u32))
        }else{None}
    }
    pub open spec fn fits(x:[u32;4])->bool{
        &&& 0<x[2] && 0<x[3] && x[0]+x[2]<=1920 && x[1]+x[3]<=1080
        &&& x[0]%2==0 && x[1]%2==0 && x[2]%2==0 && x[3]%2==0
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures
    v.is_some()==(0<value(s@)<=u32::MAX),v.is_some() ==> v.unwrap()==value(s@)))]
fn number(s: &[u8]) -> Option<u32> {
    let d = if !s.is_empty() && s[0] == b'+' {
        s.split_at(1).1
    } else {
        s
    };
    let n = super::decimal(d)?;
    if n == 0 || n > u32::MAX as i64 {
        None
    } else {
        Some(n as u32)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures v==parsed(x)))]
fn rate(x: Ratio<'_>) -> Option<Rate> {
    let halves = super::wire::split(x?, b'/');
    if halves.len() != 2 {
        return None;
    }
    let n = number(halves[0])?;
    let d = number(halves[1])?;
    if super::valid_rate(n, d) {
        Some(Rate(n, d))
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures ({
    let wide=if rotation%180==0 {w>=h}else{h>=w};
    let desired=if rect.is_some(){rect.unwrap()}else if wide {[0u32,0,1920,900]}else{[0u32,0,608,1080]};
    let r=if parsed(avg).is_some(){parsed(avg)}else{parsed(fallback)};
    &&& v.is_some()==(w>0 && h>0 && rotation%90==0 && r.is_some() && fits(desired))
    &&& v.is_some() ==> v.unwrap()==(wide,r.unwrap(),desired)
})))]
pub fn layout(
    w: u64,
    h: u64,
    rotation: i64,
    avg: Ratio<'_>,
    fallback: Ratio<'_>,
    rect: Option<[u32; 4]>,
) -> Option<(bool, Rate, [u32; 4])> {
    let wide = super::boundary::orientation(w, h, rotation)?;
    let r = match rate(avg) {
        Some(r) => r,
        None => rate(fallback)?,
    };
    let video = match rect {
        Some(v) => v,
        None => {
            if wide {
                [0, 0, 1920, 900]
            } else {
                [0, 0, 608, 1080]
            }
        }
    };
    if !super::video_rect(
        video[0] as usize,
        video[1] as usize,
        video[2] as usize,
        video[3] as usize,
    ) {
        return None;
    }
    Some((wide, r, video))
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn mid(r:Rate,i:int)->int{(2*i+1)*500000000*r.1/(r.0 as int)}
    pub open spec fn at(p:Part,r:Rate,i:int)->int{
        let t=p.start_ns+mid(r,i);
        if t<p.end_ns {t}else{p.end_ns-1}
    }
    pub open spec fn valid(p:Part,r:Rate)->bool{
        &&& 0<=p.start_ns<p.end_ns && p.frames>0 && r.0>0 && r.1>0
        &&& 0<=mid(r,p.frames-1)<=i64::MAX
    }
    pub open spec fn seen(p:Part,r:Rate,a:i64,b:i64)->bool{
        exists |i:int| 0<=i<p.frames && a<=#[trigger] at(p,r,i)<b
    }
    proof fn monotone(p:Part,r:Rate,i:int,j:int)
        requires valid(p,r),0<=i<=j<p.frames
        ensures 0<=mid(r,i)<=mid(r,j),p.start_ns<=at(p,r,i)<=at(p,r,j)<p.end_ns
    {
        let x=(2*i+1)*500000000*r.1;
        let y=(2*j+1)*500000000*r.1;
        assert(0<=x<=y) by(nonlinear_arith)
            requires x==(2*i+1)*500000000*r.1,y==(2*j+1)*500000000*r.1,0<=i<=j,r.1>0;
        vstd::arithmetic::div_mod::lemma_div_is_ordered(0,x,r.0 as int);
        vstd::arithmetic::div_mod::lemma_div_is_ordered(x,y,r.0 as int);
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures
    v.is_some()==valid(*p,r), v.is_some() ==> v.unwrap()==seen(*p,r,a,b)))]
pub fn visible(p: &Part, r: Rate, a: i64, b: i64) -> Option<bool> {
    Some(first_visible(p, r, a, b)?.is_some())
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures
    v.is_some()==valid(*p,r), v.is_some() ==> v.unwrap().is_some()==seen(*p,r,a,b),
    v.is_some() && v.unwrap().is_some() ==> {
        let i=v.unwrap().unwrap() as int;
        &&& i<p.frames && a<=at(*p,r,i)<b
        &&& forall|j:int|0<=j<i ==> #[trigger] at(*p,r,j)<a
    }))]
pub fn first_visible(p: &Part, r: Rate, a: i64, b: i64) -> Option<Option<usize>> {
    if p.frames == 0 {
        return None;
    }
    super::frame_time(p.start_ns, p.end_ns, p.frames - 1, p.frames, r.0, r.1)?;
    let mut lo = 0usize;
    let mut hi = p.frames;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        valid(*p,r),lo<=hi<=p.frames,
        forall |j:int| 0<=j<lo ==> #[trigger] at(*p,r,j)<a,
        forall |j:int| hi<=j<p.frames ==> #[trigger] at(*p,r,j)>=a,
        decreases hi-lo))]
    while lo < hi {
        let i = lo + (hi - lo) / 2;
        #[cfg(verus_keep_ghost)]
        proof! {monotone(*p,r,i as int,p.frames-1);}
        let t = super::frame_time(p.start_ns, p.end_ns, i, p.frames, r.0, r.1)?;
        if t < a {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall |j:int| 0<=j<=i implies #[trigger] at(*p,r,j)<a by {
                    monotone(*p,r,j,i as int);
                }
            }
            lo = i + 1;
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall |j:int| i<=j<p.frames implies #[trigger] at(*p,r,j)>=a by {
                    monotone(*p,r,i as int,j);
                }
            }
            hi = i;
        }
    }
    if lo == p.frames {
        return Some(None);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        monotone(*p,r,lo as int,p.frames-1);
        assert(at(*p,r,lo as int)>=a);
        if at(*p,r,lo as int)>=b{
            assert forall |j:int| lo<=j<p.frames implies #[trigger] at(*p,r,j)>=b by {
                monotone(*p,r,lo as int,j);
            }
        }
    }
    let t = super::frame_time(p.start_ns, p.end_ns, lo, p.frames, r.0, r.1)?;
    Some(if super::subtitle(a, b, t) {
        Some(lo)
    } else {
        None
    })
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn computed(x:(i64,i64),limit:i64,r:Rate)->Option<Part>{
        let frames=super::frame_total(x.1-x.0,r.0 as int,r.1 as int);
        let p=Part{start_ns:x.0,end_ns:x.1,frames:frames.unwrap()};
        if 0<=x.0 && x.0+50000000<=x.1<=limit && frames.is_some() && valid(p,r){Some(p)}
        else{None}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures
    v.is_some()==computed((a,b),limit,r).is_some(),
    v.is_some() ==> v==computed((a,b),limit,r) && valid(v.unwrap(),r)))]
pub fn part(a: i64, b: i64, limit: i64, r: Rate) -> Option<Part> {
    if !super::valid(a, b, limit) {
        return None;
    }
    let frames = super::frame_count(b - a, r)?;
    super::frame_time(a, b, frames - 1, frames, r.0, r.1)?;
    Some(Part {
        start_ns: a,
        end_ns: b,
        frames,
    })
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures
    v==(exists |k:int| 0<=k<parts.len() && valid(#[trigger] parts[k],r) && seen(parts[k],r,a,b))))]
pub fn any_visible(parts: &[Part], r: Rate, a: i64, b: i64) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=parts.len(),
        forall |k:int| 0<=k<i ==> !(valid(#[trigger] parts[k],r) && seen(parts[k],r,a,b)),
        decreases parts.len()-i))]
    while i < parts.len() {
        let p = &parts[i];
        if a >= p.end_ns || b <= p.start_ns {
            #[cfg(verus_keep_ghost)]
            proof! {
                if valid(*p,r) {
                    assert forall |j:int| 0<=j<p.frames implies !(a<=#[trigger] at(*p,r,j)<b) by {
                        monotone(*p,r,j,j);
                    }
                    assert(!seen(*p,r,a,b));
                }
            }
        } else if visible(p, r, a, b) == Some(true) {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg_attr(verus_keep_ghost,verus_spec(t=>ensures
    t.is_some()==(0<=p.start_ns<p.end_ns && r.0>0 && r.1>0 && i<p.frames && 0<=mid(r,i as int)<=i64::MAX),
    t.is_some() ==> t.unwrap()==at(*p,r,i as int)))]
pub fn time(p: &Part, r: Rate, i: usize) -> Option<i64> {
    super::frame_time(p.start_ns, p.end_ns, i, p.frames, r.0, r.1)
}

#[cfg(verus_keep_ghost)]
verus! {
    use super::{boundary,dialogue,motion};
    // For any selected cut without adjacent dialogue, preview and rendering
    // use the same frame center. A short unaccented cue stays stationary.
    #[verifier::rlimit(24)]
    fn preview(parts:&[Part],spans:&[(i64,i64)],r:Rate,ns:i64,i:usize,line:(i64,i64))
        requires
            i<parts.len(),boundary::fits(parts@,r,ns,i as int),
            spans.len()==parts.len(),
            forall |j:int| 0<=j<parts.len() ==> #[trigger] spans[j]==(parts[j].start_ns,parts[j].end_ns),
            i==0 || spans[i-1].1!=spans[i as int].0,
            i+1==parts.len() || spans[i as int].1!=spans[i+1].0,
            spans[i as int].1-spans[i as int].0<400000000
    {
        let clock=boundary::sample_clock(parts,r,ns).unwrap();
        proof {
            let p=parts[i as int];
            assert(clock.part==i && boundary::includes(p,ns));
            assert(boundary::measured(p,ns,r,clock.local,clock.at));
            let q=(ns-p.start_ns)*r.0/(r.1*1000000000);
            assert(clock.local==(if q<p.frames {q}else{p.frames-1}));
            assert(0<=mid(r,clock.local as int)<=i64::MAX);
            assert(at(p,r,clock.local as int)==clock.at);
        }
        let rendered=time(&parts[i],r,clock.local);
        assert(rendered==Some(clock.at));
        let windows=dialogue::windows(spans);
        let span=windows[clock.part];
        proof{
            let p=i as int;
            assert(dialogue::window(spans@,p,span));
            let (lo,hi)=choose |lo:int,hi:int| #[trigger] dialogue::run(spans@,lo,hi) &&
                lo<=p<hi && span==(spans[lo].0,spans[hi-1].1);
            if lo<p {assert(spans[p-1].1==spans[p].0);}
            if hi>p+1 {assert(spans[p].1==spans[p+1].0);}
            assert(span==spans[p]);
            assert(motion::left(line.0 as int,Some(span))>=span.0);
            assert(motion::right(line.1 as int,Some(span))<=span.1);
        }
        let m=motion::motion_at(&[line],0,clock.at,Some(span),None);
        assert(m.phase==0 && m.level==0 && m.alpha==1000 && m.lift==0);
        assert(m==motion::STILL);
    }
    fn two_rates(ntsc:bool) {
        let r=if ntsc {Rate(30000,1001)}else{Rate(20,1)};
        proof{
            if ntsc {
                assert(computed((0,1000000000),6000000000,Rate(30000,1001))==Some(Part{start_ns:0,end_ns:1000000000,frames:30})) by(compute);
                assert(computed((5000000000,5100000000),6000000000,Rate(30000,1001))==Some(Part{start_ns:5000000000,end_ns:5100000000,frames:3})) by(compute);
            }else{
                assert(computed((0,1000000000),6000000000,Rate(20,1))==Some(Part{start_ns:0,end_ns:1000000000,frames:20})) by(compute);
                assert(computed((5000000000,5100000000),6000000000,Rate(20,1))==Some(Part{start_ns:5000000000,end_ns:5100000000,frames:2})) by(compute);
            }
        }
        let left=part(0,1000000000,6000000000,r).unwrap();
        let right=part(5000000000,5100000000,6000000000,r).unwrap();
        let parts:&[Part]=&[left,right];
        let spans:&[(i64,i64)]=&[(0,1000000000),(5000000000,5100000000)];
        proof{
            reveal_with_fuel(boundary::prefix,4);
            let left=parts@[0];
            let right=parts@[1];
            assert(parts@.len()==2);
            assert(left.frames==(if ntsc {30int} else {20int}));
            assert(right.frames==(if ntsc {3int} else {2int}));
            assert(boundary::prefix(parts@,0)==0 && boundary::prefix(parts@,1)==left.frames);
            assert(boundary::unique(parts@,5025000000,1,2)) by {
                assert(boundary::includes(right,5025000000));
                assert(!boundary::includes(left,5025000000));
            }
            assert forall |j:int| 0<=j<2 implies #[trigger] spans[j]==(parts[j].start_ns,parts[j].end_ns) by {
                assert(j==0 || j==1);
            }
            assert forall |j:int| 0<=j<2 implies (#[trigger] parts[j]).frames>0 &&
                boundary::prefix(parts@,j as nat)+parts[j].frames<=usize::MAX by {assert(j==0 || j==1);}
            let q=(5025000000-right.start_ns)*r.0/(r.1*1000000000);
            let center=500000000*r.1/(r.0 as int);
            assert(right.start_ns==5000000000);
            if ntsc {
                assert(r.0==30000 && r.1==1001);
                assert(25000000int*30000/(1001int*1000000000)==0) by(compute);
                assert(500000000int*1001/30000==16683333) by(compute);
                assert(q==25000000int*30000/(1001int*1000000000));
                assert(center==500000000int*1001/30000);
                assert(q==0 && center==16683333);
            } else {
                assert(r.0==20 && r.1==1);
                assert(25000000int*20/1000000000==0) by(compute);
                assert(500000000int/20==25000000) by(compute);
                assert(q==25000000int*20/1000000000);
                assert(center==500000000int/20);
                assert(q==0 && center==25000000);
            }
            assert(boundary::fits(parts@,r,5025000000,1));
        }
        let s=boundary::sample_clock(parts,r,5025000000).unwrap();
        if ntsc {assert(s.local==0 && s.part==1);} else {assert(s.local==0 && s.part==1);}
        preview(parts,spans,r,5025000000,1,(5000000000,6000000000));
    }
}
