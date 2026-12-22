//! Last EBU R128 summary in the raw FFmpeg diagnostic stream. Fields must
//! begin a line, optionally indented. Do not fall back to an earlier meter.
use super::{boundary, codec, names};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    // Constructive form of names::matches_at, also evaluable on literal logs.
    pub open spec fn same(s:Seq<u8>,k:Seq<u8>,i:int,n:nat)->bool decreases n{
        n==0 || (s[i+n-1]==k[n-1] && same(s,k,i,(n-1) as nat))
    }
    pub open spec fn hit(s:Seq<u8>,k:Seq<u8>,i:int)->bool{
        0<=i && k.len()>0 && i+k.len()<=s.len() && same(s,k,i,k.len())
    }
    proof fn same_prefix(s:Seq<u8>,k:Seq<u8>,i:int,n:nat)
        requires n<=k.len(),0<=i,i+n<=s.len()
        ensures same(s,k,i,n)==(forall |j:int| 0<=j<n ==> s[i+j]==k[j])
        decreases n
    {
        if n>0{
            same_prefix(s,k,i,(n-1) as nat);
            reveal_with_fuel(same,2);
            if same(s,k,i,n){
                assert forall |j:int| 0<=j<n implies s[i+j]==k[j] by {
                    if j==n-1{assert(k[j]==k[n-1]);}
                }
            }
        }
    }
    pub open spec fn marker()->Seq<u8>{seq![83u8,117,109,109,97,114,121,58]}
    pub open spec fn tail(s:Seq<u8>,n:nat)->Option<int> decreases n {
        if n==0 {None} else if hit(s,marker(),n-1) {Some(n as int+7)}
        else {tail(s,(n-1) as nat)}
    }
    pub open spec fn space(b:u8)->bool{b==32 || b==9 || b==13 || b==11 || b==12}
    pub open spec fn cursor(s:Seq<u8>,i:int,k:Seq<u8>,left:bool)->Option<int> decreases s.len()-i {
        if i>=s.len(){None}
        else if left && hit(s,k,i){Some(i+k.len())}
        else {cursor(s,i+1,k,s[i]==10 || (left && space(s[i])))}
    }
    pub open spec fn stop(s:Seq<u8>,i:int,skip:bool)->int decreases s.len()-i {
        if i>=s.len() || s[i]==10 || space(s[i])!=skip {i} else {stop(s,i+1,skip)}
    }
    pub open spec fn value(s:Seq<u8>,i:int,k:Seq<u8>)->Option<i32>{
        let at=cursor(s,i,k,true);
        if at.is_none(){None} else {
            let a=stop(s,at.unwrap(),true);
            let b=stop(s,a,false);
            if a==b {None} else {codec::loudness(s.subrange(a,b))}
        }
    }
    pub open spec fn readings(s:Seq<u8>)->Option<(i32,i32)>{
        let t=tail(s,s.len());
        let l=value(s,t.unwrap(),seq![73u8,58]);
        let p=value(s,t.unwrap(),seq![80u8,101,97,107,58]);
        if t.is_none() || l.is_none() || p.is_none(){None}else{Some((l.unwrap(),p.unwrap()))}
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==names::matches_at(s@,k@,i as int),r==hit(s@,k@,i as int)))]
fn at(s: &[u8], k: &[u8], i: usize) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! {if i+k.len()<=s.len(){same_prefix(s@,k@,i as int,k@.len());}}
    names::at(s, k, i)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==tail(s@,s.len() as nat).is_some(),
    r.is_some() ==> r.unwrap()==tail(s@,s.len() as nat).unwrap() && r.unwrap()<=s.len(),
    r.is_some() ==> names::matches_at(s@,marker(),r.unwrap()-8),
    forall |j:int| #[trigger] names::matches_at(s@,marker(),j) ==> r.is_some() && j+8<=r.unwrap()))]
fn summary(s: &[u8]) -> Option<usize> {
    let key: &[u8] = &[83, 117, 109, 109, 97, 114, 121, 58];
    let mut result: Option<usize> = None;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=s.len(),key@==marker(),result.is_some()==tail(s@,i as nat).is_some(),
        result.is_some() ==> result.unwrap()==tail(s@,i as nat).unwrap() && result.unwrap()<=s.len(),
        result.is_some() ==> names::matches_at(s@,marker(),result.unwrap()-8) && result.unwrap()<i+8,
        forall |j:int| j<i && #[trigger] names::matches_at(s@,marker(),j) ==>
            result.is_some() && j+8<=result.unwrap(),decreases s.len()-i))]
    while i < s.len() {
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(tail,2);}
        if at(s, key, i) {
            result = Some(i + 8);
        }
        i += 1;
    }
    result
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==space(b)))]
fn white(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\r' | 11 | 12)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires start<=s.len(),
    ensures r==stop(s@,start as int,skip),start<=r<=s.len()))]
fn end(s: &[u8], start: usize, skip: bool) -> usize {
    let mut i = start;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant start<=i<=s.len(),
        stop(s@,i as int,skip)==stop(s@,start as int,skip),decreases s.len()-i))]
    while i < s.len() {
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(stop,2);}
        if s[i] == b'\n' || white(s[i]) != skip {
            return i;
        }
        i += 1;
    }
    i
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires start<=s.len(),
    ensures r==value(s@,start as int,key@)))]
fn field(s: &[u8], start: usize, key: &[u8]) -> Option<i32> {
    let mut i = start;
    let mut left = true;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant start<=i<=s.len(),
        cursor(s@,i as int,key@,left)==cursor(s@,start as int,key@,true),decreases s.len()-i))]
    while i < s.len() {
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(cursor,2);}
        if left && at(s, key, i) {
            let a = end(s, i + key.len(), true);
            let b = end(s, a, false);
            if a == b {
                return None;
            }
            let bytes = s.split_at(b).0.split_at(a).1;
            #[cfg(verus_keep_ghost)]
            proof! {assert(bytes@ =~= s@.subrange(a as int,b as int));}
            return codec::meter(bytes);
        }
        left = s[i] == b'\n' || (left && white(s[i]));
        i += 1;
    }
    None
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==readings(s@)))]
pub fn meter(s: &[u8]) -> Option<(i32, i32)> {
    let t = summary(s)?;
    let l = field(s, t, &[73, 58])?;
    let p = field(s, t, &[80, 101, 97, 107, 58])?;
    Some((l, p))
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Default)]
pub struct Level {
    pub gain: i8,
    pub limit: bool,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn gain(l:int,p:int,n:int)->int{
        if n<1000000000 || l<=-400{if p > -10 {-15int}else{0int}}
        else if l > -150 {if l > -90 {-60int}else{-150-l}}
        else if p > -15 {if p>0 {-15int}else{-15-p}}
        else if l >= -190 {0int}
        else {let want=if l < -230 {40int}else{-190-l};
            if -15-p<want {-15-p}else{want}}
    }
    pub open spec fn graph(g:int,limit:bool)->Seq<char>{
        let d=if g<0 {-g}else{g};
        let sign=if g<0 {seq!['-']}else{Seq::empty()};
        let hi=if d>=100 {seq!['1']}else{Seq::empty()};
        let num=seq![(48+d/10%10) as char,'.',(48+d%10) as char];
        let volume=if g==0 {Seq::empty()}else{",volume="@+sign+hi+num+"dB"@};
        volume+(if limit {",alimiter=limit=0.84:level=false:latency=true:attack=5:release=80"@}else{Seq::empty()})
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==readings(s@).is_some(), r.is_some() ==> ({
        let (l,p,v)=r.unwrap();
        &&& readings(s@)==Some((l,p))
        &&& v.gain==gain(l as int,p as int,b-a) && -60<=v.gain<=40
        &&& v.limit==(p+v.gain>=-15 && b-a>=100000000)
        &&& b-a<1000000000 ==> v.gain<=0
    })))]
pub fn measure(s: &[u8], a: i64, b: i64) -> Option<(i32, i32, Level)> {
    let (l, p) = meter(s)?;
    let (gain, limit) = boundary::level(a, b, l, p);
    Some((
        l,
        p,
        Level {
            gain: gain as i8,
            limit,
        },
    ))
}

impl Level {
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==graph(self.gain as int,self.limit)))]
    pub fn filter(self) -> String {
        let mut text = String::new();
        if self.gain != 0 {
            text.push_str(",volume=");
            let d = if self.gain < 0 {
                text.push('-');
                (-(self.gain as i16)) as u8
            } else {
                self.gain as u8
            };
            if d >= 100 {
                text.push('1');
            }
            text.push((48 + d / 10 % 10) as char);
            text.push('.');
            text.push((48 + d % 10) as char);
            text.push_str("dB");
        }
        if self.limit {
            text.push_str(",alimiter=limit=0.84:level=false:latency=true:attack=5:release=80");
        }
        text
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    fn silent_and_limited(){
        let silent=Level{gain:0,limit:false}.filter();
        assert(silent@.len()==0);
        let f=Level{gain:13,limit:true}.filter();
        proof{
            reveal_strlit(",volume=");
            reveal_strlit("dB");
            reveal_strlit(",volume=1.3dB");
            assert(f@ =~= ",volume=1.3dB"@+",alimiter=limit=0.84:level=false:latency=true:attack=5:release=80"@);
        }
    }
    fn postcondition_chain(s:&[u8],a:i64,b:i64){
        let last=summary(s);
        let adjustment=measure(s,a,b);
        assert(last.is_none() ==> adjustment.is_none());
        if let Some((l,p,v))=adjustment{
            let text=v.filter();
            let ghost g=gain(l as int,p as int,b-a);
            assert(text@==graph(g,p+g>=-15 && b-a>=100000000));
            assert(b-a<1000000000 ==> g<=0);
        }
    }
}
