//! Rules between Clap decoding and Serde encoding for the replace binary.
//! V is the original JSON value. Copying a reference preserves arbitrary
//! nested data, including fields unknown to this version of the client.
#[cfg(verus_keep_ghost)]
use super::{
    boundary,
    names::{Screened, blocked},
};
use super::{
    editing::{self, CoverAction},
    fields::{self, Atom},
};
#[cfg(not(verus_keep_ghost))]
use biliup::titles::Screened;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(clap::Parser))]
pub struct Args {
    pub bv: String,
    #[cfg_attr(not(verus_keep_ghost), arg(long))]
    pub sync_episode: Option<u64>,
    #[cfg_attr(not(verus_keep_ghost), arg(long))]
    pub task: Option<String>,
    /// Keep the existing cover and title, without uploading a cover.
    #[cfg_attr(not(verus_keep_ghost), arg(long))]
    pub video_only: bool,
    #[cfg_attr(not(verus_keep_ghost), arg(long))]
    pub title: Option<String>,
    #[cfg_attr(not(verus_keep_ghost), arg(long))]
    pub confirm: Option<String>,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Review {
    Pair,
    VideoOnly,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug)]
pub enum Usage {
    Conflict(&'static str),
    Missing(&'static str),
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn valid(a:Args)->bool {
        &&& a.sync_episode.is_some() ==> a.task.is_none() && a.title.is_some()
        &&& a.video_only ==> a.task.is_some() && a.title.is_none()
        &&& a.confirm.is_some() ==> a.task.is_some()
    }
    pub open spec fn chosen<'a>(a:Args,old:Option<&'a str>,t:Option<&str>)->bool {
        match a.title {Some(s)=>t.is_some() && t.unwrap()@==s@,
            None=>t.is_some()==old.is_some() && (t.is_some() ==> t.unwrap()@==old.unwrap()@)}
    }
}
impl Args {
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
        r.is_ok()==valid(self),r.is_ok() ==> r.unwrap()==self,
        self.video_only && self.title.is_some() ==> r.is_err()))]
    pub fn checked(self) -> Result<Self, Usage> {
        self.check()?;
        Ok(self)
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.is_ok()==valid(*self)))]
    fn check(&self) -> Result<(), Usage> {
        if self.video_only && self.title.is_some() {
            return Err(Usage::Conflict("--video-only 与 --title 不能同时使用"));
        }
        if self.sync_episode.is_some() && self.task.is_some() {
            return Err(Usage::Conflict("--sync-episode 与 --task 不能同时使用"));
        }
        if self.sync_episode.is_some() && self.title.is_none() {
            return Err(Usage::Missing("--sync-episode 需要 --title"));
        }
        if (self.video_only || self.confirm.is_some()) && self.task.is_none() {
            return Err(Usage::Missing("--video-only 或 --confirm 需要 --task"));
        }
        Ok(())
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures chosen(*self,old,r)))]
    pub fn selected<'a>(&'a self, old: Option<&'a str>) -> Option<&'a str> {
        match &self.title {
            Some(s) => Some(s.as_str()),
            None => old,
        }
    }
}

#[cfg(not(verus_keep_ghost))]
impl Args {
    pub fn try_parse_from<I, T>(args: I) -> Result<Self, clap::Error>
    where
        I: IntoIterator<Item = T>,
        T: Into<std::ffi::OsString> + Clone,
    {
        use clap::error::ErrorKind;
        <Self as clap::Parser>::try_parse_from(args)?
            .checked()
            .map_err(|error| match error {
                Usage::Conflict(message) => clap::Error::raw(ErrorKind::ArgumentConflict, message),
                Usage::Missing(message) => {
                    clap::Error::raw(ErrorKind::MissingRequiredArgument, message)
                }
            })
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Object<'a, V> {
    pub fields: Vec<(&'a str, Atom<'a>)>,
    pub values: Vec<(&'a str, &'a V)>,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn value<'a,V>(o:Seq<(&'a str,&'a V)>,k:Seq<char>,n:nat)->Option<&'a V>
        decreases n
    {
        if n==0{None} else if o[n-1].0@==k {Some(o[n-1].1)} else {value(o,k,(n-1) as nat)}
    }
    pub open spec fn copy_of<'a,V>(o:Object<'a,V>,k:&str)->Option<&'a V>{
        match fields::field(o.fields@,k) {
            Atom::Null | Atom::Absent=>None,
            _=>value(o.values@,k@,o.values@.len())
        }
    }
}
impl<'a, V> Object<'a, V> {
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==copy_of(*self,key)))]
    pub fn get(&self, key: &str) -> Option<&'a V> {
        if matches!(fields::read(&self.fields, key), Atom::Null | Atom::Absent) {
            return None;
        }
        let mut out = None;
        let mut i = 0usize;
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant
            i<=self.values.len(),out==value(self.values@,key@,i as nat),
            decreases self.values.len()-i))]
        while i < self.values.len() {
            if self.values[i].0 == key {
                out = Some(self.values[i].1);
            }
            i += 1;
        }
        out
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Roots<'a, V> {
    pub archive: &'a V,
    pub reply: Option<&'a V>,
    pub videos: &'a V,
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(copy_of(*d,"archive").is_some() && copy_of(*d,"videos").is_some()),
    r.is_some() ==> Some(r.unwrap().archive)==copy_of(*d,"archive") &&
        r.unwrap().reply==copy_of(*d,"reply") && Some(r.unwrap().videos)==copy_of(*d,"videos")))]
pub fn roots<'a, V>(d: &Object<'a, V>) -> Option<Roots<'a, V>> {
    Some(Roots {
        archive: d.get("archive")?,
        reply: d.get("reply"),
        videos: d.get("videos")?,
    })
}

// Only the conversion of a non-null JSON reference to a string is delegated
// to the adapter. All source keys are selected here.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Header<'a, V> {
    pub title: Option<&'a V>,
    pub cover: Option<&'a V>,
    pub tags: Option<&'a V>,
}
#[cfg_attr(verus_keep_ghost,verus_spec(h=>ensures
    h.title==copy_of(*a,"title"),h.cover==copy_of(*a,"cover"),h.tags==copy_of(*a,"tag")))]
pub fn header<'a, V>(a: &Object<'a, V>) -> Header<'a, V> {
    Header {
        title: a.get("title"),
        cover: a.get("cover"),
        tags: a.get("tag"),
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize), serde(untagged))]
pub enum Setting<'a, V> {
    Saved(&'a V),
    Flag(bool),
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize))]
pub struct Declaration {
    pub id: i64,
}

// Every output name below is the actual Serde key. No rename or flatten
// rules and no hand-maintained second list of fields in the transport.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize))]
pub struct Body<'a, V> {
    pub title: &'a str,
    pub human_type2: i64,
    pub web_os: i64,
    pub creation_statement: Declaration,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub cover: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub subtitle: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub dolby: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub up_close_reply: Option<Setting<'a, V>>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub up_selection_reply: Option<Setting<'a, V>>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub aid: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub tid: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub copyright: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub source: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub desc: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub desc_v2: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub desc_format_id: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub open_subtitle: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub interactive: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub act_reserve_create: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub recreate: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub dynamic: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub tag: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub is_only_self: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub no_reprint: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub open_elec: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub lossless_music: Option<&'a V>,
    #[cfg_attr(not(verus_keep_ghost), serde(skip_serializing_if = "Option::is_none"))]
    pub is_space_hidden: Option<&'a V>,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Source<'a, V> {
    pub archive: Object<'a, V>,
    pub detail: Object<'a, V>,
    pub reply: Vec<(&'a str, Atom<'a>)>,
    pub tags: Option<&'a str>,
    pub original_title: Option<&'a str>,
    pub has_cover: bool,
    pub part: Option<Screened<'a>>,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn setting<'a,V>(saved:Option<&'a V>,fallback:Option<bool>)->Option<Setting<'a,V>> {
        match saved {
            Some(v)=>Some(Setting::Saved(v)),
            None=>match fallback {Some(b)=>Some(Setting::Flag(b)),None=>None}
        }
    }
    pub open spec fn captions<'a,V>(s:Source<'a,V>)->Option<&'a V> {
        if fields::field(s.archive.fields@,"subtitle") is Object {copy_of(s.archive,"subtitle")}
        else if fields::field(s.detail.fields@,"subtitle") is Object {copy_of(s.detail,"subtitle")}
        else {None}
    }
    pub open spec fn preserved<V>(s:Source<V>,b:Body<V>)->bool {
        let a=s.archive;
        let closed=match fields::field(s.reply@,"state") {Atom::Integer(n)=>Some(n==1),_=>None};
        let selected=match fields::field(s.reply@,"up_selection") {Atom::Flag(v)=>Some(v),_=>None};
        &&& b.human_type2==1002 && b.web_os==1 && b.creation_statement.id==1
        &&& b.subtitle==captions(s) && b.dolby==copy_of(a,"is_dolby")
        &&& b.up_close_reply==setting(copy_of(a,"up_close_reply"),closed)
        &&& b.up_selection_reply==setting(copy_of(a,"up_selection_reply"),selected)
        &&& b.aid==copy_of(a,"aid") && b.tid==copy_of(a,"tid") && b.copyright==copy_of(a,"copyright")
        &&& b.source==copy_of(a,"source") && b.desc==copy_of(a,"desc") && b.desc_v2==copy_of(a,"desc_v2")
        &&& b.desc_format_id==copy_of(a,"desc_format_id") && b.open_subtitle==copy_of(a,"open_subtitle")
        &&& b.interactive==copy_of(a,"interactive") && b.act_reserve_create==copy_of(a,"act_reserve_create")
        &&& b.recreate==copy_of(a,"recreate") && b.dynamic==copy_of(a,"dynamic") && b.tag==copy_of(a,"tag")
        &&& b.is_only_self==copy_of(a,"is_only_self") && b.no_reprint==copy_of(a,"no_reprint")
        &&& b.open_elec==copy_of(a,"open_elec") && b.lossless_music==copy_of(a,"lossless_music")
        &&& b.is_space_hidden==copy_of(a,"is_space_hidden")
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==setting(saved,fallback)))]
fn prefer<'a, V>(saved: Option<&'a V>, fallback: Option<bool>) -> Option<Setting<'a, V>> {
    if let Some(v) = saved {
        return Some(Setting::Saved(v));
    }
    Some(Setting::Flag(fallback?))
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    preserved(*s,r),r.title==title,r.cover==cover))]
fn payload<'a, V>(s: &Source<'a, V>, title: &'a str, cover: Option<&'a V>) -> Body<'a, V> {
    let a = &s.archive;
    let closed = match fields::read(&s.reply, "state") {
        Atom::Integer(n) => Some(n == 1),
        _ => None,
    };
    let selected = match fields::read(&s.reply, "up_selection") {
        Atom::Flag(v) => Some(v),
        _ => None,
    };
    let subtitle = if matches!(fields::read(&a.fields, "subtitle"), Atom::Object { .. }) {
        a.get("subtitle")
    } else if matches!(
        fields::read(&s.detail.fields, "subtitle"),
        Atom::Object { .. }
    ) {
        s.detail.get("subtitle")
    } else {
        None
    };
    Body {
        title,
        cover,
        subtitle,
        human_type2: 1002,
        web_os: 1,
        creation_statement: Declaration { id: 1 },
        dolby: a.get("is_dolby"),
        up_close_reply: prefer(a.get("up_close_reply"), closed),
        up_selection_reply: prefer(a.get("up_selection_reply"), selected),
        aid: a.get("aid"),
        tid: a.get("tid"),
        copyright: a.get("copyright"),
        source: a.get("source"),
        desc: a.get("desc"),
        desc_v2: a.get("desc_v2"),
        desc_format_id: a.get("desc_format_id"),
        open_subtitle: a.get("open_subtitle"),
        interactive: a.get("interactive"),
        act_reserve_create: a.get("act_reserve_create"),
        recreate: a.get("recreate"),
        dynamic: a.get("dynamic"),
        tag: a.get("tag"),
        is_only_self: a.get("is_only_self"),
        no_reprint: a.get("no_reprint"),
        open_elec: a.get("open_elec"),
        lossless_music: a.get("lossless_music"),
        is_space_hidden: a.get("is_space_hidden"),
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn accepts<V>(s:Source<V>,a:Args,t:Screened,r:Review)->bool {
        &&& valid(a) && a.task.is_some() && chosen(a,s.original_title,Some(t.text))
        &&& !t.blank && !blocked(t) && !(s.part.is_some() && blocked(s.part.unwrap()))
        &&& fields::permission(fields::field(s.detail.fields@,"replace_check"))
        &&& boundary::compliant(fields::metadata(s.archive.fields@,s.detail.fields@,s.tags))
        &&& if a.video_only {a.title.is_none() && s.has_cover && copy_of(s.archive,"cover").is_some()}
            else {r==Review::Pair}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_ok()==accepts(*s,*args,title,review),
    r.is_ok() ==> ({
        let (b,action)=r.unwrap();
        &&& preserved(*s,b) && b.title==title.text
        &&& (action==CoverAction::Keep)==args.video_only
        &&& (action==CoverAction::Upload)==!args.video_only
        &&& b.cover.is_some()==args.video_only
        &&& args.video_only ==> s.original_title.is_some() && b.title@==s.original_title.unwrap()@ &&
                                b.cover==copy_of(s.archive,"cover")
        &&& review==Review::VideoOnly ==> action==CoverAction::Keep && args.title.is_none()
    }),
    blocked(title) || (s.part.is_some() && blocked(s.part.unwrap())) ||
        args.video_only && args.title.is_some() ==> r.is_err()))]
pub fn prepare<'a, V>(
    s: &Source<'a, V>,
    args: &Args,
    title: Screened<'a>,
    review: Review,
) -> Result<(Body<'a, V>, CoverAction), &'static str> {
    if args.check().is_err() || args.task.is_none() {
        return Err("换片参数不符");
    }
    let Some(expected) = args.selected(s.original_title) else {
        return Err("无标题");
    };
    if expected != title.text {
        return Err("换片标题与复核标题不符");
    }
    if title.forbidden() || matches!(&s.part,Some(part) if part.forbidden()) {
        return Err("标题禁止出现 K-pop 人名，请改用内容或情境描述");
    }
    if !fields::eligible(&s.archive.fields, &s.detail.fields, s.tags, !title.blank) {
        return Err("仅支持已公开、允许换片的单 P 自制娱乐 AI 剪辑");
    }
    let action = editing::replacement_cover(
        args.video_only,
        args.title.is_some(),
        s.has_cover,
        matches!(review, Review::Pair),
        matches!(review, Review::VideoOnly),
    );
    let cover = match action {
        CoverAction::Keep => {
            let Some(original) = s.archive.get("cover") else {
                return Err("缺少原封面");
            };
            Some(original)
        }
        CoverAction::Upload => None,
        CoverAction::Reject => {
            return Err("换片权限不符。仅换视频须保留原封面和标题，并使用 --video-only");
        }
    };
    Ok((payload(s, title.text, cover), action))
}

#[cfg(verus_keep_ghost)]
verus! {
    // A fresh CLI invocation and a compliant record. No hypotheses on the
    // object identities, mode, review, permission or number of parts.
    #[verifier::rlimit(36)]
    fn reachable<V>(bv:String,task:String,video_only:bool,review:Review,permitted:bool,
        count:usize,cover:&V,format:&V)->(ok:bool)
        ensures ok==(permitted && count==1 && (video_only || review==Review::Pair))
    {
        let args=Args{bv,task:Some(task),video_only,title:None,sync_episode:None,confirm:None}.checked().unwrap();
        let key:&[u8]=&[112u8];
        let mut a=Vec::new();
        a.push(("state",Atom::Integer(0)));
        a.push(("tid",Atom::Integer(137)));
        a.push(("human_type2",Atom::Object{id:Some(1002),permit:false}));
        a.push(("copyright",Atom::Integer(1)));
        a.push(("is_only_self",Atom::Integer(0)));
        a.push(("creation_statement",Atom::Object{id:Some(1),permit:false}));
        a.push(("cover",Atom::Text(key)));
        a.push(("desc_format_id",Atom::Integer(9)));
        let mut values=Vec::new();
        values.push(("cover",cover));
        values.push(("desc_format_id",format));
        let mut d=Vec::new();
        d.push(("replace_check",Atom::Object{id:None,permit:permitted}));
        d.push(("videos",Atom::List(count)));
        let mut reply=Vec::new();
        reply.push(("state",Atom::Integer(1)));
        reply.push(("up_selection",Atom::Flag(true)));
        let tags=Some("AI剪辑");
        let s=Source{archive:Object{fields:a,values},detail:Object{fields:d,values:Vec::new()},
            reply,tags,original_title:Some("p"),has_cover:true,part:None};
        let name=args.selected(s.original_title).unwrap();
        let title=Screened{text:name,blank:false,compact:Vec::new(),words:Vec::new(),
            compact_aliases:&[],word_aliases:&[]};
        let result=prepare(&s,&args,title,review);
        proof{
            reveal_strlit("state");reveal_strlit("tid");reveal_strlit("human_type2");
            reveal_strlit("copyright");reveal_strlit("is_only_self");reveal_strlit("creation_statement");
            reveal_strlit("cover");reveal_strlit("desc_format_id");reveal_strlit("replace_check");
            reveal_strlit("videos");reveal_strlit("up_selection");reveal_strlit("up_close_reply");
            reveal_strlit("up_selection_reply");
            reveal_with_fuel(fields::get,10);
            reveal_with_fuel(value,4);
            reveal_strlit("AI剪辑");
            assert(fields::progress(seq!['A','I','剪','辑'],4)==(false,4int)) by(compute);
            assert("AI剪辑"@ =~= seq!['A','I','剪','辑']);
            assert(copy_of(s.archive,"cover")==Some(cover));
            assert(copy_of(s.archive,"desc_format_id")==Some(format));
            assert(boundary::compliant(fields::metadata(s.archive.fields@,s.detail.fields@,s.tags))==(count==1));
            if result.is_ok(){
                let b=result.unwrap().0;
                assert(b.desc_format_id==Some(format));
                assert(b.up_close_reply==Some(Setting::Flag(true)));
                assert(b.up_selection_reply==Some(Setting::Flag(true)));
                assert(b.cover==(if video_only {Some(cover)} else {None}));
            }
        }
        result.is_ok()
    }
}
