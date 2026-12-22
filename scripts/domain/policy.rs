//! Policy decisions used by the adapters. Inputs are observations, never permissions.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn point(d: Seq<u8>, frac: int, exp: int) -> int {
        d.len() - frac + exp + 9
    }
    pub open spec fn scaled(d: Seq<u8>, n: int) -> Seq<u8> {
        Seq::new(if n <= 0 { 1nat } else { n as nat },
            |i:int| if i < d.len() { d[i] } else { 48u8 })
    }
    pub open spec fn exact(d: Seq<u8>, frac: int, exp: int) -> bool {
        &&& 0 <= frac < d.len() <= 128
        &&& -128 <= exp <= 128
        &&& forall |i:int| 0 <= i < d.len() && i >= point(d, frac, exp) ==> d[i] == 48
    }
}

// Input is the concatenation of integer and fractional digits. If the
// decimal point moves past the first digit, only all-zero inputs are exact.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() <==> exact(d@, frac as int, exp as int),
    r.is_some() ==> r.unwrap()@ == scaled(d@, point(d@, frac as int, exp as int)),
    r.is_some() ==> 1 <= r.unwrap()@.len() <= 265))]
fn normalize_ns(d: &[u8], frac: usize, exp: i32) -> Option<Vec<u8>> {
    if d.len() > 128 || frac >= d.len() || !(-128..=128).contains(&exp) {
        return None;
    }
    let point_ns = (d.len() - frac) as i32 + exp + 9;
    let keep = if point_ns > 0 { point_ns as usize } else { 0 };
    let mut i = keep;
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant keep <= i, point(d@, frac as int, exp as int) <= keep,
            forall |j:int| keep <= j < i ==> d[j] == 48,
        decreases d.len() - i))]
    while i < d.len() {
        if d[i] != b'0' {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(d@[i as int] != 48);
                assert(!exact(d@, frac as int, exp as int));
            }
            return None;
        }
        i += 1;
    }
    let size = if keep == 0 { 1 } else { keep };
    let mut digits = Vec::with_capacity(size);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant digits.len() <= size,
            forall |j:int| 0 <= j < digits.len() ==> #[trigger] digits@[j] == (if j < d.len() { d[j] } else { 48u8 }),
        decreases size - digits.len()))]
    while digits.len() < size {
        let pos = digits.len();
        digits.push(if pos < d.len() { d[pos] } else { b'0' });
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(digits@ =~= scaled(d@, point_ns as int)); }
    Some(digits)
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures ({
    let n = scaled(d@, point(d@, frac as int, exp as int));
    let value = super::decimal_value(n, n.len());
    &&& r.is_some() == (exact(d@, frac as int, exp as int) && value >= 0)
    &&& r.is_some() ==> r.unwrap() == value
})))]
pub fn nanoseconds(d: &[u8], frac: usize, exp: i32) -> Option<i64> {
    match normalize_ns(d, frac, exp) {
        Some(digits) => super::decimal(&digits),
        None => None,
    }
}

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

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == (d > 0 && 0 < n <= 240 * d)))]
pub fn valid_rate(n: u32, d: u32) -> bool {
    d != 0 && n != 0 && n as u64 <= 240 * d as u64
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == (ns >= 0 && n > 0 && d > 0),
    r.is_some() ==> ({
        let den = d * 1000000000;
        &&& r.unwrap().0 == ns * n / den
        &&& r.unwrap().1 == ns * n % den
        &&& r.unwrap().2 == den
        &&& r.unwrap().1 < den
    })))]
fn frame_ratio(ns: i64, n: u32, d: u32) -> Option<(u128, u64, u64)> {
    if ns < 0 || n == 0 || d == 0 {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(0 <= ns*n <= 340282366920938463463374607431768211455) by(nonlinear_arith)
            requires 0 <= ns <= 9223372036854775807, n <= 4294967295;
    }
    let num = ns as u128 * n as u128;
    let den = d as u128 * 1_000_000_000;
    Some((num / den, (num % den) as u64, den as u64))
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rate(pub u32, pub u32);

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn frame_total(ns:int, n:int, d:int) -> Option<usize> {
        if ns < 0 || n <= 0 || d <= 0 { None } else {
            let den = d * 1000000000;
            let q = ns * n / den;
            let rem = ns * n % den;
            let up = 2 * rem > den || (2 * rem == den && q % 2 == 1);
            let count = if q == 0 { 1int } else if up { q + 1 } else { q };
            if count <= usize::MAX { Some(count as usize) } else { None }
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == frame_total(ns as int, rate.0 as int, rate.1 as int),
    r.is_some() ==> r.unwrap() >= 1))]
pub fn frame_count(ns: i64, rate: Rate) -> Option<usize> {
    match frame_ratio(ns, rate.0, rate.1) {
        Some((q, rem, den)) if q <= usize::MAX as u128 => round_frames(q as usize, rem, den),
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() == (ns >= 0 && n > 0 && d > 0 && count > 0 &&
        ns * n / (d * 1000000000) <= usize::MAX),
    r.is_some() ==> ({
        let q = ns * n / (d * 1000000000);
        &&& r.unwrap() < count
        &&& r.unwrap() == (if q < count { q } else { count - 1 })
    })))]
pub fn preview_index(ns: i64, n: u32, d: u32, count: usize) -> Option<usize> {
    match frame_ratio(ns, n, d) {
        Some((q, _, _)) if count > 0 && q <= usize::MAX as u128 => Some(if q < count as u128 {
            q as usize
        } else {
            count - 1
        }),
        _ => None,
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures ({
    let mid = (local * 2 + 1) * 500000000 * d / (n as int);
    &&& r.is_some() == (n > 0 && d > 0 && 0 <= mid <= i64::MAX &&
        0 <= start < end && local < count)
    &&& r.is_some() ==> start <= r.unwrap() < end &&
        r.unwrap() == (if start + mid < end { start + mid } else { end - 1 })
})))]
pub fn frame_time(start: i64, end: i64, local: usize, count: usize, n: u32, d: u32) -> Option<i64> {
    if n == 0 || d == 0 {
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert((local*2+1)*500000000*d <= 340282366920938463463374607431768211455) by(nonlinear_arith)
            requires local <= 18446744073709551615, d <= 4294967295;
    }
    let mid = (local as u128 * 2 + 1) * 500_000_000 * d as u128 / n as u128;
    if mid > i64::MAX as u128 {
        None
    } else {
        super::source_time(start, end, mid as i64, local, count)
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

// A repair may only change one slot. A normal amendment may drop the whole tail.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.is_some() <==> (ordinal > 0 && ordinal <= count + 1 && (!repair || ordinal <= count)),
    r.is_some() ==> ({
        let (lo,hi) = r.unwrap();
        &&& lo + 1 == ordinal
        &&& lo <= hi <= count
        &&& hi == (if repair { ordinal } else { count })
    })))]
pub fn work_bounds(ordinal: usize, count: usize, repair: bool) -> Option<(usize, usize)> {
    match completed_prefix(ordinal, count) {
        Some(lo) if !repair => Some((lo, count)),
        Some(lo) if lo < count => Some((lo, ordinal)),
        _ => None,
    }
}

// Missing and non-string JSON fields both arrive as None. The adapter
// supplies observations, not a claim that either identifier matches.
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct PlanKeys<'a> {
    pub member: Option<&'a [u8]>,
    pub live: Option<&'a [u8]>,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn plan_identity(keys:PlanKeys, member:i64, live:Seq<u8>) -> bool {
        let d = keys.member.unwrap()@;
        &&& keys.member.is_some() && keys.live.is_some()
        &&& super::codec::canonical(live) && keys.live.unwrap()@ == live
        &&& member > 0 && 0 < d.len() <= 20 && d[0] != 48
        &&& forall |i:int| 0 <= i < d.len() ==> 48 <= (#[trigger] d[i]) <= 57
        &&& super::decimal_value(d,d.len()) == member as int
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures r == plan_identity(keys,member,live@)))]
pub fn plan_scope(keys: PlanKeys<'_>, member: i64, live: &[u8]) -> bool {
    let (Some(owner), Some(source)) = (keys.member, keys.live) else {
        return false;
    };
    super::codec::positive(live).is_some()
        && super::plan_member(owner, member)
        && super::editing::same_bytes(source, live)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (plan_identity(keys,member,live@) && expected >= 0 && revision == Some(expected))))]
pub fn saved_plan(
    keys: PlanKeys<'_>,
    member: i64,
    live: &[u8],
    revision: Option<i64>,
    expected: i64,
) -> bool {
    plan_scope(keys, member, live) && expected >= 0 && revision == Some(expected)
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

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    299*r.0+587*r.1+114*r.2>=150000,
    299*red+587*green+114*blue>=150000 ==> r==(red,green,blue),
    299*red+587*green+114*blue<150000 ==> r.0==153+red*2/5 && r.1==153+green*2/5 && r.2==153+blue*2/5))]
pub fn foreground(red: u8, green: u8, blue: u8) -> (u8, u8, u8) {
    if !dark(red, green, blue) {
        return (red, green, blue);
    }
    (
        super::tint(red, 255, 60) as u8,
        super::tint(green, 255, 60) as u8,
        super::tint(blue, 255, 60) as u8,
    )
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

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ScopeMatch {
    pub owner: bool,
    pub epoch: bool,
    pub config: bool,
    pub target: bool,
    pub plan: bool,
    pub inputs: bool,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (requested && (!previous || renewed ||
        (same.owner && same.epoch && same.config && same.target && same.plan && same.inputs))),
    previous && !renewed && r ==> same.owner && same.epoch && same.config &&
        same.target && same.plan && same.inputs))]
pub fn resume_scope(requested: bool, previous: bool, renewed: bool, same: ScopeMatch) -> bool {
    requested
        && (!previous
            || renewed
            || (same.owner && same.epoch && same.config && same.target && same.plan && same.inputs))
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
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct ClipOutcome {
    pub skipped: bool,
    pub receipt: bool,
    pub verified: bool,
    pub rejected: bool,
}

// A rejected post is terminal for this pass, but never contributes a success.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.is_some() <==> (0<pos<=total && (
       (phase==Phase::Review && result.skipped && !result.receipt && !result.verified && !result.rejected)
       || (phase==Phase::Posted && !result.skipped && result.receipt && result.verified!=result.rejected))),
    r.is_some() ==> (r.unwrap().1==result.verified &&
        (r.unwrap().0==0 <==> (repair || pos==total)) &&
        (r.unwrap().0>0 ==> r.unwrap().0==pos+1 && r.unwrap().0<=total)),
    result.rejected && r.is_some() ==> !r.unwrap().1,
    r.is_some() && r.unwrap().1 ==> phase == Phase::Posted && result.receipt && !result.rejected))]
pub fn outcome(
    phase: Phase,
    pos: usize,
    total: usize,
    repair: bool,
    result: ClipOutcome,
) -> Option<(usize, bool)> {
    if pos == 0 || pos > total {
        return None;
    }
    let terminal = match phase {
        Phase::Review => result.skipped && !result.receipt && !result.verified && !result.rejected,
        Phase::Posted => !result.skipped && result.receipt && result.verified != result.rejected,
        _ => false,
    };
    if !terminal {
        return None;
    }
    Some((super::advance(pos, total, repair), result.verified))
}

// Replacement reviews can resume at an earlier ordinal. Their count includes
// other completed positions, so bound it by the batch size, not the cursor.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.is_some() <==> (0 < pos <= total && prior.published < total && (
        (phase == Phase::Review && !receipt && !verified && !prior.rejected) ||
        (phase == Phase::Posted && receipt && verified != prior.rejected))),
    r.is_some() ==> (
        r.unwrap().1 == prior.published + (if verified { 1int } else { 0int }) &&
        r.unwrap().1 <= total &&
        r.unwrap().0 == (if repair || pos == total { 0int } else { pos + 1 }) &&
        r.unwrap().0 <= total),
    r.is_some() && prior.rejected ==> r.unwrap().1 == prior.published))]
pub fn finish_step(
    phase: Phase,
    pos: usize,
    total: usize,
    repair: bool,
    receipt: bool,
    verified: bool,
    prior: PriorPosts,
) -> Option<(usize, usize)> {
    let published = prior.published;
    let rejected = prior.rejected;
    if published >= total {
        return None;
    }
    let result = ClipOutcome {
        skipped: matches!(phase, Phase::Review),
        receipt,
        verified,
        rejected,
    };
    match outcome(phase, pos, total, repair, result) {
        Some((next, true)) => Some((next, published + 1)),
        Some((next, false)) => Some((next, published)),
        None => None,
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct PriorPosts {
    pub published: usize,
    pub rejected: bool,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct DirectScope {
    pub member: i64,
    pub live: i64,
    pub first: usize,
    pub inputs: usize,
    pub topics: usize,
}

// Convert a one-based cursor only after checking both parallel collections
// and the start of the authorized suffix. A resumed prefix is never usable.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.is_some() <==> (member > 0 && member == scope.member && live > 0 && live == scope.live &&
        0 < scope.first <= pos <= total && scope.inputs == total && scope.topics == total),
    r.is_some() ==> r.unwrap() + 1 == pos && r.unwrap() < scope.inputs && r.unwrap() < scope.topics))]
pub fn direct_index(
    scope: DirectScope,
    member: i64,
    live: i64,
    pos: usize,
    total: usize,
) -> Option<usize> {
    if member > 0
        && member == scope.member
        && live > 0
        && live == scope.live
        && scope.first > 0
        && scope.first <= pos
        && pos <= total
        && scope.inputs == total
        && scope.topics == total
    {
        Some(pos - 1)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Submission {
    pub phase: Phase,
    pub member: i64,
    pub active: i64,
    pub version: bool,
    pub snapshot: bool,
    pub account: bool,
    pub sealed: bool,
    pub epoch: i64,
    pub approved: i64,
    pub consumed: bool,
    pub receipt: bool,
    pub direct: bool,
    pub repair: bool,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct DirectEvidence {
    pub enabled: bool,
    pub requested: bool,
    pub epoch: i64,
    pub owner: bool,
    pub config: bool,
    pub target: bool,
    pub persisted: bool,
    pub files: bool,
    pub inputs: bool,
    pub topics: bool,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (s.phase == Phase::Review && s.member > 0 && s.active == s.member && s.version &&
        s.snapshot && s.account && s.sealed && 0 <= s.epoch && s.epoch == s.approved &&
        !s.consumed && !s.receipt && s.direct == run.is_some() &&
        (run.is_some() ==> !s.repair && run.unwrap().enabled && run.unwrap().requested &&
            run.unwrap().owner && run.unwrap().epoch == s.epoch && run.unwrap().config &&
            run.unwrap().target && run.unwrap().persisted && run.unwrap().files &&
            run.unwrap().inputs && run.unwrap().topics)),
    s.consumed || s.receipt || s.active != s.member || s.direct != run.is_some() ==> !r))]
pub fn can_submit(s: Submission, run: Option<DirectEvidence>) -> bool {
    if !super::authorize(
        super::transition(s.phase, Phase::Submitting, false, false, false),
        s.member > 0 && s.active == s.member,
        s.version,
        s.snapshot,
        s.account,
        s.sealed,
    ) || s.epoch < 0
        || !super::authorize_attempt(s.sealed, s.epoch, s.approved, s.consumed, s.receipt)
    {
        return false;
    }
    match run {
        None => !s.direct,
        Some(d) => super::direct_allowed(
            d.enabled,
            d.requested,
            s.phase,
            s.direct && s.version,
            s.repair,
            super::DirectMatch {
                owner: d.owner && d.epoch == s.epoch,
                config: d.config && d.target && d.persisted,
                output: d.files && d.inputs && d.topics,
            },
        ),
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct ReceiptEvidence {
    pub member: i64,
    pub sealed_member: i64,
    pub live: bool,
    pub clip: bool,
    pub sealed_version: bool,
    pub current_version: bool,
    pub duplicate: bool,
    pub pending: bool,
    pub owner: bool,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r == (phase == Phase::Submitting && e.member > 0 && e.member == e.sealed_member &&
        e.live && e.clip && e.sealed_version && e.current_version &&
        !e.duplicate && e.pending && e.owner)))]
pub fn can_record(phase: Phase, e: ReceiptEvidence) -> bool {
    super::identity(e.sealed_member, e.member, e.live, e.clip, e.sealed_version)
        && record_receipt(phase, e.duplicate, e.pending, e.owner, e.current_version)
        && super::transition(phase, Phase::Posted, false, false, false)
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

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct SetupChecks {
    pub roster: bool,
    pub current: bool,
    pub adapter: bool,
    pub token: bool,
    pub media: bool,
    pub palette: bool,
    pub font: bool,
    pub speech: bool,
    pub binding: bool,
    pub uploader: bool,
    pub config: bool,
    pub season: bool,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.0 == (c.roster && c.adapter && c.token),
    r.1 == (c.roster && c.current && c.media && c.palette && c.font),
    r.2 == (c.roster && c.current && c.media && c.speech),
    r.3 == (c.roster && c.current && c.binding && c.uploader && c.config),
    r.4 == (c.roster && c.current && c.binding && c.season),
    !c.binding ==> !r.3 && !r.4))]
pub fn readiness(c: SetupChecks) -> (bool, bool, bool, bool, bool) {
    let member = c.roster && c.current;
    (
        c.roster && c.adapter && c.token,
        member && c.media && c.palette && c.font,
        member && c.media && c.speech,
        member && c.binding && c.uploader && c.config,
        member && c.binding && c.season,
    )
}
