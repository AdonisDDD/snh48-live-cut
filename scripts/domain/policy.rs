//! Policy decisions used by the adapters. Inputs are observations, never permissions.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

// The source interval and the output clock are independent. FFmpeg is passed
// only complete microseconds inside [a,b), even at fractional frame rates.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() <==> (a >= 0 && a + 50000000 <= b),
    r.is_some() ==> 0 <= r.unwrap().0 && r.unwrap().1 > 0 &&
        a <= r.unwrap().0 * 1000 < a + 1000 &&
        b - 1000 < (r.unwrap().0 + r.unwrap().1) * 1000 <= b))]
pub fn media_window(a: i64, b: i64) -> Option<(i64, i64)> {
    if !super::valid(a, b, i64::MAX) {
        return None;
    }
    let start = (a + 999) / 1000;
    Some((start, b / 1000 - start))
}

// Round the quotient and remainder of duration * fps. Halfway ties go
// to even, with a minimum of one frame and no saturation on overflow.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some() <==> (rem<den && (q<usize::MAX ||
        2*rem<den || (2*rem==den && q%2==0))),
    r.is_some() ==> r.unwrap()>=1,
    r.is_some() && q==0 ==> r.unwrap()==1,
    r.is_some() && q>0 ==> r.unwrap()==q+
        (if 2*rem>den || (2*rem==den && q%2==1) {1int} else {0int})))]
pub fn round_frames(q: usize, rem: u64, den: u64) -> Option<usize> {
    if rem >= den {
        return None;
    }
    let up = rem > den - rem || (rem == den - rem && q % 2 == 1);
    if q == 0 {
        Some(1)
    } else if up {
        q.checked_add(1)
    } else {
        Some(q)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.is_some() <==> (ordinal>0 && ordinal<=count+1),
    r.is_some() ==> r.unwrap()+1==ordinal && r.unwrap()<=count))]
pub fn completed_prefix(ordinal: usize, count: usize) -> Option<usize> {
    if ordinal > 0 && ordinal - 1 <= count {
        Some(ordinal - 1)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (member && live && clip && signature && index>0 && index<=total)))]
pub fn review_target(
    member: bool,
    live: bool,
    clip: bool,
    signature: bool,
    index: usize,
    total: usize,
) -> bool {
    member && live && clip && signature && index > 0 && index <= total
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (radio || (at.is_some() && 0 <= at.unwrap() < duration))))]
pub fn cover_valid(radio: bool, at: Option<i64>, duration: i64) -> bool {
    radio
        || match at {
            Some(t) => t >= 0 && t < duration,
            None => false,
        }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (!named || resolved || (!explicit && !automatic)),
    named && automatic && r ==> resolved))]
pub fn scene_allowed(named: bool, resolved: bool, explicit: bool, automatic: bool) -> bool {
    !named || resolved || (!explicit && !automatic)
}

// Brighten only the foreground on the dark template. The supporting
// swatch in the background stays unchanged.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (299*red+587*green+114*blue < 150000)))]
pub fn dark(red: u8, green: u8, blue: u8) -> bool {
    299 * red as u32 + 587 * green as u32 + 114 * (blue as u32) < 150000
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (declared && host > 0 && (forall |i:int| 0<=i<guests.len() ==>
        (#[trigger] guests[i])>0 && guests[i]!=host) &&
        (forall |i:int,j:int| 0<=i && j==i+1 && j<guests.len() ==> guests[i]<guests[j]))))]
pub fn declared_cast(host: i64, declared: bool, guests: &[i64]) -> bool {
    if !declared || host <= 0 {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=guests.len(), forall |j:int| 0<=j<i ==>
            (#[trigger] guests[j])>0 && guests[j]!=host,
            forall |j:int,k:int| 0<=j && k==j+1 && k<i ==> guests[j]<guests[k],
        decreases guests.len()-i))]
    while i < guests.len() {
        if guests[i] <= 0 || guests[i] == host || (i > 0 && guests[i - 1] >= guests[i]) {
            return false;
        }
        i += 1;
    }
    true
}

// Both lists are produced in member-ID order, with the host included.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r <==> (known && host_color && expected.len()>0 && expected@ == colored@),
    r ==> forall |i:int| 0<=i<expected.len() ==> expected[i]==colored[i]))]
pub fn same_cast(known: bool, host_color: bool, expected: &[i64], colored: &[i64]) -> bool {
    if expected.is_empty()
        || !super::cast_ready(known, host_color, expected.len() - 1, colored.len())
    {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=expected.len(), expected.len()==colored.len(),
          forall |j:int| 0<=j<i ==> expected[j]==colored[j],
        decreases expected.len()-i))]
    while i < expected.len() {
        if expected[i] != colored[i] {
            return false;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(expected@ =~= colored@);}
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r <==> (first>0 && first<=total && checks.len()==total-first+1 &&
        (forall |i:int| 0<=i<checks.len() ==> (#[trigger] checks[i]).0 == first+i &&
        checks[i].1 && checks[i].2 && checks[i].3))))]
pub fn remaining_ready(first: usize, total: usize, checks: &[(usize, bool, bool, bool)]) -> bool {
    if first == 0 || first > total || checks.len() != total - first + 1 {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=checks.len(), first>0,first<=total, checks.len()==total-first+1,
        forall |j:int| 0<=j<i ==> (#[trigger] checks[j]).0==first+j && checks[j].1 && checks[j].2 && checks[j].3,
        decreases checks.len()-i))]
    while i < checks.len() {
        let (no, cast, scene, topics) = checks[i];
        if no != first + i || !cast || !scene || !topics {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Task {
    Single,
    Local,
    Review,
    Direct,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    (r == Some(Task::Single)) <==> (local && single && !requested),
    (r == Some(Task::Local)) <==> (local && !single && !requested),
    (r == Some(Task::Review)) <==> (!local && !single && !requested && serial != direct),
    (r == Some(Task::Direct)) <==> (!local && !single && requested && direct && !serial),
    local ==> r != Some(Task::Direct) && r != Some(Task::Review)))]
pub fn task(
    local: bool,
    single: bool,
    serial: bool,
    direct: bool,
    requested: bool,
) -> Option<Task> {
    if local {
        if requested {
            None
        } else if single {
            Some(Task::Single)
        } else {
            Some(Task::Local)
        }
    } else if single || serial == direct {
        None
    } else if !requested {
        Some(Task::Review)
    } else if direct {
        Some(Task::Direct)
    } else {
        None
    }
}

// Resolve exact names and aliases against a table of row matches. Ambiguous
// rows are rejected even when their printed colors are the same.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.is_some() <==> (exists |j:int| 0<=j<matches.len() && matches[j] &&
        (forall |k:int| 0<=k<matches.len() && matches[k] ==> k==j)),
    r.is_some() ==> r.unwrap()<matches.len() && matches[r.unwrap() as int] &&
        (forall |j:int| 0<=j<matches.len() && matches[j] ==> j==r.unwrap())))]
pub fn unique_match(matches: &[bool]) -> Option<usize> {
    let mut i = 0usize;
    let mut hit = None;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=matches.len(),
          hit.is_some() ==> hit.unwrap()<i && matches[hit.unwrap() as int],
          forall |j:int| 0<=j<i && matches[j] ==> hit.is_some() && hit.unwrap()==j,
        decreases matches.len()-i))]
    while i < matches.len() {
        if matches[i] {
            if hit.is_some() {
                return None;
            }
            hit = Some(i);
        }
        i += 1;
    }
    hit
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r <==> (0<order.len()<=24 && (forall |i:int| 0<=i<order.len() ==> order[i]<24)
            && order@.no_duplicates())))]
pub fn palette_valid(order: &[usize]) -> bool {
    if order.is_empty() || order.len() > 24 {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
      invariant i<=order.len(),
        forall |j:int| 0<=j<i ==> order[j]<24,
        forall |j:int,k:int| 0<=j<k<i ==> order[j]!=order[k],
      decreases order.len()-i))]
    while i < order.len() {
        if order[i] >= 24 {
            return false;
        }
        let mut j = 0usize;
        #[cfg_attr(verus_keep_ghost,verus_spec(
            invariant j<=i, i<order.len(),forall |k:int| 0<=k<j ==> order[k]!=order[i as int],
            decreases i-j))]
        while j < i {
            if order[j] == order[i] {
                return false;
            }
            j += 1;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (owner>0 && owner==target && matches==1 && !exists)))]
pub fn import_member(owner: i64, target: i64, matches: usize, exists: bool) -> bool {
    owner > 0 && owner == target && matches == 1 && !exists
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (owner>0 && owner==target && changes==1 && expected && other_unchanged),
    owner!=target || !other_unchanged ==> !r))]
pub fn member_write(
    owner: i64,
    target: i64,
    changes: usize,
    expected: bool,
    other_unchanged: bool,
) -> bool {
    owner > 0 && owner == target && changes == 1 && expected && other_unchanged
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (target>0 && (switch || active==Some(target))),
    !switch && r ==> active==Some(target)))]
pub fn update_host(target: i64, active: Option<i64>, switch: bool) -> bool {
    target > 0 && (switch || active == Some(target))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r == (reason && unique && ((clear && !flagged && topics==0) ||
        (flagged && !clear && topics>0)))))]
pub fn review_decision(
    clear: bool,
    flagged: bool,
    topics: usize,
    unique: bool,
    reason: bool,
) -> bool {
    reason && unique && clear != flagged && clear == (topics == 0)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (member>0 && member==actual && same_kind && defaults==1 && selected)))]
pub fn default_design(
    member: i64,
    actual: i64,
    same_kind: bool,
    defaults: usize,
    selected: bool,
) -> bool {
    member > 0 && member == actual && same_kind && defaults == 1 && selected
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (requested && (!previous || renewed ||
        (owner && epoch && config && target && plan && inputs))),
    previous && !renewed && r ==> owner && epoch && config && target && plan && inputs))]
pub fn resume_scope(
    requested: bool,
    previous: bool,
    renewed: bool,
    owner: bool,
    epoch: bool,
    config: bool,
    target: bool,
    plan: bool,
    inputs: bool,
) -> bool {
    requested && (!previous || renewed || (owner && epoch && config && target && plan && inputs))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (registered && same_job && same_package && same_inputs && same_clip),
    r ==> same_package && same_inputs && same_clip))]
pub fn output_current(
    registered: bool,
    same_job: bool,
    same_package: bool,
    same_inputs: bool,
    same_clip: bool,
) -> bool {
    super::recover_output(registered, same_job, same_package, same_inputs) && same_clip
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (transcript && source && rules && clip && visuals && title && cast)))]
pub fn review_current(
    transcript: bool,
    source: bool,
    rules: bool,
    clip: bool,
    visuals: bool,
    title: bool,
    cast: bool,
) -> bool {
    transcript && source && rules && clip && visuals && title && cast
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures r == (canonical || !requires_context || found)))]
pub fn alias_allowed(canonical: bool, requires_context: bool, found: bool) -> bool {
    canonical || !requires_context || found
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r <==> (words>0 && words==times.len() && exact && 0<=start && start<end &&
        (forall |i:int| 0<=i<times.len() ==> start<=(#[trigger] times[i])<end) &&
        (forall |i:int,j:int| 0<=i && j==i+1 && j<times.len() ==> times[i]<times[j]))))]
pub fn aligned(words: usize, times: &[i64], exact: bool, start: i64, end: i64) -> bool {
    if words == 0 || words != times.len() || !exact || start < 0 || start >= end {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=times.len(),start>=0,start<end,
          forall |j:int| 0<=j<i ==> start<=(#[trigger] times[j])<end,
          forall |j:int,k:int| 0<=j && k==j+1 && k<i ==> times[j]<times[k],
        decreases times.len()-i))]
    while i < times.len() {
        if !super::keyword_interval(start, end, times[i], end)
            || (i > 0 && times[i - 1] >= times[i])
        {
            return false;
        }
        i += 1;
    }
    true
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures r == (!closed && files && source && plan && inputs && topics)))]
pub fn local_review(
    closed: bool,
    files: bool,
    source: bool,
    plan: bool,
    inputs: bool,
    topics: bool,
) -> bool {
    !closed && files && source && plan && inputs && topics
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures r == (!rendered || same), rendered && !same ==> !r))]
pub fn resume_item(rendered: bool, same: bool) -> bool {
    !rendered || same
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures r == (!closed && (!done || !reviewed))))]
pub fn dependency(closed: bool, done: bool, reviewed: bool) -> bool {
    !closed && (!done || !reviewed)
}

use super::Phase;
// A rejected post is terminal for this pass, but never contributes a success.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.is_some() <==> (0<pos<=total && (
       (phase==Phase::Review && skipped && !receipt && !verified && !rejected)
       || (phase==Phase::Posted && !skipped && receipt && verified!=rejected))),
    r.is_some() ==> (r.unwrap().1==verified &&
        (r.unwrap().0==0 <==> (repair || pos==total)) &&
        (r.unwrap().0>0 ==> r.unwrap().0==pos+1 && r.unwrap().0<=total)),
    rejected && r.is_some() ==> !r.unwrap().1))]
pub fn outcome(
    phase: Phase,
    pos: usize,
    total: usize,
    repair: bool,
    skipped: bool,
    receipt: bool,
    verified: bool,
    rejected: bool,
) -> Option<(usize, bool)> {
    if pos == 0 || pos > total {
        return None;
    }
    match phase {
        Phase::Review if skipped && !receipt && !verified && !rejected => (),
        Phase::Posted if !skipped && receipt && verified != rejected => (),
        _ => return None,
    }
    Some((super::advance(pos, total, repair), verified))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.0 == (identity && public && !pending && !rejected && visible && zone && declaration),
    r.1 == (identity && rejected && !pending && !public),
    r.2 == (identity && pending && !public && !rejected && zone && declaration),
    !identity || pending || rejected ==> !r.0,
    r.1 ==> !r.0 && !r.2))]
pub fn audit_result(
    identity: bool,
    pending: bool,
    public: bool,
    rejected: bool,
    visible: bool,
    zone: bool,
    declaration: bool,
) -> (bool, bool, bool) {
    let ok = identity && zone && declaration;
    (
        ok && public && !pending && !rejected && visible,
        identity && rejected && !pending && !public,
        ok && pending && !public && !rejected,
    )
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (awaiting && !assigned && eligible && first)))]
pub fn remind(awaiting: bool, assigned: bool, eligible: bool, first: bool) -> bool {
    awaiting && !assigned && eligible && first
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (same_uid && same_member && same_batch && awaiting && target && !done)))]
pub fn fill_scope(
    same_uid: bool,
    same_member: bool,
    same_batch: bool,
    awaiting: bool,
    target: bool,
    done: bool,
) -> bool {
    same_uid && same_member && same_batch && awaiting && target && !done
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (phase==Phase::Submitting && !exists && pending_attempt && same_owner && same_version)))]
pub fn record_receipt(
    phase: Phase,
    exists: bool,
    pending_attempt: bool,
    same_owner: bool,
    same_version: bool,
) -> bool {
    matches!(phase, Phase::Submitting) && !exists && pending_attempt && same_owner && same_version
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (existing && !has_aid && same_bv && same_owner && same_title && same_aid)))]
pub fn recover_aid(
    existing: bool,
    has_aid: bool,
    same_bv: bool,
    same_owner: bool,
    same_title: bool,
    same_aid: bool,
) -> bool {
    existing && !has_aid && same_bv && same_owner && same_title && same_aid
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r <==> (text.len()>0 && (forall |i:int| 0<=i<text.len() ==> 33 <= (#[trigger] text[i]) <= 126))))]
pub fn credential_text(text: &[u8]) -> bool {
    if text.is_empty() {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant i<=text.len(), forall |j:int| 0<=j<i ==> 33 <= (#[trigger] text[j]) <= 126,
        decreases text.len()-i))]
    while i < text.len() {
        if text[i] < 33 || text[i] > 126 {
            return false;
        }
        i += 1;
    }
    true
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (existing && !local && !shipped && present && (same_previous || recognized))))]
pub fn retire(
    existing: bool,
    local: bool,
    shipped: bool,
    present: bool,
    same_previous: bool,
    recognized: bool,
) -> bool {
    existing && !local && !shipped && present && (same_previous || recognized)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (registered && same_task && in_preview && (!present || unchanged))))]
pub fn preview_owned(
    registered: bool,
    same_task: bool,
    in_preview: bool,
    present: bool,
    unchanged: bool,
) -> bool {
    registered && same_task && in_preview && (!present || unchanged)
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.is_some() == (frames>0 && boundary>0 && boundary<=frames),
    r.is_some() ==> r.unwrap().0==boundary-1 && r.unwrap().0<frames &&
       (r.unwrap().1.is_some() <==> boundary<frames) &&
       (r.unwrap().1.is_some() ==> r.unwrap().1.unwrap()==boundary)))]
pub fn cut_frames(boundary: usize, frames: usize) -> Option<(usize, Option<usize>)> {
    if boundary == 0 || boundary > frames {
        None
    } else {
        Some((
            boundary - 1,
            if boundary < frames {
                Some(boundary)
            } else {
                None
            },
        ))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (owner>0 && owner==incoming && time && kind && duration && !manual)))]
pub fn replay_consistent(
    owner: i64,
    incoming: i64,
    time: bool,
    kind: bool,
    duration: bool,
    manual: bool,
) -> bool {
    owner > 0 && owner == incoming && time && kind && duration && !manual
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    (r==0) <==> ok, (r==3) <==> (!ok && unknown),
    (r==2) <==> (!ok && !unknown && needs_input),
    (r==1) <==> (!ok && !unknown && !needs_input),r<=3))]
pub fn exit_code(ok: bool, unknown: bool, needs_input: bool) -> i32 {
    if ok {
        0
    } else if unknown {
        3
    } else if needs_input {
        2
    } else {
        1
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Next {
    Reconcile,
    Audit,
    Recover,
    Revise,
    Review,
    Seal,
    Cleanup,
    Source,
    Render,
    Analyze,
    Inspect,
    Resolve,
    Closed,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    (r==Next::Reconcile) <==> phase==Phase::Submitting,
    (r==Next::Audit) <==> phase==Phase::Posted,
    (r==Next::Recover) <==> phase==Phase::Rendering,
    (r==Next::Revise) <==> (phase==Phase::Review && sealed && !valid),
    (r==Next::Review) <==> (phase==Phase::Review && sealed && valid),
    (r==Next::Seal) <==> (phase==Phase::Review && !sealed),
    (r==Next::Cleanup) <==> (phase==Phase::Ready && done),
    (r==Next::Source) <==> (phase==Phase::Ready && !done && !available),
    (r==Next::Render) <==> (phase==Phase::Ready && !done && available && plan),
    (r==Next::Analyze) <==> (phase==Phase::Ready && !done && available && !plan)))]
pub fn queue_next(
    phase: Phase,
    sealed: bool,
    valid: bool,
    done: bool,
    available: bool,
    plan: bool,
) -> Next {
    match phase {
        Phase::Submitting => Next::Reconcile,
        Phase::Posted => Next::Audit,
        Phase::Rendering => Next::Recover,
        Phase::Review => {
            if !sealed {
                Next::Seal
            } else if valid {
                Next::Review
            } else {
                Next::Revise
            }
        }
        Phase::Ready => {
            if done {
                Next::Cleanup
            } else if !available {
                Next::Source
            } else if plan {
                Next::Render
            } else {
                Next::Analyze
            }
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    (r==Next::Closed) <==> closed,
    (r==Next::Inspect) <==> (!closed && pending==0),
    (r==Next::Resolve) <==> (!closed && pending>0)))]
pub fn local_next(closed: bool, pending: usize) -> Next {
    if closed {
        Next::Closed
    } else if pending == 0 {
        Next::Inspect
    } else {
        Next::Resolve
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.0 == (roster && adapter && token),
    r.1 == (roster && current && media && palette && font),
    r.2 == (roster && current && media && speech),
    r.3 == (roster && current && binding && uploader && config),
    r.4 == (roster && current && binding && season)))]
pub fn readiness(
    roster: bool,
    current: bool,
    adapter: bool,
    token: bool,
    media: bool,
    palette: bool,
    font: bool,
    speech: bool,
    binding: bool,
    uploader: bool,
    config: bool,
    season: bool,
) -> (bool, bool, bool, bool, bool) {
    let member = roster && current;
    (
        roster && adapter && token,
        member && media && palette && font,
        member && media && speech,
        member && binding && uploader && config,
        member && binding && season,
    )
}
