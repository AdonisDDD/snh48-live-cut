//! Assemble searchable text in source order, retaining an exclusive end
//! byte for each speech span. Only unambiguous token clocks refine a row.
#[cfg(verus_keep_ghost)]
use super::tree::{at, field, items, list};
use super::{
    codec, fields,
    json::{self, Span},
    names,
    tree::Node,
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn drop_char(c:char)->bool{
        fields::space(c as int) || "，。！？：；、,.!?;:…“”‘’「」"@.contains(c)
    }
    pub open spec fn letter(c:char)->char{
        if 'A'<=c<='Z'{((c as int)+32) as char}else{c}
    }
    pub open spec fn direct(c:char)->bool{
        drop_char(c) || (c as int)<128 || '一'<=c<='鿿'
    }
    pub open spec fn stripped(s:Seq<char>,n:nat)->Seq<char> decreases n{
        if n==0{Seq::empty()}else{
            let p=stripped(s,(n-1) as nat);
            if drop_char(s[n-1]){p}else{p.push(letter(s[n-1]))}
        }
    }
}
// ASCII plus the CJK unified block needs no Unicode case table. Leave
// other codepoints intact for Rust's per-character lowercase expansion.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.0@==stripped(s@,s@.len()),
    r.1==(forall|i:int|0<=i<s@.len() ==> #[trigger] direct(s@[i]))))]
pub fn strip(s: &str) -> (String, bool) {
    let raw: Vec<char> = s.chars().collect();
    let mut v = String::new();
    let mut done = true;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant raw@==s@,i<=raw.len(),v@==stripped(s@,i as nat),
        done==(forall|j:int|0<=j<i ==> #[trigger] direct(raw@[j])),
        decreases raw.len()-i))]
    while i < raw.len() {
        let c = raw[i];
        let skip = fields::whitespace(c)
            || matches!(
                c,
                '，' | '。'
                    | '！'
                    | '？'
                    | '：'
                    | '；'
                    | '、'
                    | ','
                    | '.'
                    | '!'
                    | '?'
                    | ';'
                    | ':'
                    | '…'
                    | '“'
                    | '”'
                    | '‘'
                    | '’'
                    | '「'
                    | '」'
            );
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal_strlit("，。！？：；、,.!?;:…“”‘’「」");
            assert(skip==drop_char(c)) by{
                let all="，。！？：；、,.!?;:…“”‘’「」"@;
                assert(all =~= seq!['，','。','！','？','：','；','、',',','.','!','?',';',':','…','“','”','‘','’','「','」']);
                if all.contains(c){
                    let k=choose|k:int|0<=k<all.len() && all[k]==c;
                    assert(skip);
                }
            }
            reveal_with_fuel(stripped,2);
        }
        if !skip {
            if (c as u32) >= 128 && !('一'..='鿿').contains(&c) {
                done = false;
            }
            let folded = if (65..=90).contains(&(c as u32)) {
                (c as u8 + 32) as char
            } else {
                c
            };
            v.push(folded);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(direct(raw@[i as int])==(skip || (c as int)<128 || '一'<=c<='鿿'));
            assert(done==(forall|j:int|0<=j<=i ==> #[trigger] direct(raw@[j])));
        }
        i += 1;
    }
    (v, done)
}

pub type Doc<'a> = Node<'a, Vec<u8>>;
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn bytes(x:Doc)->Seq<u8>{
        match x{Node::Text(v)=>v@,_=>Seq::empty()}
    }
    pub open spec fn words(x:Doc,w:Seq<Vec<u8>>)->bool{
        &&& list(x) && items(x).len()==w.len()
        &&& forall|j:int|0<=j<w.len() ==> items(x)[j] is Text && (#[trigger] w[j])@==bytes(items(x)[j])
    }
    pub open spec fn typed(x:Doc)->bool{
        list(x) && forall|j:int|0<=j<items(x).len() ==> (#[trigger] items(x)[j]) is Text
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==typed(*x),r.is_some() ==> words(*x,r.unwrap()@)))]
fn tokens(x: &Doc) -> Option<Vec<Vec<u8>>> {
    let Node::Array(a) = x else { return None };
    let mut out = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant out.len()<=a.len(),a@==items(*x),
        forall|i:int|0<=i<out.len() ==> (#[trigger] a@[i]) is Text && out@[i]@==bytes(a@[i]),
        decreases a.len()-out.len()))]
    while out.len() < a.len() {
        let i = out.len();
        let Node::Text(s) = &a[i] else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(items(*x)[i as int] !is Text);}
            return None;
        };
        out.push(s.clone());
    }
    Some(out)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Query<'a> {
    pub term: &'a str,
    pub needle: Vec<u8>,
    pub aliases: Vec<(&'a str, Vec<u8>)>,
    pub context: Vec<Vec<u8>>,
    pub owner: i64,
    pub source: &'a str,
    pub topic_id: &'a str,
    pub person_id: Option<&'a str>,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize))]
pub struct Signal<'a> {
    pub term: &'a str,
    pub matched: &'a str,
    pub scope: &'static str,
    pub source: &'a str,
    pub topic_id: &'a str,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub person_id: Option<&'a str>,
    #[cfg_attr(
        not(verus_keep_ghost),
        serde(
            skip_serializing_if = "Option::is_none",
            serialize_with = "super::serialize_time"
        )
    )]
    pub start: Option<i64>,
    #[cfg_attr(
        not(verus_keep_ghost),
        serde(
            skip_serializing_if = "Option::is_none",
            serialize_with = "super::serialize_time"
        )
    )]
    pub end: Option<i64>,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn output<'a>(q:Query<'a>,matched:&'a str,time:Interval)->Signal<'a>{
        Signal{term:q.term,matched,scope:if q.owner==0{"global"}else{"member"},source:q.source,
            topic_id:q.topic_id,person_id:q.person_id,start:if time.1>0{Some(time.0)}else{None},
            end:if time.1>0{Some(time.1)}else{None}}
    }
    pub open spec fn result<'a>(t:Track,q:Query<'a>,parts:Seq<Interval>,word:&'a str,w:Seq<u8>,main:bool)
        ->Seq<Signal<'a>>{
        let v=selected(t,w,main,q.context@,parts,positions(t,w).len());
        Seq::new(v.len(),|j:int|output(q,word,v[j]))
    }
    pub open spec fn reports<'a>(t:Track,q:Query<'a>,parts:Seq<Interval>,n:nat)->Seq<Signal<'a>>
        decreases n
    {
        if n==0{result(t,q,parts,q.term,q.needle@,true)}else{
            let a=q.aliases@[n-1];
            reports(t,q,parts,(n-1) as nat)+result(t,q,parts,a.0,a.1@,false)
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==output(*q,word,time)))]
fn signal<'a>(q: &Query<'a>, word: &'a str, time: Interval) -> Signal<'a> {
    Signal {
        term: q.term,
        matched: word,
        scope: if q.owner == 0 { "global" } else { "member" },
        source: q.source,
        topic_id: q.topic_id,
        person_id: q.person_id,
        start: if time.1 > 0 { Some(time.0) } else { None },
        end: if time.1 > 0 { Some(time.1) } else { None },
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==covered(*t),
    r.is_some() ==> final(out)@==old(out)@+result(*t,*q,p@,word,w@,main)))]
fn emit<'a>(
    t: &Track,
    q: &Query<'a>,
    p: &[Interval],
    word: &'a str,
    w: &[u8],
    main: bool,
    out: &mut Vec<Signal<'a>>,
) -> Option<()> {
    let v = find(t, w, main, &q.context, p)?;
    let mut j = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant j<=v.len(),
        out@==old(out)@+Seq::new(j as nat,|i:int|output(*q,word,v@[i])),
        decreases v.len()-j))]
    while j < v.len() {
        let hit = signal(q, word, v[j]);
        #[cfg(verus_keep_ghost)]
        proof! {assert(out@.push(hit) =~= old(out)@+Seq::new(j as nat+1,|i:int|output(*q,word,v@[i])));}
        out.push(hit);
        j += 1;
    }
    Some(())
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==covered(*t),
    r.is_some() ==> r.unwrap()@==reports(*t,*q,p@,q.aliases@.len())))]
pub fn collect<'a>(t: &Track, q: &Query<'a>, p: &[Interval]) -> Option<Vec<Signal<'a>>> {
    let mut out = Vec::new();
    emit(t, q, p, q.term, &q.needle, true, &mut out)?;
    #[cfg(verus_keep_ghost)]
    proof! {assert(out@ =~= reports(*t,*q,p@,0));}
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant covered(*t),i<=q.aliases.len(),
        out@==reports(*t,*q,p@,i as nat),decreases q.aliases.len()-i))]
    while i < q.aliases.len() {
        let a = &q.aliases[i];
        emit(t, q, p, a.0, &a.1, false, &mut out)?;
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(reports,2);}
        i += 1;
    }
    Some(out)
}

// JSON comparisons are made after conversion to seconds. Compare only
// with the last value already kept, including any earlier rule or source.
#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn adjacent<T,C:Fn(&T,&T)->bool>(before:Seq<T>,item:T,after:Seq<T>,eq:C)->bool{
        if before.len()==0{after==before.push(item)}else{
            (eq.ensures((&before.last(),&item),true) && after==before) ||
            (eq.ensures((&before.last(),&item),false) && after==before.push(item))
        }
    }
    #[verifier::prophetic]
    pub open spec fn written<'a,T,E,F:Fn(&Signal<'a>)->Result<T,E>,C:Fn(&T,&T)->bool>(
        s:Seq<Signal<'a>>,n:nat,initial:Seq<T>,out:Seq<T>,encode:F,eq:C)->bool
        decreases n
    {
        if n==0{initial==out}else{
            exists|prev:Seq<T>,item:T| #[trigger] adjacent(prev,item,out,eq) &&
                encode.ensures((&s[n-1],),Ok(item)) &&
                written(s,(n-1) as nat,initial,prev,encode,eq)
        }
    }
    #[verifier::prophetic]
    pub open spec fn delivered<'a,T,E,F:Fn(&Signal<'a>)->Result<T,E>,C:Fn(&T,&T)->bool>(
        s:Seq<Signal<'a>>,initial:Seq<T>,out:Seq<T>,encode:F,eq:C,r:Result<(),E>)->bool{
        match r{
            Ok(())=>written(s,s.len(),initial,out,encode,eq),
            Err(e)=>exists|i:nat|i<s.len() && #[trigger] written(s,i,initial,out,encode,eq)
                && encode.ensures((&s[i as int],),Err(e)),
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(requires
    forall|a:&T,b:&T| #[trigger] eq.requires((a,b)),
    ensures adjacent(old(out)@,item,final(out)@,eq),
        final(out)@.take(old(out).len() as int)==old(out)@,
        final(out)@==old(out)@.push(item) || (old(out).len()>0 && final(out)@==old(out)@)))]
fn append_distinct<T, C: Fn(&T, &T) -> bool>(out: &mut Vec<T>, item: T, eq: &C) {
    #[cfg(verus_keep_ghost)]
    proof! {assert(out@.take(out.len() as int) =~= out@);}
    if let Some(prev) = out.last() {
        let duplicate = eq(prev, &item);
        #[cfg(verus_keep_ghost)]
        proof! {assert(eq.ensures((&old(out)@.last(),&item),duplicate));}
        if duplicate {
            return;
        }
    }
    out.push(item);
    #[cfg(verus_keep_ghost)]
    proof! {assert(out@.take(old(out).len() as int) =~= old(out)@);}
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires
    forall|m:&Signal<'a>| #[trigger] encode.requires((m,)),
    forall|a:&T,b:&T| #[trigger] eq.requires((a,b)),
    ensures delivered(s@,old(out)@,final(out)@,encode,eq,r),
        old(out).len()<=final(out).len()<=old(out).len()+s.len(),
        final(out)@.take(old(out).len() as int)==old(out)@))]
fn write<'a, T, E, F: Fn(&Signal<'a>) -> Result<T, E>, C: Fn(&T, &T) -> bool>(
    s: &[Signal<'a>],
    out: &mut Vec<T>,
    encode: F,
    eq: C,
) -> Result<(), E> {
    let mut i = 0usize;
    #[cfg(verus_keep_ghost)]
    proof! {assert(out@.take(old(out).len() as int) =~= old(out)@);}
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=s.len(),old(out).len()<=out.len()<=old(out).len()+i,
        out@.take(old(out).len() as int)==old(out)@,
        written(s@,i as nat,old(out)@,out@,encode,eq),
        forall|m:&Signal<'a>| #[trigger] encode.requires((m,)),
        forall|a:&T,b:&T| #[trigger] eq.requires((a,b)),
        decreases s.len()-i))]
    while i < s.len() {
        let next = encode(&s[i]);
        #[cfg(verus_keep_ghost)]
        proof! {assert(encode.ensures((&s[i as int],),next));}
        let item = match next {
            Err(e) => {
                #[cfg(verus_keep_ghost)]
                proof! {assert(delivered(s@,old(out)@,out@,encode,eq,Err(e)));}
                return Err(e);
            }
            Ok(v) => v,
        };
        #[cfg(verus_keep_ghost)]
        let n = out.len();
        append_distinct(out, item, &eq);
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal_with_fuel(written,2);
            let prev=out@.take(n as int);
            assert(adjacent(prev,item,out@,eq));
            assert(written(s@,i as nat,old(out)@,prev,encode,eq));
            assert(encode.ensures((&s[i as int],),Ok(item)));
            assert(out@.take(old(out).len() as int) =~= old(out)@);
            assert(written(s@,i as nat+1,old(out)@,out@,encode,eq));
        }
        i += 1;
    }
    Ok(())
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires
    forall|m:&Signal<'a>| #[trigger] encode.requires((m,)),
    forall|a:&T,b:&T| #[trigger] eq.requires((a,b)),
    ensures
        r.is_some()==covered(*t),
        r.is_none() ==> final(out)@==old(out)@,
        r.is_some() ==> delivered(reports(*t,*q,p@,q.aliases@.len()),old(out)@,final(out)@,encode,eq,r.unwrap()),
        final(out)@.take(old(out).len() as int)==old(out)@))]
pub fn record<'a, T, E, F: Fn(&Signal<'a>) -> Result<T, E>, C: Fn(&T, &T) -> bool>(
    t: &Track,
    q: &Query<'a>,
    p: &[Interval],
    out: &mut Vec<T>,
    encode: F,
    eq: C,
) -> Option<Result<(), E>> {
    #[cfg(verus_keep_ghost)]
    proof! {assert(out@.take(old(out).len() as int) =~= old(out)@);}
    let batch = collect(t, q, p)?;
    Some(write(&batch, out, encode, eq))
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn exact(w:Seq<Vec<u8>>,s:Seq<int>,text:Seq<u8>,a:i64,b:i64)->bool{
        &&& w.len()==s.len() && json::ordered(s,a as int,b as int)
        &&& 0<text.len()==json::size(w,w.len())
        &&& forall|i:int|0<=i<w.len() ==> #[trigger] json::fits(w,text,i)
    }
    pub open spec fn covers(s:Seq<Span>,n:int)->bool{
        &&& s.len()>0 && s.last().0==n
        &&& forall|i:int|0<=i<s.len() ==> 0<(#[trigger] s[i]).0<=n
    }
    pub open spec fn precise(x:Doc,text:Seq<u8>,a:i64,b:i64,r:Option<Vec<Span>>)->bool{
        let w=field(x,"tokens");
        let t=field(x,"times");
        let s=json::times(json::projected(t));
        if !typed(w) || !list(t){r.is_none()}else{
            exists|v:Seq<Vec<u8>>| #[trigger] words(w,v) &&
                r.is_some()==exact(v,s,text,a,b) &&
                (r.is_some() ==> r.unwrap()@==json::spans(v,s,b as int,v.len()))
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures precise(*x,text@,a,b,r),
    r.is_some() ==> text.len()>0 && covers(r.unwrap()@,text.len() as int)))]
pub fn aligned(x: &Doc, text: &[u8], a: i64, b: i64) -> Option<Vec<Span>> {
    let w = tokens(x.key("tokens"))?;
    let s = json::numbers(x.key("times"))?;
    let r = json::tokens(&w, &s, text, a, b);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(words(field(*x,"tokens"),w@));
        assert(s@.len()==json::times(s@).len());
        assert(r.is_some()==exact(w@,json::times(s@),text@,a,b));
    }
    r
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Track {
    pub body: Vec<u8>,
    pub spans: Vec<Span>,
    pub last: i64,
    pub count: usize,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn covered(t:Track)->bool{
        (t.body.len()==0 && t.spans.len()==0) ||
            (t.spans.len()>0 && t.spans@.last().0==t.body.len())
    }
    pub open spec fn shift(s:Seq<Span>,offset:int)->Seq<Span>{
        Seq::new(s.len(),|i:int|((s[i].0+offset) as usize,s[i].1,s[i].2))
    }
    pub open spec fn added(t:Track,u:Track,word:Seq<u8>,a:i64,b:i64,p:Option<Vec<Span>>)->bool{
        &&& u.body@==t.body@+word
        &&& u.spans@==t.spans@+match p{
            Some(s)=>shift(s@,t.body.len() as int),
            None=>if word.len()==0{Seq::empty()}else{seq![(u.body.len(),a,b)]},
        }
        &&& covered(t) ==> covered(u)
    }
    pub open spec fn legal(t:Track,x:Doc)->bool{
        let a=json::moment(field(x,"start"));
        let b=json::moment(field(x,"end"));
        0<=a<b && t.last<=a && t.count<usize::MAX && field(x,"text") is Text
    }
    pub open spec fn accepted(t:Track,u:Track,x:Doc)->bool{
        let a=json::moment(field(x,"start")) as i64;
        let b=json::moment(field(x,"end")) as i64;
        let word=bytes(field(x,"text"));
        &&& u.last==b && u.count==t.count+1
        &&& exists|p:Option<Vec<Span>>| #[trigger] precise(x,word,a,b,p) && added(t,u,word,a,b,p)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(requires offset<=total && covers(s@,total-offset),
    ensures final(v)@==old(v)@+shift(s@,offset as int),final(v).len()>0 && final(v)@.last().0==total))]
fn extend(v: &mut Vec<Span>, s: &[Span], offset: usize, total: usize) {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),offset<=total,covers(s@,total-offset),
        v@==old(v)@+shift(s@,offset as int).take(i as int),decreases s.len()-i))]
    while i < s.len() {
        let (n, a, b) = s[i];
        #[cfg(verus_keep_ghost)]
        proof! {
            let q=shift(s@,offset as int);
            assert(q[i as int]==((offset+n) as usize,a,b));
            assert(v@.push(q[i as int]) =~= old(v)@+q.take(i+1));
        }
        v.push((offset + n, a, b));
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        let q=shift(s@,offset as int);
        assert(q.take(s.len() as int) =~= q);
        assert(q[s.len()-1].0==total);
    }
    let _ = total;
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.body.len()==0,r.spans.len()==0,r.count==0,r.last==0,covered(r)))]
pub fn empty() -> Track {
    Track {
        body: Vec::new(),
        spans: Vec::new(),
        last: 0,
        count: 0,
    }
}
impl Track {
    #[cfg_attr(verus_keep_ghost,verus_spec(requires
        p.is_some() ==> covers(p.unwrap()@,word.len() as int),
        ensures added(*old(self),*final(self),word@,a,b,p),
            final(self).last==old(self).last,final(self).count==old(self).count))]
    fn append(&mut self, word: &[u8], a: i64, b: i64, p: Option<Vec<Span>>) {
        let offset = self.body.len();
        self.body.extend_from_slice(word);
        let total = self.body.len();
        if let Some(s) = p {
            extend(&mut self.spans, &s, offset, total);
        } else if !word.is_empty() {
            self.spans.push((total, a, b));
            #[cfg(verus_keep_ghost)]
            proof! {assert(self.spans@ =~= old(self).spans@+seq![(total,a,b)]);}
        } else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(self.spans@ =~= old(self).spans@+Seq::empty());}
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(self.body@ =~= old(self).body@+word@);}
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(ensures added(*old(self),*final(self),text@,a,b,None),
        final(self).last==old(self).last,final(self).count==old(self).count))]
    pub fn push(&mut self, text: &[u8], a: i64, b: i64) {
        self.append(text, a, b, None);
    }

    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
        r.is_some()==legal(*old(self),*x),r.is_none() ==> *old(self)==*final(self),
        r.is_some() ==> accepted(*old(self),*final(self),*x),
        covered(*old(self)) ==> covered(*final(self))))]
    pub fn accept(&mut self, x: &Doc) -> Option<()> {
        let a = codec::nanos(x.key("start").number())?;
        let b = codec::nanos(x.key("end").number())?;
        if self.last > a || a >= b || self.count == usize::MAX {
            return None;
        }
        let Node::Text(word) = x.key("text") else {
            return None;
        };
        let p = aligned(x, word, a, b);
        self.append(word, a, b, p);
        self.last = b;
        self.count += 1;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(precise(*x,word@,a,b,p));
            assert(added(*old(self),*self,word@,a,b,p));
            let lo=json::moment(field(*x,"start")) as i64;
            let hi=json::moment(field(*x,"end")) as i64;
            let t=bytes(field(*x,"text"));
            assert(precise(*x,t,lo,hi,p) && added(*old(self),*self,t,lo,hi,p));
            assert(accepted(*old(self),*self,*x));
        }
        Some(())
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(self.count==count)))]
    pub fn complete(&self, count: usize) -> bool {
        self.count == count
    }
}

type Interval = (i64, i64);
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn first(s:Seq<Span>,p:int,i:int)->bool{
        &&& 0<=i<s.len() && s[i].0>p
        &&& forall|k:int|0<=k<i ==> (#[trigger] s[k]).0<=p
    }
    pub open spec fn index(s:Seq<Span>,p:int)->int{
        choose|i:int|first(s,p,i)
    }
    pub open spec fn overlaps(p:Seq<Interval>,a:i64,b:i64)->bool{
        b<=0 || p.len()==0 || exists|i:int|0<=i<p.len() && {
            let cut=#[trigger] p[i];
            0<=a<b && 0<=cut.0<cut.1 && a<cut.1 && cut.0<b
        }
    }
    pub open spec fn event(t:Track,start:int,end:int,main:bool,c:Seq<Vec<u8>>,p:Seq<Interval>)->Option<Interval>{
        let a=t.spans@[index(t.spans@,start)].1;
        let b=t.spans@[index(t.spans@,end-1)].2;
        if (main || c.len()==0 || names::context(t.body@,start,end,c)) && overlaps(p,a,b){
            Some((a,b))
        }else{None}
    }
    pub open spec fn positions(t:Track,w:Seq<u8>)->Seq<usize>{
        names::positions(t.body@,w,t.body@.len())
    }
    pub open spec fn selected(t:Track,w:Seq<u8>,main:bool,c:Seq<Vec<u8>>,p:Seq<Interval>,n:nat)->Seq<Interval>
        decreases n
    {
        if n==0{Seq::empty()}else{
            let prior=selected(t,w,main,c,p,(n-1) as nat);
            let k=positions(t,w)[n-1] as int;
            match event(t,k,k+w.len(),main,c,p){Some(e)=>prior.push(e),None=>prior}
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires s.len()>0,s@.last().0>pos,
    ensures r==index(s@,pos as int),first(s@,pos as int,r as int),r<s.len()))]
fn index_at(s: &[Span], pos: usize) -> usize {
    #[cfg(verus_keep_ghost)]
    proof! {assert(s[s.len()-1].0>pos);}
    let i = names::span(s, pos).unwrap();
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(first(s@,pos as int,i as int));
        let k=index(s@,pos as int);
        assert(first(s@,pos as int,k));
        if i<k{assert(s[i as int].0<=pos);}
        if k<i{assert(s[k].0<=pos);}
    }
    i
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires covered(*t),start<end<=t.body.len(),
    ensures r==event(*t,start as int,end as int,main,c@,p@)))]
fn locate(
    t: &Track,
    start: usize,
    end: usize,
    main: bool,
    c: &[Vec<u8>],
    p: &[Interval],
) -> Option<Interval> {
    if !names::contextual(&t.body, start, end, main, c) {
        return None;
    }
    let a = t.spans[index_at(&t.spans, start)].1;
    let b = t.spans[index_at(&t.spans, end - 1)].2;
    if names::included(p, a, b) {
        Some((a, b))
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==covered(*t),r.is_some() ==> r.unwrap()@==
        selected(*t,w@,main,c@,p@,positions(*t,w@).len())))]
pub fn find(
    t: &Track,
    w: &[u8],
    main: bool,
    c: &[Vec<u8>],
    p: &[Interval],
) -> Option<Vec<Interval>> {
    let n = t.spans.len();
    if (n == 0 && !t.body.is_empty()) || (n > 0 && t.spans[n - 1].0 != t.body.len()) {
        return None;
    }
    let hits = names::word_hits(&t.body, w);
    let mut out = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant covered(*t),i<=hits.len(),hits@==positions(*t,w@),
        forall|k:int|0<=k<hits.len() ==> names::matches_at(t.body@,w@,(#[trigger] hits@[k]) as int),
        out@==selected(*t,w@,main,c@,p@,i as nat),decreases hits.len()-i))]
    while i < hits.len() {
        let start = hits[i];
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(selected,2);}
        if let Some(e) = locate(t, start, start + w.len(), main, c, p) {
            out.push(e);
        }
        i += 1;
    }
    Some(out)
}

#[cfg(verus_keep_ghost)]
verus! {
    // A match begins on one side of an utterance boundary and ends on
    // the other. No assumption about word length, gap length or language.
    fn crossing(left:&[u8],right:&[u8],a:i64,b:i64,c:i64,d:i64,start:usize,upto:usize,
        hints:&[Vec<u8>],parts:&[Interval])
        requires 0<=a<b<=c<d,start<left.len(),0<upto<=right.len()
    {
        let mut t=empty();
        t.push(left,a,b);
        t.push(right,c,d);
        let end=left.len()+upto;
        let hit=locate(&t,start,end,false,hints,parts);
        proof{
            let s=t.spans@;
            assert(s =~= seq![(left.len(),a,b),(t.body.len(),c,d)]);
            let i=index(s,start as int);
            let j=index(s,end-1);
            assert(first(s,start as int,0));
            assert(first(s,end-1,1)) by{
                assert forall|k:int|0<=k<1 implies (#[trigger] s[k]).0<=end-1 by{}
            }
            assert(first(s,start as int,i) && first(s,end-1,j));
            if i>0{assert(s[0].0<=start);}
            assert(i==0 && j==1);
            assert(hit.is_some()==((hints.len()==0 || names::context(left@+right@,start as int,end as int,hints@))
                && overlaps(parts@,a,d)));
            assert(hit.is_some() ==> hit.unwrap()==(a,d));
        }
    }
    pub open spec fn coarse(x:Doc)->bool {
        let a=json::moment(field(x,"start")) as i64;
        let b=json::moment(field(x,"end")) as i64;
        let w=field(x,"tokens");
        let clock=field(x,"times");
        let time=json::times(json::projected(clock));
        let text=bytes(field(x,"text"));
        !typed(w) || !list(clock) || !json::ordered(time,a as int,b as int)
            || items(w).len()!=time.len() ||
            (forall |v:Seq<Vec<u8>>| #[trigger] words(w,v) ==> !exact(v,time,text,a,b))
    }
    pub proof fn no_times(x:Doc)
        requires !list(field(x,"times")) || items(field(x,"times")).len()==0
        ensures coarse(x)
    {
        if list(field(x,"times")) {
            assert(json::times(json::projected(field(x,"times"))).len()==0);
        }
    }

    // A malformed clock or a conflicting token can lower precision but
    // cannot discard a nonempty utterance. Applies at any prior byte offset.
    pub proof fn fallback(t:Track,u:Track,x:Doc)
        requires accepted(t,u,x),bytes(field(x,"text")).len()>0
        ensures u.body@==t.body@+bytes(field(x,"text")),
            coarse(x) ==> u.spans@==t.spans@.push((u.body.len(),
                json::moment(field(x,"start")) as i64,json::moment(field(x,"end")) as i64))
    {
        let a=json::moment(field(x,"start")) as i64;
        let b=json::moment(field(x,"end")) as i64;
        let w=field(x,"tokens");
        let s=json::times(json::projected(field(x,"times")));
        let text=bytes(field(x,"text"));
        let p=choose|p:Option<Vec<Span>>| #[trigger] precise(x,text,a,b,p) && added(t,u,text,a,b,p);
        if p.is_some(){
            let v=choose|v:Seq<Vec<u8>>| #[trigger] words(w,v) && p.is_some()==exact(v,s,text,a,b)
                && (p.is_some() ==> p.unwrap()@==json::spans(v,s,b as int,v.len()));
            assert(exact(v,s,text,a,b));
        }else{
            assert(u.spans@ =~= t.spans@.push((u.body.len(),a,b)));
        }
    }
    pub proof fn leading(w:Seq<u8>,rest:Seq<u8>)
        requires w.len()>0
        ensures names::matches_at(w+rest,w,0)
    {}

    // A match at any offset witnesses a nonempty result. Also establish
    // bounds on the earliest occurrence, which need not be that witness.
    proof fn earliest(text:Seq<u8>,w:Seq<u8>,n:nat,pos:int)
        requires n<=text.len()<=usize::MAX
        ensures
            names::matches_at(text,w,pos) && pos<n ==> names::positions(text,w,n).len()>0,
            names::positions(text,w,n).len()>0 ==>
                names::matches_at(text,w,names::positions(text,w,n)[0] as int)
        decreases n
    {
        if n>0 {
            earliest(text,w,(n-1) as nat,pos);
            let old=names::positions(text,w,(n-1) as nat);
            reveal_with_fuel(names::positions,2);
            if names::matches_at(text,w,n-1) {
                let next=old.push((n-1) as usize);
                if old.len()==0 {assert(next[0]==n-1);}
                else {assert(next[0]==old[0]);}
            }
        }
    }

    proof fn one_interval(t:Track,at:int,a:i64,b:i64)
        requires t.spans@==seq![(t.body.len(),a,b)],0<=at<t.body.len()
        ensures index(t.spans@,at)==0
    {
        assert(first(t.spans@,at,0));
        assert(first(t.spans@,at,index(t.spans@,at)));
    }

    proof fn main_events(t:Track,q:Query,n:nat,a:i64,b:i64)
        requires t.spans@==seq![(t.body.len(),a,b)],
            0<n<=positions(t,q.needle@).len(),
            names::matches_at(t.body@,q.needle@,positions(t,q.needle@)[0] as int)
        ensures ({
            let v=selected(t,q.needle@,true,q.context@,seq![],n);
            v.len()==n && v[0]==(a,b)
        })
        decreases n
    {
        let w=q.needle@;
        let i=positions(t,w)[n-1] as int;
        let c=q.context@;
        reveal_with_fuel(selected,2);
        assert(event(t,i,i+w.len(),true,c,seq![]).is_some());
        if n==1 {
            one_interval(t,i,a,b);
            one_interval(t,i+w.len()-1,a,b);
            assert(event(t,i,i+w.len(),true,c,seq![])==Some((a,b)));
        } else {
            main_events(t,q,(n-1) as nat,a,b);
        }
    }

    proof fn before_aliases(t:Track,q:Query,n:nat)
        requires n<=q.aliases@.len(),
            result(t,q,seq![],q.term,q.needle@,true).len()>0
        ensures reports(t,q,seq![],n).len()>0,
            reports(t,q,seq![],n)[0]==result(t,q,seq![],q.term,q.needle@,true)[0]
        decreases n
    {
        if n>0 {before_aliases(t,q,(n-1) as nat);}
        reveal_with_fuel(reports,2);
    }

    pub proof fn sentence(t:Track,u:Track,x:Doc,q:Query,pos:int)
        requires t.body.len()==0,t.spans.len()==0,t.last==0,t.count==0,
            legal(t,x),accepted(t,u,x),coarse(x),
            names::matches_at(bytes(field(x,"text")),q.needle@,pos),q.owner>0,
            0<=json::moment(field(x,"start"))<json::moment(field(x,"end"))<=i64::MAX
        ensures covered(u),u.count==1,({
            let s=reports(u,q,seq![],q.aliases@.len());
            &&& s.len()>0
            &&& s[0]==output(q,q.term,(json::moment(field(x,"start")) as i64,json::moment(field(x,"end")) as i64))
            &&& s[0].scope@=="member"@
            &&& s[0].term==q.term && s[0].matched==q.term
            &&& s[0].topic_id==q.topic_id && s[0].source==q.source && s[0].person_id==q.person_id
            &&& s[0].start==Some(json::moment(field(x,"start")) as i64)
            &&& s[0].end==Some(json::moment(field(x,"end")) as i64)
        })
    {
        let text=bytes(field(x,"text"));
        let a=json::moment(field(x,"start")) as i64;
        let b=json::moment(field(x,"end")) as i64;
        fallback(t,u,x);
        assert(u.body@ =~= text);
        assert(u.spans@ =~= seq![(u.body.len(),a,b)]);
        earliest(text,q.needle@,text.len(),pos);
        let n=positions(u,q.needle@).len();
        assert(n>0);
        main_events(u,q,n,a,b);
        let main=result(u,q,seq![],q.term,q.needle@,true);
        assert(main[0]==output(q,q.term,(a,b)));
        before_aliases(u,q,q.aliases@.len());
    }
    // If the first token ends at the retained interval's left edge it
    // cannot leak into a later sense, even for the same word.
    fn disjoint(first:i64,edge:i64,later:i64,end:i64)
        requires 0<=first<edge<=later<end
    {
        let p=[(edge,end)];
        let l=names::included(&p,first,edge);
        let r=names::included(&p,later,end);
        assert(!l && r);
    }

    // Compute the expected sequence from an arbitrary value mapping. A
    // failure terminates the fold before any further value can be retained.
    pub open spec fn fold<'a,T,E>(s:Seq<Signal<'a>>,n:nat,initial:Seq<T>,
        json:spec_fn(Signal<'a>)->Result<T,E>,same:spec_fn(T,T)->bool)->(Seq<T>,Result<(),E>)
        decreases n
    {
        if n==0{(initial,Ok(()))}else{
            let prev=fold(s,(n-1) as nat,initial,json,same);
            if prev.1.is_err(){prev}else{
                match json(s[n-1]){
                    Err(e)=>(prev.0,Err(e)),
                    Ok(v)=>if prev.0.len()>0 && same(prev.0.last(),v){prev}else{(prev.0.push(v),Ok(()))},
                }
            }
        }
    }
    #[verifier::prophetic]
    pub open spec fn corresponds<'a,T,E,F:Fn(&Signal<'a>)->Result<T,E>,C:Fn(&T,&T)->bool>(
        f:F,c:C,json:spec_fn(Signal<'a>)->Result<T,E>,same:spec_fn(T,T)->bool)->bool{
        &&& forall|x:&Signal<'a>,y:Result<T,E>| #[trigger] f.ensures((x,),y) ==> json(*x)==y
        &&& forall|x:&T,y:&T,r:bool| #[trigger] c.ensures((x,y),r) ==> same(*x,*y)==r
    }
    proof fn prefix<'a,T,E,F:Fn(&Signal<'a>)->Result<T,E>,C:Fn(&T,&T)->bool>(
        s:Seq<Signal<'a>>,n:nat,init:Seq<T>,out:Seq<T>,f:F,c:C,
        json:spec_fn(Signal<'a>)->Result<T,E>,same:spec_fn(T,T)->bool)
        requires n<=s.len(),written(s,n,init,out,f,c),corresponds(f,c,json,same)
        ensures fold(s,n,init,json,same)==(out,Ok(()))
        decreases n
    {
        if n==0{return}
        let (prev,item)=choose|prev:Seq<T>,item:T| #[trigger] adjacent(prev,item,out,c) &&
            f.ensures((&s[n-1],),Ok(item)) && written(s,(n-1) as nat,init,prev,f,c);
        prefix(s,(n-1) as nat,init,prev,f,c,json,same);
        assert(json(s[n-1])==Ok(item));
        reveal_with_fuel(fold,2);
    }
    proof fn stop<'a,T,E>(s:Seq<Signal<'a>>,i:nat,n:nat,init:Seq<T>,out:Seq<T>,err:E,
        json:spec_fn(Signal<'a>)->Result<T,E>,same:spec_fn(T,T)->bool)
        requires i<n<=s.len(),fold(s,i,init,json,same)==(out,Ok(())),json(s[i as int])==Err(err)
        ensures fold(s,n,init,json,same)==(out,Err(err))
        decreases n
    {
        if n>i+1{stop(s,i,(n-1) as nat,init,out,err,json,same);}
        reveal_with_fuel(fold,2);
    }
    // Conditional refinement, with no axiom for a particular encoder.
    proof fn refinement<'a,T,E,F:Fn(&Signal<'a>)->Result<T,E>,C:Fn(&T,&T)->bool>(
        s:Seq<Signal<'a>>,init:Seq<T>,out:Seq<T>,f:F,c:C,r:Result<(),E>,
        json:spec_fn(Signal<'a>)->Result<T,E>,same:spec_fn(T,T)->bool)
        requires delivered(s,init,out,f,c,r),corresponds(f,c,json,same)
        ensures fold(s,s.len(),init,json,same)==(out,r)
    {
        match r{
            Ok(v)=>{
                prefix(s,s.len(),init,out,f,c,json,same);
                assert(v =~= ());
                assert(r==Ok(()));
                assert(fold(s,s.len(),init,json,same)==(out,r));
            }
            Err(e)=>{
                let i=choose|i:nat|i<s.len() && #[trigger] written(s,i,init,out,f,c)
                    && f.ensures((&s[i as int],),Err(e));
                prefix(s,i,init,out,f,c,json,same);
                stop(s,i,s.len(),init,out,e,json,same);
                assert(fold(s,s.len(),init,json,same)==(out,r));
            }
        }
    }

    // Starting with an empty list, the first encoded value survives every
    // later comparison, regardless of which adjacent values compare equal.
    proof fn written_head<'a,T,E,F:Fn(&Signal<'a>)->Result<T,E>,C:Fn(&T,&T)->bool>(
        s:Seq<Signal<'a>>,n:nat,out:Seq<T>,encode:F,eq:C)
        requires 0<n<=s.len(),written(s,n,seq![],out,encode,eq)
        ensures out.len()>0,encode.ensures((&s[0],),Ok(out[0]))
        decreases n
    {
        let (prev,item)=choose|prev:Seq<T>,item:T| #[trigger] adjacent(prev,item,out,eq) &&
            encode.ensures((&s[n-1],),Ok(item)) &&
            written(s,(n-1) as nat,seq![],prev,encode,eq);
        if n==1 {
            assert(prev.len()==0);
            assert(out==prev.push(item));
        } else {
            written_head(s,(n-1) as nat,prev,encode,eq);
            assert(out[0]==prev[0]);
        }
    }

    pub proof fn first_encoded<'a,T,E,F:Fn(&Signal<'a>)->Result<T,E>,C:Fn(&T,&T)->bool>(
        s:Seq<Signal<'a>>,out:Seq<T>,encode:F,eq:C,r:Result<(),E>)
        requires s.len()>0,delivered(s,seq![],out,encode,eq,r),
            forall|i:int,e:E| 0<=i<s.len() ==> !#[trigger] encode.ensures((&s[i],),Err(e))
        ensures r==Ok(()),out.len()>0,encode.ensures((&s[0],),Ok(out[0]))
    {
        if let Err(e)=r {
            let i=choose|i:nat|i<s.len() && #[trigger] written(s,i,seq![],out,encode,eq)
                && encode.ensures((&s[i as int],),Err(e));
            assert(!encode.ensures((&s[i as int],),Err(e)));
        } else {
            written_head(s,s.len(),out,encode,eq);
            if let Ok(v)=r {assert(v =~= ());}
        }
    }

    // Compose the production row reader and signal writer. No particular
    // text, member, clock, encoder, equality relation or hit offset is fixed.
    fn member_line<'a,T,E,F:Fn(&Signal<'a>)->Result<T,E>,C:Fn(&T,&T)->bool>(
        x:&Doc,q:&Query<'a>,encode:F,eq:C)->(out:Vec<T>)
        requires
            forall|m:&Signal<'a>| #[trigger] encode.requires((m,)),
            forall|a:&T,b:&T| #[trigger] eq.requires((a,b)),
            forall|t:Track,u:Track,i:int,e:E| t.body.len()==0 && t.spans.len()==0 &&
                t.last==0 && t.count==0 && #[trigger] accepted(t,u,*x) &&
                0<=i<reports(u,*q,seq![],q.aliases@.len()).len()
                ==> !#[trigger] encode.ensures((&reports(u,*q,seq![],q.aliases@.len())[i],),Err(e)),
            q.owner>0,coarse(*x),field(*x,"text") is Text,
            0<=json::moment(field(*x,"start"))<json::moment(field(*x,"end"))<=i64::MAX,
            exists|pos:int| #[trigger] names::matches_at(bytes(field(*x,"text")),q.needle@,pos)
        ensures out.len()>0,
            encode.ensures((&output(*q,q.term,(json::moment(field(*x,"start")) as i64,
                json::moment(field(*x,"end")) as i64)),),Ok(out@[0])),
            exists|hit:Signal<'a>| hit.scope@=="member"@ && hit.term==q.term &&
                hit.source==q.source && hit.topic_id==q.topic_id &&
                #[trigger] encode.ensures((&hit,),Ok(out@[0]))
    {
        let mut t=empty();
        let ghost start=t;
        assert(legal(t,*x));
        let appended=t.accept(x);
        assert(appended.is_some());
        let one=t.complete(1);
        assert(one);
        let mut out=Vec::new();
        let parts:&[Interval]=&[];
        assert(parts@ =~= seq![]);
        assert(out@ =~= seq![]);
        let result=record(&t,q,parts,&mut out,encode,eq);
        proof {
            let pos=choose|pos:int| #[trigger] names::matches_at(bytes(field(*x,"text")),q.needle@,pos);
            sentence(start,t,*x,*q,pos);
            let s=reports(t,*q,seq![],q.aliases@.len());
            assert(result.is_some());
            assert(delivered(s,seq![],out@,encode,eq,result.unwrap()));
            assert(accepted(start,t,*x));
            first_encoded(s,out@,encode,eq,result.unwrap());
            let a=json::moment(field(*x,"start")) as i64;
            let b=json::moment(field(*x,"end")) as i64;
            assert(s[0] =~= output(*q,q.term,(a,b)));
            assert(encode.ensures((&s[0],),Ok(out@[0])));
        }
        out
    }

    // Non-vacuity check on the same call path. Keep arbitrary sequences,
    // output prefixes and clock values. Use a total projection that can
    // also fail, without any assumed postcondition on external code.
    fn clock_projection<'a>(t:&Track,q:&Query<'a>,p:&[Interval],out:&mut Vec<i64>,bad:i64){
        let f=|m:&Signal<'a>| -> (r:Result<i64,i64>)
            ensures r==if m.start==Some(bad){Err(bad)}else{Ok(match m.start{Some(t)=>t,None=>-1i64})}
        {
            match m.start{Some(k) if k==bad=>Err(k),Some(k)=>Ok(k),None=>Ok(-1)}
        };
        let eq=|x:&i64,y:&i64| -> (r:bool) ensures r==(*x==*y){*x==*y};
        let r=record(t,q,p,out,f,eq);
        proof{
            let image=|m:Signal<'a>|if m.start==Some(bad){Err(bad)}else{Ok(match m.start{Some(t)=>t,None=>-1i64})};
            let equal=|x:i64,y:i64|x==y;
            assert(corresponds(f,eq,image,equal));
            if covered(*t){
                let s=reports(*t,*q,p@,q.aliases@.len());
                refinement(s,old(out)@,out@,f,eq,r.unwrap(),image,equal);
                assert(fold(s,s.len(),old(out)@,image,equal)==(out@,r.unwrap()));
            }
        }
    }
}
