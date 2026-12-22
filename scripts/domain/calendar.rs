//! Canonical local dates and signed civil days from the Unix epoch at UTC+8.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn leap(y:int)->bool {y%400==0 || (y%4==0 && y%100!=0)}
    pub open spec fn length(y:int,m:int)->int{
        if m==2{if leap(y){29int}else{28int}}
        else if m==4 || m==6 || m==9 || m==11{30int}
        else if 1<=m<=12{31int}else{0int}
    }
    pub open spec fn pair(s:Seq<u8>,i:int)->int{(s[i]-48)*10+s[i+1]-48}
    pub open spec fn date(s:Seq<u8>)->Option<(i32,u32,u32)>{
        let y=100*pair(s,0)+pair(s,2);
        let m=pair(s,5);
        let d=pair(s,8);
        if s.len()==10 && s[4]==45 && s[7]==45 &&
            (forall |i:int| 0<=i<10 && i!=4 && i!=7 ==> 48<=#[trigger] s[i]<=57) &&
            1<=y<=9999 && 1<=d<=length(y,m){
            Some((y as i32,m as u32,d as u32))
        }else{None}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires i+1<s.len(),
    ensures r==pair(s@,i as int),-528<=r<=2277))]
fn two(s: &[u8], i: usize) -> i32 {
    (s[i] as i32 - 48) * 10 + s[i + 1] as i32 - 48
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==date(s@),
    r.is_some() ==> 1<=r.unwrap().0<=9999 && 1<=r.unwrap().1<=12 && 1<=r.unwrap().2<=31))]
pub fn parse(s: &[u8]) -> Option<(i32, u32, u32)> {
    if s.len() != 10 || s[4] != b'-' || s[7] != b'-' {
        return None;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=10,s.len()==10,
        forall |k:int| 0<=k<i && k!=4 && k!=7 ==> 48<=#[trigger] s[k]<=57,
        decreases 10-i))]
    while i < 10 {
        if i != 4 && i != 7 && !(48..=57).contains(&s[i]) {
            return None;
        }
        i += 1;
    }
    let y = 100 * two(s, 0) + two(s, 2);
    let m = two(s, 5);
    let d = two(s, 8);
    if y <= 0 || !(1..=12).contains(&m) || d <= 0 {
        return None;
    }
    if d as u32 > month_end(y, m as u32) {
        return None;
    }
    Some((y, m as u32, d as u32))
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==length(y as int,m as int)))]
fn month_end(y: i32, m: u32) -> u32 {
    match m {
        2 if y % 400 == 0 || (y % 4 == 0 && y % 100 != 0) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        1..=12 => 31,
        _ => 0,
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn prior(y:int,m:int,d:int)->Option<(i32,u32,u32)>{
        if !(1<=d<=length(y,m)) || (y==i32::MIN && m==1 && d==1) {None}
        else if d>1 {Some((y as i32,m as u32,(d-1) as u32))}
        else if m==1 {Some(((y-1) as i32,12u32,31u32))}
        else {Some((y as i32,(m-1) as u32,length(y,m-1) as u32))}
    }
    pub open spec fn iso(y:int,m:int,d:int)->Seq<char>{
        super::graph::digits(y as nat,4)+seq!['-']+super::graph::digits(m as nat,2)
            +seq!['-']+super::graph::digits(d as nat,2)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==prior(y as int,m as int,d as int),
    r.is_some() ==> 1<=r.unwrap().2<=length(r.unwrap().0 as int,r.unwrap().1 as int)))]
pub fn previous(y: i32, m: u32, d: u32) -> Option<(i32, u32, u32)> {
    if d == 0 || d > month_end(y, m) {
        return None;
    }
    if d > 1 {
        Some((y, m, d - 1))
    } else if m == 1 {
        Some((y.checked_sub(1)?, 12, 31))
    } else {
        Some((y, m - 1, month_end(y, m - 1)))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(1<=y<=9999 && 1<=d<=length(y as int,m as int)),
    r.is_some() ==> r.unwrap()@==iso(y as int,m as int,d as int)))]
pub fn spelling(y: i32, m: u32, d: u32) -> Option<String> {
    if !(1..=9999).contains(&y) || d == 0 || d > month_end(y, m) {
        return None;
    }
    let mut text = super::graph::decimal(y as u128, 4);
    text.push('-');
    text.push_str(&super::graph::decimal(m as u128, 2));
    text.push('-');
    text.push_str(&super::graph::decimal(d as u128, 2));
    Some(text)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(seconds+28800)/86400,
    r*86400-28800<=seconds<(r+1)*86400-28800))]
pub fn day(seconds: i64) -> i64 {
    let local = seconds as i128 + 28_800;
    if local >= 0 {
        (local / 86400) as i64
    } else {
        -1 - ((-1 - local) / 86400) as i64
    }
}
// Duration::as_secs truncates towards zero. Negative subsecond instants
// belong to the previous integral second.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let whole=if prior {0-sec-(if nanos>0 {1int}else{0int})}else{sec as int};
    let d=(whole+28800)/86400;
    &&& r.is_some()==(nanos<1000000000 && i32::MIN<=d<=i32::MAX)
    &&& r.is_some() ==> r.unwrap()==d
})))]
pub fn epoch_day(prior: bool, sec: u64, nanos: u32) -> Option<i32> {
    if nanos >= 1_000_000_000 {
        return None;
    }
    let whole = if prior {
        -(sec as i128) - (if nanos > 0 { 1 } else { 0 })
    } else {
        sec as i128
    };
    if whole < i64::MIN as i128 || whole > i64::MAX as i128 {
        return None;
    }
    let d = day(whole as i64);
    if d < i32::MIN as i64 || d > i32::MAX as i64 {
        None
    } else {
        Some(d as i32)
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    fn midnight(k:i64) requires i64::MIN<k*86400-28800<=i64::MAX {
        let t=(k as i128*86400-28800) as i64;
        let yesterday=day(t-1);
        let today=day(t);
        assert(yesterday==k-1 && today==k);
    }
    fn wall_clock(k:i32) requires k>0 {
        let midnight=(k as u64)*86400-28800;
        let prev=epoch_day(false,midnight-1,0);
        let now=epoch_day(false,midnight,0);
        assert(now==Some(k) && prev==Some((k-1) as i32));
    }
    fn march(y:i32) requires 1<=y<=9999 {
        let prev=previous(y,3,1).unwrap();
        assert(prev.0==y && prev.1==2 && prev.2==if leap(y as int){29int}else{28int});
        let text=spelling(prev.0,prev.1,prev.2).unwrap();
        if y==2024 {
            assert(iso(2024,2,29)==seq!['2','0','2','4','-','0','2','-','2','9']) by(compute);
            assert(text@==seq!['2','0','2','4','-','0','2','-','2','9']);
        }
    }
}
