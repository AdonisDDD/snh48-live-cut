//! Native review is an observation. Times here are original or piece-relative
//! nanoseconds, never frame counts. No publication state enters these decisions.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
pub type Span = (i64, i64);

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_ok()==(radio || stream.is_some()),
    r.is_ok() ==> r.unwrap()==(if radio {None} else {stream})))]
pub fn camera(radio: bool, stream: Option<usize>) -> Result<Option<usize>, &'static str> {
    if radio {
        Ok(None)
    } else if stream.is_some() {
        Ok(stream)
    } else {
        Err("视频缺少画面")
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(if frames==0 {text@.len()==0} else {video && detailed})))]
pub fn picture(video: bool, frames: usize, text: &str, detailed: bool) -> bool {
    if frames == 0 {
        text.is_empty()
    } else {
        video && detailed
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==
    ((mode@=="radio"@ && kind@=="电台"@) || (mode@=="live"@ && kind@=="视频"@))))]
pub fn matches_recording(mode: &str, kind: &str) -> bool {
    (mode == "radio" && kind == "电台") || (mode == "live" && kind == "视频")
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == if video { (1u32,480u32) } else { (0u32,0u32) }))]
pub fn sampling(video: bool) -> (u32, u32) {
    if video { (1, 480) } else { (0, 0) }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.0@ == "frames"@, r.1@ == "audio"@,
    r.2.is_some() == (cursor@.len() > 0),
    r.2.is_some() ==> r.2.unwrap()@ == cursor@))]
pub fn video_options(cursor: &str) -> (&'static str, &'static str, Option<&str>) {
    let page = if cursor.is_empty() {
        None
    } else {
        Some(cursor)
    };
    ("frames", "audio", page)
}

// Preview sampling is independent of the evidence cadence of a full watch.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == if detail { (12u32,1080u32) } else { (4u32,720u32) }))]
pub fn review_sampling(detail: bool) -> (u32, u32) {
    if detail { (12, 1080) } else { (4, 720) }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==if radio{"电台"@}else{"视频"@}))]
pub fn recording_kind(radio: bool) -> &'static str {
    if radio { "电台" } else { "视频" }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r==Some(true))==(kind@=="电台"@), (r==Some(false))==(kind@=="视频"@)))]
pub fn radio(kind: &str) -> Option<bool> {
    if kind == recording_kind(true) {
        Some(true)
    } else if kind == recording_kind(false) {
        Some(false)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (before@ == after@ && current@.len()>0 &&
        match saved { Some(s) => s@ == current@, None => !manual && tagged } )))]
pub fn source_ready(
    saved: Option<&[u8]>,
    current: &[u8],
    before: &[u8],
    after: &[u8],
    manual: bool,
    tagged: bool,
) -> bool {
    !current.is_empty()
        && super::editing::same_bytes(before, after)
        && match saved {
            Some(s) => super::editing::same_bytes(s, current),
            None => !manual && tagged,
        }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r == (!blocked && verified)))]
pub fn expose(blocked: bool, verified: bool) -> bool {
    !blocked && verified
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r == (sealed || recorded@ == current@)))]
pub fn current_rules(recorded: &[u8], current: &[u8], sealed: bool) -> bool {
    sealed || super::editing::same_bytes(recorded, current)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_none() == (found && !owned),
    (r==Some(true)) == (found && owned && eligible),
    (r==Some(false)) == (!found || owned && !eligible)))]
pub fn recover_review(found: bool, owned: bool, eligible: bool) -> Option<bool> {
    if found && !owned {
        None
    } else {
        Some(found && eligible)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.0 == historical, r.1 == (historical && !closed && valid)))]
pub fn export_review(historical: bool, closed: bool, valid: bool) -> (bool, bool) {
    (historical, historical && !closed && valid)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (pending==Some(true) || unfinished),
    pending.is_none() ==> r==unfinished))]
pub fn hold_inputs(pending: Option<bool>, unfinished: bool) -> bool {
    matches!(pending, Some(true)) || unfinished
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (committed && !active && !reusable && !shared && !blocked)))]
pub fn retire_piece(
    committed: bool,
    active: bool,
    reusable: bool,
    shared: bool,
    blocked: bool,
) -> bool {
    committed && !active && !reusable && !shared && !blocked
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (prior@.len()>0 && prior@==supplied@ && !protected && edits_current && !shared && owned && unchanged)))]
pub fn release_input(
    prior: &[u8],
    supplied: &[u8],
    protected: bool,
    edits_current: bool,
    shared: bool,
    owned: bool,
    unchanged: bool,
) -> bool {
    !prior.is_empty()
        && super::editing::same_bytes(prior, supplied)
        && !protected
        && edits_current
        && !shared
        && owned
        && unchanged
}

#[cfg(verus_keep_ghost)]
verus! {
    fn recovery_protects_inputs(pending:Option<bool>,unfinished:bool,job:&super::Retention,
        settled:bool,owned:bool,shared:bool,unchanged:bool,apply:bool,other:bool,
        prior:&[u8],provided:&[u8],current:bool) {
        let held=hold_inputs(pending,unfinished);
        let batch=super::removable(job,settled,owned,shared || held || other,unchanged,apply);
        let separate=release_input(prior,provided,held || other,current,shared,owned,unchanged);
        assert(pending==Some(true) || unfinished ==> !batch && !separate);
        assert(batch || separate ==> !held && pending!=Some(true) && !unfinished);
    }
    fn legacy_source(kind:&str,manual:bool,tagged:bool,same:bool,tracks:bool,
        current:&[u8],before:&[u8],after:&[u8]){
        let Some(audio)=radio(kind) else {return;};
        let inspected=super::media_owner(false,tagged,same) && tracks;
        if source_ready(None,current,before,after,manual,inspected) {
            let label=recording_kind(audio);
            assert(label@==kind@ && !manual && same && tracks && before@==after@ && current@.len()>0);
        }
    }
    fn old_output(found:bool,known:bool,same_job:bool,same_files:bool,complete:bool,
        linked:bool,rules:&[u8],today:&[u8],historical:bool){
        let owned=super::recover_output(known,same_job,same_files,complete);
        let eligible=linked && current_rules(rules,today,false);
        let next=recover_review(found,owned,eligible);
        if let Some(review)=next {
            let stage=if review {super::Phase::Review} else {super::Phase::Ready};
            let movable=super::transition(super::Phase::Rendering,stage,false,false,false);
            assert(movable);
            assert(review ==> found && known && same_job && same_files && complete && linked && rules@==today@);
            assert(!linked || rules@!=today@ ==> !review);
            let status=export_review(historical,false,eligible);
            assert(status.0==historical && (!eligible ==> !status.1));
        } else {
            assert(found && (!known || !same_job || !same_files || !complete));
        }
    }
    fn renamed_cut(a:&[Span],b:&[Span],digest:&[u8],prior:&[u8],event:bool)
        requires ordered(a@,i64::MAX),ordered(b@,i64::MAX),digest@==prior@,
            forall|t:int| 0<=t<i64::MAX ==> (#[trigger] hit(a@,t)==#[trigger] hit(b@,t))
    {
        let eq=same_coverage(a,b);
        assert(eq==Some(true));
        let blocked=duplicate(prior,digest,false,event,eq.unwrap());
        assert(blocked);
    }
}
use super::sql::{
    Plan,
    Value::{Int, Text},
};

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.sql@=="SELECT source_path,kind,started_at,digest,revision FROM recordings LEFT JOIN source_revisions USING(member_id,live_id) WHERE member_id=?1 AND live_id=?2 AND status='downloaded'"@,
    r.args@==seq![Int(member),Text(live)]))]
pub fn original(member: i64, live: &str) -> Plan<'_> {
    Plan {
        sql: "SELECT source_path,kind,started_at,digest,revision FROM recordings LEFT JOIN source_revisions USING(member_id,live_id) WHERE member_id=?1 AND live_id=?2 AND status='downloaded'",
        args: vec![Int(member), Text(live)],
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Write<'a> {
    pub member: i64,
    pub live: &'a str,
    pub key: &'a str,
    pub revision: i64,
    pub generation: i64,
    pub input: &'a str,
    pub body: &'a str,
    pub stamp: &'a str,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct BookWrite<'a> {
    pub member: i64,
    pub live: &'a str,
    pub key: &'a str,
    pub previous: i64,
    pub evidence: &'a str,
    pub body: &'a str,
    pub stamp: &'a str,
    pub created: i64,
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(w.member>0 && 0<=w.previous<i64::MAX && w.live@.len()>0 && w.key@.len()>0 &&
        w.evidence@.len()>0 && w.body@.len()>0 && w.stamp@.len()>0 && w.created>0),
    r.is_some() ==> r.unwrap().0==w.previous+1 &&
        r.unwrap().1.sql@=="INSERT INTO watch_books(member_id,live_id,source_key,version,evidence,body,body_hash,created) VALUES(?,?,?,?,?,?,?,?)"@ &&
        r.unwrap().1.args@==seq![Int(w.member),Text(w.live),Text(w.key),Int(r.unwrap().0),Text(w.evidence),
            Text(w.body),Text(w.stamp),Int(w.created)]))]
pub fn save_book(w: BookWrite<'_>) -> Option<(i64, Plan<'_>)> {
    if w.member <= 0
        || w.previous < 0
        || w.previous == i64::MAX
        || w.live.is_empty()
        || w.key.is_empty()
        || w.evidence.is_empty()
        || w.body.is_empty()
        || w.stamp.is_empty()
        || w.created <= 0
    {
        return None;
    }
    let version = w.previous + 1;
    Some((
        version,
        Plan {
            sql: "INSERT INTO watch_books(member_id,live_id,source_key,version,evidence,body,body_hash,created) VALUES(?,?,?,?,?,?,?,?)",
            args: vec![
                Int(w.member),
                Text(w.live),
                Text(w.key),
                Int(version),
                Text(w.evidence),
                Text(w.body),
                Text(w.stamp),
                Int(w.created),
            ],
        },
    ))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.sql@=="INSERT INTO watch_uses(clip_id,source_key,version,event_id,cut_key,book_hash) VALUES(?,?,?,?,?,?) ON CONFLICT(clip_id) DO UPDATE SET source_key=excluded.source_key,version=excluded.version,event_id=excluded.event_id,cut_key=excluded.cut_key,book_hash=excluded.book_hash WHERE EXISTS(SELECT 1 FROM candidates c WHERE c.clip_id=excluded.clip_id AND c.state='waiting')"@,
    r.args@==seq![Text(clip),Text(key),Int(version),Int(event),Text(cuts),Text(book)]))]
pub fn bind<'a>(
    clip: &'a str,
    key: &'a str,
    version: i64,
    event: i64,
    cuts: &'a str,
    book: &'a str,
) -> Plan<'a> {
    Plan {
        sql: "INSERT INTO watch_uses(clip_id,source_key,version,event_id,cut_key,book_hash) VALUES(?,?,?,?,?,?) ON CONFLICT(clip_id) DO UPDATE SET source_key=excluded.source_key,version=excluded.version,event_id=excluded.event_id,cut_key=excluded.cut_key,book_hash=excluded.book_hash WHERE EXISTS(SELECT 1 FROM candidates c WHERE c.clip_id=excluded.clip_id AND c.state='waiting')",
        args: vec![
            Text(clip),
            Text(key),
            Int(version),
            Int(event),
            Text(cuts),
            Text(book),
        ],
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<=w.generation<i64::MAX && w.member>0 && w.revision>0 && w.live@.len()>0 &&
        w.key@.len()>0 && w.body@.len()>0 && w.stamp@.len()>0),
    r.is_some() ==> r.unwrap().0==w.generation+1 &&
        r.unwrap().1.sql@=="INSERT INTO watch_tasks SELECT ?1,?2,?3,?4,?5,?6,?7,?8 WHERE ?9=0 OR EXISTS(SELECT 1 FROM watch_tasks WHERE member_id=?1 AND live_id=?2 AND source_key=?3) ON CONFLICT(member_id,live_id,source_key) DO UPDATE SET generation=?5,last_input=?6,state=?7,state_hash=?8 WHERE watch_tasks.generation=?9 AND watch_tasks.revision=?4"@ &&
        r.unwrap().1.args@==seq![Int(w.member),Text(w.live),Text(w.key),Int(w.revision),Int(r.unwrap().0),Text(w.input),Text(w.body),Text(w.stamp),Int(w.generation)]))]
pub fn checkpoint(w: Write<'_>) -> Option<(i64, Plan<'_>)> {
    let next = advance(w.generation, w.generation, b"", b"")?;
    if w.member <= 0
        || w.revision <= 0
        || w.live.is_empty()
        || w.key.is_empty()
        || w.body.is_empty()
        || w.stamp.is_empty()
    {
        return None;
    }
    Some((
        next,
        Plan {
            sql: "INSERT INTO watch_tasks SELECT ?1,?2,?3,?4,?5,?6,?7,?8 WHERE ?9=0 OR EXISTS(SELECT 1 FROM watch_tasks WHERE member_id=?1 AND live_id=?2 AND source_key=?3) ON CONFLICT(member_id,live_id,source_key) DO UPDATE SET generation=?5,last_input=?6,state=?7,state_hash=?8 WHERE watch_tasks.generation=?9 AND watch_tasks.revision=?4",
            args: vec![
                Int(w.member),
                Text(w.live),
                Text(w.key),
                Int(w.revision),
                Int(next),
                Text(w.input),
                Text(w.body),
                Text(w.stamp),
                Int(w.generation),
            ],
        },
    ))
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(d>0 && 0<actual && -1000000<=actual-d<=1000000 && audio && dimensions && valid_ref)))]
pub fn metadata(d: i64, actual: i64, audio: bool, dimensions: bool, valid_ref: bool) -> bool {
    let delta = actual as i128 - d as i128;
    d > 0
        && actual > 0
        && (-1_000_000..=1_000_000).contains(&delta)
        && audio
        && dimensions
        && valid_ref
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(0<=span.0<=edge<span.1<=end)))]
pub fn advances(span: Span, edge: i64, end: i64) -> bool {
    0 <= span.0 && span.0 <= edge && edge < span.1 && span.1 <= end
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==inside(span,d),
    r.is_some() ==> inside(r.unwrap(),d) && 0<=r.unwrap().0<=span.0 && span.1<=r.unwrap().1<=d &&
        (r.unwrap().0==0 || r.unwrap().0==span.0-10000000000) &&
        (r.unwrap().1==d || r.unwrap().1==span.1+10000000000)))]
pub fn context(span: Span, d: i64) -> Option<Span> {
    if span.0 < 0 || span.0 >= span.1 || span.1 > d {
        return None;
    }
    Some((
        if span.0 < 10_000_000_000 {
            0
        } else {
            span.0 - 10_000_000_000
        },
        if d - span.1 < 10_000_000_000 {
            d
        } else {
            span.1 + 10_000_000_000
        },
    ))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(source(a) && source(b) && a.member==b.member && a.live==b.live && a.revision<b.revision
        && same_clock && old.is_some() && fresh.is_some() && old.unwrap()@.len()>0
        && old.unwrap()@==fresh.unwrap()@)))]
pub fn reusable(
    a: Source<'_>,
    b: Source<'_>,
    same_clock: bool,
    old: Option<&str>,
    fresh: Option<&str>,
) -> bool {
    let (Some(x), Some(y)) = (old, fresh) else {
        return false;
    };
    a.member > 0
        && a.live > 0
        && a.revision > 0
        && !a.digest.is_empty()
        && !b.digest.is_empty()
        && a.member == b.member
        && a.live == b.live
        && a.revision < b.revision
        && same_clock
        && !x.is_empty()
        && x == y
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(inside(a,d) && inside(b,d) && (exists|t:int|has(a,t) && has(b,t)))))]
pub fn intersects(a: Span, b: Span, d: i64) -> bool {
    let overlap = a.0 >= 0
        && a.0 < a.1
        && a.1 <= d
        && b.0 >= 0
        && b.0 < b.1
        && b.1 <= d
        && a.0 < b.1
        && b.0 < a.1;
    #[cfg(verus_keep_ghost)]
    proof! {
        if overlap{
            let t=if a.0>b.0 {a.0 as int}else{b.0 as int};
            assert(has(a,t) && has(b,t));
        }
    }
    overlap
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(active==false && !blocked && missing==0 && reviewed>0 && end>0)))]
pub fn complete(active: bool, blocked: bool, missing: usize, reviewed: usize, end: i64) -> bool {
    !active && !blocked && missing == 0 && reviewed > 0 && end > 0
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(len>0 && d>0 && 0<=tolerance<=250000000 && -tolerance<=start<=tolerance &&
        d-tolerance<=start+len<=d+tolerance)))]
pub fn track(start: i64, len: i64, d: i64, tolerance: i64) -> bool {
    let delta = start as i128 + len as i128 - d as i128;
    len > 0
        && d > 0
        && (0..=250_000_000).contains(&tolerance)
        && start >= -tolerance
        && start <= tolerance
        && delta >= -(tolerance as i128)
        && delta <= tolerance as i128
}

// Only original video may have a short picture-only suffix. Keep the
// original head/overrun tolerance and reject a large relative loss.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(len>0 && d>0 && -25000000<=start<=25000000 &&
        0<start+len && d-250000000<=start+len<d-25000000 &&
        (d-start-len)*100<=d),
    r.is_some() ==> r.unwrap()==start+len && 0<r.unwrap()<d))]
pub fn short_audio_end(start: i64, len: i64, d: i64) -> Option<i64> {
    let end = start.checked_add(len)?;
    if !track(start, len, d, 250_000_000)
        || !(-25_000_000..=25_000_000).contains(&start)
        || end <= 0
        || d - end <= 25_000_000
        || (d - end) as i128 * 100 > d as i128
    {
        return None;
    }
    Some(end)
}

// Radio is addressed in original seek coordinates. No container end or
// camera timestamp participates in deciding which samples need review.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(origin<=first && len>0 && first-origin+len<=i64::MAX),
    r.is_some() ==> r.unwrap().0==first-origin && r.unwrap().1==first-origin+len &&
        0<=r.unwrap().0<r.unwrap().1))]
pub fn radio_span(origin: i64, first: i64, len: i64) -> Option<Span> {
    if first < origin || len <= 0 {
        return None;
    }
    let start = first.checked_sub(origin)?;
    Some((start, start.checked_add(len)?))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<=bounds.0<=span.0<span.1<=bounds.1),
    r.is_some() ==> r.unwrap().0==span.0-bounds.0 && r.unwrap().1==span.1-bounds.0 &&
        inside(r.unwrap(), (bounds.1-bounds.0) as i64)))]
pub fn relative(bounds: Span, span: Span) -> Option<Span> {
    if bounds.0 < 0 || span.0 < bounds.0 || span.0 >= span.1 || span.1 > bounds.1 {
        return None;
    }
    Some((span.0 - bounds.0, span.1 - bounds.0))
}

// Request the last whole 16 kHz sample too. measured() still caps coverage
// at both the decoded length and the original requested end.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some() ==> 0<len<=r.unwrap()<len+62500 && r.unwrap()%62500==0,
    0<len<=i64::MAX-62499 ==> r.is_some()))]
pub fn listen_length(len: i64) -> Option<i64> {
    if len <= 0 {
        return None;
    }
    let n = len.checked_add(62_499)?;
    Some(n - n % 62_500)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<=ask.0<=edge<ask.1<=end && ask.0+actual>edge && 0<bytes),
    r.is_some() ==> r.unwrap().0==ask.0 && edge<r.unwrap().1<=ask.1 && r.unwrap().1<=ask.0+actual &&
        (r.unwrap().1==ask.1 || r.unwrap().1==ask.0+actual)))]
pub fn measured(ask: Span, edge: i64, end: i64, actual: i64, bytes: u64) -> Option<Span> {
    if ask.0 < 0
        || ask.0 > edge
        || edge >= ask.1
        || ask.1 > end
        || actual <= edge - ask.0
        || bytes == 0
    {
        return None;
    }
    Some((
        ask.0,
        if actual < ask.1 - ask.0 {
            ask.0 + actual
        } else {
            ask.1
        },
    ))
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn inside(x:Span,d:i64)->bool { 0<=x.0<x.1<=d }
    pub open spec fn has(x:Span,t:int)->bool { x.0<=t<x.1 }
    pub open spec fn hit(xs:Seq<Span>,t:int)->bool {
        exists|i:int| 0<=i<xs.len() && (#[trigger] xs[i]).0<=t<xs[i].1
    }
    pub open spec fn ordered(xs:Seq<Span>,d:i64)->bool {
        d>0 && forall|i:int| 0<=i<xs.len() ==> inside(#[trigger] xs[i],d) &&
            (i>0 ==> xs[i-1].0<=xs[i].0)
    }
    pub open spec fn full(xs:Seq<Span>,d:i64)->bool {
        ordered(xs,d) && forall|t:int| 0<=t<d ==> #[trigger] hit(xs,t)
    }
    proof fn empty_iff(xs:Seq<Span>,ys:Seq<Span>,d:i64)
        requires ordered(xs,d),
            forall|j:int| 0<=j<ys.len() ==> inside(#[trigger] ys[j],d),
            forall|t:int| 0<=t<d ==> (#[trigger] hit(ys,t)==!hit(xs,t))
        ensures (ys.len()==0)==full(xs,d)
    {
        if ys.len()>0 {
            let t=ys[0].0 as int;
            assert(inside(ys[0],d));
            assert(0<=t<d && ys[0].0<=t<ys[0].1);
            assert(hit(ys,t));
            assert(!hit(xs,t));
        }else{
            assert forall|t:int| 0<=t<d implies #[trigger] hit(xs,t) by {
                assert(!hit(ys,t));
            }
        }
    }
    proof fn append(xs:Seq<Span>,x:Span)
        ensures forall|t:int| #[trigger] hit(xs.push(x),t)==(hit(xs,t) || x.0<=t<x.1)
    {
        assert forall|t:int| #[trigger] hit(xs.push(x),t)==(hit(xs,t) || x.0<=t<x.1) by {
            let ys=xs.push(x);
            if hit(ys,t) {
                let k=choose|k:int| 0<=k<ys.len() && (#[trigger] ys[k]).0<=t<ys[k].1;
                if k<xs.len(){assert(xs[k]==ys[k]);}
            }
            if hit(xs,t){
                let k=choose|k:int| 0<=k<xs.len() && (#[trigger] xs[k]).0<=t<xs[k].1;
                assert(ys[k]==xs[k]);
            }
            assert(ys[xs.len() as int]==x);
        }
    }
}

// Require ordered observations (overlap is fine). The result includes the
// unobserved tail. Empty input never certifies a nonempty recording.
#[cfg_attr(verus_keep_ghost, verifier::rlimit(120))]
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==ordered(xs@,d),
    r.is_some() ==> (r.unwrap().len()==0)==full(xs@,d),
    r.is_some() ==> (forall|i:int| 0<=i<r.unwrap().len() ==> inside(#[trigger] r.unwrap()[i],d)),
    r.is_some() ==> (forall|t:int| 0<=t<d ==> (#[trigger] hit(r.unwrap()@,t)==!hit(xs@,t))),
    r.is_some() && r.unwrap().len()==0 ==> (forall|t:int| 0<=t<d ==> #[trigger] hit(xs@,t))))]
pub fn gaps(xs: &[Span], d: i64) -> Option<Vec<Span>> {
    if d <= 0 {
        return None;
    }
    let mut out: Vec<Span> = Vec::new();
    let mut end = 0i64;
    let mut last = 0i64;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        0<d,i<=xs.len(),0<=last<=end<=d,
        i==0 ==> last==0, i>0 ==> last==xs[i-1].0,
        forall|j:int| 0<=j<i ==> inside(#[trigger] xs[j],d) && (j>0 ==> xs[j-1].0<=xs[j].0),
        forall|j:int| 0<=j<out.len() ==> inside(#[trigger] out[j],d) && out[j].1<=last,
        forall|t:int| 0<=t<d ==> (#[trigger] hit(xs@.take(i as int),t)==(t<end && !hit(out@,t))),
        decreases xs.len()-i))]
    while i < xs.len() {
        let (a, b) = xs[i];
        if a < last || b <= a || b > d {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            let prev=xs@.take(i as int);
            append(prev,xs[i as int]);
            assert(xs@.take(i+1) =~= prev.push(xs[i as int]));
            assert forall|t:int| last<=t implies !#[trigger] hit(out@,t) by {
                if hit(out@,t){
                    let k=choose|k:int|0<=k<out.len() && (#[trigger] out[k]).0<=t<out[k].1;
                    assert(out[k].1<=last);
                }
            }
        }
        if end < a {
            #[cfg(verus_keep_ghost)]
            proof! {append(out@,(end,a));}
            out.push((end, a));
        }
        if b > end {
            end = b
        }
        last = a;
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(xs@.take(i as int) =~= xs@);}
    if end < d {
        #[cfg(verus_keep_ghost)]
        proof! {append(out@,(end,d));}
        out.push((end, d));
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(ordered(xs@,d));
        empty_iff(xs@,out@,d);
    }
    Some(out)
}

// A cut is contained in another cut iff it misses every gap of the latter.
// No quantization, no dependence on where adjacent ranges were split.
#[cfg_attr(verus_keep_ghost, verus_spec(r=>requires
    forall|k:int| 0<=k<a.len() ==> inside(#[trigger] a[k],i64::MAX),
    forall|k:int| 0<=k<b.len() ==> inside(#[trigger] b[k],i64::MAX),
    ensures r==(forall|t:int| 0<=t<i64::MAX ==> !(#[trigger] hit(a@,t) && hit(b@,t)))))]
fn disjoint(a: &[Span], b: &[Span]) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=a.len(),
        forall|k:int| 0<=k<a.len() ==> inside(#[trigger] a[k],i64::MAX),
        forall|k:int| 0<=k<b.len() ==> inside(#[trigger] b[k],i64::MAX),
        forall|k:int,l:int| 0<=k<i && 0<=l<b.len() ==>
            (#[trigger] a[k]).1<= (#[trigger] b[l]).0 || b[l].1<=a[k].0,
        decreases a.len()-i))]
    while i < a.len() {
        let mut j = 0usize;
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant
            i<a.len(), j<=b.len(),
            forall|k:int| 0<=k<a.len() ==> inside(#[trigger] a[k],i64::MAX),
            forall|k:int| 0<=k<b.len() ==> inside(#[trigger] b[k],i64::MAX),
            forall|k:int,l:int| 0<=k<i && 0<=l<b.len() ==>
                (#[trigger] a[k]).1<= (#[trigger] b[l]).0 || b[l].1<=a[k].0,
            forall|l:int| 0<=l<j ==> a[i as int].1<= (#[trigger] b[l]).0 || b[l].1<=a[i as int].0,
            decreases b.len()-j))]
        while j < b.len() {
            if a[i].0 < b[j].1 && b[j].0 < a[i].1 {
                #[cfg(verus_keep_ghost)]
                proof! {
                    let t=if a[i as int].0>b[j as int].0 {a[i as int].0 as int} else {b[j as int].0 as int};
                    assert(0<=t<i64::MAX && hit(a@,t) && hit(b@,t));
                }
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|t:int| 0<=t<i64::MAX implies !(#[trigger] hit(a@,t) && hit(b@,t)) by {
            if hit(a@,t) && hit(b@,t) {
                let k=choose|k:int| 0<=k<a.len() && (#[trigger] a[k]).0<=t<a[k].1;
                let l=choose|l:int| 0<=l<b.len() && (#[trigger] b[l]).0<=t<b[l].1;
                assert(a[k].1<=b[l].0 || b[l].1<=a[k].0);
            }
        }
    }
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(ordered(a@,i64::MAX) && ordered(b@,i64::MAX)),
    r.is_some() ==> r.unwrap()==(forall|t:int| 0<=t<i64::MAX ==>
        (#[trigger] hit(a@,t)==#[trigger] hit(b@,t)))))]
pub fn same_coverage(a: &[Span], b: &[Span]) -> Option<bool> {
    let x = gaps(a, i64::MAX)?;
    let y = gaps(b, i64::MAX)?;
    Some(disjoint(a, &y) && disjoint(b, &x))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (same_key && same_event || old@==new@ && same_time)))]
pub fn duplicate(
    old: &[u8],
    new: &[u8],
    same_key: bool,
    same_event: bool,
    same_time: bool,
) -> bool {
    same_key && same_event || super::editing::same_bytes(old, new) && same_time
}

// The exact observations used for certification determine both the count
// and the complement. An invalid interval list cannot count as a full watch.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(!active && !blocked && xs.len()>0 && full(xs@,d)),
    r ==> !active && !blocked && d>0 && xs.len()>0 &&
        (forall |i:int| 0<=i<xs.len() ==> inside(#[trigger] xs[i],d)) &&
        (forall |t:int| 0<=t<d ==> #[trigger] hit(xs@,t))))]
pub fn covered(xs: &[Span], d: i64, active: bool, blocked: bool) -> bool {
    let Some(missing) = gaps(xs, d) else {
        return false;
    };
    complete(active, blocked, missing.len(), xs.len(), d)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<=edge<end && cap>0),
    r.is_some() ==> inside(r.unwrap(),end) && r.unwrap().0==edge &&
        r.unwrap().1==(if cap<end-edge {edge+cap} else {end as int})))]
pub fn window(edge: i64, end: i64, cap: i64) -> Option<Span> {
    if edge < 0 || edge >= end || cap <= 0 {
        return None;
    }
    Some((edge, if cap < end - edge { edge + cap } else { end }))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(size>=2000000),
    r.is_some() ==> 1000000<=r.unwrap()<size && r.unwrap()==size/2))]
pub fn smaller(size: i64) -> Option<i64> {
    if size < 2_000_000 {
        None
    } else {
        Some(size / 2)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(inside(piece,d) && 0<=local.0<local.1<=piece.1-piece.0),
    r.is_some() ==> inside(r.unwrap(),d) && r.unwrap().0==piece.0+local.0 &&
        r.unwrap().1==piece.0+local.1 && r.unwrap().1<=piece.1))]
pub fn project(piece: Span, local: Span, d: i64) -> Option<Span> {
    if piece.0 < 0
        || piece.1 <= piece.0
        || piece.1 > d
        || local.0 < 0
        || local.1 <= local.0
        || local.1 > piece.1 - piece.0
    {
        return None;
    }
    Some((piece.0 + local.0, piece.0 + local.1))
}

// Adjacent events never collapse. Only spans within one editorial event
// may be merged; the union contains neither invented time nor duplicate time.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<=a.0<a.1 && a.0<=b.0<b.1 && b.0<a.1),
    r.is_some() ==> r.unwrap().0==a.0 && r.unwrap().1>=a.1 && r.unwrap().1>=b.1 &&
        (forall|t:int| #[trigger] has(r.unwrap(),t)==(has(a,t) || has(b,t)))))]
pub fn merge(a: Span, b: Span) -> Option<Span> {
    if a.0 < 0 || a.1 <= a.0 || b.0 < a.0 || b.1 <= b.0 || b.0 >= a.1 {
        return None;
    }
    Some((a.0, if a.1 > b.1 { a.1 } else { b.1 }))
}

#[cfg_attr(verus_keep_ghost, verifier::rlimit(24))]
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(xs.len()>0 && (forall|i:int| 0<=i<xs.len() ==>
        0<=(#[trigger] xs[i]).0 && xs[i].0+50000000<=xs[i].1<=d &&
        (i>0 ==> xs[i-1].1<=xs[i].0))),
    r.is_some() ==> 0<r.unwrap()<=d && r.unwrap()==duration(xs@,xs.len() as nat)))]
pub fn estimate(xs: &[Span], d: i64) -> Option<i64> {
    if xs.is_empty() {
        return None;
    }
    let mut end = 0i64;
    let mut total = 0i64;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        xs.len()>0,i<=xs.len(),0<=total<=end,total==duration(xs@,i as nat),
        i==0 ==> end==0,i>0 ==> 0<total && end==xs[i-1].1 && end<=d,
        forall|j:int| 0<=j<i ==> 0<=(#[trigger] xs[j]).0 && xs[j].0+50000000<=xs[j].1<=d &&
            (j>0 ==> xs[j-1].1<=xs[j].0),
        decreases xs.len()-i))]
    while i < xs.len() {
        let (a, b) = xs[i];
        if a < end || !super::valid(a, b, d) {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(end<=a && a+50000000<=b<=d);
            assert(0<total+(b-a)<=b);
            assert(duration(xs@,(i+1) as nat)==total+(b-a));
        }
        total += b - a;
        end = b;
        i += 1;
    }
    Some(total)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn duration(xs:Seq<Span>,n:nat)->int decreases n{
        if n==0 {0} else {duration(xs,(n-1) as nat)+xs[n-1].1-xs[n-1].0}
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Request<'a> {
    pub frames_only: bool,
    pub source: &'a str,
    pub cursor: &'a str,
    pub range: Span,
    pub resolution: u32,
    pub fps: u32,
    pub video: bool,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn same(a:Request,b:Request)->bool{
        a.source@==b.source@ && a.cursor@==b.cursor@ && a.range==b.range &&
            a.fps==b.fps && a.resolution==b.resolution && a.video==b.video && a.frames_only==b.frames_only
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(same(expected,got) && got.source@.len()>0 && inside(got.range,length)
        && got.range.1-got.range.0<=10800000000000 && (!got.video || got.fps>0 && got.resolution>0)
        && (next.len()==0 || (forall|i:int| 0<=i<seen.len() ==> #[trigger] seen[i]@!=next@))
        && seen.len()<4096 && (audio>0 || got.video && frames>0) && (got.video || frames==0)
        && (!got.frames_only || got.video && audio==0 && got.fps==2))))]
pub fn page(
    expected: Request<'_>,
    got: Request<'_>,
    length: i64,
    seen: &[Vec<u8>],
    next: &[u8],
    audio: usize,
    frames: usize,
) -> bool {
    expected.source == got.source
        && !got.source.is_empty()
        && expected.cursor == got.cursor
        && expected.range.0 == got.range.0
        && expected.range.1 == got.range.1
        && expected.fps == got.fps
        && expected.resolution == got.resolution
        && expected.video == got.video
        && expected.frames_only == got.frames_only
        && (!got.frames_only || got.video && audio == 0 && got.fps == 2)
        && 0 <= got.range.0
        && got.range.0 < got.range.1
        && got.range.1 <= length
        && got.range.1 - got.range.0 <= 10_800_000_000_000
        && (!got.video || got.fps > 0 && got.resolution > 0)
        && (next.is_empty() || super::boundary::fresh(seen, next))
        && seen.len() < 4096
        && (audio > 0 || got.video && frames > 0)
        && (got.video || frames == 0)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == if overview {144u32} else {224u32}))]
pub fn hybrid_resolution(overview: bool) -> u32 {
    if overview { 144 } else { 224 }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (eligible && complete && rows==read && matches_digest && summarized)))]
pub fn text_ready(
    eligible: bool,
    complete: bool,
    rows: usize,
    read: usize,
    matches_digest: bool,
    summarized: bool,
) -> bool {
    eligible && complete && rows == read && matches_digest && summarized
}

// Mode and media type are distinct. Null visual coverage on a radio is
// intentional. No transcript or DSP flag can substitute for a reviewed span.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(checked && idle && if hybrid {
        text && features && resolved && focused && (if video {visual} else {!visual})
    } else {continuous})))]
pub fn library_gate(
    (hybrid, video): (bool, bool),
    (checked, idle): (bool, bool),
    (text, features, visual): (bool, bool, bool),
    (resolved, focused): (bool, bool),
    continuous: bool,
) -> bool {
    checked
        && idle
        && if hybrid {
            text && features && resolved && focused && video == visual
        } else {
            continuous
        }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (if silent {video && overview && !audio && !production} else {audio && (!production || original)})))]
pub fn role(
    video: bool,
    overview: bool,
    silent: bool,
    audio: bool,
    production: bool,
    original: bool,
) -> bool {
    if silent {
        video && overview && !audio && !production
    } else {
        audio && (!production || original)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (0<duration && duration<=actual<duration+1000000 && bytes>0 && bytes<=500000000 &&
        count>0 && (count-1)*1000000000<duration<=count*1000000000)))]
pub fn silent_grid(duration: i64, actual: i64, bytes: u64, count: usize) -> bool {
    duration > 0
        && actual >= duration
        && actual - duration < 1_000_000
        && bytes > 0
        && bytes <= fallback_bytes()
        && count > 0
        && (count as i128 - 1) * 1_000_000_000 < duration as i128
        && duration as i128 <= count as i128 * 1_000_000_000
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<=bounds.0<bounds.1 && start<end && start*62500<bounds.1 && end*62500>bounds.0),
    r.is_some() ==> bounds.0<=r.unwrap().0<r.unwrap().1<=bounds.1 &&
      r.unwrap().0==(if start*62500<bounds.0 {bounds.0 as int} else {start*62500}) &&
      r.unwrap().1==(if end*62500>bounds.1 {bounds.1 as int} else {end*62500})))]
pub fn pcm_span(start: u64, end: u64, bounds: Span) -> Option<Span> {
    let a = start as i128 * 62500;
    let b = end as i128 * 62500;
    if bounds.0 < 0
        || bounds.0 >= bounds.1
        || start >= end
        || a >= bounds.1 as i128
        || b <= bounds.0 as i128
    {
        return None;
    }
    Some((
        if a < bounds.0 as i128 {
            bounds.0
        } else {
            a as i64
        },
        if b > bounds.1 as i128 {
            bounds.1
        } else {
            b as i64
        },
    ))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r== (paging && !last && same && 0<previous<=now && now-previous<=300)))]
pub fn paging_light(paging: bool, last: bool, same: bool, previous: i64, now: i64) -> bool {
    paging && !last && same && previous > 0 && previous <= now && now - previous <= 300
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (0<=index && index*1000000==pts && pts<end &&
         length==(if end-pts<1000000 {end-pts} else {1000000int})),
    r ==> 0<length<=1000000 && pts+length<=end &&
      (pts+length==end || pts+length==(index+1)*1000000)))]
pub fn silent_packet(index: usize, pts: i64, length: i64, end: i64) -> bool {
    if pts < 0 || index as i128 * 1_000_000 != pts as i128 || pts >= end {
        return false;
    }
    length == (end - pts).min(1_000_000)
}

#[cfg(verus_keep_ghost)]
verus! {
    // Each incremental page has the very same grid predicate as a full
    // replay of the concatenation, including a short final sampling cell.
    spec fn on_grid(xs:Seq<i64>,offset:int,end:int,i:int)->bool{
        xs[i] as int==(offset+i)*5000000000 && (xs[i] as int)<end
    }
    spec fn grid(xs:Seq<i64>,offset:int,end:int)->bool{
        forall|i:int|0<=i<xs.len() ==> #[trigger] on_grid(xs,offset,end,i)
    }
    proof fn page_equivalence(prefix:Seq<i64>,part:Seq<i64>,end:int)
        ensures grid(prefix+part,0,end)==(grid(prefix,0,end) && grid(part,prefix.len() as int,end))
    {
        let all=prefix+part;
        let n=prefix.len() as int;
        if grid(all,0,end){
            assert forall|i:int|0<=i<prefix.len() implies #[trigger] on_grid(prefix,0,end,i) by {
                assert(on_grid(all,0,end,i));
                assert(all[i]==prefix[i]);
            }
            assert forall|i:int|0<=i<part.len() implies #[trigger] on_grid(part,n,end,i) by {
                assert(on_grid(all,0,end,n+i));
                assert(all[n+i]==part[i]);
            }
        }
        if grid(prefix,0,end) && grid(part,n,end){
            assert forall|i:int|0<=i<all.len() implies #[trigger] on_grid(all,0,end,i) by {
                if i<n{
                    assert(on_grid(prefix,0,end,i));
                    assert(all[i]==prefix[i]);
                }else{
                    assert(on_grid(part,n,end,i-n));
                    assert(all[i]==part[i-n]);
                }
            }
        }
    }
    proof fn resume_sequence(base:int,gs:Seq<i64>,i:int)
        requires 0<=i<gs.len(), gs[0]==base+1,
          forall|j:int|0<j<gs.len() ==> (#[trigger] gs[j])==gs[j-1]+1
        ensures gs[i]==base+i+1
        decreases i
    {
        if i>0{resume_sequence(base,gs,i-1);}
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (0<previous<9223372036854775807 && next==previous+1 && same_head && linked && !terminal)))]
pub fn delta(previous: i64, next: i64, same_head: bool, linked: bool, terminal: bool) -> bool {
    previous > 0 && previous < i64::MAX && next == previous + 1 && same_head && linked && !terminal
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (0<=part.0<part.1<=duration && 0<=span.0<=part.0 && part.1<=span.1<=duration &&
        (span.0==0 || span.0<part.0) && (span.1==duration || part.1<span.1))))]
pub fn contextual(part: Span, span: Span, duration: i64) -> bool {
    0 <= part.0
        && part.0 < part.1
        && part.1 <= duration
        && 0 <= span.0
        && span.0 <= part.0
        && part.1 <= span.1
        && span.1 <= duration
        && (span.0 == 0 || span.0 < part.0)
        && (span.1 == duration || part.1 < span.1)
}

// The token binds the exact batch and its committed prefix. On a fresh
// generation no prefix may be skipped. Never count a failed page.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (0 < base <= current && 0 < total <= 4096 &&
        current == base + prefix && prefix <= total && (prefix == 0 || same_batch))))]
pub fn batch_prefix(
    base: i64,
    current: i64,
    prefix: usize,
    total: usize,
    same_batch: bool,
) -> bool {
    base > 0
        && current >= base
        && total > 0
        && total <= 4096
        && prefix <= total
        && current - base == prefix as i64
        && (prefix == 0 || same_batch)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (video && paging && !last && same && 0<previous<=now && now-previous<=300)))]
pub fn light(video: bool, paging: bool, last: bool, same: bool, previous: i64, now: i64) -> bool {
    video && paging && !last && same && 0 < previous && previous <= now && now - previous <= 300
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (prior<=2160 && frames.len()>0 && prior+frames.len()<=2160 && 0<end<=10800000000000 &&
        (forall|j:int|0<=j<frames.len() ==> (#[trigger] frames[j])==(prior+j)*5000000000<end)
        && (terminal == ((prior+frames.len())*5000000000>=end)))))]
pub fn grid_page(prior: usize, frames: &[i64], end: i64, terminal: bool) -> bool {
    if prior > 2160
        || frames.is_empty()
        || frames.len() > 2160 - prior
        || end <= 0
        || end > native_window_ns()
    {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=frames.len(),0<frames.len(),prior+frames.len()<=2160,0<end<=10800000000000,
        forall|j:int|0<=j<i ==> (#[trigger] frames[j])==(prior+j)*5000000000<end,
        decreases frames.len()-i))]
    while i < frames.len() {
        if frames[i] != (prior + i) as i64 * 5_000_000_000 || frames[i] >= end {
            return false;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(i == frames.len());
        assert(prior <= 2160);
        assert(forall|j:int|0<=j<frames.len() ==> (#[trigger] frames[j])==(prior+j)*5000000000<end);
        assert((prior+i) as i64 == prior+frames.len());
    }
    let filled = (prior + i) as i64 * 5_000_000_000;
    if terminal {
        filled >= end
    } else {
        filled < end
    }
}

// A terminal cursor alone proves nothing. Returned audio and the agent's
// reviewed spans independently have to cover the complete requested window.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(inside(piece,d) && 0<=ask.0<ask.1<=piece.1-piece.0 &&
        terminal && (!video || frames>0) && full(media.0@,(ask.1-ask.0) as i64) &&
        full(media.1@,(ask.1-ask.0) as i64)),
    r.is_some() ==> terminal && (!video || frames>0) && inside(r.unwrap(),d) &&
        r.unwrap().0==piece.0+ask.0 && r.unwrap().1==piece.0+ask.1 &&
        (forall|t:int| 0<=t<ask.1-ask.0 ==> #[trigger] hit(media.0@,t)) &&
        (forall|t:int| 0<=t<ask.1-ask.0 ==> #[trigger] hit(media.1@,t))))]
pub fn close(
    piece: Span,
    ask: Span,
    d: i64,
    terminal: bool,
    video: bool,
    frames: usize,
    media: (&[Span], &[Span]),
) -> Option<Span> {
    let (audio, reviewed) = media;
    let result = project(piece, ask, d)?;
    if !terminal
        || video && frames == 0
        || !gaps(audio, ask.1 - ask.0)?.is_empty()
        || !gaps(reviewed, ask.1 - ask.0)?.is_empty()
    {
        return None;
    }
    Some(result)
}

// A page ending past the observed audio track must still cover the full
// picture window. Never add a synthetic audio span to the evidence.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some() ==> inside(r.unwrap(),d) && terminal && frames>0 &&
        r.unwrap().0==piece.0+ask.0 && r.unwrap().1==piece.0+ask.1 &&
        0<end<r.unwrap().1 && d-end<=250000000 && (d-end)*100<=d &&
        full(media.1@,(ask.1-ask.0) as i64) &&
        (forall|t:int| 0<=t<end-r.unwrap().0 ==> #[trigger] hit(media.0@,t)) &&
        (forall|i:int| 0<=i<media.0.len() ==>
            (#[trigger] media.0@[i]).1<=end-r.unwrap().0)))]
pub fn close_short_audio(
    piece: Span,
    ask: Span,
    d: i64,
    end: i64,
    terminal: bool,
    frames: usize,
    media: (&[Span], &[Span]),
) -> Option<Span> {
    let span = project(piece, ask, d)?;
    if !terminal
        || frames == 0
        || end <= 0
        || end >= span.1
        || d - end > 250_000_000
        || (d - end) as i128 * 100 > d as i128
        || !gaps(media.1, ask.1 - ask.0)?.is_empty()
    {
        return None;
    }
    if end <= span.0 {
        if !media.0.is_empty() {
            return None;
        }
    } else if !gaps(media.0, end - span.0)?.is_empty() {
        return None;
    }
    Some(span)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(a@==b@)))]
pub fn equal(a: &[Span], b: &[Span]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=a.len()==b.len(),forall|j:int| 0<=j<i ==> #[trigger] a[j]==b[j],decreases a.len()-i))]
    while i < a.len() {
        if a[i].0 != b[i].0 || a[i].1 != b[i].1 {
            return false;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(a@ =~= b@);}
    true
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Source<'a> {
    pub member: i64,
    pub live: i64,
    pub revision: i64,
    pub digest: &'a str,
}
pub type Choice<'a, T> = (i64, &'a [Span], &'a T);
pub type Entry<'a, T> = (Source<'a>, usize, Choice<'a, T>, i64);

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn source(s:Source)->bool{
        s.member>0 && s.live>0 && s.revision>0 && s.digest@.len()>0
    }
    pub open spec fn distinct<T>(a:Choice<T>,b:Choice<T>)->bool{
        a.0!=b.0 && a.1@!=b.1@
    }
    pub open spec fn decisions<T>(xs:Seq<Choice<T>>,n:nat,d:i64)->bool{
        forall|i:int| 0<=i<n ==> {
            let x=#[trigger] xs[i];
            &&& x.0>0 && x.1.len()>0
            &&& forall|j:int| 0<=j<i ==> distinct(x,#[trigger] xs[j])
            &&& forall|k:int| 0<=k<x.1.len() ==> 0<=(#[trigger] x.1[k]).0 &&
                x.1[k].0+50000000<=x.1[k].1<=d && (k>0 ==> x.1[k-1].1<=x.1[k].0)
        }
    }
    pub open spec fn faithful<T>(s:Source,x:Seq<Choice<T>>,out:Seq<Entry<T>>,n:nat)->bool{
        out.len()==n && forall|i:int| 0<=i<n ==> {
            let v=#[trigger] out[i];
            v.0==s && v.1==i+1 && v.2==x[i] && v.3==duration(x[i].1@,x[i].1.len() as nat)
        }
    }
}
// The agent's ranked decisions include reserves and all risk annotations.
// Carry the actual objects through, rather than re-sorting serialized fields.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(source(s) && d>0 && decisions(xs@,xs@.len(),d)),
    r.is_some() ==> faithful(s,xs@,r.unwrap()@,xs@.len())))]
pub fn catalog<'a, T>(s: Source<'a>, d: i64, xs: &[Choice<'a, T>]) -> Option<Vec<Entry<'a, T>>> {
    if s.member <= 0 || s.live <= 0 || s.revision <= 0 || s.digest.is_empty() || d <= 0 {
        return None;
    }
    let mut out = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        source(s),d>0,i<=xs.len(),decisions(xs@,i as nat,d),faithful(s,xs@,out@,i as nat),
        decreases xs.len()-i))]
    while i < xs.len() {
        let x = xs[i];
        if x.0 <= 0 {
            return None;
        }
        let total = estimate(x.1, d)?;
        let mut j = 0usize;
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant
            j<=i<xs.len(),x==xs[i as int],forall |k:int|0<=k<j ==> distinct(x,#[trigger] xs[k]),
            decreases i-j))]
        while j < i {
            if x.0 == xs[j].0 || equal(x.1, xs[j].1) {
                return None;
            }
            j += 1;
        }
        out.push((s, i + 1, x, total));
        i += 1;
    }
    Some(out)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Link<'a> {
    pub source: Source<'a>,
    pub version: i64,
    pub id: i64,
    pub evidence: &'a str,
    pub parts: &'a [Span],
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(source(a.source) && a.source.member==b.source.member && a.source.live==b.source.live
       && a.source.revision==b.source.revision && a.source.digest@==b.source.digest@
       && a.version>0 && a.version==b.version && a.id>0 && a.id==b.id && a.parts@==b.parts@
       && a.parts.len()>0 && a.evidence@.len()>0 && a.evidence@==b.evidence@)))]
pub fn selected(a: Link<'_>, b: Link<'_>) -> bool {
    a.source.member > 0
        && a.source.live > 0
        && a.source.revision > 0
        && !a.source.digest.is_empty()
        && a.source.member == b.source.member
        && a.source.live == b.source.live
        && a.source.revision == b.source.revision
        && a.source.digest == b.source.digest
        && a.version > 0
        && a.version == b.version
        && a.id > 0
        && a.id == b.id
        && equal(a.parts, b.parts)
        && !a.parts.is_empty()
        && !a.evidence.is_empty()
        && a.evidence == b.evidence
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(prior.1@!=current.1@ || prior.0==current.0)))]
pub fn stable(prior: (i64, &[Span]), current: (i64, &[Span])) -> bool {
    !equal(prior.1, current.1) || prior.0 == current.0
}

// A stale writer can replay exactly the last committed input but cannot append
// it again. The SQL adapter also checks the old generation on every update.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(generation>=0 && expected>=0 && expected<i64::MAX &&
        (generation==expected || generation==expected+1 && prior@==input@ && input.len()>0)),
    r.is_some() ==> r.unwrap()==expected+1 && generation<=r.unwrap()<=generation+1))]
pub fn advance(generation: i64, expected: i64, prior: &[u8], input: &[u8]) -> Option<i64> {
    if expected < 0 || expected == i64::MAX {
        return None;
    }
    let new = expected + 1;
    if generation == expected
        || generation == new && !input.is_empty() && super::editing::same_bytes(prior, input)
    {
        Some(new)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(writes==1 && actual==expected && a@==b@ && a.len()>0)))]
pub fn persisted(writes: usize, actual: i64, expected: i64, a: &[u8], b: &[u8]) -> bool {
    writes == 1 && actual == expected && !a.is_empty() && super::editing::same_bytes(a, b)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(frames.len()>0 && 0<=frames[0]<=2000000000 && end-frames@.last()<=2000000000 &&
        (forall|i:int|0<=i<frames.len() ==> 0<=#[trigger] frames[i]<end &&
            (i>0 ==> frames[i-1]<=frames[i]<=frames[i-1]+2000000000)))))]
pub fn sampled(frames: &[i64], end: i64) -> bool {
    if frames.is_empty() || frames[0] < 0 || frames[0] > 2_000_000_000 {
        return false;
    }
    let mut i = 0usize;
    let mut last = 0i64;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=frames.len(),frames.len()>0,0<=frames[0]<=2000000000,
        last>=0,i==0 ==> last==0,i>0 ==> last==frames[i-1] && last<end,
        forall|j:int|0<=j<i ==> 0<=#[trigger] frames[j]<end &&
            (j>0 ==> frames[j-1]<=frames[j]<=frames[j-1]+2000000000),
        decreases frames.len()-i))]
    while i < frames.len() {
        let t = frames[i];
        if t < last || t >= end || t - last > 2_000_000_000 {
            return false;
        }
        last = t;
        i += 1;
    }
    end - last <= 2_000_000_000
}

// Long native overview requests return exact grid timestamps. Require every
// position, including the last partial interval.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r ==> frames.len()>0 && 0<end<=10800000000000 &&
        frames.len()*5000000000>=end &&
        forall|j:int| 0<=j<frames.len() ==> (#[trigger] frames[j])==j*5000000000<end))]
pub fn overview_grid(frames: &[i64], end: i64) -> bool {
    if frames.is_empty() || frames.len() > 2160 || end <= 0 || end > native_window_ns() {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=frames.len()<=2160, 0<end<=10800000000000,
        forall|j:int| 0<=j<i ==> (#[trigger] frames[j])==j*5000000000<end,
        decreases frames.len()-i))]
    while i < frames.len() {
        if frames[i] != i as i64 * 5_000_000_000 || frames[i] >= end {
            return false;
        }
        i += 1;
    }
    i as i64 * 5_000_000_000 >= end
}

// Editorial guidance for the whole reviewed span. It never limits the
// candidate ledger or rejects an explicit selection.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some() == (0 <= bounds.0 < bounds.1),
    r.is_some() ==> r.unwrap().0 == bounds.1 - bounds.0 &&
        r.unwrap().1 == 2 && r.unwrap().2 == 3))]
pub fn selection_pace(bounds: Span) -> Option<(i64, u32, u32)> {
    if bounds.0 < 0 || bounds.1 <= bounds.0 {
        return None;
    }
    Some((bounds.1 - bounds.0, 2, 3))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==10800000000000))]
pub fn native_window_ns() -> i64 {
    10_800_000_000_000
}

// Only used after an explicit file-size rejection. Never a preflight limit.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==500000000))]
pub fn fallback_bytes() -> u64 {
    500_000_000
}

// Keep room for container overhead, preserve audio and bound the video
// budget. A poor or missing bitrate estimate never bypasses the size check.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some() ==> d>0 && audio>0 && 240000<=r.unwrap()<=650000 &&
        r.unwrap() as int + audio <= 3800000000000000000int / (d as int)))]
pub fn proxy_bitrate(d: i64, audio: u64) -> Option<u64> {
    if d <= 0 || audio == 0 {
        return None;
    }
    let available = (3_800_000_000_000_000_000u64 / d as u64).checked_sub(audio)?;
    if available < 240_000 {
        return None;
    }
    Some(available.min(650_000))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(0<d<=actual && actual-d<100000000 && 0<bytes<=500000000 &&
        same_audio && same_start)))]
pub fn whole_proxy(d: i64, actual: i64, bytes: u64, same_audio: bool, same_start: bool) -> bool {
    d > 0
        && actual >= d
        && actual - d < 100_000_000
        && bytes > 0
        && bytes <= fallback_bytes()
        && same_audio
        && same_start
}

// Start with at least two pieces and leave headroom for variable bitrate.
// Each retry strictly shrinks. Do not loop on sub-second rejections.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some() ==> 1000000000<=r.unwrap()<duration,
    duration>=2000000000 && 0<bytes<=1000000000 ==> r.is_some()))]
pub fn rejected_span(duration: i64, bytes: u64) -> Option<i64> {
    if duration < 2_000_000_000 || bytes == 0 {
        return None;
    }
    let count = (1 + (bytes - 1) / fallback_bytes()).max(2);
    let size = 1 + (duration as u64 - 1) / count;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert((duration-1) / (count as int) < duration-1) by(nonlinear_arith)
            requires duration >= 2000000000, count >= 2;
    }
    Some((size as i64).max(1_000_000_000))
}

#[cfg(verus_keep_ghost)]
verus! {
    // Relational proof. Both worlds can have arbitrary and unrelated
    // publication state. Only the shared observations and choices enter catalog.
    struct World<'a,T,P>{original:Source<'a>,length:i64,ranked:&'a [Choice<'a,T>],publication:P}
    fn independence<T,P>(left:World<T,P>,right:World<T,P>)
        requires left.original==right.original,left.length==right.length,left.ranked@==right.ranked@
    {
        let a=catalog(left.original,left.length,left.ranked);
        let b=catalog(right.original,right.length,right.ranked);
        assert(a.is_some()==b.is_some());
        if let Some(rows)=a{
            let other=b.unwrap();
            assert forall|i:int| 0<=i<rows.len() implies #[trigger] rows[i]==other[i] by {
                assert(rows[i].2==left.ranked[i]);
                assert(other[i].2==right.ranked[i]);
            }
            assert(rows@ =~= other@);
        }
    }
    fn retry_once(old:i64,body:&[u8],prior:&[u8])
        requires 0<=old<i64::MAX,body.len()>0
    {
        let first=advance(old,old,prior,body).unwrap();
        let second=advance(first,old,body,body).unwrap();
        assert(first==second && first==old+1);
    }
    // Induction for any sequence of successful extensions. A failed extension
    // yields no new frontier. Previously reviewed overlap is counted only once.
    fn frontier(xs:&[Span],d:i64)
        requires d>0
    {
        let mut edge=0i64;
        let mut i=0usize;
        while i<xs.len()
            invariant i<=xs.len(), 0<=edge<=d, i<=edge,
                forall|t:int| 0<=t<edge ==> #[trigger] hit(xs@.take(i as int),t)
            decreases xs.len()-i
        {
            let x=xs[i];
            if !advances(x,edge,d){return}
            proof {
                let before=xs@.take(i as int);
                append(before,x);
                assert(before.push(x) =~= xs@.take(i+1));
                assert forall|t:int| 0<=t<x.1 implies #[trigger] hit(xs@.take(i+1),t) by {
                    assert(hit(before.push(x),t));
                }
                assert(d-x.1<d-edge);
            }
            edge=x.1;
            i+=1;
        }
        assert(xs@.take(i as int) =~= xs@);
        assert(forall|t:int| 0<=t<edge ==> #[trigger] hit(xs@,t));
    }
    fn invalidate(a:Link,b:Link,clock:bool,old:Option<&str>,fresh:Option<&str>){
        let reuse=reusable(a.source,b.source,clock,old,fresh);
        let use_clip=selected(a,b);
        assert(reuse ==> !use_clip && old.is_some() && fresh.is_some() && clock);
        assert(a.source.digest@!=b.source.digest@ || a.source.revision!=b.source.revision ||
            a.version!=b.version || a.evidence@!=b.evidence@ ==> !use_clip);
    }
    fn projection(piece:Span,ask:Span,d:i64,terminal:bool,video:bool,frames:usize,
                  media:(&[Span],&[Span]),point:i64){
        if let Some(done)=close(piece,ask,d,terminal,video,frames,media){
            assert(terminal && (video ==> frames>0));
            assert(done.1-done.0==ask.1-ask.0);
            if done.0<=point && point<done.1 {
                let t=point-done.0;
                assert(0<=t<ask.1-ask.0);
                assert(hit(media.0@,t as int));
                assert(hit(media.1@,t as int));
            }
        }
    }
}
