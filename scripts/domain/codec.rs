//! Decimal wire formats. No float conversion on the source clock.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// Six ASCII hex digits in the member palette. Keep the original spelling
// when no lift is needed, emit lowercase for computed channels.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn digit(b:u8)->int {
        if 48<=b<=57 {b-48} else if 65<=b<=70 {b-55} else if 97<=b<=102 {b-87} else {-1}
    }
    pub open spec fn channel(a:u8,b:u8)->int {16*digit(a)+digit(b)}
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(digit(b)>=0), r.is_some() ==> r.unwrap()==digit(b) && r.unwrap()<16))]
fn nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'A'..=b'F' => Some(b - b'A' + 10),
        b'a'..=b'f' => Some(b - b'a' + 10),
        _ => None,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(digit(a)>=0 && digit(b)>=0), r.is_some() ==> r.unwrap()==channel(a,b)))]
pub fn byte(a: u8, b: u8) -> Option<u8> {
    Some(nibble(a)? * 16 + nibble(b)?)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(s.len()==6 && (forall |i:int| 0<=i<6 ==> #[trigger] digit(s[i])>=0)),
    r.is_some() ==> r.unwrap().0==channel(s[0],s[1]) &&
        r.unwrap().1==channel(s[2],s[3]) && r.unwrap().2==channel(s[4],s[5])))]
pub fn rgb(s: &[u8]) -> Option<(u8, u8, u8)> {
    if s.len() != 6 {
        return None;
    }
    let result = (byte(s[0], s[1])?, byte(s[2], s[3])?, byte(s[4], s[5])?);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |i:int| 0<=i<6 implies #[trigger] digit(s[i])>=0 by {
            assert(i==0 || i==1 || i==2 || i==3 || i==4 || i==5);
        }
    }
    Some(result)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires n<16,ensures digit(r)==n,48<=r<=57 || 97<=r<=102))]
fn hex_digit(n: u8) -> u8 {
    if n < 10 { 48 + n } else { 87 + n }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r[0]==35,
    channel(r[1],r[2])==c.0 && channel(r[3],r[4])==c.1 && channel(r[5],r[6])==c.2,
    forall |i:int| 1<=i<=6 ==> 48<= #[trigger] r[i]<=57 || 97<=r[i]<=102))]
pub fn hex(c: (u8, u8, u8)) -> [u8; 7] {
    [
        35,
        hex_digit(c.0 / 16),
        hex_digit(c.0 % 16),
        hex_digit(c.1 / 16),
        hex_digit(c.1 % 16),
        hex_digit(c.2 / 16),
        hex_digit(c.2 % 16),
    ]
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn color(s:Seq<u8>)->bool {
        s.len()==7 && s[0]==35 && (forall |i:int| 1<=i<7 ==> #[trigger] digit(s[i])>=0)
    }
    pub open spec fn value(s:Seq<u8>)->(int,int,int) {
        (channel(s[1],s[2]),channel(s[3],s[4]),channel(s[5],s[6]))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let (a,b,c)=value(s@);
    let light=299*a+587*b+114*c>=150000;
    &&& r.is_some()==color(s@)
    &&& r.is_some() ==> ({
        let h=r.unwrap()@;
        &&& color(h)
        &&& light ==> h==s@
        &&& !light ==> value(h)==(153+a*2/5,153+b*2/5,153+c*2/5)
        &&& 299*value(h).0+587*value(h).1+114*value(h).2>=150000
    })
})))]
pub fn ink(s: &[u8]) -> Option<[u8; 7]> {
    if s.len() != 7 || s[0] != b'#' {
        return None;
    }
    let digits = s.split_at(1).1;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(color(s@) == (forall |i:int| 0<=i<6 ==> #[trigger] digit(digits[i])>=0)) by {
            if color(s@) {
                assert forall |i:int| 0<=i<6 implies #[trigger] digit(digits[i])>=0 by {assert(s[i+1]==digits[i]);}
            }else if forall |i:int| 0<=i<6 ==> #[trigger] digit(digits[i])>=0 {
                assert forall |i:int| 1<=i<7 implies #[trigger] digit(s[i])>=0 by {assert(digits[i-1]==s[i]);}
            }
        }
    }
    let (a, b, c) = rgb(digits)?;
    let lifted = super::foreground(a, b, c);
    if !super::dark(a, b, c) {
        let keep = [s[0], s[1], s[2], s[3], s[4], s[5], s[6]];
        #[cfg(verus_keep_ghost)]
        proof! {assert(keep@ =~= s@);}
        return Some(keep);
    }
    let h = hex(lifted);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |i:int| 1<=i<7 implies #[trigger] digit(h[i])>=0 by {
            assert(48<=h[i]<=57 || 97<=h[i]<=102);
        }
    }
    Some(h)
}

#[cfg(verus_keep_ghost)]
verus! {
    fn palette_roundtrip(r:u8,g:u8,b:u8) {
        let c=(r,g,b);
        let code=hex(c);
        let digits=[code[1],code[2],code[3],code[4],code[5],code[6]];
        let result=rgb(&digits);
        assert forall |i:int| 0<=i<6 implies #[trigger] digit(digits[i])>=0 by {
            assert(digits[i]==code[i+1]);
        }
        assert(result==Some(c));
        let lifted=super::foreground(r,g,b);
        let remains=super::dark(lifted.0,lifted.1,lifted.2);
        assert(!remains);
    }
    fn foreground_examples() {
        let light=super::foreground(255,255,0);
        let dark=super::foreground(0,0,255);
        assert(light==(255u8,255u8,0u8));
        assert(dark==(153u8,153u8,255u8));
        let lifted=hex(dark);
        assert(lifted@ =~= seq![35u8,57,57,57,57,102,102]);
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn canonical(d:Seq<u8>) -> bool {
        &&& 0 < d.len() <= 20 && d[0]!=48
        &&& forall |i:int| 0<=i<d.len() ==> 48 <= #[trigger] d[i] <= 57
        &&& super::decimal_value(d,d.len()) > 0
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==canonical(d@), r.is_some() ==> r.unwrap()==super::decimal_value(d@,d.len() as nat)))]
pub fn positive(d: &[u8]) -> Option<i64> {
    if !super::identifier(d) {
        return None;
    }
    let n = super::decimal(d)?;
    if n > 0 { Some(n) } else { None }
}

// The parser and time unit conversion below work on the magnitude. The
// meter rounds ties away from zero, independently of the host float mode.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<=magnitude<=500000000000),
    r.is_some() ==> -5000<=r.unwrap()<=5000 &&
        r.unwrap()==(if negative { -((magnitude+50000000)/100000000) } else {(magnitude+50000000)/100000000})))]
pub fn decibels(magnitude: i64, negative: bool) -> Option<i32> {
    if !(0..=500_000_000_000).contains(&magnitude) {
        return None;
    }
    let tenths = ((magnitude + 50_000_000) / 100_000_000) as i32;
    Some(if negative { -tenths } else { tenths })
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some() == (n>0),
    r.is_some() ==> canonical(r.unwrap()@) &&
        super::decimal_value(r.unwrap()@,r.unwrap()@.len()) == n
    decreases n))]
pub fn encode_id(n: i64) -> Option<Vec<u8>> {
    if n <= 0 {
        return None;
    }
    let before = if n >= 10 {
        encode_id(n / 10).unwrap()
    } else {
        Vec::new()
    };
    let mut out = before;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(super::decimal_value(out@,out@.len()) == n/10);
        if out.len()>=19 {
            small(out@,out@.len());
            assert(ten(18)==1000000000000000000) by(compute);
            assert(ten(19)==10000000000000000000) by(compute);
            assert(out.len()==19 || out.len()==20);
        }
    }
    let b = 48 + (n % 10) as u8;
    out.push(b);
    #[cfg(verus_keep_ghost)]
    proof! {
        let old=before@;
        super::checks::decimal_prefix(old,out@,old.len());
        assert(super::decimal_value(out@,out@.len())==n);
        assert forall |i:int| 0<=i<out.len() implies 48<= #[trigger] out@[i] <=57 by {
            if i<old.len() {assert(out@[i]==old[i]);}
        }
    }
    Some(out)
}

#[cfg(verus_keep_ghost)]
verus! {
    // A canonical prefix with 19 digits cannot be the quotient of an i64 by ten.
    spec fn ten(i:nat)->int decreases i {
        if i==0 {1} else {10*ten((i-1) as nat)}
    }
    proof fn small(d:Seq<u8>,k:nat)
        requires 1<=k<=d.len(), d[0]>48,
            forall |i:int| 0<=i<d.len() ==> 48 <= #[trigger] d[i] <= 57,
            super::decimal_value(d,k)>=0
        ensures super::decimal_value(d,k)>=ten((k-1) as nat)
        decreases k
    {
        assert(d[k-1]>=48);
        if k>1 {small(d,(k-1) as nat);} else {assert(super::decimal_value(d,0)==0);}
    }
    fn id_roundtrip(n:i64) {
        let encoded=encode_id(n);
        if let Some(bytes)=encoded {
            let decoded=positive(&bytes);
            let owner=super::plan_member(&bytes,n);
            assert(decoded==Some(n) && owner);
        } else { assert(n<=0); }
    }
}

// The states distinguish zero from a nonzero integer, a bare separator
// from a populated fraction, and an exponent sign from its digits.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
enum Phase {
    Start,
    Zero,
    Whole,
    Dot,
    Fraction,
    E,
    Sign,
    Power,
}
use Phase::*;

#[cfg(verus_keep_ghost)]
verus! {
    spec fn advance(p:Phase,b:u8)->Option<Phase> {
        if 48<=b<=57 {
            match p {
                Start => if b==48 {Some(Zero)} else {Some(Whole)},
                Zero => None, Whole => Some(Whole), Dot|Fraction=>Some(Fraction),
                E|Sign|Power=>Some(Power),
            }
        } else if b==46 && (p==Whole || p==Zero) {Some(Dot)}
        else if (b==101 || b==69) && (p==Whole || p==Zero || p==Fraction) {Some(E)}
        else if (b==43 || b==45) && p==E {Some(Sign)}
        else {None}
    }
    spec fn scan(s:Seq<u8>,n:nat)->Option<(Phase,Seq<u8>,nat,int,bool)> decreases n {
        if n==0 {Some((Start,Seq::empty(),0nat,0int,false))} else {
            let before=scan(s,(n-1) as nat);
            let (p,d,f,e,neg)=before.unwrap();
            let b=s[n-1];
            let next=advance(p,b);
            let q=next.unwrap();
            let power=if q==Power {10*e+b-48} else {e};
            if before.is_none() || next.is_none() || power>128 {None}
            else {Some((q,if q==Zero || q==Whole || q==Fraction {d.push(b)} else {d},
                if q==Fraction {f+1} else {f},power,neg || b==45))}
        }
    }
    // Interpret the decimal expansion in mathematical integers. The
    // magnitude remains available even after the i64 parser would stop.
    spec fn magnitude(d:Seq<u8>,n:nat)->int decreases n {
        if n==0 {0} else {
            let a=magnitude(d,(n-1) as nat);
            let b=d[n-1];
            if a<0 || b<48 || b>57 {-1} else {10*a+(b-48)}
        }
    }
    proof fn integer_limit(d:Seq<u8>,n:nat)
        requires n<=d.len()
        ensures super::decimal_value(d,n)==
            (if magnitude(d,n)>i64::MAX {-1int} else {magnitude(d,n)})
        decreases n
    {
        if n>0 {integer_limit(d,(n-1) as nat);}
    }
    spec fn converted(s:Seq<u8>,wide:bool)->int {
        let state=scan(s,s.len());
        let (phase,d,f,e,neg)=state.unwrap();
        let exp=if neg {-e} else {e};
        let digits=super::scaled(d,super::point(d,f as int,exp));
        if s.len()>128 || state.is_none() ||
            !(phase==Zero || phase==Whole || phase==Fraction || phase==Power)
            || !super::exact(d,f as int,exp) {-1}
        else if wide {magnitude(digits,digits.len())}
        else {super::decimal_value(digits,digits.len())}
    }
    pub closed spec fn unbounded_ns(s:Seq<u8>)->int {
        converted(s,true)
    }
    pub closed spec fn parsed_ns(s:Seq<u8>)->int {
        converted(s,false)
    }
    pub proof fn representation(s:Seq<u8>)
        ensures parsed_ns(s)==(if unbounded_ns(s)>i64::MAX {-1int} else {unbounded_ns(s)})
    {
        let (_,d,f,e,neg)=scan(s,s.len()).unwrap();
        let digits=super::scaled(d,super::point(d,f as int,if neg{-e}else{e}));
        integer_limit(digits,digits.len());
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn time(raw:Option<&[u8]>)->int {
        if raw.is_some(){parsed_ns(raw.unwrap()@)}else{-1}
    }
    pub open spec fn loudness(s:Seq<u8>)->Option<i32>{
        let neg=s.len()>0 && s[0]==45;
        let value=if neg || (s.len()>0 && s[0]==43) {s.skip(1)}else{s};
        let n=parsed_ns(value);
        if s==seq![45u8,105,110,102] {Some(-990i32)}
        else if n<0 || n>500000000000 || (!neg && n>100000000000) {None}
        else if neg {Some((-((n+50000000)/100000000)) as i32)}
        else {Some(((n+50000000)/100000000) as i32)}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==(time(raw)>=0),
    r.is_some() ==> r.unwrap()==time(raw)))]
pub fn nanos(raw: Option<&[u8]>) -> Option<i64> {
    parse_ns(raw?)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(len==Some(2usize) && 0<=time(a) && time(a)+50000000<=time(b)<=limit),
    r.is_some() ==> r.unwrap().0==time(a) && r.unwrap().1==time(b)))]
pub fn cut(
    len: Option<usize>,
    a: Option<&[u8]>,
    b: Option<&[u8]>,
    limit: i64,
) -> Option<(i64, i64)> {
    if len != Some(2) {
        return None;
    }
    let start = nanos(a)?;
    let end = nanos(b)?;
    if super::valid(start, end, limit) {
        Some((start, end))
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==loudness(s@)))]
pub fn meter(s: &[u8]) -> Option<i32> {
    if super::editing::same_bytes(s, &[45, 105, 110, 102]) {
        return Some(-990);
    }
    let neg = !s.is_empty() && s[0] == b'-';
    let value = if neg || (!s.is_empty() && s[0] == b'+') {
        s.split_at(1).1
    } else {
        s
    };
    let n = parse_ns(value)?;
    if !neg && n > 100_000_000_000 {
        return None;
    }
    decibels(n, neg)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==advance(p,b)))]
fn transition(p: Phase, b: u8) -> Option<Phase> {
    if (48..=57).contains(&b) {
        match p {
            Start => Some(if b == 48 { Zero } else { Whole }),
            Whole => Some(Whole),
            Zero => None,
            Dot | Fraction => Some(Fraction),
            E | Sign | Power => Some(Power),
        }
    } else if b == b'.' && matches!(p, Zero | Whole) {
        Some(Dot)
    } else if (b == b'e' || b == b'E') && matches!(p, Whole | Zero | Fraction) {
        Some(E)
    } else if (b == b'+' || b == b'-') && matches!(p, E) {
        Some(Sign)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(parsed_ns(s@)>=0), r.is_some() ==> r.unwrap()==parsed_ns(s@),
    r.is_some()==(0<=unbounded_ns(s@)<=i64::MAX),r.is_some() ==> r.unwrap()==unbounded_ns(s@)))]
pub fn parse_ns(s: &[u8]) -> Option<i64> {
    #[cfg(verus_keep_ghost)]
    proof! {representation(s@);}
    if s.len() > 128 {
        return None;
    }
    let mut phase = Start;
    let mut digits = Vec::new();
    let (mut i, mut frac, mut power, mut neg) = (0usize, 0usize, 0i32, false);
    let mut valid = true;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=s.len()<=128,frac<=i,0<=power<=128,
            scan(s@,i as nat)==(if valid {Some((phase,digits@,frac as nat,power as int,neg))} else {None}),
        decreases s.len()-i))]
    while i < s.len() {
        let b = s[i];
        #[cfg(verus_keep_ghost)]
        proof! { reveal_with_fuel(scan,2); }
        if valid {
            if let Some(next) = transition(phase, b) {
                phase = next;
                match phase {
                    Fraction => {
                        frac += 1;
                        digits.push(b);
                    }
                    Zero | Whole => digits.push(b),
                    Sign => neg = neg || b == b'-',
                    Power => {
                        let n = 10 * power + (b as i32) - 48;
                        if n > 128 {
                            valid = false;
                        } else {
                            power = n;
                        }
                    }
                    _ => (),
                }
            } else {
                valid = false;
            }
        }
        i += 1;
    }
    if !valid || !matches!(phase, Zero | Whole | Fraction | Power) {
        return None;
    }
    super::nanoseconds(&digits, frac, if neg { -power } else { power })
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<=parsed_ns(a@)<parsed_ns(b@)),
    r.is_some() ==> r.unwrap().0==parsed_ns(a@) && r.unwrap().1==parsed_ns(b@)))]
pub fn interval(a: &[u8], b: &[u8]) -> Option<(i64, i64)> {
    let start = parse_ns(a)?;
    let end = parse_ns(b)?;
    if start < end {
        Some((start, end))
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<parsed_ns(s@)<=180000000000),r.is_some() ==> r.unwrap()==parsed_ns(s@)))]
pub fn listen(s: &[u8]) -> Option<i64> {
    let n = parse_ns(s)?;
    if n > 0 && n <= 180_000_000_000 {
        Some(n)
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    ns>=0 ==> 0<=r.1<1000000000 && r.0>=0 && 1000000000*r.0+r.1==ns))]
pub fn split_seconds(ns: i64) -> (i64, i64) {
    (ns / 1_000_000_000, ns % 1_000_000_000)
}
#[cfg(verus_keep_ghost)]
verus! {
    fn preview_examples(){
        let valid=parse_ns(&[49u8,50,46,50,53]);
        let negative=parse_ns(&[45u8,48,46,49]);
        proof{
            assert(parsed_ns(seq![49u8,50,46,50,53])==12250000000) by(compute);
            assert(parsed_ns(seq![45u8,48,46,49])<0) by(compute);
        }
        assert(valid==Some(12250000000i64) && negative.is_none());
        let (s,frac)=split_seconds(valid.unwrap());
        assert(s==12 && frac==250000000);
    }
    // Deliberately independent expected values for exponents, signs and
    // discarded decimal places. General equivalence is stated by parse_ns.
    proof fn lexical_edges() {
        // One nanosecond on either side of the signed representation limit.
        assert(unbounded_ns(seq![57u8,50,50,51,51,55,50,48,51,54,46,56,53,52,55,55,53,56,48,55])
            ==9223372036854775807) by(compute);
        assert(unbounded_ns(seq![57u8,50,50,51,51,55,50,48,51,54,46,56,53,52,55,55,53,56,48,56])
            ==9223372036854775808) by(compute);
        let exponent=seq![49u8,101,43,49,50,53];
        assert(scan(seq![49u8,101,43,49,50,53],6)==Some((Power,seq![49u8],0nat,125int,false))) by(compute);
        let shifted=super::scaled(seq![49u8],135);
        assert(shifted.len()==135 && shifted[0]==49);
        assert forall |i:int| 0<=i<shifted.len() implies 48<=#[trigger] shifted[i]<=57 by {};
        if super::decimal_value(shifted,135)>=0 {
            small(shifted,135);
            large_power(134);
        }
        assert(parsed_ns(exponent)<0);
        assert(parsed_ns(seq![53u8,101,45,50])==50000000) by(compute);
        assert(parsed_ns(seq![48u8,101,45,49,50,56])==0) by(compute);
        assert(parsed_ns(seq![48u8,46,48,48,48,48,48,48,48,48,49,48])==1) by(compute);
        let s=seq![48u8,46,48,52,57,57,57,57,57,57,57,57];
        let d=seq![48u8,48,52,57,57,57,57,57,57,57,57];
        assert(scan(seq![48u8,46,48,52,57,57,57,57,57,57,57,57],12)==
            Some((Fraction,seq![48u8,48,52,57,57,57,57,57,57,57,57],10nat,0int,false))) by(compute);
        assert(d[10]!=48 && !super::exact(d,10,0));
        assert(parsed_ns(s)<0);
        let e=seq![49u8,101,45,49,48];
        assert(scan(seq![49u8,101,45,49,48],5)==Some((Power,seq![49u8],0nat,10int,true))) by(compute);
        assert(seq![49u8][0]==49u8);
        assert(!super::exact(seq![49u8],0,-10));
        assert(parsed_ns(e)<0);
        assert(parsed_ns(seq![45u8,49])<0) by(compute);
    }
    proof fn large_power(n:nat)
        requires n>=19
        ensures ten(n)>i64::MAX
        decreases n
    {
        if n==19 {assert(ten(19)>i64::MAX) by(compute);}
        else {large_power((n-1) as nat);}
    }
    pub(super) proof fn transcript_times()
        ensures parsed_ns(seq![49u8])==1000000000,parsed_ns(seq![50u8])==2000000000,
            parsed_ns(seq![49u8,46,49])==1100000000,parsed_ns(seq![49u8,46,53,53])==1550000000
    {
        assert(parsed_ns(seq![49u8])==1000000000) by(compute);
        assert(parsed_ns(seq![50u8])==2000000000) by(compute);
        assert(parsed_ns(seq![49u8,46,49])==1100000000) by(compute);
        assert(parsed_ns(seq![49u8,46,53,53])==1550000000) by(compute);
    }
    proof fn meter_edges(){
        assert(super::audio::value(seq![32u8,73,58,32,45,50,49,46,49,32,76,85,70,83],
            0,seq![73u8,58])==Some(-211i32)) by(compute);
        assert(super::audio::value(seq![32u8,80,101,97,107,58,32,45,50,46,56,32,100,66,70,83],
            0,seq![80u8,101,97,107,58])==Some(-28i32)) by(compute);
        assert(super::audio::value(seq![32u8,73,58,32,45,55,48,32,76,85,70,83],
            0,seq![73u8,58])==Some(-700i32)) by(compute);
        assert(super::audio::value(seq![32u8,80,101,97,107,58,32,45,105,110,102,32,100,66,70,83],
            0,seq![80u8,101,97,107,58])==Some(-990i32)) by(compute);
        assert(super::audio::value(seq![32u8,73,58,32,110,97,110],0,seq![73u8,58])==None) by(compute);
        assert(super::audio::tail(seq![73u8,58,32,48,10,32,80,101,97,107,58,32,48],13)==None) by(compute);
    }
}
// SVG text and quoted attributes. Model a single XML character as its
// exact entity or shortest UTF-8 encoding. Invalid XML scalars use U+FFFD.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn legal(c:int)->bool {
        c==9 || c==10 || c==13 || 32<=c<=55295 || 57344<=c<=65533 || 65536<=c<=1114111
    }
    pub open spec fn unit(c:int)->Seq<u8> {
        if c==38 {seq![38u8,97,109,112,59]}
        else if c==60 {seq![38u8,108,116,59]}
        else if c==62 {seq![38u8,103,116,59]}
        else if c==34 {seq![38u8,113,117,111,116,59]}
        else if c==39 {seq![38u8,97,112,111,115,59]}
        else if c<128 {seq![c as u8]}
        else if c<2048 {seq![(192+c/64) as u8,(128+c%64) as u8]}
        else if c<65536 {seq![(224+c/4096) as u8,(128+c/64%64) as u8,(128+c%64) as u8]}
        else {seq![(240+c/262144) as u8,(128+c/4096%64) as u8,(128+c/64%64) as u8,(128+c%64) as u8]}
    }
    pub open spec fn unescape(s:Seq<u8>)->Option<int> {
        let c=if s.len()==0 {-1int}
        else if s[0]==38 {
            if s==seq![38u8,97,109,112,59] {38int}
            else if s==seq![38u8,108,116,59] {60int}
            else if s==seq![38u8,103,116,59] {62int}
            else if s==seq![38u8,113,117,111,116,59] {34int}
            else if s==seq![38u8,97,112,111,115,59] {39int}
            else {-1int}
        } else if s.len()==1 {s[0] as int}
        else if s.len()==2 {(s[0]-192)*64+s[1]-128}
        else if s.len()==3 {(s[0]-224)*4096+(s[1]-128)*64+s[2]-128}
        else if s.len()==4 {(s[0]-240)*262144+(s[1]-128)*4096+(s[2]-128)*64+s[3]-128}
        else {-1int};
        if legal(c) && s==unit(c) {Some(c)} else {None}
    }
    #[verifier::rlimit(30)]
    proof fn reversible(c:int)
        requires legal(c)
        ensures unescape(unit(c))==Some(c)
    {
        if c<128 {
            if c==38 {assert(unescape(unit(38))==Some(38int)) by(compute);}
            else if c==60 {assert(unescape(unit(60))==Some(60int)) by(compute);}
            else if c==62 {assert(unescape(unit(62))==Some(62int)) by(compute);}
            else if c==34 {assert(unescape(unit(34))==Some(34int)) by(compute);}
            else if c==39 {assert(unescape(unit(39))==Some(39int)) by(compute);}
            else {assert(unit(c).len()==1 && unit(c)[0]==c);}
        } else {
            assert(128<=unit(c)[0]);
            assert(c==c/64*64+c%64);
            assert(c/64==c/4096*64+c/64%64);
            assert(c/4096==c/262144*64+c/4096%64);
            if c<2048 {
                assert(unit(c).len()==2);
                assert((unit(c)[0]-192)*64+unit(c)[1]-128==c);
                assert(unescape(unit(c))==Some(c));
            }else if c<65536 {
                assert(unit(c).len()==3);
                assert((unit(c)[0]-224)*4096+(unit(c)[1]-128)*64+unit(c)[2]-128==c);
                assert(unescape(unit(c))==Some(c));
            }else{
                assert(unit(c).len()==4);
                assert((unit(c)[0]-240)*262144+(unit(c)[1]-128)*4096+(unit(c)[2]-128)*64+unit(c)[3]-128==c);
                assert(unescape(unit(c))==Some(c));
            }
        }
    }
    proof fn reject_noncanonical(s:Seq<u8>)
        ensures unescape(s).is_some() ==> legal(unescape(s).unwrap()) && unit(unescape(s).unwrap())==s
    {}
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let x=if legal(c as int) {c as int} else {65533int};
    &&& r@==out@+unit(x)
    &&& unescape(r@.skip(out@.len() as int))==Some(x)
})))]
pub fn emit(out: Vec<u8>, c: u32) -> Vec<u8> {
    let x = match c {
        9 | 10 | 13 | 32..=55295 | 57344..=65533 | 65536..=1114111 => c,
        _ => 65533,
    };
    let mut v = out;
    if matches!(x, 34 | 38 | 39 | 60 | 62) {
        v.push(b'&');
        match x {
            38 => {
                v.push(b'a');
                v.push(b'm');
                v.push(b'p');
            }
            60 => {
                v.push(b'l');
                v.push(b't');
            }
            62 => {
                v.push(b'g');
                v.push(b't');
            }
            34 => {
                v.push(b'q');
                v.push(b'u');
                v.push(b'o');
                v.push(b't');
            }
            _ => {
                v.push(b'a');
                v.push(b'p');
                v.push(b'o');
                v.push(b's');
            }
        }
        v.push(b';');
    } else if x < 128 {
        v.push(x as u8);
    } else {
        if x < 2048 {
            v.push((192 + x / 64) as u8);
        } else {
            if x < 65536 {
                v.push((224 + x / 4096) as u8);
            } else {
                v.push((240 + x / 262144) as u8);
                v.push((128 + x / 4096 % 64) as u8);
            }
            v.push((128 + x / 64 % 64) as u8);
        }
        v.push((128 + x % 64) as u8);
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(v@ =~= out@+unit(x as int));
        assert(v@.skip(out@.len() as int) =~= unit(x as int));
        reversible(x as int);
    }
    v
}

// The digest provider supplies 32 opaque bytes. Only their text encoding
// belongs here. Preserve leading zeros and the order of both nibbles.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn lower(n:int)->char {
        (if n<10 {48+n} else {87+n}) as char
    }
    pub open spec fn pair(text:Seq<char>,i:int,b:u8)->bool {
        &&& 0<=2*i && 2*i+1<text.len()
        &&& text[2*i]==lower(b as int/16)
        &&& text[2*i+1]==lower(b as int%16)
        &&& channel(text[2*i] as u8,text[2*i+1] as u8)==b
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@.len()==64,
    forall|i:int| 0<=i<32 ==> #[trigger] pair(r@,i,bytes[i])))]
pub fn hex32(bytes: [u8; 32]) -> String {
    let mut out = String::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=32, out@.len()==2*i,
        forall|j:int| 0<=j<i ==> #[trigger] pair(out@,j,bytes[j]),
        decreases 32-i))]
    while i < 32 {
        let byte = bytes[i];
        #[cfg(verus_keep_ghost)]
        let prefix: Ghost<String> = verus_exec_expr!(Ghost(out));
        out.push(hex_digit(byte / 16) as char);
        out.push(hex_digit(byte % 16) as char);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(pair(out@,i as int,byte));
            assert forall|j:int| 0<=j<i+1 implies #[trigger] pair(out@,j,bytes[j]) by {
                if j<i {
                    assert(pair(prefix@@,j,bytes[j]));
                    assert(out@[2*j]==prefix@@[2*j]);
                    assert(out@[2*j+1]==prefix@@[2*j+1]);
                }
            }
        }
        i += 1;
    }
    out
}
