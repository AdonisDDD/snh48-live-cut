//! Source registration borrows the caller's connection. A digest change
//! must pass the existing replacement guard before the upsert.
use super::sql::{
    Plan,
    Value::{Int, Null, Text},
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Revision<'a> {
    pub member: i64,
    pub live: &'a str,
    pub digest: &'a str,
    pub stamp: &'a str,
    pub origin: &'a str,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn lookup(r:Revision,p:Plan)->bool {
        &&& p.sql@=="SELECT digest FROM source_revisions WHERE member_id=? AND live_id=?"@
        &&& p.args@==seq![Int(r.member),Text(r.live)]
    }
    pub open spec fn upsert(r:Revision,p:Plan)->bool {
        &&& p.sql@=="INSERT INTO source_revisions VALUES(?,?,?,?,?,1) ON CONFLICT(member_id,live_id) DO UPDATE SET stamp=excluded.stamp,revision=revision+(digest<>excluded.digest),digest=excluded.digest,origin=excluded.origin"@
        &&& p.args@==seq![Int(r.member),Text(r.live),Text(r.digest),Text(r.stamp),Text(r.origin)]
    }

    // In the absence of a key conflict the six columns are the five
    // positional arguments followed by the literal integer in VALUES.
    pub type Key = (i64,Seq<char>);
    pub type Data = (Seq<char>,Seq<char>,Seq<char>,i64);
    pub open spec fn owner(p:Plan)->Option<Key> {
        if p.args@.len()<2 {None}
        else {match (p.args@[0],p.args@[1]) {
            (Int(m),Text(l))=>Some((m,l@)),
            _=>None,
        }}
    }
    pub open spec fn first_row(p:Plan,prior:Map<Key,Data>)->Option<Map<Key,Data>> {
        if p.args@.len()!=5 || owner(p).is_none() || prior.contains_key(owner(p).unwrap()) {None}
        else {match (p.args@[2],p.args@[3],p.args@[4]) {
            (Text(d),Text(s),Text(o))=>if o@=="manual"@ || o@=="download"@ || o@=="existing"@ {
                Some(prior.insert(owner(p).unwrap(),(d@,s@,o@,1i64)))
            } else {None},
            _=>None,
        }}
    }

    pub proof fn first_columns(r:Revision,q:Plan,p:Plan,prior:Map<Key,Data>)
        requires lookup(r,q),upsert(r,p),!prior.contains_key((r.member,r.live@)),
            r.origin@=="manual"@ || r.origin@=="download"@ || r.origin@=="existing"@
        ensures owner(q)==Some((r.member,r.live@)),owner(q)==owner(p),
            !prior.contains_key(owner(q).unwrap()),first_row(p,prior).is_some(),
            first_row(p,prior).unwrap()==prior.insert((r.member,r.live@),(r.digest@,r.stamp@,r.origin@,1i64)),
            first_row(p,prior).unwrap()[owner(q).unwrap()]==(r.digest@,r.stamp@,r.origin@,1i64),
            forall|k:Key| k!=(r.member,r.live@) && prior.contains_key(k) ==>
                #[trigger] first_row(p,prior).unwrap()[k]==prior[k]
    {
        assert(owner(q)==Some((r.member,r.live@)));
        assert(owner(p)==owner(q));
        assert(first_row(p,prior)==Some(prior.insert((r.member,r.live@),(r.digest@,r.stamp@,r.origin@,1i64))));
    }

    #[verifier::prophetic]
    pub open spec fn saved<'a,D,E,X:FnOnce(&D,Plan<'a>)->Result<usize,E>>(
        db:&D,r:Revision<'a>,execute:X,out:Result<(),E>)->bool {
        exists|p:Plan<'a>,n:Result<usize,E>| upsert(r,p) &&
            #[trigger] execute.ensures((db,p),n) &&
            out==match n {Ok(_)=>Ok(()),Err(e)=>Err(e)}
    }

    #[verifier::prophetic]
    pub open spec fn registered<'a,D,E,Q:FnOnce(&D,Plan<'a>,usize)->Result<Option<String>,E>,
        G:FnOnce(&D,i64,&str)->Result<(),E>,X:FnOnce(&D,Plan<'a>)->Result<usize,E>>(
        db:&D,r:Revision<'a>,read:Q,replace:G,execute:X,out:Result<(),E>)->bool {
        exists|q:Plan<'a>,old:Result<Option<String>,E>| lookup(r,q) &&
            #[trigger] read.ensures((db,q,0usize),old) && match old {
                Err(e)=>out==Err(e),
                Ok(previous)=>if previous.is_some() && previous.unwrap()@!=r.digest@ {
                    exists|guard:Result<(),E>| #[trigger] replace.ensures((db,r.member,r.live),guard) &&
                        match guard {Err(e)=>out==Err(e),Ok(())=>saved(db,r,execute,out)}
                } else {saved(db,r,execute,out)},
            }
    }

    pub proof fn first_result<'a,D,E,Q:FnOnce(&D,Plan<'a>,usize)->Result<Option<String>,E>,
        G:FnOnce(&D,i64,&str)->Result<(),E>,X:FnOnce(&D,Plan<'a>)->Result<usize,E>>(
        db:&D,r:Revision<'a>,read:Q,replace:G,execute:X,out:Result<(),E>,reported:Result<usize,E>)
        requires registered(db,r,read,replace,execute,out),
            forall|q:Plan<'a>,old:Result<Option<String>,E>| lookup(r,q) &&
                #[trigger] read.ensures((db,q,0usize),old) ==> old==Ok(None),
            forall|p:Plan<'a>,n:Result<usize,E>| upsert(r,p) &&
                #[trigger] execute.ensures((db,p),n) ==> n==reported
        ensures out==match reported {Ok(_)=>Ok(()),Err(e)=>Err(e)},
            exists|p:Plan<'a>| upsert(r,p) && #[trigger] execute.ensures((db,p),reported)
    {
        let (q,old)=choose|q:Plan<'a>,old:Result<Option<String>,E>| lookup(r,q) &&
            #[trigger] read.ensures((db,q,0usize),old) && match old {
                Err(e)=>out==Err(e),
                Ok(previous)=>if previous.is_some() && previous.unwrap()@!=r.digest@ {
                    exists|guard:Result<(),E>| #[trigger] replace.ensures((db,r.member,r.live),guard) &&
                        match guard {Err(e)=>out==Err(e),Ok(())=>saved(db,r,execute,out)}
                } else {saved(db,r,execute,out)},
            };
        assert(old==Ok(None));
        assert(saved(db,r,execute,out));
        let (p,n)=choose|p:Plan<'a>,n:Result<usize,E>| upsert(r,p) &&
            #[trigger] execute.ensures((db,p),n) &&
            out==match n {Ok(_)=>Ok(()),Err(e)=>Err(e)};
        assert(n==reported);
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|q:Plan<'a>| lookup(r,q) ==> #[trigger] read.requires((db,q,0usize)),
    replace.requires((db,r.member,r.live)),
    forall|p:Plan<'a>| upsert(r,p) ==> #[trigger] execute.requires((db,p)),
    ensures registered(db,r,read,replace,execute,out)))]
pub fn register<'a, D, E, Q, G, X>(
    db: &D,
    r: Revision<'a>,
    read: Q,
    replace: G,
    execute: X,
) -> Result<(), E>
where
    Q: FnOnce(&D, Plan<'a>, usize) -> Result<Option<String>, E>,
    G: FnOnce(&D, i64, &str) -> Result<(), E>,
    X: FnOnce(&D, Plan<'a>) -> Result<usize, E>,
{
    let query = Plan {
        sql: "SELECT digest FROM source_revisions WHERE member_id=? AND live_id=?",
        args: vec![Int(r.member), Text(r.live)],
    };
    #[cfg(verus_keep_ghost)]
    proof! {assert(lookup(r,query));}
    let old = read(db, query, 0);
    #[cfg(verus_keep_ghost)]
    proof! {assert(read.ensures((db,query,0usize),old));}
    let changed = match old? {
        Some(prior) => prior.as_str() != r.digest,
        None => false,
    };
    if changed {
        let allowed = replace(db, r.member, r.live);
        #[cfg(verus_keep_ghost)]
        proof! {assert(replace.ensures((db,r.member,r.live),allowed));}
        allowed?;
    }
    let write = Plan {
        sql: "INSERT INTO source_revisions VALUES(?,?,?,?,?,1) ON CONFLICT(member_id,live_id) DO UPDATE SET stamp=excluded.stamp,revision=revision+(digest<>excluded.digest),digest=excluded.digest,origin=excluded.origin",
        args: vec![
            Int(r.member),
            Text(r.live),
            Text(r.digest),
            Text(r.stamp),
            Text(r.origin),
        ],
    };
    #[cfg(verus_keep_ghost)]
    proof! {assert(upsert(r,write));}
    let result = execute(db, write);
    #[cfg(verus_keep_ghost)]
    proof! {assert(execute.ensures((db,write),result));}
    result?;
    Ok(())
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="SELECT path,digest,segments,complete,cache_key FROM transcripts WHERE member_id=? AND live_id=? AND cache_key=?"@,
    p.args@==seq![Int(member),Text(live),Text(key)]))]
pub fn prior<'a>(member: i64, live: &'a str, key: &'a str) -> Plan<'a> {
    Plan {
        sql: "SELECT path,digest,segments,complete,cache_key FROM transcripts WHERE member_id=? AND live_id=? AND cache_key=?",
        args: vec![Int(member), Text(live), Text(key)],
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Transcript<'a> {
    pub member: i64,
    pub live: &'a str,
    pub key: &'a str,
    pub path: &'a str,
    pub digest: &'a str,
    pub segments: usize,
    pub text: &'a str,
}

// Keep the segment count in the driver's checked usize representation.
pub type Fields<'a> = (i64, &'a str, &'a str, &'a str, &'a str, usize);

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn columns<'a>(r:Transcript<'a>)->Fields<'a> {
        (r.member,r.live,r.key,r.path,r.digest,r.segments)
    }
    pub open spec fn insert(sql:&str)->bool {
        sql@=="INSERT OR REPLACE INTO transcripts VALUES(?,?,?,?,?,?,1)"@
    }

    #[verifier::prophetic]
    pub open spec fn analyzed<'a,T,R,E,A:FnOnce(&T,Transcript<'a>)->Result<R,E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,row:Transcript<'a>,analyze:A,commit:C,out:Result<R,E>)->bool {
        exists|a:Result<R,E>| #[trigger] analyze.ensures((&tx,row),a) && match a {
            Err(e)=>out==Err(e),
            Ok(data)=>exists|c:Result<(),E>| #[trigger] commit.ensures((tx,),c) &&
                out==match c {Ok(())=>Ok(data),Err(e)=>Err(e)},
        }
    }

    #[verifier::prophetic]
    pub open spec fn stored<'a,T,R,E,X:FnOnce(&T,&'static str,Fields<'a>)->Result<usize,E>,
        A:FnOnce(&T,Transcript<'a>)->Result<R,E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,row:Transcript<'a>,execute:X,analyze:A,commit:C,out:Result<R,E>)->bool {
        exists|sql:&'static str,n:Result<usize,E>| insert(sql) &&
            #[trigger] execute.ensures((&tx,sql,columns(row)),n) && match n {
                Err(e)=>out==Err(e),
                Ok(_)=>analyzed(tx,row,analyze,commit,out),
            }
    }

    pub type CacheKey = (i64,Seq<char>,Seq<char>);
    pub type CacheRow = (Seq<char>,Seq<char>,i64,i64);
    pub type Cache = Map<CacheKey,CacheRow>;

    pub open spec fn written(table:Cache,b:Fields)->Cache {
        table.insert((b.0,b.1@,b.2@),(b.3@,b.4@,b.5 as i64,1i64))
    }
    pub open spec fn selected(table:Cache,p:Plan)->Option<(Seq<char>,Seq<char>,i64,bool,Seq<char>)> {
        if p.args@.len()!=3 {None} else {
            match (p.args@[0],p.args@[1],p.args@[2]) {
                (Int(m),Text(l),Text(k))=>{
                    let id=(m,l@,k@);
                    if !table.contains_key(id) {None} else {
                        let row=table[id];
                        Some((row.0,row.1,row.2,row.3!=0,k@))
                    }
                },
                _=>None,
            }
        }
    }

    pub proof fn binding(r:Transcript,p:Plan,b:Fields,table:Cache)
        requires p.sql@=="SELECT path,digest,segments,complete,cache_key FROM transcripts WHERE member_id=? AND live_id=? AND cache_key=?"@,
            p.args@==seq![Int(r.member),Text(r.live),Text(r.key)],b==columns(r),
            !table.contains_key((r.member,r.live@,r.key@)),r.segments<=i64::MAX
        ensures selected(table,p).is_none(),
            selected(written(table,b),p)==Some((r.path@,r.digest@,r.segments as i64,true,r.key@)),
            b.5 as i64==r.segments,
            forall|k:CacheKey| table.contains_key(k) ==>
                written(table,b).contains_key(k) && #[trigger] written(table,b)[k]==table[k]
    {
        let id=(r.member,r.live@,r.key@);
        assert(written(table,b)[id]==(r.path@,r.digest@,r.segments as i64,1i64));
        assert forall|k:CacheKey| table.contains_key(k) implies
            written(table,b).contains_key(k) && #[trigger] written(table,b)[k]==table[k] by {
            assert(k!=id);
        }
    }

    pub proof fn outcome<'a,T,R,E,X:FnOnce(&T,&'static str,Fields<'a>)->Result<usize,E>,
        A:FnOnce(&T,Transcript<'a>)->Result<R,E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,row:Transcript<'a>,execute:X,analyze:A,commit:C,out:Result<R,E>,
        write:Result<usize,E>,analysis:Result<R,E>,end:Result<(),E>)
        requires stored(tx,row,execute,analyze,commit,out),
            forall|s:&'static str,n:Result<usize,E>| insert(s) &&
                #[trigger] execute.ensures((&tx,s,columns(row)),n) ==> n==write,
            write.is_ok() ==> forall|a:Result<R,E>| #[trigger] analyze.ensures((&tx,row),a) ==> a==analysis,
            write.is_ok() && analysis.is_ok() ==>
                forall|c:Result<(),E>| #[trigger] commit.ensures((tx,),c) ==> c==end
        ensures out==match write {
            Err(e)=>Err(e),
            Ok(_)=>match analysis {Err(e)=>Err(e),Ok(data)=>match end {Err(e)=>Err(e),Ok(())=>Ok(data)}},
        }
    {
        let (s,n)=choose|s:&'static str,n:Result<usize,E>| insert(s) &&
            #[trigger] execute.ensures((&tx,s,columns(row)),n) && match n {
                Err(e)=>out==Err(e),Ok(_)=>analyzed(tx,row,analyze,commit,out),
            };
        assert(n==write);
        if write.is_ok() {
            assert(analyzed(tx,row,analyze,commit,out));
            let a=choose|a:Result<R,E>| #[trigger] analyze.ensures((&tx,row),a) && match a {
                Err(e)=>out==Err(e),
                Ok(data)=>exists|c:Result<(),E>| #[trigger] commit.ensures((tx,),c) &&
                    out==match c {Ok(())=>Ok(data),Err(e)=>Err(e)},
            };
            assert(a==analysis);
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|sql:&'static str| insert(sql) ==> #[trigger] execute.requires((&tx,sql,columns(row))),
    analyze.requires((&tx,row)),commit.requires((tx,)),
    ensures stored(tx,row,execute,analyze,commit,out)))]
pub fn store<'a, T, R, E, X, A, C>(
    tx: T,
    row: Transcript<'a>,
    execute: X,
    analyze: A,
    commit: C,
) -> Result<R, E>
where
    X: FnOnce(&T, &'static str, Fields<'a>) -> Result<usize, E>,
    A: FnOnce(&T, Transcript<'a>) -> Result<R, E>,
    C: FnOnce(T) -> Result<(), E>,
{
    let sql = "INSERT OR REPLACE INTO transcripts VALUES(?,?,?,?,?,?,1)";
    let args = (
        row.member,
        row.live,
        row.key,
        row.path,
        row.digest,
        row.segments,
    );
    let written = execute(&tx, sql, args);
    #[cfg(verus_keep_ghost)]
    proof! {assert(execute.ensures((&tx,sql,columns(row)),written));}
    written?;
    let observed = analyze(&tx, row);
    #[cfg(verus_keep_ghost)]
    proof! {assert(analyze.ensures((&tx,row),observed));}
    let data = observed?;
    let committed = commit(tx);
    #[cfg(verus_keep_ghost)]
    proof! {assert(commit.ensures((tx,),committed));}
    committed?;
    Ok(data)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Analysis<'a> {
    pub member: i64,
    pub text: &'a str,
    pub count: usize,
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn reported<D,R,V,E,H:FnOnce(Vec<R>,&str,usize,&'static str)->Result<Vec<V>,E>,
        P:FnOnce(&'static str,Vec<V>,&'static str,bool),L:FnOnce(&D,i64)->Result<V,E>>(
        db:&D,job:Analysis,rules:Vec<R>,hits:H,put:P,list:L,out:Result<Option<(V,bool)>,E>)->bool {
        if rules.len()==0 {out==Ok(None)} else {
            exists|found:Result<Vec<V>,E>|
                #[trigger] hits.ensures((rules,job.text,job.count,"transcript"),found) && match found {
                    Err(e)=>out==Err(e),
                    Ok(items)=>put.ensures(("keyword_signals",items,"topic_review_required",true),())
                        && exists|r:Result<V,E>| #[trigger] list.ensures((db,job.member),r) &&
                            out==match r {Err(e)=>Err(e),Ok(v)=>Ok(Some((v,items.len()>0)))},
                }
        }
    }

    pub proof fn report_result<D,R,V,E,H:FnOnce(Vec<R>,&str,usize,&'static str)->Result<Vec<V>,E>,
        P:FnOnce(&'static str,Vec<V>,&'static str,bool),L:FnOnce(&D,i64)->Result<V,E>>(
        db:&D,job:Analysis,rules:Vec<R>,hits:H,put:P,list:L,out:Result<Option<(V,bool)>,E>,
        found:Result<Vec<V>,E>,shown:Result<V,E>)
        requires rules.len()>0,reported(db,job,rules,hits,put,list,out),
            forall|a:Result<Vec<V>,E>| #[trigger] hits.ensures((rules,job.text,job.count,"transcript"),a)
                ==> a==found,
            found.is_ok() ==> forall|b:Result<V,E>| #[trigger] list.ensures((db,job.member),b) ==> b==shown
        ensures match found {
            Err(e)=>out==Err(e),
            Ok(v)=>put.ensures(("keyword_signals",v,"topic_review_required",true),())
                && out==match shown {Err(e)=>Err(e),Ok(data)=>Ok(Some((data,v.len()>0)))},
        }
    {
        let a=choose|a:Result<Vec<V>,E>|
            #[trigger] hits.ensures((rules,job.text,job.count,"transcript"),a) && match a {
                Err(e)=>out==Err(e),
                Ok(items)=>put.ensures(("keyword_signals",items,"topic_review_required",true),())
                    && exists|r:Result<V,E>| #[trigger] list.ensures((db,job.member),r) &&
                        out==match r {Err(e)=>Err(e),Ok(v)=>Ok(Some((v,items.len()>0)))},
            };
        assert(a==found);
    }
}

// Preserve the output order even if loading the lists fails. Contextual
// review is required whenever rules are enabled, including zero matches.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    hits.requires((rules,job.text,job.count,"transcript")),
    forall|v:Vec<V>| #[trigger] put.requires(("keyword_signals",v,"topic_review_required",true)),
    list.requires((db,job.member)),
    ensures reported(db,job,rules,hits,put,list,out)))]
pub fn report<D, R, V, E, H, P, L>(
    db: &D,
    job: Analysis<'_>,
    rules: Vec<R>,
    hits: H,
    put: P,
    list: L,
) -> Result<Option<(V, bool)>, E>
where
    H: FnOnce(Vec<R>, &str, usize, &'static str) -> Result<Vec<V>, E>,
    P: FnOnce(&'static str, Vec<V>, &'static str, bool),
    L: FnOnce(&D, i64) -> Result<V, E>,
{
    if rules.is_empty() {
        return Ok(None);
    }
    let result = hits(rules, job.text, job.count, "transcript");
    #[cfg(verus_keep_ghost)]
    proof! {assert(hits.ensures((rules,job.text,job.count,"transcript"),result));}
    let items = result?;
    let notify = !items.is_empty();
    put("keyword_signals", items, "topic_review_required", true);
    let read = list(db, job.member);
    #[cfg(verus_keep_ghost)]
    proof! {assert(list.ensures((db,job.member),read));}
    Ok(Some((read?, notify)))
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="INSERT INTO watch_transcripts VALUES(?,?,?,?) ON CONFLICT(member_id,live_id,source_digest) DO UPDATE SET cache_key=excluded.cache_key"@,
    p.args@==seq![Int(member),Text(live),Text(digest),Text(key)]))]
pub fn watch<'a>(member: i64, live: &'a str, digest: &'a str, key: &'a str) -> Plan<'a> {
    Plan {
        sql: "INSERT INTO watch_transcripts VALUES(?,?,?,?) ON CONFLICT(member_id,live_id,source_digest) DO UPDATE SET cache_key=excluded.cache_key",
        args: vec![Int(member), Text(live), Text(digest), Text(key)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="INSERT INTO recordings(live_id,member_id,member,started_at,kind,title,duration_sec,filename)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
        ON CONFLICT(live_id) DO UPDATE SET member=excluded.member,
        title=excluded.title,duration_sec=coalesce(excluded.duration_sec,duration_sec),
        filename=excluded.filename WHERE recordings.member_id=excluded.member_id"@,
    exists|title:&str| #[trigger] title@==row.title@ && p.args@==seq![Text(live),match row.uid {Some(n)=>Int(n),None=>Null},
        Text(name),Text(date),Text(if row.radio {"电台"} else {"视频"}),Text(title),
        match row.seconds {Some(n)=>Int(n),None=>Null},Text(file)]))]
pub fn recording<'a, C>(
    row: &'a super::listing::Record<C>,
    live: &'a str,
    date: &'a str,
    name: &'a str,
    file: &'a str,
) -> Plan<'a> {
    let member = match row.uid {
        Some(n) => Int(n),
        None => Null,
    };
    let duration = match row.seconds {
        Some(n) => Int(n),
        None => Null,
    };
    let title = row.title.as_str();
    Plan {
        sql: "INSERT INTO recordings(live_id,member_id,member,started_at,kind,title,duration_sec,filename)
        VALUES(?1,?2,?3,?4,?5,?6,?7,?8)
        ON CONFLICT(live_id) DO UPDATE SET member=excluded.member,
        title=excluded.title,duration_sec=coalesce(excluded.duration_sec,duration_sec),
        filename=excluded.filename WHERE recordings.member_id=excluded.member_id",
        args: vec![
            Text(live),
            member,
            Text(name),
            Text(date),
            Text(if row.radio { "电台" } else { "视频" }),
            Text(title),
            duration,
            Text(file),
        ],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="SELECT member,started_at,kind,digest FROM recordings JOIN source_revisions USING(member_id,live_id)
         WHERE member_id=? AND live_id=?"@,
    p.args@==seq![Int(member),Text(live)]))]
pub fn visual(member: i64, live: &str) -> Plan<'_> {
    Plan {
        sql: "SELECT member,started_at,kind,digest FROM recordings JOIN source_revisions USING(member_id,live_id)
         WHERE member_id=? AND live_id=?",
        args: vec![Int(member), Text(live)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="SELECT t.path,t.digest FROM keyword_sources k JOIN transcripts t USING(member_id,live_id,cache_key)
        WHERE k.member_id=? AND k.live_id=? AND t.complete=1 AND k.source_digest=?"@,
    p.args@==seq![Int(member),Text(live),Text(digest)]))]
pub fn timing<'a>(member: i64, live: &'a str, digest: &'a str) -> Plan<'a> {
    Plan {
        sql: "SELECT t.path,t.digest FROM keyword_sources k JOIN transcripts t USING(member_id,live_id,cache_key)
        WHERE k.member_id=? AND k.live_id=? AND t.complete=1 AND k.source_digest=?",
        args: vec![Int(member), Text(live), Text(digest)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="SELECT t.path,t.digest,t.segments FROM keyword_sources k JOIN transcripts t USING(member_id,live_id,cache_key)
            JOIN source_revisions s USING(member_id,live_id) WHERE k.member_id=? AND k.live_id=? AND t.complete=1 AND s.digest=k.source_digest"@,
    p.args@==seq![Int(member),Text(live)]))]
pub fn speech(member: i64, live: &str) -> Plan<'_> {
    Plan {
        sql: "SELECT t.path,t.digest,t.segments FROM keyword_sources k JOIN transcripts t USING(member_id,live_id,cache_key)
            JOIN source_revisions s USING(member_id,live_id) WHERE k.member_id=? AND k.live_id=? AND t.complete=1 AND s.digest=k.source_digest",
        args: vec![Int(member), Text(live)],
    }
}

// Missing selection is distinct from a failed lookup or failed read.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    match prior {Ok(Some(row))=>read.requires((row,)),_=>true},
    ensures match prior {
        Err(e)=>out==Err(e),
        Ok(None)=>out==Ok(None),
        Ok(Some(row))=>read.ensures((row,),out),
    }))]
pub fn load_selected<R, T, E, F>(prior: Result<Option<R>, E>, read: F) -> Result<Option<T>, E>
where
    F: FnOnce(R) -> Result<Option<T>, E>,
{
    match prior? {
        None => Ok(None),
        Some(row) => read(row),
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="INSERT INTO keyword_sources(member_id,live_id,source_digest,cache_key)
        SELECT w.member_id,w.live_id,w.source_digest,w.cache_key FROM watch_transcripts w
        JOIN source_revisions s USING(member_id,live_id)
        JOIN transcripts t USING(member_id,live_id,cache_key)
        WHERE w.member_id=?1 AND w.live_id=?2 AND w.source_digest=s.digest AND t.complete=1
        AND NOT EXISTS(SELECT 1 FROM cut_progress WHERE member_id=?1 AND live_id=?2 AND phase!='ready')
        ON CONFLICT(member_id,live_id) DO UPDATE SET source_digest=excluded.source_digest,cache_key=excluded.cache_key
        WHERE keyword_sources.source_digest<>excluded.source_digest OR keyword_sources.cache_key<>excluded.cache_key"@,
    p.args@==seq![Int(member),Text(live)]))]
pub fn activation(member: i64, live: &str) -> Plan<'_> {
    Plan {
        sql: "INSERT INTO keyword_sources(member_id,live_id,source_digest,cache_key)
        SELECT w.member_id,w.live_id,w.source_digest,w.cache_key FROM watch_transcripts w
        JOIN source_revisions s USING(member_id,live_id)
        JOIN transcripts t USING(member_id,live_id,cache_key)
        WHERE w.member_id=?1 AND w.live_id=?2 AND w.source_digest=s.digest AND t.complete=1
        AND NOT EXISTS(SELECT 1 FROM cut_progress WHERE member_id=?1 AND live_id=?2 AND phase!='ready')
        ON CONFLICT(member_id,live_id) DO UPDATE SET source_digest=excluded.source_digest,cache_key=excluded.cache_key
        WHERE keyword_sources.source_digest<>excluded.source_digest OR keyword_sources.cache_key<>excluded.cache_key",
        args: vec![Int(member), Text(live)],
    }
}

// Each callback borrows the same open transaction. A successful statement
// may affect zero rows. Only the subsequent scan decides what was selected.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    activate.requires((db,member,live)),scan.requires((db,member,live)),mode.requires((db,member)),
    ensures exists|a:Result<(),E>| #[trigger] activate.ensures((db,member,live),a) &&
        match a {
            Err(e)=>out==Err(e),
            Ok(())=>exists|s:Result<S,E>| #[trigger] scan.ensures((db,member,live),s) &&
                match s {
                    Err(e)=>out==Err(e),
                    Ok(v)=>exists|m:Result<bool,E>| #[trigger] mode.ensures((db,member),m) &&
                        out==match m {Err(e)=>Err(e),Ok(direct)=>Ok((v,direct))},
                },
        }))]
pub fn start_review<'a, D, S, E, A, F, M>(
    db: &'a D,
    member: i64,
    live: &str,
    activate: A,
    scan: F,
    mode: M,
) -> Result<(S, bool), E>
where
    A: FnOnce(&'a D, i64, &str) -> Result<(), E>,
    F: FnOnce(&'a D, i64, &str) -> Result<S, E>,
    M: FnOnce(&'a D, i64) -> Result<bool, E>,
{
    let activated = activate(db, member, live);
    #[cfg(verus_keep_ghost)]
    proof! {assert(activate.ensures((db,member,live),activated));}
    activated?;
    let loaded = scan(db, member, live);
    #[cfg(verus_keep_ghost)]
    proof! {assert(scan.ensures((db,member,live),loaded));}
    let state = loaded?;
    let direct = mode(db, member);
    #[cfg(verus_keep_ghost)]
    proof! {assert(mode.ensures((db,member),direct));}
    Ok((state, direct?))
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    parse.requires((text,count)),mismatch.requires(()),
    ensures if actual@==expected@ {parse.ensures((text,count),out)}
        else {match out {Err(e)=>mismatch.ensures((),e),Ok(_)=>false}}))]
pub fn checked_text<T, E, F, M>(
    text: &str,
    count: usize,
    actual: &str,
    expected: &str,
    parse: F,
    mismatch: M,
) -> Result<T, E>
where
    F: FnOnce(&str, usize) -> Result<T, E>,
    M: FnOnce() -> E,
{
    if actual != expected {
        return Err(mismatch());
    }
    parse(text, count)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum MemberField {
    Preferences,
    Mode,
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures p.args@==seq![Int(member)],
    p.sql@==match field {
        MemberField::Preferences=>"SELECT preferences FROM member_settings WHERE member_id=?"@,
        MemberField::Mode=>"SELECT mode FROM member_settings WHERE member_id=?"@,
    }))]
pub fn setting(member: i64, field: MemberField) -> Plan<'static> {
    let sql = match field {
        MemberField::Preferences => "SELECT preferences FROM member_settings WHERE member_id=?",
        MemberField::Mode => "SELECT mode FROM member_settings WHERE member_id=?",
    };
    Plan {
        sql,
        args: vec![Int(member)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out.is_some()==(stored.is_none() || stored.unwrap()@=="serial"@ || stored.unwrap()@=="direct"@),
    out.is_some() ==> out.unwrap()@==if stored.is_none() {"serial"@} else {stored.unwrap()@}))]
pub fn member_mode(stored: Option<&str>) -> Option<&'static str> {
    let value = stored.unwrap_or("serial");
    if value == "serial" {
        Some("serial")
    } else if value == "direct" {
        Some("direct")
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out@==match raw {Some(s)=>s@,None=>"{}"@}))]
pub fn preferences(raw: Option<&str>) -> &str {
    raw.unwrap_or("{}")
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.0.sql@=="SELECT name,idea FROM member_designs WHERE member_id=? AND kind=? AND is_default=1"@,
    p.0.args@==seq![Int(member),Text(kind)],
    p.1.is_some()==(kind@=="live"@),
    p.1.is_some() ==> p.1.unwrap().sql@=="SELECT name,fingerprint FROM portrait_templates WHERE member_id=?"@
        && p.1.unwrap().args@==seq![Int(member)]))]
pub fn designs(member: i64, kind: &str) -> (Plan<'_>, Option<Plan<'static>>) {
    let design = Plan {
        sql: "SELECT name,idea FROM member_designs WHERE member_id=? AND kind=? AND is_default=1",
        args: vec![Int(member), Text(kind)],
    };
    let portrait = if kind == "live" {
        Some(Plan {
            sql: "SELECT name,fingerprint FROM portrait_templates WHERE member_id=?",
            args: vec![Int(member)],
        })
    } else {
        None
    };
    (design, portrait)
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="SELECT json_patch(coalesce((SELECT preferences FROM member_settings WHERE member_id=?),'{}'),?)"@,
    p.args@==seq![Int(member),Text(patch)]))]
pub fn merge_preferences(member: i64, patch: &str) -> Plan<'_> {
    Plan {
        sql: "SELECT json_patch(coalesce((SELECT preferences FROM member_settings WHERE member_id=?),'{}'),?)",
        args: vec![Int(member), Text(patch)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.sql@=="INSERT INTO member_settings(member_id,preferences) VALUES(?,?)
                ON CONFLICT(member_id) DO UPDATE SET preferences=excluded.preferences"@,
    p.args@==seq![Int(member),Text(merged)]))]
pub fn save_preferences(member: i64, merged: &str) -> Plan<'_> {
    Plan {
        sql: "INSERT INTO member_settings(member_id,preferences) VALUES(?,?)
                ON CONFLICT(member_id) DO UPDATE SET preferences=excluded.preferences",
        args: vec![Int(member), Text(merged)],
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out==if radio {audio} else {live}))]
pub fn style<T>(live: Option<T>, audio: Option<T>, radio: bool) -> Option<T> {
    if radio { audio } else { live }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub type Settings=Map<i64,(Seq<char>,Seq<char>)>;
    pub open spec fn changed_style(s:Settings,p:Plan)->Option<Settings> {
        if p.args@.len()!=2 {None} else {match (p.args@[0],p.args@[1]) {
            (Int(id),Text(body))=>{
                let mode=if s.contains_key(id) {s[id].0} else {"serial"@};
                Some(s.insert(id,(mode,body@)))
            },
            _=>None,
        }}
    }
    pub open spec fn selected_style(s:Settings,p:Plan)->Option<Seq<char>> {
        if p.args@.len()!=1 {None} else {match p.args@[0] {
            Int(id)=>if s.contains_key(id) {Some(s[id].1)} else {None},
            _=>None,
        }}
    }
    // A valid merged document is passed only after the caller decodes
    // Preferences. The SQL changes the document of one owner, not mode.
    pub fn style_readback<'a>(Ghost(s):Ghost<Settings>,member:i64,merged:&'a str)
        ->(plans:(Plan<'a>,Plan<'static>))
        ensures ({
            let (p,q)=plans;
            let t=changed_style(s,p).unwrap();
            &&& changed_style(s,p).is_some()
            &&& selected_style(t,q)==Some(merged@)
            &&& t.contains_key(member)
            &&& t[member].0==if s.contains_key(member) {s[member].0} else {"serial"@}
            &&& forall|i:i64| i!=member ==> (#[trigger] t.contains_key(i)==s.contains_key(i) &&
                (s.contains_key(i) ==> t[i]==s[i]))
        })
    {
        let p=save_preferences(member,merged);
        let q=setting(member,MemberField::Preferences);
        (p,q)
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub type Label=Seq<char>;
    pub type Recording=(i64,Label,Label,Label,Label,Option<i64>,Label);
    pub type Shows=Map<Label,Recording>;
    pub open spec fn insert_show(s:Shows,p:Plan)->Option<Shows> {
        let a=p.args@;
        if a.len()!=8 {None} else {
            match (a[0],a[1],a[2],a[3],a[4],a[5],a[7]) {
                (Text(l),Int(m),Text(n),Text(d),Text(k),Text(t),Text(f))=>
                    if s.contains_key(l@) {None} else {match a[6] {
                        Int(v)=>Some(s.insert(l@,(m,n@,d@,k@,t@,Some(v),f@))),
                        Null=>Some(s.insert(l@,(m,n@,d@,k@,t@,None,f@))),
                        _=>None,
                    }},
                _=>None,
            }
        }
    }
    pub open spec fn joined(s:Shows,r:Map<Key,Data>,q:Plan)->Option<(Label,Label,Label,Label)> {
        if q.args@.len()!=2 || owner(q).is_none() {None} else {
            let id=owner(q).unwrap();
            if !s.contains_key(id.1) || s[id.1].0!=id.0 || !r.contains_key(id) {None} else {
                let row=s[id.1];
                Some((row.1,row.2,row.3,r[id].0))
            }
        }
    }
    pub proof fn new_show(s:Shows,r:Map<Key,Data>,p:Plan,q:Plan,m:i64,l:&str,n:&str,
        d:&str,k:&str,t:&str,seconds:Option<i64>,f:&str)
        requires !s.contains_key(l@),r.contains_key((m,l@)),
            p.args@==seq![Text(l),Int(m),Text(n),Text(d),Text(k),Text(t),
                match seconds {Some(v)=>Int(v),None=>Null},Text(f)],
            q.args@==seq![Int(m),Text(l)]
        ensures insert_show(s,p)==Some(s.insert(l@,(m,n@,d@,k@,t@,seconds,f@))),
            joined(insert_show(s,p).unwrap(),r,q)==Some((n@,d@,k@,r[(m,l@)].0)),
            forall|other:Plan| owner(other).is_some() && owner(other).unwrap().1==l@ &&
                owner(other).unwrap().0!=m ==> #[trigger] joined(insert_show(s,p).unwrap(),r,other).is_none()
    {
        match seconds {Some(_)=>{},None=>{}}
        assert(owner(q)==Some((m,l@)));
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    // watch_transcripts has source_digest as its third key. transcripts
    // uses cache_key instead. keyword_sources selects a cache for production.
    pub type Auxiliary = Map<(i64,Seq<char>,Seq<char>),Seq<char>>;
    pub type Active = Map<Key,(Seq<char>,Seq<char>)>;
    pub type Shelves = (Auxiliary,Active,Cache);
    pub open spec fn current(s:Shelves,id:Key,d:Label)->Option<(Label,Label,i64)> {
        if !s.1.contains_key(id) || s.1[id].0!=d {None} else {
            let key=(id.0,id.1,s.1[id].1);
            if !s.2.contains_key(key) || s.2[key].3!=1 {None} else {
                let row=s.2[key];
                Some((row.0,row.1,row.2))
            }
        }
    }
    pub open spec fn clock_row(s:Shelves,p:Plan)->Option<(Label,Label)> {
        if p.args@.len()!=3 || owner(p).is_none() {None}
        else {match p.args@[2] {
            Text(d)=>match current(s,owner(p).unwrap(),d@) {
                Some(row)=>Some((row.0,row.1)),None=>None,
            },
            _=>None,
        }}
    }
    pub open spec fn spoken(s:Shelves,r:Map<Key,Data>,p:Plan)->Option<(Label,Label,i64)> {
        if p.args@.len()!=2 || owner(p).is_none() || !r.contains_key(owner(p).unwrap()) {None}
        else {let id=owner(p).unwrap(); current(s,id,r[id].0)}
    }

    pub proof fn same_selection(s:Shelves,r:Map<Key,Data>,m:i64,l:&str,d:&str,
        clock:Plan,q:Plan)
        requires r.contains_key((m,l@)),r[(m,l@)].0==d@,
            clock.args@==seq![Int(m),Text(l),Text(d)],q.args@==seq![Int(m),Text(l)]
        ensures spoken(s,r,q)==current(s,(m,l@),d@),
            clock_row(s,clock)==match spoken(s,r,q) {
                Some(row)=>Some((row.0,row.1)),None=>None,
            },
            !s.1.contains_key((m,l@)) ==> spoken(s,r,q).is_none() && clock_row(s,clock).is_none(),
            spoken(s,r,q).is_some() ==> s.1.contains_key((m,l@)) && s.1[(m,l@)].0==d@
                && s.2.contains_key((m,l@,s.1[(m,l@)].1)) && s.2[(m,l@,s.1[(m,l@)].1)].3==1
    {
        assert(owner(q)==Some((m,l@)));
        assert(owner(clock)==owner(q));
    }
    pub open spec fn observe(s:Shelves,p:Plan)->Option<Shelves> {
        if p.sql@!="INSERT INTO watch_transcripts VALUES(?,?,?,?) ON CONFLICT(member_id,live_id,source_digest) DO UPDATE SET cache_key=excluded.cache_key"@
            || p.args@.len()!=4 || owner(p).is_none() {None}
        else {
            let id=owner(p).unwrap();
            match (p.args@[2],p.args@[3]) {
                (Text(d),Text(k))=>Some((s.0.insert((id.0,id.1,d@),k@),s.1,s.2)),
                _=>None,
            }
        }
    }

    pub proof fn repeated(s:Shelves,p:Plan,m:i64,l:&str,d:&str,k:&str)
        requires p.sql@=="INSERT INTO watch_transcripts VALUES(?,?,?,?) ON CONFLICT(member_id,live_id,source_digest) DO UPDATE SET cache_key=excluded.cache_key"@,
            p.args@==seq![Int(m),Text(l),Text(d),Text(k)]
        ensures observe(s,p).is_some(),({
            let a=observe(s,p).unwrap();
            &&& a.0==s.0.insert((m,l@,d@),k@)
            &&& a.0.dom()==s.0.dom().insert((m,l@,d@))
            &&& a.0[(m,l@,d@)]==k@
            &&& forall|id:(i64,Seq<char>,Seq<char>)| id!=(m,l@,d@) && s.0.contains_key(id)
                ==> #[trigger] a.0[id]==s.0[id]
            &&& a.1==s.1 && a.2==s.2
            &&& observe(a,p)==Some(a)
        })
    {
        let id=(m,l@,d@);
        assert(owner(p)==Some((m,l@)));
        assert(observe(s,p)==Some((s.0.insert(id,k@),s.1,s.2)));
        assert(s.0.insert(id,k@).insert(id,k@) =~= s.0.insert(id,k@));
    }

    // The SELECT can fail independently. Even if all other work succeeds,
    // no review verdict can make an unselected track appear in a direct scan.
    pub fn before_activation<R,T,E,F:FnOnce(R)->Result<Option<T>,E>>(
        Ghost(s):Ghost<Shelves>,Ghost(r):Ghost<Map<Key,Data>>,
        m:i64,l:&str,d:&str,k:&str,prior:Result<Option<R>,E>,read:F,verdict:Option<&str>
    )->(out:Result<&'static str,E>)
        requires !s.1.contains_key((m,l@)),r.contains_key((m,l@)),r[(m,l@)].0==d@,
            match prior {Ok(Some(row))=>read.requires((row,)),_=>true}
        ensures ({
            let after=(s.0.insert((m,l@,d@),k@),s.1,s.2);
            let selected=current(after,(m,l@),d@);
            &&& selected.is_none()
            &&& match prior {
                Err(e)=>out==Err(e),
                Ok(row)=>row.is_some()==selected.is_some() ==> match out {
                    Ok(label)=>label@=="analyze_required"@ && label@!="review_required"@,
                    Err(_)=>false,
                },
            }
        })
    {
        let p=watch(m,l,d,k);
        let q=speech(m,l);
        let clock=timing(m,l,d);
        proof {
            repeated(s,p,m,l,d,k);
            let a=observe(s,p).unwrap();
            same_selection(a,r,m,l,d,clock,q);
            assert(observe(a,p)==Some(a));
            assert(spoken(a,r,q).is_none());
            reveal_strlit("analyze_required");
            reveal_strlit("review_required");
        }
        let track=load_selected(prior,read)?;
        let (_,label)=super::topics::action(true,true,verdict,track.is_some());
        Ok(label)
    }

    // cut_progress is keyed by live_id. The correlated NOT EXISTS also
    // compares member_id before it may veto an update.
    pub type Progress=Map<Label,(i64,Label)>;
    pub open spec fn frozen(g:Progress,id:Key)->bool {
        g.contains_key(id.1) && g[id.1].0==id.0 && g[id.1].1!="ready"@
    }
    pub open spec fn offer(s:Shelves,r:Map<Key,Data>,g:Progress,id:Key)->Option<(Label,Label)> {
        if frozen(g,id) || !r.contains_key(id) {None} else {
            let digest=r[id].0;
            let aux=(id.0,id.1,digest);
            if !s.0.contains_key(aux) {None} else {
                let k=s.0[aux];
                let cache=(id.0,id.1,k);
                if s.2.contains_key(cache) && s.2[cache].3==1 {Some((digest,k))} else {None}
            }
        }
    }
    pub open spec fn applied(s:Shelves,r:Map<Key,Data>,g:Progress,p:Plan)->(Shelves,int) {
        if p.args@.len()!=2 || owner(p).is_none() {(s,0int)} else {
            let id=owner(p).unwrap();
            match offer(s,r,g,id) {
                None=>(s,0int),
                Some(pair)=>if s.1.contains_key(id) && s.1[id].0==pair.0 && s.1[id].1==pair.1 {
                    (s,0int)
                } else {((s.0,s.1.insert(id,pair),s.2),1int)},
            }
        }
    }
    pub proof fn one_selection(s:Shelves,r:Map<Key,Data>,g:Progress,p:Plan,m:i64,l:&str)
        requires p.args@==seq![Int(m),Text(l)]
        ensures ({
            let id=(m,l@);
            let (t,n)=applied(s,r,g,p);
            &&& t.0==s.0 && t.2==s.2
            &&& 0<=n<=1 && (n==0 <==> t==s)
            &&& frozen(g,id) ==> t==s
            &&& offer(s,r,g,id).is_none() ==> t==s
            &&& forall|other:Key| other!=id ==> (#[trigger] t.1.contains_key(other)==s.1.contains_key(other)
                && (s.1.contains_key(other) ==> t.1[other]==s.1[other]))
            &&& applied(t,r,g,p)==(t,0int)
            &&& match offer(s,r,g,id) {
                None=>n==0,
                Some(pair)=>t.1.contains_key(id) && t.1[id]==pair &&
                    (n==1 <==> !s.1.contains_key(id) || s.1[id]!=pair),
            }
        })
    {
        let id=(m,l@);
        assert(owner(p)==Some(id));
        let (t,n)=applied(s,r,g,p);
        if let Some(pair)=offer(s,r,g,id) {
            if n==1 {
                assert(t.1==s.1.insert(id,pair));
                assert(t.1.contains_key(id));
                assert(t.1[id]==pair);
            }
            assert(offer(t,r,g,id)==Some(pair));
        }
    }
    // Start at the actual columns of a completed cache row. Repeated
    // observations remain auxiliary until the distinct statement runs.
    pub fn after_activation<'a>(Ghost(s):Ghost<Shelves>,Ghost(r):Ghost<Map<Key,Data>>,
        Ghost(g):Ghost<Progress>,m:i64,l:&'a str,d:&'a str,k:&str)
        ->(plans:(Plan<'a>,Plan<'a>,Plan<'a>))
        requires r.contains_key((m,l@)),r[(m,l@)].0==d@,
            s.2.contains_key((m,l@,k@)),s.2[(m,l@,k@)].3==1
        ensures ({
            let id=(m,l@);
            let a=(s.0.insert((m,l@,d@),k@),s.1,s.2);
            let row=s.2[(m,l@,k@)];
            let (p,q,clock)=plans;
            let t=applied(a,r,g,p).0;
            &&& p.args@==seq![Int(m),Text(l)] && q.args@==p.args@
            &&& clock.args@==seq![Int(m),Text(l),Text(d)]
            &&& !frozen(g,id) ==> offer(a,r,g,id)==Some((d@,k@))
            &&& frozen(g,id) ==> offer(a,r,g,id).is_none()
            &&& frozen(g,id) ==> t==a
            &&& !frozen(g,id) ==> t.1.contains_key(id) && t.1[id]==(d@,k@)
                && spoken(t,r,q)==Some((row.0,row.1,row.2))
                && clock_row(t,clock)==Some((row.0,row.1))
            &&& applied(t,r,g,p)==(t,0int)
        })
    {
        let w=watch(m,l,d,k);
        let p=activation(m,l);
        let q=speech(m,l);
        let clock=timing(m,l,d);
        proof {
            let id=(m,l@);
            repeated(s,w,m,l,d,k);
            let a=observe(s,w).unwrap();
            assert(observe(a,w)==Some(a));
            one_selection(a,r,g,p,m,l);
            let t=applied(a,r,g,p).0;
            same_selection(t,r,m,l,d,clock,q);
            if !frozen(g,id) {
                assert(offer(a,r,g,id)==Some((d@,k@)));
                assert(t.1[id]==(d@,k@));
                let row=s.2[(m,l@,k@)];
                assert(spoken(t,r,q)==Some((row.0,row.1,row.2)));
                assert(clock_row(t,clock)==Some((row.0,row.1)));
            }
        }
        (p,q,clock)
    }

    // Resolve the path *from the selected row*, including the result of
    // the cache write. The file map is relative to one unchanged root.
    pub open spec fn fetch(files:Map<Label,Seq<u8>>,row:Option<(Label,Label,i64)>)
        ->Option<(Seq<u8>,Label,i64)> {
        match row {
            None=>None,
            Some((path,hash,count))=>if files.contains_key(path) {
                Some((files[path],hash,count))
            } else {None},
        }
    }

    pub fn recorded_bytes<'a>(Ghost(files):Ghost<Map<Label,Seq<u8>>>,
        Ghost(s):Ghost<Shelves>,Ghost(r):Ghost<Map<Key,Data>>,Ghost(g):Ghost<Progress>,
        row:Transcript<'a>,source:&'a str,bytes:&[u8])
        ->(plans:(Plan<'a>,Plan<'a>,Plan<'a>))
        requires row.segments<=i64::MAX, r.contains_key((row.member,row.live@)),
            r[(row.member,row.live@)].0==source@, !frozen(g,(row.member,row.live@))
        ensures ({
            let (p,q,clock)=plans;
            let cache=written(s.2,columns(row));
            let a=(s.0.insert((row.member,row.live@,source@),row.key@),s.1,cache);
            let selected=applied(a,r,g,p).0;
            let disk=files.insert(row.path@,bytes@);
            &&& spoken(selected,r,q)==Some((row.path@,row.digest@,row.segments as i64))
            &&& clock_row(selected,clock)==Some((row.path@,row.digest@))
            &&& fetch(disk,spoken(selected,r,q))==Some((bytes@,row.digest@,row.segments as i64))
            &&& row.segments as i64==row.segments
        })
    {
        let cache:Ghost<Cache>=Ghost(written(s.2,columns(row)));
        let state:Ghost<Shelves>=Ghost((s.0,s.1,cache@));
        after_activation(state,Ghost(r),Ghost(g),row.member,row.live,source,row.key)
    }

    // Neither equality nor inequality of the two provider observations
    // is presumed. Compare the exact production strings in both cases.
    pub fn rendered_pair(registered:[u8;32],loaded:[u8;32])->(texts:(String,String))
        ensures (texts.0@==texts.1@)==(registered@==loaded@),
            texts.0@.len()==64,texts.1@.len()==64,
            forall|i:int| 0<=i<32 ==> #[trigger] super::codec::pair(texts.0@,i,registered[i]),
            forall|i:int| 0<=i<32 ==> #[trigger] super::codec::pair(texts.1@,i,loaded[i])
    {
        let expected=super::codec::hex32(registered);
        let actual=super::codec::hex32(loaded);
        proof {
            if registered@==loaded@ {
                assert forall|j:int| 0<=j<64 implies #[trigger] actual@[j]==expected@[j] by {
                    let i=j/2;
                    assert(super::codec::pair(actual@,i,loaded[i]));
                    assert(super::codec::pair(expected@,i,registered[i]));
                    assert(j==2*i || j==2*i+1);
                }
                assert(actual@ =~= expected@);
            } else if actual@==expected@ {
                assert forall|i:int| 0<=i<32 implies #[trigger] registered@[i]==loaded@[i] by {
                    assert(super::codec::pair(actual@,i,loaded[i]));
                    assert(super::codec::pair(expected@,i,registered[i]));
                }
                assert(registered@ =~= loaded@);
            }
        }
        (expected,actual)
    }

    pub fn compared<T,E,F:FnOnce(&str,usize)->Result<T,E>,M:FnOnce()->E>(
        text:&str,count:usize,registered:[u8;32],loaded:[u8;32],parse:F,mismatch:M)
        ->(out:Result<T,E>)
        requires parse.requires((text,count)),mismatch.requires(())
        ensures if registered@==loaded@ {parse.ensures((text,count),out)}
            else {match out {Err(e)=>mismatch.ensures((),e),Ok(_)=>false}}
    {
        let (expected,actual)=rendered_pair(registered,loaded);
        checked_text(text,count,actual.as_str(),expected.as_str(),parse,mismatch)
    }

    // The key in asset_digest is the relative name, not a normalized
    // copy or the path of an unrelated asset. In particular this applies
    // to the single declared cover, with no assets or scene dependencies.
    pub fn asset_entry(Ghost(base):Ghost<Map<Label,Label>>,path:&str,
        before:[u8;32],after:[u8;32])->(texts:(String,String))
        ensures ({
            let old=base.insert(path@,texts.0@);
            let new=base.insert(path@,texts.1@);
            &&& old[path@]==texts.0@ && new[path@]==texts.1@
            &&& (old==new)==(before@==after@)
            &&& forall|other:Label| other!=path@ && base.contains_key(other) ==>
                #[trigger] old[other]==base[other] && #[trigger] new[other]==base[other]
        })
    {
        let texts=rendered_pair(before,after);
        proof {
            let old=base.insert(path@,texts.0@);
            let new=base.insert(path@,texts.1@);
            assert(old[path@]==texts.0@ && new[path@]==texts.1@);
        }
        texts
    }

    pub open spec fn printed(bytes:Seq<u8>,result:[u8;32])->bool {
        &&& bytes.len()==64
        &&& forall|i:int| 0<=i<32 ==> #[trigger] super::codec::channel(bytes[2*i],bytes[2*i+1])==result[i]
    }
    pub open spec fn octets(text:Label)->Seq<u8> {
        text.map_values(|c:char|c as u8)
    }
    pub fn visual_hex(value:[u8;32])->(text:String)
        ensures printed(octets(text@),value),
            forall|j:int| 0<=j<text@.len() ==> ((#[trigger] text@[j]) as int)<128
    {
        let text=super::codec::hex32(value);
        proof {
            let bytes=octets(text@);
            assert forall|i:int| 0<=i<32 implies
                #[trigger] super::codec::channel(bytes[2*i],bytes[2*i+1])==value[i] by {
                assert(super::codec::pair(text@,i,value[i]));
                assert(bytes[2*i]==text@[2*i] as u8);
                assert(bytes[2*i+1]==text@[2*i+1] as u8);
            }
            assert forall|j:int| 0<=j<text@.len() implies ((#[trigger] text@[j]) as int)<128 by {
                let i=j/2;
                assert(super::codec::pair(text@,i,value[i]));
                assert(j==2*i || j==2*i+1);
            }
        }
        text
    }
    // The fifth string is the hex-encoded visual observation. Do not
    // infer any property of the next digest from the change of its input.
    pub fn visual_bytes(old:&[&[u8]],new:&[&[u8]],a:[u8;32],b:[u8;32])
        ->(out:Option<bool>)
        requires old.len()==7,new.len()==7,printed(old[4]@,a),printed(new[4]@,b)
        ensures out==Some(super::raw::values(old@)==super::raw::values(new@)),
            a@!=b@ ==> old[4]@!=new[4]@ && out==Some(false) &&
                super::raw::array(old@,7).push(93u8)!=super::raw::array(new@,7).push(93u8)
    {
        let out=super::raw::evidence_pair(old,new);
        proof {
            if old[4]@==new[4]@ {
                assert forall|i:int| 0<=i<32 implies #[trigger] a@[i]==b@[i] by {
                    assert(super::codec::channel(old[4]@[2*i],old[4]@[2*i+1])==a[i]);
                    assert(super::codec::channel(new[4]@[2*i],new[4]@[2*i+1])==b[i]);
                }
                assert(a@ =~= b@);
            }
        }
        out
    }

    #[verifier::prophetic]
    pub open spec fn selected_read<R,T,E,F:FnOnce(R)->Result<Option<T>,E>>(
        prior:Result<Option<R>,E>,read:F,loaded:Result<Option<T>,E>)->bool {
        match prior {
            Err(e)=>loaded==Err(e), Ok(None)=>loaded==Ok(None),
            Ok(Some(row))=>read.ensures((row,),loaded),
        }
    }

    // A successful selection alone never authorizes clearance. Distinguish
    // a read error, no file, a parsed track, and both member modes.
    pub fn decision<R,T,E,F:FnOnce(R)->Result<Option<T>,E>>(
        prior:Result<Option<R>,E>,read:F,direct:bool,verdict:Option<&str>
    )->(out:Result<(bool,&'static str),E>)
        requires match prior {Ok(Some(row))=>read.requires((row,)),_=>true}
        ensures exists|loaded:Result<Option<T>,E>| #[trigger] selected_read(prior,read,loaded) && match loaded {
                Err(e)=>out==Err(e),
                Ok(body)=>match out {
                    Err(_)=>false,
                    Ok((complete,label))=>complete==body.is_some() &&
                        label@==if !complete {
                            if direct {"analyze_required"@} else {"warn"@}
                        } else if verdict.is_some() && verdict.unwrap()@=="unrelated"@ {
                            "clear"@
                        } else if !direct {"warn"@} else if verdict.is_none() {
                            "review_required"@
                        } else {"skip"@},
                },
            }
    {
        let loaded=load_selected(prior,read);
        assert(selected_read(prior,read,loaded));
        let body=loaded?;
        let complete=body.is_some();
        let (_,label)=super::topics::action(true,direct,verdict,complete);
        Ok((complete,label))
    }

    // The fallible list read separates the first two assignments from
    // the remaining fields. Neither branch can replace the signals or flag.
    pub proof fn preserved<V>(before:Map<Seq<char>,V>,signals:V,flag:V,rules:V,
        notice:Option<V>,scope:V,next:V)
        ensures ({
            let first=before.insert("keyword_signals"@,signals).insert("topic_review_required"@,flag);
            let listed=first.insert("keywords"@,rules);
            let shown=match notice {Some(v)=>listed.insert("notice"@,v),None=>listed};
            let last=shown.insert("scope"@,scope).insert("next"@,next);
            &&& first["keyword_signals"@]==signals && first["topic_review_required"@]==flag
            &&& last.contains_key("keyword_signals"@) && last["keyword_signals"@]==signals
            &&& last.contains_key("topic_review_required"@) && last["topic_review_required"@]==flag
        })
    {
        reveal_strlit("keyword_signals");
        reveal_strlit("topic_review_required");
        reveal_strlit("keywords");
        reveal_strlit("notice");
        reveal_strlit("scope");
        reveal_strlit("next");
    }

    pub proof fn distinct_prints(a:Seq<u8>,b:Seq<u8>,x:[u8;32],y:[u8;32])
        requires printed(a,x),printed(b,y)
        ensures x@!=y@ ==> a!=b
    {
        if a==b {
            assert forall|i:int| 0<=i<32 implies #[trigger] x@[i]==y@[i] by {
                assert(super::codec::channel(a[2*i],a[2*i+1])==x[i]);
                assert(super::codec::channel(b[2*i],b[2*i+1])==y[i]);
            }
            assert(x@ =~= y@);
        }
    }

    // Only the two observed visual objects need to decode at the selected
    // name. The three implications concern these pairs, never a whole library.
    pub fn cover_change(path:&str,first:&[u8],second:&[u8],file:([u8;32],[u8;32]),
        left:&[u8],right:&[u8],Ghost(entry):Ghost<spec_fn(Seq<u8>,Label)->Seq<u8>>,
        image:([u8;32],[u8;32]),old:&[&[u8]],now:&[&[u8]],key:([u8;32],[u8;32]))
        ->(out:(String,String))
        requires old.len()==7,now.len()==7,
            printed(entry(left@,path@),file.0),printed(entry(right@,path@),file.1),
            printed(old[4]@,image.0),printed(now[4]@,image.1),
            first@!=second@ ==> file.0@!=file.1@,
            left@!=right@ ==> image.0@!=image.1@,
            super::raw::array(old@,7).push(93u8)!=super::raw::array(now@,7).push(93u8)
                ==> key.0@!=key.1@
        ensures first@!=second@ ==> entry(left@,path@)!=entry(right@,path@) &&
            left@!=right@ && old[4]@!=now[4]@ &&
            super::raw::values(old@)!=super::raw::values(now@) && out.0@!=out.1@
    {
        proof {
            distinct_prints(entry(left@,path@),entry(right@,path@),file.0,file.1);
        }
        let _=visual_bytes(old,now,image.0,image.1);
        rendered_pair(key.0,key.1)
    }

    pub type Track=(String,String,usize);
    #[verifier::prophetic]
    pub open spec fn decoded<T,E,F:FnOnce(&str,usize)->Result<T,E>,M:FnOnce()->E>(
        text:&str,count:usize,actual:&str,expected:String,parse:F,mismatch:M,
        out:Result<Option<(T,String)>,E>)->bool {
        if actual@!=expected@ {
            match out {Err(e)=>mismatch.ensures((),e),Ok(_)=>false}
        } else {
            exists|body:Result<T,E>| #[trigger] parse.ensures((text,count),body) &&
                out==match body {Ok(t)=>Ok(Some((t,expected))),Err(e)=>Err(e)}
        }
    }

    #[verifier::prophetic]
    pub open spec fn read_result<T,E,R:FnOnce(String)->Result<Option<String>,E>,
        H:FnOnce(&str)->String,F:FnOnce(&str,usize)->Result<T,E>,M:FnOnce()->E>(
        row:Track,read:R,hash:H,parse:F,mismatch:M,out:Result<Option<(T,String)>,E>)->bool {
        exists|input:Result<Option<String>,E>| #[trigger] read.ensures((row.0,),input) &&
            match input {
                Err(e)=>out==Err(e),
                Ok(None)=>out==Ok(None),
                Ok(Some(text))=>exists|s:&str,actual:String,d:&str|
                    #[trigger] hash.ensures((s,),actual) && s@==text@ && d@==actual@ &&
                    #[trigger] decoded(s,row.2,d,row.1,parse,mismatch,out),
            }
    }
}

// The path, the expected digest and the segment count are one selected row.
// Keep a missing file distinct from both an I/O error and a rejected track.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    read.requires((row.0,)),forall|s:&str| #[trigger] hash.requires((s,)),
    forall|s:&str| #[trigger] parse.requires((s,row.2)),mismatch.requires(()),
    ensures read_result(row,read,hash,parse,mismatch,out)))]
pub fn read_track<T, E, R, H, F, M>(
    row: (String, String, usize),
    read: R,
    hash: H,
    parse: F,
    mismatch: M,
) -> Result<Option<(T, String)>, E>
where
    R: FnOnce(String) -> Result<Option<String>, E>,
    H: FnOnce(&str) -> String,
    F: FnOnce(&str, usize) -> Result<T, E>,
    M: FnOnce() -> E,
{
    let (path, expected, count) = row;
    let input = read(path);
    #[cfg(verus_keep_ghost)]
    proof! {assert(read.ensures((path,),input));}
    let Some(text) = input? else {
        return Ok(None);
    };
    let content = text.as_str();
    let actual = hash(content);
    let found = actual.as_str();
    #[cfg(verus_keep_ghost)]
    proof! {assert(hash.ensures((content,),actual));}
    let body = checked_text(content, count, found, &expected, parse, mismatch);
    let result = match body {
        Ok(t) => Ok(Some((t, expected))),
        Err(e) => Err(e),
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        if actual@==expected@ {assert(parse.ensures((content,count),body));}
        assert(decoded(content,count,found,expected,parse,mismatch,result));
    }
    result
}

#[cfg(verus_keep_ghost)]
verus! {
    // A rejected transcription is unusable even if the digest comparison
    // does not reject it first. Do not presume a particular error string.
    pub proof fn rejected_text<T,E,F:FnOnce(&str,usize)->Result<T,E>,M:FnOnce()->E>(
        text:&str,count:usize,actual:&str,expected:String,parse:F,mismatch:M,
        out:Result<Option<(T,String)>,E>)
        requires decoded(text,count,actual,expected,parse,mismatch,out),
            actual@!=expected@ || forall|result:Result<T,E>|
                #[trigger] parse.ensures((text,count),result) ==> result.is_err()
        ensures out.is_err()
    {
        if actual@==expected@ {
            let parsed=choose|body:Result<T,E>| #[trigger] parse.ensures((text,count),body) &&
                out==match body {Ok(t)=>Ok(Some((t,expected))),Err(e)=>Err(e)};
            assert(parsed.is_err());
        }
    }

    pub proof fn rejected_read<T,E,R:FnOnce(String)->Result<Option<String>,E>,
        H:FnOnce(&str)->String,F:FnOnce(&str,usize)->Result<T,E>,M:FnOnce()->E>(
        row:Track,read:R,hash:H,parse:F,mismatch:M,out:Result<Option<(T,String)>,E>,
        contents:Label)
        requires read_result(row,read,hash,parse,mismatch,out),
            forall|input:Result<Option<String>,E>| #[trigger] read.ensures((row.0,),input) ==>
                match input {Err(_)=>true,Ok(Some(s))=>s@==contents,Ok(None)=>false},
            forall|s:&str,r:Result<T,E>| s@==contents && #[trigger] parse.ensures((s,row.2),r)
                ==> r.is_err()
        ensures out.is_err()
    {
        let input=choose|input:Result<Option<String>,E>| #[trigger] read.ensures((row.0,),input) &&
            match input {
                Err(e)=>out==Err(e),
                Ok(None)=>out==Ok(None),
                Ok(Some(text))=>exists|s:&str,actual:String,d:&str|
                    #[trigger] hash.ensures((s,),actual) && s@==text@ && d@==actual@ &&
                    #[trigger] decoded(s,row.2,d,row.1,parse,mismatch,out),
            };
        if let Ok(Some(text))=input {
            let (s,actual,d)=choose|s:&str,actual:String,d:&str|
                #[trigger] hash.ensures((s,),actual) && s@==text@ && d@==actual@ &&
                #[trigger] decoded(s,row.2,d,row.1,parse,mismatch,out);
            assert(s@==contents);
            rejected_text(s,row.2,d,row.1,parse,mismatch,out);
        }
    }

    pub open spec fn pending_job(member:i64,live:&str,p:Plan)->bool {
        &&& p.sql@=="SELECT 1 FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0"@
        &&& p.args@==seq![Int(member),Text(live)]
    }
    pub open spec fn forget_media(live:&str,p:Plan)->bool {
        &&& p.sql@=="DELETE FROM verified_media WHERE live_id=?"@
        &&& p.args@==seq![Text(live)]
    }
    #[verifier::prophetic]
    pub open spec fn guarded<'a,D,E,Q:FnOnce(&D,Plan<'a>)->Result<bool,E>,
        X:FnOnce(&D,Plan<'a>)->Result<usize,E>>(db:&D,member:i64,live:&'a str,
        allow:bool,busy:Q,remove:X,out:Result<bool,E>)->bool {
        if !allow {out==Ok(false)} else {
            exists|p:Plan<'a>,held:Result<bool,E>| pending_job(member,live,p) &&
                #[trigger] busy.ensures((db,p),held) && match held {
                    Err(e)=>out==Err(e),
                    Ok(true)=>out==Ok(false),
                    Ok(false)=>exists|q:Plan<'a>,change:Result<usize,E>| forget_media(live,q) &&
                        #[trigger] remove.ensures((db,q),change) &&
                        out==match change {Err(e)=>Err(e),Ok(_)=>Ok(true)},
                }
        }
    }
}

// verified_media is keyed by live_id. The caller first checks the recording
// owner and uses this same open transaction for the revision upsert.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|p:Plan<'a>| pending_job(member,live,p) ==> #[trigger] busy.requires((db,p)),
    forall|p:Plan<'a>| forget_media(live,p) ==> #[trigger] remove.requires((db,p)),
    ensures guarded(db,member,live,allow,busy,remove,out),!allow ==> out==Ok(false)))]
pub fn replacement<'a, D, E, Q, X>(
    db: &D,
    member: i64,
    live: &'a str,
    allow: bool,
    busy: Q,
    remove: X,
) -> Result<bool, E>
where
    Q: FnOnce(&D, Plan<'a>) -> Result<bool, E>,
    X: FnOnce(&D, Plan<'a>) -> Result<usize, E>,
{
    if !allow {
        return Ok(false);
    }
    let query = Plan {
        sql: "SELECT 1 FROM batch_jobs WHERE member_id=? AND live_id=? AND closed=0",
        args: vec![Int(member), Text(live)],
    };
    #[cfg(verus_keep_ghost)]
    proof! {assert(pending_job(member,live,query));}
    let held = busy(db, query);
    #[cfg(verus_keep_ghost)]
    proof! {assert(busy.ensures((db,query),held));}
    if held? {
        return Ok(false);
    }
    let delete = Plan {
        sql: "DELETE FROM verified_media WHERE live_id=?",
        args: vec![Text(live)],
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(delete.sql@=="DELETE FROM verified_media WHERE live_id=?"@);
        assert(delete.args@ =~= seq![Text(live)]);
        assert(forget_media(live,delete));
    }
    let change = remove(db, delete);
    #[cfg(verus_keep_ghost)]
    proof! {assert(remove.ensures((db,delete),change));}
    change?;
    Ok(true)
}

#[cfg(verus_keep_ghost)]
verus! {
    // Interpret the ON CONFLICT clause on an existing primary key. SQLite
    // uses the old digest for the increment, before assigning the new one.
    pub open spec fn amend(table:Map<Key,Data>,p:Plan)->Option<Map<Key,Data>> {
        if owner(p).is_none() || p.args@.len()!=5 {None} else {
            let id=owner(p).unwrap();
            if !table.contains_key(id) {None} else {match (p.args@[2],p.args@[3],p.args@[4]) {
                (Text(d),Text(s),Text(o))=>{
                    let old=table[id];
                    let version=old.3+if old.0==d@ {0int} else {1int};
                    if version<=i64::MAX && (o@=="manual"@ || o@=="download"@ || o@=="existing"@) {
                        Some(table.insert(id,(d@,s@,o@,version as i64)))
                    } else {None}
                },
                _=>None,
            }}
        }
    }
    pub proof fn update_columns(r:Revision,q:Plan,p:Plan,table:Map<Key,Data>)
        requires lookup(r,q),upsert(r,p),table.contains_key((r.member,r.live@)),
            r.origin@=="manual"@ || r.origin@=="download"@ || r.origin@=="existing"@,
            table[(r.member,r.live@)].0!=r.digest@ ==> table[(r.member,r.live@)].3<i64::MAX
        ensures ({
            let id=(r.member,r.live@);
            let old=table[id];
            let next=amend(table,p).unwrap();
            &&& owner(q)==Some(id) && owner(p)==Some(id) && amend(table,p).is_some()
            &&& next.contains_key(id) && next[id].0==r.digest@ &&
                next[id].1==r.stamp@ && next[id].2==r.origin@
            &&& next[id].3==old.3+if old.0==r.digest@ {0int} else {1int}
            &&& forall|other:Key| other!=id ==> (#[trigger] next.contains_key(other)==table.contains_key(other)
                && (table.contains_key(other) ==> next[other]==table[other]))
        })
    {
        let id=(r.member,r.live@);
        assert(owner(q)==Some(id) && owner(p)==Some(id));
        let version=table[id].3+if table[id].0==r.digest@ {0int} else {1int};
        assert(i64::MIN<=version<=i64::MAX);
        assert(amend(table,p)==Some(table.insert(id,(r.digest@,r.stamp@,r.origin@,version as i64))));
    }

    // Once the registered digest differs, neither query may return a
    // previously selected cache. No assumption that the old file is valid.
    pub fn revised<R,T,E,F:FnOnce(R)->Result<Option<T>,E>>(
        Ghost(s):Ghost<Shelves>,Ghost(rows):Ghost<Map<Key,Data>>,Ghost(g):Ghost<Progress>,
        member:i64,live:&str,digest:&str,prior:Result<Option<R>,E>,read:F,
        direct:bool,verdict:Option<&str>)->(out:Result<&'static str,E>)
        requires rows.contains_key((member,live@)),rows[(member,live@)].0==digest@,
            s.1.contains_key((member,live@)) ==> s.1[(member,live@)].0!=digest@,
            match prior {Ok(row)=>row.is_some()==current(s,(member,live@),digest@).is_some(),Err(_)=>true},
            match prior {Ok(Some(row))=>read.requires((row,)),_=>true}
        ensures ({
            let id=(member,live@);
            &&& current(s,id,digest@).is_none()
            &&& !s.0.contains_key((member,live@,digest@)) ==> offer(s,rows,g,id).is_none()
            &&& match prior {
                Err(e)=>out==Err(e),
                Ok(row)=>row.is_none() &&
                    match out {Ok(label)=>label@==if direct {"analyze_required"@} else {"warn"@},Err(_)=>false},
            }
        })
    {
        let query=speech(member,live);
        let clock=timing(member,live,digest);
        let activate=activation(member,live);
        proof {
            same_selection(s,rows,member,live,digest,clock,query);
            assert(spoken(s,rows,query)==None && clock_row(s,clock)==None);
            if !s.0.contains_key((member,live@,digest@)) {
                one_selection(s,rows,g,activate,member,live);
                assert(applied(s,rows,g,activate)==(s,0int));
            }
        }
        let body=load_selected(prior,read)?;
        let (_,label)=super::topics::action(true,direct,verdict,body.is_some());
        Ok(label)
    }

    // In a fresh scan with enabled rules, a corrected transcript (first
    // field) or a changed rule set (third field) cannot inherit an opinion
    // once its observed result changes. No condition on the final key.
    pub fn fresh_opinion(old:&[&[u8]],now:&[&[u8]],slot:usize,
        first:[u8;32],second:[u8;32],before:super::topics::ReviewKey,
        after:super::topics::ReviewKey,verdict:Option<&str>,direct:bool)->(label:&'static str)
        requires old.len()==7,now.len()==7,slot==0 || slot==2,
            printed(old[slot as int]@,first),printed(now[slot as int]@,second)
        ensures first@!=second@ ==> old[slot as int]@!=now[slot as int]@ &&
            super::raw::values(old@)!=super::raw::values(now@) &&
            label@==if direct {"review_required"@} else {"warn"@}
    {
        proof {
            distinct_prints(old[slot as int]@,now[slot as int]@,first,second);
            if first@!=second@ {
                assert(super::raw::values(old@)[slot as int]!=super::raw::values(now@)[slot as int]);
            }
        }
        super::topics::previous(old,now,before,after,verdict,true,direct)
    }
}
