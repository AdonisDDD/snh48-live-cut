//! Compile clip inputs and filters without accepting arbitrary filter fragments.
use super::{
    Rate,
    audio::Level,
    editing::{CameraJoin, Part},
    mixing,
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn digits(n:nat,w:nat)->Seq<char>
        decreases n+w
    {
        let prefix=if n>=10 || w>1 {digits(n/10,if w>1{(w-1) as nat}else{0nat})}else{Seq::empty()};
        prefix.push((48+n%10) as char)
    }
    pub open spec fn dec(n:int)->Seq<char>{digits(n as nat,0)}
    pub open spec fn sec(t:int)->Seq<char>{dec(t/1000000000)+seq!['.']+digits((t%1000000000) as nat,9)}
    pub open spec fn ratio(a:int,b:int)->Seq<char>{dec(a)+seq!['/']+dec(b)}
    pub open spec fn fps(r:Rate)->Seq<char>{ratio(r.0 as int,r.1 as int)}
    pub open spec fn tb(r:Rate)->Seq<char>{ratio(r.1 as int,r.0 as int)}
    pub open spec fn ticks(f:int,r:Rate)->int{(f*r.1*1000000000+r.0/2)/(r.0 as int)}
    pub open spec fn us(n:int)->Seq<char>{dec(n)+"us"@}
    pub open spec fn span(p:Part)->int{p.end_ns/1000-(p.start_ns+999)/1000}
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==digits(n as nat,w as nat)))]
fn number(n: u64, w: u8) -> String {
    decimal(n as u128, w)
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==digits(n as nat,w as nat),decreases n+w))]
pub(super) fn decimal(n: u128, w: u8) -> String {
    let mut s = if n >= 10 || w > 1 {
        decimal(n / 10, w.saturating_sub(1))
    } else {
        String::new()
    };
    s.push((48 + (n % 10) as u8) as char);
    s
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r@==if n<0 {seq!['-']+dec(-(n as int))}else{dec(n as int)}))]
pub fn integer(n: i64) -> String {
    let mut id = String::new();
    let magnitude = if n < 0 {
        id.push('-');
        -(n as i128)
    } else {
        n as i128
    };
    id.push_str(&decimal(magnitude as u128, 0));
    id
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==sec(t as int)))]
pub fn seconds(t: u64) -> String {
    let mut s = number(t / 1_000_000_000, 0);
    s.push('.');
    s.push_str(&number(t % 1_000_000_000, 9));
    s
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==ratio(a as int,b as int)))]
fn rational(a: u32, b: u32) -> String {
    let mut s = number(a as u64, 0);
    s.push('/');
    s.push_str(&number(b as u64, 0));
    s
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==us(n as int)))]
fn micros(n: u64) -> String {
    let mut s = number(n, 0);
    s.push_str("us");
    s
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Input {
    pub start: String,
    pub length: String,
}
#[cfg_attr(verus_keep_ghost,verus_spec(q=>ensures
    q.is_some()==(p.start_ns>=0 && p.start_ns+50000000<=p.end_ns),
    q.is_some() ==> q.unwrap().start@==us((p.start_ns+999)/1000) && q.unwrap().length@==us(span(*p))))]
pub fn input(p: &Part) -> Option<Input> {
    let (a, b) = super::media_window(p.start_ns, p.end_ns)?;
    Some(Input {
        start: micros(a as u64),
        length: micros(b as u64),
    })
}
#[cfg(verus_keep_ghost)]
verus! {
    use super::boundary::prefix;
    pub open spec fn joined(p:Seq<Part>,n:int)->bool{
        &&& 0<n<=p.len()
        &&& forall |k:int| 0<k<n ==> p[k-1].end_ns==(#[trigger] p[k]).start_ns
    }
    pub open spec fn maximal(p:Seq<Part>,n:int)->bool{
        joined(p,n) && (n==p.len() || p[n-1].end_ns!=p[n].start_ns)
    }
    pub open spec fn unmeasurable(p:Seq<Part>,n:int,r:Rate)->bool{
        let frames=prefix(p,n as nat);
        &&& joined(p,n)
        &&& (p[n-1].frames==0 || frames>usize::MAX ||
            (maximal(p,n) && (p[0].start_ns<0 || p[0].start_ns+50000000>p[n-1].end_ns ||
                r.0==0 || r.1==0 || !(0<ticks(frames,r)<=i64::MAX))))
    }
    pub open spec fn measured(p:Seq<Part>,r:Rate,m:Meter)->bool{
        let n=m.count as int;
        let frames=prefix(p,n as nat);
        let ns=ticks(frames,r);
        let length=us(m.end_ns/1000-(m.start_ns+999)/1000);
        &&& maximal(p,n) && 0<frames<=usize::MAX && r.0>0 && r.1>0 && 0<ns<=i64::MAX
        &&& forall |k:int| 0<=k<n ==> (#[trigger] p[k]).frames>0
        &&& m.start_ns==p[0].start_ns && m.end_ns==p[n-1].end_ns
        &&& m.start_ns>=0 && m.start_ns+50000000<=m.end_ns
        &&& m.input.start@==us((m.start_ns+999)/1000) && m.input.length@==length
        &&& m.filter@=="atrim=duration="@+length+",aresample=48000,apad,atrim=duration="@+
            sec(ns)+",ebur128=peak=true:framelog=verbose"@
    }
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Meter {
    pub count: usize,
    pub start_ns: i64,
    pub end_ns: i64,
    pub input: Input,
    pub filter: String,
}
// One EBU measurement for a maximal prefix of touching parts, on the
// same rational frame clock as sound(). The caller advances by count.
#[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures
    o.is_some() ==> measured(p@,r,o.unwrap()),
    o.is_none() ==> p.len()==0 || exists |n:int| #[trigger] unmeasurable(p@,n,r)))]
pub fn meter(p: &[Part], r: Rate) -> Option<Meter> {
    if p.is_empty() {
        return None;
    }
    let mut count = 0usize;
    let mut frames = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        p.len()>0,count<=p.len(),frames==prefix(p@,count as nat),
        count>0 ==> frames>0 && joined(p@,count as int),
        forall |k:int| 0<=k<count ==> (#[trigger] p[k]).frames>0,
        decreases p.len()-count))]
    while count < p.len() && (count == 0 || p[count - 1].end_ns == p[count].start_ns) {
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal_with_fuel(prefix,2);
            assert(prefix(p@,(count+1) as nat)==frames+p[count as int].frames);
            assert(joined(p@,count+1));
        }
        let Some(total) = super::extend(frames, p[count].frames) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(unmeasurable(p@,count+1,r));}
            return None;
        };
        frames = total;
        count += 1;
    }
    let start_ns = p[0].start_ns;
    let end_ns = p[count - 1].end_ns;
    let part = Part {
        start_ns,
        end_ns,
        frames,
    };
    let (Some(input), Some(t)) = (input(&part), mixing::offset(frames, r)) else {
        #[cfg(verus_keep_ghost)]
        proof! {assert(unmeasurable(p@,count as int,r));}
        return None;
    };
    if t <= 0 {
        #[cfg(verus_keep_ghost)]
        proof! {assert(unmeasurable(p@,count as int,r));}
        return None;
    }
    let mut filter = String::new();
    filter.push_str("atrim=duration=");
    filter.push_str(&input.length);
    filter.push_str(",aresample=48000,apad,atrim=duration=");
    filter.push_str(&seconds(t as u64));
    filter.push_str(",ebur128=peak=true:framelog=verbose");
    Some(Meter {
        count,
        start_ns,
        end_ns,
        input,
        filter,
    })
}
impl Meter {
    #[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures
        o.is_some()==(success && self.count>0 && old(levels).len()+self.count<=total &&
            super::audio::readings(stderr@).is_some()),
        o.is_none() ==> final(levels)@==old(levels)@,
        o.is_some() ==> ({
            let (l,p,v)=o.unwrap();
            let duration=self.end_ns-self.start_ns;
            &&& super::audio::readings(stderr@)==Some((l,p))
            &&& v.gain==super::audio::gain(l as int,p as int,duration)
            &&& v.limit==(p+v.gain>=-15 && duration>=100000000)
            &&& duration<1000000000 ==> v.gain<=0
            &&& old(levels).len()<final(levels).len()==old(levels).len()+self.count<=total
            &&& final(levels)@.take(old(levels).len() as int)==old(levels)@
            &&& forall |k:int| old(levels).len()<=k<final(levels).len() ==>
                #[trigger] final(levels)@[k]==v
        })))]
    pub fn accept(
        &self,
        success: bool,
        stderr: &[u8],
        total: usize,
        levels: &mut Vec<Level>,
    ) -> Option<(i32, i32, Level)> {
        if !success || self.count == 0 || levels.len() > total || self.count > total - levels.len()
        {
            return None;
        }
        let result = super::audio::measure(stderr, self.start_ns, self.end_ns)?;
        let end = levels.len() + self.count;
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant
            old(levels).len()<=levels.len()<=end,total>=end,
            end==old(levels).len()+self.count,
            levels@.take(old(levels).len() as int)==old(levels)@,
            forall |k:int| old(levels).len()<=k<levels.len() ==> #[trigger] levels@[k]==result.2,
            decreases end-levels.len()))]
        while levels.len() < end {
            levels.push(result.2);
            #[cfg(verus_keep_ghost)]
            proof! {assert(levels@.take(old(levels).len() as int) =~= old(levels)@);}
        }
        Some(result)
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(a=>ensures a@==seq!["-hide_banner","-nostats","-v","info"]))]
    pub fn logging(&self) -> [&'static str; 4] {
        ["-hide_banner", "-nostats", "-v", "info"]
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(a=>ensures a[4]@==self.filter@,
        a@==seq!["-map","0:a:0","-vn","-af",a[4],"-f","null","-"]))]
    pub fn args(&self) -> [&str; 8] {
        [
            "-map",
            "0:a:0",
            "-vn",
            "-af",
            self.filter.as_str(),
            "-f",
            "null",
            "-",
        ]
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn canvas(w:u32,h:u32)->Seq<char>{
        let size=dec(w as int)+seq![':']+dec(h as int);
        "scale="@+size+":force_original_aspect_ratio=decrease:force_divisible_by=2,pad="@+
        size+":(ow-iw)/2:(oh-ih)/2,setsar=1"@
    }
    pub open spec fn image(limit:Seq<char>,f:int,r:Rate,w:u32,h:u32)->Seq<char>{
        "trim=duration="@+limit+",setpts=PTS-STARTPTS,tpad=stop_mode=clone:stop=2,fps="@+fps(r)+seq![',']+
        canvas(w,h)+",trim=end_frame="@+dec(f)+",settb="@+tb(r)+",setpts=N"@
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==canvas(w,h)))]
pub fn fit(w: u32, h: u32) -> String {
    let mut size = number(w as u64, 0);
    size.push(':');
    size.push_str(&number(h as u64, 0));
    let mut s = String::new();
    s.push_str("scale=");
    s.push_str(&size);
    s.push_str(":force_original_aspect_ratio=decrease:force_divisible_by=2,pad=");
    s.push_str(&size);
    s.push_str(":(ow-iw)/2:(oh-ih)/2,setsar=1");
    s
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==image(limit@,frames as int,r,w,h)))]
pub fn camera(limit: &str, frames: usize, r: Rate, w: u32, h: u32) -> String {
    let mut s = String::new();
    s.push_str("trim=duration=");
    s.push_str(limit);
    s.push_str(",setpts=PTS-STARTPTS,tpad=stop_mode=clone:stop=2,fps=");
    s.push_str(&rational(r.0, r.1));
    s.push(',');
    s.push_str(&fit(w, h));
    s.push_str(",trim=end_frame=");
    s.push_str(&number(frames as u64, 0));
    s.push_str(",settb=");
    s.push_str(&rational(r.1, r.0));
    s.push_str(",setpts=N");
    s
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn short(t:int,cap:int)->int {if t/3<cap{t/3}else{cap}}
    pub open spec fn audio(limit:Seq<char>,t:int,l:Level,enter:bool,exit:bool)->Seq<char>{
        let fade=short(t,75000000);
        "atrim=duration="@+limit+",aresample=48000,apad,atrim=duration="@+sec(t)+",asetpts=PTS-STARTPTS"@+
        super::audio::graph(l.gain as int,l.limit)+
        (if enter{",afade=t=in:d="@+sec(short(t,45000000))}else{Seq::empty()})+
        (if exit{",afade=t=out:st="@+sec(t-fade)+":d="@+sec(fade)}else{Seq::empty()})
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==audio(limit@,t as int,l,enter,exit)))]
fn audio_track(limit: &str, t: u64, l: Level, enter: bool, exit: bool) -> String {
    let mut s = String::new();
    s.push_str("atrim=duration=");
    s.push_str(limit);
    s.push_str(",aresample=48000,apad,atrim=duration=");
    s.push_str(&seconds(t));
    s.push_str(",asetpts=PTS-STARTPTS");
    s.push_str(&l.filter());
    if enter {
        s.push_str(",afade=t=in:d=");
        s.push_str(&seconds(if t / 3 < 45_000_000 {
            t / 3
        } else {
            45_000_000
        }));
    }
    if exit {
        let fade = if t / 3 < 75_000_000 {
            t / 3
        } else {
            75_000_000
        };
        s.push_str(",afade=t=out:st=");
        s.push_str(&seconds(t - fade));
        s.push_str(":d=");
        s.push_str(&seconds(fade));
    }
    s
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn playable(s:Seq<Part>,i:int,r:Rate)->bool{
        let p=s[i];
        &&& 0<=i<s.len() && r.0>0 && r.1>0 && p.frames>0
        &&& p.start_ns>=0 && p.start_ns+50000000<=p.end_ns
        &&& 0<ticks(p.frames as int,r)<=i64::MAX
    }
    pub open spec fn track(s:Seq<Part>,i:int,r:Rate,l:Level)->Seq<char>{
        let p=s[i];
        audio(us(span(p)),ticks(p.frames as int,r),l,i==0||s[i-1].end_ns!=p.start_ns,
            i+1==s.len()||s[i+1].start_ns!=p.end_ns)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures o.is_some()==playable(s@,i as int,r),
    o.is_some() ==> o.unwrap()@==track(s@,i as int,r,l)))]
pub fn sound(s: &[Part], i: usize, r: Rate, l: Level) -> Option<String> {
    if i >= s.len() || s[i].frames == 0 {
        return None;
    }
    let p = &s[i];
    let t = mixing::offset(p.frames, r)?;
    if t <= 0 {
        return None;
    }
    let input = input(p)?;
    Some(audio_track(
        &input.length,
        t as u64,
        l,
        i == 0 || s[i - 1].end_ns != p.start_ns,
        i + 1 == s.len() || s[i + 1].start_ns != p.end_ns,
    ))
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn label(tag:&str,i:int)->Seq<char>{seq!['[']+tag@+dec(i)+seq![']']}
    pub open spec fn prior(i:int)->Seq<char>{if i==0{"[v0]"@}else{label("mix",i-1)}}
    pub open spec fn printable(j:CameraJoin,r:Rate)->bool{
        j.blend.is_some() ==> r.0>0 && r.1>0 && ticks(j.blend.unwrap().1 as int,r)<=i64::MAX &&
            ticks(j.blend.unwrap().2 as int,r)<=i64::MAX
    }
    pub open spec fn splice(j:CameraJoin,i:int,r:Rate)->Seq<char>{
        let clock=",settb="@+tb(r)+",setpts=N"@;
        let next=label("v",i+1);
        let end=label("mix",i)+seq![';'];
        match j.blend{
            None=>prior(i)+next+"concat=n=2:v=1:a=0"@+clock+",fps="@+fps(r)+end,
            Some((pad,begin,width))=>{
                let tail=label("tail",i);
                let head=label("head",i);
                prior(i)+"tpad=stop_mode=clone:stop="@+dec(pad as int)+clock+tail+seq![';']+
                next+"tpad=start_mode=clone:start="@+dec(pad as int)+clock+head+seq![';']+
                tail+head+"xfade=transition=fade:duration="@+sec(ticks(width as int,r))+
                ":offset="@+sec(ticks(begin as int,r))+clock+end
            }
        }
    }
    pub open spec fn links(q:Seq<CameraJoin>,n:nat,r:Rate)->Seq<char> decreases n{
        if n==0 {Seq::empty()}else{links(q,(n-1) as nat,r)+splice(q[n-1],n-1,r)}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==label(tag,i as int)))]
fn tag_id(tag: &str, i: usize) -> String {
    let mut s = String::new();
    s.push('[');
    s.push_str(tag);
    s.push_str(&number(i as u64, 0));
    s.push(']');
    s
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==prior(i as int)))]
fn current(i: usize) -> String {
    if i == 0 {
        let mut s = String::new();
        s.push_str("[v0]");
        s
    } else {
        tag_id("mix", i - 1)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(o=>requires i<usize::MAX,
    ensures o.is_some()==printable(*j,r),o.is_some() ==> o.unwrap()@==splice(*j,i as int,r)))]
fn connection(j: &CameraJoin, i: usize, r: Rate) -> Option<String> {
    let mut s = current(i);
    let next = tag_id("v", i + 1);
    let mut clock = String::new();
    clock.push_str(",settb=");
    clock.push_str(&rational(r.1, r.0));
    clock.push_str(",setpts=N");
    if let Some((frames, begin, overlap)) = j.blend {
        let offset = mixing::offset(begin, r)?;
        let duration = mixing::offset(overlap, r)?;
        let pad = number(frames as u64, 0);
        let tail = tag_id("tail", i);
        let head = tag_id("head", i);
        s.push_str("tpad=stop_mode=clone:stop=");
        s.push_str(&pad);
        s.push_str(&clock);
        s.push_str(&tail);
        s.push(';');
        s.push_str(&next);
        s.push_str("tpad=start_mode=clone:start=");
        s.push_str(&pad);
        s.push_str(&clock);
        s.push_str(&head);
        s.push(';');
        s.push_str(&tail);
        s.push_str(&head);
        s.push_str("xfade=transition=fade:duration=");
        s.push_str(&seconds(duration as u64));
        s.push_str(":offset=");
        s.push_str(&seconds(offset as u64));
        s.push_str(&clock);
    } else {
        s.push_str(&next);
        s.push_str("concat=n=2:v=1:a=0");
        s.push_str(&clock);
        s.push_str(",fps=");
        s.push_str(&rational(r.0, r.1));
    }
    s.push_str(&tag_id("mix", i));
    s.push(';');
    Some(s)
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn video(q:Seq<CameraJoin>,r:Rate,x:u32,y:u32)->Seq<char>{
        links(q,q.len(),r)+prior(q.len() as int)+
        "format=yuv420p[portrait];[paper][portrait]overlay="@+dec(x as int)+seq![':']+dec(y as int)+":shortest=1[out]"@
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures
    o.is_some()==(forall |k:int|0<=k<q.len() ==> #[trigger] printable(q[k],r)),
    o.is_some() ==> o.unwrap()@==video(q@,r,x,y)))]
fn overlay(q: &[CameraJoin], r: Rate, x: u32, y: u32) -> Option<String> {
    let mut s = String::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=q.len(),s@==links(q@,i as nat,r),
        forall |k:int|0<=k<i ==> #[trigger] printable(q[k],r), decreases q.len()-i))]
    while i < q.len() {
        let Some(edge) = connection(&q[i], i, r) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!printable(q[i as int],r));}
            return None;
        };
        s.push_str(&edge);
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(links,2);assert(s@==links(q@,(i+1) as nat,r));}
        i += 1;
    }
    s.push_str(&current(i));
    s.push_str("format=yuv420p[portrait];[paper][portrait]overlay=");
    s.push_str(&number(x as u64, 0));
    s.push(':');
    s.push_str(&number(y as u64, 0));
    s.push_str(":shortest=1[out]");
    Some(s)
}

type Rect = Option<[u32; 4]>;
#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::opaque]
    pub open spec fn unit(p:Seq<Part>,i:int,r:Rate,l:Level,v:Rect)->Seq<char>{
        let index=seq!['[']+dec(i);
        let picture=match v{
            None=>Seq::empty(),
            Some(a)=>index+":V:0]"@+image(us(span(p[i])),p[i].frames as int,r,a[2],a[3])+label("v",i)+seq![';']
        };
        picture+index+":a:0]"@+track(p,i,r,l)+label("a",i)+seq![';']
    }
    pub open spec fn units(p:Seq<Part>,n:nat,r:Rate,l:Seq<Level>,v:Rect)->Seq<char> decreases n {
        if n==0{Seq::empty()}else{units(p,(n-1) as nat,r,l,v)+unit(p,n-1,r,l[n-1],v)}
    }
    pub open spec fn labels(n:nat)->Seq<char> decreases n {
        if n==0{Seq::empty()}else{labels((n-1) as nat)+label("a",n-1)}
    }
    pub open spec fn base(p:Seq<Part>,r:Rate,l:Seq<Level>,v:Rect)->Seq<char>{
        let n=p.len();
        units(p,n,r,l,v)+labels(n)+"concat=n="@+dec(n as int)+":v=0:a=1[sound];["@+
            dec(n as int)+":v]format=yuv420p[paper];"@
    }
    pub open spec fn valid(p:Seq<Part>,r:Rate,l:Seq<Level>)->bool{
        &&& p.len()>0 && p.len()==l.len()
        &&& forall |i:int|0<=i<p.len() ==> #[trigger] playable(p,i,r)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures o.is_some()==playable(p@,i as int,r),
    o.is_some() ==> o.unwrap()@==unit(p@,i as int,r,l,v)))]
fn segment(p: &[Part], i: usize, r: Rate, l: Level, v: Rect) -> Option<String> {
    #[cfg(verus_keep_ghost)]
    proof! {reveal(unit);}
    let mut s = String::new();
    let filter = sound(p, i, r, l)?;
    let mut index = String::new();
    index.push('[');
    index.push_str(&number(i as u64, 0));
    if let Some([_, _, w, h]) = v {
        let limit = input(&p[i])?;
        s.push_str(&index);
        s.push_str(":V:0]");
        s.push_str(&camera(&limit.length, p[i].frames, r, w, h));
        s.push_str(&tag_id("v", i));
        s.push(';');
    }
    s.push_str(&index);
    s.push_str(":a:0]");
    s.push_str(&filter);
    let tag = tag_id("a", i);
    s.push_str(&tag);
    s.push(';');
    Some(s)
}
#[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures o.is_some()==valid(p@,r,l@),
    o.is_some() ==> o.unwrap()@==base(p@,r,l@,v)))]
fn sources(p: &[Part], r: Rate, l: &[Level], v: Rect) -> Option<String> {
    if p.is_empty() || p.len() != l.len() {
        return None;
    }
    let mut s = String::new();
    let mut a = String::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=p.len(),p.len()==l.len(),p.len()>0,
        s@==units(p@,i as nat,r,l@,v),a@==labels(i as nat),
        forall |k:int|0<=k<i ==> #[trigger] playable(p@,k,r),decreases p.len()-i))]
    while i < p.len() {
        let Some(track) = segment(p, i, r, l[i], v) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!playable(p@,i as int,r));}
            return None;
        };
        s.push_str(&track);
        a.push_str(&tag_id("a", i));
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal_with_fuel(units,2);reveal_with_fuel(labels,2);
            assert(s@==units(p@,(i+1) as nat,r,l@,v));
            assert(a@==labels((i+1) as nat));
        }
        i += 1;
    }
    let count = number(i as u64, 0);
    s.push_str(&a);
    s.push_str("concat=n=");
    s.push_str(&count);
    s.push_str(":v=0:a=1[sound];[");
    s.push_str(&count);
    s.push_str(":v]format=yuv420p[paper];");
    Some(s)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn planned(p:Seq<Part>,q:Seq<CameraJoin>,r:Rate)->bool{
        &&& q.len()+1==p.len()
        &&& forall |k:int|0<=k<q.len() ==> #[trigger] mixing::join(p,k,r,true,q[k])
    }
    pub open spec fn compiled(p:Seq<Part>,r:Rate,l:Seq<Level>,v:Rect,g:Seq<char>)->bool{
        &&& valid(p,r,l)
        &&& match v{
            None=>g==base(p,r,l,v)+"[paper]null[out]"@,
            Some(a)=>exists |q:Seq<CameraJoin>| #[trigger] planned(p,q,r) &&
                (forall |k:int|0<=k<q.len() ==> #[trigger] printable(q[k],r)) &&
                g==base(p,r,l,v)+video(q,r,a[0],a[1])
        }
    }
    pub open spec fn impossible(p:Seq<Part>,r:Rate)->bool{
        ||| exists |k:int|0<=k && k+1<p.len() && !#[trigger] mixing::possible(p,k,r,true)
        ||| exists |q:Seq<CameraJoin>| #[trigger] planned(p,q,r) &&
            exists |k:int|0<=k<q.len() && !#[trigger] printable(q[k],r)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures
    o.is_some() ==> compiled(p@,r,l@,v,o.unwrap()@),
    o.is_none() ==> !valid(p@,r,l@) || (v.is_some() && impossible(p@,r))))]
fn filters(p: &[Part], r: Rate, l: &[Level], v: Rect) -> Option<String> {
    let mut graph = sources(p, r, l, v)?;
    if let Some([x, y, _, _]) = v {
        let q = mixing::plan(p, r, true)?;
        #[cfg(verus_keep_ghost)]
        proof! {assert(planned(p@,q@,r));}
        let end = overlay(&q, r, x, y)?;
        graph.push_str(&end);
    } else {
        graph.push_str("[paper]null[out]");
    }
    Some(graph)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Command {
    pub graph: String,
    pub time_base: String,
    pub scale: String,
}
#[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures
    o.is_some() ==> compiled(p@,r,l@,v,o.unwrap().graph@) &&
        o.unwrap().time_base@==dec(r.1 as int)+seq![':']+dec(r.0 as int) &&
        o.unwrap().scale@==dec(r.0 as int),
    o.is_none() ==> !valid(p@,r,l@) || (v.is_some() && impossible(p@,r))))]
pub fn compile(p: &[Part], r: Rate, l: &[Level], v: Rect) -> Option<Command> {
    let graph = filters(p, r, l, v)?;
    let scale = number(r.0 as u64, 0);
    let mut time_base = number(r.1 as u64, 0);
    time_base.push(':');
    time_base.push_str(&scale);
    Some(Command {
        graph,
        time_base,
        scale,
    })
}
impl Command {
    #[cfg_attr(verus_keep_ghost,verus_spec(a=>ensures
        a[1]@==self.graph@,a[9]@==self.time_base@,a[11]@==self.scale@,
        a@==seq!["-filter_complex", a[1],"-map","[out]","-map","[sound]",
        "-c:v","libx264","-enc_time_base:v",a[9],"-video_track_timescale",
        a[11],"-fps_mode:v","passthrough","-preset","veryfast","-crf","17",
        "-pix_fmt","yuv420p","-c:a","aac","-b:a","192k","-movflags","+faststart"]))]
    pub fn args(&self) -> [&str; 26] {
        [
            "-filter_complex",
            self.graph.as_str(),
            "-map",
            "[out]",
            "-map",
            "[sound]",
            "-c:v",
            "libx264",
            "-enc_time_base:v",
            self.time_base.as_str(),
            "-video_track_timescale",
            self.scale.as_str(),
            "-fps_mode:v",
            "passthrough",
            "-preset",
            "veryfast",
            "-crf",
            "17",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "192k",
            "-movflags",
            "+faststart",
        ]
    }
}
impl Input {
    #[cfg_attr(verus_keep_ghost,verus_spec(a=>ensures a[1]@==self.start@,a[3]@==self.length@,
        a@==seq!["-ss",a[1],"-t",a[3],"-protocol_whitelist","file","-i"]))]
    pub fn args(&self) -> [&str; 7] {
        [
            "-ss",
            self.start.as_str(),
            "-t",
            self.length.as_str(),
            "-protocol_whitelist",
            "file",
            "-i",
        ]
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==fps(r)))]
pub fn framerate(r: Rate) -> String {
    rational(r.0, r.1)
}
#[cfg_attr(verus_keep_ghost,verus_spec(a=>ensures a@==seq!["-f","rawvideo","-pixel_format","rgba",
    "-video_size","1920x1080","-framerate",rate,"-i","pipe:0"]))]
pub fn raw(rate: &str) -> [&str; 10] {
    [
        "-f",
        "rawvideo",
        "-pixel_format",
        "rgba",
        "-video_size",
        "1920x1080",
        "-framerate",
        rate,
        "-i",
        "pipe:0",
    ]
}
