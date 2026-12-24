//! Milliseconds, permille, and tenths of a decibel. The renderer calls these
//! same functions in production. There is no second animation evaluator.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn eased(x:int) -> int {
        if x <= 250 { x/2 } else if x <= 750 { (3*x-500)/2 }
        else if x < 1000 { 1000-(1000-x)/2 } else { 1000 }
    }
    pub open spec fn pulse(ms:int) -> int {
        if ms <= 0 || ms >= 450 {0}
        else if ms <= 180 {eased(ms*1000/180)}
        else {eased((450-ms)*1000/270)}
    }
    // The two branches share exactly one crest, even with integer rounding.
    proof fn pulse_order(a:int,b:int)
        requires a <= b
        ensures b <= 180 ==> pulse(a) <= pulse(b),
                a >= 180 ==> pulse(a) >= pulse(b)
    {
        if a >= 180 && b < 450 {
            assert(pulse(a) == eased((450-a)*1000/270));
            assert(pulse(b) == eased((450-b)*1000/270));
        }
    }
}

// Piecewise linear ease-in/out. Integer end points are exact on every platform.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == eased(x as int), r <= 1000, x == 0 ==> r == 0, x >= 1000 ==> r == 1000,
    x <= 250 ==> r == x / 2,
    250 < x && x <= 750 ==> r == (3 * x - 500) / 2,
    750 < x && x < 1000 ==> r == 1000 - (1000 - x) / 2))]
fn ease(x: u32) -> u32 {
    if x <= 250 {
        x / 2
    } else if x <= 750 {
        (3 * x - 500) / 2
    } else if x < 1000 {
        1000 - (1000 - x) / 2
    } else {
        1000
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <= 1000, elapsed >= duration ==> r == 1000,
    elapsed == 0 && duration > 0 ==> r == 0,
    0 < duration && elapsed < duration ==> r == eased(elapsed * 1000 / (duration as int))))]
pub fn ramp(elapsed: u32, duration: u32) -> u32 {
    if elapsed >= duration {
        return 1000;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_div_is_ordered((elapsed * 1000) as int,
            (duration * 1000) as int, duration as int);
        vstd::arithmetic::div_mod::lemma_div_multiples_vanish(1000, duration as int);
    }
    ease(((elapsed as u64 * 1000) / duration as u64) as u32)
}

// U37. Reserve space before onset. Never change the line breaks at a beat.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    1000 <= r <= 1300, level == 0 || level > 3 ==> r == 1000,
    level == 1 ==> r == 1100, level == 2 ==> r == 1180, level == 3 ==> r == 1300))]
pub fn accent_peak(level: u8) -> u32 {
    match level {
        1 => 1100,
        2 => 1180,
        3 => 1300,
        _ => 1000,
    }
}

// U38. Negative time means the emphasis has not been spoken yet.
// The clock is a coordinate on pulse, not wall time. Use the remaining
// visible dialogue, bounded by the cut. Never squeeze a release into it.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == beat_clock(elapsed as int,window as int), 0 <= r <= 450,
    elapsed <= 0 || window <= 0 ==> r == 0,
    0 < window <= 450000000 && elapsed*5 >= window*2 ==> r == 180,
    window > 450000000 && elapsed >= 900000000 ==> r == 450))]
pub fn beat_ms(elapsed: i64, window: i64) -> i64 {
    if elapsed <= 0 || window <= 0 {
        return 0;
    }
    if window > 450_000_000 {
        return if elapsed <= 180_000_000 {
            elapsed / 1_000_000
        } else if elapsed >= 900_000_000 {
            450
        } else {
            180 + (elapsed - 180_000_000) * 270 / 720_000_000
        };
    }
    if elapsed as i128 * 5 >= window as i128 * 2 {
        return 180;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_div_is_ordered((elapsed * 450) as int,
            (window * 180) as int, window as int);
        vstd::arithmetic::div_mod::lemma_div_multiples_vanish(180, window as int);
    }
    elapsed * 450 / window
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == pulse(ms as int), r <= 1000, ms <= 0 || ms >= 450 ==> r == 0, ms == 180 ==> r == 1000))]
pub fn bounce(ms: i64) -> u32 {
    if ms <= 0 || ms >= 450 {
        0
    } else if ms <= 180 {
        ramp(ms as u32, 180)
    } else {
        ramp((450 - ms) as u32, 270)
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    1000 <= r <= 1300,
    ceiling >= 1000 ==> r <= ceiling,
    r <= accent_peak_spec(level),
    level == 0 || phase == 0 || ceiling <= 1000 ==> r == 1000,
    phase == 1000 && ceiling >= accent_peak_spec(level) ==> r == accent_peak_spec(level),
    phase >= 1000 && 1000 <= ceiling <= accent_peak_spec(level) ==> r == ceiling))]
pub fn magnify(level: u8, phase: u32, ceiling: u32) -> u32 {
    let mut peak = accent_peak(level);
    if ceiling <= 1000 {
        return 1000;
    }
    if ceiling < peak {
        peak = ceiling;
    }
    if phase >= 1000 {
        return peak;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert((peak - 1000) * phase <= 300000) by(nonlinear_arith)
            requires 1000 <= peak <= 1300, phase < 1000;
    }
    let extra = (peak - 1000) * phase / 1000;
    if extra > peak - 1000 {
        peak
    } else {
        1000 + extra
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn accent_peak_spec(level:u8) -> int {
        if level == 1 { 1100 } else if level == 2 { 1180 }
        else if level == 3 { 1300 } else { 1000 }
    }
    pub open spec fn fade(ns:int, duration:int) -> int {
        if ns <= 0 { 0 }
        else if ns >= duration * 1000000 { 1000 }
        else { eased((ns / 1000000) * 1000 / duration) }
    }
    pub open spec fn opacity(up:int, down:int) -> int {
        if up < 40 || down < 40 { 40 } else if up < down { up } else { down }
    }
    pub open spec fn solo_alpha(at:int, duration:int) -> int {
        if duration < 400000000 { 1000 }
        else { opacity(fade(at,270), fade(duration-at,260)) }
    }
    proof fn ease_order(a:int, b:int)
        requires 0 <= a <= b <= 1000
        ensures 0 <= eased(a) <= eased(b) <= 1000
    {}

    proof fn fade_order(a:int, b:int, d:int)
        requires 0 <= a <= b, d > 0
        ensures fade(a,d) <= fade(b,d)
    {
        hide(eased);
        if a < d*1000000 {
            let x = (a/1000000)*1000;
            let y = if b < d*1000000 { (b/1000000)*1000 } else { d*1000 };
            assert(0 <= x <= y <= d*1000);
            vstd::arithmetic::div_mod::lemma_div_is_ordered(0,x,d);
            vstd::arithmetic::div_mod::lemma_div_is_ordered(x,y,d);
            vstd::arithmetic::div_mod::lemma_div_is_ordered(y,d*1000,d);
            vstd::arithmetic::div_mod::lemma_div_multiples_vanish(0,d);
            vstd::arithmetic::div_mod::lemma_div_multiples_vanish(1000,d);
            ease_order(x/d,y/d);
        }
    }

    // Every ordered subsequence of samples has a single peak or a plateau.
    // This also covers midpoint clocks that happen to skip a ramp step.
    pub proof fn no_second_peak(a:int, b:int, c:int, duration:int)
        requires 0 <= a <= b <= c < duration
        ensures solo_alpha(b,duration) >= solo_alpha(a,duration)
            || solo_alpha(b,duration) >= solo_alpha(c,duration)
    {
        hide(fade);
        fade_order(a,b,270);
        fade_order(duration-c,duration-b,260);
    }
}

// U39. Select the short-cue branch BEFORE independently rounding either ramp.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r <= 1000, ns <= 0 ==> r == 0, 0 <= ns < 1000000000 ==> r == ns / 1000000,
    ns >= 1000000000 ==> r == 1000))]
fn ramp_ms(ns: i64) -> u32 {
    if ns <= 0 {
        0
    } else if ns >= 1_000_000_000 {
        1000
    } else {
        (ns / 1_000_000) as u32
    }
}

// A clipped syllable, a very short utterance or a repeated cue in the
// middle of a line must not disappear in overlapping fades.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    40 <= r.0 <= 1000, r.1 <= 8,
    elapsed + remaining < 400000000 ==> r == (1000u32, 0u32),
    elapsed + remaining >= 400000000 ==> ({
        let rise = if connected { fade(elapsed as int,160) } else { fade(elapsed as int,270) };
        let fall = if pause { fade(remaining as int,260) } else { 1000int };
        &&& r.0 == opacity(rise,fall)
        &&& r.1 == (1000-rise)*8/1000
    }),
    elapsed + remaining >= 400000000 && 0 <= elapsed < 80000000 ==> r.0 < 1000,
    connected && elapsed >= 160000000 && (!pause || remaining >= 260000000) ==> r == (1000u32,0u32),
    elapsed >= 270000000 && (!pause || remaining >= 260000000) ==> r == (1000u32,0u32)))]
pub fn entrance(elapsed: i64, remaining: i64, connected: bool, pause: bool) -> (u32, u32) {
    if (elapsed as i128) + (remaining as i128) < 400_000_000 {
        return (1000, 0);
    }
    let rise = ramp(ramp_ms(elapsed), if connected { 160 } else { 270 });
    let fall = if pause {
        ramp(ramp_ms(remaining), 260)
    } else {
        1000
    };
    let alpha = if rise < fall { rise } else { fall };
    (
        if alpha < 40 { 40 } else { alpha },
        (1000 - rise) * 8 / 1000,
    )
}

// U40. Both radii are measured from the fixed centre and rounded outwards.
// The output is a certificate for the requested scale and vertical displacement.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <==> (scale >= 1000 && scale <= 1300 && lift <= 8 &&
        rx * scale <= half_width * 1000 &&
        ry * scale + lift * 1000 <= half_height * 1000)))]
pub fn fits(rx: u32, ry: u32, half_width: u32, half_height: u32, scale: u32, lift: u32) -> bool {
    if !(1000..=1300).contains(&scale) || lift > 8 {
        return false;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(rx * scale <= 5600000000000 && ry * scale <= 5600000000000)
            by(nonlinear_arith) requires rx <= 4294967295, ry <= 4294967295, scale <= 1300;
    }
    rx as u64 * scale as u64 <= half_width as u64 * 1000
        && ry as u64 * scale as u64 + lift as u64 * 1000 <= half_height as u64 * 1000
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(PartialEq, Clone, Copy, Debug)]
pub struct Motion {
    pub alpha: u32,
    pub lift: u32,
    pub level: u8,
    pub phase: u32,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub const STILL: Motion = Motion {
    alpha: 1000,
    lift: 0,
    level: 0,
    phase: 0,
};

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn left(start: int, part: Option<(i64,i64)>) -> int {
        let a = if part.is_some() && part.unwrap().0 > 0 { part.unwrap().0 as int } else { 0int };
        if start > a { start } else { a }
    }
    pub open spec fn right(end: int, part: Option<(i64,i64)>) -> int {
        if part.is_some() && part.unwrap().1 < end { part.unwrap().1 as int } else { end }
    }
    pub open spec fn beat_clock(elapsed: int, window: int) -> int {
        if elapsed <= 0 || window <= 0 { 0 }
        else if window <= 450000000 {
            if elapsed*5 >= window*2 {180} else {elapsed*450/window}
        } else if elapsed <= 180000000 {elapsed/1000000}
        else if elapsed >= 900000000 {450}
        else {180+(elapsed-180000000)*270/720000000}
    }
    proof fn release_order(a:int,b:int,w:int)
        requires 180000000 <= a <= b, w>450000000
        ensures pulse(beat_clock(a,w))>=pulse(beat_clock(b,w)),
            b<900000000 ==> pulse(beat_clock(b,w))>=pulse(b/1000000)
    {
        pulse_order(beat_clock(a,w),beat_clock(b,w));
        if b<900000000 {pulse_order(beat_clock(b,w),b/1000000);}
    }
    proof fn brief_hold(a:int,b:int,w:int)
        requires 0<=a<=b<w, 0<w<=450000000
        ensures pulse(beat_clock(a,w))<=pulse(beat_clock(b,w)),
            5*b>=2*w ==> pulse(beat_clock(b,w))==1000
    {
        if 5*a<2*w {
            vstd::arithmetic::div_mod::lemma_div_is_ordered(a*450,180*w,w);
            vstd::arithmetic::div_mod::lemma_div_multiples_vanish(180,w);
            vstd::arithmetic::div_mod::lemma_div_is_ordered(0,a*450,w);
            vstd::arithmetic::div_mod::lemma_div_is_ordered(a*450,b*450,w);
        }
        if 5*b<2*w {
            vstd::arithmetic::div_mod::lemma_div_is_ordered(b*450,180*w,w);
            vstd::arithmetic::div_mod::lemma_div_multiples_vanish(180,w);
        }
        pulse_order(beat_clock(a,w),beat_clock(b,w));
    }
    pub open spec fn capacity(radius: int, space: int) -> int {
        let cap = space * 1000 / (if radius > 0 { radius } else { 1int });
        if cap > 1300 { 1300 } else { cap }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r == capacity(radius as int, space as int), r <= 1300,
    radius <= space && radius > 0 ==> r >= 1000,
    radius * r <= space * 1000))]
fn scale_limit(radius: u32, space: u32) -> u32 {
    let divisor = if radius == 0 { 1 } else { radius };
    let ratio = space as u64 * 1000 / divisor as u64;
    #[cfg(verus_keep_ghost)]
    proof! {
        vstd::arithmetic::div_mod::lemma_fundamental_div_mod((space * 1000) as int, divisor as int);
        if radius > 0 && radius <= space {
            vstd::arithmetic::div_mod::lemma_div_is_ordered((radius * 1000) as int, (space * 1000) as int, radius as int);
            vstd::arithmetic::div_mod::lemma_div_multiples_vanish(1000, radius as int);
        }
        assert(radius * ratio <= space * 1000);
        if ratio > 1300 {
            assert(radius * 1300 <= space * 1000) by(nonlinear_arith)
                requires ratio > 1300, radius * ratio <= space * 1000;
        }
    }
    if ratio > 1300 { 1300 } else { ratio as u32 }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
        40 <= r.alpha <= 1000, r.lift <= 8, r.phase <= 1000,
        index >= intervals.len() ==> r == STILL,
        index < intervals.len() ==> ({
            let lo = left(intervals[index as int].0 as int, part);
            let hi = right(intervals[index as int].1 as int, part);
            let active = lo <= now < hi;
            let hit = active && beat.is_some() && lo <= beat.unwrap().0 <= now;
            &&& !active ==> r == STILL
            &&& hi - lo < 400000000 ==> r.alpha == 1000 && r.lift == 0
            &&& active && hi - lo >= 400000000 && now - lo < 80000000 ==> r.alpha < 1000
            &&& active && intervals.len() == 1 ==> r.alpha == solo_alpha(now-lo,hi-lo)
            &&& active && hi-lo >= 400000000 && now == lo ==> r.lift == 8
            &&& active && now - lo >= 270000000 ==> r.lift == 0
            &&& !hit ==> r.phase == 0 && r.level == 0
            &&& hit ==> r.level == beat.unwrap().1 &&
                r.phase == pulse(beat_clock(now - beat.unwrap().0, hi - beat.unwrap().0))
        })))]
pub fn motion_at(
    intervals: &[(i64, i64)],
    index: usize,
    now: i64,
    part: Option<(i64, i64)>,
    beat: Option<(i64, u8)>,
) -> Motion {
    if index >= intervals.len() {
        return STILL;
    }
    let (start, end) = intervals[index];
    let (a, b) = part.unwrap_or((0, i64::MAX));
    let a = if a < 0 { 0 } else { a };
    let lo = if start > a { start } else { a };
    let hi = if end < b { end } else { b };
    if now < lo || now >= hi {
        return STILL;
    }
    let connected = index > 0
        && intervals[index - 1].1 > a
        && start as i128 - (intervals[index - 1].1 as i128) < 120_000_000;
    let pause = index + 1 == intervals.len()
        || intervals[index + 1].0 >= b
        || intervals[index + 1].0 as i128 - end as i128 >= 150_000_000;
    let (alpha, lift) = entrance(now - lo, hi - now, connected, pause);
    let (level, phase) = match beat {
        Some((t, l)) if t >= lo && t <= now => (l, bounce(beat_ms(now - t, hi - t))),
        _ => (0, 0),
    };
    Motion {
        alpha,
        lift,
        level,
        phase,
    }
}

// Ink radii are rounded outwards before this call. Keep intermediate
// products wide even when an adapter supplies an extreme dimension.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
        r.is_some() == (rx <= w && ry <= h),
        r.is_some() ==> ({
            let (scale,lift) = r.unwrap();
            let x = capacity(rx as int,w as int);
            let y = capacity(ry as int,h as int);
            let cap = if x < y { x } else { y };
            &&& 1000 <= scale <= 1300 && lift <= 8 && lift <= effect.lift
            &&& rx * scale <= w * 1000 && ry * scale + lift * 1000 <= h * 1000
            &&& lift < effect.lift && lift < 8 ==> ry * scale + (lift+1) * 1000 > h * 1000
            &&& effect.phase == 0 ==> scale == 1000
            &&& effect.phase == 1000 && cap >= 1000 ==> scale ==
                (if cap < accent_peak_spec(effect.level) { cap } else { accent_peak_spec(effect.level) })
        })))]
pub fn placement(effect: Motion, rx: u32, ry: u32, w: u32, h: u32) -> Option<(u32, u32)> {
    if !fits(rx, ry, w, h, 1000, 0) {
        return None;
    }
    let x = scale_limit(rx, w);
    let y = scale_limit(ry, h);
    let scale = magnify(effect.level, effect.phase, if x < y { x } else { y });
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(rx * scale <= w * 1000) by(nonlinear_arith)
            requires rx * x <= w * 1000, rx == 0 || scale <= x;
        assert(ry * scale <= h * 1000) by(nonlinear_arith)
            requires ry * y <= h * 1000, ry == 0 || scale <= y;
    }
    let room = (h as u64 * 1000 - ry as u64 * scale as u64) / 1000;
    let limit = if effect.lift > 8 { 8 } else { effect.lift };
    let lift = if room < limit as u64 {
        room as u32
    } else {
        limit
    };
    Some((scale, lift))
}

// U41. No contribution from the next artwork before its source cue.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r.0 <= 1000 && r.1 <= 1000, r.0 + r.1 == 1000,
    start <= now < start+duration ==> r.1 == eased((now-start)*1000/(duration as int)),
    now < start || (now == start && duration > 0) ==> r.1 == 0,
    now >= start + duration ==> r.0 == 0))]
pub fn mix(now: u64, start: u64, duration: u32) -> (u32, u32) {
    let weight = if now < start {
        0
    } else if now - start >= duration as u64 {
        1000
    } else {
        ramp((now - start) as u32, duration)
    };
    (1000 - weight, weight)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn band(now:int, start:int, end:int) -> int {
        if now < start || now >= end { 0 }
        else if end-start < 320000000 { 1000 }
        else {
            let a = fade(now-start,160);
            let b = fade(end-now,160);
            if a < b { a } else { b }
        }
    }
}

// Source timestamps are nanoseconds. Subtract before converting so even
// a one-nanosecond separation never reveals a future drawing.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <= 1000, now < start || now >= end ==> r == 0,
    !opaque ==> r == band(now as int,start as int,end as int),
    start <= now < end && (opaque || end-start < 320000000) ==> r == 1000,
    now >= start + 160000000 && now + 160000000 <= end ==> r == 1000,
    !opaque && now == start && start + 320000000 <= end ==> r == 0))]
pub fn reveal(now: u64, start: u64, end: u64, opaque: bool) -> u32 {
    if now < start || now >= end {
        return 0;
    }
    if opaque || end - start < 320_000_000 {
        return 1000;
    }
    let a = mix((now - start) / 1_000_000, 0, 160).1;
    let b = mix((end - now) / 1_000_000, 0, 160).1;
    if a < b { a } else { b }
}

// U46. Opacity depends only on source time, the mark window and the
// caption's visibility. Neither the active phrase nor the beat is an input.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <= 1000 && r <= caption,
    r == ({ let level = band(now as int,start as int,end as int);
        if level < caption { level } else { caption as int } }),
    now < start || now >= end || caption == 0 ==> r == 0,
    start <= now < end && caption <= 1000 && (end-start < 320000000 ||
        (now >= start + 160000000 && now + 160000000 <= end)) ==> r == caption))]
pub fn mark_opacity(now: u64, start: u64, end: u64, caption: u32) -> u32 {
    let fade = reveal(now, start, end, false);
    if caption < fade { caption } else { fade }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug)]
pub struct Mark {
    pub start: i64,
    pub end: i64,
    pub range: (usize, usize),
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Visible {
    pub range: (usize, usize),
    pub alpha: u32,
}

// A Painter has fixed cues, voices, fonts and template. Everything that
// varies within its lifetime must participate in equality.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct FrameKey {
    pub index: Option<usize>,
    pub step: usize,
    pub active: Option<(usize, usize)>,
    pub effect: Motion,
    pub band: Option<Visible>,
    pub motion: Vec<u8>,
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(
    a.index==b.index && a.step==b.step && a.active==b.active &&
    a.effect==b.effect && a.band==b.band && a.motion@==b.motion@)))]
pub fn same_frame(a: &FrameKey, b: &FrameKey) -> bool {
    a.index == b.index
        && a.step == b.step
        && match (a.active, b.active) {
            (Some(x), Some(y)) => x.0 == y.0 && x.1 == y.1,
            (None, None) => true,
            _ => false,
        }
        && a.effect.alpha == b.effect.alpha
        && a.effect.lift == b.effect.lift
        && a.effect.level == b.effect.level
        && a.effect.phase == b.effect.phase
        && (match (a.band, b.band) {
            (Some(x), Some(y)) => {
                x.range.0 == y.range.0 && x.range.1 == y.range.1 && x.alpha == y.alpha
            }
            (None, None) => true,
            _ => false,
        })
        && super::editing::same_bytes(&a.motion, &b.motion)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn ordered_marks(a:Seq<Mark>) -> bool {
        &&& forall |i:int| 0 <= i < a.len() ==> 0 <= (#[trigger] a[i]).start < a[i].end
        &&& forall |i:int,j:int| 0 <= i < j < a.len() ==> (#[trigger] a[i]).end <= (#[trigger] a[j]).start
    }
    pub open spec fn level(m:Mark, now:i64, caption:u32) -> int {
        let v = band(now as int,m.start as int,m.end as int);
        if v < caption { v } else { caption as int }
    }
}

// Binary search the first interval whose end is still in the future.
// Parsing enforces chronological order and non-overlap with mark_window.
#[cfg_attr(verus_keep_ghost,verus_spec(r => ensures
    r.is_some() ==> 0 < r.unwrap().alpha <= 1000 && r.unwrap().alpha <= caption,
    r.is_some() ==> exists |k:int| 0 <= k < list.len() &&
        0 <= (#[trigger] list[k]).start <= now < list[k].end && r.unwrap().range == list[k].range &&
        r.unwrap().alpha == level(list[k],now,caption),
    ordered_marks(list@) ==> forall |k:int| 0 <= k < list.len() &&
        0 < #[trigger] level(list[k],now,caption) ==>
        r.is_some() && r.unwrap().range == list[k].range &&
            r.unwrap().alpha == level(list[k],now,caption)))]
pub fn visible(list: &[Mark], now: i64, caption: u32) -> Option<Visible> {
    let (mut lo, mut hi) = (0usize, list.len());
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant lo <= hi <= list.len(),
            ordered_marks(list@) ==> forall |k:int| 0 <= k < list.len() &&
                (#[trigger] list[k]).start <= now < list[k].end ==> lo <= k <= hi,
        decreases hi-lo))]
    while lo < hi {
        let mid = lo + (hi - lo) / 2;
        if list[mid].end <= now {
            lo = mid + 1;
        } else {
            // The candidate at mid must be retained when it contains now.
            hi = mid;
        }
    }
    if lo >= list.len() {
        return None;
    }
    let m = list[lo];
    if m.start < 0 || now < m.start || now >= m.end {
        return None;
    }
    let alpha = mark_opacity(now as u64, m.start as u64, m.end as u64, caption);
    if alpha == 0 {
        None
    } else {
        Some(Visible {
            range: m.range,
            alpha,
        })
    }
}

// Convert permille to pixel alpha. With light ink on a dark background
// cap the band at lower opacity so foreground text retains contrast.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    r <= 204, !dark_ink ==> r <= 70, opacity==0 ==> r==0,
    opacity<=1000 && dark_ink ==> r==opacity*204/1000,
    opacity<=1000 && !dark_ink ==> r==opacity*70/1000,
    opacity>=1000 ==> r==(if dark_ink {204u8} else {70u8})))]
pub fn mark_alpha(opacity: u32, dark_ink: bool) -> u8 {
    let value = if opacity > 1000 { 1000 } else { opacity };
    if dark_ink {
        (value * 204 / 1000) as u8
    } else {
        (value * 70 / 1000) as u8
    }
}

// U42. The two canvas inputs are ordered: paper is always the base layer,
// and the camera is the only stream which may be blended.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    !r.0, r.1 <==> video && gap_ns > 0))]
pub fn blend_tracks(video: bool, gap_ns: u64) -> (bool, bool) {
    (false, video && gap_ns != 0)
}

// Only the camera graph can request an overlap. Paper, dialogue,
// chapter and radio do not own a camera stream.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    !camera || gap_ns == 0 ==> r == 0,
    camera && gap_ns > 0 ==> 100 <= r <= 300,
    camera && 250000000 <= gap_ns < 5000000000 ==> r == 150,
    camera && 5000000000 <= gap_ns < 15000000000 ==> r == 200,
    camera && 15000000000 <= gap_ns < 60000000000 ==> r == 250,
    camera && gap_ns >= 60000000000 ==> r == 300,
    camera && 0 < gap_ns < 250000000 ==> r == 100))]
pub fn half_cut_ms(camera: bool, gap_ns: u64) -> u32 {
    if !camera || gap_ns == 0 {
        0
    } else if gap_ns < 250_000_000 {
        100
    } else if gap_ns < 5_000_000_000 {
        150
    } else if gap_ns < 15_000_000_000 {
        200
    } else if gap_ns < 60_000_000_000 {
        250
    } else {
        300
    }
}

// U43. Nearest whole frames per side. The existing dissolve() additionally
// bounds the result by both adjacent lengths and proves duration conservation.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    d == 0 || ms > 300 || ms == 0 ==> r == 0,
    d > 0 && 0 < ms <= 300 ==> r == (ms * n + 500 * d) / (1000 * d)))]
pub fn overlap_frames(ms: u32, n: u32, d: u32) -> u64 {
    if d == 0 || ms == 0 || ms > 300 {
        return 0;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(ms * n <= 1300000000000) by(nonlinear_arith)
            requires ms <= 300, n <= 4294967295;
    }
    (ms as u64 * n as u64 + 500 * d as u64) / (1000 * d as u64)
}

// Measured LUFS and peak are signed tenths. Respect intentional quiet,
// never boost a short/noise-only sample, and cap both cut and lift.
#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures
    -60 <= r <= 40,
    !speech || loudness <= -400 || loudness >= -190 ==> r <= 0,
    peak >= -10 ==> r <= 0,
    !speech || loudness <= -400 ==> r == (if peak > -10 { -15int } else { 0int }),
    speech && loudness > -150 ==> (r == -60 && loudness >= -90) || loudness + r == -150,
    speech && -400 < loudness <= -150 && peak > -15 ==>
        r == (if peak > 0 { -15int } else { -15 - peak }),
    speech && -400 < loudness < -190 && peak <= -15 ==> (
        0 <= r <= 40 && loudness + r <= -190 && peak + r <= -15 &&
        (r == 40 || loudness + r == -190 || peak + r == -15)),
    -190 <= loudness <= -150 && peak <= -15 ==> r == 0))]
pub fn trim_db(loudness: i32, peak: i32, speech: bool) -> i32 {
    if !speech || loudness <= -400 {
        return if peak > -10 { -15 } else { 0 };
    }
    if loudness > -150 {
        return if loudness > -90 { -60 } else { -150 - loudness };
    }
    if peak > -15 {
        return -15 - (if peak > 0 { 0 } else { peak });
    }
    if loudness >= -190 {
        return 0;
    }
    let wanted = if loudness < -230 { 40 } else { -190 - loudness };
    let available = if peak < -55 { 40 } else { -15 - peak };
    if available < wanted {
        available
    } else {
        wanted
    }
}
// End of the maximal chain of touching cuts starting at i.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (i>=a.len() ==> r==a.len()),
    i<a.len() ==> i<r<=a.len() && (r==a.len() || a[r-1].1!=a[r as int].0)
        && (forall |k:int| i<k<r ==> a[k-1].1==(#[trigger] a[k]).0)))]
pub fn run_end(a: &[(i64, i64)], i: usize) -> usize {
    if i >= a.len() {
        return a.len();
    }
    let mut j = i + 1;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<j<=a.len(),
        forall |k:int| i<k<j ==> a[k-1].1==(#[trigger] a[k]).0,
        decreases a.len()-j))]
    while j < a.len() && a[j - 1].1 == a[j].0 {
        j += 1;
    }
    j
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(exists |k:int| 0<=k<cues.len() && #[trigger] cues[k]<=now),
    r.is_some() ==> r.unwrap()<cues.len() && cues[r.unwrap() as int]<=now &&
        forall |k:int| r.unwrap()<k<cues.len() ==> #[trigger] cues[k]>now))]
pub fn chapter_index(cues: &[i64], now: i64) -> Option<usize> {
    let mut i = cues.len();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=cues.len(),
        forall |k:int| i<=k<cues.len() ==> #[trigger] cues[k]>now,
        decreases i))]
    while i > 0 {
        i -= 1;
        if cues[i] <= now {
            return Some(i);
        }
    }
    None
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(retained && last<=at<next && (end.is_none() || at<end.unwrap()<=next))))]
pub fn layer_time(last: i64, at: i64, end: Option<i64>, next: i64, retained: bool) -> bool {
    retained
        && last <= at
        && at < next
        && match end {
            None => true,
            Some(t) => at < t && t <= next,
        }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(retained && at>=0 && (previous.is_none() || previous.unwrap()<at))))]
pub fn chapter_time(previous: Option<i64>, at: i64, retained: bool) -> bool {
    retained
        && at >= 0
        && match previous {
            Some(t) => t < at,
            None => true,
        }
}
