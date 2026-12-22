//! Exact search over normalized title and alias bytes, shared with the upload tools.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn matches_at(text: Seq<u8>, alias: Seq<u8>, pos: int) -> bool {
        &&& 0 <= pos
        &&& 0 < alias.len()
        &&& pos + alias.len() <= text.len()
        &&& forall |k:int| 0 <= k < alias.len() ==> text[pos + k] == alias[k]
    }
    pub open spec fn positions(text:Seq<u8>,word:Seq<u8>,n:nat)->Seq<usize> decreases n {
        if n==0 {Seq::empty()} else {
            let old=positions(text,word,(n-1) as nat);
            if matches_at(text,word,n-1) {old.push((n-1) as usize)} else {old}
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == matches_at(text@, alias@, pos as int)))]
pub fn at(text: &[u8], alias: &[u8], pos: usize) -> bool {
    if alias.is_empty() || pos > text.len() || alias.len() > text.len() - pos {
        return false;
    }
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= alias.len(), alias.len()>0, pos + alias.len() <= text.len(),
            forall |j:int| 0 <= j < k ==> text[pos+j] == alias[j],
        decreases alias.len()-k))]
    while k < alias.len() {
        if text[pos + k] != alias[k] {
            return false;
        }
        k += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (exists |pos:int| #[trigger] matches_at(text@, alias@, pos))))]
pub fn title_hit(text: &[u8], alias: &[u8]) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= text.len(),
            forall |pos:int| 0 <= pos < i ==> ! #[trigger] matches_at(text@, alias@, pos),
        decreases text.len()-i))]
    while i < text.len() {
        if at(text, alias, i) {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (exists |k:int| #![trigger aliases[k]] 0 <= k < aliases.len() &&
        exists |pos:int| #[trigger] matches_at(text@, aliases[k]@, pos))))]
pub fn any_title_hit(text: &[u8], aliases: &[Vec<u8>]) -> bool {
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant k <= aliases.len(),
            forall |j:int| #![trigger aliases[j]] 0 <= j < k ==>
                !(exists |pos:int| #[trigger] matches_at(text@, aliases[j]@, pos)),
        decreases aliases.len()-k))]
    while k < aliases.len() {
        if title_hit(text, &aliases[k]) {
            return true;
        }
        k += 1;
    }
    false
}

// Both the CLI and the replacement request use this same normalized input.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Screened<'a> {
    pub text: &'a str,
    pub blank: bool,
    pub compact: Vec<u8>,
    pub words: Vec<u8>,
    pub compact_aliases: &'a [Vec<u8>],
    pub word_aliases: &'a [Vec<u8>],
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn contains_alias(s:Seq<u8>,a:Seq<Vec<u8>>)->bool {
        exists |k:int| #![trigger a[k]] 0<=k<a.len() &&
            exists |p:int| #[trigger] matches_at(s,a[k]@,p)
    }
    pub open spec fn blocked(t:Screened)->bool {
        contains_alias(t.compact@,t.compact_aliases@) || contains_alias(t.words@,t.word_aliases@)
    }
}
// A single short ASCII word is already NFKD. Preserve the exact
// compact and space-delimited views used by the two alias sets.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
        r.is_some()==(0<s.len()<=12 && forall|k:int|0<=k<s.len() ==> latin(#[trigger] s[k])),
        r.is_some() ==> r.unwrap().0@==lower(s@) && r.unwrap().1@==seq![32u8]+lower(s@)+seq![32u8]))]
pub fn ascii_word(s: &[u8]) -> Option<(Vec<u8>, Vec<u8>)> {
    if s.is_empty() || s.len() > 12 {
        return None;
    }
    let mut compact = Vec::new();
    let mut words = Vec::new();
    words.push(32u8);
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),compact.len()==i,
            words@==seq![32u8]+compact@,
            forall|k:int|0<=k<i ==> latin(#[trigger] s[k]) && compact@[k]==lower(s@)[k],
            decreases s.len()-i))]
    while i < s.len() {
        let c = match s[i] {
            65..=90 => s[i] + 32,
            97..=122 | 48..=57 => s[i],
            _ => return None,
        };
        compact.push(c);
        words.push(c);
        #[cfg(verus_keep_ghost)]
        proof! {assert(words@ =~=seq![32u8]+compact@);assert(c==lower(s@)[i as int]);}
        i += 1;
    }
    words.push(32);
    #[cfg(verus_keep_ghost)]
    proof! {assert(compact@ =~=lower(s@));assert(words@ =~=seq![32u8]+compact@+seq![32u8]);}
    Some((compact, words))
}
impl Screened<'_> {
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==blocked(*self)))]
    pub fn forbidden(&self) -> bool {
        any_title_hit(&self.compact, self.compact_aliases)
            || any_title_hit(&self.words, self.word_aliases)
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn latin(c:u8)->bool{48<=c<=57 || 65<=c<=90 || 97<=c<=122}
    pub open spec fn lower(s:Seq<u8>)->Seq<u8>{
        Seq::new(s.len(),|i:int|if 65<=s[i]<=90{(s[i]+32) as u8}else{s[i]})
    }
}

// Count overlapping hits, including repeated characters. For nonempty UTF-8
// words a matching first byte cannot be a continuation byte.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r@.len() <= text.len(),r@==positions(text@,word@,text@.len()),
    forall |i:int| #![trigger r@[i]] 0 <= i < r@.len() ==> matches_at(text@, word@, r@[i] as int),
    forall |i:int,j:int| 0 <= i < j < r@.len() ==> r@[i] < r@[j],
    forall |p:int| #[trigger] matches_at(text@, word@, p) ==>
        exists |k:int| 0 <= k < r@.len() && r@[k] == p))]
pub fn word_hits(text: &[u8], word: &[u8]) -> Vec<usize> {
    let mut hits = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant hits.len() <= i <= text.len(),hits@==positions(text@,word@,i as nat),
            forall |k:int| 0 <= k < hits.len() ==> #[trigger] hits@[k] < i &&
                matches_at(text@, word@, hits@[k] as int),
            forall |k:int,j:int| 0 <= k < j < hits.len() ==> hits@[k] < hits@[j],
            forall |p:int| p < i && #[trigger] matches_at(text@, word@, p) ==>
                exists |k:int| 0 <= k < hits.len() && hits@[k] == p,
        decreases text.len()-i))]
    while i < text.len() {
        if at(text, word, i) {
            let mut next = hits;
            next.push(i);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall |p:int| p <= i && #[trigger] matches_at(text@, word@, p) implies
                    exists |k:int| 0 <= k < next.len() && next@[k] == p by {
                    if p == i {
                        assert(next@[next.len()-1] == p);
                    } else {
                        let k = choose |k:int| 0 <= k < hits.len() && hits@[k] == p;
                        assert(0 <= k < next.len() && next@[k] == p);
                    }
                }
            }
            hits = next;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(hits@==positions(text@,word@,(i+1) as nat));}
        i += 1;
    }
    hits
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == (if nth.is_some() { 0 < nth.unwrap() <= hits.len() } else { hits.len() == 1 }),
    r.is_some() ==> r.unwrap() == hits[if nth.is_some() { nth.unwrap()-1 } else { 0int }]))]
pub fn select_hit(hits: &[usize], nth: Option<usize>) -> Option<usize> {
    match nth {
        Some(n) if n > 0 && n <= hits.len() => Some(hits[n - 1]),
        None if hits.len() == 1 => Some(hits[0]),
        _ => None,
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn flattened(s:Seq<u8>,n:nat)->Seq<u8> decreases n {
        if n==0 {Seq::empty()} else {
            let before=flattened(s,(n-1) as nat);
            if s[n-1]==10 {before} else {before.push(s[n-1])}
        }
    }
    pub open spec fn boundary(s:Seq<u8>,i:int)->bool {
        i==s.len() || (0<=i<s.len() && (s[i]<128 || s[i]>=192))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==flattened(s@,s.len() as nat)))]
pub fn plain(s: &[u8]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        out@==flattened(s@,i as nat),decreases s.len()-i))]
    while i < s.len() {
        if s[i] != 10 {
            out.push(s[i]);
        }
        i += 1;
    }
    out
}

// Even on untrusted byte inputs never return an offset inside a code point.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let hits=positions(s@,word@,s@.len());
    let k=if nth.is_some() {nth.unwrap()-1} else {0int};
    let lo=hits[k] as int;
    &&& r.is_some()==((nth.is_some() || hits.len()==1) && 0<=k<hits.len() &&
        boundary(s@,lo) && boundary(s@,lo+word.len()))
    &&& r.is_some() ==> r.unwrap().0==lo
}),r.is_some() ==> ({
    let (a,b)=r.unwrap();
    &&& matches_at(s@,word@,a as int) && b==a+word.len() && a<b<=s.len()
    &&& boundary(s@,a as int) && boundary(s@,b as int)
})))]
pub fn locate(s: &[u8], word: &[u8], nth: Option<usize>) -> Option<(usize, usize)> {
    let hits = word_hits(s, word);
    let lo = select_hit(&hits, nth)?;
    let hi = lo + word.len();
    if (128..192).contains(&s[lo]) || (hi < s.len() && (128..192).contains(&s[hi])) {
        None
    } else {
        Some((lo, hi))
    }
}

// First cumulative UTF-8 boundary strictly past a byte of the occurrence.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(exists |j:int| 0<=j<s.len() && (#[trigger] s[j]).0>at),
    r.is_some() ==> r.unwrap()<s.len() && s[r.unwrap() as int].0>at &&
        forall |k:int| 0<=k<r.unwrap() ==> (#[trigger] s[k]).0<=at))]
pub fn span(s: &[(usize, i64, i64)], at: usize) -> Option<usize> {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        forall |k:int| 0<=k<i ==> (#[trigger] s[k]).0<=at,
        decreases s.len()-i))]
    while i < s.len() {
        if s[i].0 > at {
            return Some(i);
        }
        i += 1;
    }
    None
}

// Walk 24 Unicode starts on either side of a byte match. The adapter supplies
// UTF-8. Even malformed byte input never leads to an invalid slice.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn before(s:Seq<u8>,i:int,n:nat)->int decreases i {
        if i<=0 || n==0 {i}else{before(s,i-1,if boundary(s,i-1){(n-1) as nat}else{n})}
    }
    pub open spec fn after(s:Seq<u8>,i:int,n:nat)->int decreases s.len()-i {
        if i>=s.len() || (n==0 && boundary(s,i)){i}
        else{after(s,i+1,if boundary(s,i){(n-1) as nat}else{n})}
    }
    pub open spec fn context(s:Seq<u8>,a:int,b:int,c:Seq<Vec<u8>>)->bool {
        let window=s.subrange(before(s,a,24),after(s,b,24));
        exists |i:int| #![trigger c[i]] 0<=i<c.len() &&
            exists |p:int| #[trigger] matches_at(window,c[i]@,p)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(a<b<=s.len() && (canonical || c.len()==0 || context(s@,a as int,b as int,c@)))))]
pub fn contextual(s: &[u8], a: usize, b: usize, canonical: bool, c: &[Vec<u8>]) -> bool {
    if a >= b || b > s.len() {
        return false;
    }
    if canonical || c.is_empty() {
        return true;
    }
    let mut lo = a;
    let mut n = 24usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant lo<=a<b<=s.len(),
        before(s@,lo as int,n as nat)==before(s@,a as int,24),decreases lo))]
    while lo > 0 && n > 0 {
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(before,2);}
        lo -= 1;
        if !(128..192).contains(&s[lo]) {
            n -= 1;
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(lo==before(s@,a as int,24));}
    let mut hi = b;
    n = 24;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant lo==before(s@,a as int,24),lo<=a<b<=hi<=s.len(),
        after(s@,hi as int,n as nat)==after(s@,b as int,24),decreases s.len()-hi))]
    while hi < s.len() && (n > 0 || (128..192).contains(&s[hi])) {
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(after,2);}
        if !(128..192).contains(&s[hi]) {
            n -= 1;
        }
        hi += 1;
    }
    let window = s.split_at(hi).0.split_at(lo).1;
    #[cfg(verus_keep_ghost)]
    proof! {assert(hi==after(s@,b as int,24));assert(window@ =~= s@.subrange(lo as int,hi as int));}
    super::alias_allowed(canonical, !c.is_empty(), any_title_hit(window, c))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(b<=0 || parts.len()==0 || exists |i:int| 0<=i<parts.len() && ({
        let p=#[trigger] parts[i];
        0<=a<b && 0<=p.0<p.1 && a<p.1 && p.0<b
    }))))]
pub fn included(parts: &[(i64, i64)], a: i64, b: i64) -> bool {
    if b <= 0 || parts.is_empty() {
        return true;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=parts.len(),
        forall |j:int| 0<=j<i ==> !({
            let p=#[trigger] parts[j];0<=a<b && 0<=p.0<p.1 && a<p.1 && p.0<b
        }),decreases parts.len()-i))]
    while i < parts.len() {
        if super::keyword_overlap(a, b, parts[i].0, parts[i].1) {
            return true;
        }
        i += 1;
    }
    false
}
