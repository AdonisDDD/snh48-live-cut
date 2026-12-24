#![cfg_attr(verus_keep_ghost, feature(proc_macro_hygiene))]
#![allow(dead_code)]
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// Cargo tracks option_env! in every consumer, even for backdated ZIP entries.
pub const VERSION: &str = "1.0.4";
const _: Option<&str> = option_env!("IDOLCUT_SOURCES");

mod policy;
pub use policy::*;
pub mod alignment;
pub mod art;
// The replace binary imports this exact module. Other Cargo workspaces
// do not need the uploader's Clap or Serde derives.
#[cfg(verus_keep_ghost)]
#[path = "../uploader/amend.rs"]
pub mod amend;
pub mod audio;
pub mod authorization;
#[cfg(verus_keep_ghost)]
pub mod availability;
pub mod boundary;
pub mod calendar;
pub mod cast;
#[cfg(verus_keep_ghost)]
mod checks;
pub mod chunks;
pub mod clock;
pub mod codec;
pub mod cookies;
pub mod cues;
pub mod delivery;
pub mod dialogue;
pub mod director;
pub mod directory;
pub mod editing;
pub mod edition;
pub mod emphasis;
pub mod fields;
pub mod files;
pub mod graph;
pub mod headline;
pub mod journal;
pub mod json;
pub mod listing;
pub mod migration;
pub mod mixing;
pub mod motion;
pub mod names;
pub mod painting;
pub mod pcm;
pub mod playlist;
pub mod probe;
pub mod protocol;
pub mod raw;
#[cfg(verus_keep_ghost)]
pub mod report;
#[cfg(verus_keep_ghost)]
pub mod rulebook;
#[cfg(verus_keep_ghost)]
pub mod ruleflow;
#[cfg(verus_keep_ghost)]
pub mod ruleoutput;
#[cfg(verus_keep_ghost)]
pub mod rulequery;
#[cfg(verus_keep_ghost)]
pub mod schema;
pub mod season;
pub mod session;
#[cfg(verus_keep_ghost)]
pub mod signals;
pub mod signature;
pub mod source;
pub mod sql;
pub mod story;
pub mod topics;
pub mod transaction;
pub mod tree;
pub mod vector;
pub mod viewing;
pub mod wire;

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (ended && !pending && segments > 0)))]
pub fn complete_playlist(ended: bool, pending: bool, segments: usize) -> bool {
    ended && !pending && segments != 0
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    !same_day ==> r == Some(1usize),
    same_day && previous < usize::MAX ==> r.is_some() && r.unwrap() == previous + 1,
    r.is_none() <==> (same_day && previous == usize::MAX)))]
pub fn daily_number(previous: usize, same_day: bool) -> Option<usize> {
    if !same_day {
        Some(1)
    } else if previous == usize::MAX {
        None
    } else {
        Some(previous + 1)
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r <==> (requested && needed)))]
pub fn fetch_media(requested: bool, needed: bool) -> bool {
    requested && needed
}

// Imported media may omit our tag. A conflicting tag always fails.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (same || (manual && !tagged)),
    !manual && r ==> same,
    tagged && !same ==> !r))]
pub fn media_owner(manual: bool, tagged: bool, same: bool) -> bool {
    if tagged || !manual { same } else { true }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RosterAction {
    Reuse,
    Initialize,
    Refresh,
    Reject,
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    (r == RosterAction::Reuse) <==> (populated && !refresh),
    (r == RosterAction::Initialize) <==> (!populated && !refresh),
    (r == RosterAction::Refresh) <==> (populated && refresh),
    (r == RosterAction::Reject) <==> (!populated && refresh)))]
pub fn roster_action(populated: bool, refresh: bool) -> RosterAction {
    if populated {
        if refresh {
            RosterAction::Refresh
        } else {
            RosterAction::Reuse
        }
    } else if refresh {
        RosterAction::Reject
    } else {
        RosterAction::Initialize
    }
}

// Timestamp arithmetic uses a wider signed type even after clock rollback.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (manual || !known || now as int - last as int >= 300)))]
pub fn due(manual: bool, known: bool, now: i64, last: i64) -> bool {
    manual || !known || now as i128 - last as i128 >= 300
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (start >= 0 && start + 50000000 <= end && end <= limit)))]
pub fn valid(start: i64, end: i64, limit: i64) -> bool {
    start >= 0 && end >= start && end <= limit && end - start >= 50_000_000
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r >= 205 * 800, r <= 355 * 800, index <= 150 ==> r == (index + 205) * 800))]
pub fn split(index: usize) -> usize {
    if index <= 150 {
        (index + 205) * 800
    } else {
        205 * 800
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (position > 0 && (position == current || (!repair && position > current)))))]
pub fn waiting(position: usize, current: usize, repair: bool) -> bool {
    position != 0
        && if repair {
            position == current
        } else {
            position >= current
        }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == 0 <==> (pos == 0 || pos >= total || repair),
    r != 0 ==> r == pos + 1 && r <= total))]
pub fn advance(pos: usize, total: usize, repair: bool) -> usize {
    if pos > 0 && pos < total && !repair {
        pos + 1
    } else {
        0
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Publication {
    pub posted: bool,
    pub pending: bool,
    pub public: bool,
    pub visible: bool,
    pub zone: bool,
    pub declaration: bool,
    pub collection: bool,
    pub error: bool,
}

// A creator-side pending receipt permits the next clip. Source deletion
// additionally requires the public view to have confirmed the same post.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (p.posted && (p.pending || (p.public && p.visible)) && p.zone &&
           p.declaration && p.collection && !p.error)))]
pub fn checked(p: &Publication) -> bool {
    p.posted
        && (p.pending || p.public && p.visible)
        && p.zone
        && p.declaration
        && p.collection
        && !p.error
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (discard || (p.posted && p.public && p.visible && p.zone && p.declaration && p.collection && !p.error))))]
pub fn settled(discard: bool, p: Publication) -> bool {
    discard || p.public && p.visible && checked(&p)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ReleaseInput {
    pub discarded: bool,
    pub has_post: bool,
    pub rejected: bool,
    pub decision: bool,
    pub abandoned: bool,
    pub replacement: bool,
    pub current: bool,
}

// A blocked node must also have no outgoing edge. Otherwise release_chain
// could follow that edge to a public successor and bypass an unresolved edit.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.0 == (c.current && c.replacement && c.has_post && c.decision &&
        c.rejected && !p.error && p.posted),
    r.1 == (c.current && !c.replacement && (!c.decision || c.rejected) &&
        ((!c.has_post && c.discarded && !c.decision)
         || (c.has_post && p.posted && !p.error &&
             ((c.rejected && c.decision && c.abandoned) ||
              (!c.rejected && p.public && p.visible && p.zone && p.declaration && p.collection))))),
    !c.current ==> !r.0 && !r.1,
    !(r.0 && r.1)))]
pub fn release_node(p: Publication, c: ReleaseInput) -> (bool, bool) {
    if !c.current || (c.decision && (!c.rejected || !c.has_post)) || (c.has_post && !p.posted) {
        return (false, false);
    }
    if c.replacement {
        return (c.decision && !p.error, false);
    }
    let discard = disposable(
        c.discarded,
        c.has_post,
        c.rejected,
        c.decision && c.abandoned,
        p.error,
    );
    if !c.has_post || c.rejected {
        (false, discard)
    } else {
        (false, settled(false, p))
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Retention {
    pub finished: bool,
    pub active: bool,
    pub keep: bool,
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (job.finished && !job.active && !job.keep && settled && owned && !shared && unchanged && apply)))]
pub fn removable(
    job: &Retention,
    settled: bool,
    owned: bool,
    shared: bool,
    unchanged: bool,
    apply: bool,
) -> bool {
    if job.active || job.keep || shared || !apply {
        false
    } else {
        job.finished && settled && unchanged && owned
    }
}

// The installer seeds user choices only. Never write a category to a new project.
#[cfg(not(verus_keep_ghost))]
pub const INITIAL_POST_CONFIG: &[u8] = br#"{
  "statement": "",
  "copyright": null,
  "source": "",
  "dynamic": "",
  "no_reprint": false,
  "close_reply": false,
  "close_danmu": false
}
"#;

// Older project files can assert the fixed destination, but cannot change it.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == ((zone.is_none() || zone == Some(137i64))
        && (human.is_none() || human == Some(1002i64))),
    r.is_some() ==> r.unwrap() == (137i64, 1002i64)))]
pub fn submission_zone(zone: Option<i64>, human: Option<i64>) -> Option<(i64, i64)> {
    if matches!(zone, None | Some(137)) && matches!(human, None | Some(1002)) {
        Some((137, 1002))
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (r == Some(1i64)) == (choice@ == "自制"@),
    (r == Some(2i64)) == (choice@ == "转载"@),
    r.is_some() == (choice@ == "自制"@ || choice@ == "转载"@)))]
pub fn copyright_choice(choice: &str) -> Option<i64> {
    if choice == "自制" {
        Some(1)
    } else if choice == "转载" {
        Some(2)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (public && zone == 137 && human == 1002 && (statement == 1 || statement == -1))))]
pub fn settings(public: bool, zone: i64, human: i64, statement: i32) -> bool {
    public && zone == 137 && human == 1002 && (statement == 1 || statement == -1)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (review && current && same_version && same_snapshot && same_account && same_seal)))]
pub fn authorize(
    review: bool,
    current: bool,
    same_version: bool,
    same_snapshot: bool,
    same_account: bool,
    same_seal: bool,
) -> bool {
    review && current && same_version && same_snapshot && same_account && same_seal
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (!present || (upgrading && unchanged && !private_file))))]
pub fn replace(present: bool, upgrading: bool, unchanged: bool, private_file: bool) -> bool {
    !present || (upgrading && unchanged && !private_file)
}

// Rendering uses exclusive upper bounds. The sentinel means the interval is empty,
// the offset is outside it, or the corresponding frame count cannot fit usize.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == (base as int + length as int <= usize::MAX as int && local < length),
    r.is_some() ==> r.unwrap() == base + local && base <= r.unwrap() < base + length))]
pub fn frame(base: usize, length: usize, local: usize) -> Option<usize> {
    if length > usize::MAX - base || local >= length {
        None
    } else {
        Some(base + local)
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == (length > 0 && base as int + length as int <= usize::MAX as int),
    r.is_some() ==> r.unwrap() == base + length && r.unwrap() > base))]
pub fn extend(base: usize, length: usize) -> Option<usize> {
    if length == 0 || length > usize::MAX - base {
        None
    } else {
        Some(base + length)
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (line_start <= time && time < line_end),
    line_end <= line_start ==> !r))]
pub fn subtitle(line_start: i64, line_end: i64, time: i64) -> bool {
    line_start <= time && time < line_end
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (w > 0 && h > 0 && x + w <= 1920 && y + h <= 1080)))]
pub fn rectangle(x: usize, y: usize, w: usize, h: usize) -> bool {
    w > 0 && h > 0 && x <= 1920 && y <= 1080 && w <= 1920 - x && h <= 1080 - y
}

// Signals are deliberately not an input: neither a literal match nor its
// absence can authorize publication.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Keyword {
    Clear,
    Warn,
    Skip,
    Collect,
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == Keyword::Clear <==> (!enabled || (complete && reviewed && unrelated)),
    r == Keyword::Warn <==> (enabled && !direct && !(complete && reviewed && unrelated)),
    r == Keyword::Skip <==> (enabled && direct && complete && reviewed && !unrelated),
    r == Keyword::Collect <==> (enabled && direct && (!complete || !reviewed)),
    direct && enabled && r == Keyword::Clear ==> complete && reviewed && unrelated))]
pub fn keyword_action(
    enabled: bool,
    direct: bool,
    reviewed: bool,
    unrelated: bool,
    complete: bool,
) -> Keyword {
    if !enabled || (complete && reviewed && unrelated) {
        Keyword::Clear
    } else if !direct {
        Keyword::Warn
    } else if !complete || !reviewed {
        Keyword::Collect
    } else {
        Keyword::Skip
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (owner == 0 || (member > 0 && owner == member))))]
pub fn keyword_scope(owner: i64, member: i64) -> bool {
    owner == 0 || (owner > 0 && owner == member)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (0 <= start && start <= a && a < b && b <= end),
    r ==> start < end && a >= 0 && b > 0))]
pub fn keyword_interval(start: i64, end: i64, a: i64, b: i64) -> bool {
    0 <= start && start <= a && a < b && b <= end
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (a >= 0 && start >= 0 && a < b && start < end && a < end && start < b),
    b == start || end == a ==> !r))]
pub fn keyword_overlap(a: i64, b: i64, start: i64, end: i64) -> bool {
    a >= 0 && start >= 0 && a < b && start < end && a < end && start < b
}

// A direct run requires a verified roster for every remaining candidate.
// The count is over distinct IDs including the host exactly once.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (known && host_color && colored as int == guests as int + 1),
    !known || !host_color || colored <= guests ==> !r))]
pub fn cast_ready(known: bool, host_color: bool, guests: usize, colored: usize) -> bool {
    known && host_color && colored > 0 && colored - 1 == guests
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (id>0 && (id==host || declared))))]
pub fn speaker_known(id: i64, host: i64, declared: bool) -> bool {
    id > 0 && (id == host || declared)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct DirectMatch {
    pub owner: bool,
    pub config: bool,
    pub output: bool,
}

// A direct run is confined to one explicit request and fresh renders.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (direct && requested && phase == Phase::Review && fresh && !repair &&
        same.owner && same.config && same.output),
    (!same.owner || !same.config || !same.output) ==> !r,
    (!direct || !requested || repair || !fresh) ==> !r))]
pub fn direct_allowed(
    direct: bool,
    requested: bool,
    phase: Phase,
    fresh: bool,
    repair: bool,
    same: DirectMatch,
) -> bool {
    direct
        && requested
        && matches!(phase, Phase::Review)
        && fresh
        && !repair
        && same.owner
        && same.config
        && same.output
}

// The next render must be the immediate successor of a recorded outcome.
// An identified rejection is deferred separately, never counted as verified.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (0 < current <= total &&
       ((current == total && next.is_none()) ||
        (current < total && next == Some((current+1) as usize) && ready)) &&
       ((result.skipped && !result.receipt && !result.verified && !result.rejected) ||
        (!result.skipped && result.receipt && result.verified != result.rejected))),
    r && result.rejected ==> result.receipt && !result.verified && !result.skipped,
    r && next.is_some() ==> current < next.unwrap() <= total,
    r && next.is_none() ==> current == total))]
pub fn continue_run(
    current: usize,
    total: usize,
    next: Option<usize>,
    ready: bool,
    result: ClipOutcome,
) -> bool {
    let phase = if result.skipped {
        Phase::Review
    } else {
        Phase::Posted
    };
    let Some((expected, _)) = outcome(phase, current, total, false, result) else {
        return false;
    };
    match next {
        None => expected == 0,
        Some(n) => ready && expected > 0 && n == expected,
    }
}

// A failed or interrupted render can only move back to ready or forward to review.
// Only an explicit reconciliation may retire a submitting version and return to ready.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Phase {
    Ready,
    Rendering,
    Review,
    Submitting,
    Posted,
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == ((from == Phase::Ready && to == Phase::Rendering) ||
          (from == Phase::Rendering && (to == Phase::Ready || to == Phase::Review)) ||
          (from == Phase::Review && (to == Phase::Ready || to == Phase::Submitting)) ||
          (from == Phase::Submitting && (to == Phase::Posted || (to == Phase::Ready && reconciled && !recorded))) ||
          (from == Phase::Posted && to == Phase::Ready && recorded && checked)),
    from == Phase::Submitting ==> !(r && to == Phase::Review),
    from == Phase::Submitting && !reconciled ==> !(r && to == Phase::Ready),
    from == Phase::Posted && !checked ==> !r))]
pub fn transition(from: Phase, to: Phase, reconciled: bool, recorded: bool, checked: bool) -> bool {
    use Phase::*;
    match (from, to) {
        (Ready, Rendering)
        | (Rendering, Ready | Review)
        | (Review, Ready | Submitting)
        | (Submitting, Posted) => true,
        (Submitting, Ready) => reconciled && !recorded,
        (Posted, Ready) => recorded && checked,
        _ => false,
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (old == member && old > 0 && live_matches && clip_matches && version_matches)))]
pub fn identity(
    old: i64,
    member: i64,
    live_matches: bool,
    clip_matches: bool,
    version_matches: bool,
) -> bool {
    old > 0 && member == old && live_matches && version_matches && clip_matches
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (pos == current && active && pending),
    pos < current ==> !r, pos > current ==> !r))]
pub fn revisable(pos: usize, current: usize, active: bool, pending: bool) -> bool {
    active && pending && pos == current
}

// The palette maintains a dense list of swatch indices, ordered by click.
// Removing an entry shifts its suffix left. Insertion preserves the entire prefix.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == (row < 4 && column < 6),
    r.is_some() ==> r.unwrap() == row * 6 + column && r.unwrap() < 24))]
pub fn swatch(row: usize, column: usize) -> Option<usize> {
    if row < 4 && column < 6 {
        Some(row * 6 + column)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() ==> r.unwrap() < order.len() && order[r.unwrap() as int] == color,
    r.is_none() ==> forall|j:int| 0 <= j < order.len() ==> order[j] != color))]
pub fn rank(order: &[usize], color: usize) -> Option<usize> {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i<=order.len(), forall|j:int| 0<=j<i ==> order[j] != color,
        decreases order.len()-i
    ))]
    while i < order.len() {
        if order[i] == color {
            return Some(i);
        }
        i += 1;
    }
    None
}

#[cfg_attr(verus_keep_ghost, verus_spec(
    requires old(order)@.no_duplicates(), old(order).len() <= 24,
        forall|j:int| 0<=j<old(order).len() ==> old(order)[j] < 24,
    ensures final(order)@.no_duplicates(), final(order).len() <= 24,
        forall|j:int| 0<=j<final(order).len() ==> final(order)[j] < 24,
        color >= 24 ==> final(order)@ == old(order)@,
        old(order)@.contains(color) ==> !final(order)@.contains(color),
        forall|j:int| 0 <= j < old(order).len() && old(order)[j] == color ==> final(order)@ == old(order)@.remove(j),
        old(order).len() == 24 && !old(order)@.contains(color) ==> final(order)@ == old(order)@,
        (color < 24 && !old(order)@.contains(color) && old(order).len() < 24) ==> final(order)@ == old(order)@.push(color)
))]
pub fn toggle(order: &mut Vec<usize>, color: usize) {
    if color >= 24 {
        return;
    }
    if let Some(i) = rank(order, color) {
        order.remove(i);
    } else if order.len() < 24 {
        order.push(color)
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == ((original && present && intact && !absent) || (!original && !present && absent)),
    original && !present ==> !r, present && !intact ==> !r))]
pub fn restore(original: bool, present: bool, intact: bool, absent: bool) -> bool {
    if original {
        present && intact && !absent
    } else {
        !present && absent
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Edit {
    Pending,
    Review,
    Editing,
    Done,
    Skipped,
    Failed,
}

// This table concerns direct job commands. The per-clip cursor and confirmed
// plan amendments are handled separately. No direct job transition is a no-op.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (!active && (
        (to == Edit::Pending && from != Edit::Pending && !open_batch) ||
        (to == Edit::Review && (from == Edit::Pending || from == Edit::Failed)) ||
        (to == Edit::Skipped && (from == Edit::Pending || from == Edit::Review || from == Edit::Failed)))),
    r ==> (to==Edit::Pending || to==Edit::Skipped || to==Edit::Review),
    r ==> from != to,
    (from == Edit::Done || from == Edit::Skipped) && r ==> to == Edit::Pending && !open_batch))]
pub fn change(from: Edit, to: Edit, active: bool, open_batch: bool) -> bool {
    use Edit::*;
    if active {
        return false;
    }
    match (from, to) {
        (Pending, Pending) => false,
        (_, Pending) => !open_batch,
        (Pending | Failed, Review) | (Pending | Review | Failed, Skipped) => true,
        _ => false,
    }
}

// For each existing slot, amendments may reorder only the unprocessed suffix.
// An ordinary revision keeps the ID and may edit the current candidate only.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (pos > 0 && current > 0 && ((amend && pos >= current)
        || (same_id && (same_body || (pos == current && active && pending))))),
    r && pos < current ==> same_id && same_body,
    r && !amend ==> same_id,
    r && !amend && pos != current ==> same_body))]
pub fn retain(
    pos: usize,
    current: usize,
    amend: bool,
    active: bool,
    pending: bool,
    same_id: bool,
    same_body: bool,
) -> bool {
    if pos == 0 || current == 0 {
        return false;
    }
    if amend && pos >= current {
        return true;
    }
    same_id && (same_body || revisable(pos, current, active, pending))
}

// Floor of the ideal sample boundary, including the final exclusive bound.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <= samples,
    bands > 0 && index <= bands ==> r == index as int * samples as int / bands as int,
    bands > 0 && index == bands ==> r == samples,
    bands == 0 || index > bands ==> r == 0))]
pub fn boundary(index: usize, samples: usize, bands: usize) -> usize {
    if bands == 0 || index > bands {
        return 0;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(index <= 18446744073709551615 && samples <= 18446744073709551615);
        assert(index * samples <= 340282366920938463463374607431768211455) by(nonlinear_arith)
            requires index <= 18446744073709551615, samples <= 18446744073709551615;
        assert(index * samples <= samples * bands) by(nonlinear_arith) requires index <= bands;
        vstd::arithmetic::div_mod::lemma_div_is_ordered((index * samples) as int,(samples * bands) as int,bands as int);
        vstd::arithmetic::div_mod::lemma_div_multiples_vanish(samples as int,bands as int);
        assert(bands * samples == samples * bands) by(nonlinear_arith);
        assert((samples*bands) as int / bands as int == samples);
        assert((index*samples) as int / bands as int <= samples);
    }
    let n = index as u128 * samples as u128;
    (n / bands as u128) as usize
}

// UIDs stay textual. Do not narrow 20-digit platform identifiers to u64.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (0 < bytes.len() <= 20 && bytes[0] != 48 &&
        (forall |i:int| 0 <= i < bytes.len() ==> 48 <= (#[trigger] bytes[i]) <= 57))))]
pub fn identifier(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > 20 || bytes[0] == 48 {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant i <= bytes.len(), forall |j:int| 0 <= j < i ==> 48 <= (#[trigger] bytes[j]) <= 57,
        decreases bytes.len() - i
    ))]
    while i < bytes.len() {
        if bytes[i] < 48 || bytes[i] > 57 {
            return false;
        }
        i += 1;
    }
    true
}

// Only the requested member may re-register an existing recording.
// A historical row with a NULL owner must be reconciled before registration.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (member > 0 && (!prior.is_some() || prior == Some(Some(member))))))]
pub fn register(member: i64, prior: Option<Option<i64>>) -> bool {
    if member <= 0 {
        return false;
    }
    match prior {
        None => true,
        Some(None) => false,
        Some(Some(id)) => id == member,
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    percent <= 100 ==> r == (color as int * (100 - percent as int) + background as int * percent as int) / 100,
    percent > 100 ==> r == background,
    r <= 255))]
pub fn tint(color: u8, background: u8, percent: u8) -> u32 {
    if percent > 100 {
        return background as u32;
    }
    let p = percent as u32;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(color * (100-p) <= 25500 && background * p <= 25500) by(nonlinear_arith)
            requires p <= 100, color <= 255, background <= 255;
    }
    let a = color as u32 * (100 - p);
    let b = background as u32 * p;
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(a + b <= 25500) by (nonlinear_arith) requires a == color * (100 - p), b == background * p,
            color <= 255, background <= 255, p <= 100;
    }
    (a + b) / 100
}

// Consecutive integral boundaries define a half-open waveform bin. Empty
// bins are legal when there are fewer samples than display columns.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.0 <= r.1 <= samples,
    index >= bands ==> r == (0usize,0usize),
    index < bands ==> r.0 == index as int * samples as int / bands as int &&
        r.1 == (index as int+1)* samples as int / bands as int))]
pub fn bin(index: usize, samples: usize, bands: usize) -> (usize, usize) {
    if index >= bands {
        return (0, 0);
    }
    let a = boundary(index, samples, bands);
    let b = boundary(index + 1, samples, bands);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(index*samples <= (index+1)*samples) by(nonlinear_arith);
        vstd::arithmetic::div_mod::lemma_div_is_ordered(index as int * samples as int,(index as int+1)*samples as int,bands as int);
    }
    (a, b)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (known && same_job && same_files && complete),
 !known || !same_files ==> !r))]
pub fn recover_output(known: bool, same_job: bool, same_files: bool, complete: bool) -> bool {
    known && same_job && same_files && complete
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (current>0 && current==owner && !foreign),
 current!=owner ==> !r))]
pub fn cleanup_scope(current: i64, owner: i64, foreign: bool) -> bool {
    current > 0 && current == owner && !foreign
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (sealed && binding==approved && !consumed && !has_receipt),
 consumed || binding!=approved ==> !r))]
pub fn authorize_attempt(
    sealed: bool,
    binding: i64,
    approved: i64,
    consumed: bool,
    has_receipt: bool,
) -> bool {
    sealed && binding == approved && !consumed && !has_receipt
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (submitting && !recorded && owner_ok && evidence && decision),
 !evidence || !decision ==> !r))]
pub fn reconcile_attempt(
    submitting: bool,
    recorded: bool,
    owner_ok: bool,
    evidence: bool,
    decision: bool,
) -> bool {
    submitting && !recorded && owner_ok && evidence && decision
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn terminal(graph:Seq<(bool,Option<usize>)>,at:usize,fuel:nat)->bool
        decreases fuel
    {
        if fuel==0 || at>=graph.len(){false}
        else if graph[at as int].1.is_none(){graph[at as int].0}
        else {terminal(graph,graph[at as int].1.unwrap(),(fuel-1) as nat)}
    }
}
// Following at most n nodes in an n-node functional graph rejects cycles,
// missing targets and empty chains. Only a settled terminal permits release.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
 r == terminal(graph@,start,graph.len() as nat),
 start>=graph.len() ==> !r))]
pub fn release_chain(graph: &[(bool, Option<usize>)], start: usize) -> bool {
    let mut at = start;
    let mut left = graph.len();
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant terminal(graph@,start,graph.len() as nat)==terminal(graph@,at,left as nat),
        decreases left
    ))]
    while left > 0 {
        if at >= graph.len() {
            return false;
        }
        match graph[at].1 {
            None => return graph[at].0,
            Some(next) => {
                at = next;
                left -= 1;
            }
        }
    }
    false
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == ((!has_post && discarded) || (has_post && rejected && !error && abandoned)),
    error && has_post ==> !r))]
pub fn disposable(
    discarded: bool,
    has_post: bool,
    rejected: bool,
    abandoned: bool,
    error: bool,
) -> bool {
    if has_post {
        rejected && !error && abandoned
    } else {
        discarded
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r.0 == (manual || !known || now as int - last as int >= 300),
 r.1 == (!manual && (!known || now as int - last as int >= 300)),
 manual ==> (r.0 && !r.1)))]
pub fn query_schedule(manual: bool, known: bool, now: i64, last: i64) -> (bool, bool) {
    let run = due(manual, known, now, last);
    (run, run && !manual)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (identity && (pending || (published && visible)) && zone && statement && target),
 !identity || !statement || !zone || (!pending && !published) ==> !r))]
pub fn collection_action(
    identity: bool,
    pending: bool,
    published: bool,
    visible: bool,
    zone: bool,
    statement: bool,
    target: bool,
) -> bool {
    identity && (pending || (published && visible)) && zone && statement && target
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (previous>0 && date>=previous && count>0 && count==actual && exact)))]
pub fn roster_update(previous: i64, date: i64, count: usize, actual: usize, exact: bool) -> bool {
    previous > 0 && date >= previous && count > 0 && count == actual && exact
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (fingerprint && same_output && complete),
 !fingerprint || !complete ==> !r))]
pub fn reusable_transcript(fingerprint: bool, same_output: bool, complete: bool) -> bool {
    fingerprint && same_output && complete
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (missing && (pending || failed) && !done && !skipped),
 done || skipped ==> !r))]
pub fn needs_download(
    missing: bool,
    pending: bool,
    failed: bool,
    done: bool,
    skipped: bool,
) -> bool {
    missing && (pending || failed) && !done && !skipped
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r.is_some() == (v>=0 && d<10 && v as int *10+d as int<=i64::MAX as int),
 r.is_some() ==> r.unwrap()==v as int*10+d as int))]
pub fn time_digit(v: i64, d: u8) -> Option<i64> {
    if v < 0 || d >= 10 || v > (i64::MAX - d as i64) / 10 {
        None
    } else {
        Some(v * 10 + d as i64)
    }
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (line>0 && line<=len && version && review && same_clip),
 r ==> line-1<len))]
pub fn patch_allowed(
    line: usize,
    len: usize,
    version: bool,
    review: bool,
    same_clip: bool,
) -> bool {
    line > 0 && line <= len && version && review && same_clip
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (w>0 && h>0 && x+w<=1920 && y+h<=1080 && x%2==0 && y%2==0 && w%2==0 && h%2==0)))]
pub fn video_rect(x: usize, y: usize, w: usize, h: usize) -> bool {
    rectangle(x, y, w, h) && x % 2 + y % 2 + w % 2 + h % 2 == 0
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (a>=0 && b>a && a>=prior && b<=limit)))]
pub fn caption_range(a: i64, b: i64, prior: i64, limit: i64) -> bool {
    a >= 0 && a < b && a >= prior && b <= limit
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (before || (recorded && after)), !before && !recorded ==> !r,
    !before && !after ==> !r))]
pub fn recovery_safe(before: bool, recorded: bool, after: bool) -> bool {
    before || (recorded && after)
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == (v>=0 && v<=2)))]
pub fn readable_schema(v: i64) -> bool {
    v == 0 || v == 1 || v == 2
}

// A page needs an explicit ending or a continuation cursor. A short list
// alone cannot establish a negative answer, even when no rows were returned.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (cursor == Some(true) && more != Some(false)
       || cursor == Some(false) && more != Some(true)
       || cursor == None::<bool> && more == Some(false)),
    cursor.is_none() && more.is_none() ==> !r,
    more == Some(true) && r ==> cursor == Some(true)))]
pub fn replay_page(cursor: Option<bool>, more: Option<bool>) -> bool {
    match cursor {
        Some(true) => more != Some(false),
        Some(false) => more != Some(true),
        None => more == Some(false),
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    !complete ==> r.is_none(),
    complete ==> r == Some((video>0 || radio>0, video>0, radio>0))))]
pub fn replay_presence(complete: bool, video: usize, radio: usize) -> Option<(bool, bool, bool)> {
    if complete {
        Some((video != 0 || radio != 0, video != 0, radio != 0))
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r.0 == done, r.1 == (!done && skipped), !(r.0 && r.1)))]
pub fn processed(done: bool, skipped: bool) -> (bool, bool) {
    (done, !done && skipped)
}
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
 r == (phase!=Phase::Ready), phase==Phase::Submitting ==> r))]
pub fn current_version(phase: Phase) -> bool {
    !matches!(phase, Phase::Ready)
}

// Positional base-10 interpretation with an absorbing invalid/overflow state.
// JSON tokenization remains at the adapter boundary. nanoseconds handles the scale.
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn decimal_value(digits:Seq<u8>,n:nat)->int
        decreases n
    {
        if n==0 {0} else {
            let x=decimal_value(digits,(n-1) as nat);
            let d=digits[n-1] as int-48;
            if x<0 || d<0 || d>9 || 10*x+d>i64::MAX as int {-1} else {10*x+d}
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
 r.is_some() == (digits.len()>0 && decimal_value(digits@,digits.len() as nat)>=0),
 r.is_some() ==> r.unwrap() as int == decimal_value(digits@,digits.len() as nat)))]
pub fn decimal(digits: &[u8]) -> Option<i64> {
    if digits.is_empty() {
        return None;
    }
    let mut i = 0usize;
    let mut value = 0i64;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=digits.len(), value as int==decimal_value(digits@,i as nat),
        decreases digits.len()-i
    ))]
    while i < digits.len() {
        let d = digits[i];
        #[cfg(verus_keep_ghost)]
        proof! {assert(decimal_value(digits@,(i+1) as nat)=={
            let digit=digits[i as int] as int-48;
            if value<0 || digit<0 || digit>9 || 10*value+digit>i64::MAX as int {-1int} else {10*value+digit}
        });}
        value = if d < 48 {
            -1
        } else {
            time_digit(value, d - 48).unwrap_or(-1)
        };
        i += 1;
    }
    if value < 0 { None } else { Some(value) }
}

// U53. Plan member IDs are canonical positive i64 strings, unlike platform UIDs.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (member > 0 && 0 < digits.len() <= 20 && digits[0] != 48 &&
        (forall |i:int| 0 <= i < digits.len() ==> 48 <= (#[trigger] digits[i]) <= 57) &&
        decimal_value(digits@, digits.len() as nat) == member as int),
    decimal_value(digits@, digits.len() as nat) < 0 ==> !r))]
pub fn plan_member(digits: &[u8], member: i64) -> bool {
    member > 0 && identifier(digits) && decimal(digits) == Some(member)
}

// A splice may round to one frame. Clamp its sample to the half-open part.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.is_some()==(start>=0 && end>start && offset>=0 && local<count),
    r.is_some() ==> start<=r.unwrap()<end,
    r.is_some() ==> r.unwrap() == (if start+offset < end {start+offset} else {end-1})
))]
pub fn source_time(start: i64, end: i64, offset: i64, local: usize, count: usize) -> Option<i64> {
    if start < 0 || end <= start || offset < 0 || local >= count {
        return None;
    }
    if offset < end - start {
        Some(start + offset)
    } else {
        Some(end - 1)
    }
}

// SQL supplies the ordered rows. Verify the entire prefix and unprocessed suffix,
// including the single editable slot in a repair, before replacing any row.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
 r == (current>0 && (forall |j:int| 0<=j<slots.len() ==>
   ((#[trigger] slots[j]).0==j+1 && (if (if repair {j+1==current} else {j+1>=current}) {slots[j].1} else {slots[j].2}))))))]
pub fn candidate_order(slots: &[(usize, bool, bool)], current: usize, repair: bool) -> bool {
    if current == 0 {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
       invariant i<=slots.len(),forall |j:int| 0<=j<i ==>
         ((#[trigger] slots[j]).0==j+1 && (if (if repair {j+1==current} else {j+1>=current}) {slots[j].1} else {slots[j].2})),
       decreases slots.len()-i
    ))]
    while i < slots.len() {
        let (pos, pending, finished) = slots[i];
        if pos != i + 1
            || !(if waiting(pos, current, repair) {
                pending
            } else {
                finished
            })
        {
            return false;
        }
        i += 1;
    }
    true
}

// Scores use the ordered bit representation of non-negative finite f64 values.
// The caller computes energies; ties must choose the earliest window.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(scores.len()>0),
    r.is_some()==>r.unwrap()<scores.len(),
    r.is_some()==>(forall |i:int| 0<=i<scores.len()==>scores[r.unwrap() as int] <= #[trigger] scores[i]),
    r.is_some()==>(forall |i:int| 0<=i<r.unwrap()==>scores[r.unwrap() as int] < #[trigger] scores[i])
))]
pub fn earliest_minimum(scores: &[u64]) -> Option<usize> {
    if scores.is_empty() {
        return None;
    }
    let mut best = 0usize;
    let mut i = 1usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant best<i<=scores.len(),
          forall |j:int| 0<=j<i ==> scores[best as int] <= #[trigger] scores[j],
          forall |j:int| 0<=j<best ==> scores[best as int] < #[trigger] scores[j],
        decreases scores.len()-i
    ))]
    while i < scores.len() {
        if scores[i] < scores[best] {
            best = i;
        }
        i += 1;
    }
    Some(best)
}

// The full 18 s buffer contains 160 energy blocks after the 10 s prefix.
// Ten-block sliding windows yield exactly 151 possible cuts.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == ((samples < 288000 && scores.len() == 0) ||
        (samples == 288000 && scores.len() == 151)),
    r.is_some() ==> r.unwrap() <= samples,
    r.is_some() && samples < 288000 ==> r.unwrap() == samples,
    r.is_some() && samples == 288000 ==> ({
        let k = r.unwrap() / 800 - 205;
        &&& 0 <= k < 151
        &&& r.unwrap() == (k + 205) * 800
        &&& forall |i:int| 0 <= i < 151 ==> scores[k] <= #[trigger] scores[i]
        &&& forall |i:int| 0 <= i < k ==> scores[k] < #[trigger] scores[i]
    })))]
pub fn speech_cut(samples: usize, scores: &[u64]) -> Option<usize> {
    if samples < 288000 && scores.is_empty() {
        return Some(samples);
    }
    if samples != 288000 || scores.len() != 151 {
        return None;
    }
    let best = earliest_minimum(scores).unwrap();
    Some(split(best))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(used<=576000 && used%2==0 && len>0 && len*2<=used && start+len<=u64::MAX),
    r.is_some()==>r.unwrap().0==start+len && r.unwrap().1+len*2==used && r.unwrap().1<used
))]
pub fn pcm_advance(start: u64, len: usize, used: usize) -> Option<(u64, usize)> {
    if used > 576000 || used % 2 == 1 || len == 0 || len > used / 2 || start > u64::MAX - len as u64
    {
        None
    } else {
        Some((start + len as u64, used - len * 2))
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
 r == (supplied.is_some() && supplied.unwrap()@==expected@ && expected.len()==64)))]
pub fn preview_matches(supplied: Option<&[u8]>, expected: &[u8]) -> bool {
    let Some(key) = supplied else {
        return false;
    };
    expected.len() == 64 && editing::same_bytes(key, expected)
}
