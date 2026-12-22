//! Validate a proposed record order independently of maps, sorting and file order.
use super::editing::{self, EditResponse};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn inverse_at(p:Seq<usize>,q:Seq<usize>,i:int)->bool {
        p[i]<q.len() && q[p[i] as int]==i
    }
    pub open spec fn permutation(p:Seq<usize>,q:Seq<usize>,n:nat)->bool {
        &&& p.len()==n && q.len()==n
        &&& forall |i:int| 0<=i<n ==> #[trigger] inverse_at(p,q,i)
        &&& forall |i:int| 0<=i<n ==> #[trigger] inverse_at(q,p,i)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==permutation(order@,rank@,n as nat)))]
pub fn permutation_ok(order: &[usize], rank: &[usize], n: usize) -> bool {
    if order.len() != n || rank.len() != n {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=n,order.len()==n,rank.len()==n,
        forall |j:int| 0<=j<i ==> #[trigger] inverse_at(order@,rank@,j),
        forall |j:int| 0<=j<i ==> #[trigger] inverse_at(rank@,order@,j),
        decreases n-i))]
    while i < n {
        if order[i] >= n || rank[order[i]] != i || rank[i] >= n || order[rank[i]] != i {
            #[cfg(verus_keep_ghost)]
            proof! {
                if permutation(order@,rank@,n as nat){
                    assert(inverse_at(order@,rank@,i as int));
                    assert(inverse_at(rank@,order@,i as int));
                    assert(false);
                }
            }
            return false;
        }
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(inverse_at(order@,rank@,i as int));
            assert(inverse_at(rank@,order@,i as int));
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Evidence {
    pub from: u64,
    pub to: u64,
    pub code: Option<i64>,
    pub accepted: bool,
    pub edition: bool,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn usable(e:Evidence,reconcile:bool)->bool {
        e.code==Some(0i64) || (e.code.is_none() && (e.accepted || reconcile))
    }
    pub open spec fn edge(e:Evidence)->(u64,u64,bool){
        (e.from,e.to,e.code.is_none() && !e.accepted)
    }
    pub open spec fn links(rows:Seq<Evidence>,p:Seq<usize>)->Seq<(u64,u64,bool)> {
        Seq::new(p.len(),|i:int|edge(rows[p[i] as int]))
    }
    pub open spec fn chain(rows:Seq<Evidence>,p:Seq<usize>,q:Seq<usize>,inspect:bool)->bool{
        &&& rows.len()>0 && permutation(p,q,rows.len())
        &&& forall |i:int| 0<=i<p.len() ==> #[trigger] usable(rows[p[i] as int],inspect)
        &&& forall |i:int| 0<=i<p.len() ==> #[trigger] editing::valid_link(links(rows,p),i)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==chain(rows@,order@,rank@,inspect),
    r.is_some() ==> ({
        let (i,v)=r.unwrap();
        &&& i<rows.len() && i==order[order.len()-1]
        &&& v==(rows[i as int].accepted && rows[i as int].edition)
        &&& rows[i as int].code.is_none() && !rows[i as int].accepted ==> inspect && !v
        &&& forall |j:int| 0<=j<rows.len() ==> #[trigger] inverse_at(rank@,order@,j)
    })))]
pub fn tip(
    rows: &[Evidence],
    order: &[usize],
    rank: &[usize],
    inspect: bool,
) -> Option<(usize, bool)> {
    if rows.is_empty() || !permutation_ok(order, rank, rows.len()) {
        return None;
    }
    let mut path = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        permutation(order@,rank@,rows.len() as nat), rows.len()>0,
        i<=order.len(),path@.len()==i,
        forall |k:int| 0<=k<i ==> #[trigger] usable(rows[order[k] as int],inspect),
        forall |k:int| 0<=k<i ==> path@[k]==(#[trigger] links(rows@,order@)[k]),
        decreases order.len()-i))]
    while i < order.len() {
        #[cfg(verus_keep_ghost)]
        proof! {assert(inverse_at(order@,rank@,i as int));}
        let e = rows[order[i]];
        let pending = match editing::edit_response(e.code, e.accepted, inspect) {
            EditResponse::Inspect => true,
            EditResponse::Use => false,
            _ => {
                #[cfg(verus_keep_ghost)]
                proof! {assert(!usable(e,inspect));}
                return None;
            }
        };
        path.push((e.from, e.to, pending));
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(usable(e,inspect));
            assert(links(rows@,order@)[i as int]==edge(e));
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(path@ =~= links(rows@,order@));
        assert(inverse_at(order@,rank@,i-1));
        assert forall |j:int| 0<=j<rows.len() implies #[trigger] inverse_at(rank@,order@,j) by {
            assert(inverse_at(order@,rank@,j));
        }
    }
    if !editing::edit_path(&path, rows.len()) {
        return None;
    }
    let last = order[i - 1];
    #[cfg(verus_keep_ghost)]
    proof! {assert(usable(rows[last as int],inspect));}
    Some((last, rows[last].accepted && rows[last].edition))
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures ({
    let base=if prior.is_some(){prior.unwrap().1@}else{original@};
    &&& r==(cid>0 && (prior.is_none() || (prior.unwrap().0==cid && prior.unwrap().2)) &&
        (!restricted || (base.len()==64 && input.len()==64 && base!=input@)))
})))]
pub fn ready(
    cid: u64,
    prior: Option<(u64, &[u8], bool)>,
    original: &[u8],
    input: &[u8],
    restricted: bool,
) -> bool {
    let previous = match prior {
        Some((id, hash, checked)) => {
            if !editing::edit_current(true, true, checked) {
                return false;
            }
            Some((id, hash))
        }
        None => None,
    };
    editing::replacement_input(cid, previous, original, input, restricted)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==((before.is_none() && after.is_none()) ||
        (before.is_some() && after.is_some() && after.unwrap().1 &&
        before.unwrap()@==after.unwrap().0@))))]
pub fn unchanged(before: Option<&[u8]>, after: Option<(&[u8], bool)>) -> bool {
    match (before, after) {
        (None, None) => true,
        (Some(a), Some((b, v))) => v && editing::same_bytes(a, b),
        _ => false,
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    fn pending_tail(rows:&[Evidence],p:&[usize],q:&[usize],i:usize,inspect:bool)
        requires i<rows.len(),rows[i as int].code.is_none(),!rows[i as int].accepted
    {
        let r=tip(rows,p,q,inspect);
        if let Some((last,v))=r {
            let k=q[i];
            assert(inverse_at(q@,p@,i as int));
            assert(editing::valid_link(links(rows@,p@),k as int));
            assert(links(rows@,p@)[k as int]==edge(rows[i as int]));
            assert(inspect && last==i && !v);
        }
    }
}
