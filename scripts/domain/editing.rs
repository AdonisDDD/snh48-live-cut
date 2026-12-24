//! Pure decisions shared by all scenes. Units are original nanoseconds and output frames.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug, Copy, Clone)]
pub struct PortraitCheck {
    pub wide: bool,
    pub video: bool,
    pub registered: bool,
    pub same_default: bool,
    pub same_selection: bool,
    pub standard_rect: bool,
    pub same_render: bool,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r <==> (!wide && video && registered)))]
pub fn portrait_target(wide: bool, video: bool, registered: bool) -> bool {
    !wide && video && registered
}

// U48. A comparison file is never itself a replacement. Use a fresh render
// of the posted candidate, without allowing the study to select a layout.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (pin.is_some() && !pin.unwrap().wide && pin.unwrap().video && pin.unwrap().registered &&
        pin.unwrap().same_default && pin.unwrap().same_selection && pin.unwrap().standard_rect &&
        pin.unwrap().same_render && !overridden && registered && posted && same_video),
    pin.is_none() || pin.unwrap().wide || !pin.unwrap().same_render ==> !r))]
pub fn matched_render(
    pin: Option<PortraitCheck>,
    overridden: bool,
    registered: bool,
    posted: bool,
    same_video: bool,
) -> bool {
    let Some(check) = pin else { return false };
    portrait_allowed(check) && !overridden && registered && posted && same_video
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoverAction {
    Keep,
    Upload,
    Reject,
}

// With duplicates, a text edit can replace the intended occurrence without
// changing the count. Require re-annotation in that case.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r == (before>0 && before==after &&
    (before==1 || old@==new@)), r && old@!=new@ ==> before==1 && after==1))]
pub fn stable_mark(old: &[u8], new: &[u8], before: usize, after: usize) -> bool {
    before > 0 && before == after && (before == 1 || same_bytes(old, new))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (if video_only { action==CoverAction::Keep && title.len()>0 && cover.len()>0 &&
        title@==sent_title@ && cover@==sent_cover@ } else {action==CoverAction::Upload})))]
pub fn payload_allowed(
    video_only: bool,
    action: CoverAction,
    title: &[u8],
    cover: &[u8],
    sent_title: &[u8],
    sent_cover: &[u8],
) -> bool {
    if video_only {
        matches!(action, CoverAction::Keep)
            && !title.is_empty()
            && !cover.is_empty()
            && same_bytes(title, sent_title)
            && same_bytes(cover, sent_cover)
    } else {
        matches!(action, CoverAction::Upload)
    }
}

// U49. The restricted review can never authorize a title or cover change.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    (r == CoverAction::Keep) <==> (video_only && !edit_title && has_cover && (pair || matched)),
    (r == CoverAction::Upload) <==> (!video_only && pair && !matched),
    matched && r != CoverAction::Reject ==> video_only && !edit_title && r == CoverAction::Keep,
    video_only ==> r != CoverAction::Upload))]
pub fn replacement_cover(
    video_only: bool,
    edit_title: bool,
    has_cover: bool,
    pair: bool,
    matched: bool,
) -> CoverAction {
    if video_only && !edit_title && has_cover && (pair || matched) {
        CoverAction::Keep
    } else if !video_only && pair && !matched {
        CoverAction::Upload
    } else {
        CoverAction::Reject
    }
}

// U50. Acceptance of an edit alone says nothing about what viewers see.
// A missing episode is represented by None, never by the new CID.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (old > 0 && new > 0 && old != new && creator == new && public == new
        && metadata && (in_season ==> episode == Some(new))),
    old == public || public != creator || !metadata ==> !r,
    r && in_season ==> episode == Some(creator)))]
pub fn replacement_visible(
    old: u64,
    new: u64,
    creator: u64,
    public: u64,
    in_season: bool,
    episode: Option<u64>,
    metadata: bool,
) -> bool {
    old != 0
        && new != 0
        && old != new
        && creator == new
        && public == new
        && metadata
        && (!in_season || episode == Some(new))
}

// U51. The first comparison uses the original seal. Subsequent edits compare
// with the last accepted receipt, whose CID must still be current.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (current > 0 && (previous.is_none() || previous == Some(current))
         && !(video_only && same_video)),
    video_only && same_video ==> !r))]
pub fn replacement_ready(
    current: u64,
    previous: Option<u64>,
    video_only: bool,
    same_video: bool,
) -> bool {
    current > 0 && (previous.is_none() || previous == Some(current)) && !(video_only && same_video)
}

// The old hash belongs to the old CID. With a prior receipt, never fall
// back to the original seal, even if that would make the edit admissible.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures ({
    let base = if prior.is_some() { prior.unwrap().1@ } else { original@ };
    &&& r == (current > 0 && (!prior.is_some() || prior.unwrap().0 == current) &&
        (!video_only || (video.len() == 64 && base.len() == 64 && video@ != base)))
})))]
pub fn replacement_input(
    current: u64,
    prior: Option<(u64, &[u8])>,
    original: &[u8],
    video: &[u8],
    video_only: bool,
) -> bool {
    let (cid, base) = match prior {
        Some((id, hash)) => (Some(id), hash),
        None => (None, original),
    };
    if video_only && (base.len() != 64 || video.len() != 64) {
        return false;
    }
    replacement_ready(current, cid, video_only, same_bytes(video, base))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures r == (a@ == b@)))]
pub fn same_bytes(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= a.len(), a.len() == b.len(),
            forall |k:int| 0 <= k < i ==> a[k] == b[k],
        decreases a.len()-i))]
    while i < a.len() {
        if a[i] != b[i] {
            #[cfg(verus_keep_ghost)]
            proof! { assert(a@[i as int] != b@[i as int]); assert(a@ != b@); }
            return false;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(a@ =~= b@); }
    true
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EditResponse {
    Ignore,
    Conflict,
    Block,
    Inspect,
    Use,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    (r == EditResponse::Ignore) == (code.is_some() && code != Some(0i64) && !verified),
    (r == EditResponse::Conflict) == (code.is_some() && code != Some(0i64) && verified),
    (r == EditResponse::Block) == (code.is_none() && !verified && !reconcile),
    (r == EditResponse::Inspect) == (code.is_none() && !verified && reconcile),
    (r == EditResponse::Use) == (code == Some(0i64) || (code.is_none() && verified))))]
pub fn edit_response(code: Option<i64>, verified: bool, reconcile: bool) -> EditResponse {
    match code {
        Some(0) => EditResponse::Use,
        Some(_) if verified => EditResponse::Conflict,
        Some(_) => EditResponse::Ignore,
        None if verified => EditResponse::Use,
        None if reconcile => EditResponse::Inspect,
        None => EditResponse::Block,
    }
}

// Treat the map traversal as an untrusted proposed order. Check every link,
// the original cardinality, and that no edge leads back to a visited CID.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn valid_link(path: Seq<(u64,u64,bool)>, i: int) -> bool {
        &&& path[i].0 > 0 && path[i].1 > 0
        &&& i > 0 ==> path[i-1].1 == path[i].0
        &&& path[i].2 ==> i+1 == path.len()
        &&& forall |j:int| 0 <= j <= i ==> #[trigger] path[j].0 != path[i].1
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (0 < count == path.len() &&
        forall |i:int| 0 <= i < path.len() ==> #[trigger] valid_link(path@, i))))]
pub fn edit_path(path: &[(u64, u64, bool)], count: usize) -> bool {
    if count == 0 || count != path.len() {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i <= path.len(), forall |k:int| 0 <= k < i ==> #[trigger] valid_link(path@, k),
        decreases path.len()-i))]
    while i < path.len() {
        let (from, to, uncertain) = path[i];
        if from == 0
            || to == 0
            || (i > 0 && path[i - 1].1 != from)
            || (uncertain && i + 1 != path.len())
        {
            #[cfg(verus_keep_ghost)]
            proof! { assert(!valid_link(path@, i as int)); }
            return false;
        }
        let mut j = 0usize;
        #[cfg_attr(verus_keep_ghost,verus_spec(
            invariant i < path.len(), j <= i+1, to == path[i as int].1,
                forall |k:int| 0 <= k < j ==> #[trigger] path[k].0 != to,
            decreases i+1-j))]
        while j <= i {
            if path[j].0 == to {
                #[cfg(verus_keep_ghost)]
                proof! { assert(!valid_link(path@, i as int)); }
                return false;
            }
            j += 1;
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(valid_link(path@, i as int)); }
        i += 1;
    }
    true
}

// UTF-8 encodes C0 and DEL as one byte and C1 as C2 80..9F.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn task_byte(s: Seq<u8>, i: int) -> bool {
        &&& s[i] >= 32 && s[i] != 127
        &&& s[i] != 47 && s[i] != 92 && s[i] != 58
        &&& !(i > 0 && s[i-1] == 194 && 128 <= s[i] <= 159)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (s.len() > 0 && forall |i:int| 0 <= i < s.len() ==> #[trigger] task_byte(s@, i))))]
pub fn task_name(s: &[u8]) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i <= s.len(), forall |k:int| 0 <= k < i ==> #[trigger] task_byte(s@, k),
        decreases s.len()-i))]
    while i < s.len() {
        let b = s[i];
        if b < 32
            || b == 127
            || b == b'/'
            || b == b'\\'
            || b == b':'
            || (i > 0 && s[i - 1] == 194 && (128..=159).contains(&b))
        {
            #[cfg(verus_keep_ghost)]
            proof! { assert(!task_byte(s@, i as int)); }
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! { assert(task_byte(s@, i as int)); }
        i += 1;
    }
    !s.is_empty()
}

// U52. Legacy receipts have no episode ID. Report the observed ID in that
// case, but never accept a different ID once it is bound to the edit plan.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (actual > 0 && (planned.is_none() || planned == Some(actual)))))]
pub fn episode_identity(planned: Option<u64>, actual: u64) -> bool {
    actual > 0 && (planned.is_none() || planned == Some(actual))
}

// A stale initial public flag cannot authorize deletion after an edit.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r <==> (intact && (!has_edit || verified)),
    !intact || (has_edit && !verified) ==> !r))]
pub fn edit_current(intact: bool, has_edit: bool, verified: bool) -> bool {
    intact && (!has_edit || verified)
}

// An authorized addition can only extend a standalone post. A recorded
// destination is immutable, including after a second edit of the same BV.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r <==> (same || (!original && present && intent)),
    original && r ==> same))]
pub fn edit_destination(original: bool, present: bool, same: bool, intent: bool) -> bool {
    same || (!original && present && intent)
}

// A portrait pin is independent of dates, dialogue and per-story drawings.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (!p.wide && p.video && p.registered && p.same_default &&
        p.same_selection && p.standard_rect && p.same_render)))]
pub fn portrait_allowed(p: PortraitCheck) -> bool {
    portrait_target(p.wide, p.video, p.registered)
        && p.same_default
        && p.same_selection
        && p.standard_rect
        && p.same_render
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (start <= now && (next.is_none() || now < next.unwrap()))))]
pub fn chapter_active(start: i64, next: Option<i64>, now: i64) -> bool {
    start <= now
        && match next {
            Some(end) => now < end,
            None => true,
        }
}

// The exclusive cursor is zero before the first timed phrase. Searching from
// the end returns the last eligible phrase even on duplicate source times.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <= steps.len(),
    r > 0 ==> steps[r-1].0 <= at,
    forall |k:int| r <= k < steps.len() ==> (#[trigger] steps[k]).0 > at))]
pub fn phrase_cursor(steps: &[(i64, usize, usize)], at: i64) -> usize {
    let mut n = steps.len();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant n <= steps.len(),
            forall |k:int| n <= k < steps.len() ==> (#[trigger] steps[k]).0 > at,
        decreases n))]
    while n > 0 {
        if steps[n - 1].0 <= at {
            return n;
        }
        n -= 1;
    }
    n
}

// Advancing source time cannot move a selected phrase backwards. Here the
// two cursors obey exactly the postconditions of phrase_cursor above.
#[cfg(verus_keep_ghost)]
verus! {
    pub proof fn forward(steps: Seq<(i64, usize, usize)>, a: i64, b: i64, i: nat, j: nat)
        requires
            a <= b, i <= steps.len(), j <= steps.len(),
            i > 0 ==> steps[i-1].0 <= a,
            forall |k:int| j <= k < steps.len() ==> (#[trigger] steps[k]).0 > b,
        ensures i <= j
    {
        if j < i {
            assert(steps[i-1].0 > b);
        }
    }
}

// Decorate only the outside of a wrapped cue. Neither the name nor the
// punctuation is part of the byte ranges used for timing and word marks.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.0@ == (if speaker.is_some() && first {
        "【"@ + speaker.unwrap()@ + "】："@
    } else { Seq::empty() }),
    r.1@ == (if speaker.is_some() && first { "【"@ } else { ""@ }),
    r.2@ == (if speaker.is_some() && last { "】"@ } else { ""@ })))]
pub fn dialogue_edges(
    speaker: Option<&str>,
    first: bool,
    last: bool,
) -> (String, &'static str, &'static str) {
    let mut label = String::new();
    let Some(name) = speaker else {
        return (label, "", "");
    };
    let open = if first { "【" } else { "" };
    let close = if last { "】" } else { "" };
    if first {
        label.push_str(open);
        label.push_str(name);
        label.push_str("】：");
    }
    (label, open, close)
}

// Only one complete range in the laid-out text can color this row.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() <==> (base <= lo < hi <= base + len),
    r.is_some() ==> r.unwrap().0 < r.unwrap().1 <= len &&
        r.unwrap().0 + base == lo && r.unwrap().1 + base == hi))]
pub fn phrase_in_row(base: usize, len: usize, lo: usize, hi: usize) -> Option<(usize, usize)> {
    if lo >= base && lo < hi && hi - base <= len {
        Some((lo - base, hi - base))
    } else {
        None
    }
}

// U44. Offsets refer to the sentence without line breaks. Use the exact
// intersection so one marked word may span two already laid-out rows.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() <==> (lo < hi && len > 0 && base < hi && lo < base + len),
    r.is_some() ==> ({
        let (a,b) = r.unwrap();
        &&& a < b <= len
        &&& base + a == (if lo > base {lo as int} else {base as int})
        &&& base + b == (if hi < base + len {hi as int} else {base + len})
    })))]
pub fn mark_in_row(base: usize, len: usize, lo: usize, hi: usize) -> Option<(usize, usize)> {
    if hi <= base || hi <= lo {
        return None;
    }
    let a = lo.saturating_sub(base);
    let b = if hi - base < len { hi - base } else { len };
    if a < b { Some((a, b)) } else { None }
}

// U54. Only interpolate slots strictly between two known onsets.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() <==> (prev + 1 < next < len),
    r.is_some() ==> ({
        let (begin, width) = r.unwrap();
        &&& begin == prev + 1
        &&& width == next - prev
        &&& prev < begin < next < len
        &&& 0 < next - begin == width - 1
    })))]
pub fn gap_slots(prev: usize, next: usize, len: usize) -> Option<(usize, usize)> {
    if next >= len || next <= prev || next - prev <= 1 {
        return None;
    }
    Some((prev + 1, next - prev))
}

// U54. The final anchor is exclusive. Integer division cannot round a
// near-final interpolated onset up to the next anchor.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    0 <= start < end && 0 < step < width ==> start <= r < end &&
        r == start + (step as int * (end - start)) / width as int,
    start < 0 || start >= end || step == 0 || step >= width ==> r == start))]
pub fn gap_time(start: i64, end: i64, step: usize, width: usize) -> i64 {
    if start < 0 || start >= end || step == 0 || step >= width {
        return start;
    }
    let span = end - start;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(step <= 18446744073709551615);
        assert(step * span <= 340282366920938463463374607431768211455)
            by(nonlinear_arith) requires step <= 18446744073709551615, 0 < span <= 9223372036854775807;
        assert(step * span < span * width) by(nonlinear_arith) requires step < width, span > 0;
        let n=step as int * span as int;
        let w=width as int;
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod(n,w);
        assert(n/w < span) by(nonlinear_arith)
            requires w>0, n == w*(n/w)+n%w, n%w>=0, n < span*w;
    }
    start + ((step as u128 * span as u128) / width as u128) as i64
}

// A synthesized onset is bracketed by two consecutive original anchors.
// Keep the sparse input immutable so it remains the authority for emphasis.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn between_anchors(a: Seq<Option<i64>>, l: int, k: int, h: int, t: i64) -> bool {
        &&& 0 <= l < k < h < a.len()
        &&& a[l].is_some() && a[h].is_some()
        &&& forall |p:int| l < p < h ==> a[p].is_none()
        &&& ({
            let start = a[l].unwrap();
            let end = a[h].unwrap();
            if 0 <= start < end {
                start <= t < end && t == start + (k-l)*(end-start)/(h-l)
            } else { t == start }
        })
    }
    pub open spec fn filled(a: Seq<Option<i64>>, k: int, t: i64) -> bool {
        if a[k].is_some() { a[k] == Some(t) } else {
            exists |l:int,h:int| #[trigger] between_anchors(a,l,k,h,t)
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == (a.len() > 0 && a[0].is_some() && a[a.len()-1].is_some()),
    r.is_some() ==> r.unwrap()@.len() == a.len() &&
        forall |k:int| 0 <= k < a.len() ==> #[trigger] filled(a@, k, r.unwrap()@[k])))]
pub fn interpolate(a: &[Option<i64>]) -> Option<Vec<i64>> {
    if a.is_empty() || a[0].is_none() || a[a.len() - 1].is_none() {
        return None;
    }
    let mut out = Vec::with_capacity(a.len());
    out.push(a[0].unwrap());
    let mut prev = 0usize;
    let mut i = 1usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant prev < i <= a.len(), a[prev as int].is_some(),
            a[a.len()-1].is_some(), out.len() == prev+1,
            forall |k:int| prev < k < i ==> a[k].is_none(),
            forall |k:int| 0 <= k < out.len() ==> #[trigger] filled(a@,k,out@[k]),
        decreases a.len()-i))]
    while i < a.len() {
        if let Some(t) = a[i] {
            let first = a[prev].unwrap();
            let width = match gap_slots(prev, i, a.len()) {
                Some((_, width)) => width,
                None => 1,
            };
            #[cfg_attr(verus_keep_ghost, verus_spec(
                invariant prev < out.len() <= i < a.len(), width == i-prev,
                    a[prev as int] == Some(first), a[i as int] == Some(t),
                    forall |k:int| prev < k < i ==> a[k].is_none(),
                    forall |k:int| 0 <= k < out.len() ==> #[trigger] filled(a@,k,out@[k]),
                decreases i-out.len()))]
            while out.len() < i {
                let k = out.len();
                let time = gap_time(first, t, k - prev, width);
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(between_anchors(a@,prev as int,k as int,i as int,time));
                    assert(filled(a@,k as int,time));
                }
                out.push(time);
            }
            out.push(t);
            prev = i;
        }
        i += 1;
    }
    Some(out)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == (time.is_some() && exists |k:int| 0 < k && k+1 < a.len() && a[k] == time),
    r.is_some() ==> 0 < r.unwrap() && r.unwrap()+1 < a.len() && a[r.unwrap() as int] == time,
    r.is_some() ==> forall |k:int| r.unwrap() < k && k+1 < a.len() ==> a[k] != time))]
pub fn emphasis_anchor(a: &[Option<i64>], time: Option<i64>) -> Option<usize> {
    if time.is_none() || a.len() < 3 {
        return None;
    }
    let mut i = a.len() - 1;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant 1 <= i < a.len(), time.is_some(),
            forall |k:int| i <= k && k+1 < a.len() ==> a[k] != time,
        decreases i))]
    while i > 1 {
        i -= 1;
        if a[i] == time {
            return Some(i);
        }
    }
    None
}

// U45. A mark has its own interval within the retained utterance.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (line_start <= start < end <= line_end &&
        cut_start <= start && end <= cut_end && last_end <= start)))]
pub fn mark_window(
    line_start: i64,
    line_end: i64,
    cut_start: i64,
    cut_end: i64,
    last_end: i64,
    start: i64,
    end: i64,
) -> bool {
    line_start <= start
        && start < end
        && end <= line_end
        && cut_start <= start
        && end <= cut_end
        && last_end <= start
}

// U47. Reserve vertical margins above and below the text after placing
// artwork and chapter decorations. Round inward to a symmetric area.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() <==> (bottom <= 1080 && top+2*padding+2 <= bottom),
    r.is_some() ==> ({
        let (center,h) = r.unwrap();
        &&& h >= 2 && h % 2 == 0
        &&& center == top + (bottom - top) / 2
        &&& top + padding + h / 2 == center
        &&& center + h / 2 + padding <= bottom
        &&& bottom <= center + h / 2 + padding + 1
    })))]
pub fn caption_slot(top: u32, bottom: u32, padding: u32) -> Option<(u32, u32)> {
    if bottom > 1080 || top >= bottom {
        return None;
    }
    let half = (bottom - top) / 2;
    if padding >= half {
        return None;
    }
    Some((top + half, 2 * (half - padding)))
}

// Each pair describes an actual parsed caption span (has fill, has stroke).
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (spans.len()>0 && forall |k:int| 0<=k<spans.len() ==>
        (#[trigger] spans[k]).0 && !spans[k].1)))]
pub fn fill_only(spans: &[(bool, bool)]) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= spans.len(),
            forall |k:int| 0<=k<i ==> (#[trigger] spans[k]).0 && !spans[k].1,
        decreases spans.len()-i))]
    while i < spans.len() {
        if !spans[i].0 || spans[i].1 {
            return false;
        }
        i += 1;
    }
    i != 0
}

// (edge clones per side, start frame, overlap). Neither source window
// can consume another transition, and both pads are cancelled by the overlap.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() <==> (jump && cut >= left && goal >= 2 && left >= 6 && right >= 6),
    r.is_some() ==> ({
        let (half, offset, overlap) = r.unwrap();
        &&& 2 <= half <= goal
        &&& 3 * half <= left && 3 * half <= right
        &&& half == goal || half == left / 3 || half == right / 3
        &&& offset + half == cut
        &&& offset + overlap == cut + half
        &&& cut + half + right + half - overlap == cut + right
    })))]
pub fn dissolve(
    jump: bool,
    cut: usize,
    left: usize,
    right: usize,
    goal: usize,
) -> Option<(usize, usize, usize)> {
    if !jump || cut < left {
        return None;
    }
    let mut half = goal;
    if half > left / 3 {
        half = left / 3;
    }
    if half > right / 3 {
        half = right / 3;
    }
    if half < 2 {
        None
    } else {
        Some((half, cut - half, half * 2))
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Part {
    pub start_ns: i64,
    pub end_ns: i64,
    pub frames: usize,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct CameraJoin {
    pub cut: usize,
    // Clones on either side, first output frame and total overlap.
    pub blend: Option<(usize, usize, usize)>,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn frame_pad(ms:int, n:int, d:int) -> int {
        (ms*n + 500*d)/(1000*d)
    }

    pub open spec fn camera_goal(video:bool, a:int, b:int, n:int, d:int) -> int {
        let gap = if a >= b { a-b } else { b-a };
        let ms = if gap < 250000000 { 100int } else if gap < 5000000000 { 150int }
            else if gap < 15000000000 { 200int } else if gap < 60000000000 { 250int }
            else { 300int };
        if !video || gap == 0 || d <= 0 { 0 } else { frame_pad(ms,n,d) }
    }
}

// Decide the complete camera transition before emitting any filter strings.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures ({
    let goal = camera_goal(video,left.end_ns as int,right.start_ns as int,
        rate.0 as int,rate.1 as int);
    &&& r.is_some() == (left.frames > 0 && base+left.frames <= usize::MAX && goal <= usize::MAX)
    &&& r.is_some() ==> ({
        let j = r.unwrap();
        &&& j.cut == base+left.frames
        &&& j.blend.is_some() == (goal >= 2 && left.frames >= 6 && right.frames >= 6)
        &&& j.blend.is_some() ==> ({
            let (pad,begin,span) = j.blend.unwrap();
            &&& video && left.end_ns != right.start_ns
            &&& 2 <= pad <= goal && 3*pad <= left.frames && 3*pad <= right.frames
            &&& pad == goal || pad == left.frames/3 || pad == right.frames/3
            &&& begin+pad == j.cut && span == 2*pad
            &&& begin+span == j.cut+pad
            &&& j.cut+pad+right.frames+pad-span == base+left.frames+right.frames
        })
    })
})))]
pub fn camera_join(
    base: usize,
    left: &Part,
    right: &Part,
    rate: super::Rate,
    video: bool,
) -> Option<CameraJoin> {
    let delta = left.end_ns as i128 - right.start_ns as i128;
    let gap = if delta < 0 { -delta } else { delta } as u64;
    let (paper, camera) = super::motion::blend_tracks(video, gap);
    let ms = super::motion::half_cut_ms(camera, gap);
    let goal = super::motion::overlap_frames(ms, rate.0, rate.1);
    if paper || goal > usize::MAX as u64 {
        return None;
    }
    let cut = super::extend(base, left.frames)?;
    let blend = dissolve(camera, cut, left.frames, right.frames, goal as usize);
    Some(CameraJoin { cut, blend })
}
