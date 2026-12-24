//! Authoring decisions use source time. No default is an editorial decision.
#[cfg(verus_keep_ghost)]
use super::tree::{at, field, items, list, unsigned};
use super::{
    dialogue, motion,
    story::{self, Text},
    tree::Node,
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

type Span = (i64, i64);

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Component {
    pub name: &'static str,
    pub channel: &'static str,
    pub effect: &'static str,
    pub opaque: bool,
}
pub type Expressions = &'static [Component];

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Portrait,
    Landscape,
    Radio,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r==Format::Radio)==radio, (r==Format::Landscape)==(!radio && wide),
    (r==Format::Portrait)==(!radio && !wide)))]
pub fn format(radio: bool, wide: bool) -> Format {
    if radio {
        Format::Radio
    } else if wide {
        Format::Landscape
    } else {
        Format::Portrait
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(
    (f!=Format::Radio || ((field(*x,"cover_at") is Absent) && (field(field(*x,"art"),"video_rect") is Absent)))
    && (field(*x,"video_rect") is Absent) && (field(field(*x,"art"),"cover_at") is Absent))))]
pub fn video_fields(f: Format, x: &Text) -> bool {
    let art = x.key("art");
    matches!(x.key("video_rect"), Node::Absent)
        && matches!(art.key("cover_at"), Node::Absent)
        && (!matches!(f, Format::Radio)
            || (matches!(x.key("cover_at"), Node::Absent)
                && matches!(art.key("video_rect"), Node::Absent)))
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Chapters {
    Off,
    Optional,
    Illustrated,
}
use Chapters::*;

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r==Optional)==(registered && radio),
    (r==Illustrated)==(registered && !radio && !wide),
    (r==Off)==(!registered || (!radio && wide))))]
pub fn chapters(radio: bool, wide: bool, registered: bool) -> Chapters {
    if !registered {
        Off
    } else if radio {
        Optional
    } else if wide {
        Off
    } else {
        Illustrated
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Missing {
    Chapter,
    Reaction,
    Beat,
    Mark,
    Alias,
    Event(usize, Issue),
    Drawing(usize),
}
use Missing::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Issue {
    Format,
    Strength,
    Duration,
    Conflict,
    Unknown,
    Outside,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn chapter_choice(c:Text,m:Chapters)->bool {
        match m {
            Off=>c is Absent,
            Optional=>c is Null || (list(c) && items(c).len()>0),
            Illustrated=>list(c) && items(c).len()>0,
        }
    }
    pub open spec fn reaction_choice(x:Text,enabled:bool)->bool {
        if enabled {list(x)} else {x is Absent}
    }
    pub open spec fn nested_only(x:Text)->bool {
        &&& field(x,"chapters") is Absent
        &&& field(x,"reactions") is Absent
        &&& field(x,"beats") is Absent
        &&& field(x,"marks") is Absent
    }
    pub open spec fn complete(x:Text,m:Chapters,enabled:bool)->bool {
        let a=field(x,"art");
        &&& nested_only(x)
        &&& chapter_choice(field(a,"chapters"),m)
        &&& reaction_choice(field(a,"reactions"),enabled)
        &&& list(field(a,"beats"))
        &&& list(field(a,"marks"))
    }
}

// The pre-existing chapter, beat and mark parsers still validate the contents.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_none()==complete(*clip,mode,enabled),
    r==Some(Chapter) ==> !chapter_choice(field(field(*clip,"art"),"chapters"),mode),
    r==Some(Reaction) ==> !reaction_choice(field(field(*clip,"art"),"reactions"),enabled),
    r==Some(Beat) ==> !list(field(field(*clip,"art"),"beats")),
    r==Some(Mark) ==> !list(field(field(*clip,"art"),"marks")),
    r==Some(Alias) ==> !nested_only(*clip)))]
fn missing(clip: &Text, mode: Chapters, enabled: bool) -> Option<Missing> {
    if !matches!(clip.key("chapters"), Node::Absent)
        || !matches!(clip.key("reactions"), Node::Absent)
        || !matches!(clip.key("beats"), Node::Absent)
        || !matches!(clip.key("marks"), Node::Absent)
    {
        return Some(Alias);
    }
    let a = clip.key("art");
    let c = a.key("chapters");
    let chapters = match mode {
        Off => matches!(c, Node::Absent),
        Optional => matches!(c, Node::Null) || !c.rows().is_empty(),
        Illustrated => !c.rows().is_empty(),
    };
    if !chapters {
        return Some(Chapter);
    }
    let reactions = a.key("reactions");
    if !match reactions {
        Node::Absent => !enabled,
        Node::Array(_) => enabled,
        _ => false,
    } {
        return Some(Reaction);
    }
    if !matches!(a.key("beats"), Node::Array(_)) {
        return Some(Beat);
    }
    if !matches!(a.key("marks"), Node::Array(_)) {
        return Some(Mark);
    }
    None
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn kept(w:Seq<Span>,a:u64,b:u64)->bool {
        exists|j:int| 0<=j<w.len() && (#[trigger] w[j]).0<=a<b<=w[j].1
    }
    pub open spec fn lookup(keys:Seq<Component>,name:&str,n:nat)->Option<Component>
        decreases n
    {
        if n==0 {None} else if keys[n-1].name@==name@ {Some(keys[n-1])}
        else {lookup(keys,name,(n-1) as nat)}
    }
    pub open spec fn layer(keys:Seq<Component>,row:Text)->Option<Component>{
        let e=story::event(row);
        if e.is_none(){None}else{lookup(keys,e.unwrap().2,keys.len())}
    }
    pub open spec fn clear(keys:Seq<Component>,prior:Text,c:Component,a:u64)->bool{
        let e=story::event(prior);
        let p=layer(keys,prior);
        e.is_some() && p.is_some() && e.unwrap().0<=a &&
            (p.unwrap().channel@!=c.channel@ || e.unwrap().1<=a)
    }
    pub open spec fn valid(s:Seq<Text>,w:Seq<Span>,keys:Seq<Component>,i:int)->bool {
        let row=s[i];
        let e=story::event(row);
        let (a,b,key)=e.unwrap();
        let c=layer(keys,row);
        let power=unsigned(at(row,3));
        &&& items(row).len()==4 && e.is_some()
        &&& kept(w,a,b)
        &&& c.is_some() && 1<=power<=100 && (!c.unwrap().opaque || power==100)
        &&& forall|j:int|0<=j<i ==> #[trigger] clear(keys,s[j],c.unwrap(),a)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==layer(keys@,*row),
    r.is_some() ==> r.unwrap().name@==story::event(*row).unwrap().2@ &&
        exists|i:int|0<=i<keys.len() && #[trigger] keys[i]==r.unwrap()))]
fn component(keys: &[Component], row: &Text) -> Option<Component> {
    let (_, _, name) = story::expression(row)?;
    let mut n = keys.len();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant n<=keys.len(),
        lookup(keys@,name,n as nat)==layer(keys@,*row),
        story::event(*row).is_some(),story::event(*row).unwrap().2==name, decreases n))]
    while n > 0 {
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(lookup,2);}
        n -= 1;
        if keys[n].name == name {
            return Some(keys[n]);
        }
    }
    None
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires i<=s.len(),
    ensures r==(forall|j:int|0<=j<i ==> #[trigger] clear(keys@,s[j],c,a))))]
fn compatible(s: &[Text], i: usize, keys: &[Component], c: Component, a: u64) -> bool {
    let mut j = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant j<=i<=s.len(),
        forall|k:int|0<=k<j ==> #[trigger] clear(keys@,s[k],c,a),decreases i-j))]
    while j < i {
        let ok = match (story::expression(&s[j]), component(keys, &s[j])) {
            (Some((start, end, _)), Some(p)) => start <= a && (p.channel != c.channel || end <= a),
            _ => false,
        };
        if !ok {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!clear(keys@,s[j as int],c,a));}
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(clear(keys@,s[j as int],c,a));}
        j += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==kept(w@,a,b)))]
fn retained(w: &[Span], a: u64, b: u64) -> bool {
    let mut j = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant j<=w.len(),
        forall|k:int|0<=k<j ==> !((#[trigger] w[k]).0<=a<b<=w[k].1),decreases w.len()-j))]
    while j < w.len() {
        if w[j].0 as i128 <= a as i128 && a < b && b as i128 <= w[j].1 as i128 {
            return true;
        }
        j += 1;
    }
    false
}

// Drawing and validation use the identical event, clock and component key.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn opacity(row:Text,c:Component,now:u64)->int {
        let e=story::event(row);
        let p=unsigned(at(row,3));
        let (a,b,key)=e.unwrap();
        if e.is_none() || key@!=c.name@ || now<a || now>=b || p<1 || p>100 || (c.opaque && p!=100) {0}
        else if c.opaque {1000}
        else {motion::band(now as int,a as int,b as int)*p/100}
    }
    pub open spec fn selected(rows:Seq<Text>,c:Component,now:u64,w:u32)->bool {
        &&& w<=1000
        &&& if w==0 {
            forall|j:int|0<=j<rows.len() ==> #[trigger] opacity(rows[j],c,now)==0
        } else {
            exists|j:int|0<=j<rows.len() && #[trigger] opacity(rows[j],c,now)==w
                && forall|k:int|0<=k<j ==> #[trigger] opacity(rows[k],c,now)==0
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r<=1000,r==opacity(*row,c,now)))]
fn weight(row: &Text, c: Component, now: u64) -> u32 {
    let Some((a, b, key)) = story::expression(row) else {
        return 0;
    };
    let p = row.slot(3).uint().unwrap_or(0);
    if key != c.name || p == 0 || p > 100 || (c.opaque && p != 100) {
        return 0;
    }
    let alpha = motion::reveal(now, a, b, c.opaque);
    #[cfg(verus_keep_ghost)]
    proof! {assert(0<=alpha*p<=100000) by(nonlinear_arith) requires alpha<=1000,p<=100;}
    alpha * p as u32 / 100
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures selected(rows@,c,now,r)))]
fn first_visible(rows: &[Text], c: Component, now: u64) -> u32 {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=rows.len(),
        forall|j:int|0<=j<i ==> #[trigger] opacity(rows[j],c,now)==0,decreases rows.len()-i))]
    while i < rows.len() {
        let w = weight(&rows[i], c, now);
        if w > 0 {
            #[cfg(verus_keep_ghost)]
            proof! {assert(opacity(rows[i as int],c,now)==w);}
            return w;
        }
        i += 1;
    }
    0
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    cover || video ==> r.len()==0,
    !cover && !video ==> r.len()==keys.len() &&
       forall|i:int|0<=i<r.len() ==> (#[trigger] r@[i]).0@==keys[i].name@ &&
           selected(rows@,keys[i],now,r[i].1)))]
pub fn compose(
    rows: &[Text],
    keys: &[Component],
    now: u64,
    cover: bool,
    video: bool,
) -> Vec<(&'static str, u32)> {
    let mut result = Vec::new();
    if cover || video {
        return result;
    }
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i==result.len(),i<=keys.len(),
        forall|j:int|0<=j<i ==> (#[trigger] result@[j]).0@==keys[j].name@ &&
            selected(rows@,keys[j],now,result[j].1),decreases keys.len()-i))]
    while i < keys.len() {
        let c = keys[i];
        let w = first_visible(rows, c, now);
        result.push((c.name, w));
        #[cfg(verus_keep_ghost)]
        proof! {assert(selected(rows@,keys[i as int],now,result[i as int].1));}
        i += 1;
    }
    result
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(f==Format::Portrait || (!fixed_match && !study_layout))))]
pub fn preview_allowed(f: Format, fixed_match: bool, study_layout: bool) -> bool {
    matches!(f, Format::Portrait) || (!fixed_match && !study_layout)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==
    (if explicit.is_some(){explicit}else if f==Format::Landscape {None}else{default_name})))]
pub fn scene_name<'a>(
    f: Format,
    explicit: Option<&'a str>,
    default_name: Option<&'a str>,
) -> Option<&'a str> {
    if explicit.is_some() || matches!(f, Format::Landscape) {
        explicit
    } else {
        default_name
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(
    forall|i:int|0<=i<parts.len() ==> ({
        let c=#[trigger] parts[i];
        &&& c.name@.len()>0 && c.channel@.len()>0 && c.effect@.len()>0
        &&& forall|j:int|0<=j<i ==> (#[trigger] parts[j]).name@!=c.name@
    }))))]
pub fn registry(parts: &[Component]) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=parts.len(),
        forall|k:int|0<=k<i ==> ({
            let c=#[trigger] parts[k];
            &&& c.name@.len()>0 && c.channel@.len()>0 && c.effect@.len()>0
            &&& forall|j:int|0<=j<k ==> (#[trigger] parts[j]).name@!=c.name@
        }),decreases parts.len()-i))]
    while i < parts.len() {
        let c = parts[i];
        if c.name.is_empty() || c.channel.is_empty() || c.effect.is_empty() {
            return false;
        }
        let mut j = 0;
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant j<=i<parts.len(),c==parts[i as int],
            forall|k:int|0<=k<j ==> (#[trigger] parts[k]).name@!=c.name@,decreases i-j))]
        while j < i {
            if parts[j].name == c.name {
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    true
}

// Windows come from dialogue::windows. Adjacent technical splits are one run.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_none()==(forall|i:int|0<=i<s.len() ==> #[trigger] valid(s@,w@,keys@,i)),
    r.is_some() ==> r.unwrap().0<s.len() && !valid(s@,w@,keys@,r.unwrap().0 as int)
        && (forall|i:int|0<=i<r.unwrap().0 ==> #[trigger] valid(s@,w@,keys@,i))))]
fn invalid_reaction(s: &[Text], w: &[Span], keys: &[Component]) -> Option<(usize, Issue)> {
    let mut i = 0;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        forall|j:int|0<=j<i ==> #[trigger] valid(s@,w@,keys@,j), decreases s.len()-i))]
    while i < s.len() {
        let Some((a, b, _)) = story::expression(&s[i]) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!valid(s@,w@,keys@,i as int));}
            return Some((i, Issue::Format));
        };
        let Some(c) = component(keys, &s[i]) else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!valid(s@,w@,keys@,i as int));}
            return Some((i, Issue::Unknown));
        };
        let strength = s[i].slot(3).uint().unwrap_or(0);
        let issue = if s[i].rows().len() != 4 {
            Some(Issue::Format)
        } else if strength == 0 || strength > 100 || (c.opaque && strength != 100) {
            Some(Issue::Strength)
        } else if a >= b {
            Some(Issue::Duration)
        } else if !compatible(s, i, keys, c, a) {
            Some(Issue::Conflict)
        } else if !retained(w, a, b) {
            Some(Issue::Outside)
        } else {
            None
        };
        if let Some(reason) = issue {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!valid(s@,w@,keys@,i as int));}
            return Some((i, reason));
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(valid(s@,w@,keys@,i as int));}
        i += 1;
    }
    None
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn panels<'a>(x:Text<'a>)->Seq<Text<'a>>{
        items(field(field(x,"art"),"chapters"))
    }
    pub open spec fn illustrated(x:Text)->bool {
        forall |i:int|0<=i<panels(x).len() ==> field(#[trigger] panels(x)[i],"svg") is Text
    }
    pub open spec fn acceptable(x:Text,m:Chapters,w:Seq<Span>,keys:Seq<Component>)->bool {
        let s=items(field(field(x,"art"),"reactions"));
        &&& complete(x,m,keys.len()>0)
        &&& m==Illustrated ==> illustrated(x)
        &&& forall|i:int|0<=i<s.len() ==> #[trigger] valid(s,w,keys,i)
    }
    pub proof fn separated(s:Seq<Text>, w:Seq<Span>, keys:Seq<Component>, i:int, j:int)
        requires 0<=i<j<s.len(), forall|k:int|0<=k<s.len() ==> #[trigger] valid(s,w,keys,k),
            layer(keys,s[i]).unwrap().channel@==layer(keys,s[j]).unwrap().channel@
        ensures story::event(s[i]).unwrap().1 <= story::event(s[j]).unwrap().0
    {
        assert(valid(s,w,keys,j));
        assert(clear(keys,s[i],layer(keys,s[j]).unwrap(),story::event(s[j]).unwrap().0));
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_none()==illustrated(*clip),
    r.is_some() ==> r.unwrap()<panels(*clip).len() &&
        !(field(panels(*clip)[r.unwrap() as int],"svg") is Text)))]
fn missing_drawing(clip: &Text) -> Option<usize> {
    let p = clip.key("art").key("chapters").rows();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=p.len(),p@==panels(*clip),
        forall|k:int|0<=k<i ==> field(#[trigger] p[k],"svg") is Text,
        decreases p.len()-i))]
    while i < p.len() {
        if !matches!(p[i].key("svg"), Node::Text(_)) {
            #[cfg(verus_keep_ghost)]
            proof! {assert(!(field(panels(*clip)[i as int],"svg") is Text));}
            return Some(i);
        }
        i += 1;
    }
    None
}

// Other payload constraints (SVG contents, beat assignment and exact
// subtitle word matches) are checked in the shared plan validator.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    exists |w:Seq<Span>| super::emphasis::merged(parts@,w) &&
        (r.is_none()==#[trigger] acceptable(*clip,mode,w,keys@))))]
pub fn check(clip: &Text, mode: Chapters, parts: &[Span], keys: &[Component]) -> Option<Missing> {
    let windows = dialogue::windows(parts);
    #[cfg(verus_keep_ghost)]
    proof! {assert(super::emphasis::merged(parts@,windows@));}
    let mut result = missing(clip, mode, !keys.is_empty());
    let drawing = if result.is_none() && matches!(mode, Illustrated) {
        missing_drawing(clip)
    } else {
        None
    };
    if let Some(i) = drawing {
        result = Some(Drawing(i));
    }
    let event = if result.is_none() {
        invalid_reaction(clip.key("art").key("reactions").rows(), &windows, keys)
    } else {
        None
    };
    if let Some((i, reason)) = event {
        result = Some(Event(i, reason));
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(result.is_none()==acceptable(*clip,mode,windows@,keys@));}
    result
}
