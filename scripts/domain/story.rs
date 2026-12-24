//! A chapter, its optional drawing and the layers of that drawing share
//! one source clock. Read the same fields during validation and playback.
use super::{codec::nanos, dialogue, mixing, motion, tree::Node, vector};
#[cfg(verus_keep_ghost)]
use super::{
    json::moment,
    tree::{at, field, items, list},
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

pub type Text<'a> = Node<'a, &'a str>;
type Span = (i64, i64);

// Report the drawing coordinates and the choices the editor must distinguish.
// These are returned outside the clip so they cannot change a saved signature.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ArtGuide {
    pub width: u32,
    pub height: u32,
    pub label_chars: usize,
    pub light: u8,
    pub medium: u8,
    pub strong: u8,
}

#[cfg_attr(verus_keep_ghost,verus_spec(g=>ensures
    g.width==600, g.height==300, g.label_chars==14,
    g.light==1, g.medium==2, g.strong==3,
    motion::accent_peak_spec(g.light) < motion::accent_peak_spec(g.medium)
        < motion::accent_peak_spec(g.strong)))]
pub fn art_guide() -> ArtGuide {
    ArtGuide {
        width: 600,
        height: 300,
        label_chars: 14,
        light: 1,
        medium: 2,
        strong: 3,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Layer<'a> {
    pub start: i64,
    pub end: Option<i64>,
    pub svg: &'a str,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Panel<'a> {
    pub at: i64,
    pub label: &'a str,
    pub svg: Option<&'a str>,
    pub layered: bool,
    pub layers: Vec<Layer<'a>>,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn string<'a>(x:Text<'a>)->Option<&'a str>{
        match x {Node::Text(s)=>Some(s),_=>None}
    }
    pub open spec fn layer<'a>(x:Text<'a>)->Option<Layer<'a>>{
        let t=moment(field(x,"at"));
        let e=field(x,"end");
        let pic=string(field(x,"svg"));
        if t<0 || (!(e is Absent) && moment(e)<0) || pic.is_none(){None}
        else{Some(Layer{start:t as i64,end:if e is Absent{None}else{Some(moment(e) as i64)},svg:pic.unwrap()})}
    }
    pub open spec fn layers<'a>(x:Text<'a>)->Seq<Text<'a>>{items(field(x,"layers"))}
    pub open spec fn readable(x:Text)->bool{
        &&& moment(field(x,"at"))>=0 && string(field(x,"label")).is_some()
        &&& field(x,"svg") is Absent || field(x,"svg") is Text
        &&& field(x,"layers") is Absent || list(field(x,"layers"))
        &&& forall |k:int|0<=k<layers(x).len() ==> #[trigger] layer(layers(x)[k]).is_some()
    }
    pub open spec fn copy(x:Text,p:Panel)->bool{
        &&& p.at==moment(field(x,"at")) && Some(p.label)==string(field(x,"label"))
        &&& p.svg==string(field(x,"svg")) && p.layered==list(field(x,"layers"))
        &&& p.layers.len()==layers(x).len()
        &&& forall|k:int|0<=k<layers(x).len() ==> Some(#[trigger] p.layers@[k])==layer(layers(x)[k])
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==string(*x)))]
fn text<'a>(x: &Text<'a>) -> Option<&'a str> {
    if let Node::Text(s) = x {
        Some(*s)
    } else {
        None
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==layer(*x)))]
fn read_layer<'a>(x: &Text<'a>) -> Option<Layer<'a>> {
    let start = nanos(x.key("at").number())?;
    let end = match x.key("end") {
        Node::Absent => None,
        e => Some(nanos(e.number())?),
    };
    Some(Layer {
        start,
        end,
        svg: text(x.key("svg"))?,
    })
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==readable(*x),r.is_some() ==> copy(*x,r.unwrap())))]
fn read_panel<'a>(x: &Text<'a>) -> Option<Panel<'a>> {
    let at = nanos(x.key("at").number())?;
    let label = text(x.key("label"))?;
    let svg = match x.key("svg") {
        Node::Absent => None,
        p => Some(text(p)?),
    };
    let list = x.key("layers");
    let layered = match list {
        Node::Absent => false,
        Node::Array(_) => true,
        _ => return None,
    };
    let a = list.rows();
    let mut rows = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant a@==layers(*x),i<=a.len(),rows.len()==i,
        forall|k:int|0<=k<i ==> Some(#[trigger] rows@[k])==layer(a[k]),
        forall|k:int|0<=k<i ==> #[trigger] layer(a[k]).is_some(),decreases a.len()-i))]
    while i < a.len() {
        rows.push(read_layer(&a[i])?);
        i += 1;
    }
    Some(Panel {
        at,
        label,
        svg,
        layered,
        layers: rows,
    })
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(list(*x) && items(*x).len()>0 &&
        forall|i:int|0<=i<items(*x).len() ==> #[trigger] readable(items(*x)[i])),
    r.is_some() ==> r.unwrap().len()==items(*x).len() &&
        forall|i:int|0<=i<items(*x).len() ==> #[trigger] copy(items(*x)[i],r.unwrap()@[i])))]
pub fn read<'a>(x: &Text<'a>) -> Option<Vec<Panel<'a>>> {
    let a = x.rows();
    if a.is_empty() {
        return None;
    }
    let mut v = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant a@==items(*x),i<=a.len(),v.len()==i,
        forall|k:int|0<=k<i ==> #[trigger] readable(a[k]),
        forall|k:int|0<=k<i ==> #[trigger] copy(a[k],v@[k]),decreases a.len()-i))]
    while i < a.len() {
        v.push(read_panel(&a[i])?);
        i += 1;
    }
    Some(v)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn within(p:Panel,next:i64,cuts:Seq<Span>,i:int)->bool{
        let l=p.layers@[i];
        let last=if i==0{p.at}else{p.layers@[i-1].start};
        &&& dialogue::inside(cuts,l.start) && last<=l.start<next
        &&& l.end.is_none() || l.start<l.end.unwrap()<=next
    }
    pub open spec fn boundary(p:Seq<Panel>,i:int)->i64{
        if i+1<p.len(){p[i+1].at}else{i64::MAX}
    }
    pub open spec fn valid(p:Seq<Panel>,cuts:Seq<Span>,i:int)->bool{
        &&& p[i].at>=0 && dialogue::inside(cuts,p[i].at)
        &&& i==0 || p[i-1].at<p[i].at
        &&& forall|k:int|0<=k<p[i].layers.len() ==> #[trigger] within(p[i],boundary(p,i),cuts,k)
    }
    pub open spec fn starts(p:Seq<Panel>,cuts:Seq<Span>)->bool{
        forall|j:int|0<=j<cuts.len() ==> p[0].at<=(#[trigger] cuts[j]).0
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(
    forall|i:int|0<=i<p.layers.len() ==> #[trigger] within(*p,next,cuts@,i))))]
fn windows(p: &Panel, next: i64, cuts: &[Span]) -> bool {
    let mut last = p.at;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=p.layers.len(),
        last==if i==0{p.at}else{p.layers@[i-1].start},
        forall|k:int|0<=k<i ==> #[trigger] within(*p,next,cuts@,k),decreases p.layers.len()-i))]
    while i < p.layers.len() {
        let l = &p.layers[i];
        if !motion::layer_time(
            last,
            l.start,
            l.end,
            next,
            dialogue::retained(cuts, l.start),
        ) {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!within(*p,next,cuts@,i as int));}
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(within(*p,next,cuts@,i as int));}
        last = l.start;
        i += 1;
    }
    true
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(p.len()>0 && starts(p@,cuts@) &&
    forall|i:int|0<=i<p.len() ==> #[trigger] valid(p@,cuts@,i))))]
pub fn timeline(p: &[Panel], cuts: &[Span]) -> bool {
    if p.is_empty() {
        return false;
    }
    let mut j = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant j<=cuts.len(),p.len()>0,
        forall|k:int|0<=k<j ==> p[0].at<=(#[trigger] cuts[k]).0,decreases cuts.len()-j))]
    while j < cuts.len() {
        if p[0].at > cuts[j].0 {
            return false;
        }
        j += 1;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=p.len(),
        forall|k:int|0<=k<i ==> #[trigger] valid(p@,cuts@,k),decreases p.len()-i))]
    while i < p.len() {
        let t = p[i].at;
        let prev = if i == 0 { None } else { Some(p[i - 1].at) };
        let next = if i + 1 < p.len() {
            p[i + 1].at
        } else {
            i64::MAX
        };
        #[cfg(verus_keep_ghost)]
        proof! {assert(next==boundary(p@,i as int));}
        if !motion::chapter_time(prev, t, dialogue::retained(cuts, t))
            || !windows(&p[i], next, cuts)
        {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!valid(p@,cuts@,i as int));}
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(valid(p@,cuts@,i as int));}
        i += 1;
    }
    true
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn event<'a>(x:Text<'a>)->mixing::Reaction<'a>{
        let a=moment(at(x,0));
        let b=moment(at(x,1));
        let key=string(at(x,2));
        if a<0 || b<0 || key.is_none(){None}else{Some((a as u64,b as u64,key.unwrap()))}
    }
    pub open spec fn reactions<'a>(x:Text<'a>)->Seq<Text<'a>>{items(x)}
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==event(*x)))]
pub(super) fn expression<'a>(x: &Text<'a>) -> mixing::Reaction<'a> {
    let a = nanos(x.slot(0).number())?;
    let b = nanos(x.slot(1).number())?;
    Some((a as u64, b as u64, text(x.slot(2))?))
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(!cover && exists|i:int|0<=i<reactions(*x).len() &&
        mixing::alpha(#[trigger] event(reactions(*x)[i]),now,opaque@)!=0),
    r.is_some() ==> 0<r.unwrap().1<=1000 &&
        exists|i:int|0<=i<reactions(*x).len() && ({
            let e=#[trigger] event(reactions(*x)[i]);
            &&& e.is_some() && e.unwrap().0<=now<e.unwrap().1 && e.unwrap().2==r.unwrap().0
            &&& r.unwrap().1==mixing::alpha(e,now,opaque@)
            &&& forall|j:int|0<=j<i ==> mixing::alpha(#[trigger] event(reactions(*x)[j]),now,opaque@)==0
        })))]
pub fn reaction<'a>(
    x: &Text<'a>,
    now: u64,
    opaque: &[&str],
    cover: bool,
) -> Option<(&'a str, u32)> {
    let a = x.rows();
    let mut v = Vec::new();
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant a@==reactions(*x),k<=a.len(),v.len()==k,
        forall|j:int|0<=j<k ==> #[trigger] v@[j]==event(a[j]),decreases a.len()-k))]
    while k < a.len() {
        v.push(expression(&a[k]));
        k += 1;
    }
    let result = mixing::reaction(&v, now, opaque, cover);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|j:int|0<=j<a.len() implies #[trigger] event(a[j])==v@[j] by{}
        if result.is_some(){
            let i=result.unwrap().0 as int;
            assert(event(a[i])==v@[i]);
            assert forall|j:int|0<=j<i implies mixing::alpha(#[trigger] event(a[j]),now,opaque@)==0 by{
                assert(mixing::alpha(v@[j],now,opaque@)==0);
            }
        }
    }
    let (i, weight) = result?;
    Some((v[i]?.2, weight))
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn found(p:Seq<Panel>,now:i64,cover:bool)->bool{
        p.len()>0 && (cover || exists|i:int|0<=i<p.len() && (#[trigger] p[i]).at<=now)
    }
    pub open spec fn current(p:Seq<Panel>,now:i64,cover:bool,i:int)->bool{
        &&& 0<=i<p.len() && (p[i].at<=now || (cover && i==0))
        &&& forall|k:int| i<k<p.len() ==> (#[trigger] p[k]).at>now
    }
    pub open spec fn weight(l:Layer,now:i64,still:bool)->int {
        let end=if l.end.is_none(){i64::MAX}else{l.end.unwrap()};
        if now<0 || l.start<0 || end<0 || now<l.start || now>=end{0int}
        else if still{1000int}else{motion::band(now as int,l.start as int,end as int)}
    }
    pub open spec fn image(p:Panel,now:i64,still:bool,n:nat)->Seq<char> decreases n {
        if n==0{match p.svg{Some(s)=>s@,None=>Seq::empty()}}
        else{let l=p.layers@[n-1];
            image(p,now,still,(n-1) as nat)+vector::overlay(l.svg@,weight(l,now,still))}
    }
    pub open spec fn painted(p:Panel,i:int,now:i64,cover:bool,v:int,a:Seq<char>)->Seq<char>{
        vector::frame(image(p,now,cover,p.layers@.len()),i,v,a)
    }
    pub open spec fn changing(a:Panel,b:Panel)->bool{
        a.layered || a.svg.is_some()!=b.svg.is_some() ||
            (a.svg.is_some() && a.svg.unwrap()@!=b.svg.unwrap()@)
    }
    pub open spec fn weights(p:Seq<Panel>,i:int,t:i64,still:bool,b:mixing::Blend)->bool{
        if still || i==0 {b.old==0 && b.new==1000 && !b.previous_label && b.opacity==1000}
        else {mixing::transition(t,p[i].at,if i+1<p.len(){Some(p[i+1].at)}else{None},
            changing(p[i-1],p[i]),p[i-1].label@!=p[i].label@,b)}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==found(p@,now,cover),
    r.is_some() ==> current(p@,now,cover,r.unwrap() as int)))]
fn select(p: &[Panel], now: i64, cover: bool) -> Option<usize> {
    let mut cues = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=p.len(),cues.len()==i,
        forall|k:int|0<=k<i ==> #[trigger] cues@[k]==p[k].at,decreases p.len()-i))]
    while i < p.len() {
        cues.push(p[i].at);
        i += 1;
    }
    let idx = mixing::panel(&cues, now, cover);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|k:int|0<=k<p.len() implies (#[trigger] p[k]).at==cues@[k] by {}
        if idx.is_some(){
            let n=idx.unwrap() as int;
            assert forall|k:int|n<k<p.len() implies (#[trigger] p[k]).at>now by {assert(cues@[k]>now);}
        }
    }
    idx
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==weight(*l,now,still)))]
fn alpha(l: &Layer, now: i64, still: bool) -> u32 {
    let end = l.end.unwrap_or(i64::MAX);
    if now < 0 || l.start < 0 || end < 0 {
        return 0;
    }
    motion::reveal(now as u64, l.start as u64, end as u64, still)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==painted(*p,i as int,now,still,v as int,angle@)))]
fn draw(p: &Panel, i: usize, now: i64, still: bool, v: u32, angle: &str) -> String {
    if v == 0 {
        return String::new();
    }
    let mut pic = String::new();
    if let Some(svg) = p.svg {
        pic.push_str(svg);
    }
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant k<=p.layers.len(),
        pic@==image(*p,now,still,k as nat),decreases p.layers.len()-k))]
    while k < p.layers.len() {
        let l = &p.layers[k];
        vector::append(&mut pic, l.svg, alpha(l, now, still));
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(image,2);}
        k += 1;
    }
    vector::stage(&pic, i, v, angle)
}
#[cfg_attr(verus_keep_ghost,verus_spec(b=>requires i<p.len(),
    ensures weights(p@,i as int,t,still,b),b.old+b.new==1000,b.opacity<=1000,
        i==0 || still ==> b.old==0 && !b.previous_label))]
fn transition(p: &[Panel], i: usize, t: i64, still: bool) -> mixing::Blend {
    if i == 0 || still {
        return mixing::Blend {
            old: 0,
            new: 1000,
            opacity: 1000,
            previous_label: false,
        };
    }
    let a = &p[i - 1];
    let b = &p[i];
    let different = match (a.svg, b.svg) {
        (None, None) => false,
        (Some(x), Some(y)) => x != y,
        _ => true,
    };
    let next = if i + 1 < p.len() {
        Some(p[i + 1].at)
    } else {
        None
    };
    mixing::blend(t, b.at, next, a.layered || different, a.label != b.label)
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Frame<'a> {
    pub label: &'a str,
    pub opacity: u32,
    pub image: String,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn painted_frame(p:Seq<Panel>,i:int,now:i64,cover:bool,a:Seq<char>,dy:Seq<char>,
        b:mixing::Blend,f:Frame)->bool{
        let tick=if p[i].at>0{(p[i].at-1) as i64}else{0i64};
        let old=if cover || i==0{Seq::empty()}else{painted(p[i-1],i-1,tick,false,b.old as int,a)};
        let new=painted(p[i],i,now,cover,b.new as int,a);
        &&& current(p,now,cover,i) && weights(p,i,now,cover,b)
        &&& f.label==p[if b.previous_label{i-1}else{i}].label && f.opacity==b.opacity
        &&& f.image@==vector::moving(old+new,cover,dy)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==found(p@,now,cover),
    r.is_some() ==> r.unwrap().opacity<=1000 &&
        exists|i:int,b:mixing::Blend| #[trigger] painted_frame(p@,i,now,cover,angle@,dy@,b,r.unwrap())))]
pub fn frame<'a>(
    p: &[Panel<'a>],
    now: i64,
    cover: bool,
    angle: &str,
    dy: &str,
) -> Option<Frame<'a>> {
    let i = select(p, now, cover)?;
    let b = transition(p, i, now, cover);
    let mut image = String::new();
    let mut label = p[i].label;
    if i > 0 && !cover {
        let tick = if p[i].at > 0 { p[i].at - 1 } else { 0 };
        image = draw(&p[i - 1], i - 1, tick, false, b.old, angle);
        if b.previous_label {
            label = p[i - 1].label;
        }
    }
    image.push_str(&draw(&p[i], i, now, cover, b.new, angle));
    let r = Some(Frame {
        label,
        opacity: b.opacity,
        image: vector::translate(image, cover, dy),
    });
    #[cfg(verus_keep_ghost)]
    proof! {assert(painted_frame(p@,i as int,now,cover,angle@,dy@,b,r.unwrap()));}
    r
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(found(p@,now,cover) && exists|i:int| #[trigger] current(p@,now,cover,i)
        && p[i].svg.is_some()),
    r.is_some() ==> exists|i:int| #[trigger] current(p@,now,cover,i) && p[i].svg.is_some() &&
        r.unwrap().0==p[i].label && r.unwrap().1@==vector::cropped(p[i].svg.unwrap()@,i)))]
pub fn chapter<'a>(p: &[Panel<'a>], now: i64, cover: bool) -> Option<(&'a str, String)> {
    let i = select(p, now, cover)?;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|j:int| #[trigger] current(p@,now,cover,j) implies j==i by{
            if j<i{assert(p[i as int].at>now);}
            if i<j{assert(p[j].at>now);}
        }
    }
    Some((p[i].label, vector::crop(p[i].svg?, i)))
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok==(p.label@==screen.text@ && !super::names::blocked(*screen))))]
pub fn permitted(p: &Panel, screen: &super::names::Screened) -> bool {
    p.label == screen.text && !screen.forbidden()
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn printable(c:char)->bool{32<=(c as int)<127 || (c as int)>=160}
    // The bytes and the loaded aliases are observations. A match after
    // folding a short ASCII label cannot be accepted as a chapter title.
    fn latin_label(p:&Panel,raw:&[u8],aliases:&[Vec<u8>],k:usize)
        requires 0<raw.len()<=12,k<aliases.len(),
            forall |i:int|0<=i<raw.len() ==> super::names::latin(#[trigger] raw[i]),
            aliases[k as int]@==super::names::lower(raw@)
    {
        let (compact,words)=super::names::ascii_word(raw).unwrap();
        let screen=super::names::Screened{text:p.label,blank:false,compact,words,
            compact_aliases:aliases,word_aliases:&[]};
        let ok=permitted(p,&screen);
        proof{
            assert(super::names::matches_at(screen.compact@,aliases[k as int]@,0));
            assert(exists|i:int| #[trigger] super::names::matches_at(screen.compact@,aliases[k as int]@,i));
            assert(super::names::contains_alias(screen.compact@,aliases@));
            assert(!ok);
        }
    }
    pub open spec fn short(s:Seq<char>)->bool{
        &&& s.len()<=14
        &&& forall|i:int|0<=i<s.len() ==> printable(#[trigger] s[i])
        &&& exists|i:int|0<=i<s.len() && !super::fields::space(#[trigger] s[i] as int)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==short(label@)))]
pub fn heading(label: &str) -> bool {
    let a: Vec<char> = label.chars().collect();
    if a.len() > art_guide().label_chars {
        return false;
    }
    let mut i = 0usize;
    let mut ink = false;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),a@==label@,
        forall|k:int|0<=k<i ==> printable(#[trigger] a@[k]),
        ink==(exists|k:int|0<=k<i && !super::fields::space(#[trigger] a@[k] as int)),
        decreases a.len()-i))]
    while i < a.len() {
        if matches!(a[i] as u32,0..=31 | 127..=159) {
            return false;
        }
        if !super::fields::whitespace(a[i]) {
            ink = true
        }
        i += 1;
    }
    ink
}

#[cfg(verus_keep_ghost)]
verus! {
    // Quantify over the event time, drawing and duration. A single
    // nanosecond before the onset and the exclusive end are both silent.
    fn layer_edges(s:i64,e:i64,picture:&str)
        requires 1<=s,s+320000000<=e
    {
        let layer=Layer{start:s,end:Some(e),svg:picture};
        let before=alpha(&layer,s-1,false);
        let end=alpha(&layer,e,false);
        let half=alpha(&layer,s+80000000,false);
        let still=alpha(&layer,s,true);
        let text=vector::opacity(half);
        proof{
            assert(before==0 && end==0 && half==500 && still==1000);
            assert(vector::decimal_alpha(500)==seq!['0','.','5']) by(compute);
            assert(text@==seq!['0','.','5']);
        }
    }
    // Distinct drawings and labels. Moving the second cue shifts the
    // entire transition. The old illustration uses the preceding tick.
    #[verifier::rlimit(32)]
    fn switches(p:&[Panel],at:i64)
        requires p.len()==2,0<=p[0].at<at,p[1].at==at,at+450000000<=i64::MAX,
            changing(p[0],p[1]),p[0].label@!=p[1].label@
    {
        let before=select(p,p[0].at-1,false);
        let prev=select(p,at-1,false);
        let enter=select(p,at,false);
        let early=transition(p,1,at+180000000,false);
        let late=transition(p,1,at+450000000,false);
        let still=transition(p,1,at,true);
        proof{
            assert forall|k:int|0<=k<p.len() implies (#[trigger] p[k]).at>p[0].at-1 by{
                assert(k==0 || k==1);
            }
            assert(before.is_none());
            assert((p[0]).at<=at-1 && (p[1]).at<=at);
            assert(prev==Some(0usize));
            if enter==Some(0usize){assert(p[1].at>at);}
            assert(enter==Some(1usize));
            assert(early.old==500 && early.new==500 && early.previous_label && 0<early.opacity<200);
            assert(late.old==0 && late.new==1000 && !late.previous_label && late.opacity==1000);
            assert(still.old==0 && still.new==1000 && !still.previous_label && still.opacity==1000);
        }
    }
    fn no_crossing(p:&[Panel],cuts:&[Span],i:usize,k:usize)
        requires i+1<p.len(),k<p[i as int].layers.len()
    {
        let ok=timeline(p,cuts);
        proof{
            let l=p[i as int].layers@[k as int];
            if ok{
                assert(valid(p@,cuts@,i as int));
                assert(within(p[i as int],boundary(p@,i as int),cuts@,k as int));
                assert(l.start<p[i+1].at && (l.end.is_some() ==> l.start<l.end.unwrap()<=p[i+1].at));
            }
        }
    }
}
