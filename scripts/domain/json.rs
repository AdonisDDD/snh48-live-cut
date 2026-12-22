//! Numeric JSON arrays over the exact number tokens returned by the reader.
//! None is *one* non-number, never a reason to compact or reorder an array.
use super::codec::{cut, nanos};
use super::tree::Node;
#[cfg(verus_keep_ghost)]
use super::tree::{at, field, items, list, numeric};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub type Numbers<'a> = [Option<&'a [u8]>];
#[cfg(verus_keep_ghost)]
verus! {
    use super::codec::time;
    pub open spec fn projected<'a,T>(x:Node<'a,T>)->Seq<Option<&'a [u8]>> {
        Seq::new(items(x).len(), |i:int| numeric(at(x,i)))
    }
    pub open spec fn moment<T>(x:Node<T>)->int {time(numeric(x))}
    pub open spec fn precision(x:Node)->int {
        match x {Node::Num(s)=>super::codec::unbounded_ns(s@),_=>-1}
    }
    proof fn limit_of(x:Node)
        ensures moment(x)==(if precision(x)>i64::MAX {-1int} else {precision(x)})
    {
        if let Node::Num(s)=x {super::codec::representation(s@);}
    }
    pub open spec fn times(s:Seq<Option<&[u8]>>)->Seq<int>{
        Seq::new(s.len(),|i:int|time(s[i]))
    }
    pub open spec fn legal(s:Seq<Option<&[u8]>>)->bool{
        forall |i:int| 0<=i<s.len() ==> #[trigger] time(s[i])>=0
    }
    pub open spec fn ordered(x:Seq<int>,a:int,b:int)->bool{
        &&& 0<=a<b && x.len()>0
        &&& forall |i:int| 0<=i<x.len() ==> a<=#[trigger] x[i]<b
        &&& forall |i:int,j:int| 0<=i && i+1==j && j<x.len() ==> x[i]<x[j]
    }
}
// Keep the numeric lexeme borrowed from Number::as_str. In particular,
// a string containing digits never becomes a timestamp.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(moment(*x)>=0),r.is_some() ==> r.unwrap()==moment(*x),
    r.is_some()==(0<=precision(*x)<=i64::MAX),r.is_some() ==> r.unwrap()==precision(*x)))]
pub fn timestamp(x: &Node) -> Option<i64> {
    #[cfg(verus_keep_ghost)]
    proof! {limit_of(*x);}
    nanos(x.number())
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==list(*x),
    r.is_some() ==> r.unwrap()@==projected(*x),
    r.is_some() ==> r.unwrap().len()==items(*x).len() &&
        forall |i:int| 0<=i<items(*x).len() ==> #[trigger] r.unwrap()@[i]==numeric(items(*x)[i])))]
pub fn numbers<'a, T>(x: &Node<'a, T>) -> Option<Vec<Option<&'a [u8]>>> {
    let Node::Array(rows) = x else {
        return None;
    };
    let mut out = Vec::with_capacity(rows.len());
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        out.len()<=rows.len(),
        forall |i:int| 0<=i<out.len() ==> #[trigger] out@[i]==numeric(rows@[i]),
        decreases rows.len()-out.len()))]
    while out.len() < rows.len() {
        let entry = rows[out.len()].number();
        out.push(entry);
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(out@ =~= projected(*x)); }
    Some(out)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(list(*x) && items(*x).len()==2 && 0<=moment(at(*x,0)) &&
        moment(at(*x,0))+50000000<=moment(at(*x,1))<=limit),
    r.is_some()==(items(*x).len()==2 && 0<=precision(at(*x,0)) &&
        precision(at(*x,0))+50000000<=precision(at(*x,1))<=limit),
    r.is_some() ==> r.unwrap().0==precision(at(*x,0)) && r.unwrap().1==precision(at(*x,1))))]
pub fn range(x: &Node, limit: i64) -> Option<(i64, i64)> {
    #[cfg(verus_keep_ghost)]
    proof! {limit_of(at(*x,0));limit_of(at(*x,1));}
    cut(
        Some(x.rows().len()),
        x.slot(0).number(),
        x.slot(1).number(),
        limit,
    )
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==legal(s@),
    r.is_some() ==> r.unwrap().len()==s.len() &&
        forall |i:int| 0<=i<s.len() ==> #[trigger] r.unwrap()@[i]==time(s[i])))]
pub fn decode(s: &Numbers<'_>) -> Option<Vec<i64>> {
    let mut a = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant a.len()<=s.len(),
        forall |i:int| 0<=i<a.len() ==> #[trigger] a@[i]==time(s[i]) && a@[i]>=0,
        decreases s.len()-a.len()))]
    while a.len() < s.len() {
        let n = nanos(s[a.len()])?;
        a.push(n);
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert forall |i:int| 0<=i<s.len() implies #[trigger] time(s[i])>=0 by {assert(a@[i]>=0);}}
    Some(a)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(words==s.len() && exact && ordered(times(s@),a as int,b as int)),
    r.is_some() ==> r.unwrap().len()==s.len() &&
        forall |i:int| 0<=i<s.len() ==> #[trigger] r.unwrap()@[i]==time(s[i])))]
pub fn onsets(words: usize, s: &Numbers<'_>, exact: bool, a: i64, b: i64) -> Option<Vec<i64>> {
    if words != s.len() || !exact {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        if ordered(times(s@),a as int,b as int) {
            assert forall |i:int| 0<=i<s.len() implies #[trigger] time(s[i])>=0 by {
                assert(times(s@)[i]>=a);
            }
        }
    }
    let t = decode(s)?;
    let valid = super::aligned(words, &t, exact, a, b);
    #[cfg(verus_keep_ghost)]
    proof! {
        let x=times(s@);
        if valid {
            assert forall |i:int| 0<=i<s.len() implies a<=#[trigger] x[i]<b by {assert(t@[i]==x[i]);}
            assert forall |i:int,j:int| 0<=i && i+1==j && j<s.len() implies x[i]<x[j] by {assert(t@[i]<t@[j]);}
        }else if ordered(x,a as int,b as int){
            assert forall |i:int| 0<=i<t.len() implies a<=#[trigger] t@[i]<b by {assert(a<=x[i]<b);}
            assert forall |i:int,j:int| 0<=i && i+1==j && j<t.len() implies t@[i]<t@[j] by {assert(x[i]<x[j]);}
        }
    }
    if valid { Some(t) } else { None }
}

// Only the text payload is normalized by the caller. Keep every token,
// including a punctuation-only token whose clock slot must not disappear.
pub type Transcript<'a> = Node<'a, Vec<char>>;
// The frequent case needs no Unicode table lookup. Leave other scripts
// and punctuation to the Rust classifier, without discarding a clock slot.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn basic(c:char)->bool {
        let u=c as u32;
        0x4e00<=u<=0x9fff || 48<=u<=57 || 65<=u<=90 || 97<=u<=122
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.0@==s@,r.1==(forall |i:int| 0<=i<s@.len() ==> basic(#[trigger] s@[i]))))]
pub fn token_chars(s: &str) -> (Vec<char>, bool) {
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=chars.len(),chars@==s@,
        forall |j:int| 0<=j<i ==> basic(#[trigger] s@[j]),
        decreases chars.len()-i))]
    while i < chars.len() {
        if !matches!(chars[i], '一'..='鿿' | '0'..='9' | 'a'..='z' | 'A'..='Z') {
            return (chars, false);
        }
        i += 1;
    }
    (chars, true)
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn characters(x:Transcript)->Seq<char>{
        match x{Node::Text(v)=>v@,_=>Seq::empty()}
    }
    pub open spec fn text(w:Seq<Transcript>)->bool {
        forall |i:int| 0<=i<w.len() ==> (#[trigger] w[i]) is Text
    }
    pub open spec fn stamped(word:Seq<char>,t:int)->Seq<(i64,char)>{
        Seq::new(word.len(),|j:int|(t as i64,word[j]))
    }
    pub open spec fn speech(w:Seq<Transcript>,t:Seq<int>,n:nat)->Seq<(i64,char)> decreases n{
        if n==0{Seq::empty()}else{
            speech(w,t,(n-1) as nat)+stamped(characters(w[n-1]),t[n-1])
        }
    }
    pub open spec fn words<'a>(row:Transcript<'a>)->Seq<Transcript<'a>>{items(field(row,"tokens"))}
    pub open spec fn clock(row:Transcript)->Seq<int>{times(projected(field(row,"times")))}
    pub open spec fn ready(row:Transcript)->bool{
        &&& list(field(row,"tokens")) && list(field(row,"times"))
        &&& words(row).len()==clock(row).len() && text(words(row))
        &&& ordered(clock(row),moment(field(row,"start")),moment(field(row,"end")))
    }
    pub open spec fn result(row:Transcript)->Seq<(i64,char)>{
        speech(words(row),clock(row),words(row).len())
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==ready(*row),r.is_some() ==> r.unwrap()@==result(*row),
    r.is_some() ==> list(field(*row,"times")) &&
        forall |k:int| 0<=k<words(*row).len() ==>
            (#[trigger] at(field(*row,"times"),k)) is Num))]
pub fn anchors(row: &Transcript) -> Option<Vec<(i64, char)>> {
    let Node::Array(words) = row.key("tokens") else {
        return None;
    };
    let times = numbers(row.key("times"))?;
    let out = stamped_words(
        words,
        &times,
        row.key("start").number(),
        row.key("end").number(),
    )?;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |k:int| 0<=k<words.len() implies (#[trigger] at(field(*row,"times"),k)) is Num by {
            assert(clock(*row)[k]>=0);
        }
    }
    Some(out)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let x=times(s@);
    &&& r.is_some()==(w.len()==s.len() && text(w@) && ordered(x,time(start),time(end)))
    &&& r.is_some() ==> r.unwrap()@==speech(w@,x,w.len() as nat)
})))]
fn stamped_words(
    w: &[Transcript],
    s: &Numbers<'_>,
    start: Option<&[u8]>,
    end: Option<&[u8]>,
) -> Option<Vec<(i64, char)>> {
    let a = nanos(start)?;
    let b = nanos(end)?;
    let t = onsets(w.len(), s, true, a, b)?;
    let mut out = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=w.len()==s.len()==t.len(),
        forall |k:int| 0<=k<t.len() ==> #[trigger] t@[k]==time(s[k]),
        forall |k:int| 0<=k<i ==> (#[trigger] w[k]) is Text,
        out@==speech(w@,times(s@),i as nat),
        decreases w.len()-i))]
    while i < w.len() {
        let Node::Text(word) = &w[i] else {
            return None;
        };
        let at = t[i];
        let mut j = 0usize;
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant
            j<=word.len(), out@==speech(w@,times(s@),i as nat)+stamped(word@,at as int).take(j as int),
            decreases word.len()-j))]
        while j < word.len() {
            out.push((at, word[j]));
            #[cfg(verus_keep_ghost)]
            proof! {
                let m=stamped(word@,at as int);
                assert(m.take(j+1) =~= m.take(j as int).push(m[j as int]));
                assert(out@ =~= speech(w@,times(s@),i as nat)+m.take(j+1));
            }
            j += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(speech,2);assert(speech(w@,times(s@),(i+1) as nat)==out@);}
        i += 1;
    }
    Some(out)
}

pub type Span = (usize, i64, i64);
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn size(w:Seq<Vec<u8>>,n:nat)->int decreases n{
        if n==0{0int}else{size(w,(n-1) as nat)+w[n-1]@.len()}
    }
    pub open spec fn fits(w:Seq<Vec<u8>>,s:Seq<u8>,i:int)->bool {
        w[i]@.len()==0 || super::names::matches_at(s,w[i]@,size(w,i as nat))
    }
    pub open spec fn spans(w:Seq<Vec<u8>>,x:Seq<int>,end:int,n:nat)->Seq<Span> decreases n{
        if n==0{Seq::empty()}else{
            let prior=spans(w,x,end,(n-1) as nat);
            if w[n-1]@.len()==0{prior}else{
                prior.push((size(w,n) as usize,x[n-1] as i64,
                    (if n==w.len(){end}else{x[n as int]}) as i64))
            }
        }
    }
}
// Missing or malformed tokens are rejected by the serde adapter. Empty
// normalized tokens keep their clock slots but contribute no searchable bytes.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let x=times(s@);
    &&& r.is_some()==(w.len()==s.len() && ordered(x,a as int,b as int) &&
        0<text.len()==size(w@,w.len() as nat) &&
        forall |j:int| 0<=j<w.len() ==> #[trigger] fits(w@,text@,j))
    &&& r.is_some() ==> r.unwrap()@==spans(w@,x,b as int,w.len() as nat)
    &&& r.is_some() ==> r.unwrap().len()>0 && r.unwrap()@.last().0==text.len() &&
        forall|j:int|0<=j<r.unwrap().len() ==> 0<(#[trigger] r.unwrap()@[j]).0<=text.len()
})))]
pub fn tokens(w: &[Vec<u8>], s: &Numbers<'_>, text: &[u8], a: i64, b: i64) -> Option<Vec<Span>> {
    if text.is_empty() {
        return None;
    }
    let t = onsets(w.len(), s, true, a, b)?;
    let mut out = Vec::new();
    let mut i = 0usize;
    let mut pos = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=w.len()==t.len()==s.len(),pos==size(w@,i as nat),pos<=text.len(),
        (out.len()==0 && pos==0) || (out.len()>0 && out@.last().0==pos),
        forall|j:int|0<=j<out.len() ==> 0<(#[trigger] out@[j]).0<=pos,
        forall |j:int| 0<=j<t.len() ==> #[trigger] t@[j]==time(s[j]),
        forall |j:int| 0<=j<i ==> #[trigger] fits(w@,text@,j),
        out@==spans(w@,times(s@),b as int,i as nat),
        decreases w.len()-i))]
    while i < w.len() {
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(size,2);reveal_with_fuel(spans,2);}
        if !w[i].is_empty() {
            if !super::names::at(text, &w[i], pos) {
                #[cfg(verus_keep_ghost)]
                proof! {assert(!fits(w@,text@,i as int));}
                return None;
            }
            pos += w[i].len();
            let end = if i + 1 < t.len() { t[i + 1] } else { b };
            out.push((pos, t[i], end));
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(fits(w@,text@,i as int));}
        i += 1;
    }
    if pos == text.len() { Some(out) } else { None }
}
