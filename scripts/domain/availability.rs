//! Project each row exactly once and compute the three flags from the same
//! input. No data and a complete empty day have different JSON shapes.
use super::listing;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Input {
    pub id: String,
    pub start: String,
    pub radio: bool,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize))]
pub struct Item<'a> {
    pub live_id: &'a str,
    pub started_at: &'a str,
    pub kind: &'static str,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize))]
pub struct Counts {
    pub live: usize,
    pub radio: usize,
    pub total: usize,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize))]
pub struct Summary<'a> {
    pub complete: bool,
    pub has_replay: Option<bool>,
    pub has_live: Option<bool>,
    pub has_radio: Option<bool>,
    pub counts: Option<Counts>,
    pub items: Option<Vec<Item<'a>>>,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn entry(raw:Input,i:Item)->bool{
        &&& i.live_id@==raw.id@ && i.started_at@==raw.start@
        &&& i.kind==(if raw.radio {"radio"} else {"live"})
    }
    pub open spec fn summary(rows:Option<&[Input]>,s:Summary)->bool{
        match rows{
            None=>!s.complete && s.has_replay.is_none() && s.has_radio.is_none() &&
                s.has_live.is_none() && s.counts.is_none() && s.items.is_none(),
            Some(a)=>{
                let n=a@.len();
                let c=s.counts.unwrap();
                let t=s.items.unwrap();
                let kinds=Seq::new(n,|k:int|a[k].radio);
                &&& s.complete && s.counts.is_some() && s.items.is_some()
                &&& c.total==n && c.radio+c.live==n && c.radio==listing::radios(kinds,n)
                &&& s.has_replay==Some(n>0) && s.has_radio==Some(c.radio>0) && s.has_live==Some(c.live>0)
                &&& (c.radio>0)==(exists |k:int| 0<=k<n && (#[trigger] a[k]).radio)
                &&& (c.live>0)==(exists |k:int| 0<=k<n && !(#[trigger] a[k]).radio)
                &&& t.len()==n && forall |k:int| 0<=k<n ==> entry(a[k],#[trigger] t@[k])
            }
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures summary(rows,s)))]
pub fn project(rows: Option<&[Input]>) -> Summary<'_> {
    let Some(a) = rows else {
        return Summary {
            complete: false,
            has_replay: None,
            has_live: None,
            has_radio: None,
            counts: None,
            items: None,
        };
    };
    let mut kinds = Vec::with_capacity(a.len());
    let mut items = Vec::with_capacity(a.len());
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len(),items.len()==i,kinds.len()==i,
        forall |k:int| 0<=k<i ==> #[trigger] kinds@[k]==a[k].radio,
        forall |k:int| 0<=k<i ==> entry(a[k],#[trigger] items@[k]),decreases a.len()-i))]
    while i < a.len() {
        let raw = &a[i];
        kinds.push(raw.radio);
        items.push(Item {
            live_id: raw.id.as_str(),
            started_at: raw.start.as_str(),
            kind: if raw.radio { "radio" } else { "live" },
        });
        i += 1;
    }
    let state = listing::presence(Some(&kinds));
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(kinds@ =~= Seq::new(a@.len(),|k:int|a[k].radio));
        if state.radio>0{
            let k=choose |k:int| 0<=k<a.len() && #[trigger] kinds@[k];
            assert(a[k].radio);
        }
        if state.video>0{
            let k=choose |k:int| 0<=k<a.len() && !(#[trigger] kinds@[k]);
            assert(!a[k].radio);
        }
        assert forall |k:int| 0<=k<a.len() && (#[trigger] a[k]).radio implies state.radio>0 by {
            assert(kinds@[k]==a[k].radio);
        }
        assert forall |k:int| 0<=k<a.len() && !(#[trigger] a[k]).radio implies state.video>0 by {
            assert(kinds@[k]==a[k].radio);
        }
    }
    let (any, video, audio) = state.status.unwrap();
    Summary {
        complete: true,
        has_replay: Some(any),
        has_live: Some(video),
        has_radio: Some(audio),
        counts: Some(Counts {
            live: state.video,
            radio: state.radio,
            total: items.len(),
        }),
        items: Some(items),
    }
}
