//! Compile the whole edit list before formatting the external filter graph.
use super::{
    Rate,
    editing::{self, CameraJoin, Part},
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    use super::boundary::prefix;
    pub open spec fn possible(s:Seq<Part>,i:int,r:Rate,v:bool)->bool{
        &&& s[i].frames>0 && prefix(s,(i+1) as nat)<=usize::MAX
        &&& editing::camera_goal(v,s[i].end_ns as int,s[i+1].start_ns as int,r.0 as int,r.1 as int)<=usize::MAX
    }
    pub open spec fn join(s:Seq<Part>,i:int,r:Rate,v:bool,j:CameraJoin)->bool {
        let l=s[i];let h=s[i+1];
        let goal=editing::camera_goal(v,l.end_ns as int,h.start_ns as int,r.0 as int,r.1 as int);
        &&& j.cut==prefix(s,(i+1) as nat)
        &&& j.blend.is_some()==(goal>=2 && l.frames>=6 && h.frames>=6)
        &&& j.blend.is_some() ==> ({
            let (pad,start,span)=j.blend.unwrap();
            &&& v && l.end_ns!=h.start_ns
            &&& 2<=pad<=goal && 3*pad<=l.frames && 3*pad<=h.frames
            &&& pad==goal || pad==l.frames/3 || pad==h.frames/3
            &&& start+pad==j.cut && span==pad*2
            &&& start+span==j.cut+pad
            &&& j.cut+pad+h.frames+pad-span==prefix(s,(i+2) as nat)
        })
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out.is_some()==(forall |i:int| 0<=i && i+1<s.len() ==> #[trigger] possible(s@,i,r,video)),
    out.is_some() ==> ({
        let plan=out.unwrap();
        &&& plan.len()==(if s.len()==0 {0int}else{s.len()-1})
        &&& forall |i:int| 0<=i<plan.len() ==> #[trigger] join(s@,i,r,video,plan@[i])
    })))]
pub fn plan(s: &[Part], r: Rate, video: bool) -> Option<Vec<CameraJoin>> {
    let mut out = Vec::new();
    let mut base = 0usize;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i==out.len(),i==0 || i<s.len(),base==prefix(s@,i as nat),
        forall |k:int| 0<=k<i ==> #[trigger] possible(s@,k,r,video),
        forall |k:int| 0<=k<i ==> #[trigger] join(s@,k,r,video,out@[k]),
        decreases s.len()-i))]
    while i + 1 < s.len() {
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(prefix,3);assert(prefix(s@,(i+1) as nat)==base+s[i as int].frames);}
        let Some(j) = editing::camera_join(base, &s[i], &s[i + 1], r, video) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!possible(s@,i as int,r,video));}
            return None;
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal_with_fuel(prefix,3);
            assert(possible(s@,i as int,r,video));
            assert(join(s@,i as int,r,video,j));
        }
        base = j.cut;
        out.push(j);
        i += 1;
    }
    Some(out)
}

// The numeric filter parameters use the same nearest-nanosecond rule for
// every rate. No binary floating conversion precedes the decimal print.
#[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures ({
    let ns=(frames*r.1*1000000000+r.0/2)/(r.0 as int);
    &&& o.is_some()==(r.0>0 && r.1>0 && ns<=i64::MAX)
    &&& o.is_some() ==> o.unwrap()==ns
})))]
pub fn offset(frames: usize, r: Rate) -> Option<i64> {
    if r.0 == 0 || r.1 == 0 {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(0<=frames*r.1<=79228162514264337593543950336) by(nonlinear_arith)
            requires frames<=18446744073709551615,r.1<=4294967295;
    }
    let units = frames as u128 * r.1 as u128;
    let ns = (units * 1_000_000_000 + (r.0 / 2) as u128) / r.0 as u128;
    if ns > i64::MAX as u128 {
        None
    } else {
        Some(ns as i64)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(cues.len()>0 && (cover || exists |i:int| 0<=i<cues.len() && #[trigger] cues[i]<=now)),
    r.is_some() ==> ({
        let i=r.unwrap() as int;
        &&& i<cues.len() && (cues[i]<=now || (cover && i==0))
        &&& forall |j:int| i<j<cues.len() ==> #[trigger] cues[j]>now
    })))]
pub fn panel(cues: &[i64], now: i64, cover: bool) -> Option<usize> {
    match super::motion::chapter_index(cues, now) {
        Some(i) => Some(i),
        None if cover && !cues.is_empty() => Some(0),
        None => None,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Blend {
    pub old: u32,
    pub new: u32,
    pub previous_label: bool,
    pub opacity: u32,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn weight(t:int,d:int)->int{
        if t>=d {1000int}else{super::motion::eased(t*1000/d)}
    }
    pub open spec fn duration(next:Option<i64>,at:i64)->int{
        let ms=(next.unwrap()-at)/1000000;
        if next.is_none() || ms>1000 {1000int}else if ms<1{1int}else{ms}
    }
    pub open spec fn transition(now:i64,at:i64,next:Option<i64>,picture:bool,label:bool,r:Blend)->bool {
    let age=if now<=at {0int}else{(now-at)/1000000};
    let ms=duration(next,at);
    let d=if ms/2<360 {ms/2}else{360int};
    let h=if ms/4<215 {ms/4}else{215int};
    &&& r.old+r.new==1000 && r.opacity<=1000
    &&& r.new==(if picture{weight(age,d)}else{1000int})
    &&& r.previous_label==(label && age<h)
    &&& r.opacity==(if !label {1000int} else if age<h {1000-weight(age,h)} else {weight(age-h,h)})
    &&& age>=430 ==> r.new==1000 && r.opacity==1000 && !r.previous_label
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures transition(now,at,next,picture,label,r)))]
pub fn blend(now: i64, at: i64, next: Option<i64>, picture: bool, label: bool) -> Blend {
    let age = if now <= at {
        0u64
    } else {
        ((now as i128 - at as i128) / 1_000_000) as u64
    };
    let length = match next {
        Some(end) if end <= at => 1,
        Some(end) => {
            let ms = (end as i128 - at as i128) / 1_000_000;
            ms.clamp(1, 1000) as u32
        }
        None => 1000,
    };
    let (old, new) = if picture {
        super::motion::mix(age, 0, 360.min(length / 2))
    } else {
        (0, 1000)
    };
    let half = 215.min(length / 4);
    let previous_label = label && age < (half as u64);
    let opacity = if !label {
        1000
    } else if previous_label {
        super::motion::mix(age, 0, half).0
    } else {
        super::motion::mix(age, half as u64, half).1
    };
    Blend {
        old,
        new,
        previous_label,
        opacity,
    }
}
pub type Reaction<'a> = Option<(u64, u64, &'a str)>;
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn alpha(row:Reaction,now:u64,opaque:Seq<&str>)->int{
        let (a,b,k)=row.unwrap();
        if row.is_none() || now<a || now>=b{0int}
        else if exists |i:int| 0<=i<opaque.len() && #[trigger] opaque[i]@==k@ {1000int}
        else {super::motion::band(now as int,a as int,b as int)}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(exists |j:int| 0<=j<a.len() && #[trigger] a[j]@==k@)))]
pub(super) fn contains(a: &[&str], k: &str) -> bool {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),
        forall |j:int| 0<=j<i ==> #[trigger] a[j]@!=k@,decreases a.len()-i))]
    while i < a.len() {
        if a[i] == k {
            return true;
        }
        i += 1;
    }
    false
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(!cover && exists |i:int| 0<=i<rows.len() && alpha(#[trigger] rows[i],now,opaque@)!=0),
    r.is_some() ==> ({
        let (i,v)=r.unwrap();
        &&& i<rows.len() && 0<v<=1000 && rows[i as int].is_some()
        &&& rows[i as int].unwrap().0<=now<rows[i as int].unwrap().1
        &&& v==alpha(rows[i as int],now,opaque@)
        &&& forall |j:int| 0<=j<i ==> #[trigger] alpha(rows[j],now,opaque@)==0
    })))]
pub fn reaction(
    rows: &[Reaction<'_>],
    now: u64,
    opaque: &[&str],
    cover: bool,
) -> Option<(usize, u32)> {
    if cover {
        return None;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant !cover,i<=rows.len(),
        forall |j:int| 0<=j<i ==> alpha(#[trigger] rows[j],now,opaque@)==0,
        decreases rows.len()-i))]
    while i < rows.len() {
        if let Some((a, b, k)) = rows[i] {
            let v = super::motion::reveal(now, a, b, contains(opaque, k));
            #[cfg(verus_keep_ghost)]
            proof! {assert(v==alpha(rows[i as int],now,opaque@));}
            if v != 0 {
                #[cfg(verus_keep_ghost)]
                proof! {assert(exists |j:int| 0<=j<rows.len() && alpha(#[trigger] rows[j],now,opaque@)!=0);}
                return Some((i, v));
            }
        }
        i += 1;
    }
    None
}
#[cfg(verus_keep_ghost)]
verus! {
    fn authored_times(t:u64,cover:bool){
        let rows:&[Reaction]=&[Some((1000000000u64,2000000000u64,"smile")),
            Some((2000000000u64,3000000000u64,"closed"))];
        let opaque:&[&str]=&["closed"];
        let v=reaction(rows,t,opaque,cover);
        proof{
            assert("smile"@!="closed"@);
            assert(alpha(rows[0],t,opaque@)==super::motion::band(t as int,1000000000,2000000000));
            if t==1080000000 && !cover{
                assert(alpha(rows[0],t,opaque@)==500);
                assert(v.is_some() && v.unwrap().0==0);
                assert(v==Some((0usize,500u32)));
            }
            if t>=3000000000{
                assert forall |i:int| 0<=i<rows.len() implies alpha(#[trigger] rows[i],t,opaque@)==0 by{
                    assert(i==0 || i==1);
                }
            }
            if !cover && 2000000000<=t<3000000000{
                assert(opaque[0]@==rows[1].unwrap().2@);
                assert(alpha(rows[1],t,opaque@)==1000);
                assert(v.is_some() && v.unwrap().0==1);
                assert(v==Some((1usize,1000u32)));
            }
            assert(cover || t>=3000000000 ==> v.is_none());
        }
    }
    fn label_switch(){
        let early=blend(3180000000,3000000000,None,true,true);
        let late=blend(3450000000,3000000000,None,true,true);
        assert(early.previous_label && early.opacity<200 && early.old==500 && early.new==500);
        assert(!late.previous_label && late.opacity==1000 && late.old==0 && late.new==1000);
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    fn two_cuts(gap:bool) {
        let first=Part{start_ns:0,end_ns:600000000,frames:12};
        let second=Part{start_ns:if gap{1000000000}else{600000000},end_ns:1600000000,frames:12};
        let parts:&[Part]=&[first,second];
        let r=Rate(20,1);
        proof{
            reveal_with_fuel(prefix,4);
            assert forall |i:int| 0<=i && i+1<parts.len() implies #[trigger] possible(parts@,i,r,true) by {assert(i==0);}
        }
        let joins=plan(parts,r,true).unwrap();
        assert(joins.len()==1 && join(parts@,0,r,true,joins@[0]));
        assert(joins@[0].cut+second.frames==24);
        if gap {
            assert(editing::camera_goal(true,600000000,1000000000,20,1)==3) by(compute);
            assert(joins@[0].blend.is_some());
            let (pad,begin,span)=joins[0].blend.unwrap();
            assert(pad==3 && begin==9 && span==6);
            assert(joins@[0].blend==Some((3usize,9usize,6usize)));
            let start=offset(9,r);
            let span=offset(6,r);
            assert(start==Some(450000000i64) && span==Some(300000000i64));
        }else{assert(joins@[0].blend.is_none());}
    }
}
