//! Cover copy and its visual line breaks. The directory label is deliberately
//! absent from the new posting format. Never guess a format from punctuation.
use super::{fields, names};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn omit_lf(s: Seq<char>, n:nat)->Seq<char> decreases n {
        if n==0 { Seq::empty() } else {
            let prev=omit_lf(s,(n-1) as nat);
            if s[n-1]=='\n' {prev} else {prev.push(s[n-1])}
        }
    }
    pub open spec fn allowed(c:char)->bool {
        c as int >= 32 && !(127 <= c as int <= 159) && c as int != 8232 && c as int != 8233
    }
    pub open spec fn legal(s:Seq<char>)->bool {
        &&& 1<=s.len()<=80
        &&& !fields::space(s[0] as int) && !fields::space(s.last() as int)
        &&& forall |i:int| 0<=i<s.len() ==> allowed(#[trigger] s[i])
    }
    pub open spec fn formatted(prefix:Seq<char>,display:Seq<char>)->Seq<char> {
        prefix + seq!['：'] + omit_lf(display,display.len())
    }
    pub open spec fn day(s:Seq<u8>)->Seq<u8>{
        seq![s[0],s[1],s[2],s[3],45u8,s[4],s[5],45u8,s[6],s[7]]
    }
    pub open spec fn lead(s:Seq<u8>,name:Seq<char>)->Seq<char>{
        seq![s[2] as char,s[3] as char,s[4] as char,s[5] as char,s[6] as char,s[7] as char,' ']+name
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(s.len()==8 && super::calendar::date(day(s@)).is_some() && legal(name@)),
    r.is_some() ==> r.unwrap()@==lead(s@,name@)))]
pub fn prefix(s: &[u8], name: &str) -> Option<String> {
    if s.len() != 8 || !legal_text(name) {
        return None;
    }
    let iso = [s[0], s[1], s[2], s[3], b'-', s[4], s[5], b'-', s[6], s[7]];
    #[cfg(verus_keep_ghost)]
    proof! {assert(iso@ =~= day(s@));}
    super::calendar::parse(&iso)?;
    let mut out = String::new();
    out.push(s[2] as char);
    out.push(s[3] as char);
    out.push(s[4] as char);
    out.push(s[5] as char);
    out.push(s[6] as char);
    out.push(s[7] as char);
    out.push(' ');
    out.push_str(name);
    Some(out)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==legal(text@)))]
pub fn legal_text(text: &str) -> bool {
    let chars: Vec<char> = text.chars().collect();
    if chars.is_empty()
        || chars.len() > 80
        || fields::whitespace(chars[0])
        || fields::whitespace(chars[chars.len() - 1])
    {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=chars.len(),chars@==text@,
        forall |j:int| 0<=j<i ==> allowed(#[trigger] chars[j]),decreases chars.len()-i))]
    while i < chars.len() {
        if matches!(chars[i] as u32, 0..=31|127..=159|8232|8233) {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r@==omit_lf(display@,display@.len())))]
pub fn plain(display: &str) -> String {
    let chars: Vec<char> = display.chars().collect();
    let mut s = String::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=chars.len(),chars@==display@,
        s@==omit_lf(display@,i as nat),decreases chars.len()-i))]
    while i < chars.len() {
        if chars[i] != '\n' {
            s.push(chars[i]);
        }
        i += 1;
    }
    s
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(legal(prefix@) && legal(omit_lf(display@,display@.len())) &&
        legal(formatted(prefix@,display@))),
    r.is_some() ==> r.unwrap()@==formatted(prefix@,display@)))]
pub fn compose(prefix: &str, display: &str) -> Option<String> {
    let copy = plain(display);
    if !legal_text(prefix) || !legal_text(&copy) {
        return None;
    }
    let mut out = String::new();
    out.push_str(prefix);
    out.push('：');
    out.push_str(&copy);
    if legal_text(&out) { Some(out) } else { None }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(legal(t.text@) && !names::blocked(*t)),
    r.is_some() ==> r.unwrap()@=="--title="@+t.text@))]
pub fn argument(t: &names::Screened<'_>) -> Option<String> {
    if !legal_text(t.text) || t.forbidden() {
        return None;
    }
    let mut result = String::new();
    result.push_str("--title=");
    result.push_str(t.text);
    Some(result)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@=="title="@+text@))]
pub fn metadata(text: &str) -> String {
    let mut s = String::new();
    s.push_str("title=");
    s.push_str(text);
    s
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn titled(o:Seq<(&str,fields::Atom)>,t:Seq<u8>)->bool{
        let v=fields::string(fields::field(o,"title"));
        t.len()>0 && v.is_some() && v.unwrap()@==t
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==titled(o@,title@)))]
pub fn matches(o: &fields::Fields<'_>, title: &[u8]) -> bool {
    if let Some(v) = fields::text(fields::read(o, "title")) {
        !title.is_empty() && super::editing::same_bytes(v, title)
    } else {
        false
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(titled(body@,expected@) && titled(part@,expected@)
        && fields::array_len(fields::field(body@,"videos"))==Some(1usize))))]
pub fn request(body: &fields::Fields<'_>, part: &fields::Fields<'_>, expected: &[u8]) -> bool {
    matches(body, expected)
        && matches(part, expected)
        && fields::length(fields::read(body, "videos")) == Some(1)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(titled(seal@,parsed@) && raw@==expected@ && saved@==expected@)))]
pub fn claim(
    seal: &fields::Fields<'_>,
    parsed: &[u8],
    raw: &str,
    saved: &str,
    expected: &str,
) -> bool {
    matches(seal, parsed) && raw == expected && saved == expected
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==if selected { !sealed || marker==Some(1i64) } else { sealed && absent && marker.is_none() }))]
pub fn format_allowed(selected: bool, sealed: bool, absent: bool, marker: Option<i64>) -> bool {
    if selected {
        !sealed || marker == Some(1)
    } else {
        sealed && absent && marker.is_none()
    }
}

// Rebuild a new seal from its registered prefix and the canonical cover copy.
// The already flattened copy cannot acquire a second set of line breaks.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(marker==Some(1i64) && legal(prefix@) && legal(copy@) && legal(title@) &&
       copy@==omit_lf(copy@,copy@.len()) && title@==prefix@+seq!['：']+copy@)))]
pub fn locked(marker: Option<i64>, prefix: &str, copy: &str, title: &str) -> bool {
    if marker != Some(1) || plain(copy).as_str() != copy {
        return false;
    }
    let Some(full) = compose(prefix, copy) else {
        return false;
    };
    full.as_str() == title
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(date.len()==8 && super::calendar::date(day(date@)).is_some() && legal(name@) &&
        legal(lead(date@,name@)) && legal(omit_lf(display@,display@.len())) &&
        legal(formatted(lead(date@,name@),display@))),
    r.is_some() ==> r.unwrap()@==lead(date@,name@)+seq!['：']+omit_lf(display@,display@.len())))]
pub fn published(date: &[u8], name: &str, display: &str) -> Option<String> {
    let stamp = prefix(date, name)?;
    compose(&stamp, display)
}

#[cfg(verus_keep_ghost)]
verus! {
    // The complete title is stored directly in the evidence. With the
    // same prefix it distinguishes exactly the copies left after removing LF.
    pub fn paired_titles(prefix:&str,a:&str,b:&str)->(titles:(Option<String>,Option<String>))
        ensures titles.0.is_some() && titles.1.is_some() ==>
            ((titles.0.unwrap()@==titles.1.unwrap()@) ==
                (omit_lf(a@,a@.len())==omit_lf(b@,b@.len())))
    {
        let first=compose(prefix,a);
        let second=compose(prefix,b);
        proof {
            if first.is_some() && second.is_some() {
                let n=prefix@.len()+1;
                assert(first.unwrap()@.skip(n as int) =~= omit_lf(a@,a@.len()));
                assert(second.unwrap()@.skip(n as int) =~= omit_lf(b@,b@.len()));
            }
        }
        (first,second)
    }

    fn rejection(a:&fields::Fields,b:&fields::Fields,seal:&fields::Fields,expected:&[u8],
        raw:&str,saved:&str,argument:&str){
        if claim(seal,expected,raw,saved,argument) && request(a,b,expected){
            assert(titled(a@,expected@) && titled(b@,expected@) && titled(seal@,expected@));
            assert(raw@==saved@ && saved@==argument@);
            assert(fields::array_len(fields::field(a@,"videos"))==Some(1usize));
        }
    }
    fn different_copy(p:&str,a:&str,b:&str){
        let x=compose(p,a);
        let y=compose(p,b);
        proof {
            if x.is_some() && y.is_some() && x.unwrap()@==y.unwrap()@{
                let off=p@.len()+1;
                let s=x.unwrap()@;
                assert(s.skip(off as int) =~= omit_lf(a@,a@.len()));
                assert(s.skip(off as int) =~= omit_lf(b@,b@.len()));
                assert(omit_lf(a@,a@.len())==omit_lf(b@,b@.len()));
            }
        }
    }
}
