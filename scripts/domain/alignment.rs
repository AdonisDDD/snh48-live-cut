//! Map corrected subtitle text onto speech onsets. Matrix rows are stored
//! from the empty suffix backwards. Only measured times can carry emphasis.
use super::editing::{emphasis_anchor, interpolate};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn folded(c:char) -> int {
        let u = c as u32 as int;
        if 65 <= u <= 90 { u+32 } else { u }
    }

    pub open spec fn enabled(n:int, m:int) -> bool {
        0 < n <= 65536 && 0 < m <= 65536 && n <= 65536int / m
    }

    // LCS recurrence on the two remaining suffixes.
    pub open spec fn score(x:Seq<char>, y:Seq<(i64,char)>, i:int, j:int) -> int
        decreases x.len()+y.len()-i-j
    {
        if i < 0 || j < 0 || i >= x.len() || j >= y.len() { 0 }
        else if folded(x[i]) == folded(y[j].1) { 1 + score(x,y,i+1,j+1) }
        else {
            let down = score(x,y,i+1,j);
            let right = score(x,y,i,j+1);
            if down >= right { down } else { right }
        }
    }

    spec fn row_ok(x:Seq<char>, y:Seq<(i64,char)>, i:int, r:Seq<usize>, from:int) -> bool {
        &&& r.len() == y.len()+1
        &&& forall |j:int| from <= j <= y.len() ==> (
            #[trigger] r[j] == score(x,y,i,j) && r[j] <= x.len()-i)
    }

    // Ties skip a text character first. A multi-character token contributes
    // just its first matched onset. Position zero is pinned to the cue start.
    pub open spec fn seek(x:Seq<char>, y:Seq<(i64,char)>, i:int, j:int, last:i64, k:int)
        -> Option<i64>
        decreases x.len()+y.len()-i-j
    {
        if i < 0 || j < 0 || k < i || i >= x.len() || j >= y.len() { None }
        else if folded(x[i]) == folded(y[j].1) {
            if k == i { if i > 0 && y[j].0 > last { Some(y[j].0) } else { None } }
            else { seek(x,y,i+1,j+1,y[j].0,k) }
        } else if score(x,y,i+1,j) >= score(x,y,i,j+1) {
            if k == i { None } else { seek(x,y,i+1,j,last,k) }
        } else { seek(x,y,i,j+1,last,k) }
    }

    pub open spec fn anchors(x:Seq<char>, y:Seq<(i64,char)>, start:i64, end:i64) -> Seq<Option<i64>> {
        Seq::new(x.len()+1, |k:int| if k == x.len() { Some(end) } else if k == 0 { Some(start) }
            else if enabled(x.len() as int,y.len() as int) { seek(x,y,0,0,start,k) } else { None })
    }

    pub open spec fn spoken(x:Seq<char>, y:Seq<(i64,char)>, k:int, at:Option<i64>) -> bool {
        exists |p:int| 0 <= p < y.len() && Some(#[trigger] y[p].0) == at
            && folded(x[k]) == folded(y[p].1)
    }

    // This property is independent of the choice of tie-breaker and scores.
    proof fn source(x:Seq<char>, y:Seq<(i64,char)>, i:int, j:int, last:i64, k:int)
        requires 0 <= i, 0 <= j, 0 < k < x.len(), seek(x,y,i,j,last,k).is_some()
        ensures spoken(x,y,k,seek(x,y,i,j,last,k))
        decreases x.len()+y.len()-i-j
    {
        if folded(x[i]) == folded(y[j].1) {
            if i == k {
                assert(seek(x,y,i,j,last,k) == Some(y[j].0));
            } else {
                source(x,y,i+1,j+1,y[j].0,k);
            }
        } else if score(x,y,i+1,j) >= score(x,y,i,j+1) {
            source(x,y,i+1,j,last,k);
        } else {
            source(x,y,i,j+1,last,k);
        }
    }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r => ensures r == folded(c)))]
fn fold(c: char) -> u32 {
    let u = c as u32;
    if (65..=90).contains(&u) { u + 32 } else { u }
}

#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires enabled(x.len() as int,y.len() as int), i < x.len(),
        row_ok(x@,y@,i+1,next@,0),
    ensures row_ok(x@,y@,i as int,r@,0)))]
fn score_row(x: &[char], y: &[(i64, char)], i: usize, next: &[usize]) -> Vec<usize> {
    let mut row = vec![0usize; y.len() + 1];
    let mut j = y.len();
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant enabled(x.len() as int,y.len() as int), i < x.len(), j <= y.len(),
            row_ok(x@,y@,i+1,next@,0), row_ok(x@,y@,i as int,row@,j as int),
        decreases j))]
    while j > 0 {
        j -= 1;
        let v = if fold(x[i]) == fold(y[j].1) {
            1 + next[j + 1]
        } else if next[j] >= row[j + 1] {
            next[j]
        } else {
            row[j + 1]
        };
        #[cfg(verus_keep_ghost)]
        proof! { assert(v == score(x@,y@,i as int,j as int)); }
        row[j] = v;
    }
    row
}

#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires enabled(x.len() as int,y.len() as int),
    ensures r.len() == x.len()+1, forall |k:int| 0 <= k <= x.len() ==>
        row_ok(x@,y@,x.len()-k,#[trigger] r@[k]@,0)))]
fn scores(x: &[char], y: &[(i64, char)]) -> Vec<Vec<usize>> {
    let mut rows = Vec::with_capacity(x.len() + 1);
    rows.push(vec![0usize; y.len() + 1]);
    #[cfg_attr(verus_keep_ghost, verus_spec(
        invariant enabled(x.len() as int,y.len() as int), 1 <= rows.len() <= x.len()+1,
            forall |k:int| 0 <= k < rows.len() ==> row_ok(x@,y@,x.len()-k,#[trigger] rows@[k]@,0),
        decreases x.len()+1-rows.len()))]
    while rows.len() <= x.len() {
        let row = score_row(x, y, x.len() - rows.len(), &rows[rows.len() - 1]);
        rows.push(row);
    }
    rows
}

#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires x.len() < usize::MAX,
    ensures r@ == anchors(x@,y@,start,end)))]
fn measured(x: &[char], y: &[(i64, char)], start: i64, end: i64) -> Vec<Option<i64>> {
    let (n, m) = (x.len(), y.len());
    let mut times = vec![None; n + 1];
    times[0] = Some(start);
    times[n] = Some(end);
    if n > 0 && m > 0 && n <= 65536 && m <= 65536 && n <= 65536 / m {
        let rows = scores(x, y);
        let (mut i, mut j, mut last) = (0usize, 0usize, start);
        #[cfg_attr(verus_keep_ghost, verus_spec(
            invariant n == x.len(), m == y.len(), enabled(n as int,m as int),
                i <= n, j <= m, rows.len() == n+1, times.len() == n+1,
                times@[0] == Some(start), times@[n as int] == Some(end),
                forall |k:int| 0 <= k <= n ==> row_ok(x@,y@,n-k,#[trigger] rows@[k]@,0),
                forall |k:int| 0 < k < n ==> (
                    (k < i ==> #[trigger] times@[k] == seek(x@,y@,0,0,start,k)) &&
                    (k >= i ==> times@[k].is_none() &&
                        seek(x@,y@,0,0,start,k) == seek(x@,y@,i as int,j as int,last,k))),
            decreases n-i+m-j))]
        while i < n && j < m {
            if fold(x[i]) == fold(y[j].1) {
                if i > 0 && y[j].0 > last {
                    times[i] = Some(y[j].0);
                }
                last = y[j].0;
                i += 1;
                j += 1;
            } else if rows[n - i - 1][j] >= rows[n - i][j + 1] {
                i += 1;
            } else {
                j += 1;
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! { assert(times@ =~= anchors(x@,y@,start,end)); }
    times
}

#[cfg_attr(verus_keep_ghost, verus_spec(r =>
    requires chars.len() < usize::MAX,
    ensures ({
        let a = anchors(chars@,words@,start,end);
        &&& r.0.len() == chars.len()+1
        &&& forall |k:int| 0 <= k < a.len() ==> #[trigger] super::editing::filled(a,k,r.0@[k])
        &&& r.1.is_some() == (emphasis.is_some() && exists |k:int| 0 < k < chars.len() && a[k] == emphasis)
        &&& r.1.is_some() ==> 0 < r.1.unwrap() < chars.len() && a[r.1.unwrap() as int] == emphasis
        &&& r.1.is_some() ==> spoken(chars@,words@,r.1.unwrap() as int,emphasis)
        &&& r.1.is_some() ==> forall |k:int| r.1.unwrap() < k < chars.len() ==> a[k] != emphasis
    })))]
pub fn align(
    chars: &[char],
    words: &[(i64, char)],
    start: i64,
    end: i64,
    emphasis: Option<i64>,
) -> (Vec<i64>, Option<usize>) {
    let times = measured(chars, words, start, end);
    let onset = emphasis_anchor(&times, emphasis);
    #[cfg(verus_keep_ghost)]
    proof! {
        if onset.is_some() {
            source(chars@,words@,0,0,start,onset.unwrap() as int);
        }
    }
    (interpolate(&times).unwrap(), onset)
}
