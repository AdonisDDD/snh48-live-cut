//! Project the decoded ffprobe document into the same layout for preview,
//! calibration and encoding. Album art is never a camera stream.
#[cfg(verus_keep_ghost)]
use super::tree::{at, field, items, natural, string, unsigned};
use super::{Rate, clock, tree::Node};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug)]
pub struct Layout {
    pub rate: Rate,
    pub video: Option<[u32; 4]>,
    pub wide: bool,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn camera(x:Node)->bool {
        let k=string(field(x,"codec_type"));
        &&& k.is_some() && k.unwrap()@==seq![b'v',b'i',b'd',b'e',b'o']
        &&& unsigned(field(field(x,"disposition"),"attached_pic"))!=1
    }
    pub open spec fn first(s:Seq<Node>,i:int)->bool{
        &&& 0<=i<s.len() && camera(s[i])
        &&& forall |j:int| 0<=j<i ==> !camera(#[trigger] s[j])
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==camera(*x)))]
fn camera_stream(x: &Node) -> bool {
    let Some(kind) = x.key("codec_type").text() else {
        return false;
    };
    // Verus can inspect the explicit ASCII bytes of "video".
    let video = [118u8, 105, 100, 101, 111];
    super::editing::same_bytes(kind, &video)
        && x.key("disposition").key("attached_pic").uint() != Some(1)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(exists |i:int| 0<=i<s.len() && camera(#[trigger] s[i])),
    r.is_some() ==> first(s@, r.unwrap() as int),
    forall |i:int| #[trigger] first(s@,i) ==> r.is_some() && r.unwrap()==i))]
pub fn video(s: &[Node]) -> Option<usize> {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        forall |j:int| 0<=j<i ==> !camera(#[trigger] s[j]),decreases s.len()-i))]
    while i < s.len() {
        if camera_stream(&s[i]) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall |j:int| #[trigger] first(s@,j) implies j==i by {
                    if i<j {assert(!camera(s[i as int]));}
                }
            }
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn angle(x:Node)->Option<i64>{
        if let Node::Num(t)=x {
            let neg=t.len()>0 && t[0]==45;
            let digits=if neg{t@.skip(1)}else{t@};
            let n=natural(digits,digits.len());
            let v=if neg{-n}else{n};
            if digits.len()>0 && n>=0 && i64::MIN<=v<=i64::MAX {Some(v as i64)}else{None}
        } else {None}
    }
    pub open spec fn scan(s:Seq<Node>,n:nat)->Option<Option<i64>> decreases n {
        if n==0 {Some(None)} else {
            let prev=scan(s,(n-1) as nat);
            let x=field(s[n-1],"rotation");
            if x is Absent {prev}
            else if prev==Some(None) && angle(x).is_some() {Some(angle(x))}
            else {None}
        }
    }
    pub open spec fn turn(s:Seq<Node>)->Option<i64>{
        match scan(s,s.len()){Some(None)=>Some(0i64),Some(v)=>v,None=>None}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==angle(*x)))]
fn rotation(x: &Node) -> Option<i64> {
    let raw = x.number()?;
    let negative = !raw.is_empty() && raw[0] == b'-';
    let digits = if negative { raw.split_at(1).1 } else { raw };
    let magnitude = Node::<&[u8]>::Num(digits).uint()? as i128;
    let value = if negative { -magnitude } else { magnitude };
    if value < i64::MIN as i128 || value > i64::MAX as i128 {
        return None;
    }
    Some(value as i64)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_ok()==turn(s@).is_some(),
    r.is_ok() ==> Some(r.unwrap())==turn(s@)))]
fn rotations(s: &[Node]) -> Result<i64, &'static str> {
    let mut seen = None;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        scan(s@,i as nat)==Some(seen),decreases s.len()-i))]
    while i < s.len() {
        let value = s[i].key("rotation");
        if !matches!(value, Node::Absent) {
            if seen.is_some() {
                #[cfg(verus_keep_ghost)]
                proof! {failed(s@,(i+1) as nat,s@.len());}
                return Err("画面旋转信息冲突");
            }
            seen = rotation(value);
            if seen.is_none() {
                #[cfg(verus_keep_ghost)]
                proof! {failed(s@,(i+1) as nat,s@.len());}
                return Err("旋转角度无效");
            }
        }
        i += 1;
    }
    Ok(seen.unwrap_or(0))
}
#[cfg(verus_keep_ghost)]
verus! {
    proof fn failed(s:Seq<Node>,k:nat,n:nat)
        requires k<=n<=s.len(),scan(s,k).is_none()
        ensures scan(s,n).is_none()
        decreases n-k
    {
        if k<n {failed(s,k,(n-1) as nat);}
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn coord(x:Node,i:int)->int{unsigned(at(x,i))}
    pub open spec fn rectangle(x:Node)->Option<Option<[u32;4]>>{
        if x is Null {Some(None)}
        else if items(x).len()==4 &&
            0<=coord(x,0)<=u32::MAX && 0<=coord(x,1)<=u32::MAX &&
            0<=coord(x,2)<=u32::MAX && 0<=coord(x,3)<=u32::MAX {
            Some(Some([coord(x,0) as u32,coord(x,1) as u32,coord(x,2) as u32,coord(x,3) as u32]))
        } else {None}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<=unsigned(*x)<=u32::MAX),r.is_some() ==> r.unwrap()==unsigned(*x)))]
fn coordinate(x: &Node) -> Option<u32> {
    let n = x.uint()?;
    if n > u32::MAX as u64 {
        None
    } else {
        Some(n as u32)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==rectangle(*x)))]
fn region(x: &Node) -> Option<Option<[u32; 4]>> {
    if matches!(x, Node::Null) {
        return Some(None);
    }
    if x.rows().len() != 4 {
        return None;
    }
    Some(Some([
        coordinate(x.slot(0))?,
        coordinate(x.slot(1))?,
        coordinate(x.slot(2))?,
        coordinate(x.slot(3))?,
    ]))
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn selected(v:Node,x:Node)->Option<Layout>{
        let w=unsigned(field(v,"width"));
        let h=unsigned(field(v,"height"));
        let r=turn(items(field(v,"side_data_list")));
        let avg=clock::parsed(string(field(v,"avg_frame_rate")));
        let fps=if avg.is_some(){avg}else{clock::parsed(string(field(v,"r_frame_rate")))};
        let wide=if r.unwrap()%180==0 {w>=h} else {h>=w};
        let rect=rectangle(x);
        let area=if rect.unwrap().is_some(){rect.unwrap().unwrap()}
                 else if wide {[0u32,0,1920,900]}else{[0u32,0,608,1080]};
        if w>0 && h>0 && r.is_some() && r.unwrap()%90==0 && fps.is_some() &&
            rect.is_some() && clock::fits(area) {
            Some(Layout{rate:fps.unwrap(),video:Some(area),wide})
        } else {None}
    }
    pub open spec fn sound()->Layout{Layout{rate:Rate(20,1),video:None,wide:false}}
    pub open spec fn streams<'a>(doc:Node<'a>)->Seq<Node<'a>>{items(field(doc,"streams"))}
    pub open spec fn layout(doc:Node,radio:bool,x:Node,l:Layout)->bool{
        if radio {l==sound()} else {
            let s=streams(doc);
            exists |i:int| #[trigger] first(s,i) && selected(s[i],x)==Some(l)
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_ok()==selected(*v,*rect).is_some(),
    r.is_ok() ==> selected(*v,*rect)==Some(r.unwrap())))]
fn from_stream(v: &Node, rect: &Node) -> Result<Layout, &'static str> {
    let Some(w) = v.key("width").uint() else {
        return Err("没有画面宽度");
    };
    let Some(h) = v.key("height").uint() else {
        return Err("没有画面高度");
    };
    let rotation = rotations(v.key("side_data_list").rows())?;
    let Some(area) = region(rect) else {
        return Err("video_rect 需为四个非负偶数");
    };
    let Some((wide, rate, video)) = clock::layout(
        w,
        h,
        rotation,
        v.key("avg_frame_rate").text(),
        v.key("r_frame_rate").text(),
        area,
    ) else {
        return Err("请核对画面尺寸、旋转角度和帧率，人物区域须在画布内且坐标、尺寸均为偶数");
    };
    Ok(Layout {
        wide,
        rate,
        video: Some(video),
    })
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_ok() ==> layout(*doc,radio,*rect,r.unwrap()),
    forall |l:Layout| #[trigger] layout(*doc,radio,*rect,l) ==> r.is_ok() && r.unwrap()==l,
    radio ==> r.is_ok() && r.unwrap()==sound()))]
pub fn read(doc: &Node, radio: bool, rect: &Node) -> Result<Layout, &'static str> {
    if radio {
        return Ok(Layout {
            rate: Rate(20, 1),
            video: None,
            wide: false,
        });
    }
    let Node::Array(s) = doc.key("streams") else {
        return Err("缺少媒体流");
    };
    let Some(i) = video(s) else {
        return Err("直播缺少视频流");
    };
    let out = from_stream(&s[i], rect);
    #[cfg(verus_keep_ghost)]
    proof! {
        if out.is_ok() {assert(first(streams(*doc),i as int));}
        assert forall |l:Layout| #[trigger] layout(*doc,radio,*rect,l) implies out.is_ok() && out.unwrap()==l by {
            let j=choose |j:int| #[trigger] first(s@,j) && selected(s@[j],*rect)==Some(l);
            assert(j==i);
        }
    }
    out
}

#[cfg(verus_keep_ghost)]
verus! {
    // A real stream after a cover. Exercise the joined path with arbitrary
    // JSON rectangles, both orientations, and an independently invalid avg FPS.
    #[verifier::rlimit(32)]
    fn camera_after_cover(rotated:bool,fallback:bool,rect:&Node)
    {
        use Node::*;
        let kind:&[u8]=&[118u8,105,100,101,111];
        let mut disposition=Vec::new();
        disposition.push(("attached_pic",Num(&[49u8])));
        let mut cover=Vec::new();
        cover.push(("codec_type",Text(kind)));
        cover.push(("disposition",Object(disposition)));
        let mut side=Vec::new();
        let angle:&[u8]=if rotated {&[45u8,57,48]}else{&[48u8]};
        side.push(("rotation",Num(angle)));
        let mut sides=Vec::new();
        sides.push(Object(side));
        let avg:&[u8]=if fallback {&[48u8,47,48]}else{&[51u8,48,48,48,48,47,49,48,48,49]};
        let backup:&[u8]=&[50u8,53,47,49];
        let mut stream=Vec::new();
        stream.push(("codec_type",Text(kind)));
        stream.push(("width",Num(&[49u8,57,50,48])));
        stream.push(("height",Num(&[49u8,48,56,48])));
        stream.push(("side_data_list",Array(sides)));
        stream.push(("avg_frame_rate",Text(avg)));
        stream.push(("r_frame_rate",Text(backup)));
        let mut entries=Vec::new();
        entries.push(Object(cover));
        entries.push(Object(stream));
        let mut doc=Vec::new();
        doc.push(("streams",Array(entries)));
        let data=Object(doc);
        let out=read(&data,false,rect);
        proof {
            reveal_strlit("streams");reveal_strlit("width");reveal_strlit("height");
            reveal_strlit("codec_type");reveal_strlit("disposition");reveal_strlit("attached_pic");
            reveal_strlit("side_data_list");reveal_strlit("rotation");
            reveal_strlit("avg_frame_rate");reveal_strlit("r_frame_rate");
            reveal_with_fuel(super::tree::find,8);
            reveal_with_fuel(super::tree::natural,6);
            let s=streams(data);
            assert(s.len()==2 && !camera(s[0]) && camera(s[1]));
            assert(first(s,1));
            assert(clock::spelling(seq![51u8,48,48,48,48,47,49,48,48,49])==Some(Rate(30000,1001))) by(compute);
            assert(clock::spelling(seq![48u8,47,48])==None) by(compute);
            assert(clock::spelling(seq![50u8,53,47,49])==Some(Rate(25,1))) by(compute);
            assert(backup@ =~= seq![50u8,53,47,49]);
            if fallback {assert(avg@ =~= seq![48u8,47,48]);}
            else {assert(avg@ =~= seq![51u8,48,48,48,48,47,49,48,48,49]);}
            let rate=if fallback {Rate(25,1)}else{Rate(30000,1001)};
            let area=rectangle(*rect);
            let default=if rotated {[0u32,0,608,1080]}else{[0u32,0,1920,900]};
            let wanted=if area.unwrap().is_some(){area.unwrap().unwrap()}else{default};
            let expected=Layout{rate,wide:!rotated,video:Some(wanted)};
            reveal_with_fuel(scan,3);
            assert(turn(items(field(s[1],"side_data_list")))==Some(if rotated{-90i64}else{0i64}));
            if area.is_some() && clock::fits(wanted) {
                assert(selected(s[1],*rect)==Some(expected));
                assert(layout(data,false,*rect,expected));
                assert(out.is_ok() && out.unwrap()==expected);
            } else {
                assert(out.is_err()) by {
                    if out.is_ok(){
                        let j=choose |j:int| #[trigger] first(s,j) && selected(s[j],*rect)==Some(out.unwrap());
                        assert(j==0 || j==1);
                    }
                }
            }
        }
    }
}
