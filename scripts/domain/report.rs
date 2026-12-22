//! The live program serializes these exact field names. Verification checks
//! the mapping from the verdict, not a second representation of a receipt.
use super::edition::Verdict;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize))]
pub struct Report<'a, V> {
    pub bvid: &'a str,
    pub old_cid: u64,
    pub cid: u64,
    pub title: &'a str,
    pub cover: &'a str,
    pub target: Option<&'a str>,
    pub episode_id: Option<u64>,
    pub episode_bound: bool,
    pub video_only: bool,
    pub video_hash: &'a V,
    pub verified: bool,
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.bvid==t.bvid && r.old_cid==t.old_cid && r.cid==t.cid && r.title==t.title,
    r.cover==cover && r.target==t.target && r.episode_id==t.episode_id,
    r.episode_bound==t.episode_bound && r.video_only==t.video_only &&
        r.video_hash==video_hash && r.verified==t.verified))]
pub fn output<'a, V>(t: Verdict<'a>, cover: &'a str, video_hash: &'a V) -> Report<'a, V> {
    Report {
        bvid: t.bvid,
        old_cid: t.old_cid,
        cid: t.cid,
        title: t.title,
        cover,
        target: t.target,
        episode_id: t.episode_id,
        episode_bound: t.episode_bound,
        video_only: t.video_only,
        video_hash,
        verified: t.verified,
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    use super::edition::{Doc, Evidence, allowed, check, linked, missing, planned};
    use super::tree::{field, unsigned};

    // Same two production calls as audit::edition. The basename conversion
    // and original hash are independent of the three membership fields.
    fn receipt<'a,V>(p:&Doc<'a>,r:&Doc<'a>,d:&Doc<'a>,v:&Doc<'a>,f:&Evidence,
        cover:&'a str,hash:&'a V) -> (result:Option<Report<'a,V>>)
        ensures
            result.is_some()==allowed(*p,*r,*d,*v,*f),
            result.is_some() ==> ({
                let y=result.unwrap();
                let planned_id=planned(*p,*r);
                let collection=!missing(field(*p,"target"));
                &&& y.cid==unsigned(field(*r,"new_cid")) && y.cid!=y.old_cid
                &&& y.target.is_some()==collection
                &&& y.episode_id.is_some()==collection
                &&& y.episode_bound==(collection && planned_id.is_some())
                &&& y.episode_bound ==> y.episode_id==planned_id
                &&& y.verified==(!collection || y.episode_bound || linked(*p))
                &&& collection ==> y.episode_id.unwrap()>0
                &&& collection && !linked(*p) && planned_id.is_none() ==> !y.verified && !y.episode_bound
                &&& linked(*p) && planned_id.is_none() ==> y.verified && !y.episode_bound
            })
    {
        let verdict=check(p,r,d,v,f)?;
        Some(output(verdict,cover,hash))
    }
}
