//! Exact VOD accounting on nonempty, trimmed lines.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Event {
    Duration(i64),
    Address,
    End,
    Tag,
    Missing,
}
use Event::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Tags<'a> {
    pub duration: &'a [u8],
    pub end: &'a [u8],
    pub invalid: &'a [&'a [u8]],
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
const TAG: u8 = b'#';

#[cfg_attr(verus_keep_ghost,verus_spec(t=>ensures
    t.duration@==seq![35u8,69,88,84,73,78,70,58],
    t.end@==seq![35u8,69,88,84,45,88,45,69,78,68,76,73,83,84],
    t.invalid.len()==6,
    t.invalid[0]@==seq![35u8,69,88,84,45,88,45,83,84,82,69,65,77,45,73,78,70],
    t.invalid[1]@==seq![35u8,69,88,84,45,88,45,71,65,80],
    t.invalid[2]@==seq![35u8,69,88,84,45,88,45,83,75,73,80],
    t.invalid[3]@==t.end@,
    t.invalid[4]@==seq![35u8,69,88,84,73,78,70],
    t.invalid[5]@==seq![35u8,69,88,84,77,51,85]))]
pub fn tags() -> Tags<'static> {
    Tags {
        duration: &[TAG, b'E', b'X', b'T', b'I', b'N', b'F', b':'],
        end: &[
            TAG, b'E', b'X', b'T', b'-', b'X', b'-', b'E', b'N', b'D', b'L', b'I', b'S', b'T',
        ],
        invalid: &[
            &[
                TAG, b'E', b'X', b'T', b'-', b'X', b'-', b'S', b'T', b'R', b'E', b'A', b'M', b'-',
                b'I', b'N', b'F',
            ],
            &[TAG, b'E', b'X', b'T', b'-', b'X', b'-', b'G', b'A', b'P'],
            &[
                TAG, b'E', b'X', b'T', b'-', b'X', b'-', b'S', b'K', b'I', b'P',
            ],
            &[
                TAG, b'E', b'X', b'T', b'-', b'X', b'-', b'E', b'N', b'D', b'L', b'I', b'S', b'T',
            ],
            &[TAG, b'E', b'X', b'T', b'I', b'N', b'F'],
            &[TAG, b'E', b'X', b'T', b'M', b'3', b'U'],
        ],
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn prefix(s:Seq<u8>,p:Seq<u8>)->bool {super::names::matches_at(s,p,0)}
    pub open spec fn payload(s:Seq<u8>,start:int,stop:int)->bool {
        &&& start<=stop<=s.len()
        &&& stop==s.len() || s[stop]==44
        &&& forall |i:int| start<=i<stop ==> #[trigger] s[i]!=44
    }
    pub open spec fn classified(s:Seq<u8>,t:Tags,r:Event)->bool {
        if prefix(s,t.duration@) {
            exists |stop:int| #[trigger] payload(s,t.duration@.len() as int,stop) &&
                ({let n=super::codec::parsed_ns(s.subrange(t.duration@.len() as int,stop));
                    if n<0 {r==Missing} else {r==Duration(n as i64)}})
        } else if s==t.end@ {r==End}
        else if s.len()==0 || (exists |k:int| 0<=k<t.invalid@.len() && #[trigger] prefix(s,t.invalid@[k]@)) {r==Missing}
        else if s[0]==35 {r==Tag}
        else {r==Address}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures classified(line@,*t,r)))]
pub fn event(line: &[u8], t: &Tags<'_>) -> Event {
    if super::names::at(line, t.duration, 0) {
        let mut i = t.duration.len();
        let mut digits = Vec::new();
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant
            t.duration.len()<=i<=line.len(),prefix(line@,t.duration@),
            digits@==line@.subrange(t.duration.len() as int,i as int),
            forall |k:int| t.duration.len()<=k<i ==> #[trigger] line[k]!=44,
            decreases line.len()-i))]
        while i < line.len() && line[i] != b',' {
            digits.push(line[i]);
            #[cfg(verus_keep_ghost)]
            proof! {assert(digits@ =~= line@.subrange(t.duration.len() as int,i+1));}
            i += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(payload(line@,t.duration.len() as int,i as int));}
        return match super::codec::parse_ns(&digits) {
            Some(n) => Duration(n),
            None => Missing,
        };
    }
    if super::editing::same_bytes(line, t.end) {
        return End;
    }
    if line.is_empty() {
        return Missing;
    }
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant k<=t.invalid.len(),
        !prefix(line@,t.duration@),line@!=t.end@,line.len()>0,
        forall |i:int| 0<=i<k ==> ! #[trigger] prefix(line@,t.invalid@[i]@),
        decreases t.invalid.len()-k))]
    while k < t.invalid.len() {
        if super::names::at(line, t.invalid[k], 0) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(prefix(line@,t.invalid@[k as int]@));
                assert(exists |i:int| 0<=i<t.invalid@.len() && #[trigger] prefix(line@,t.invalid@[i]@));
            }
            return Missing;
        }
        k += 1;
    }
    if line[0] == TAG { Tag } else { Address }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct State {
    pub pending: i64,
    pub segments: usize,
    pub ns: i64,
    pub ended: bool,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn next(s:State,e:Event)->Option<State> {
        if s.ended {None} else {
            match e {
                Duration(t)=>if t>0 && s.pending==0 {Some(State{pending:t,..s})} else {None},
                Address=>if s.pending>0 && s.segments<usize::MAX && s.ns+s.pending<=i64::MAX {
                    Some(State{ns:(s.ns+s.pending) as i64,segments:(s.segments+1) as usize,pending:0,ended:false})
                } else {None},
                End=>if s.pending==0 && s.segments>0 {Some(State{ended:true,..s})} else {None},
                Tag=>Some(s), Missing=>None,
            }
        }
    }
    pub open spec fn read(a:Seq<Event>,i:nat)->Option<State> decreases i {
        if i==0 {Some(State{pending:0,segments:0,ns:0,ended:false})} else {
            let prior=read(a,(i-1) as nat);
            if prior.is_some() { next(prior.unwrap(),a[i-1]) } else {None}
        }
    }
    pub open spec fn accepted(a:Seq<Event>)->bool {
        let s=read(a,a.len());
        s.is_some() && s.unwrap().ended
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==next(s,e),
    r.is_some() && s.ns>=0 ==> r.unwrap().ns>=s.ns,
    r.is_some() && r.unwrap().ended ==> r.unwrap().pending==0 && r.unwrap().segments>0))]
fn step(s: State, e: Event) -> Option<State> {
    if s.ended {
        return None;
    }
    match e {
        Duration(t) if t > 0 && s.pending == 0 => Some(State { pending: t, ..s }),
        Address if s.pending > 0 && s.segments < usize::MAX && s.ns <= i64::MAX - s.pending => {
            Some(State {
                ns: s.ns + s.pending,
                segments: s.segments + 1,
                pending: 0,
                ended: false,
            })
        }
        End if super::complete_playlist(true, s.pending != 0, s.segments) => {
            Some(State { ended: true, ..s })
        }
        Tag => Some(s),
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==accepted(a@),
    r.is_some() ==> r==read(a@,a.len() as nat) && r.unwrap().ns>0 && r.unwrap().segments>0 &&
        r.unwrap().ended && r.unwrap().pending==0))]
pub fn vod(a: &[Event]) -> Option<State> {
    let mut state = Some(State {
        pending: 0,
        segments: 0,
        ns: 0,
        ended: false,
    });
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=a.len(),state==read(a@,i as nat),
            state.is_some() ==> ({
                let s=state.unwrap();
                &&& s.ns>=s.segments
                &&& s.ended ==> s.segments>0 && s.pending==0
            }),
        decreases a.len()-i))]
    while i < a.len() {
        if let Some(s) = state {
            state = step(s, a[i]);
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(state==read(a@,(i+1) as nat)); }
        i += 1;
    }
    if state?.ended { state } else { None }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn token(s:Seq<u8>,t:Tags)->Event{
        choose |e:Event| classified(s,t,e)
    }
    proof fn unique(s:Seq<u8>,t:Tags,x:Event,y:Event)
        requires classified(s,t,x),classified(s,t,y)
        ensures x==y
    {
        if prefix(s,t.duration@){
            let start=t.duration@.len() as int;
            assert forall |a:int,b:int| #[trigger] payload(s,start,a) && #[trigger] payload(s,start,b)
                implies a==b by {
                if a<b {assert(s[a]!=44);}
                if b<a {assert(s[b]!=44);}
            }
        }
    }
    pub open spec fn decoded(s:Seq<&[u8]>,t:Tags)->Seq<Event>{
        Seq::new(s.len(),|i:int|token(s[i]@,t))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(header@=="#EXTM3U"@ && accepted(decoded(lines@,*tags))),
    r.is_some() ==> r==read(decoded(lines@,*tags),lines.len() as nat) &&
        r.unwrap().ns>0 && r.unwrap().segments>0 && r.unwrap().ended && r.unwrap().pending==0))]
pub fn parse(header: &str, lines: &[&[u8]], tags: &Tags<'_>) -> Option<State> {
    if header != "#EXTM3U" {
        return None;
    }
    let mut events = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant events.len()<=lines.len(),
        forall |i:int| 0<=i<events.len() ==> #[trigger] events@[i]==token(lines[i]@,*tags),
        decreases lines.len()-events.len()))]
    while events.len() < lines.len() {
        let bytes = lines[events.len()];
        let x = event(bytes, tags);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(exists |y:Event| classified(bytes@,*tags,y));
            unique(bytes@,*tags,x,token(bytes@,*tags));
        }
        events.push(x);
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(events@ =~= decoded(lines@,*tags));}
    vod(&events)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(actual>0 && expected*1000000000-2000000000<=actual<=expected*1000000000+2000000000)))]
pub fn within_seconds(actual: i64, expected: i64) -> bool {
    let delta = actual as i128 - expected as i128 * 1_000_000_000;
    actual > 0 && (-2_000_000_000..=2_000_000_000).contains(&delta)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(ns>=0),r.is_some() ==> r.unwrap()==(ns+500000)/1000000))]
pub fn millis(ns: i64) -> Option<i64> {
    if ns < 0 {
        return None;
    }
    Some(((ns as i128 + 500_000) / 1_000_000) as i64)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let t=if total/2000<500000000 {500000000int} else if total/2000>4000000000 {4000000000int} else {total/2000};
    r == (actual>0 && total>0 && total-t<=actual<=total+t)
})))]
pub fn matches_duration(total: i64, actual: i64) -> bool {
    if total <= 0 || actual <= 0 {
        return false;
    }
    let tolerance = (total / 2000).clamp(500_000_000, 4_000_000_000);
    actual - total <= tolerance && total - actual <= tolerance
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let t=if total/2000<500000000 {500000000int} else if total/2000>4000000000 {4000000000int} else {total/2000};
    &&& r.is_some()==(actual>0 && total>0 && total-t<=actual<=total+t)
    &&& r.is_some() ==> r.unwrap().0==(actual+500000)/1000000 && r.unwrap().1==(total+500000)/1000000
})))]
pub fn measurements(total: i64, actual: i64) -> Option<(i64, i64)> {
    if !matches_duration(total, actual) {
        return None;
    }
    Some((millis(actual)?, millis(total)?))
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Verified {
    pub bytes: u64,
    pub duration_ms: i64,
    pub playlist_ms: i64,
    pub segments: usize,
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let events=decoded(lines@,*tags);
    let state=read(events,events.len()).unwrap();
    let total=state.ns;
    let t=if total/2000<500000000 {500000000int} else if total/2000>4000000000 {4000000000int} else {total/2000};
    &&& r.is_some()==(header@=="#EXTM3U"@ && accepted(events) && actual>0 && total-t<=actual<=total+t)
    &&& r.is_some() ==> ({
        let v=r.unwrap();
        &&& v.bytes==bytes && 0<v.segments==state.segments && state.ended && state.pending==0
        &&& v.duration_ms==(actual+500000)/1000000 && v.playlist_ms==(total+500000)/1000000
        &&& total-4000000000<=actual<=total+4000000000
    })
})))]
pub fn verify(
    header: &str,
    lines: &[&[u8]],
    tags: &Tags<'_>,
    actual: i64,
    bytes: u64,
) -> Option<Verified> {
    let s = parse(header, lines, tags)?;
    let (duration_ms, playlist_ms) = measurements(s.ns, actual)?;
    Some(Verified {
        bytes,
        duration_ms,
        playlist_ms,
        segments: s.segments,
    })
}

#[cfg(verus_keep_ghost)]
verus! {
    proof fn lost(a:Seq<Event>,n:nat,i:int)
        requires 0<=i<n<=a.len(),a[i]==Missing
        ensures read(a,n).is_none()
        decreases n
    {
        if n>i+1{lost(a,(n-1) as nat,i);}
        reveal_with_fuel(read,2);
    }
    fn missing_line(header:&str,lines:&[&[u8]],tags:&Tags,actual:i64,bytes:u64,i:usize)
        requires i<lines.len(),classified(lines[i as int]@,*tags,Missing)
    {
        let receipt=verify(header,lines,tags,actual,bytes);
        proof{
            let s=lines[i as int]@;
            assert(exists |e:Event| classified(s,*tags,e));
            unique(s,*tags,Missing,token(s,*tags));
            let a=decoded(lines@,*tags);
            assert(a[i as int]==Missing);
            lost(a,a.len(),i as int);
            assert(receipt.is_none());
        }
    }
    fn truncated(header:&str,lines:&[&[u8]],tags:&Tags,actual:i64,bytes:u64)
        requires read(decoded(lines@,*tags),lines.len() as nat).is_some(),
            actual+4000000000<read(decoded(lines@,*tags),lines.len() as nat).unwrap().ns
    {
        let receipt=verify(header,lines,tags,actual,bytes);
        assert(receipt.is_none());
    }
    fn missing_segment_or_master(header:&str,lines:&[&[u8]],actual:i64,bytes:u64,i:usize,k:usize)
        requires i<lines.len(),k<3
    {
        let t=tags();
        let receipt=verify(header,lines,&t,actual,bytes);
        proof{
            let s=lines[i as int]@;
            let tag=t.invalid[k as int]@;
            if prefix(s,tag){
                assert(tag.len()>=10 && tag[4]==45 && tag[7]!=69);
                assert(s[4]==45 && s[7]!=69);
                assert(!prefix(s,t.duration@)) by {if prefix(s,t.duration@){assert(s[4]==73);}}
                assert(exists |j:int| 0<=j<t.invalid@.len() && #[trigger] prefix(s,t.invalid@[j]@));
                assert(classified(s,t,Missing));
                assert(exists |e:Event| classified(s,t,e));
                unique(s,t,Missing,token(s,t));
                let a=decoded(lines@,t);
                assert(a[i as int]==Missing);
                lost(a,a.len(),i as int);
                assert(receipt.is_none());
            }
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn count_tag(lines:Seq<&[u8]>,tag:Seq<u8>,n:nat)->int decreases n {
        if n==0 {0} else {count_tag(lines,tag,(n-1) as nat)+(if lines[n-1]@==tag {1int} else {0int})}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==count_tag(lines@,tag@,lines.len() as nat),
    (r>0) == (exists |j:int| 0<=j<lines.len() && #[trigger] lines[j]@==tag@),
    r<=lines.len()))]
pub fn breaks(lines: &[&[u8]], tag: &[u8]) -> usize {
    let mut i = 0usize;
    let mut count = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant count<=i<=lines.len(),count==count_tag(lines@,tag@,i as nat),
            (count>0)==(exists |j:int| 0<=j<i && #[trigger] lines[j]@==tag@),
        decreases lines.len()-i))]
    while i < lines.len() {
        if super::editing::same_bytes(lines[i], tag) {
            count += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(count==count_tag(lines@,tag@,(i+1) as nat));}
        i += 1;
    }
    count
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r==Some(false))==(count==0),
    (r==Some(true))==(count>0 && !unsupported),
    r.is_none()==(count>0 && unsupported)))]
pub fn transport(count: usize, unsupported: bool) -> Option<bool> {
    if count == 0 {
        Some(false)
    } else if unsupported {
        None
    } else {
        Some(true)
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    fn sequence_is_not_a_break(marker:&[u8],sequence:&[u8],unsupported:bool)
        requires sequence.len()>marker.len()
    {
        proof {reveal_with_fuel(count_tag,4);}
        let plain=breaks(&[sequence],marker);
        let divided=breaks(&[sequence,marker],marker);
        let normal=transport(plain,unsupported);
        let split=transport(divided,unsupported);
        assert(plain==0 && normal==Some(false));
        assert(divided==1 && (split.is_none()==unsupported));
    }
}
