//! The OS supplies a non-following stat and file bytes. Keep the original
//! ledger format including negative times. A rename may change only ctime.
use super::graph::decimal;
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Metadata {
    pub regular: bool,
    pub links: u64,
    pub device: u64,
    pub inode: u64,
    pub bytes: u64,
    pub modified: (i64, i64),
    pub changed: (i64, i64),
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==unique(m)))]
pub fn independent(m: Metadata) -> bool {
    m.regular
        && m.links == 1
        && m.modified.1 >= 0
        && m.modified.1 < 1_000_000_000
        && m.changed.1 >= 0
        && m.changed.1 < 1_000_000_000
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(a==b)))]
fn same(a: Metadata, b: Metadata) -> bool {
    a.regular == b.regular
        && a.links == b.links
        && a.device == b.device
        && a.inode == b.inode
        && a.bytes == b.bytes
        && a.modified.0 == b.modified.0
        && a.modified.1 == b.modified.1
        && a.changed.0 == b.changed.0
        && a.changed.1 == b.changed.1
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(unique(path) && path==fd)))]
pub fn opened(path: Metadata, fd: Metadata) -> bool {
    independent(path) && same(path, fd)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(unique(path) && path==fd && fd==after && after==last && path.bytes==count)))]
pub fn pinned(path: Metadata, fd: Metadata, after: Metadata, last: Metadata, count: usize) -> bool {
    opened(path, fd) && same(fd, after) && same(after, last) && path.bytes == count as u64
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Fingerprint {
    pub stable: String,
    pub full: String,
}
#[cfg(verus_keep_ghost)]
verus! {
    use super::graph::dec;
    pub open spec fn time(t:(i64,i64))->Seq<char>{
        let n=t.0*1000000000+t.1;
        if n<0 {seq!['-']+dec(-n)} else {dec(n)}
    }
    pub open spec fn base(m:Metadata)->Seq<char>{
        dec(m.device as int)+seq![':']+dec(m.inode as int)+seq![':']+
            dec(m.bytes as int)+seq![':']+time(m.modified)
    }
    pub open spec fn unique(m:Metadata)->bool{
        &&& m.regular && m.links==1
        &&& 0<=m.modified.1<1000000000 && 0<=m.changed.1<1000000000
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==time(t)))]
fn stamp(t: (i64, i64)) -> String {
    let n = t.0 as i128 * 1_000_000_000 + t.1 as i128;
    if n < 0 {
        let mut s = String::new();
        s.push('-');
        s.push_str(&decimal((-n) as u128, 0));
        s
    } else {
        decimal(n as u128, 0)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(o=>ensures o.is_some()==unique(m),
    o.is_some() ==> o.unwrap().stable@==base(m) &&
        o.unwrap().full@==base(m)+seq![':']+time(m.changed)))]
pub fn identity(m: Metadata) -> Option<Fingerprint> {
    if !independent(m) {
        return None;
    }
    let mut s = decimal(m.device as u128, 0);
    s.push(':');
    s.push_str(&decimal(m.inode as u128, 0));
    s.push(':');
    s.push_str(&decimal(m.bytes as u128, 0));
    s.push(':');
    s.push_str(&stamp(m.modified));
    let mut full = String::new();
    full.push_str(&s);
    full.push(':');
    full.push_str(&stamp(m.changed));
    Some(Fingerprint { stable: s, full })
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Action {
    Stage,
    Resume,
    Done,
}
#[cfg_attr(verus_keep_ghost,verus_spec(a=>ensures
    (a==Some(Action::Stage))==(present && !staged && same),
    (a==Some(Action::Resume))==(!present && staged),
    (a==Some(Action::Done))==(!present && !staged),
    a.is_none()==(present && (!same || staged))))]
pub fn recover(present: bool, staged: bool, same: bool) -> Option<Action> {
    if present {
        if same && !staged {
            Some(Action::Stage)
        } else {
            None
        }
    } else if staged {
        Some(Action::Resume)
    } else {
        Some(Action::Done)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(
    saved.is_some() && saved.unwrap()@==file.stable@ && expected@.len()>0 &&
    digest@==expected@ && last@==file.full@ && !reappeared)))]
pub fn unlink(
    saved: Option<&str>,
    file: &Fingerprint,
    expected: &str,
    digest: &str,
    last: &str,
    reappeared: bool,
) -> bool {
    matches!(saved,Some(id) if id==file.stable.as_str())
        && !expected.is_empty()
        && digest == expected
        && last == file.full.as_str()
        && !reappeared
}
#[cfg(verus_keep_ghost)]
verus! {
    fn interrupted(m:Metadata,prior:&str,digest:&str,read:&str,last:&str,reappeared:bool){
        let first=recover(true,false,true);
        let resumed=recover(false,true,false);
        let finished=recover(false,false,false);
        assert(first==Some(Action::Stage) && resumed==Some(Action::Resume) && finished==Some(Action::Done));
        let Some(observation)=identity(m) else{return;};
        let ok=unlink(Some(prior),&observation,digest,read,last,reappeared);
        assert(ok ==> unique(m) && prior@==base(m) && read@==digest@ && !reappeared);
        assert(ok ==> last@==prior@+seq![':']+time(m.changed));
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Piece<'a> {
    End,
    Retry,
    Data(&'a [u8]),
}

// The file reader reports how many bytes it initialized. A short read
// must never feed the stale suffix of a previous block to the provider.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    match read {Ok(n)=>n<=buf.len(),Err(e)=>interrupted.requires((&e,))},
    ensures match read {
        Ok(n)=>if n==0 {out==Ok(Piece::End)} else {
            match out {Ok(Piece::Data(s))=>s@==buf@.take(n as int),_=>false}
        },
        Err(e)=>exists|retry:bool| #[trigger] interrupted.ensures((&e,),retry)
            && out==if retry {Ok(Piece::Retry)} else {Err(e)},
    }))]
pub fn piece<'a, E, F: FnOnce(&E) -> bool>(
    buf: &'a [u8],
    read: Result<usize, E>,
    interrupted: F,
) -> Result<Piece<'a>, E> {
    match read {
        Ok(0) => Ok(Piece::End),
        Ok(n) => Ok(Piece::Data(buf.split_at(n).0)),
        Err(e) => {
            let retry = interrupted(&e);
            #[cfg(verus_keep_ghost)]
            proof! {assert(interrupted.ensures((&e,),retry));}
            if retry { Ok(Piece::Retry) } else { Err(e) }
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    // Induction step over any finite sequence of File::read observations.
    // No termination or digest property is needed to maintain this prefix.
    pub fn advance<'a,E,F:FnOnce(&E)->bool>(
        Ghost(file):Ghost<Seq<u8>>,Ghost(sent):Ghost<Seq<u8>>,
        buf:&'a [u8],read:Result<usize,E>,interrupt:F)->(out:Result<Piece<'a>,E>)
        requires sent.len()<=file.len(), sent==file.take(sent.len() as int),
            match read {
                Err(e)=>interrupt.requires((&e,)),
                Ok(n)=>n<=buf.len() && sent.len()+n<=file.len() &&
                    (n==0 ==> sent.len()==file.len()) &&
                    buf@.take(n as int)==file.subrange(sent.len() as int,sent.len()+n),
            }
        ensures match out {
            Err(e)=>read==Err(e),
            Ok(Piece::Retry)=>read.is_err() && sent==file.take(sent.len() as int),
            Ok(Piece::End)=>read==Ok(0usize) && sent==file,
            Ok(Piece::Data(bytes))=>read==Ok(bytes.len()) && bytes.len()>0 &&
                sent.len()+bytes.len()<=file.len() &&
                sent+bytes@==file.take(sent.len()+bytes.len()),
        }
    {
        proof {
            if let Ok(n)=read {
                if n==0 {assert(sent =~= file);}
                else {
                    assert(sent+buf@.take(n as int) =~= file.take(sent.len()+n));
                }
            }
        }
        piece(buf,read,interrupt)
    }

    #[verifier::prophetic]
    pub open spec fn loaded<'a,P,E,S:FnOnce(&'a str)->Result<P,E>,
        C:FnOnce(&P)->Result<(),E>,H:FnOnce(&P)->Result<String,E>>(
        key:&'a str,safe:S,check:C,digest:H,out:Result<(&'a str,String),E>)->bool {
        exists|p:Result<P,E>| #[trigger] safe.ensures((key,),p) && match p {
            Err(e)=>out==Err(e),
            Ok(file)=>exists|ok:Result<(),E>| #[trigger] check.ensures((&file,),ok) && match ok {
                Err(e)=>out==Err(e),
                Ok(())=>exists|hash:Result<String,E>| #[trigger] digest.ensures((&file,),hash) &&
                    out==match hash {Err(e)=>Err(e),Ok(value)=>Ok((key,value))},
            },
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    safe.requires((key,)),forall|file:&P| #[trigger] check.requires((file,)),
    forall|file:&P| #[trigger] digest.requires((file,)),
    ensures loaded(key,safe,check,digest,out),
        match out {Ok((path,_))=>path==key,Err(_)=>true}))]
pub fn asset<'a, P, E, S, C, H>(
    key: &'a str,
    safe: S,
    check: C,
    digest: H,
) -> Result<(&'a str, String), E>
where
    S: FnOnce(&'a str) -> Result<P, E>,
    C: FnOnce(&P) -> Result<(), E>,
    H: FnOnce(&P) -> Result<String, E>,
{
    let p = safe(key);
    #[cfg(verus_keep_ghost)]
    proof! {assert(safe.ensures((key,),p));}
    let file = p?;
    let valid = check(&file);
    #[cfg(verus_keep_ghost)]
    proof! {assert(check.ensures((&file,),valid));}
    valid?;
    let hash = digest(&file);
    #[cfg(verus_keep_ghost)]
    proof! {assert(digest.ensures((&file,),hash));}
    Ok((key, hash?))
}
