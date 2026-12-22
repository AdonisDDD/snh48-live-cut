//! A word band belongs to one source utterance and one retained run.
//! Keep UTF-8 offsets in the approved wording, ignoring LF only.
use super::{codec::nanos, cues, dialogue, fields, motion::Mark, names, tree::Node};
#[cfg(verus_keep_ghost)]
use super::{codec::time, motion::ordered_marks, tree::*};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

type Span = (i64, i64);
type Offset = (usize, usize);
type Glyph = (char, bool);
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Word<'a> {
    pub bytes: &'a [u8],
    pub glyphs: Vec<Glyph>,
}
pub type Item<'a> = Node<'a, Word<'a>>;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn allowed(g:Seq<Glyph>)->bool{
        &&& g.len()>0 && !fields::space(g[0].0 as int) && !fields::space(g.last().0 as int)
        &&& forall|i:int|0<=i<g.len() ==> 32<=((#[trigger] g[i]).0 as int)<127 || (g[i].0 as int)>=160
        &&& exists|i:int|0<=i<g.len() && (#[trigger] g[i]).1
    }
    pub open spec fn flat(t:&[u8])->Seq<u8>{names::flattened(t@,t@.len())}
    pub open spec fn hits(t:Seq<u8>,w:Seq<u8>)->Seq<usize>{names::positions(t,w,t.len())}
    pub open spec fn selection(t:Seq<u8>,w:Seq<u8>,n:Item)->Option<Offset>{
        let h=hits(t,w);
        let k=if n is Absent{0int}else{unsigned(n)-1};
        let lo=h[k] as int;
        if (n !is Absent || h.len()==1) && 0<=k<h.len() && k<usize::MAX &&
            names::boundary(t,lo) && names::boundary(t,lo+w.len()){
            Some((lo as usize,(lo+w.len()) as usize))
        }else{None}
    }
    pub open spec fn chosen(t:Seq<u8>,x:Item)->Option<Offset>{
        match field(x,"word"){
            Node::Text(w) if allowed(w.glyphs@)=>selection(t,w.bytes@,field(x,"occurrence")),
            _=>None,
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==allowed(g@)))]
fn valid_word(g: &[Glyph]) -> bool {
    if g.is_empty() || fields::whitespace(g[0].0) || fields::whitespace(g[g.len() - 1].0) {
        return false;
    }
    let mut any = false;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=g.len(),
        forall|j:int|0<=j<i ==> 32<=((#[trigger] g[j]).0 as int)<127 || (g[j].0 as int)>=160,
        any==(exists|j:int|0<=j<i && (#[trigger] g[j]).1),decreases g.len()-i))]
    while i < g.len() {
        let c = g[i].0 as u32;
        if c < 32 || (127..160).contains(&c) {
            return false;
        }
        any = any || g[i].1;
        i += 1;
    }
    any
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==chosen(t@,*x),
    r.is_some() ==> r.unwrap().0<r.unwrap().1<=t.len() &&
        names::boundary(t@,r.unwrap().0 as int) && names::boundary(t@,r.unwrap().1 as int)))]
fn locate(t: &[u8], x: &Item) -> Option<Offset> {
    let Node::Text(w) = x.key("word") else {
        return None;
    };
    if !valid_word(&w.glyphs) {
        return None;
    }
    let n = x.key("occurrence");
    let nth = if matches!(n, Node::Absent) {
        None
    } else {
        let k = n.uint()?;
        if k == 0 || k > usize::MAX as u64 {
            return None;
        }
        Some(k as usize)
    };
    names::locate(t, w.bytes, nth)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn eligible(a:Span,t:i64,line:bool)->bool{
        (line || a.0<=t) && t<a.1
    }
    pub open spec fn first(a:Seq<Span>,t:i64,line:bool,i:nat)->int
        decreases a.len()-i
    {
        if i>=a.len() || eligible(a[i as int],t,line){i as int}else{first(a,t,line,i+1)}
    }
}
// Dialogue stops at the first line ending after the instant. Retained
// windows may repeat or be out of order, so test both bounds there.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==first(a@,t,line,0), r<=a.len(),
    r<a.len() ==> eligible(a[r as int],t,line),
    forall|j:int|0<=j<r ==> !#[trigger] eligible(a[j],t,line)))]
fn first_index(a: &[Span], t: i64, line: bool) -> usize {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),first(a@,t,line,0)==first(a@,t,line,i as nat),
        forall|j:int|0<=j<i ==> !#[trigger] eligible(a[j],t,line),decreases a.len()-i))]
    while i < a.len() {
        if (line || a[i].0 <= t) && t < a[i].1 {
            return i;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(!eligible(a[i as int],t,line));}
        i += 1;
    }
    i
}

type Entry = (usize, Mark);
#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::opaque]
    pub open spec fn entry(lines:Seq<Node>,a:Seq<Span>,w:Seq<Span>,x:Item)->Option<Entry>{
        let start=time(numeric(field(x,"at")));
        let i=first(a,start as i64,true,0);
        let j=first(w,start as i64,false,0);
        let e=field(x,"end");
        let end=if e is Absent{if a[i].1<w[j].1{a[i].1 as int}else{w[j].1 as int}}else{time(numeric(e))};
        let text=string(at(lines[i],2));
        let range=chosen(flat(text.unwrap()),x);
        if 0<=start && 0<=i<a.len() && i<lines.len() && 0<=j<w.len() &&
            a[i].0<=start<end<=a[i].1 && w[j].0<=start && end<=w[j].1 &&
            text.is_some() && range.is_some(){
            Some((i as usize,Mark{start:start as i64,end:end as i64,range:range.unwrap()}))
        }else{None}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==entry(lines@,a@,w@,*x),
    r.is_some() ==> r.unwrap().0<lines.len() && 0<=r.unwrap().1.start<r.unwrap().1.end))]
fn read(lines: &[Node], a: &[Span], w: &[Span], x: &Item) -> Option<Entry> {
    #[cfg(verus_keep_ghost)]
    proof! {reveal(entry);}
    let start = nanos(x.key("at").number())?;
    let i = first_index(a, start, true);
    let j = first_index(w, start, false);
    if i >= a.len() || i >= lines.len() || j >= w.len() {
        return None;
    }
    let e = x.key("end");
    let explicit = if matches!(e, Node::Absent) {
        None
    } else {
        Some(nanos(e.number())?)
    };
    let end = super::boundary::mark_end(a[i], w[j], 0, start, explicit)?;
    let text = lines[i].slot(2).text()?;
    let range = locate(&names::plain(text), x)?;
    Some((i, Mark { start, end, range }))
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn entries(l:Seq<Node>,a:Seq<Span>,w:Seq<Span>,s:Seq<Item>)->Seq<Entry>{
        Seq::new(s.len(),|i:int|entry(l,a,w,s[i]).unwrap())
    }
    pub open spec fn sound(l:Seq<Node>,a:Seq<Span>,w:Seq<Span>,s:Seq<Item>,i:int)->bool{
        let v=entries(l,a,w,s);
        entry(l,a,w,s[i]).is_some() && (i==0 || v[i-1].1.end<=v[i].1.start)
    }
    #[verifier::opaque]
    pub open spec fn ordered(v:Seq<Entry>,count:int)->bool{
        forall|i:int|0<=i<v.len() ==> (#[trigger] v[i]).0<count && 0<=v[i].1.start<v[i].1.end &&
            (i==0 || v[i-1].1.end<=v[i].1.start)
    }
    proof fn extend(v:Seq<Entry>,count:int,m:Entry)
        requires ordered(v,count),m.0<count,0<=m.1.start<m.1.end,v.len()==0 || v.last().1.end<=m.1.start
        ensures ordered(v.push(m),count)
    {
        reveal(ordered);
        assert forall|j:int|0<=j<v.len()+1 implies
            (#[trigger] v.push(m)[j]).0<count && 0<=v.push(m)[j].1.start<v.push(m)[j].1.end &&
            (j==0 || v.push(m)[j-1].1.end<=v.push(m)[j].1.start) by{
                if j<v.len(){assert(v.push(m)[j]==v[j]);}
            }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_ok()==(forall|i:int|0<=i<s.len() ==> #[trigger] sound(l@,a@,w@,s@,i)),
    r.is_err() ==> r.unwrap_err()<s.len() && !sound(l@,a@,w@,s@,r.unwrap_err() as int),
    r.is_ok() ==> r.unwrap()@==entries(l@,a@,w@,s@) && ordered(r.unwrap()@,l.len() as int)))]
fn checked(l: &[Node], a: &[Span], w: &[Span], s: &[Item]) -> Result<Vec<Entry>, usize> {
    #[cfg(verus_keep_ghost)]
    proof! {assert(ordered(Seq::empty(),l.len() as int)) by{reveal(ordered);}}
    let mut v: Vec<Entry> = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant v.len()<=s.len(),ordered(v@,l.len() as int),
        forall|j:int|0<=j<v.len() ==> #[trigger] sound(l@,a@,w@,s@,j),
        forall|j:int|0<=j<v.len() ==> #[trigger] v@[j]==entries(l@,a@,w@,s@)[j],
        decreases s.len()-v.len()))]
    while v.len() < s.len() {
        let i = v.len();
        let Some(pair) = read(l, a, w, &s[i]) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!sound(l@,a@,w@,s@,i as int));}
            return Err(i);
        };
        #[cfg(verus_keep_ghost)]
        proof! {assert(pair==entries(l@,a@,w@,s@)[i as int]);}
        if i > 0 && v[i - 1].1.end > pair.1.start {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!sound(l@,a@,w@,s@,i as int));}
            return Err(i);
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(sound(l@,a@,w@,s@,i as int));
            extend(v@,l.len() as int,pair);
        }
        v.push(pair);
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(v@ =~= entries(l@,a@,w@,s@));}
    Ok(v)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn row(v:Seq<Entry>,i:int,n:nat)->Seq<Mark> decreases n{
        if n==0{Seq::empty()}else{
            let prev=row(v,i,(n-1) as nat);
            if v[n-1].0==i{prev.push(v[n-1].1)}else{prev}
        }
    }
    #[verifier::opaque]
    pub open spec fn placed(v:Seq<Entry>,i:int,n:nat,r:Seq<Mark>)->bool{
        &&& r==row(v,i,n) && ordered_marks(r)
        &&& forall|j:int|0<=j<r.len() ==> n>0 && (#[trigger] r[j]).end<=v[n-1].1.end
    }
    pub open spec fn grouped(v:Seq<Entry>,count:int,out:Seq<Vec<Mark>>)->bool{
        out.len()==count && forall|i:int|0<=i<count ==> #[trigger] placed(v,i,v.len(),out[i]@)
    }
    proof fn append(v:Seq<Entry>,count:int,i:int,n:nat,r:Seq<Mark>)
        requires ordered(v,count),n<v.len(),placed(v,i,n,r)
        ensures placed(v,i,n+1,if v[n as int].0==i{r.push(v[n as int].1)}else{r})
    {
        reveal(ordered);reveal(placed);
        let m=v[n as int].1;
        reveal_with_fuel(row,2);
        assert(n==0 || v[n-1].1.end<=m.start);
        assert(ordered_marks(r.push(m)));
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires ordered(v@,count as int),
    ensures grouped(v@,count as int,r@)))]
fn group(v: &[Entry], count: usize) -> Vec<Vec<Mark>> {
    let mut rows = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant rows.len()<=count,
        forall|i:int|0<=i<rows.len() ==> #[trigger] placed(v@,i,0,rows@[i]@),decreases count-rows.len()))]
    while rows.len() < count {
        #[cfg(verus_keep_ghost)]
        proof! {assert(placed(v@,rows.len() as int,0,Seq::empty())) by{reveal(placed);}}
        rows.push(Vec::new());
    }
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant rows.len()==count,k<=v.len(),ordered(v@,count as int),
        forall|i:int|0<=i<count ==> #[trigger] placed(v@,i,k as nat,rows@[i]@),decreases v.len()-k))]
    while k < v.len() {
        let (i, m) = v[k];
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(i<count) by{reveal(ordered);}
            append(v@,count as int,i as int,k as nat,rows@[i as int]@);
            assert(placed(v@,i as int,k as nat+1,rows@[i as int]@.push(m)));
            assert forall|j:int|0<=j<count && j!=i implies #[trigger] placed(v@,j,k as nat+1,rows@[j]@)
                by{append(v@,count as int,j,k as nat,rows@[j]@);}
        }
        rows[i].push(m);
        k += 1;
    }
    rows
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug)]
pub enum Bad {
    List,
    Times,
    Index(usize),
}
type Rows = Vec<Vec<Mark>>;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn merged(p:Seq<Span>,w:Seq<Span>)->bool{
        w.len()==p.len() && forall|k:int|0<=k<p.len() ==> #[trigger] dialogue::window(p,k,w[k])
    }
    pub open spec fn complete(l:Seq<Node>,p:Seq<Node>,m:Item,r:Result<Rows,Bad>)->bool{
        let s=items(m);
        let a=cues::spans(l);
        if m is Absent{
            r.is_ok() && grouped(Seq::empty(),l.len() as int,r.unwrap()@)
        }else if !list(m){r==Err(Bad::List)}
        else if !cues::readable(p) || (s.len()>0 && !cues::readable(l)){r==Err(Bad::Times)}
        else{
            exists|w:Seq<Span>| #[trigger] merged(cues::spans(p),w) && {
                &&& r.is_ok()==(forall|i:int|0<=i<s.len() ==> #[trigger] sound(l,a,w,s,i))
                &&& match r{
                    Ok(out)=>grouped(entries(l,a,w,s),l.len() as int,out@),
                    Err(Bad::Index(i))=>i<s.len() && !sound(l,a,w,s,i as int),
                    _=>false,
                }
            }
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures complete(items(*lines),items(*parts),*marks,r)))]
pub fn parse(lines: &Node, parts: &Node, marks: &Item) -> Result<Rows, Bad> {
    let l = lines.rows();
    let empty: &[Entry] = &[];
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(empty@ =~= Seq::empty());
        assert(ordered(empty@,l.len() as int)) by{reveal(ordered);}
    }
    if matches!(marks, Node::Absent) {
        return Ok(group(empty, l.len()));
    }
    if !matches!(marks, Node::Array(_)) {
        return Err(Bad::List);
    }
    let Some(p) = cues::ranges(parts) else {
        return Err(Bad::Times);
    };
    let w = dialogue::windows(&p);
    #[cfg(verus_keep_ghost)]
    proof! {assert(merged(cues::spans(items(*parts)),w@));}
    let s = marks.rows();
    if s.is_empty() {
        #[cfg(verus_keep_ghost)]
        proof! {assert(entries(l@,cues::spans(l@),w@,s@) =~= Seq::empty());}
        return Ok(group(empty, l.len()));
    }
    let Some(a) = cues::ranges(lines) else {
        return Err(Bad::Times);
    };
    match checked(l, &a, &w, s) {
        Err(i) => Err(Bad::Index(i)),
        Ok(v) => Ok(group(&v, l.len())),
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn preserve(x:Item,span:Span,a:Seq<u8>,b:Seq<u8>)->bool{
        let t=time(numeric(field(x,"at")));
        if t<0 || t<span.0 || t>=span.1{true}else{
            match field(x,"word"){
                Node::Text(w)=>{
                    let n=hits(a,w.bytes@).len();
                    let m=hits(b,w.bytes@).len();
                    chosen(b,x).is_some() && 0<n==m && (n==1 || a==b)
                },
                _=>false,
            }
        }
    }
    pub open spec fn editable(line:Node)->bool{
        cues::interval(line) && string(at(line,2)).is_some()
    }
    pub open spec fn keep_at(x:Item,line:Node,old:&[u8])->bool{
        let span=(cues::value(at(line,0)) as i64,cues::value(at(line,1)) as i64);
        preserve(x,span,flat(old),flat(string(at(line,2)).unwrap()))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==preserve(*x,span,a@,b@)))]
fn keep(x: &Item, span: Span, a: &[u8], b: &[u8]) -> bool {
    let Some(t) = nanos(x.key("at").number()) else {
        return true;
    };
    if !super::subtitle(span.0, span.1, t) {
        return true;
    }
    let Node::Text(w) = x.key("word") else {
        return false;
    };
    locate(b, x).is_some()
        && super::editing::stable_mark(
            a,
            b,
            names::word_hits(a, w.bytes).len(),
            names::word_hits(b, w.bytes).len(),
        )
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==editable(at(*lines,row as int)),
    r.is_some() ==> r.unwrap().len()==items(*marks).len() &&
        forall|i:int|0<=i<items(*marks).len() ==> (#[trigger] r.unwrap()@[i])==
            keep_at(items(*marks)[i],at(*lines,row as int),old_text)))]
pub fn revision(lines: &Node, row: usize, old_text: &[u8], marks: &Item) -> Option<Vec<bool>> {
    let line = lines.slot(row);
    let span = (nanos(line.slot(0).number())?, nanos(line.slot(1).number())?);
    let a = names::plain(old_text);
    let b = names::plain(line.slot(2).text()?);
    let s = marks.rows();
    let mut v = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant v.len()<=s.len(),
        s@==items(*marks),a@==flat(old_text),b@==flat(string(at(*line,2)).unwrap()),
        span==(cues::value(at(*line,0)) as i64,cues::value(at(*line,1)) as i64),
        forall|i:int|0<=i<v.len() ==> (#[trigger] v@[i])==keep_at(s[i],*line,old_text),
        decreases s.len()-v.len()))]
    while v.len() < s.len() {
        let yes = keep(&s[v.len()], span, &a, &b);
        #[cfg(verus_keep_ghost)]
        proof! {assert(yes==keep_at(s[v.len() as int],*line,old_text));}
        v.push(yes);
    }
    Some(v)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn filtered<T>(v:Seq<T>,mask:Seq<bool>,n:nat)->Seq<T> decreases n{
        if n==0{Seq::empty()}else{
            let rest=filtered(v,mask,(n-1) as nat);
            if mask[n-1]{rest.push(v[n-1])}else{rest}
        }
    }
}
// Move each original value, including unrecognized fields. Two linear
// passes preserve order without cloning JSON or shifting each suffix.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(old(v).len()==mask.len()),
    final(v)@==if r{filtered(old(v)@,mask@,mask@.len())}else{old(v)@}))]
pub fn apply<T>(v: &mut Vec<T>, mask: &[bool]) -> bool {
    if v.len() != mask.len() {
        return false;
    }
    let mut rev = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant old(v).len()==mask.len(),v.len()+rev.len()==mask.len(),
        v@==old(v)@.take(v.len() as int),
        forall|j:int|0<=j<rev.len() ==> #[trigger] rev@[j]==old(v)@[mask.len()-1-j],
        decreases v.len()))]
    while rev.len() < mask.len() {
        let x = v.pop().unwrap();
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(x==old(v)@[v.len() as int]);
            assert(v@ =~= old(v)@.take(v.len() as int));
        }
        rev.push(x);
    }
    let mut i = 0usize;
    #[cfg(verus_keep_ghost)]
    proof! {assert(v@ =~= filtered(old(v)@,mask@,0));}
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant old(v).len()==mask.len(),i+rev.len()==mask.len(),
        v@==filtered(old(v)@,mask@,i as nat),
        forall|j:int|0<=j<rev.len() ==> #[trigger] rev@[j]==old(v)@[mask.len()-1-j],
        decreases mask.len()-i))]
    while i < mask.len() {
        let x = rev.pop().unwrap();
        #[cfg(verus_keep_ghost)]
        proof! {assert(x==old(v)@[i as int]);reveal_with_fuel(filtered,2);}
        if mask[i] {
            v.push(x);
        }
        i += 1;
    }
    true
}

#[cfg(verus_keep_ghost)]
verus! {
    // When the writable array and the projected view have corresponding
    // elements (A14), the complete original values survive in order.
    fn paired<T>(lines:&Node,row:usize,prior:&[u8],marks:&Item,v:&mut Vec<T>){
        let Some(mask)=revision(lines,row,prior,marks) else{
            proof{assert(!editable(at(*lines,row as int)));}
            return
        };
        let changed=apply(v,&mask);
        proof{
            let selected=Seq::new(items(*marks).len(),|i:int|
                keep_at(items(*marks)[i],at(*lines,row as int),prior));
            assert(mask@ =~= selected);
            assert(changed==(old(v).len()==items(*marks).len()));
            assert(!changed ==> v@==old(v)@);
            assert(changed ==> v@==filtered(old(v)@,selected,selected.len()));
        }
    }
    // Equal hit counts are not enough to identify a repeated word
    // following an edit. The line end already belongs to the next line.
    fn edges(x:&Item,span:Span,a:&[u8],b:&[u8]){
        let retained=keep(x,span,a,b);
        proof{
            let t=time(numeric(field(*x,"at")));
            assert(t>=span.1 ==> retained);
            if 0<=t && span.0<=t<span.1{
                assert(!chosen(b@,*x).is_some() ==> !retained);
                if let Node::Text(w)=field(*x,"word"){
                    assert(a@!=b@ && hits(a@,w.bytes@).len()>1 ==> !retained);
                }
            }
        }
    }
}
