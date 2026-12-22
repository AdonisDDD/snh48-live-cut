//! Named observations from an already decoded JSON object. Keys stay as
//! strings until lookup. A number is never substituted for textual evidence.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Atom<'a> {
    Absent,
    Null,
    Other,
    Text(&'a [u8]),
    Integer(i64),
    Flag(bool),
    List(usize),
    Object { id: Option<i64>, permit: bool },
}

pub type Fields<'a> = [(&'a str, Atom<'a>)];
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Episode<'a> {
    pub section: Option<u64>,
    pub bv: Option<&'a str>,
    pub aid: Option<u64>,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn candidate(e:Episode,s:u64,b:&str,id:u64)->bool{
        e.section==Some(s) && ((e.bv.is_some() && e.bv.unwrap()@==b@) || e.aid==Some(id))
    }
    pub open spec fn alone(a:Seq<Episode>,s:u64,b:&str,id:u64,i:int)->bool{
        &&& 0<=i<a.len() && a[i].section==Some(s)
        &&& a[i].bv.is_some() && a[i].bv.unwrap()@==b@ && a[i].aid==Some(id)
        &&& forall |k:int| 0<=k<a.len() && k!=i ==> !#[trigger] candidate(a[k],s,b,id)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(season>0 && actual==Some(season) && section>0 && bv@.len()>0 && aid>0 &&
        (exists |i:int| #[trigger] alone(a@,section,bv,aid,i))),
    r.is_some() ==> alone(a@,section,bv,aid,r.unwrap() as int)))]
pub fn episode(
    a: &[Episode<'_>],
    actual: Option<u64>,
    season: u64,
    section: u64,
    bv: &str,
    aid: u64,
) -> Option<usize> {
    #[cfg(verus_keep_ghost)]
    proof! {reveal_strlit("");assert((bv@.len()==0)==(bv@ =~= ""@));}
    if season == 0 || actual != Some(season) || section == 0 || bv.is_empty() || aid == 0 {
        return None;
    }
    let mut found: Option<usize> = None;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=a.len(),found.is_some() ==> found.unwrap()<i &&
            a[found.unwrap() as int].section==Some(section) &&
            a[found.unwrap() as int].bv.is_some() && a[found.unwrap() as int].bv.unwrap()@==bv@ &&
            a[found.unwrap() as int].aid==Some(aid),
        forall |k:int| 0<=k<i ==> #[trigger] candidate(a[k],section,bv,aid)==(found.is_some() && found.unwrap()==k),
        decreases a.len()-i))]
    while i < a.len() {
        let e = a[i];
        let same_bv = match e.bv {
            Some(b) => b == bv,
            None => false,
        };
        let same_aid = e.aid == Some(aid);
        if e.section == Some(section) && (same_bv || same_aid) {
            if found.is_some() || !same_bv || !same_aid {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(candidate(a[i as int],section,bv,aid));
                    if found.is_some(){assert(candidate(a[found.unwrap() as int],section,bv,aid));}
                    assert forall |k:int| !#[trigger] alone(a@,section,bv,aid,k) by {
                        if alone(a@,section,bv,aid,k){assert(k==i);}
                    }
                }
                return None;
            }
            found = Some(i);
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        if found.is_some(){assert(alone(a@,section,bv,aid,found.unwrap() as int));}
        else {assert forall |k:int| !#[trigger] alone(a@,section,bv,aid,k) by {
            if alone(a@,section,bv,aid,k){assert(candidate(a[k],section,bv,aid));}
        }}
    }
    found
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn get<'a>(a:Seq<(&'a str,Atom<'a>)>,k:Seq<char>,n:nat)->Atom<'a>
        decreases n
    {
        if n==0 {Atom::Absent} else if a[n-1].0@==k {a[n-1].1}
        else {get(a,k,(n-1) as nat)}
    }
    pub open spec fn field<'a>(a:Seq<(&'a str,Atom<'a>)>,k:&str)->Atom<'a> {get(a,k@,a.len())}
    pub open spec fn string<'a>(a:Atom<'a>)->Option<&'a [u8]> {
        match a { Atom::Text(b)=>Some(b),_=>None }
    }
    pub open spec fn number(a:Atom)->Option<i64> {
        match a { Atom::Integer(n)=>Some(n),_=>None }
    }
    pub open spec fn array_len(a:Atom)->Option<usize> {
        match a { Atom::List(n)=>Some(n),_=>None }
    }
    pub open spec fn nested_id(a:Atom)->Option<i64> {
        match a { Atom::Object{id,..}=>id,_=>None }
    }
    pub open spec fn permission(a:Atom)->bool {
        match a { Atom::Object{permit,..}=>permit,_=>false }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==field(a@,key)))]
pub fn read<'a>(a: &Fields<'a>, key: &str) -> Atom<'a> {
    let mut v = Atom::Absent;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(), v==get(a@,key@,i as nat),
        decreases a.len()-i))]
    while i < a.len() {
        if a[i].0 == key {
            v = a[i].1;
        }
        i += 1;
    }
    v
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==string(a)))]
pub fn text(a: Atom<'_>) -> Option<&[u8]> {
    match a {
        Atom::Text(s) => Some(s),
        _ => None,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==number(a)))]
pub fn integer(a: Atom<'_>) -> Option<i64> {
    match a {
        Atom::Integer(n) => Some(n),
        _ => None,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==array_len(a)))]
pub fn length(a: Atom<'_>) -> Option<usize> {
    match a {
        Atom::List(n) => Some(n),
        _ => None,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(Atom::Object{id:number(field(o@,"id")),permit:field(o@,"can_replace")==Atom::Flag(true)})))]
pub fn object(o: &Fields<'_>) -> Atom<'static> {
    Atom::Object {
        id: integer(read(o, "id")),
        permit: matches!(read(o, "can_replace"), Atom::Flag(true)),
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==nested_id(a)))]
fn id(a: Atom<'_>) -> Option<i64> {
    match a {
        Atom::Object { id, .. } => id,
        _ => None,
    }
}
// Only ASCII commas separate entries. Unicode White_Space is allowed on
// either side of the entire label, never inside it.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn space(x:int)->bool{
        9<=x<=13 || x==32 || x==133 || x==160 || x==5760 || 8192<=x<=8202 ||
        x==8232 || x==8233 || x==8239 || x==8287 || x==12288
    }
    // A completed earlier field and the exact matched length of the current
    // field. -1 means only a delimiter can start another candidate.
    pub open spec fn progress(s:Seq<char>,n:nat)->(bool,int) decreases n {
        if n==0 {(false,0int)}else{
            let (done,k)=progress(s,(n-1) as nat);
            let c=s[n-1];
            if c==',' {(done || k==4,0int)}
            else if (k==0 || k==4) && space(c as int) {(done,k)}
            else if 0<=k<4 && seq!['A','I','剪','辑'][k]==c {(done,k+1)}
            else {(done,-1int)}
        }
    }
    pub open spec fn has_tag(t:Option<&str>)->bool {
        match t {
            None=>false,
            Some(s)=>{let (done,k)=progress(s@,s@.len());done || k==4}
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==space(c as int)))]
pub fn whitespace(c: char) -> bool {
    matches!(c as u32, 0x9..=0xd | 0x20 | 0x85 | 0xa0 | 0x1680 | 0x2000..=0x200a |
        0x2028 | 0x2029 | 0x202f | 0x205f | 0x3000)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==has_tag(tags)))]
fn tagged(tags: Option<&str>) -> bool {
    let Some(raw) = tags else { return false };
    let text: Vec<char> = raw.chars().collect();
    let mut i = 0usize;
    let mut k = 0i8;
    let mut done = false;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=text.len(), text@==raw@,
        -1<=k<=4, progress(text@,i as nat)==(done,k as int),decreases text.len()-i))]
    while i < text.len() {
        let c = text[i];
        if c == ',' {
            done = done || k == 4;
            k = 0;
        } else if matches!((k, c), (0, 'A') | (1, 'I') | (2, '剪') | (3, '辑')) {
            k += 1;
        } else if (k != 0 && k != 4) || !whitespace(c) {
            k = -1;
        }
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(progress,2);}
        i += 1;
    }
    done || k == 4
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn metadata(a:Seq<(&str,Atom)>,d:Seq<(&str,Atom)>,tags:Option<&str>)->super::boundary::Archive {
        super::boundary::Archive{
            state:number(field(a,"state")),tid:number(field(a,"tid")),
            category:nested_id(field(a,"human_type2")),copyright:number(field(a,"copyright")),
            private:number(field(a,"is_only_self")),declaration:nested_id(field(a,"creation_statement")),
            tagged:has_tag(tags),
            parts:array_len(field(d,"videos"))
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==metadata(a@,d@,tags)))]
pub fn archive(a: &Fields<'_>, d: &Fields<'_>, tags: Option<&str>) -> super::boundary::Archive {
    super::boundary::Archive {
        state: integer(read(a, "state")),
        tid: integer(read(a, "tid")),
        category: id(read(a, "human_type2")),
        copyright: integer(read(a, "copyright")),
        private: integer(read(a, "is_only_self")),
        declaration: id(read(a, "creation_statement")),
        tagged: tagged(tags),
        parts: length(read(d, "videos")),
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(title && permission(field(d@,"replace_check")) && super::boundary::compliant(metadata(a@,d@,tags)))))]
pub fn eligible(a: &Fields<'_>, d: &Fields<'_>, tags: Option<&str>, title: bool) -> bool {
    let permission = matches!(read(d, "replace_check"), Atom::Object { permit: true, .. });
    super::boundary::can_replace(archive(a, d, tags), permission, title)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==identical(a,b)))]
pub(super) fn same(a: Atom<'_>, b: Atom<'_>) -> bool {
    match (a, b) {
        (Atom::Text(x), Atom::Text(y)) => !x.is_empty() && super::editing::same_bytes(x, y),
        _ => false,
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let n=Atom::Text(name);
    let requested=field(art@,"creative_name");
    &&& r.is_some()==(!wide && rect.is_some() && rect.unwrap()@==seq![0u32,0u32,608u32,1080u32] &&
        identical(field(pin@,"name"),n) && identical(field(creative@,"name"),n) &&
        (requested==Atom::Null || requested==Atom::Absent || identical(requested,n)) &&
        identical(field(pin@,"fingerprint"),Atom::Text(signature)))
    &&& r.is_some() ==> ({
        let p=r.unwrap();
        !p.wide && p.video && p.registered && p.same_default && p.same_selection && p.standard_rect && p.same_render
    })
})))]
pub fn portrait(
    pin: &Fields<'_>,
    creative: &Fields<'_>,
    art: &Fields<'_>,
    wide: bool,
    rect: Option<[u32; 4]>,
    name: &[u8],
    signature: &[u8],
) -> Option<super::editing::PortraitCheck> {
    let n = Atom::Text(name);
    let requested = read(art, "creative_name");
    let check = super::editing::PortraitCheck {
        wide,
        video: rect.is_some(),
        registered: same(read(pin, "name"), n),
        same_default: same(read(creative, "name"), n),
        same_selection: matches!(requested, Atom::Null | Atom::Absent) || same(requested, n),
        standard_rect: matches!(rect, Some([0, 0, 608, 1080])),
        same_render: same(read(pin, "fingerprint"), Atom::Text(signature)),
    };
    #[cfg(verus_keep_ghost)]
    proof! {if rect.is_some() && check.standard_rect{
        assert(rect.unwrap()@ =~= seq![0u32,0u32,608u32,1080u32]);
    }}
    if super::editing::portrait_allowed(check) {
        Some(check)
    } else {
        None
    }
}

// Authoritative IDs and normalized cover names come from independent reads.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Publication<'a> {
    pub old: u64,
    pub new: u64,
    pub creator: u64,
    pub viewer: u64,
    pub page: Option<u64>,
    pub collection: bool,
    pub episode: Option<u64>,
    pub public: bool,
    pub declared: bool,
    pub owner: &'a [u8],
    pub creator_owner: &'a [u8],
    pub viewer_owner: &'a [u8],
    pub cover: &'a [u8],
    pub creator_cover: &'a [u8],
    pub viewer_cover: &'a [u8],
    pub title: &'a [u8],
    pub bv: &'a [u8],
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(
    super::boundary::compliant(metadata(a@,d@,tags)) && p.public && p.declared &&
    field(v@,"state")==Atom::Integer(0i64) && field(d@,"in_season")==Atom::Flag(p.collection) &&
    p.owner@.len()>0 && p.owner@==p.creator_owner@ && p.owner@==p.viewer_owner@ &&
    p.cover@.len()>0 && p.cover@==p.creator_cover@ && p.cover@==p.viewer_cover@ &&
    identical(field(a@,"title"),Atom::Text(p.title)) && identical(field(v@,"title"),Atom::Text(p.title)) &&
    identical(field(a@,"bvid"),Atom::Text(p.bv)) && identical(field(v@,"bvid"),Atom::Text(p.bv)) &&
    p.old>0 && p.new>0 && p.new!=p.old && p.creator==p.new && p.viewer==p.new &&
    field(v@,"pages")==Atom::List(1usize) && p.page==Some(p.new) &&
    (!p.collection || p.episode==Some(p.new)))))]
pub fn published(
    a: &Fields<'_>,
    d: &Fields<'_>,
    v: &Fields<'_>,
    tags: Option<&str>,
    p: Publication<'_>,
) -> bool {
    let meta = p.public
        && p.declared
        && integer(read(v, "state")) == Some(0)
        && matches!(read(d,"in_season"),Atom::Flag(x) if x==p.collection)
        && !p.owner.is_empty()
        && super::editing::same_bytes(p.owner, p.creator_owner)
        && super::editing::same_bytes(p.owner, p.viewer_owner)
        && !p.cover.is_empty()
        && super::editing::same_bytes(p.cover, p.creator_cover)
        && super::editing::same_bytes(p.cover, p.viewer_cover)
        && same(read(a, "title"), Atom::Text(p.title))
        && same(read(v, "title"), Atom::Text(p.title))
        && same(read(a, "bvid"), Atom::Text(p.bv))
        && same(read(v, "bvid"), Atom::Text(p.bv));
    super::boundary::public_edition(super::boundary::Edition {
        old: p.old,
        new: p.new,
        creator: p.creator,
        viewer: p.viewer,
        pages: length(read(v, "pages")),
        page_cid: p.page,
        collection: p.collection,
        episode_cid: p.episode,
        metadata: meta,
        archive: archive(a, d, tags),
    })
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn identical(a:Atom,b:Atom)->bool {
        string(a).is_some() && string(b).is_some() && string(a).unwrap().len()>0
            && string(a).unwrap()@==string(b).unwrap()@
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(if restricted { action==super::editing::CoverAction::Keep &&
        identical(field(old@,"title"),field(body@,"title")) &&
        identical(field(old@,"cover"),field(body@,"cover")) }
        else {action==super::editing::CoverAction::Upload})))]
pub fn protected(
    old: &Fields<'_>,
    body: &Fields<'_>,
    restricted: bool,
    action: super::editing::CoverAction,
) -> bool {
    if !restricted {
        return matches!(action, super::editing::CoverAction::Upload);
    }
    let (Some(t), Some(c), Some(u), Some(d)) = (
        text(read(old, "title")),
        text(read(old, "cover")),
        text(read(body, "title")),
        text(read(body, "cover")),
    ) else {
        return false;
    };
    super::editing::payload_allowed(true, action, t, c, u, d)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn keys<'a>(o:Seq<(&'a str,Atom<'a>)>)->super::PlanKeys<'a> {
        super::PlanKeys {member:string(field(o,"member_id")),live:string(field(o,"live_id"))}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==keys(o@)))]
pub fn plan<'a>(o: &Fields<'a>) -> super::PlanKeys<'a> {
    super::PlanKeys {
        member: text(read(o, "member_id")),
        live: text(read(o, "live_id")),
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let m=string(field(o@,"member_id"));
    &&& r==(m.is_some() && super::codec::canonical(m.unwrap()@)
        && super::decimal_value(m.unwrap()@,m.unwrap().len() as nat)==member)
})))]
pub fn belongs(o: &Fields<'_>, member: i64) -> bool {
    match plan(o).member {
        Some(s) => super::plan_member(s, member),
        None => false,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(super::plan_identity(keys(o@),member,live@) && expected>=0 &&
        field(o@,"revision")==Atom::Integer(expected))))]
pub fn saved(o: &Fields<'_>, member: i64, live: &[u8], expected: i64) -> bool {
    super::saved_plan(
        plan(o),
        member,
        live,
        integer(read(o, "revision")),
        expected,
    )
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let m=number(field(o@,"member_id"));
    let l=string(field(o@,"live_id"));
    let c=string(field(o@,"clip_id"));
    let v=string(field(o@,"version"));
    let u=string(field(o@,"uid"));
    &&& r==(phase==super::Phase::Submitting && !duplicate &&
        m==Some(now.member) && now.member>0 &&
        l.is_some() && l.unwrap()@==now.live@ && super::codec::canonical(now.live@) &&
        c.is_some() && c.unwrap()@==now.clip@ && now.clip.len()>0 &&
        v.is_some() && v.unwrap()@==now.version@ && now.version.len()>0 && requested@==now.version@ &&
        u.is_some() && u.unwrap()@==now.owner@ && now.owner.len()>0)
})))]
pub fn receipt(
    o: &Fields<'_>,
    phase: super::Phase,
    now: super::boundary::ReceiptKeys<'_>,
    requested: &[u8],
    duplicate: bool,
) -> bool {
    let (Some(member), Some(live), Some(clip), Some(version), Some(owner)) = (
        integer(read(o, "member_id")),
        text(read(o, "live_id")),
        text(read(o, "clip_id")),
        text(read(o, "version")),
        text(read(o, "uid")),
    ) else {
        return false;
    };
    super::boundary::accept_receipt(
        phase,
        super::boundary::ReceiptKeys {
            member,
            live,
            clip,
            version,
            owner,
        },
        now,
        requested,
        duplicate,
    )
}
#[cfg(verus_keep_ghost)]
verus! {
    fn deny_append(a:&Fields,d:&Fields,tags:Option<&str>,title:bool) {
        let allowed=eligible(a,d,tags,title);
        assert(allowed ==> field(d@,"videos")==Atom::List(1usize));
        assert(allowed ==> permission(field(d@,"replace_check")) && title);
        assert(allowed ==> field(a@,"copyright")==Atom::Integer(1i64) && field(a@,"state")==Atom::Integer(0i64));
    }
    fn owner_types(x:Atom,member:i64,s:&[u8]) {
        proof {reveal_strlit("member_id");reveal_strlit("live_id");}
        let empty=belongs(&[],member);
        let wrong=belongs(&[("live_id",Atom::Text(s))],member);
        let typed=belongs(&[("member_id",x)],member);
        let digits=super::plan_member(s,member);
        let named=belongs(&[("member_id",Atom::Text(s))],member);
        proof {reveal_with_fuel(get,3);}
        assert(!empty && !wrong && named==digits);
        assert(typed ==> x is Text);
    }
}
