//! Public reconciliation for a single replacement. All positions and keys
//! are taken from the current documents, independently of the receipt.
#[cfg(verus_keep_ghost)]
use super::tree::{at, field, items, unsigned};
use super::{
    boundary::{self, Moderation},
    editing, fields,
    tree::Node,
    wire,
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn contains(s:Seq<char>,needle:Seq<char>)->bool{
        needle.len()==0 || exists |i:int| 0<=i && i+needle.len()<=s.len() &&
            #[trigger] s.subrange(i,i+needle.len())==needle
    }
    pub open spec fn denied(s:Seq<char>)->bool{
        contains(s,"退回"@) || contains(s,"退稿"@) || contains(s,"未通过"@)
    }
    pub open spec fn visible(s:Seq<char>)->bool{
        s=="开放浏览"@ || s=="已公开"@ || s=="已发布"@ || s=="已通过"@
    }
    pub open spec fn waiting(s:Seq<char>)->bool{
        s=="复核中"@ || contains(s,"审核中"@) || contains(s,"待审核"@) ||
        contains(s,"转码中"@) || contains(s,"处理中"@) || contains(s,"发布中"@) ||
        contains(s,"待发布"@) || contains(s,"定时发布"@)
    }
    pub open spec fn classify(s:Seq<char>)->Moderation{
        if denied(s){Moderation::Rejected} else if visible(s){Moderation::Public}
        else if waiting(s){Moderation::Pending} else {Moderation::Unknown}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==contains(s@,word@)))]
fn has(s: &[char], word: &str) -> bool {
    let w: Vec<char> = word.chars().collect();
    if w.is_empty() {
        return true;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),w@==word@,w.len()>0,
        forall |k:int| 0<=k<i && k+w.len()<=s.len()==> #[trigger] s@.subrange(k,k+w.len())!=w@,
        decreases s.len()-i))]
    while w.len() <= s.len() - i {
        let mut j = 0usize;
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant i+w.len()<=s.len(),j<=w.len(),
            forall |k:int| 0<=k<j ==> #[trigger] w[k]==s[i+k],
            decreases w.len()-j))]
        while j < w.len() && s[i + j] == w[j] {
            j += 1;
        }
        if j == w.len() {
            #[cfg(verus_keep_ghost)]
            proof! {assert(s@.subrange(i as int,i+w.len()) =~= w@);}
            return true;
        }
        #[cfg(verus_keep_ghost)]
        proof! {assert(s@.subrange(i as int,i+w.len())[j as int]!=w[j as int]);}
        i += 1;
    }
    false
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r=="state_desc"))]
pub fn state_key() -> &'static str {
    "state_desc"
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==classify(desc@)))]
pub fn status(desc: &str) -> Moderation {
    let s: Vec<char> = desc.chars().collect();
    let rejected = has(&s, "退回") || has(&s, "退稿") || has(&s, "未通过");
    let public = desc == "开放浏览" || desc == "已公开" || desc == "已发布" || desc == "已通过";
    let pending = desc == "复核中"
        || has(&s, "审核中")
        || has(&s, "待审核")
        || has(&s, "转码中")
        || has(&s, "处理中")
        || has(&s, "发布中")
        || has(&s, "待发布")
        || has(&s, "定时发布");
    boundary::moderation(rejected, public, pending)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==match state{Moderation::Public=>"public",Moderation::Rejected=>"rejected",
        Moderation::Pending=>"pending",Moderation::Unknown=>"unknown"}))]
pub fn label(state: Moderation) -> &'static str {
    match state {
        Moderation::Public => "public",
        Moderation::Rejected => "rejected",
        Moderation::Pending => "pending",
        Moderation::Unknown => "unknown",
    }
}

pub type Doc<'a> = Node<'a, (&'a str, &'a [u8])>;
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn text<'a>(v:Doc<'a>)->Option<&'a str>{
        match v{Node::Text(t)=>Some(t.0),_=>None}
    }
    pub open spec fn bytes<'a>(v:Doc<'a>)->Option<&'a [u8]>{
        match v{Node::Text(t)=>Some(t.1),_=>None}
    }
    pub open spec fn missing(x:Doc)->bool{x is Absent || x is Null}
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==text(*v)))]
fn string<'a>(v: &Doc<'a>) -> Option<&'a str> {
    match v {
        Node::Text(t) => Some(t.0),
        _ => None,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==bytes(*v)))]
fn data<'a>(v: &Doc<'a>) -> Option<&'a [u8]> {
    match v {
        Node::Text(t) => Some(t.1),
        _ => None,
    }
}

// No match, exactly one complete match, or an absorbing conflict. A BV
// or an aid alone is enough to create a conflict in the selected section.
type Selection<'a, 'd> = Result<Option<&'d Doc<'a>>, ()>;
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn next<'a>(before:Result<Option<Doc<'a>>,()>,e:Doc<'a>,bv:&str,aid:u64)
        ->Result<Option<Doc<'a>>,()> {
        let id=text(field(e,"bvid"));
        let b=id.is_some() && id.unwrap()@==bv@;
        let a=unsigned(field(e,"aid"))==aid;
        if !b && !a{before} else if b && a && before==Ok(None){Ok(Some(e))}else{Err(())}
    }
    pub open spec fn fold<'a>(rows:Seq<Doc<'a>>,n:nat,initial:Result<Option<Doc<'a>>,()>,
        bv:&str,aid:u64)->Result<Option<Doc<'a>>,()> decreases n {
        if n==0 {initial} else {next(fold(rows,(n-1) as nat,initial,bv,aid),rows[n-1],bv,aid)}
    }
    pub open spec fn sections<'a>(s:Seq<Doc<'a>>,n:nat,section:u64,bv:&str,aid:u64)
        ->Result<Option<Doc<'a>>,()> decreases n {
        if n==0 {Ok(None)}else{
            let prior=sections(s,(n-1) as nat,section,bv,aid);
            let entries=items(field(s[n-1],"episodes"));
            if unsigned(field(s[n-1],"id"))==section {fold(entries,entries.len(),prior,bv,aid)}
            else {prior}
        }
    }
    pub open spec fn observed<'a>(v:Selection<'a,'_>)->Result<Option<Doc<'a>>,()>{
        match v{Ok(Some(e))=>Ok(Some(*e)),Ok(None)=>Ok(None),Err(_)=>Err(())}
    }
    pub open spec fn catalog<'a>(page:Doc<'a>,section:u64,bv:&str,aid:u64)->Result<Option<Doc<'a>>,()>{
        let s=items(field(field(page,"ugc_season"),"sections"));
        sections(s,s.len(),section,bv,aid)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    observed(r)==fold(rows@,rows@.len(),observed(initial),bv,aid)))]
fn scan<'a, 'd>(
    rows: &'d [Doc<'a>],
    initial: Selection<'a, 'd>,
    bv: &str,
    aid: u64,
) -> Selection<'a, 'd> {
    let mut found = initial;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=rows.len(),
        observed(found)==fold(rows@,i as nat,observed(initial),bv,aid),decreases rows.len()-i))]
    while i < rows.len() {
        let e = &rows[i];
        let by_bv = matches!(string(e.key("bvid")),Some(id) if id==bv);
        let by_aid = e.key("aid").uint() == Some(aid);
        if by_bv || by_aid {
            found = if by_bv && by_aid && matches!(found, Ok(None)) {
                Ok(Some(e))
            } else {
                Err(())
            };
        }
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(fold,2);}
        i += 1;
    }
    found
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    observed(r)==catalog(*page,section,bv,aid)))]
fn search<'a, 'd>(page: &'d Doc<'a>, section: u64, bv: &str, aid: u64) -> Selection<'a, 'd> {
    let s = page.key("ugc_season").key("sections").rows();
    let mut found = Ok(None);
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        observed(found)==sections(s@,i as nat,section,bv,aid),decreases s.len()-i))]
    while i < s.len() {
        if s[i].key("id").uint() == Some(section) {
            found = scan(s[i].key("episodes").rows(), found, bv, aid);
        }
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(sections,2);}
        i += 1;
    }
    found
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn positive(d:Seq<u8>)->int{
        if d.len()==0 || d[0]==48 {-1} else {super::tree::natural(d,d.len())}
    }
    pub open spec fn destination(d:Seq<u8>)->Option<(u64,u64)> {
        let f=wire::fields(d,47);
        let a=positive(f[0]);let b=positive(f[1]);
        if f.len()==2 && a>0 && b>0 {Some((a as u64,b as u64))}else{None}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==(positive(d@)>0),
    r.is_some() ==> r.unwrap()==positive(d@)))]
fn positive_id(d: &[u8]) -> Option<u64> {
    if d.is_empty() || d[0] == 48 {
        return None;
    }
    let n = Node::<&[u8]>::Num(d).uint()?;
    if n == 0 { None } else { Some(n) }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==destination(d@)))]
pub fn target(d: &[u8]) -> Option<(u64, u64)> {
    let f = wire::split(d, b'/');
    if f.len() != 2 {
        return None;
    }
    Some((positive_id(f[0])?, positive_id(f[1])?))
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Membership {
    pub episode_id: Option<u64>,
    pub episode_cid: Option<u64>,
    pub episode_bound: bool,
    pub verified: bool,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn equal(a:Doc,b:Doc)->bool {
        (missing(a) && missing(b)) || (text(a).is_some() && text(b).is_some() &&
            text(a).unwrap()@==text(b).unwrap()@)
    }
    pub open spec fn num(x:Doc)->Option<u64>{
        if unsigned(x)>=0 {Some(unsigned(x) as u64)}else{None}
    }
    pub open spec fn linked(p:Doc)->bool{!(field(p,"binding") is Absent)}
    pub open spec fn route(p:Doc,r:Doc)->bool{
        let t=field(p,"target");
        let prev=field(r,"target");
        &&& missing(t) || text(t).is_some()
        &&& linked(p) ==> text(t).is_some() && missing(prev) &&
            equal(field(field(p,"binding"),"target"),t)
        &&& prev is Absent || equal(prev,t) || (missing(prev) && text(t).is_some() && linked(p))
    }
    pub open spec fn planned(p:Doc,r:Doc)->Option<u64> {
        if linked(p) {num(field(field(p,"binding"),"episode_id"))}
        else if field(r,"target") is Absent && field(r,"episode_id") is Absent {None}
        else if num(field(r,"episode_id")).is_some() {num(field(r,"episode_id"))}
        else {Some(0u64)}
    }
    pub open spec fn observed_episode<'a>(p:Doc,v:Doc<'a>,bv:&str,aid:u64)->Option<Doc<'a>>{
        let raw=bytes(field(p,"target"));
        let t=destination(raw.unwrap()@);
        if raw.is_some() && t.is_some() && unsigned(field(v,"season_id"))==t.unwrap().0 &&
            aid>0 && bv@.len()>0 {
            match catalog(v,t.unwrap().1,bv,aid){Ok(x)=>x,Err(_)=>None}
        }else {None}
    }
    pub open spec fn membership(p:Doc,r:Doc,v:Doc,bv:&str,aid:u64,title:&str)->Option<Membership>{
        let t=field(p,"target");
        let e=observed_episode(p,v,bv,aid);
        let id=num(field(e.unwrap(),"id"));
        let actual=id.unwrap();
        let plan=planned(p,r);
        let name=text(field(e.unwrap(),"title"));
        let sidecar=field(field(p,"binding"),"episode_id");
        let season=field(v,"season_id");
        if !route(p,r){None}
        else if missing(t){
            if missing(season) || unsigned(season)==0 ||
                (text(season).is_some() && text(season).unwrap()@=="0"@){
                Some(Membership{episode_id:None,episode_cid:None,episode_bound:false,verified:true})
            } else {None}
        }else if e.is_some() && name.is_some() && name.unwrap()@==title@ &&
            id.is_some() && actual>0 && (plan.is_none() || plan==id) &&
            (!linked(p) || missing(sidecar) || num(sidecar).is_some()){
            Some(Membership{episode_id:id,episode_cid:num(field(e.unwrap(),"cid")),
                episode_bound:plan.is_some(),verified:plan.is_some() || linked(p)})
        }else {None}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==missing(*x)))]
fn absent(x: &Doc) -> bool {
    matches!(x, Node::Absent | Node::Null)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==equal(*a,*b)))]
fn same(a: &Doc, b: &Doc) -> bool {
    if absent(a) {
        return absent(b);
    }
    matches!((string(a),string(b)),(Some(x),Some(y)) if x==y)
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==route(*p,*r)))]
fn valid_route(p: &Doc, r: &Doc) -> bool {
    let t = p.key("target");
    let prev = r.key("target");
    let bind = p.key("binding");
    let adding = !matches!(bind, Node::Absent);
    if !absent(t) && string(t).is_none() {
        return false;
    }
    if adding && (absent(t) || !absent(prev) || !same(bind.key("target"), t)) {
        return false;
    }
    editing::edit_destination(
        !absent(prev),
        !absent(t),
        matches!(prev, Node::Absent) || same(prev, t),
        adding,
    )
}
#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out==membership(*p,*r,*v,bv,aid,title),
    out.is_some() && !missing(field(*p,"target")) ==> ({
        let m=out.unwrap();
        &&& m.episode_id.is_some() && m.episode_id.unwrap()>0
        &&& (m.episode_bound == (planned(*p,*r)==m.episode_id))
        &&& (m.verified == (m.episode_bound || linked(*p)))
    })))]
fn reconcile(p: &Doc, r: &Doc, v: &Doc, bv: &str, aid: u64, title: &str) -> Option<Membership> {
    if !valid_route(p, r) {
        return None;
    }
    let season = v.key("season_id");
    let Some(raw) = data(p.key("target")) else {
        if !absent(season)
            && season.uint() != Some(0)
            && !matches!(string(season),Some(s) if s=="0")
        {
            return None;
        }
        return Some(Membership {
            episode_id: None,
            episode_cid: None,
            episode_bound: false,
            verified: true,
        });
    };
    let (expected, section) = target(raw)?;
    if season.uint() != Some(expected) || aid == 0 || bv.is_empty() {
        return None;
    }
    let Ok(Some(e)) = search(v, section, bv, aid) else {
        return None;
    };
    let actual = e.key("id").uint()?;
    let bind = p.key("binding");
    let adding = !matches!(bind, Node::Absent);
    let plan = if adding {
        let saved = bind.key("episode_id");
        if !absent(saved) && saved.uint().is_none() {
            return None;
        }
        saved.uint()
    } else if matches!(r.key("target"), Node::Absent) && matches!(r.key("episode_id"), Node::Absent)
    {
        None
    } else {
        Some(r.key("episode_id").uint().unwrap_or(0))
    };
    if string(e.key("title"))? != title || !editing::episode_identity(plan, actual) {
        return None;
    }
    Some(Membership {
        episode_id: Some(actual),
        episode_cid: e.key("cid").uint(),
        episode_bound: plan.is_some(),
        verified: boundary::episode_verified(plan, actual, adding),
    })
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Evidence<'a> {
    pub archive: &'a fields::Fields<'a>,
    pub detail: &'a fields::Fields<'a>,
    pub public: &'a fields::Fields<'a>,
    pub config: &'a Doc<'a>,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Verdict<'a> {
    pub bvid: &'a str,
    pub old_cid: u64,
    pub cid: u64,
    pub title: &'a str,
    pub cover: &'a [u8],
    pub target: Option<&'a str>,
    pub episode_id: Option<u64>,
    pub episode_bound: bool,
    pub verified: bool,
    pub video_only: bool,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn compact(s:Seq<char>,n:nat)->Seq<char> decreases n {
        if n==0 {Seq::empty()}else{
            let prev=compact(s,(n-1) as nat);
            if fields::space(s[n-1] as int) {prev} else {prev.push(s[n-1])}
        }
    }
    pub open spec fn declared(a:Doc,v:Doc,c:Doc)->bool {
        let statement=text(field(c,"statement"));
        let note=text(field(field(a,"creation_statement"),"content"));
        &&& unsigned(field(c,"tid"))==137 && unsigned(field(v,"tid"))==137
        &&& unsigned(field(c,"human_type2"))==1002
        &&& statement.is_some() && statement.unwrap()@=="含AI生成内容"@
        &&& note.is_some() ==> compact(note.unwrap()@,note.unwrap()@.len())!="无需标注"@
    }
    pub open spec fn code<'a>(x:Doc<'a>)->Option<&'a [u8]>{
        match x{Node::Num(d)=>Some(d),_=>bytes(x)}
    }
    pub open spec fn owner_id(x:Doc)->bool{
        let d=bytes(x).unwrap();
        bytes(x).is_some() && 0<d.len()<=20 && d[0]!=48 &&
            forall |i:int| 0<=i<d.len() ==> 48<=#[trigger] d[i]<=57
    }
    pub open spec fn aid_of(x:Doc)->int{
        if code(x).is_some(){positive(code(x).unwrap()@)}else{-1}
    }
    pub open spec fn same_code(x:Doc,d:&[u8])->bool{
        code(x).is_some() && code(x).unwrap()@==d@
    }
    pub open spec fn filename(s:Seq<u8>)->Seq<u8>{
        let path=wire::fields(wire::fields(s,63)[0],35)[0];
        let parts=wire::fields(path,47);
        parts[parts.len()-1]
    }
    pub open spec fn identity(p:Doc,d:Doc,v:Doc)->bool{
        let a=field(d,"archive");
        let id=aid_of(field(p,"aid"));
        let uid=bytes(field(p,"uid")).unwrap();
        let other=field(field(a,"owner"),"mid");
        let direct=field(v,"mid");
        &&& id>0 && aid_of(field(a,"aid"))==id && aid_of(field(v,"aid"))==id
        &&& owner_id(field(p,"uid"))
        &&& same_code(field(a,"mid"),uid) && same_code(field(field(v,"owner"),"mid"),uid)
        &&& (missing(other) || same_code(other,uid)) && (missing(direct) || same_code(direct,uid))
    }
    pub open spec fn consistent(p:Doc,r:Doc,d:Doc,v:Doc,f:Evidence)->bool{
        let a=field(d,"archive");
        let bv=field(p,"bvid");
        let title=field(field(r,"edit"),"title");
        let cover=field(r,"new_cover");
        let name=filename(bytes(cover).unwrap()@);
        let state=text(field(a,"state_desc"));
        &&& identity(p,d,v) && text(bv).is_some() && text(title).is_some()
        &&& state.is_some() && classify(state.unwrap()@)==Moderation::Public
        &&& bytes(cover).is_some() && name.len()>0
        &&& bytes(field(a,"cover")).is_some() && filename(bytes(field(a,"cover")).unwrap()@)==name
        &&& bytes(field(v,"pic")).is_some() && filename(bytes(field(v,"pic")).unwrap()@)==name
        &&& boundary::compliant(fields::metadata(f.archive@,f.detail@,text(field(a,"tag"))))
        &&& declared(a,v,*f.config)
        &&& fields::field(f.public@,"state")==fields::Atom::Integer(0i64)
        &&& fields::field(f.detail@,"in_season")==fields::Atom::Flag(text(field(p,"target")).is_some())
        &&& fields::identical(fields::field(f.archive@,"title"),fields::Atom::Text(bytes(title).unwrap()))
        &&& fields::identical(fields::field(f.public@,"title"),fields::Atom::Text(bytes(title).unwrap()))
        &&& fields::identical(fields::field(f.archive@,"bvid"),fields::Atom::Text(bytes(bv).unwrap()))
        &&& fields::identical(fields::field(f.public@,"bvid"),fields::Atom::Text(bytes(bv).unwrap()))
    }
    pub open spec fn allowed(p:Doc,r:Doc,d:Doc,v:Doc,f:Evidence)->bool {
        let old=unsigned(field(r,"cid"));
        let new=unsigned(field(r,"new_cid"));
        let m=membership(p,r,v,text(field(p,"bvid")).unwrap(),aid_of(field(p,"aid")) as u64,
            text(field(field(r,"edit"),"title")).unwrap());
        &&& consistent(p,r,d,v,f) && m.is_some()
        &&& old>0 && new>0 && old!=new
        &&& unsigned(field(at(field(d,"videos"),0),"cid"))==new
        &&& unsigned(field(v,"cid"))==new
        &&& fields::field(f.public@,"pages")==fields::Atom::List(1usize)
        &&& unsigned(field(at(field(v,"pages"),0),"cid"))==new
        &&& !missing(field(p,"target")) ==> m.unwrap().episode_cid==Some(new as u64)
    }
}
// The archive half of fields::published already requires statement id 1
// and category 1002. Only an explicit contradictory platform note vetoes it.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==declared(*a,*v,*cfg)))]
fn declaration(a: &Doc, v: &Doc, cfg: &Doc) -> bool {
    if cfg.key("tid").uint() != Some(137)
        || v.key("tid").uint() != Some(137)
        || cfg.key("human_type2").uint() != Some(1002)
        || !matches!(string(cfg.key("statement")),Some(t) if t=="含AI生成内容")
    {
        return false;
    }
    let Some(note) = string(a.key("creation_statement").key("content")) else {
        return true;
    };
    let text: Vec<char> = note.chars().collect();
    let mut s = String::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant text@==note@,i<=text.len(),
        s@==compact(text@,i as nat),decreases text.len()-i))]
    while i < text.len() {
        if !fields::whitespace(text[i]) {
            s.push(text[i]);
        }
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(compact,2);}
        i += 1;
    }
    s.as_str() != "无需标注"
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==code(*x)))]
fn digits<'a>(x: &Doc<'a>) -> Option<&'a [u8]> {
    match x {
        Node::Num(d) => Some(*d),
        _ => data(x),
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_some()==(aid_of(*x)>0),
    r.is_some() ==> r.unwrap()==aid_of(*x)))]
fn aid(x: &Doc) -> Option<u64> {
    positive_id(digits(x)?)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(missing(*x)||same_code(*x,owner))))]
fn optional_owner(x: &Doc, owner: &[u8]) -> bool {
    absent(x) || matches!(digits(x),Some(id) if editing::same_bytes(id,owner))
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==filename(s@)))]
fn cover_id(s: &[u8]) -> &[u8] {
    let query = wire::split(s, b'?');
    let fragments = wire::split(query[0], b'#');
    let parts = wire::split(fragments[0], b'/');
    parts[parts.len() - 1]
}
#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out.is_some()==allowed(*p,*r,*d,*v,*f),
    out.is_some() ==> ({
        let t=out.unwrap();
        let m=membership(*p,*r,*v,t.bvid,aid_of(field(*p,"aid")) as u64,t.title);
        &&& Some(t.bvid)==text(field(*p,"bvid")) && Some(t.title)==text(field(field(*r,"edit"),"title"))
        &&& t.old_cid==unsigned(field(*r,"cid")) && t.cid==unsigned(field(*r,"new_cid"))
        &&& t.cid!=t.old_cid && t.cid>0 && t.old_cid>0
        &&& t.cover@==filename(bytes(field(*r,"new_cover")).unwrap()@)
        &&& t.target==text(field(*p,"target"))
        &&& t.video_only==(field(*r,"video_only")==Node::Flag(true))
        &&& m.is_some() && t.episode_id==m.unwrap().episode_id && t.episode_bound==m.unwrap().episode_bound
        &&& t.verified==m.unwrap().verified
        &&& t.target.is_some() ==> (t.episode_id.is_some() && t.episode_id.unwrap()>0 &&
            (t.verified==(linked(*p)||t.episode_bound)) && (t.episode_bound==(planned(*p,*r)==t.episode_id)))
    })))]
pub fn check<'a>(
    p: &Doc<'a>,
    r: &Doc<'a>,
    d: &Doc<'a>,
    v: &Doc<'a>,
    f: &Evidence,
) -> Option<Verdict<'a>> {
    let a = d.key("archive");
    let bv = p.key("bvid");
    let bvid = string(bv)?;
    let id = aid(p.key("aid"))?;
    let owner = data(p.key("uid"))?;
    let name = r.key("edit").key("title");
    let title = string(name)?;
    if !super::identifier(owner)
        || aid(a.key("aid")) != Some(id)
        || aid(v.key("aid")) != Some(id)
        || !optional_owner(a.key("owner").key("mid"), owner)
        || !optional_owner(v.key("mid"), owner)
    {
        return None;
    }
    let old = r.key("cid").uint()?;
    let new = r.key("new_cid").uint()?;
    let cover = cover_id(data(r.key("new_cover"))?);
    let m = reconcile(p, r, v, bvid, id, title)?;
    let target = string(p.key("target"));
    let publication = fields::Publication {
        old,
        new,
        creator: d.key("videos").slot(0).key("cid").uint()?,
        viewer: v.key("cid").uint()?,
        page: v.key("pages").slot(0).key("cid").uint(),
        collection: target.is_some(),
        episode: m.episode_cid,
        public: matches!(status(string(a.key(state_key()))?), Moderation::Public),
        declared: declaration(a, v, f.config),
        owner,
        creator_owner: digits(a.key("mid"))?,
        viewer_owner: digits(v.key("owner").key("mid"))?,
        cover,
        creator_cover: cover_id(data(a.key("cover"))?),
        viewer_cover: cover_id(data(v.key("pic"))?),
        title: data(name)?,
        bv: data(bv)?,
    };
    if !fields::published(
        f.archive,
        f.detail,
        f.public,
        string(a.key("tag")),
        publication,
    ) {
        return None;
    }
    Some(Verdict {
        bvid,
        old_cid: old,
        cid: new,
        title,
        cover,
        target,
        episode_id: m.episode_id,
        episode_bound: m.episode_bound,
        verified: m.verified,
        video_only: matches!(r.key("video_only"), Node::Flag(true)),
    })
}

#[cfg(verus_keep_ghost)]
verus! {
    // Exercise the real lookup and joining code. Legacy receipts carry no
    // original id. A first, explicitly authorized link can be verified but
    // cannot be called bound before its id is saved.
    #[verifier::rlimit(45)]
    fn membership_edges(adding:bool,legacy:bool,stale:bool,collision:bool) -> (ok:bool)
        ensures ok==(!collision && (!stale || (legacy && !adding)))
    {
        let t:&[u8]=&[51u8,47,52];
        let three:&[u8]=&[51u8];
        let four:&[u8]=&[52u8];
        let six:&[u8]=&[54u8];
        let seven:&[u8]=&[55u8];
        let nine:&[u8]=&[57u8];
        let aid:&[u8]=&[50u8,49];
        let bv:&[u8]=&[98u8];
        let title:&[u8]=&[116u8];
        let mut post=Vec::new();
        post.push(("target",Node::Text(("3/4",t))));
        let mut receipt=Vec::new();
        if adding {
            let mut binding=Vec::new();
            binding.push(("target",Node::Text(("3/4",t))));
            binding.push(("episode_id",if stale {Node::Num(seven)} else {Node::Null}));
            post.push(("binding",Node::Object(binding)));
            receipt.push(("target",Node::Null));
            receipt.push(("episode_id",Node::Null));
        }else if !legacy {
            receipt.push(("target",Node::Text(("3/4",t))));
            receipt.push(("episode_id",Node::Num(if stale {seven}else{six})));
        }
        let mut episode=Vec::new();
        episode.push(("bvid",Node::Text(("b",bv))));
        episode.push(("aid",Node::Num(aid)));
        episode.push(("id",Node::Num(six)));
        episode.push(("title",Node::Text(("t",title))));
        episode.push(("cid",Node::Num(nine)));
        let mut rows=Vec::new();
        rows.push(Node::Object(episode));
        if collision {
            let mut other=Vec::new();
            other.push(("aid",Node::Num(aid)));
            rows.push(Node::Object(other));
        }
        let mut part=Vec::new();
        part.push(("id",Node::Num(four)));
        part.push(("episodes",Node::Array(rows)));
        let mut all=Vec::new();
        all.push(Node::Object(part));
        let mut season=Vec::new();
        season.push(("sections",Node::Array(all)));
        let mut page=Vec::new();
        page.push(("season_id",Node::Num(three)));
        page.push(("ugc_season",Node::Object(season)));
        let p=Node::Object(post);
        let r=Node::Object(receipt);
        let v=Node::Object(page);
        let result=reconcile(&p,&r,&v,"b",21,"t");
        proof {
            reveal_strlit("b");reveal_strlit("target");reveal_strlit("binding");
            reveal_strlit("episode_id");reveal_strlit("season_id");reveal_strlit("ugc_season");
            reveal_strlit("sections");reveal_strlit("id");reveal_strlit("episodes");
            reveal_strlit("aid");reveal_strlit("bvid");reveal_strlit("title");reveal_strlit("cid");
            reveal_with_fuel(super::tree::find,6);
            reveal_with_fuel(super::tree::natural,4);
            reveal_with_fuel(sections,2);
            reveal_with_fuel(fold,3);
            assert(t@ =~= seq![51u8,47,52]);
            assert(destination(seq![51u8,47,52])==Some((3u64,4u64))) by(compute);
            assert(route(p,r));
            assert(catalog(v,4,"b",21).is_err()==collision);
            if result.is_some() {
                let m=result.unwrap();
                assert(m.episode_id==Some(6u64) && m.episode_cid==Some(9u64));
                assert(m.episode_bound==(!adding && !legacy));
                assert(m.verified==(adding || !legacy));
            }
        }
        result.is_some()
    }
}
