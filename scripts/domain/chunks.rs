//! Streaming reads may be short. Only EOF or a full buffer seals a chunk.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(used<capacity && n<=capacity-used),
    r.is_some() ==> r.unwrap().0==used+n && r.unwrap().0<=capacity &&
        (r.unwrap().1==(n==0 || used+n==capacity)) &&
        (r.unwrap().0==0 <==> (used==0 && n==0)) &&
        (!r.unwrap().1 ==> used<r.unwrap().0<capacity)))]
pub fn advance(capacity: usize, used: usize, n: usize) -> Option<(usize, bool)> {
    if used >= capacity || n > capacity - used {
        return None;
    }
    let end = used + n;
    Some((end, n == 0 || end == capacity))
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn total(a:Seq<usize>,n:nat)->int decreases n{
        if n==0 {0} else {total(a,(n-1) as nat)+a[n-1]}
    }
    fn short_reads(cap:usize,reads:&[usize])
        requires cap>0,total(reads@,reads.len() as nat)<cap,
            forall |i:int| 0<=i<reads.len() ==> (#[trigger] reads[i])>0
    {
        let mut used=0usize;
        let mut k=0usize;
        while k<reads.len()
            invariant k<=reads.len(),used==total(reads@,k as nat),used<cap,
                total(reads@,reads.len() as nat)<cap,
                forall |i:int| 0<=i<reads.len() ==> (#[trigger] reads[i])>0
            decreases reads.len()-k
        {
            proof{
                monotone(reads@,(k+1) as nat,reads.len() as nat);
                reveal_with_fuel(total,2);
                assert(total(reads@,(k+1) as nat)==used+reads[k as int]);
            }
            let next=advance(cap,used,reads[k]).unwrap();
            assert(!next.1);
            used=next.0;
            k+=1;
        }
        let eof=advance(cap,used,0).unwrap();
        assert(eof.1 && eof.0==total(reads@,reads.len() as nat));
    }
    proof fn monotone(a:Seq<usize>,i:nat,j:nat)
        requires i<=j<=a.len()
        ensures total(a,i)<=total(a,j)
        decreases j-i
    {
        if i<j {monotone(a,i,(j-1) as nat); assert(a[j-1]>=0);}
    }
}
