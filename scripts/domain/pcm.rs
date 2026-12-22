//! Mono s16le at 16 kHz. Compare equal-length windows in integer PCM units.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn signed(lo:u8,hi:u8)->int {
        lo+256*hi-(if hi>=128 {65536int} else {0int})
    }
    pub open spec fn sample(b:Seq<u8>,i:int)->int { signed(b[2*i],b[2*i+1]) }
    pub open spec fn sum(b:Seq<u8>,base:int,n:nat)->int decreases n {
        if n==0 {0} else {
            let v=sample(b,base+n-1);
            sum(b,base,(n-1) as nat)+v*v
        }
    }
    pub open spec fn score(b:Seq<u8>,i:int)->int {sum(b,160000+800*i,8000)}
    pub open spec fn quiet(b:Seq<u8>,i:int)->bool {
        forall |j:int| 160000+800*i<=j<168000+800*i ==> #[trigger] sample(b,j)==0
    }
    fn roundtrip(x:i16) {
        let pair=encode(x);
        let result=decode(pair[0],pair[1]);
        assert(result==x);
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    signed(r[0],r[1])==x,r[0]==x%256,r[1]==(x/256)%256))]
pub fn encode(x: i16) -> [u8; 2] {
    let n = if x < 0 { x as i32 + 65536 } else { x as i32 };
    [(n % 256) as u8, (n / 256) as u8]
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==signed(lo,hi),
    r%256==lo,(r/256)%256==hi))]
pub fn decode(lo: u8, hi: u8) -> i16 {
    let n = lo as i32 + 256 * hi as i32;
    if hi >= 128 {
        (n - 65536) as i16
    } else {
        n as i16
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==v*v && r<=1073741824, (r==0)==(v==0)))]
fn square(v: i16) -> u64 {
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(0<=v*v<=1073741824 && (v*v==0)==(v==0)) by(nonlinear_arith)
            requires -32768<=v<=32767;
    }
    (v as i32 * v as i32) as u64
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires total<=8589934592000,power<=1073741824,
    ensures r==total+power,(r==0)==(total==0 && power==0)))]
fn add(total: u64, power: u64) -> u64 {
    total + power
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires b.len()==576000,k<=150,
    ensures r==score(b@,k as int), (r==0)==quiet(b@,k as int)))]
fn energy(b: &[u8], k: usize) -> u64 {
    let base = 160000 + k * 800;
    let mut i = 0usize;
    let mut total = 0u64;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=8000,b.len()==576000,base==160000+k*800,k<=150,
        total==sum(b@,base as int,i as nat),total<=1073741824*i,
        (total==0)==(forall |j:int| base<=j<base+i ==> #[trigger] sample(b@,j)==0),
        decreases 8000-i))]
    while i < 8000 {
        let p = 2 * (base + i);
        let v = decode(b[p], b[p + 1]);
        let power = square(v);
        let next = add(total, power);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(total<=8589934592000);
            assert(power<=1073741824);
            assert(sample(b@,base+i)==v);
            if next==0 {
                assert(total==0 && power==0);
                assert(v==0);
                assert forall |j:int| base<=j<base+i+1 implies #[trigger] sample(b@,j)==0 by {
                    if j==base+i {assert(sample(b@,j)==v);}
                }
            }
            if forall |j:int| base<=j<base+i+1 ==> #[trigger] sample(b@,j)==0 {
                assert(sample(b@,base+i)==0);
                assert(forall |j:int| base<=j<base+i ==> #[trigger] sample(b@,j)==0);
                assert(total==0 && power==0);
            }
        }
        total = next;
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(sample(b@,base+i)==v);
            assert(total==sum(b@,base as int,(i+1) as nat));
        }
        i += 1;
    }
    total
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(0<b.len()<=576000 && b.len()%2==0),
    r.is_some() ==> 0<r.unwrap()*2<=b.len(),
    r.is_some() && b.len()<576000 ==> r.unwrap()*2==b.len(),
    b.len()==576000 ==> ({
        let k=r.unwrap()/800-205;
        &&& 0<=k<=150 && r.unwrap()==(k+205)*800
        &&& forall |i:int| 0<=i<=150 ==> score(b@,k) <= #[trigger] score(b@,i)
        &&& forall |i:int| 0<=i<k ==> score(b@,k) < #[trigger] score(b@,i)
        &&& forall |i:int| 0<=i<=150 && #[trigger] quiet(b@,i) ==> quiet(b@,k) && k<=i
    })))]
pub fn segment(b: &[u8]) -> Option<usize> {
    if b.is_empty() || b.len() > 576000 || b.len() % 2 == 1 {
        return None;
    }
    if b.len() < 576000 {
        return super::speech_cut(b.len() / 2, &[]);
    }
    let mut scores = Vec::new();
    let mut k = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        b.len()==576000,scores@.len()==k<=151,
        forall |i:int| 0<=i<k ==> #[trigger] scores@[i]==score(b@,i) && ((scores@[i]==0)==quiet(b@,i)),
        decreases 151-k))]
    while k < 151 {
        scores.push(energy(b, k));
        k += 1;
    }
    let cut = super::speech_cut(288000, &scores).unwrap();
    #[cfg(verus_keep_ghost)]
    proof! {
        let best=cut/800-205;
        assert(scores@[best]==score(b@,best));
        assert forall |i:int| 0<=i<=150 implies score(b@,best)<= #[trigger] score(b@,i) by {
            assert(scores@[best]<=scores@[i]);
        }
        assert forall |i:int| 0<=i<best implies score(b@,best)< #[trigger] score(b@,i) by {
            assert(scores@[best]<scores@[i]);
        }
        assert forall |i:int| 0<=i<=150 && #[trigger] quiet(b@,i) implies quiet(b@,best) && best<=i by {
            assert(scores@[i]==0);
        }
    }
    Some(cut)
}

#[cfg(verus_keep_ghost)]
verus! {
    fn consumption(b:&[u8],start:u64) {
        let result=segment(b);
        if let Some(cut)=result {
            let advanced=super::pcm_advance(start,cut,b.len());
            assert(advanced.is_some()==(start+cut<=u64::MAX));
            if let Some((next,left))=advanced {
                assert(next>start && next*2+left==start*2+b.len() && left<b.len());
                assert(b.len()<576000 ==> left==0);
            }
            if b.len()==576000 {
                assert(quiet(b@,0) ==> cut==164000);
                assert(quiet(b@,150) && (forall |i:int| 0<=i<150 ==> ! #[trigger] quiet(b@,i)) ==> cut==284000);
            }
        }
    }
}
