//! Instructions for one immutable painter, shared by calibration and output.
use super::motion::{FrameKey, Motion, Visible, same_frame};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct TextArea {
    pub center: (u32, u32),
    pub width: u32,
    pub height: u32,
    pub size: u32,
    pub color: String,
}

// Each bar overwrites only its own run in a 1920 x 1080 premultiplied RGBA
// surface. A solid color requires opaque alpha even on transparent artwork.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn writable(n:int,y:int,x:int,w:int)->bool{
        n==1920*1080*4 && 0<=y<1080 && 0<=x && w>0 && x+w<=1920
    }
    pub open spec fn pixel(before:Seq<u8>,start:int,end:int,rgb:[u8;3],k:int)->u8{
        if start<=k<end{
            if k%4==3{255u8}else{rgb[k%4]}
        }else{before[k]}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==writable(old(buf)@.len() as int,y as int,x as int,w as int),
    final(buf)@.len()==old(buf)@.len(),!r ==> final(buf)@==old(buf)@,
    r ==> forall |k:int| 0<=k<old(buf)@.len() ==> #[trigger] final(buf)@[k]==
        pixel(old(buf)@,4*(y*1920+x),4*(y*1920+x+w),rgb,k)))]
pub fn wave_row(buf: &mut [u8], y: usize, x: usize, w: usize, rgb: [u8; 3]) -> bool {
    if buf.len() != 1920 * 1080 * 4 || !super::rectangle(x, y, w, 1) {
        return false;
    }
    let start = (y * 1920 + x) * 4;
    let end = start + 4 * w;
    let mut i = start;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        start<=i<=end<=buf.len(),i%4==0,end%4==0,
        buf@.len()==old(buf)@.len(),
        forall |k:int| 0<=k<buf.len() ==> #[trigger] buf@[k]==pixel(old(buf)@,start as int,i as int,rgb,k),
        decreases end-i))]
    while i < end {
        buf[i] = rgb[0];
        buf[i + 1] = rgb[1];
        buf[i + 2] = rgb[2];
        buf[i + 3] = 255;
        i += 4;
    }
    true
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(i*total<frame*count)))]
pub fn elapsed(i: usize, total: usize, frame: usize, count: usize) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(i*total<=340282366920938463463374607431768211455) by(nonlinear_arith)
            requires i<=18446744073709551615,total<=18446744073709551615;
        assert(frame*count<=340282366920938463463374607431768211455) by(nonlinear_arith)
            requires frame<=18446744073709551615,count<=18446744073709551615;
    }
    i as u128 * (total as u128) < frame as u128 * (count as u128)
}
#[cfg_attr(verus_keep_ghost,verus_spec(key=>ensures
    key.index==index,key.effect==effect,key.band==band,key.motion@==motion@,
    key.step<=steps.len(),index.is_none() ==> key.step==0,
    (key.step==0)==key.active.is_none(),
    key.step>0 ==> index.is_some() && steps[key.step-1].0<=at &&
        key.active==Some((steps[key.step-1].1,steps[key.step-1].2)),
    index.is_some() ==> forall |k:int| key.step<=k<steps.len() ==> (#[trigger] steps[k]).0>at))]
pub fn instruction(
    index: Option<usize>,
    steps: &[(i64, usize, usize)],
    at: i64,
    effect: Motion,
    band: Option<Visible>,
    motion: Vec<u8>,
) -> FrameKey {
    let step = if index.is_some() {
        super::editing::phrase_cursor(steps, at)
    } else {
        0
    };
    let active = if step > 0 {
        let (_, start, end) = steps[step - 1];
        Some((start, end))
    } else {
        None
    };
    FrameKey {
        index,
        step,
        active,
        effect,
        band,
        motion,
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn agrees(a:FrameKey,b:FrameKey)->bool{
        a.index==b.index && a.step==b.step && a.active==b.active && a.effect==b.effect &&
        a.band==b.band && a.motion@==b.motion@
    }
}
// Invalidate before modifying any pixels. A failed draw must never leave
// the preceding key on a partially overwritten raster.
#[cfg_attr(verus_keep_ghost,verus_spec(draw=>ensures
    !draw==(old(cache).is_some() && agrees(old(cache).unwrap(),*key)),
    draw ==> final(cache).is_none(),!draw ==> *final(cache)==*old(cache)))]
pub fn prepare(cache: &mut Option<FrameKey>, key: &FrameKey) -> bool {
    let hit = match &*cache {
        Some(old) => same_frame(old, key),
        None => false,
    };
    if hit {
        return false;
    }
    *cache = None;
    true
}
#[cfg(verus_keep_ghost)]
verus! {
    fn failed_draw(prior:FrameKey,attempt:FrameKey,retry:FrameKey){
        let mut last=Some(prior);
        let changed=prepare(&mut last,&attempt);
        let repaint=prepare(&mut last,&retry);
        assert(changed ==> repaint);
        assert(!repaint ==> agrees(attempt,retry));
    }
    pub open spec fn lists(a:Seq<Option<&str>>,name:&str)->bool{
        exists |k:int|0<=k<a.len() && #[trigger] a[k].is_some() && a[k].unwrap()@==name@
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==lists(a@,name)))]
pub fn registered(a: &[Option<&str>], name: &str) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),
        forall |k:int|0<=k<i && #[trigger] a[k].is_some() ==> a[k].unwrap()@!=name@,
        decreases a.len()-i))]
    while i < a.len() {
        let entry = a[i];
        if matches!(entry,Some(s) if s==name) {
            return true;
        }
        i += 1;
    }
    false
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Probe {
    pub marked: bool,
    pub frames: Vec<(usize, i64)>,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn samples()->Seq<usize>{seq![1usize,7,11,18,28,41,44,47,51,55]}
}
#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.marked==(lists(motion@,name) && lists(marks@,name)),
    p.frames.len()==(if lists(motion@,name){10int}else{0int}),
    forall |i:int|0<=i<p.frames.len() ==> (#[trigger] p.frames[i]).0==samples()[i] &&
        p.frames[i].1==samples()[i]*50000000+25000000 && 0<p.frames[i].1<4000000000))]
pub fn calibration(name: &str, motion: &[Option<&str>], marks: &[Option<&str>]) -> Probe {
    let mut frames = Vec::new();
    if !registered(motion, name) {
        return Probe {
            marked: false,
            frames,
        };
    }
    let ids = [1usize, 7, 11, 18, 28, 41, 44, 47, 51, 55];
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=10,i==frames.len(),ids@==samples(),
        forall |j:int|0<=j<i ==> (#[trigger] frames[j]).0==samples()[j] &&
        frames[j].1==samples()[j]*50000000+25000000 && 0<frames[j].1<4000000000,decreases 10-i))]
    while i < 10 {
        let f = ids[i];
        #[cfg(verus_keep_ghost)]
        proof! {assert(f<80);}
        frames.push((f, f as i64 * 50_000_000 + 25_000_000));
        i += 1;
    }
    Probe {
        marked: registered(marks, name),
        frames,
    }
}
