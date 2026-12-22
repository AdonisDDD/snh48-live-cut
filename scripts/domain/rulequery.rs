//! Read one complete, ordered view of the keyword ledger. Ownership of the
//! cursor passes to the next step; only ordinary exhaustion releases the rows.
#[cfg(verus_keep_ghost)]
use super::rulebook::{
    Action, Edit, Saved, Text, arguments, contents, exact, image, partition, target,
};
use super::{rulebook::Row, sql, topics};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn statement(p:sql::Plan,member:i64)->bool {
        &&& p.sql@=="SELECT owner,term,rule FROM keyword_rules WHERE owner IN (0,?1) ORDER BY owner,term"@
        &&& p.args@==seq![sql::Value::Int(member)]
    }

    #[verifier::prophetic]
    pub open spec fn prefix<C,E,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        first:C,current:C,member:i64,read:N,rows:Seq<Row>)->bool
        decreases rows.len()
    {
        if rows.len()==0 {first==current} else {
            exists|prior:C| prefix(first,prior,member,read,rows.drop_last()) &&
                #[trigger] read.ensures((prior,member),Ok(Some((current,rows.last()))))
        }
    }

    #[verifier::prophetic]
    pub open spec fn scanned<C,E,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        first:C,member:i64,read:N,out:Result<Vec<Row>,E>)->bool {
        match out {
            Ok(rows)=>exists|last:C| prefix(first,last,member,read,rows@) &&
                #[trigger] read.ensures((last,member),Ok(None)),
            Err(e)=>exists|last:C,seen:Seq<Row>| #[trigger] prefix(first,last,member,read,seen) &&
                read.ensures((last,member),Err(e)),
        }
    }

    // Refine the loop's relational contract for any finite series of
    // observations. The end can be either exhaustion or a specific error.
    // No requirement is imposed on any cursor outside this series.
    #[verifier::prophetic]
    pub open spec fn reports<C,E,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        states:Seq<C>,owner:i64,read:N,rows:Seq<Row>,error:Option<E>)->bool {
        &&& states.len()==rows.len()+1
        &&& forall|i:int,r:Result<Option<(C,Row)>,E>| 0<=i<states.len() &&
            #[trigger] read.ensures((states[i],owner),r) ==> r==if i<rows.len() {
                Ok(Some((states[i+1],rows[i])))
            } else {match error {Some(e)=>Err(e),None=>Ok(None)}}
    }

    proof fn consumed<C,E,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        states:Seq<C>,o:i64,read:N,expected:Seq<Row>,error:Option<E>,seen:Seq<Row>,cursor:C)
        requires reports(states,o,read,expected,error),prefix(states[0],cursor,o,read,seen)
        ensures seen.len()<=expected.len(),seen==expected.take(seen.len() as int),
            cursor==states[seen.len() as int]
        decreases seen.len()
    {
        if seen.len()==0 {assert(seen =~= expected.take(0));return;}
        let p=choose|p:C|prefix(states[0],p,o,read,seen.drop_last()) &&
            #[trigger] read.ensures((p,o),Ok(Some((cursor,seen.last()))));
        consumed(states,o,read,expected,error,seen.drop_last(),p);
        let i=seen.len()-1;
        assert(p==states[i]);
        assert(read.ensures((states[i],o),Ok(Some((cursor,seen.last())))));
        assert(i<expected.len());
        assert(seen.last()==expected[i]);
        assert(seen =~= expected.take(seen.len() as int));
    }

    pub proof fn complete<C,E,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        states:Seq<C>,o:i64,read:N,expected:Seq<Row>,error:Option<E>,out:Result<Vec<Row>,E>)
        requires reports(states,o,read,expected,error),scanned(states[0],o,read,out)
        ensures match out {
            Ok(rows)=>error.is_none() && rows@==expected,
            Err(e)=>error==Some(e),
        }
    {
        match out {
            Ok(rows)=>{
                let last=choose|last:C|prefix(states[0],last,o,read,rows@) &&
                    #[trigger] read.ensures((last,o),Ok(None));
                consumed(states,o,read,expected,error,rows@,last);
                assert(read.ensures((states[rows@.len() as int],o),Ok(None)));
                assert(rows@.len()==expected.len());
                assert(rows@ =~= expected);
            }
            Err(e)=>{
                let (last,seen)=choose|last:C,s:Seq<Row>| #[trigger] prefix(states[0],last,o,read,s)
                    && read.ensures((last,o),Err(e));
                consumed(states,o,read,expected,error,seen,last);
                assert(read.ensures((states[seen.len() as int],o),Err(e)));
            }
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|c:C,o:i64| #[trigger] read.requires((c,o)),
    ensures scanned(first,member,read,out)))]
pub fn scan<C, E, N>(first: C, member: i64, read: N) -> Result<Vec<Row>, E>
where
    N: Fn(C, i64) -> Result<Option<(C, Row)>, E>,
{
    let mut cursor = first;
    let mut rows = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(
        invariant
            forall|c:C,o:i64| #[trigger] read.requires((c,o)),
            prefix(first,cursor,member,read,rows@),
        decreases usize::MAX - rows.len()))]
    loop {
        let received = read(cursor, member);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(read.ensures((cursor,member),received));
            if let Err(e)=&received {
                assert(scanned(first,member,read,Err(*e)));
            }
        }
        let Some((next, row)) = received? else {
            #[cfg(verus_keep_ghost)]
            proof! {assert(scanned(first,member,read,Ok(rows)));}
            return Ok(rows);
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            let longer=rows@.push(row);
            assert(longer.drop_last() =~= rows@);
            assert(read.ensures((cursor,member),Ok(Some((next,longer.last())))));
            reveal_with_fuel(prefix,2);
            assert(prefix(first,next,member,read,longer));
        }
        rows.push(row);
        cursor = next;
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn requested<D,E,Q:FnOnce(&D,sql::Plan<'static>,i64)->Result<Vec<Row>,E>>(
        db:&D,member:i64,run:Q,answer:Result<Vec<Row>,E>)->bool {
        exists|p:sql::Plan<'static>| statement(p,member) &&
            #[trigger] run.ensures((db,p,member),answer)
    }

    // Preparation and binding are outside the scan loop. Only after they
    // succeed does the adapter hand the cursor to scan on this connection.
    #[verifier::prophetic]
    pub open spec fn started<D,E,Q:FnOnce(&D,sql::Plan<'static>,i64)->Result<Vec<Row>,E>,
        C,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        db:&D,member:i64,run:Q,cursor:C,next:N)->bool {
        forall|p:sql::Plan<'static>,a:Result<Vec<Row>,E>| statement(p,member) &&
            #[trigger] run.ensures((db,p,member),a) ==> scanned(cursor,member,next,a)
    }

    pub proof fn on_cursor<D,E,Q:FnOnce(&D,sql::Plan<'static>,i64)->Result<Vec<Row>,E>,
        C,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        db:&D,member:i64,run:Q,first:C,next:N,a:Result<Vec<Row>,E>)
        requires requested(db,member,run,a),started(db,member,run,first,next)
        ensures scanned(first,member,next,a)
    {
        let p=choose|p:sql::Plan<'static>| statement(p,member) &&
            #[trigger] run.ensures((db,p,member),a);
        assert(run.ensures((db,p,member),a));
    }

    pub proof fn empty<C,E,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        first:C,member:i64,next:N,a:Result<Vec<Row>,E>)
        requires scanned(first,member,next,a),
            forall|r:Result<Option<(C,Row)>,E>| #[trigger] next.ensures((first,member),r) ==> r==Ok(None)
        ensures match a {Ok(rows)=>rows@==seq![],Err(_)=>false}
    {
        assert(reports(seq![first],member,next,seq![],None));
        complete(seq![first],member,next,seq![],None,a);
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|d:&D,p:sql::Plan<'static>,o:i64| #[trigger] run.requires((d,p,o)),
    ensures if member<0 {out==Ok(None)} else {
        match out {
            Ok(None)=>false,
            Ok(Some(rows))=>requested(db,member,run,Ok(rows)),
            Err(e)=>requested(db,member,run,Err(e)),
        }
    }))]
pub fn select<D, E, Q>(db: &D, member: i64, run: Q) -> Result<Option<Vec<Row>>, E>
where
    Q: FnOnce(&D, sql::Plan<'static>, i64) -> Result<Vec<Row>, E>,
{
    if member < 0 {
        return Ok(None);
    }
    let plan = topics::query(member);
    let result = run(db, plan, member);
    #[cfg(verus_keep_ghost)]
    proof! {assert(statement(plan,member));assert(run.ensures((db,plan,member),result));}
    Ok(Some(result?))
}

#[cfg(verus_keep_ghost)]
verus! {
    // The input follows ORDER BY owner,term. Filter once, including when
    // both alternatives in IN (0,?1) have the same numeric value.
    pub open spec fn visible(p:sql::Plan,o:i64)->bool {
        o==0 || p.args@[0]==sql::Value::Int(o)
    }
    pub open spec fn view(p:sql::Plan,s:Seq<Row>)->Seq<Row>
        decreases s.len()
    {
        if s.len()==0 {seq![]} else {
            let before=view(p,s.drop_last());
            if visible(p,s.last().owner) {before.push(s.last())} else {before}
        }
    }
    proof fn join(p:sql::Plan,a:Seq<Row>,b:Seq<Row>)
        ensures view(p,a+b)==view(p,a)+view(p,b)
        decreases b.len()
    {
        if b.len()==0 {assert(a+b =~= a);return;}
        join(p,a,b.drop_last());
        assert((a+b).drop_last() =~= a+b.drop_last());
        assert((a+b).last()==b.last());
        reveal_with_fuel(view,2);
        if visible(p,b.last().owner) {
            assert(view(p,a+b) =~= view(p,a)+view(p,b));
        }
    }
    pub proof fn position(p:sql::Plan,member:i64,left:Seq<Row>,row:Row,right:Seq<Row>)
        requires statement(p,member)
        ensures view(p,left+seq![row]+right)==if row.owner==0 || row.owner==member {
            view(p,left).push(row)+view(p,right)
        } else {view(p,left)+view(p,right)}
    {
        join(p,left+seq![row],right);
        assert(left+seq![row] =~= left.push(row));
        assert(left.push(row).drop_last() =~= left);
        reveal_with_fuel(view,2);
    }

    // No reduction to a set: keep duplicates and preserve the entire ordered
    // non-target projection, including all aliases and context entries.
    proof fn split_join(a:Seq<Row>,b:Seq<Row>,o:i64,k:Text)
        ensures ({
            let x=partition(a,a.len(),o,k);
            let y=partition(b,b.len(),o,k);
            partition(a+b,(a+b).len(),o,k)==(x.0+y.0,x.1+y.1)
        })
        decreases b.len()
    {
        let x=partition(a,a.len(),o,k);
        let y=partition(b,b.len(),o,k);
        let z=partition(a+b,(a+b).len(),o,k);
        if b.len()==0 {
            assert(a+b =~= a);
            assert(x.0+y.0 =~= x.0 && x.1+y.1 =~= x.1);
            return;
        }
        let tail=b.drop_last();
        split_join(a,tail,o,k);
        assert(a+b =~= (a+tail).push(b.last()));
        extend_split(a+tail,b.last(),o,k);
        extend_split(tail,b.last(),o,k);
        assert(b =~= tail.push(b.last()));
        assert(z.0 =~= x.0+y.0);
        assert(z.1 =~= x.1+y.1);
    }

    proof fn same_prefix(a:Seq<Row>,b:Seq<Row>,n:nat,o:i64,k:Text)
        requires n<=a.len(),n<=b.len(),a.take(n as int)==b.take(n as int)
        ensures partition(a,n,o,k)==partition(b,n,o,k)
        decreases n
    {
        if n==0 {return;}
        assert(a.take(n as int)[n-1]==a[n-1]);
        assert(b.take(n as int)[n-1]==b[n-1]);
        assert(a.take(n-1) =~= b.take(n-1));
        same_prefix(a,b,(n-1) as nat,o,k);
        reveal_with_fuel(partition,2);
    }

    proof fn extend_split(a:Seq<Row>,r:Row,o:i64,k:Text)
        ensures ({
            let x=partition(a,a.len(),o,k);
            partition(a.push(r),a.len()+1,o,k)==if target(r,o,k) {
                (x.0.push(image(r)),x.1)
            } else {(x.0,x.1.push(image(r)))}
        })
    {
        assert(a.push(r).take(a.len() as int) =~= a.take(a.len() as int));
        same_prefix(a,a.push(r),a.len(),o,k);
        reveal_with_fuel(partition,2);
    }

    // On the no-conflict branch the SQL insertion may sort anywhere.
    // Derive the readback check from the two projections and the actual
    // bound columns, with no constraint on the other rows' payloads.
    pub proof fn inserted(p:sql::Plan,write:sql::Plan,e:Edit,body:Text,
        left:Seq<Row>,r:Row,right:Seq<Row>)
        requires statement(p,e.owner),arguments(e,body,write),!(e.action is Remove),
            write.args@[0]==sql::Value::Int(r.owner),
            (match write.args@[1] {sql::Value::Text(s)=>s@==r.storage@,_=>false}),
            contents(r.rule)==contents(*e.rule),
            partition(view(p,left+right),view(p,left+right).len(),e.owner,e.key@).0.len()==0,
        ensures exact(view(p,left+right),view(p,left+seq![r]+right),e.owner,e.key@,*e.rule,e.action,1),
            view(p,left+seq![r]+right).len()==view(p,left+right).len()+1,
            view(p,left+seq![r]+right)[view(p,left).len() as int]==r
    {
        let a=view(p,left);
        let b=view(p,right);
        let o=e.owner;
        let k=e.key@;
        assert(r.storage@==k);
        assert(target(r,o,k));
        join(p,left,right);
        position(p,o,left,r,right);
        split_join(a,b,o,k);
        split_join(a.push(r),b,o,k);
        extend_split(a,r,o,k);
        let z=partition(a.push(r)+b,(a.push(r)+b).len(),o,k);
        assert(z.0.len()==1 && z.0[0]==image(r));
    }

    // Decoding the same bytes in a later SELECT produces new owned
    // strings. Compare their contents in order, never their identities.
    pub open spec fn same_rows(a:Seq<Row>,b:Seq<Row>)->bool {
        &&& a.len()==b.len()
        &&& forall|i:int|0<=i<a.len() ==> #[trigger] image(a[i])==#[trigger] image(b[i])
    }

    pub proof fn same_partition(a:Seq<Row>,b:Seq<Row>,n:nat,o:i64,k:Text)
        requires same_rows(a,b),n<=a.len()
        ensures partition(a,n,o,k)==partition(b,n,o,k)
        decreases n
    {
        if n==0 {return;}
        same_partition(a,b,(n-1) as nat,o,k);
        assert(image(a[n-1])==image(b[n-1]));
        assert(target(a[n-1],o,k)==target(b[n-1],o,k));
        reveal_with_fuel(partition,2);
    }

    pub open spec fn absent(a:Seq<Row>,o:i64,k:Text)->bool {
        forall|i:int|0<=i<a.len() ==> !#[trigger] target(a[i],o,k)
    }

    proof fn not_selected(a:Seq<Row>,n:nat,o:i64,k:Text)
        requires absent(a,o,k),n<=a.len()
        ensures partition(a,n,o,k).0.len()==0
        decreases n
    {
        if n==0 {return;}
        not_selected(a,(n-1) as nat,o,k);
        assert(!target(a[n-1],o,k));
        reveal_with_fuel(partition,2);
    }

    pub proof fn filtered(p:sql::Plan,a:Seq<Row>,o:i64,k:Text)
        requires absent(a,o,k)
        ensures absent(view(p,a),o,k),partition(view(p,a),view(p,a).len(),o,k).0.len()==0
        decreases a.len()
    {
        if a.len()>0 {
            assert forall|i:int|0<=i<a.drop_last().len() implies
                !#[trigger] target(a.drop_last()[i],o,k) by {
                assert(a.drop_last()[i]==a[i]);
            }
            filtered(p,a.drop_last(),o,k);
            let b=view(p,a.drop_last());
            assert forall|i:int|0<=i<view(p,a).len() implies
                !#[trigger] target(view(p,a)[i],o,k) by {
                if i<b.len() {assert(view(p,a)[i]==b[i]);assert(!target(b[i],o,k));}
                else {assert(view(p,a)[i]==a[a.len()-1]);}
            }
        }
        not_selected(view(p,a),view(p,a).len(),o,k);
    }

    pub proof fn all_visible(p:sql::Plan,member:i64,a:Seq<Row>)
        requires statement(p,member),
            forall|i:int|0<=i<a.len() ==> (#[trigger] a[i]).owner==0 || a[i].owner==member
        ensures view(p,a)==a
        decreases a.len()
    {
        if a.len()==0 {assert(a =~= seq![]);return;}
        assert forall|i:int|0<=i<a.drop_last().len() implies
            (#[trigger] a.drop_last()[i]).owner==0 || a.drop_last()[i].owner==member by {
            assert(a.drop_last()[i]==a[i]);
        }
        all_visible(p,member,a.drop_last());
        assert(visible(p,a[a.len()-1].owner));
        assert(a.drop_last().push(a.last()) =~= a);
    }

    // The edit changes the whole ledger, whereas the two SELECTs made
    // in its transaction see only owner 0 and the requested owner.
    pub proof fn fresh_insert(p:sql::Plan,write:sql::Plan,e:Edit,body:Text,
        left:Seq<Row>,r:Row,right:Seq<Row>,before:Seq<Row>,after:Seq<Row>)
        requires statement(p,e.owner),arguments(e,body,write),!(e.action is Remove),
            write.args@[0]==sql::Value::Int(r.owner),
            (match write.args@[1] {sql::Value::Text(s)=>s@==r.storage@,_=>false}),
            contents(r.rule)==contents(*e.rule),absent(left+right,e.owner,e.key@),
            same_rows(view(p,left+right),before),
            same_rows(view(p,left+seq![r]+right),after)
        ensures exact(before,after,e.owner,e.key@,*e.rule,e.action,1),
            after.len()==before.len()+1,
            0<=view(p,left).len()<after.len(),
            image(after[view(p,left).len() as int])==(e.owner,e.key@,contents(*e.rule))
    {
        filtered(p,left+right,e.owner,e.key@);
        inserted(p,write,e,body,left,r,right);
        same_partition(view(p,left+right),before,before.len(),e.owner,e.key@);
        same_partition(view(p,left+seq![r]+right),after,after.len(),e.owner,e.key@);
        position(p,e.owner,left,r,right);
        let i=view(p,left).len() as int;
        assert(image(after[i])==image(view(p,left+seq![r]+right)[i]));
    }

    // Auxiliary index across transactions. The ordered equality above is
    // still required on each read. Each entry here has a unique position,
    // and no other row is allowed to use its primary key.
    pub open spec fn at_key(a:Seq<Row>,v:Saved,i:int)->bool {
        &&& 0<=i<a.len() && image(a[i])==v
        &&& forall|j:int|0<=j<a.len() && #[trigger] target(a[j],v.0,v.1) ==> i==j
    }
    pub open spec fn tracks(a:Seq<Row>,items:Set<Saved>,n:nat)->bool {
        &&& a.len()==n
        &&& forall|i:int|0<=i<a.len() ==> items.contains(#[trigger] image(a[i]))
        &&& forall|v:Saved| #[trigger] items.contains(v) ==> exists|i:int| #[trigger] at_key(a,v,i)
    }
    pub open spec fn unused_key(items:Set<Saved>,o:i64,k:Text)->bool {
        forall|v:Saved| #[trigger] items.contains(v) ==> v.0!=o || v.1!=k
    }

    pub proof fn start()
        ensures tracks(seq![],Set::empty(),0)
    {}

    pub proof fn track_read(a:Seq<Row>,b:Seq<Row>,items:Set<Saved>,n:nat)
        requires tracks(a,items,n),same_rows(a,b)
        ensures tracks(b,items,n)
    {
        assert forall|i:int|0<=i<b.len() implies items.contains(#[trigger] image(b[i])) by {
            assert(image(a[i])==image(b[i]));
        }
        assert forall|v:Saved| #[trigger] items.contains(v) implies
            exists|i:int| #[trigger] at_key(b,v,i) by {
            let i=choose|i:int| #[trigger] at_key(a,v,i);
            assert(image(a[i])==image(b[i]));
            assert forall|j:int|0<=j<b.len() && #[trigger] target(b[j],v.0,v.1) implies i==j by {
                assert(image(a[j])==image(b[j]));
                assert(target(a[j],v.0,v.1));
            }
            assert(at_key(b,v,i));
        }
    }

    pub proof fn free(a:Seq<Row>,items:Set<Saved>,n:nat,o:i64,k:Text)
        requires tracks(a,items,n),unused_key(items,o,k)
        ensures absent(a,o,k)
    {
        assert forall|i:int|0<=i<a.len() implies !#[trigger] target(a[i],o,k) by {
            assert(items.contains(image(a[i])));
        }
    }

    pub proof fn track_insert(left:Seq<Row>,r:Row,right:Seq<Row>,items:Set<Saved>,n:nat)
        requires tracks(left+right,items,n),absent(left+right,r.owner,r.storage@)
        ensures tracks(left+seq![r]+right,items.insert(image(r)),n+1)
    {
        let a=left+right;
        let b=left+seq![r]+right;
        let p=left.len() as int;
        assert(b[p]==r);
        assert forall|j:int|0<=j<b.len() implies
            items.insert(image(r)).contains(#[trigger] image(b[j])) by {
            if j<p {assert(b[j]==a[j]);assert(items.contains(image(a[j])));}
            if j>p {assert(b[j]==a[j-1]);assert(items.contains(image(a[j-1])));}
        }
        assert forall|v:Saved| #[trigger] items.insert(image(r)).contains(v) implies
            exists|i:int| #[trigger] at_key(b,v,i) by {
            if v==image(r) {
                assert forall|j:int|0<=j<b.len() && #[trigger] target(b[j],v.0,v.1) implies p==j by {
                    if j<p {assert(a[j]==b[j]);assert(!target(a[j],r.owner,r.storage@));}
                    if j>p {assert(a[j-1]==b[j]);assert(!target(a[j-1],r.owner,r.storage@));}
                }
                assert(at_key(b,v,p));
            } else {
                let i=choose|i:int| #[trigger] at_key(a,v,i);
                let k=if i<p {i} else {i+1};
                assert(b[k]==a[i]);
                assert(!target(a[i],r.owner,r.storage@));
                assert forall|j:int|0<=j<b.len() && #[trigger] target(b[j],v.0,v.1) implies k==j by {
                    if j<p {assert(a[j]==b[j]);assert(target(a[j],v.0,v.1));}
                    if j>p {assert(a[j-1]==b[j]);assert(target(a[j-1],v.0,v.1));}
                }
                assert(at_key(b,v,k));
            }
        }
    }

    pub open spec fn placed(a:Seq<Row>,b:Seq<Row>,v:Saved)->bool {
        exists|l:Seq<Row>,r:Row,h:Seq<Row>| b==l+seq![r]+h &&
            #[trigger] image(r)==v && #[trigger] concatenate(l,h)==a
    }
    pub open spec fn concatenate(l:Seq<Row>,h:Seq<Row>)->Seq<Row> {l+h}

    pub proof fn next_table(a:Seq<Row>,b:Seq<Row>,items:Set<Saved>,n:nat,v:Saved)
        requires tracks(a,items,n),unused_key(items,v.0,v.1),placed(a,b,v)
        ensures tracks(b,items.insert(v),n+1)
    {
        let (l,r,h)=choose|l:Seq<Row>,r:Row,h:Seq<Row>| b==l+seq![r]+h &&
            #[trigger] image(r)==v && #[trigger] concatenate(l,h)==a;
        free(a,items,n,v.0,v.1);
        track_insert(l,r,h,items,n);
    }

    pub proof fn insert_record(p:sql::Plan,write:sql::Plan,e:Edit,body:Text,
        left:Seq<Row>,r:Row,right:Seq<Row>,before:Seq<Row>,items:Set<Saved>,n:nat)
        requires statement(p,e.owner),arguments(e,body,write),!(e.action is Remove),
            image(r)==(e.owner,e.key@,contents(*e.rule)),
            tracks(left+right,items,n),unused_key(items,e.owner,e.key@),
            same_rows(view(p,left+right),before)
        ensures tracks(left+seq![r]+right,items.insert((e.owner,e.key@,contents(*e.rule))),n+1),
            placed(left+right,left+seq![r]+right,(e.owner,e.key@,contents(*e.rule))),
            exact(before,view(p,left+seq![r]+right),e.owner,e.key@,*e.rule,e.action,1),
            view(p,left+seq![r]+right).len()==before.len()+1
    {
        free(left+right,items,n,e.owner,e.key@);
        track_insert(left,r,right,items,n);
        assert(concatenate(left,right)==left+right);
        assert(placed(left+right,left+seq![r]+right,image(r)));
        let expected=view(p,left+seq![r]+right);
        assert(same_rows(expected,expected));
        fresh_insert(p,write,e,body,left,r,right,before,expected);
    }

    pub proof fn hidden(p:sql::Plan,s:Seq<Row>)
        requires statement(p,0),forall|i:int|0<=i<s.len() ==> (#[trigger] s[i]).owner!=0
        ensures view(p,s)==seq![]
        decreases s.len()
    {
        if s.len()==0 {return;}
        assert forall|i:int|0<=i<s.drop_last().len() implies (#[trigger] s.drop_last()[i]).owner!=0 by {
            assert(s.drop_last()[i]==s[i]);
        }
        hidden(p,s.drop_last());
        assert(!visible(p,s[s.len()-1].owner));
    }

    pub proof fn member_read(p:sql::Plan,o:i64,table:Seq<Row>,items:Set<Saved>,n:nat,rows:Seq<Row>)
        requires statement(p,o),tracks(table,items,n),same_rows(view(p,table),rows),
            forall|v:Saved| #[trigger] items.contains(v) ==> v.0==0 || v.0==o
        ensures tracks(rows,items,n),view(p,table)==table
    {
        assert forall|i:int|0<=i<table.len() implies
            (#[trigger] table[i]).owner==0 || table[i].owner==o by {
            assert(items.contains(image(table[i])));
        }
        all_visible(p,o,table);
        track_read(table,rows,items,n);
    }

    // The DELETE predicate is evaluated on the whole ledger. An
    // unaffected row keeps its position relative to every other survivor.
    pub proof fn track_delete(left:Seq<Row>,r:Row,right:Seq<Row>,items:Set<Saved>,n:nat)
        requires tracks(left+seq![r]+right,items,n)
        ensures n>0,tracks(left+right,items.remove(image(r)),(n-1) as nat),
            absent(left+right,r.owner,r.storage@),unused_key(items.remove(image(r)),r.owner,r.storage@),
            placed(left+right,left+seq![r]+right,image(r))
    {
        let a=left+seq![r]+right;
        let b=left+right;
        let p=left.len() as int;
        let v=image(r);
        assert(a[p]==r);
        assert(concatenate(left,right)==b);
        assert(placed(b,a,v));
        assert(items.contains(image(a[p])));
        let t=choose|t:int| #[trigger] at_key(a,v,t);
        assert(target(a[p],v.0,v.1));
        assert(t==p);
        assert forall|j:int|0<=j<b.len() implies !#[trigger] target(b[j],r.owner,r.storage@) by {
            let i=if j<p {j} else {j+1};
            assert(b[j]==a[i]);
            assert(!target(a[i],v.0,v.1));
        }
        assert forall|j:int|0<=j<b.len() implies items.remove(v).contains(#[trigger] image(b[j])) by {
            let i=if j<p {j} else {j+1};
            assert(b[j]==a[i]);
            assert(items.contains(image(a[i])));
            assert(!target(b[j],r.owner,r.storage@));
        }
        assert forall|w:Saved| #[trigger] items.remove(v).contains(w) implies
            exists|j:int| #[trigger] at_key(b,w,j) by {
            let i=choose|i:int| #[trigger] at_key(a,w,i);
            assert(i!=p);
            let j=if i<p {i} else {i-1};
            assert(b[j]==a[i]);
            assert forall|k:int|0<=k<b.len() && #[trigger] target(b[k],w.0,w.1) implies j==k by {
                let h=if k<p {k} else {k+1};
                assert(a[h]==b[k]);
                assert(target(a[h],w.0,w.1));
            }
            assert(at_key(b,w,j));
        }
        assert forall|w:Saved| #[trigger] items.remove(v).contains(w) implies
            w.0!=r.owner || w.1!=r.storage@ by {
            let i=choose|i:int| #[trigger] at_key(b,w,i);
            assert(!target(b[i],r.owner,r.storage@));
        }
    }

    pub proof fn after_delete(a:Seq<Row>,b:Seq<Row>,items:Set<Saved>,n:nat,v:Saved)
        requires tracks(a,items,n),placed(b,a,v)
        ensures n>0,tracks(b,items.remove(v),(n-1) as nat),unused_key(items.remove(v),v.0,v.1)
    {
        let (l,r,h)=choose|l:Seq<Row>,r:Row,h:Seq<Row>| a==l+seq![r]+h &&
            #[trigger] image(r)==v && #[trigger] concatenate(l,h)==b;
        track_delete(l,r,h,items,n);
    }

    pub proof fn delete_record(p:sql::Plan,write:sql::Plan,e:Edit,body:Text,
        left:Seq<Row>,r:Row,right:Seq<Row>,before:Seq<Row>,items:Set<Saved>,n:nat)
        requires statement(p,e.owner),arguments(e,body,write),e.action is Remove,
            tracks(left+seq![r]+right,items,n),same_rows(view(p,left+seq![r]+right),before),
            write.args@[0]==sql::Value::Int(r.owner),
            (match write.args@[1] {sql::Value::Text(k)=>k@==r.storage@,_=>false})
        ensures tracks(left+right,items.remove(image(r)),(n-1) as nat),n>0,
            exact(before,view(p,left+right),e.owner,e.key@,*e.rule,e.action,1),
            view(p,left+right).len()+1==before.len(),
            placed(left+right,left+seq![r]+right,image(r)),
            unused_key(items.remove(image(r)),e.owner,e.key@)
    {
        let o=e.owner;
        let k=e.key@;
        let a=view(p,left);
        let b=view(p,right);
        assert(target(r,o,k));
        track_delete(left,r,right,items,n);
        position(p,o,left,r,right);
        join(p,left,right);
        filtered(p,left+right,o,k);
        extend_split(a,r,o,k);
        split_join(a,b,o,k);
        split_join(a.push(r),b,o,k);
        same_partition(view(p,left+seq![r]+right),before,before.len(),o,k);
        assert(partition(before,before.len(),o,k).0.len()==1);
    }
}
