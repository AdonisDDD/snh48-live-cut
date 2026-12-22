//! Connect an incoming spelling, its aliases, the ledger key and the review
//! reference. The projection is shared by the CLI and the verifier.
#[cfg(verus_keep_ghost)]
use super::{rulebook::*, rulequery as query, topics};
use super::{
    rulebook::{self as book, Action, Row, Rule, Rules},
    sql,
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Person<'a> {
    id: i64,
    raw: &'a str,
    key: String,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub closed spec fn person_input(p:Person,id:i64,s:Text,m:Mapping)->bool {
        p.id==id && p.raw@==s && p.key@==norm(s,m) && id>0 && usable(s,m)
    }
    pub open spec fn prior(s:Seq<Row>,owner:i64,id:i64,r:Option<Rule>)->bool {
        match r {
            None=>forall|j:int|0<=j<s.len() ==> !#[trigger] person_match(s[j],owner,id),
            Some(old)=>exists|j:int| #[trigger] first(s,s.len() as int,owner,id,j) && old==s[j].rule,
        }
    }
    pub open spec fn starting(r:Option<Rule>)->Seq<String> {
        match r {None=>seq![],Some(x)=>x.aliases@}
    }
    pub open spec fn prepared(s:Seq<Row>,owner:i64,id:i64,name:Text,extra:Seq<&str>,m:Mapping,
        result:Option<Rule>)->bool {
        &&& result.is_some()==(exists|old:Option<Rule>| #[trigger] prior(s,owner,id,old) &&
            usable_all(starting(old),m) && inputs(extra,extra.len() as int,m))
        &&& result.is_some() ==> ({
            let r=result.unwrap();
            &&& r.person_id==Some(id) && r.term@==name && usable_all(r.aliases@,m)
            &&& exists|old:Option<Rule>| #[trigger] prior(s,owner,id,old) &&
                strings(r.aliases@)==aliases(strings(starting(old)),norm(name,m),extra,extra.len(),m)
                && match old {
                    None=> r.meaning@.len()==0 && r.context.len()==0,
                    Some(x)=>r.meaning@==x.meaning@ && strings(r.context@)==strings(x.context@),
                }
        })
    }
    proof fn unique_prior(s:Seq<Row>,o:i64,id:i64,a:Option<Rule>,b:Option<Rule>)
        requires prior(s,o,id,a),prior(s,o,id,b)
        ensures a==b
    {
        if a.is_some() {
            let i=choose|i:int| #[trigger] first(s,s.len() as int,o,id,i) && a.unwrap()==s[i].rule;
            assert(person_match(s[i],o,id));
            assert(b.is_some());
            let j=choose|j:int| #[trigger] first(s,s.len() as int,o,id,j) && b.unwrap()==s[j].rule;
            assert(person_match(s[j],o,id));
            assert(i==j);
        } else if b.is_some() {
            let j=choose|j:int| #[trigger] first(s,s.len() as int,o,id,j) && b.unwrap()==s[j].rule;
            assert(person_match(s[j],o,id));
        }
    }
    proof fn same_words(a:Seq<String>,b:Seq<String>,m:Mapping)
        requires strings(a)==strings(b)
        ensures usable_all(a,m)==usable_all(b,m)
    {
        assert(strings(a).len()==a.len());
        assert(strings(b).len()==b.len());
        assert(a.len()==b.len());
        assert forall|i:int|0<=i<a.len() implies (#[trigger] a[i])@==b[i]@ by {
            assert(strings(a)[i]==a[i]@);
            assert(strings(b)[i]==b[i]@);
        }
        if usable_all(a,m) {
            assert forall|i:int|0<=i<b.len() implies #[trigger] usable(b[i]@,m) by {
                assert(usable(a[i]@,m));
            }
        } else {
            let i=choose|i:int|0<=i<a.len() && !#[trigger] usable(a[i]@,m);
            assert(!usable(b[i]@,m));
        }
    }

    // At the driver boundary relate each named column to a position in
    // the executed INSERT. The decoded Rule is not a driver postcondition.
    #[verifier::prophetic]
    pub open spec fn columns<T,E,I:FnOnce(&T,&str)->Result<i64,E>,S:Fn(&T,&str)->Result<String,E>>(
        row:&T,p:sql::Plan,integer:I,text:S)->bool {
        &&& p.args.len()==3
        &&& forall|r:Result<i64,E>| #[trigger] integer.ensures((row,"owner"),r) ==>
            match r {Ok(o)=>p.args@[0]==sql::Value::Int(o),_=>false}
        &&& forall|r:Result<String,E>| #[trigger] text.ensures((row,"term"),r) ==>
            match (r,p.args@[1]) {(Ok(k),sql::Value::Text(t))=>k@==t@,_=>false}
        &&& forall|r:Result<String,E>| #[trigger] text.ensures((row,"rule"),r) ==>
            match (r,p.args@[2]) {(Ok(s),sql::Value::Text(t))=>s@==t@,_=>false}
    }

    // Only the body actually encoded from the submitted rule can be
    // used to obtain this implication. Both arrays retain multiplicity.
    #[verifier::prophetic]
    pub open spec fn codec<E,F:FnOnce(&Rule)->Result<String,E>,D:FnOnce(String)->Result<Rule,E>>(
        encode:F,decode:D,input:&Rule,body:String)->bool {
        &&& encode.ensures((input,),Ok(body))
        &&& forall|s:String,r:Result<Rule,E>| s@==body@ && #[trigger] decode.ensures((s,),r)
            ==> match r {Ok(x)=>contents(x)==contents(*input),_=>false}
    }

    proof fn original(a:Rule,b:Rule,m:Mapping)
        requires contents(a)==contents(b), accepts(a,m)
        ensures accepts(b,m),stored(a,m)==stored(b,m)
    {
        same_words(a.aliases@,b.aliases@,m);
        same_words(a.context@,b.context@,m);
        assert(a.aliases.len()==strings(a.aliases@).len());
        assert(b.aliases.len()==strings(b.aliases@).len());
        assert(a.context.len()==strings(a.context@).len());
        assert(b.context.len()==strings(b.context@).len());
    }

    pub proof fn reread<T,E,I:FnOnce(&T,&str)->Result<i64,E>,S:Fn(&T,&str)->Result<String,E>,
        F:FnOnce(&Rule)->Result<String,E>,D:FnOnce(String)->Result<Rule,E>>(
        row:&T,integer:I,text:S,encode:F,decode:D,body:String,plan:sql::Plan,
        e:Edit,m:Mapping,out:Result<Option<Row>,E>,member:i64)
        requires e.owner>=0,!(e.action is Remove),accepts(*e.rule,m),e.key@==stored(*e.rule,m),
            e.owner==0 || e.owner==member,
            arguments(e,body@,plan),columns(row,plan,integer,text),codec(encode,decode,e.rule,body),
            fetched(row,member,integer,text,decode,m,out)
        ensures match out {
            Ok(Some(x))=>loaded(member,x,m) && image(x)==(e.owner,e.key@,contents(*e.rule)),
            _=>false,
        }
    {
        assert forall|o:Result<i64,E>| #[trigger] integer.ensures((row,"owner"),o)
            implies o==Ok(e.owner) by {}
        assert forall|k:Result<String,E>| #[trigger] text.ensures((row,"term"),k)
            implies match k {Ok(key)=>key@==e.key@,_=>false} by {}
        assert forall|s:Result<String,E>| #[trigger] text.ensures((row,"rule"),s)
            implies match s {Ok(t)=>t@==body@,_=>false} by {}
        assert forall|s:String,v:Result<Rule,E>| s@==body@ && #[trigger] decode.ensures((s,),v)
            implies match v {
                Ok(r)=>contents(r)==contents(*e.rule) && fits(member,e.owner,e.key@,r,m),
                _=>false,
            } by {
            if let Ok(r)=v {original(*e.rule,r,m);}
        }
    }

    pub proof fn from_insert<T,E,I:FnOnce(&T,&str)->Result<i64,E>,S:Fn(&T,&str)->Result<String,E>,
        F:FnOnce(&Rule)->Result<String,E>,D:FnOnce(String)->Result<Rule,E>>(
        row:&T,integer:I,text:S,encode:F,decode:D,body:String,plan:sql::Plan,
        e:Edit,m:Mapping,out:Result<Option<Row>,E>)
        requires e.owner>=0,!(e.action is Remove),accepts(*e.rule,m),e.key@==stored(*e.rule,m),
            arguments(e,body@,plan),columns(row,plan,integer,text),codec(encode,decode,e.rule,body),
            fetched(row,e.owner,integer,text,decode,m,out)
        ensures match out {
            Ok(Some(x))=>loaded(e.owner,x,m) && image(x)==(e.owner,e.key@,contents(*e.rule)),
            _=>false,
        }
    {
        reread(row,integer,text,encode,decode,body,plan,e,m,out,e.owner);
    }

    // Each cursor entry has its own bound statement and encoded body.
    // Its owner may be global even when the cursor is for a member.
    #[verifier::prophetic]
    pub open spec fn origin<U,E,I:FnOnce(&U,&str)->Result<i64,E>,S:Fn(&U,&str)->Result<String,E>,
        F:FnOnce(&Rule)->Result<String,E>,D:FnOnce(String)->Result<Rule,E>>(
        member:i64,old:Row,integer:I,text:S,encode:F,decode:D,m:Mapping,out:Result<Option<Row>,E>)->bool {
        exists|row:&U,body:String,plan:sql::Plan,e:Edit|
            e.owner>=0 && (e.owner==0 || e.owner==member) && !(e.action is Remove) &&
            accepts(*e.rule,m) && e.key@==stored(*e.rule,m) &&
            image(old)==(e.owner,e.key@,contents(*e.rule)) &&
            #[trigger] arguments(e,body@,plan) && #[trigger] columns(row,plan,integer,text) &&
            #[trigger] codec(encode,decode,e.rule,body) && fetched(row,member,integer,text,decode,m,out)
    }

    pub proof fn saved_source<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>,
        U,I:FnOnce(&U,&str)->Result<i64,E>,S:Fn(&U,&str)->Result<String,E>,
        D:FnOnce(String)->Result<Rule,E>>(
        tx:&T,before:Seq<Row>,e:Edit,io:Access<F,X,R>,write:Result<Option<Vec<Row>>,E>,
        body:String,p:sql::Plan,member:i64,old:Row,m:Mapping,
        row:&U,integer:I,text:S,decode:D,entry:Result<Option<Row>,E>)
        requires e.owner>=0,!(e.action is Remove),accepts(*e.rule,m),e.key@==stored(*e.rule,m),
            delivered(tx,before,e,io.encode,io.execute,io.read,write,body,p,Ok(1)),
            image(old)==(e.owner,e.key@,contents(*e.rule)),old.owner==0 || old.owner==member,
            columns(row,p,integer,text),codec(io.encode,decode,e.rule,body),
            fetched(row,member,integer,text,decode,m,entry)
        ensures origin(member,old,integer,text,io.encode,decode,m,entry)
    {
        assert(arguments(e,body@,p));
        assert(codec(io.encode,decode,e.rule,body));
        assert(columns(row,p,integer,text));
    }

    pub proof fn decoded<U,E,I:FnOnce(&U,&str)->Result<i64,E>,S:Fn(&U,&str)->Result<String,E>,
        F:FnOnce(&Rule)->Result<String,E>,D:FnOnce(String)->Result<Rule,E>>(
        member:i64,old:Row,integer:I,text:S,encode:F,decode:D,m:Mapping,out:Result<Option<Row>,E>)
        requires origin(member,old,integer,text,encode,decode,m,out)
        ensures match out {
            Ok(Some(x))=>loaded(member,x,m) && image(x)==image(old),
            _=>false,
        }
    {
        let (row,body,plan,e)=choose|row:&U,body:String,plan:sql::Plan,e:Edit|
            e.owner>=0 && (e.owner==0 || e.owner==member) && !(e.action is Remove) &&
            accepts(*e.rule,m) && e.key@==stored(*e.rule,m) &&
            image(old)==(e.owner,e.key@,contents(*e.rule)) &&
            #[trigger] arguments(e,body@,plan) && #[trigger] columns(row,plan,integer,text) &&
            #[trigger] codec(encode,decode,e.rule,body) && fetched(row,member,integer,text,decode,m,out);
        reread(row,integer,text,encode,decode,body,plan,e,m,out,member);
    }

    // Resolve next_rule's two nested Results from the actual getters.
    // Neither accurate business fields nor the success of load is an
    // input to this implication.
    pub proof fn ordered_read<U,E,I:FnOnce(&U,&str)->Result<i64,E>,S:Fn(&U,&str)->Result<String,E>,
        F:FnOnce(&Rule)->Result<String,E>,D:FnOnce(String)->Result<Rule,E>,
        C,N:Fn(C,i64)->Result<Option<(C,Row)>,E>,T,
        Q:FnOnce(&T,sql::Plan<'static>,i64)->Result<Vec<Row>,E>>(
        db:&T,member:i64,old:Seq<Row>,integer:I,text:S,encode:F,decode:D,m:Mapping,
        states:Seq<C>,entries:Seq<Result<Option<Row>,E>>,next:N,run:Q,answer:Result<Vec<Row>,E>)
        requires states.len()==old.len()+1,entries.len()==old.len(),
            forall|i:int|0<=i<old.len() ==>
                #[trigger] origin(member,old[i],integer,text,encode,decode,m,entries[i]),
            forall|i:int,r:Result<Option<(C,Row)>,E>|0<=i<states.len() &&
                #[trigger] next.ensures((states[i],member),r) ==>
                if i==old.len() {r==Ok(None)} else {match entries[i] {
                    Ok(Some(x))=>r==Ok(Some((states[i+1],x))),Err(e)=>r==Err(e),Ok(None)=>r.is_err(),
                }},
            query::started(db,member,run,states[0],next),query::requested(db,member,run,answer)
        ensures match answer {
            Ok(rows)=>query::same_rows(old,rows@) && clean_rows(rows@,member,m),
            _=>false,
        }
    {
        let expected=Seq::new(old.len(),|i:int|choose|x:Row| #![auto] entries[i]==Ok(Some(x)));
        assert(expected.len()==old.len());
        assert forall|i:int|0<=i<old.len() implies
            (#[trigger] entries[i])==Ok(Some(expected[i])) &&
            image(expected[i])==image(old[i]) && loaded(member,expected[i],m) by {
            assert(origin(member,old[i],integer,text,encode,decode,m,entries[i]));
            decoded(member,old[i],integer,text,encode,decode,m,entries[i]);
            if let Ok(Some(x))=entries[i] {
                assert(exists|y:Row| #![auto] entries[i]==Ok(Some(y)));
                assert(expected[i]==x);
            }
        }
        assert forall|i:int,r:Result<Option<(C,Row)>,E>|0<=i<states.len() &&
            #[trigger] next.ensures((states[i],member),r) implies
            r==if i<expected.len() {Ok(Some((states[i+1],expected[i])))} else {Ok(None)} by {
            if i<expected.len() {assert(entries[i]==Ok(Some(expected[i])));}
        }
        assert(query::reports(states,member,next,expected,None));
        query::on_cursor(db,member,run,states[0],next,answer);
        query::complete(states,member,next,expected,None,answer);
        assert forall|i:int|0<=i<old.len() implies
            #[trigger] image(old[i])==#[trigger] image(expected[i]) by {assert(entries[i]==Ok(Some(expected[i])));}
        assert forall|i:int|0<=i<expected.len() implies
            #[trigger] loaded(member,expected[i],m) by {assert(entries[i]==Ok(Some(expected[i])));}
    }

    // For any insertion position in the ordered result, join the getter
    // observations to the actual write and SELECT arguments. No condition
    // on unrelated payloads and no preselected business row.
    pub proof fn inserted_view<T,E,I:FnOnce(&T,&str)->Result<i64,E>,S:Fn(&T,&str)->Result<String,E>,
        F:FnOnce(&Rule)->Result<String,E>,D:FnOnce(String)->Result<Rule,E>>(
        row:&T,integer:I,text:S,encode:F,decode:D,body:String,plan:sql::Plan,
        e:Edit,m:Mapping,out:Result<Option<Row>,E>,select:sql::Plan,left:Seq<Row>,right:Seq<Row>)
        requires e.owner>=0,!(e.action is Remove),accepts(*e.rule,m),e.key@==stored(*e.rule,m),
            arguments(e,body@,plan),columns(row,plan,integer,text),codec(encode,decode,e.rule,body),
            fetched(row,e.owner,integer,text,decode,m,out),query::statement(select,e.owner),
            ({let old=query::view(select,left+right);partition(old,old.len(),e.owner,e.key@).0.len()==0})
        ensures match out {
            Ok(Some(x))=>{
                let old=query::view(select,left+right);
                let after=query::view(select,left+seq![x]+right);
                &&& exact(old,after,e.owner,e.key@,*e.rule,e.action,1)
                &&& after.len()==old.len()+1
                &&& image(after[query::view(select,left).len() as int])==(e.owner,e.key@,contents(*e.rule))
            },
            _=>false,
        }
    {
        from_insert(row,integer,text,encode,decode,body,plan,e,m,out);
        if let Ok(Some(x))=out {
            query::inserted(select,plan,e,body@,left,x,right);
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|c:char| #[trigger] lower.requires((c,)),
    ensures forall|m:Mapping| #[trigger] maps(lower,m) ==> (
        out.is_some()==(id>0 && usable(name@,m)) &&
        (out.is_some() ==> person_input(out.unwrap(),id,name@,m)))))]
pub fn identify<'a, F: Fn(char) -> String>(
    id: i64,
    name: &'a str,
    lower: &F,
) -> Option<Person<'a>> {
    if id <= 0 {
        return None;
    }
    let key = book::key(name, lower)?;
    Some(Person { id, raw: name, key })
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|c:char| #[trigger] lower.requires((c,)),
    ensures forall|m:Mapping,id:i64,name:Text| maps(lower,m) &&
        #[trigger] person_input(p,id,name,m) ==> prepared(rows@,owner,id,name,extra@,m,out)))]
pub fn prepare<F: Fn(char) -> String>(
    rows: &[Row],
    owner: i64,
    p: Person<'_>,
    extra: &[&str],
    lower: &F,
) -> Option<Rule> {
    let Some(previous) = book::previous(rows, owner, p.id) else {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|old:Option<Rule>| !#[trigger] prior(rows@,owner,p.id,old) by {
                if let Some(x)=old {
                    if prior(rows@,owner,p.id,old) {
                        let i=choose|i:int| #[trigger] first(rows@,rows.len() as int,owner,p.id,i) && x==rows@[i].rule;
                        assert(first(rows@,rows.len() as int,owner,p.id,i));
                    }
                }
            }
        }
        return None;
    };
    let mut rule = book::person(p.raw, p.id, previous);
    #[cfg(verus_keep_ghost)]
    let base: Ghost<Vec<String>> = verus_exec_expr!(Ghost(rule.aliases));
    let ok = book::merge(&mut rule.aliases, &p.key, extra, lower);
    #[cfg(verus_keep_ghost)]
    proof! {
        let prior_rule=match previous {None=>None,Some(r)=>Some(*r)};
        assert(prior(rows@,owner,p.id,prior_rule));
        assert(strings(starting(prior_rule))==strings(base@@));
        assert forall|m:Mapping,id:i64,name:Text| maps(lower,m) && #[trigger] person_input(p,id,name,m)
            implies prepared(rows@,owner,id,name,extra@,m,if ok {Some(rule)} else {None}) by {
            same_words(starting(prior_rule),base@@,m);
            if !ok {
                assert forall|r:Option<Rule>| #[trigger] prior(rows@,owner,id,r) implies
                    !(usable_all(starting(r),m) && inputs(extra@,extra.len() as int,m)) by {
                    unique_prior(rows@,owner,id,r,prior_rule);
                }
            } else {
                assert(usable_all(starting(prior_rule),m));
                assert(strings(rule.aliases@)==aliases(strings(starting(prior_rule)),norm(name,m),
                    extra@,extra@.len(),m));
            }
        }
    }
    if ok { Some(rule) } else { None }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct PersonEdit<'a> {
    pub owner: i64,
    pub id: i64,
    pub name: &'a str,
    pub aliases: &'a [&'a str],
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum PersonError<E> {
    Id,
    Name,
    Aliases,
    Driver(E),
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn submitted<T,E,W:FnOnce(T,i64,Vec<Row>,Action,Vec<Rule>)->Result<(),E>>(
        tx:T,x:PersonEdit,before:Vec<Row>,apply:W,m:Mapping,out:Result<(),PersonError<E>>)->bool {
        exists|edit:Option<Rule>| #[trigger] prepared(before@,x.owner,x.id,x.name@,x.aliases@,m,edit)
            && match edit {
                None=>out==Err(PersonError::Aliases),
                Some(rule)=>exists|changes:Vec<Rule>,result:Result<(),E>| changes@==seq![rule] &&
                    #[trigger] apply.ensures((tx,x.owner,before,Action::Update,changes),result) &&
                    out==match result {Err(e)=>Err(PersonError::Driver(e)),Ok(())=>Ok(())},
            }
    }

    #[verifier::prophetic]
    pub open spec fn associated<'a,D,T,E,B:FnOnce(&'a D)->Result<T,E>,
        R:FnOnce(&T,i64)->Result<Vec<Row>,E>,W:FnOnce(T,i64,Vec<Row>,Action,Vec<Rule>)->Result<(),E>>(
        db:&'a D,x:PersonEdit,begin:B,read:R,apply:W,m:Mapping,out:Result<(),PersonError<E>>)->bool {
        if x.id<=0 {out==Err(PersonError::Id)}
        else if !usable(x.name@,m) {out==Err(PersonError::Name)}
        else {
            exists|open:Result<T,E>| #[trigger] begin.ensures((db,),open) &&
                match open {
                    Err(e)=>out==Err(PersonError::Driver(e)),
                    Ok(tx)=>exists|before:Result<Vec<Row>,E>| #[trigger] read.ensures((&tx,x.owner),before)
                        && match before {
                            Err(e)=>out==Err(PersonError::Driver(e)),
                            Ok(rows)=>submitted(tx,x,rows,apply,m,out),
                        }
                }
        }
    }

    // The first association of any name and ID, including a homonym of
    // another person or term. No roster, row count or fixed spelling needed.
    pub proof fn new_person(s:Seq<Row>,x:PersonEdit,m:Mapping,edit:Option<Rule>)
        requires x.owner>=0,x.id>0,usable(x.name@,m),inputs(x.aliases@,x.aliases@.len() as int,m),
            prior(s,x.owner,x.id,None),prepared(s,x.owner,x.id,x.name@,x.aliases@,m,edit)
        ensures edit.is_some(),({
            let r=edit.unwrap();
            &&& r.term@==x.name@ && r.person_id==Some(x.id)
            &&& r.meaning@.len()==0 && r.context.len()==0
            &&& strings(r.aliases@)==aliases(seq![],norm(x.name@,m),x.aliases@,x.aliases@.len(),m)
            &&& accepts(r,m) && resolves(s,x.owner,Action::Update,r,m)
            &&& stored(r,m)==topics::stored(norm(x.name@,m),Some(x.id))
        })
    {
        assert(usable_all(starting(None),m));
        assert(edit.is_some());
        let r=edit.unwrap();
        let old=choose|old:Option<Rule>| #[trigger] prior(s,x.owner,x.id,old) &&
            strings(r.aliases@)==aliases(strings(starting(old)),norm(x.name@,m),x.aliases@,x.aliases@.len(),m)
            && match old {
                None=>r.meaning@.len()==0 && r.context.len()==0,
                Some(v)=>r.meaning@==v.meaning@ && strings(r.context@)==strings(v.context@),
            };
        unique_prior(s,x.owner,x.id,old,None);
        assert(strings(starting(None)) =~= seq![]);
        assert(usable_all(r.context@,m));
    }
}

// The initial read and the single update must use the same transaction.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|c:char| #[trigger] lower.requires((c,)),
    begin.requires((db,)),
    forall|tx:&T,o:i64| #[trigger] read.requires((tx,o)),
    forall|tx:T,o:i64,b:Vec<Row>,a:Action,r:Vec<Rule>| #[trigger] apply.requires((tx,o,b,a,r)),
    ensures forall|m:Mapping| #[trigger] maps(lower,m) ==> associated(db,x,begin,read,apply,m,out)))]
pub fn associate<'a, D, T, E, L, B, R, W>(
    db: &'a D,
    x: PersonEdit<'_>,
    lower: &L,
    begin: B,
    read: R,
    apply: W,
) -> Result<(), PersonError<E>>
where
    L: Fn(char) -> String,
    B: FnOnce(&'a D) -> Result<T, E>,
    R: FnOnce(&T, i64) -> Result<Vec<Row>, E>,
    W: FnOnce(T, i64, Vec<Row>, Action, Vec<Rule>) -> Result<(), E>,
{
    if x.id <= 0 {
        return Err(PersonError::Id);
    }
    let Some(who) = identify(x.id, x.name, lower) else {
        return Err(PersonError::Name);
    };
    let opened = begin(db);
    #[cfg(verus_keep_ghost)]
    proof! {assert(begin.ensures((db,),opened));}
    let tx = match opened {
        Err(e) => return Err(PersonError::Driver(e)),
        Ok(tx) => tx,
    };
    let snapshot = read(&tx, x.owner);
    #[cfg(verus_keep_ghost)]
    proof! {assert(read.ensures((&tx,x.owner),snapshot));}
    let before = match snapshot {
        Err(e) => return Err(PersonError::Driver(e)),
        Ok(rows) => rows,
    };
    let edit = prepare(&before, x.owner, who, x.aliases, lower);
    let out = match edit {
        None => Err(PersonError::Aliases),
        Some(rule) => {
            let changes = vec![rule];
            let result = apply(tx, x.owner, before, Action::Update, changes);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(changes@ =~= seq![rule]);
                assert(apply.ensures((tx,x.owner,before,Action::Update,changes),result));
            }
            match result {
                Ok(()) => Ok(()),
                Err(e) => Err(PersonError::Driver(e)),
            }
        }
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|m:Mapping| #[trigger] maps(lower,m) implies
            associated(db,x,begin,read,apply,m,out) by {
            assert(person_input(who,x.id,x.name@,m));
            assert(prepared(before@,x.owner,x.id,x.name@,x.aliases@,m,edit));
            assert(submitted(tx,x,before,apply,m,out));
        }
    }
    out
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn table_at(t:Seq<(&str,&str)>,s:Seq<(i64,Rule)>,m:Mapping)->bool {
        &&& t.len()==s.len()
        &&& forall|j:int|0<=j<s.len() ==> (#[trigger] t[j]).0@==s[j].1.term@ &&
            t[j].1@==topics::scope(s[j].0,stored(s[j].1,m))
    }
    pub open spec fn word_at(w:Seq<&str>,s:Seq<String>)->bool {
        w.len()==s.len() && forall|j:int|0<=j<s.len() ==> #[trigger] w[j]@==s[j]@
    }
    pub open spec fn decision(s:Seq<(i64,Rule)>,words:Seq<String>,v:Text,why:Text,m:Mapping,
        out:Option<bool>)->bool {
        &&& out.is_some()==ready(s,s.len() as int,m)
        &&& out.is_some() ==> exists|t:Seq<(&str,&str)>,w:Seq<&str>|
            #[trigger] table_at(t,s,m) && #[trigger] word_at(w,words) &&
            out.unwrap()==accepted(t,w,v,why)
    }
    pub proof fn unrelated(s:Seq<(i64,Rule)>,words:Seq<String>,v:Text,why:Text,m:Mapping,
        out:Option<bool>)
        requires decision(s,words,v,why,m,out),ready(s,s.len() as int,m),v=="unrelated"@
        ensures out==Some(words.len()==0 && reason_given(why))
    {
        let (t,w)=choose|t:Seq<(&str,&str)>,w:Seq<&str>|
            #[trigger] table_at(t,s,m) && #[trigger] word_at(w,words) &&
            out.unwrap()==accepted(t,w,v,why);
        reveal_strlit("unrelated");
        reveal_strlit("related");
        reveal_strlit("uncertain");
        assert(w.len()==words.len());
        if w.len()==0 {
            assert(accepted(t,w,v,why)==reason_given(why));
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|c:char| #[trigger] lower.requires((c,)),
    ensures forall|m:Mapping| #[trigger] maps(lower,m) ==>
        decision(s@,words@,verdict@,reason@,m,out)))]
pub fn validate<F: Fn(char) -> String>(
    s: &Rules,
    words: &[String],
    verdict: &str,
    reason: &str,
    lower: &F,
) -> Option<bool> {
    let ids = book::identifiers(s, lower)?;
    let ok = book::review(s, &ids, words, verdict, reason);
    #[cfg(verus_keep_ghost)]
    proof! {
        let (t,w)=choose|t:Seq<(&str,&str)>,w:Seq<&str>|
            #[trigger] cited(t,s@,ids@) && w.len()==words.len() &&
            (forall|j:int|0<=j<words.len() ==> #[trigger] w[j]@==words[j]@) &&
            ok==#[trigger] accepted(t,w,verdict@,reason@);
        assert(word_at(w,words@));
        assert forall|m:Mapping| #[trigger] maps(lower,m) implies
            decision(s@,words@,verdict@,reason@,m,Some(ok)) by {
            assert(named(s@,ids@,m));
            assert forall|j:int|0<=j<s.len() implies (#[trigger] t[j]).0@==s@[j].1.term@ &&
                t[j].1@==topics::scope(s@[j].0,stored(s@[j].1,m)) by {
                assert(ids@[j]@==t[j].1@);
            }
            assert(table_at(t,s@,m));
        }
    }
    Some(ok)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Command {
    List,
    Update,
    Terms(Action, Vec<Rule>),
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn term_args(a:Seq<&str>,rules:Seq<Rule>)->bool {
        &&& rules.len()<a.len()
        &&& forall|i:int|0<=i<rules.len() ==> #[trigger] contents(rules[i])==
            (a[i+1]@,None::<i64>,seq![],seq![],seq![])
    }
    pub open spec fn parses(a:Seq<&str>,v:Option<Command>)->bool {
        if a.len()==0 {v==Some(Command::List)}
        else if a.len()==1 && a[0]@=="update"@ {v==Some(Command::Update)}
        else if a.len()>1 && (a[0]@=="add"@ || a[0]@=="remove"@) {
            match v {
                Some(Command::Terms(op,rules))=>rules.len()+1==a.len() && term_args(a,rules@)
                    && op==if a[0]@=="add"@ {Action::Add} else {Action::Remove},
                _=>false,
            }
        } else {v.is_none()}
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures parses(args@,out)))]
pub fn command(args: &[&str]) -> Option<Command> {
    if args.is_empty() {
        return Some(Command::List);
    }
    if args.len() == 1 {
        return if args[0] == "update" {
            Some(Command::Update)
        } else {
            None
        };
    }
    let op = if args[0] == "add" {
        Action::Add
    } else if args[0] == "remove" {
        Action::Remove
    } else {
        return None;
    };
    let mut rules = Vec::<Rule>::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        args.len()>1,term_args(args@,rules@),
        decreases args.len()-rules.len()))]
    while rules.len() + 1 < args.len() {
        let i = rules.len();
        rules.push(book::plain(args[i + 1], None));
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|j:int|0<=j<rules.len() implies #[trigger] contents(rules@[j])==
                (args@[j+1]@,None::<i64>,seq![],seq![],seq![]) by {
                if j<i {assert(rules@.drop_last()[j]==rules@[j]);}
            }
        }
    }
    Some(Command::Terms(op, rules))
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn configured<T,E,R:FnOnce(&T,i64)->Result<Vec<Row>,E>,
        W:FnOnce(T,i64,Vec<Row>,Action,Vec<Rule>)->Result<(),E>>(
        tx:T,o:i64,op:Action,changes:Vec<Rule>,read:R,apply:W,out:Result<(),E>)->bool {
        exists|answer:Result<Vec<Row>,E>| #[trigger] read.ensures((&tx,o),answer) &&
            match answer {
                Err(e)=>out==Err(e),
                Ok(rows)=>apply.ensures((tx,o,rows,op,changes),out),
            }
    }

    pub proof fn term_command(args:Seq<&str>,cmd:Option<Command>)
        requires args.len()==2,args[0]@=="add"@ || args[0]@=="remove"@,parses(args,cmd)
        ensures match cmd {
            Some(Command::Terms(op,rules))=>rules.len()==1 &&
                op==(if args[0]@=="add"@ {Action::Add} else {Action::Remove}) &&
                contents(rules@[0])==(args[1]@,None,seq![],seq![],seq![]),
            _=>false,
        }
    {
        if let Some(Command::Terms(_,rules))=cmd {assert(contents(rules@[0]).0==args[1]@);}
    }

    pub proof fn term_rule(s:Text,r:Rule,o:i64,m:Mapping,before:Seq<Row>)
        requires usable(s,m),o>=0,contents(r)==(s,None,seq![],seq![],seq![])
        ensures accepts(r,m),resolves(before,o,Action::Add,r,m),(o,stored(r,m),contents(r))==word(o,s,m)
    {
        assert(strings(r.aliases@).len()==r.aliases.len());
        assert(strings(r.context@).len()==r.context.len());
        assert(usable_all(r.aliases@,m) && usable_all(r.context@,m));
    }

    pub proof fn settings_snapshot<T,E,R:FnOnce(&T,i64)->Result<Vec<Row>,E>,
        W:FnOnce(T,i64,Vec<Row>,Action,Vec<Rule>)->Result<(),E>>(
        tx:T,o:i64,op:Action,changes:Vec<Rule>,read:R,apply:W,out:Result<(),E>,
        select:sql::Plan,table:Seq<Row>,m:Mapping)
        requires configured(tx,o,op,changes,read,apply,out),query::statement(select,o),
            forall|answer:Result<Vec<Row>,E>| #[trigger] read.ensures((&tx,o),answer) ==>
                match answer {
                    Ok(rows)=>query::same_rows(query::view(select,table),rows@) && clean_rows(rows@,o,m),
                    _=>false,
                }
        ensures exists|rows:Vec<Row>| read.ensures((&tx,o),Ok(rows)) &&
            query::same_rows(query::view(select,table),rows@) && clean_rows(rows@,o,m) &&
            #[trigger] apply.ensures((tx,o,rows,op,changes),out)
    {}
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    read.requires((&tx,owner)),
    forall|rows:Vec<Row>| #[trigger] apply.requires((tx,owner,rows,action,changes)),
    ensures configured(tx,owner,action,changes,read,apply,out)))]
pub fn configure<T, E, R, W>(
    tx: T,
    owner: i64,
    action: Action,
    changes: Vec<Rule>,
    read: R,
    apply: W,
) -> Result<(), E>
where
    R: FnOnce(&T, i64) -> Result<Vec<Row>, E>,
    W: FnOnce(T, i64, Vec<Row>, Action, Vec<Rule>) -> Result<(), E>,
{
    let snapshot = read(&tx, owner);
    #[cfg(verus_keep_ghost)]
    proof! {assert(read.ensures((&tx,owner),snapshot));}
    let rows = snapshot?;
    let result = apply(tx, owner, rows, action, changes);
    #[cfg(verus_keep_ghost)]
    proof! {assert(apply.ensures((tx,owner,rows,action,changes),result));}
    result
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Fault<E> {
    Target,
    Duplicate,
    Mismatch,
    Driver(E),
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn step(prev:Seq<Row>,next:Seq<Row>,owner:i64,op:Action,
        r:Rule,k:Text,m:Mapping)->bool {
        &&& resolves(prev,owner,op,r,m) && exact_target(prev,owner,op,r,m,k)
        &&& exists|n:usize| #[trigger] exact(prev,next,owner,k,r,op,n)
    }
    pub open spec fn progress(start:Seq<Row>,now:Seq<Row>,owner:i64,op:Action,
        rules:Seq<Rule>,seen:Seq<String>,m:Mapping)->bool
        decreases seen.len()
    {
        if seen.len()==0 {start==now} else {
            let k=seen.last()@;
            let i=seen.len()-1;
            &&& seen.len()<=rules.len() && topics::unused(seen.drop_last(),k)
            &&& exists|prev:Seq<Row>| progress(start,prev,owner,op,rules,seen.drop_last(),m) &&
                #[trigger] step(prev,now,owner,op,rules[i],k,m)
        }
    }
    pub open spec fn stopped<E>(state:Seq<Row>,owner:i64,op:Action,r:Rule,
        keys:Seq<String>,m:Mapping,e:Fault<E>)->bool {
        match e {
            Fault::Target=>!resolves(state,owner,op,r,m),
            _=>resolves(state,owner,op,r,m) && exists|k:Text|
                #[trigger] exact_target(state,owner,op,r,m,k) &&
                (topics::unused(keys,k)==!(e is Duplicate)),
        }
    }
    pub open spec fn finished(start:Seq<Row>,owner:i64,op:Action,rules:Seq<Rule>,m:Mapping,end:Seq<Row>)->bool {
        exists|keys:Seq<String>| keys.len()==rules.len() && #[trigger] progress(start,end,owner,op,rules,keys,m)
    }
    pub open spec fn result_at<E>(start:Seq<Row>,owner:i64,op:Action,rules:Seq<Rule>,m:Mapping,
        result:Result<Vec<Row>,Fault<E>>)->bool {
        match result {
            Ok(rows)=>finished(start,owner,op,rules,m,rows@),
            Err(e)=>exists|keys:Seq<String>,prev:Seq<Row>| keys.len()<rules.len() &&
                #[trigger] progress(start,prev,owner,op,rules,keys,m) &&
                stopped(prev,owner,op,rules[keys.len() as int],keys,m,e),
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==topics::unused(seen@,s@)))]
fn unused(seen: &[String], s: &str) -> bool {
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=seen.len(),
        forall|j:int|0<=j<i ==> #[trigger] seen[j]@!=s@,decreases seen.len()-i))]
    while i < seen.len() {
        if seen[i].as_str() == s {
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Access<F, X, R> {
    pub encode: F,
    pub execute: X,
    pub read: R,
}

#[cfg(verus_keep_ghost)]
verus! {
    // For a single resolvable change, retain the actual write result in
    // addition to the general induction over successful batch prefixes.
    pub open spec fn reported<E>(write:Result<Option<Vec<Row>>,E>)->Result<Vec<Row>,Fault<E>> {
        match write {
            Err(e)=>Err(Fault::Driver(e)),
            Ok(None)=>Err(Fault::Mismatch),
            Ok(Some(rows))=>Ok(rows),
        }
    }

    #[verifier::prophetic]
    pub open spec fn issued<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,before:Seq<Row>,owner:i64,op:Action,r:Rule,m:Mapping,io:Access<F,X,R>,
        result:Result<Vec<Row>,Fault<E>>)->bool {
        exists|edit:Edit,out:Result<Option<Vec<Row>>,E>|
            edit.owner==owner && edit.action==op && *edit.rule==r &&
            #[trigger] exact_target(before,owner,op,r,m,edit.key@) &&
            selected(before,owner,op,r,edit.key@) && #[trigger] reported(out)==result &&
            ((match out {Err(e)=>!(op is Remove) && io.encode.ensures((edit.rule,),Err(e)),_=>false})
            || exists|s:String,p:sql::Plan,n:Result<usize,E>|
                #[trigger] delivered(tx,before,edit,io.encode,io.execute,io.read,out,s,p,n))
    }

    #[verifier::prophetic]
    pub open spec fn single<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,before:Seq<Row>,owner:i64,op:Action,changes:Seq<Rule>,m:Mapping,io:Access<F,X,R>,
        result:Result<Vec<Row>,Fault<E>>)->bool {
        changes.len()==1 && resolves(before,owner,op,changes[0],m) ==>
            issued(tx,before,owner,op,changes[0],m,io,result)
    }

    // A successful prefix is made of actual writes with their own
    // readbacks. Do not equate repeated reads on a changing transaction.
    #[verifier::prophetic]
    pub open spec fn history<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,start:Seq<Row>,o:i64,op:Action,rules:Seq<Rule>,m:Mapping,io:Access<F,X,R>,
        keys:Seq<String>,now:Seq<Row>)->bool
        decreases keys.len()
    {
        if keys.len()==0 {start==now} else {
            let key=keys.last()@;
            let rule=rules[keys.len()-1];
            &&& keys.len()<=rules.len() && topics::unused(keys.drop_last(),key)
            &&& exists|prev:Seq<Row>,rows:Vec<Row>| rows@==now &&
                history(tx,start,o,op,rules,m,io,keys.drop_last(),prev) &&
                step(prev,now,o,op,rule,key,m) &&
                #[trigger] issued(tx,prev,o,op,rule,m,io,Ok(rows))
        }
    }

    proof fn extend_history<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,start:Seq<Row>,o:i64,op:Action,rules:Seq<Rule>,m:Mapping,io:Access<F,X,R>,
        keys:Seq<String>,prev:Seq<Row>,key:String,next:Vec<Row>)
        requires keys.len()<rules.len(),topics::unused(keys,key@),
            history(tx,start,o,op,rules,m,io,keys,prev),
            step(prev,next@,o,op,rules[keys.len() as int],key@,m),
            issued(tx,prev,o,op,rules[keys.len() as int],m,io,Ok(next))
        ensures history(tx,start,o,op,rules,m,io,keys.push(key),next@)
    {
        let k=keys.push(key);
        assert(k.drop_last() =~= keys);
        assert(k.last()==key);
        assert(topics::unused(k.drop_last(),k.last()@));
        let r=rules[k.len()-1];
        assert(issued(tx,prev,o,op,r,m,io,Ok(next)));
        assert(history(tx,start,o,op,rules,m,io,k.drop_last(),prev));
        assert(exists|a:Seq<Row>,b:Vec<Row>| b@==next@ &&
            history(tx,start,o,op,rules,m,io,k.drop_last(),a) &&
            step(a,next@,o,op,r,k.last()@,m) && #[trigger] issued(tx,a,o,op,r,m,io,Ok(b)));
        reveal_with_fuel(history,2);
    }

    #[verifier::prophetic]
    pub open spec fn attempted<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,start:Seq<Row>,o:i64,op:Action,rules:Seq<Rule>,m:Mapping,io:Access<F,X,R>,
        keys:Seq<String>,now:Seq<Row>,out:Result<Vec<Row>,Fault<E>>)->bool {
        &&& history(tx,start,o,op,rules,m,io,keys,now)
        &&& match out {
            Ok(rows)=>keys.len()==rules.len() && rows@==now,
            Err(e)=>keys.len()<rules.len() && stopped(now,o,op,rules[keys.len() as int],keys,m,e)
                && (e is Target || e is Duplicate ||
                    issued(tx,now,o,op,rules[keys.len() as int],m,io,Err(e))),
        }
    }

    #[verifier::prophetic]
    pub open spec fn traced<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,start:Seq<Row>,o:i64,op:Action,rules:Seq<Rule>,m:Mapping,io:Access<F,X,R>,
        out:Result<Vec<Row>,Fault<E>>)->bool {
        exists|keys:Seq<String>,now:Seq<Row>|
            #[trigger] attempted(tx,start,o,op,rules,m,io,keys,now,out)
    }
}

// An accepted snapshot is the only possible input to the next edit.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    forall|r:&Rule| #[trigger] io.encode.requires((r,)),
    forall|t:&T,p:sql::Plan| #[trigger] io.execute.requires((t,p)),
    forall|t:&T,o:i64| #[trigger] io.read.requires((t,o)),
    ensures forall|m:Mapping| #[trigger] maps(lower,m) ==> (
        result_at(before@,owner,action,changes@,m,out) &&
        traced(tx,before@,owner,action,changes@,m,io,out) &&
        single(tx,before@,owner,action,changes@,m,io,out))))]
pub fn batch<T, E, L, F, X, R>(
    tx: &T,
    before: Vec<Row>,
    owner: i64,
    action: Action,
    changes: &[Rule],
    lower: &L,
    io: Access<F, X, R>,
) -> Result<Vec<Row>, Fault<E>>
where
    L: Fn(char) -> String,
    F: FnOnce(&Rule) -> Result<String, E> + Copy,
    X: FnOnce(&T, sql::Plan<'_>) -> Result<usize, E> + Copy,
    R: FnOnce(&T, i64) -> Result<Vec<Row>, E> + Copy,
{
    let mut seen = Vec::<String>::new();
    let mut rows = before;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        seen.len()<=changes.len(),
        seen.len()==0 ==> rows@==before@,
        forall|m:Mapping| #[trigger] maps(lower,m) && seen.len()==1 ==>
            single::<T,E,F,X,R>(tx,before@,owner,action,changes@,m,io,Ok(rows)),
        forall|a:char| #[trigger] lower.requires((a,)),
        forall|r:&Rule| #[trigger] io.encode.requires((r,)),
        forall|t:&T,p:sql::Plan| #[trigger] io.execute.requires((t,p)),
        forall|t:&T,o:i64| #[trigger] io.read.requires((t,o)),
        forall|m:Mapping| #[trigger] maps(lower,m) ==>
            progress(before@,rows@,owner,action,changes@,seen@,m),
        forall|m:Mapping| #[trigger] maps(lower,m) ==>
            history(tx,before@,owner,action,changes@,m,io,seen@,rows@),
        decreases changes.len()-seen.len()))]
    while seen.len() < changes.len() {
        let rule = &changes[seen.len()];
        let Some(term) = book::destination(&rows, owner, action, rule, lower) else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                    attempted(tx,before@,owner,action,changes@,m,io,seen@,rows@,Err(Fault::Target)) by {
                    assert(stopped(rows@,owner,action,*rule,seen@,m,Fault::<E>::Target));
                }
            }
            return Err(Fault::Target);
        };
        if !unused(&seen, &term) {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                    attempted(tx,before@,owner,action,changes@,m,io,seen@,rows@,Err(Fault::Duplicate)) by {
                    assert(exact_target(rows@,owner,action,*rule,m,term@));
                    assert(stopped(rows@,owner,action,*rule,seen@,m,Fault::<E>::Duplicate));
                }
            }
            return Err(Fault::Duplicate);
        }
        let edit = book::Edit {
            owner,
            key: &term,
            rule,
            action,
        };
        let outcome = book::write(tx, &rows, edit, io.encode, io.execute, io.read);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                issued(tx,rows@,owner,action,*rule,m,io,reported(outcome)) by {
                assert(exact_target(rows@,owner,action,*rule,m,edit.key@));
                assert(selected(rows@,owner,action,*rule,edit.key@));
            }
            assert forall|m:Mapping| #[trigger] maps(lower,m) && seen.len()==0 implies
                single(tx,before@,owner,action,changes@,m,io,reported(outcome)) by {
                assert(rows@==before@ && *rule==changes[0]);
                assert(exact_target(before@,owner,action,*rule,m,edit.key@));
                assert(selected(before@,owner,action,*rule,edit.key@));
                assert(issued(tx,before@,owner,action,*rule,m,io,reported(outcome)));
            }
        }
        let next = match outcome {
            Ok(Some(next)) => next,
            Ok(None) => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                        attempted(tx,before@,owner,action,changes@,m,io,seen@,rows@,Err(Fault::Mismatch)) by {
                        assert(exact_target(rows@,owner,action,*rule,m,term@));
                        assert(stopped(rows@,owner,action,*rule,seen@,m,Fault::<E>::Mismatch));
                    }
                }
                return Err(Fault::Mismatch);
            }
            Err(e) => {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                        attempted(tx,before@,owner,action,changes@,m,io,seen@,rows@,Err(Fault::Driver(e))) by {
                        assert(exact_target(rows@,owner,action,*rule,m,term@));
                        assert(stopped(rows@,owner,action,*rule,seen@,m,Fault::Driver(e)));
                    }
                }
                return Err(Fault::Driver(e));
            }
        };
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                progress(before@,next@,owner,action,changes@,seen@.push(term),m) by {
                assert(step(rows@,next@,owner,action,*rule,term@,m));
                assert(seen@.push(term).drop_last() =~= seen@);
                let extended=seen@.push(term);
                assert(extended.last()==term);
                assert(progress(before@,rows@,owner,action,changes@,extended.drop_last(),m));
                assert(exists|prev:Seq<Row>| progress(before@,prev,owner,action,changes@,extended.drop_last(),m) &&
                    #[trigger] step(prev,next@,owner,action,changes@[extended.len()-1],extended.last()@,m));
                reveal_with_fuel(progress,2);
            }
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                history(tx,before@,owner,action,changes@,m,io,seen@.push(term),next@) by {
                assert(step(rows@,next@,owner,action,*rule,term@,m));
                assert(issued(tx,rows@,owner,action,*rule,m,io,Ok(next)));
                extend_history(tx,before@,owner,action,changes@,m,io,seen@,rows@,term,next);
            }
        }
        seen.push(term);
        rows = next;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|m:Mapping| #[trigger] maps(lower,m) implies
            result_at::<E>(before@,owner,action,changes@,m,Ok(rows)) &&
            traced(tx,before@,owner,action,changes@,m,io,Ok(rows)) by {
            assert(seen@.len()==changes@.len());
            assert(progress(before@,rows@,owner,action,changes@,seen@,m));
            assert(exists|keys:Seq<String>| keys.len()==changes@.len() &&
                #[trigger] progress(before@,rows@,owner,action,changes@,keys,m));
            assert(finished(before@,owner,action,changes@,m,rows@));
            assert(attempted(tx,before@,owner,action,changes@,m,io,seen@,rows@,Ok(rows)));
            assert(result_at::<E>(before@,owner,action,changes@,m,Ok(rows)));
        }
    }
    Ok(rows)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Edits<'a> {
    pub owner: i64,
    pub action: Action,
    pub changes: &'a [Rule],
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn closed<T,E,O,P:FnOnce(i64,&[Row])->Result<O,E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,owner:i64,change:Result<Vec<Row>,Fault<E>>,project:P,commit:C,out:Result<O,Fault<E>>)->bool {
        match change {
            Err(e)=>out==Err(e),
            Ok(rows)=>exists|view:&[Row],prepared:Result<O,E>| view@==rows@ &&
                #[trigger] project.ensures((owner,view),prepared)
                && match prepared {
                    Err(e)=>out==Err(Fault::Driver(e)),
                    Ok(value)=>exists|end:Result<(),E>| #[trigger] commit.ensures((tx,),end)
                        && match end {
                            Err(e)=>out==Err(Fault::Driver(e)),
                            Ok(())=>out==Ok(value),
                        }
                }
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn prepared_commit<T,E,O,P:FnOnce(i64,&[Row])->Result<O,E>>(
        tx:T,o:i64,change:Result<Vec<Row>,Fault<E>>,project:P,pending:Result<(T,O),Fault<E>>)->bool {
        match change {
            Err(e)=>pending==Err(e),
            Ok(rows)=>exists|s:&[Row],v:Result<O,E>| s@==rows@ &&
                #[trigger] project.ensures((o,s),v) &&
                pending==match v {Ok(value)=>Ok((tx,value)),Err(e)=>Err(Fault::Driver(e))},
        }
    }
}

// Only the successful result can pass ownership to the commit callback.
// On error the uncommitted transaction is dropped here.
#[cfg_attr(verus_keep_ghost,verus_spec(pending=>requires
    forall|s:&[Row]| #[trigger] project.requires((owner,s)),
    ensures prepared_commit(tx,owner,change,project,pending)))]
fn prepare_commit<T, E, O, P>(
    tx: T,
    owner: i64,
    change: Result<Vec<Row>, Fault<E>>,
    project: P,
) -> Result<(T, O), Fault<E>>
where
    P: FnOnce(i64, &[Row]) -> Result<O, E>,
{
    let rows = change?;
    let view = rows.as_slice();
    let prepared = project(owner, view);
    #[cfg(verus_keep_ghost)]
    proof! {assert(project.ensures((owner,view),prepared));}
    match prepared {
        Err(err) => Err(Fault::Driver(err)),
        Ok(value) => Ok((tx, value)),
    }
}

// Expose the prepared display value only after commit succeeds.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    forall|r:&Rule| #[trigger] io.encode.requires((r,)),
    forall|t:&T,p:sql::Plan| #[trigger] io.execute.requires((t,p)),
    forall|t:&T,o:i64| #[trigger] io.read.requires((t,o)),
    forall|o:i64,s:&[Row]| #[trigger] project.requires((o,s)),
    commit.requires((tx,)),
    ensures exists|change:Result<Vec<Row>,Fault<E>>|
        #[trigger] closed(tx,edits.owner,change,project,commit,out) &&
        (exists|pending:Result<(T,O),Fault<E>>|
            #[trigger] prepared_commit(tx,edits.owner,change,project,pending) &&
            match pending {Err(e)=>out==Err(e),Ok((t,_))=>t==tx}) &&
        (forall|m:Mapping| #[trigger] maps(lower,m) ==> (
            result_at(before@,edits.owner,edits.action,edits.changes@,m,change) &&
            traced(&tx,before@,edits.owner,edits.action,edits.changes@,m,io,change) &&
            single(&tx,before@,edits.owner,edits.action,edits.changes@,m,io,change)))))]
pub fn save<T, E, O, L, F, X, R, P, C>(
    tx: T,
    before: Vec<Row>,
    edits: Edits<'_>,
    lower: &L,
    io: Access<F, X, R>,
    project: P,
    commit: C,
) -> Result<O, Fault<E>>
where
    L: Fn(char) -> String,
    F: FnOnce(&Rule) -> Result<String, E> + Copy,
    X: FnOnce(&T, sql::Plan<'_>) -> Result<usize, E> + Copy,
    R: FnOnce(&T, i64) -> Result<Vec<Row>, E> + Copy,
    P: FnOnce(i64, &[Row]) -> Result<O, E>,
    C: FnOnce(T) -> Result<(), E>,
{
    let change = batch(
        &tx,
        before,
        edits.owner,
        edits.action,
        edits.changes,
        lower,
        io,
    );
    let pending = prepare_commit(tx, edits.owner, change, project);
    #[cfg(verus_keep_ghost)]
    proof! {
        if let Err(e)=&pending {
            assert(closed(tx,edits.owner,change,project,commit,Err(*e)));
        }
    }
    let (approved, value) = pending?;
    let end = commit(approved);
    #[cfg(verus_keep_ghost)]
    proof! {assert(commit.ensures((tx,),end));}
    let out = match end {
        Ok(()) => Ok(value),
        Err(err) => Err(Fault::Driver(err)),
    };
    #[cfg(verus_keep_ghost)]
    proof! {assert(closed(tx,edits.owner,change,project,commit,out));}
    out
}

#[cfg(verus_keep_ghost)]
verus! {
    proof fn partition_size(s:Seq<Row>,n:nat,o:i64,k:Text)
        requires n<=s.len()
        ensures partition(s,n,o,k).0.len()+partition(s,n,o,k).1.len()==n
        decreases n
    {
        if n==0 {return;}
        partition_size(s,(n-1) as nat,o,k);
        reveal_with_fuel(partition,2);
    }

    pub open spec fn first_image(x:PersonEdit,m:Mapping)->Saved {
        let term=norm(x.name@,m);
        (x.owner,topics::stored(term,Some(x.id)),
            (x.name@,Some(x.id),seq![],aliases(seq![],term,x.aliases@,x.aliases@.len(),m),seq![]))
    }
    pub open spec fn admissible(x:PersonEdit,m:Mapping)->bool {
        x.owner>=0 && x.id>0 && usable(x.name@,m) && inputs(x.aliases@,x.aliases@.len() as int,m)
    }

    // A class of inputs whose admissibility follows from their characters.
    // These facts specialize the general edit proof; they do not constrain
    // the names, lengths, or allowed scripts of any production command.
    pub open spec fn separate_names(a:Seq<&str>,name:Text)->bool {
        forall|i:int|0<=i<a.len() ==> han((#[trigger] a[i])@) && a[i]@!=name &&
            forall|j:int|0<=j<i ==> (#[trigger] a[j])@!=a[i]@
    }

    proof fn all_aliases(a:Seq<&str>,name:Text,n:nat,m:Mapping)
        requires n<=a.len(),separate_names(a,name)
        ensures aliases(seq![],name,a,n,m)==a.take(n as int).map_values(|v:&str|v@)
        decreases n
    {
        if n==0 {assert(a.take(0).map_values(|v:&str|v@) =~= seq![]);return;}
        all_aliases(a,name,(n-1) as nat,m);
        let prefix=aliases(seq![],name,a,(n-1) as nat,m);
        let raw=a[n-1]@;
        han_label(raw,m);
        assert(prefix.len()==n-1);
        assert forall|i:int|0<=i<prefix.len() implies #[trigger] norm(prefix[i],m)!=raw by {
            assert(prefix[i]==a[i]@);
            han_label(a[i]@,m);
            assert(a[i]@!=a[n-1]@);
        }
        assert(fresh(prefix,raw,m));
        assert(prefix.push(raw) =~= a.take(n as int).map_values(|v:&str|v@));
    }

    pub proof fn han_input(x:PersonEdit,m:Mapping)
        requires x.owner>=0,x.id>0,han(x.name@),separate_names(x.aliases@,x.name@)
        ensures admissible(x,m),first_image(x,m)==(x.owner,topics::stored(x.name@,Some(x.id)),
            (x.name@,Some(x.id),seq![],x.aliases@.map_values(|s:&str|s@),seq![]))
    {
        han_label(x.name@,m);
        let a=x.aliases@;
        assert forall|i:int|0<=i<a.len() implies #[trigger] usable(a[i]@,m) by {
            han_label(a[i]@,m);
        }
        all_aliases(a,x.name@,a.len(),m);
        assert(a.take(a.len() as int) =~= a);
    }

    pub open spec fn pair(a:PersonEdit,b:PersonEdit,m:Mapping)->Set<Saved> {
        Set::empty().insert(first_image(a,m)).insert(first_image(b,m))
    }
    pub open spec fn word(o:i64,s:Text,m:Mapping)->Saved {
        (o,norm(s,m),(s,None,seq![],seq![],seq![]))
    }

    // Only the IDs and scope matter for the person keys. The two
    // spellings and alias arrays can be arbitrary valid inputs.
    pub proof fn separate_keys(a:PersonEdit,b:PersonEdit,m:Mapping,s:Text)
        requires admissible(a,m),admissible(b,m),a.owner==b.owner,a.owner>0,a.id!=b.id,usable(s,m)
        ensures query::unused_key(Set::empty(),a.owner,first_image(a,m).1),
            query::unused_key(Set::empty().insert(first_image(a,m)),b.owner,first_image(b,m).1),
            query::unused_key(pair(a,b,m),0,norm(s,m)),
            query::unused_key(pair(a,b,m).insert(word(0,s,m)),a.owner,norm(s,m))
    {
        person_key(norm(a.name@,m),a.id,norm(b.name@,m),b.id);
        person_key(norm(b.name@,m),b.id,norm(a.name@,m),a.id);
    }

    pub proof fn following_person(a:PersonEdit,b:PersonEdit,m:Mapping,table:Seq<Row>,p:sql::Plan)
        requires admissible(a,m),admissible(b,m),a.owner==b.owner,a.owner>0,a.id!=b.id,
            query::tracks(table,Set::empty().insert(first_image(a,m)),1),
            query::statement(p,b.owner)
        ensures query::view(p,table)==table,prior(query::view(p,table),b.owner,b.id,None),
            image(table[0])==first_image(a,m)
    {
        assert(Set::empty().insert(first_image(a,m)).contains(image(table[0])));
        assert forall|i:int|0<=i<table.len() implies
            (#[trigger] table[i]).owner==0 || table[i].owner==b.owner by {assert(i==0);}
        query::all_visible(p,b.owner,table);
        assert forall|i:int|0<=i<table.len() implies
            !#[trigger] person_match(table[i],b.owner,b.id) by {assert(i==0);}
    }

    pub open spec fn combined(a:PersonEdit,b:PersonEdit,s:Text,m:Mapping)->Set<Saved> {
        pair(a,b,m).insert(word(0,s,m)).insert(word(a.owner,s,m))
    }

    // Compose the SQL effects without fixing a name, either alias list,
    // either ID, or any insertion position. The global edit has an empty
    // visible input but must preserve both hidden member records.
    pub proof fn successive_inserts(a:PersonEdit,b:PersonEdit,s:Text,m:Mapping,
        first:Seq<Row>,second:Seq<Row>,global:Seq<Row>,local:Seq<Row>,
        own:sql::Plan,all:sql::Plan,rows:Seq<Row>,rules:Seq<(i64,Rule)>)
        requires admissible(a,m),admissible(b,m),a.owner==b.owner,a.owner>0,a.id!=b.id,usable(s,m),
            query::placed(seq![],first,first_image(a,m)),
            query::placed(first,second,first_image(b,m)),
            query::placed(second,global,word(0,s,m)),
            query::placed(global,local,word(a.owner,s,m)),
            query::statement(own,a.owner),query::statement(all,0),
            query::same_rows(query::view(own,local),rows),from_rows(rows,rules)
        ensures query::view(all,second).len()==0,
            query::view(own,global)==global && global.len()==3,
            query::tracks(local,combined(a,b,s,m),4),
            query::tracks(rows,combined(a,b,s,m),4),rules.len()==4,
            forall|v:Saved| #[trigger] combined(a,b,s,m).contains(v) ==>
                exists|i:int| #[trigger] query::at_key(rows,v,i) &&
                    rules[i].0==v.0 && contents(rules[i].1)==v.2
    {
        separate_keys(a,b,m,s);
        let empty=Set::<Saved>::empty();
        query::start();
        query::next_table(seq![],first,empty,0,first_image(a,m));
        following_person(a,b,m,first,own);
        query::next_table(first,second,empty.insert(first_image(a,m)),1,first_image(b,m));
        assert forall|i:int|0<=i<second.len() implies (#[trigger] second[i]).owner!=0 by {
            assert(pair(a,b,m).contains(image(second[i])));
        }
        query::hidden(all,second);
        query::next_table(second,global,pair(a,b,m),2,word(0,s,m));
        let prior=pair(a,b,m).insert(word(0,s,m));
        assert forall|i:int|0<=i<global.len() implies
            (#[trigger] global[i]).owner==0 || global[i].owner==a.owner by {
            assert(prior.contains(image(global[i])));
        }
        query::all_visible(own,a.owner,global);
        query::next_table(global,local,prior,3,word(a.owner,s,m));
        let items=combined(a,b,s,m);
        assert forall|v:Saved| #[trigger] items.contains(v) implies v.0==0 || v.0==a.owner by {}
        query::member_read(own,a.owner,local,items,4,rows);
        assert forall|v:Saved| #[trigger] items.contains(v) implies
            exists|i:int| #[trigger] query::at_key(rows,v,i) &&
                rules[i].0==v.0 && contents(rules[i].1)==v.2 by {
            let i=choose|i:int| #[trigger] query::at_key(rows,v,i);
            assert(rules[i]==(rows[i].owner,rows[i].rule));
        }
    }

    // Follow the actual fresh transaction and the cursor obtained for
    // the initial SELECT. The empty vector is a conclusion of exhaustion.
    pub proof fn first_association<'a,D,T,E,B:FnOnce(&'a D)->Result<T,E>,
        R:FnOnce(&T,i64)->Result<Vec<Row>,E>,W:FnOnce(T,i64,Vec<Row>,Action,Vec<Rule>)->Result<(),E>,
        Q:FnOnce(&T,sql::Plan<'static>,i64)->Result<Vec<Row>,E>,
        C,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        db:&'a D,x:PersonEdit,begin:B,read:R,apply:W,m:Mapping,out:Result<(),PersonError<E>>,
        tx:T,run:Q,first:C,next:N)
        requires admissible(x,m),associated(db,x,begin,read,apply,m,out),
            forall|opened:Result<T,E>| #[trigger] begin.ensures((db,),opened) ==> opened==Ok(tx),
            forall|answer:Result<Vec<Row>,E>| #[trigger] read.ensures((&tx,x.owner),answer)
                ==> query::requested(&tx,x.owner,run,answer),
            query::started(&tx,x.owner,run,first,next),
            forall|r:Result<Option<(C,Row)>,E>| #[trigger] next.ensures((first,x.owner),r) ==> r==Ok(None)
        ensures begin.ensures((db,),Ok(tx)),
            exists|before:Vec<Row>,changes:Vec<Rule>,result:Result<(),E>|
                before@==seq![] && read.ensures((&tx,x.owner),Ok(before)) && changes.len()==1 &&
                prepared(seq![],x.owner,x.id,x.name@,x.aliases@,m,Some(changes@[0])) &&
                #[trigger] apply.ensures((tx,x.owner,before,Action::Update,changes),result) &&
                out==match result {Err(e)=>Err(PersonError::Driver(e)),Ok(())=>Ok(())}
    {
        assert forall|a:Result<Vec<Row>,E>| #[trigger] read.ensures((&tx,x.owner),a)
            implies match a {Ok(rows)=>rows@==seq![],Err(_)=>false} by {
            query::on_cursor(&tx,x.owner,run,first,next,a);
            query::empty(first,x.owner,next,a);
        }
        assert(prior(seq![],x.owner,x.id,None));
        assert forall|edit:Option<Rule>| #[trigger] prepared(seq![],x.owner,x.id,x.name@,x.aliases@,m,edit)
            implies edit.is_some() by {new_person(seq![],x,m,edit);}
    }

    // A new ID uses only its own aliases, even when other people or
    // ordinary terms have the very same visible name.
    pub proof fn another_association<'a,D,T,E,B:FnOnce(&'a D)->Result<T,E>,
        R:FnOnce(&T,i64)->Result<Vec<Row>,E>,W:FnOnce(T,i64,Vec<Row>,Action,Vec<Rule>)->Result<(),E>>(
        db:&'a D,x:PersonEdit,begin:B,read:R,apply:W,m:Mapping,out:Result<(),PersonError<E>>,
        tx:T,prior_rows:Seq<Row>)
        requires admissible(x,m),associated(db,x,begin,read,apply,m,out),
            prior(prior_rows,x.owner,x.id,None),
            forall|opened:Result<T,E>| #[trigger] begin.ensures((db,),opened) ==> opened==Ok(tx),
            forall|answer:Result<Vec<Row>,E>| #[trigger] read.ensures((&tx,x.owner),answer)
                ==> match answer {
                    Ok(rows)=>query::same_rows(prior_rows,rows@) && clean_rows(rows@,x.owner,m),
                    Err(_)=>false,
                }
        ensures begin.ensures((db,),Ok(tx)),
            exists|before:Vec<Row>,changes:Vec<Rule>,result:Result<(),E>|
                read.ensures((&tx,x.owner),Ok(before)) && query::same_rows(prior_rows,before@) &&
                changes.len()==1 && resolves(before@,x.owner,Action::Update,changes@[0],m) &&
                (x.owner,stored(changes@[0],m),contents(changes@[0]))==first_image(x,m) &&
                #[trigger] apply.ensures((tx,x.owner,before,Action::Update,changes),result) &&
                out==match result {Err(e)=>Err(PersonError::Driver(e)),Ok(())=>Ok(())}
    {
        let before=choose|before:Vec<Row>| #[trigger] read.ensures((&tx,x.owner),Ok(before)) &&
            submitted(tx,x,before,apply,m,out);
        assert forall|i:int|0<=i<before.len() implies
            !#[trigger] person_match(before@[i],x.owner,x.id) by {
            assert(image(prior_rows[i])==image(before@[i]));
            assert(!person_match(prior_rows[i],x.owner,x.id));
        }
        assert(prior(before@,x.owner,x.id,None));
        assert forall|edit:Option<Rule>| #[trigger] prepared(before@,x.owner,x.id,x.name@,x.aliases@,m,edit)
            implies edit.is_some() && resolves(before@,x.owner,Action::Update,edit.unwrap(),m) &&
                (x.owner,stored(edit.unwrap(),m),contents(edit.unwrap()))==first_image(x,m) by {
            new_person(before@,x,m,edit);
            let r=edit.unwrap();
            assert(strings(r.context@) =~= seq![]);
            assert(r.meaning@ =~= seq![]);
        }
    }

    // For the resolved one-rule case recover the very call made by
    // batch. Deletes bind two parameters and need no serialization.
    pub proof fn one_statement<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,before:Seq<Row>,o:i64,op:Action,r:Rule,m:Mapping,io:Access<F,X,R>,
        result:Result<Vec<Row>,Fault<E>>)
        requires resolves(before,o,op,r,m),single(tx,before,o,op,seq![r],m,io,result),
            op is Remove || forall|err:E| !#[trigger] io.encode.ensures((&r,),Err(err))
        ensures exists|e:Edit,out:Result<Option<Vec<Row>>,E>,body:String,p:sql::Plan,n:Result<usize,E>|
            #[trigger] delivered(tx,before,e,io.encode,io.execute,io.read,out,body,p,n) &&
            reported(out)==result && e.owner==o && e.action==op && *e.rule==r &&
            exact_target(before,o,op,r,m,e.key@) && arguments(e,body@,p) &&
            p.args@[0]==sql::Value::Int(o) && p.args@[1]==sql::Value::Text(e.key) &&
            (op is Remove || key_columns(p) && io.encode.ensures((&r,),Ok(body))) &&
            io.execute.ensures((tx,p),n)
    {
        assert(issued(tx,before,o,op,r,m,io,result));
        let (e,out)=choose|e:Edit,out:Result<Option<Vec<Row>>,E>|
            e.owner==o && e.action==op && *e.rule==r &&
            #[trigger] exact_target(before,o,op,r,m,e.key@) &&
            selected(before,o,op,r,e.key@) && #[trigger] reported(out)==result &&
            ((match out {Err(err)=>!(op is Remove) && io.encode.ensures((e.rule,),Err(err)),_=>false})
            || exists|s:String,p:sql::Plan,n:Result<usize,E>|
                #[trigger] delivered(tx,before,e,io.encode,io.execute,io.read,out,s,p,n));
        assert(e.rule==&r);
        let (s,p,n)=choose|s:String,p:sql::Plan,n:Result<usize,E>|
            #[trigger] delivered(tx,before,e,io.encode,io.execute,io.read,out,s,p,n);
        if !(op is Remove) {assert(key_columns(p));assert(io.encode.ensures((&r,),Ok(s)));}
    }

    // A newly decoded Vec need not be identical to the Vec used to
    // specify the SQL result. Equality of each field in order suffices.
    pub proof fn confirmed_change<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,before:Seq<Row>,e:Edit,io:Access<F,X,R>,write:Result<Option<Vec<Row>>,E>,
        body:String,p:sql::Plan,expected:Seq<Row>,m:Mapping)
        requires delivered(tx,before,e,io.encode,io.execute,io.read,write,body,p,Ok(1)),
            exact(before,expected,e.owner,e.key@,*e.rule,e.action,1),
            forall|answer:Result<Vec<Row>,E>| #[trigger] io.read.ensures((tx,e.owner),answer) ==>
                match answer {
                    Ok(rows)=>query::same_rows(expected,rows@) && clean_rows(rows@,e.owner,m),
                    _=>false,
                }
        ensures match reported(write) {
            Ok(rows)=>query::same_rows(expected,rows@) && clean_rows(rows@,e.owner,m) &&
                io.read.ensures((tx,e.owner),Ok(rows)) &&
                exact(before,rows@,e.owner,e.key@,*e.rule,e.action,1),
            _=>false,
        }
    {
        assert forall|rows:Vec<Row>| #[trigger] io.read.ensures((tx,e.owner),Ok(rows)) implies
            exact(before,rows@,e.owner,e.key@,*e.rule,e.action,1) by {
            query::same_partition(expected,rows@,expected.len(),e.owner,e.key@);
        }
    }

    // A complete insertion in a nonempty ledger. The actual statement
    // binds the fresh row. A second SELECT can allocate fresh Rust
    // values for every preexisting row, in the same SQL order.
    pub proof fn inserted_result<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>,
        U,I:FnOnce(&U,&str)->Result<i64,E>,S:Fn(&U,&str)->Result<String,E>,
        D:FnOnce(String)->Result<Rule,E>>(
        tx:&T,before:Seq<Row>,e:Edit,io:Access<F,X,R>,write:Result<Option<Vec<Row>>,E>,
        body:String,p:sql::Plan,select:sql::Plan,m:Mapping,
        row:&U,integer:I,text:S,decode:D,entry:Result<Option<Row>,E>,
        left:Seq<Row>,right:Seq<Row>,items:Set<Saved>,n:nat)
        requires e.owner>=0,!(e.action is Remove),accepts(*e.rule,m),e.key@==stored(*e.rule,m),
            delivered(tx,before,e,io.encode,io.execute,io.read,write,body,p,Ok(1)),
            columns(row,p,integer,text),codec(io.encode,decode,e.rule,body),
            fetched(row,e.owner,integer,text,decode,m,entry),
            query::tracks(left+right,items,n),query::unused_key(items,e.owner,e.key@),
            query::statement(select,e.owner),query::same_rows(query::view(select,left+right),before),
            forall|a:Result<Vec<Row>,E>| #[trigger] io.read.ensures((tx,e.owner),a) ==>
                match (entry,a) {
                    (Ok(Some(r)),Ok(rows))=>query::same_rows(query::view(select,left+seq![r]+right),rows@)
                        && clean_rows(rows@,e.owner,m),
                    _=>false,
                }
        ensures match (entry,reported(write)) {
            (Ok(Some(r)),Ok(rows))=>{
                let updated=left+seq![r]+right;
                let value=(e.owner,e.key@,contents(*e.rule));
                &&& image(r)==value && query::tracks(updated,items.insert(value),n+1)
                &&& query::placed(left+right,updated,value)
                &&& rows.len()==before.len()+1 && query::same_rows(query::view(select,updated),rows@)
                &&& clean_rows(rows@,e.owner,m) && io.read.ensures((tx,e.owner),Ok(rows))
                &&& exact(before,rows@,e.owner,e.key@,*e.rule,e.action,1)
            },
            _=>false,
        }
    {
        from_insert(row,integer,text,io.encode,decode,body,p,e,m,entry);
        if let Ok(Some(r))=entry {
            query::insert_record(select,p,e,body@,left,r,right,before,items,n);
            let expected=query::view(select,left+seq![r]+right);
            confirmed_change(tx,before,e,io,write,body,p,expected,m);
        }
    }

    // Start from the production batch result. Given successful Rule
    // serialization, the first association must reach the SQL boundary,
    // even if execution, the affected count or the readback then fails.
    pub proof fn initial_write<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,x:PersonEdit,m:Mapping,r:Rule,io:Access<F,X,R>,result:Result<Vec<Row>,Fault<E>>)
        requires admissible(x,m),prepared(seq![],x.owner,x.id,x.name@,x.aliases@,m,Some(r)),
            single(tx,seq![],x.owner,Action::Update,seq![r],m,io,result),
            forall|err:E| !#[trigger] io.encode.ensures((&r,),Err(err))
        ensures exists|e:Edit,out:Result<Option<Vec<Row>>,E>,body:String,p:sql::Plan,n:Result<usize,E>|
            #[trigger] delivered(tx,seq![],e,io.encode,io.execute,io.read,out,body,p,n) &&
            reported(out)==result && e.owner==x.owner && e.action==Action::Update && *e.rule==r &&
            e.key@==stored(r,m) && key_columns(p) &&
            p.args@[0]==sql::Value::Int(x.owner) &&
            p.args@[1]==sql::Value::Text(e.key) && arguments(e,body@,p) &&
            io.encode.ensures((&r,),Ok(body)) && io.execute.ensures((tx,p),n)
    {
        assert(prior(seq![],x.owner,x.id,None));
        new_person(seq![],x,m,Some(r));
        assert(issued(tx,seq![],x.owner,Action::Update,r,m,io,result));
        let (e,out)=choose|e:Edit,out:Result<Option<Vec<Row>>,E>|
            e.owner==x.owner && e.action==Action::Update && *e.rule==r &&
            #[trigger] exact_target(seq![],x.owner,Action::Update,r,m,e.key@) &&
            selected(seq![],x.owner,Action::Update,r,e.key@) && #[trigger] reported(out)==result &&
            ((match out {Err(err)=>io.encode.ensures((e.rule,),Err(err)),_=>false})
            || exists|s:String,p:sql::Plan,n:Result<usize,E>|
                #[trigger] delivered(tx,seq![],e,io.encode,io.execute,io.read,out,s,p,n));
        assert(e.rule==&r);
        let (s,p,n)=choose|s:String,p:sql::Plan,n:Result<usize,E>|
            #[trigger] delivered(tx,seq![],e,io.encode,io.execute,io.read,out,s,p,n);
        assert(key_columns(p));
        assert(io.encode.ensures((&r,),Ok(s)));
    }

    // Two successive cursor states for the first insertion: one observation
    // of the row followed by normal exhaustion. A failed getter is propagated
    // by the adapter and cannot stand in for exhaustion.
    #[verifier::prophetic]
    pub open spec fn first_cursor<C,E,N:Fn(C,i64)->Result<Option<(C,Row)>,E>>(
        first:C,last:C,member:i64,next:N,entry:Result<Option<Row>,E>)->bool {
        &&& forall|r:Result<Option<(C,Row)>,E>| #[trigger] next.ensures((first,member),r) ==>
            match entry { Ok(Some(x))=>r==Ok(Some((last,x))), Err(e)=>r==Err(e), Ok(None)=>r.is_err() }
        &&& forall|r:Result<Option<(C,Row)>,E>| #[trigger] next.ensures((last,member),r) ==> r==Ok(None)
    }

    pub proof fn first_result<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>,
        U,I:FnOnce(&U,&str)->Result<i64,E>,S:Fn(&U,&str)->Result<String,E>,
        D:FnOnce(String)->Result<Rule,E>,C,N:Fn(C,i64)->Result<Option<(C,Row)>,E>,
        Q:FnOnce(&T,sql::Plan<'static>,i64)->Result<Vec<Row>,E>>(
        tx:&T,x:PersonEdit,m:Mapping,e:Edit,io:Access<F,X,R>,body:String,plan:sql::Plan,
        write:Result<Option<Vec<Row>>,E>,row:&U,integer:I,text:S,decode:D,
        entry:Result<Option<Row>,E>,run:Q,first:C,last:C,next:N)
        requires admissible(x,m),prepared(seq![],x.owner,x.id,x.name@,x.aliases@,m,Some(*e.rule)),
            e.owner==x.owner,e.action==Action::Update,e.key@==stored(*e.rule,m),
            delivered(tx,seq![],e,io.encode,io.execute,io.read,write,body,plan,Ok(1)),
            columns(row,plan,integer,text),codec(io.encode,decode,e.rule,body),
            fetched(row,e.owner,integer,text,decode,m,entry),
            first_cursor(first,last,e.owner,next,entry),
            query::started(tx,e.owner,run,first,next),
            forall|answer:Result<Vec<Row>,E>| #[trigger] io.read.ensures((tx,e.owner),answer)
                ==> query::requested(tx,e.owner,run,answer)
        ensures match reported(write) {
            Ok(rows)=>rows.len()==1 && image(rows@[0])==first_image(x,m) &&
                loaded(e.owner,rows@[0],m) && io.read.ensures((tx,e.owner),Ok(rows)),
            _=>false,
        }
    {
        assert(prior(seq![],x.owner,x.id,None));
        new_person(seq![],x,m,Some(*e.rule));
        empty_result(tx,m,e,io,body,plan,write,row,integer,text,decode,entry,run,first,last,next);
        if let Ok(Some(a))=entry {first_readback(x,m,*e.rule,seq![a],1);}
    }

    // Both a person's initial upsert and a plain word's initial insert
    // read one row and then exhaust the cursor. Derive the row from the
    // actual three bound values, without a preselected readback result.
    pub proof fn empty_result<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>,
        U,I:FnOnce(&U,&str)->Result<i64,E>,S:Fn(&U,&str)->Result<String,E>,
        D:FnOnce(String)->Result<Rule,E>,C,N:Fn(C,i64)->Result<Option<(C,Row)>,E>,
        Q:FnOnce(&T,sql::Plan<'static>,i64)->Result<Vec<Row>,E>>(
        tx:&T,m:Mapping,e:Edit,io:Access<F,X,R>,body:String,plan:sql::Plan,
        write:Result<Option<Vec<Row>>,E>,row:&U,integer:I,text:S,decode:D,
        entry:Result<Option<Row>,E>,run:Q,first:C,last:C,next:N)
        requires e.owner>=0,!(e.action is Remove),accepts(*e.rule,m),e.key@==stored(*e.rule,m),
            delivered(tx,seq![],e,io.encode,io.execute,io.read,write,body,plan,Ok(1)),
            columns(row,plan,integer,text),codec(io.encode,decode,e.rule,body),
            fetched(row,e.owner,integer,text,decode,m,entry),
            first_cursor(first,last,e.owner,next,entry),
            query::started(tx,e.owner,run,first,next),
            forall|answer:Result<Vec<Row>,E>| #[trigger] io.read.ensures((tx,e.owner),answer)
                ==> query::requested(tx,e.owner,run,answer)
        ensures match reported(write) {
            Ok(rows)=>rows.len()==1 && image(rows@[0])==(e.owner,e.key@,contents(*e.rule)) &&
                loaded(e.owner,rows@[0],m) && io.read.ensures((tx,e.owner),Ok(rows)) &&
                entry==Ok(Some(rows@[0])) && exact(seq![],rows@,e.owner,e.key@,*e.rule,e.action,1),
            _=>false,
        }
    {
        let observed=choose|a:Result<Vec<Row>,E>| #[trigger] io.read.ensures((tx,e.owner),a);
        let select=choose|p:sql::Plan<'static>| query::statement(p,e.owner) &&
            #[trigger] run.ensures((tx,p,e.owner),observed);
        let empty=Seq::<Row>::empty();
        assert(query::view(select,empty+empty) =~= empty);
        inserted_view(row,integer,text,io.encode,decode,body,plan,e,m,entry,select,empty,empty);
        from_insert(row,integer,text,io.encode,decode,body,plan,e,m,entry);
        if let Ok(Some(a))=entry {
            assert(empty+seq![a]+empty =~= seq![a]);
            assert(query::view(select,seq![a]) =~= seq![a]);
            assert(exact(empty,seq![a],e.owner,e.key@,*e.rule,e.action,1));
            let states=seq![first,last];
            assert forall|i:int,b:Result<Option<(C,Row)>,E>| 0<=i<states.len() &&
                #[trigger] next.ensures((states[i],e.owner),b) implies b==if i<1 {
                    Ok(Some((states[i+1],seq![a][i])))
                } else {Ok(None)} by {
                if i==0 {assert(next.ensures((first,e.owner),b));}
                else {assert(next.ensures((last,e.owner),b));}
            }
            assert(query::reports(states,e.owner,next,seq![a],None));
            assert forall|answer:Result<Vec<Row>,E>| #[trigger] io.read.ensures((tx,e.owner),answer)
                implies match answer {Ok(v)=>v@==seq![a],_=>false} by {
                query::on_cursor(tx,e.owner,run,first,next,answer);
                query::complete(states,e.owner,next,seq![a],None,answer);
            }
        }
    }

    // Characterize both acceptance and rejection for arbitrary observed
    // contents and counts. No step presumes that SQLite returned our row.
    pub proof fn first_readback(x:PersonEdit,m:Mapping,r:Rule,after:Seq<Row>,n:usize)
        requires admissible(x,m),prepared(seq![],x.owner,x.id,x.name@,x.aliases@,m,Some(r))
        ensures exact(seq![],after,x.owner,stored(r,m),r,Action::Update,n) ==
            (n==1 && after.len()==1 && image(after[0])==first_image(x,m))
    {
        assert(prior(seq![],x.owner,x.id,None));
        new_person(seq![],x,m,Some(r));
        let k=stored(r,m);
        assert(strings(r.context@) =~= seq![]);
        assert(r.meaning@ =~= seq![]);
        assert(first_image(x,m)==(x.owner,k,contents(r)));
        partition_size(after,after.len(),x.owner,k);
        if after.len()==1 {
            reveal_with_fuel(partition,2);
            if image(after[0])==first_image(x,m) {
                assert(target(after[0],x.owner,k));
            }
        }
    }

    // Specialize a one-edit success of the actual batch function. The
    // preceding state is empty, but the ID, spelling and alias list vary.
    pub proof fn initial_snapshot(x:PersonEdit,m:Mapping,r:Rule,after:Seq<Row>)
        requires admissible(x,m),prepared(seq![],x.owner,x.id,x.name@,x.aliases@,m,Some(r)),
            finished(seq![],x.owner,Action::Update,seq![r],m,after)
        ensures after.len()==1 && image(after[0])==first_image(x,m)
    {
        let o=x.owner;
        let keys=choose|s:Seq<String>|s.len()==1 &&
            #[trigger] progress(seq![],after,o,Action::Update,seq![r],s,m);
        reveal_with_fuel(progress,2);
        let prior=choose|p:Seq<Row>|progress(seq![],p,o,Action::Update,seq![r],keys.drop_last(),m) &&
            #[trigger] step(p,after,o,Action::Update,r,keys.last()@,m);
        assert(prior.len()==0);
        assert(prior =~= seq![]);
        assert(keys.last()@==stored(r,m));
        let n=choose|n:usize| #[trigger] exact(prior,after,o,stored(r,m),r,Action::Update,n);
        first_readback(x,m,r,after,n);
    }

    pub proof fn first_commit<T,E,O,P:FnOnce(i64,&[Row])->Result<O,E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,x:PersonEdit,m:Mapping,r:Rule,change:Result<Vec<Row>,Fault<E>>,project:P,commit:C,out:O)
        requires admissible(x,m),prepared(seq![],x.owner,x.id,x.name@,x.aliases@,m,Some(r)),
            result_at(seq![],x.owner,Action::Update,seq![r],m,change),
            closed(tx,x.owner,change,project,commit,Ok(out))
        ensures commit.ensures((tx,),Ok(())),
            exists|view:&[Row]| #[trigger] project.ensures((x.owner,view),Ok(out)) &&
                view.len()==1 && image(view[0])==first_image(x,m)
    {
        if let Ok(rows)=change {
            initial_snapshot(x,m,r,rows@);
            let (view,prepared)=choose|s:&[Row],p:Result<O,E>| s@==rows@ &&
                #[trigger] project.ensures((x.owner,s),p) && match p {
                    Err(e)=>Ok(out)==Err(Fault::Driver(e)),
                    Ok(v)=>exists|end:Result<(),E>| #[trigger] commit.ensures((tx,),end) &&
                        match end {
                            Err(e)=>Ok(out)==Err(Fault::Driver(e)),
                            Ok(())=>Ok::<O,Fault<E>>(out)==Ok(v),
                        }
                };
            let end=choose|z:Result<(),E>| #[trigger] commit.ensures((tx,),z) &&
                match z {Err(e)=>Ok(out)==Err(Fault::Driver(e)),Ok(())=>prepared==Ok(out)};
            if let Ok(unit)=end {assert(unit =~= ());}
            assert(project.ensures((x.owner,view),Ok(out)));
        }
    }
    // The sizes refer to the actual ordered row snapshots, not to a
    // counter maintained independently of the contents.
    proof fn length_change(a:Seq<Row>,b:Seq<Row>,o:i64,op:Action,
        edits:Seq<Rule>,keys:Seq<String>,m:Mapping)
        requires progress(a,b,o,op,edits,keys,m)
        ensures op is Remove ==> b.len()+keys.len()==a.len(),
            !(op is Remove) ==> a.len()<=b.len()<=a.len()+keys.len()
        decreases keys.len()
    {
        if keys.len()==0 {return;}
        let r=edits[keys.len()-1];
        let k=keys.last()@;
        let prev=choose|p:Seq<Row>| progress(a,p,o,op,edits,keys.drop_last(),m) &&
            #[trigger] step(p,b,o,op,r,k,m);
        length_change(a,prev,o,op,edits,keys.drop_last(),m);
        let n=choose|n:usize| #[trigger] exact(prev,b,o,k,r,op,n);
        partition_size(prev,prev.len(),o,k);
        partition_size(b,b.len(),o,k);
        assert(exact(prev,b,o,k,r,op,n));
    }
    proof fn other_rows(a:Seq<Row>,b:Seq<Row>,o:i64,op:Action,
        edits:Seq<Rule>,keys:Seq<String>,m:Mapping,i:int)
        requires progress(a,b,o,op,edits,keys,m),0<=i<a.len(),
            a[i].owner!=o || topics::unused(keys,a[i].storage@)
        ensures exists|j:int|0<=j<b.len() && #[trigger] image(b[j])==image(a[i])
        decreases keys.len()
    {
        if keys.len()==0 {assert(image(b[i])==image(a[i]));return;}
        let r=edits[keys.len()-1];
        let k=keys.last()@;
        let prev=choose|p:Seq<Row>| progress(a,p,o,op,edits,keys.drop_last(),m) &&
            #[trigger] step(p,b,o,op,r,k,m);
        if a[i].owner==o {
            assert(keys[keys.len()-1]@!=a[i].storage@);
            assert forall|j:int|0<=j<keys.drop_last().len() implies
                #[trigger] keys.drop_last()[j]@!=a[i].storage@ by {
                assert(keys[j]==keys.drop_last()[j]);
            }
        }
        other_rows(a,prev,o,op,edits,keys.drop_last(),m,i);
        let j=choose|j:int|0<=j<prev.len() && #[trigger] image(prev[j])==image(a[i]);
        let n=choose|n:usize| #[trigger] exact(prev,b,o,k,r,op,n);
        assert(!target(prev[j],o,k));
        book::survivor(prev,b,o,k,r,op,n,j);
    }
    pub open spec fn from_rows(rows:Seq<Row>,s:Seq<(i64,Rule)>)->bool {
        &&& rows.len()==s.len()
        &&& forall|i:int|0<=i<rows.len() ==> #[trigger] s[i]==(rows[i].owner,rows[i].rule)
    }
    pub open spec fn clean_rows(rows:Seq<Row>,member:i64,m:Mapping)->bool {
        forall|i:int|0<=i<rows.len() ==> #[trigger] loaded(member,rows[i],m)
    }
    pub open spec fn address(x:Row)->Text {
        topics::scope(x.owner,x.storage@)
    }
    pub open spec fn ledger_table(t:Seq<(&str,&str)>,rows:Seq<Row>)->bool {
        &&& t.len()==rows.len()
        &&& forall|i:int|0<=i<t.len() ==> (#[trigger] t[i]).0@==rows[i].rule.term@ &&
            t[i].1@==address(rows[i])
    }
    proof fn row_index(rows:Seq<Row>,s:Seq<(i64,Rule)>,member:i64,m:Mapping,
        words:Seq<String>,v:Text,why:Text,out:Option<bool>)
        requires from_rows(rows,s), clean_rows(rows,member,m), decision(s,words,v,why,m,out)
        ensures out.is_some(),exists|t:Seq<(&str,&str)>,w:Seq<&str>|
            #[trigger] ledger_table(t,rows) && #[trigger] word_at(w,words) &&
            out.unwrap()==accepted(t,w,v,why)
    {
        assert forall|i:int|0<=i<s.len() implies (#[trigger] s[i]).0>=0 && accepts(s[i].1,m) by {
            assert(loaded(member,rows[i],m));
        }
        assert(ready(s,s.len() as int,m));
        let (t,w)=choose|t:Seq<(&str,&str)>,w:Seq<&str>|
            #[trigger] table_at(t,s,m) && #[trigger] word_at(w,words) && out.unwrap()==accepted(t,w,v,why);
        assert forall|i:int|0<=i<t.len() implies (#[trigger] t[i]).0@==rows[i].rule.term@ &&
            t[i].1@==address(rows[i]) by {
            assert(loaded(member,rows[i],m));
            assert(s[i]==(rows[i].owner,rows[i].rule));
        }
        assert(ledger_table(t,rows));
    }
    pub open spec fn distinct_at(rows:Seq<Row>,i:int)->bool {
        forall|j:int|0<=j<rows.len() && i!=j ==>
            !#[trigger] target(rows[j],rows[i].owner,rows[i].storage@)
    }
    pub open spec fn clear_id(rows:Seq<Row>,i:int)->bool {
        distinct_at(rows,i) && forall|j:int|0<=j<rows.len() && i!=j ==>
            (#[trigger] rows[j]).rule.term@!=address(rows[i])
    }
    // One arbitrary row covers all four kinds of qualified reference:
    // global/member text and global/member person. A conflicting raw
    // spelling is deliberately excluded here and checked below.
    proof fn row_reference(rows:Seq<Row>,s:Seq<(i64,Rule)>,member:i64,m:Mapping,
        words:Seq<String>,v:Text,why:Text,out:Option<bool>,i:int)
        requires from_rows(rows,s),clean_rows(rows,member,m),decision(s,words,v,why,m,out),
            0<=i<rows.len(),clear_id(rows,i),words.len()==1,words[0]@==address(rows[i]),
            reason_given(why),v=="related"@ || v=="uncertain"@
        ensures out==Some(true)
    {
        row_index(rows,s,member,m,words,v,why,out);
        let (t,w)=choose|t:Seq<(&str,&str)>,w:Seq<&str>|
            #[trigger] ledger_table(t,rows) && #[trigger] word_at(w,words) && out.unwrap()==accepted(t,w,v,why);
        assert(w =~= seq![w[0]]);
        assert(loaded(member,rows[i],m));
        assert forall|j:int|0<=j<t.len() && j!=i implies
            (#[trigger] t[j]).0@!=w[0]@ && t[j].1@!=w[0]@ by {
            assert(loaded(member,rows[j],m));
            assert(!target(rows[j],rows[i].owner,rows[i].storage@));
            book::scoped_identity(rows[i].owner,rows[j].owner,rows[i].storage@,rows[j].storage@);
        }
        book::single_reference(t,i,w[0],why);
    }
    proof fn row_collision(rows:Seq<Row>,s:Seq<(i64,Rule)>,member:i64,m:Mapping,
        words:Seq<String>,v:Text,why:Text,out:Option<bool>,i:int,j:int,p:int)
        requires from_rows(rows,s),clean_rows(rows,member,m),decision(s,words,v,why,m,out),
            0<=i<j<rows.len(),0<=p<words.len(),
            words[p]@==rows[i].rule.term@ || words[p]@==address(rows[i]),
            words[p]@==rows[j].rule.term@ || words[p]@==address(rows[j])
        ensures out==Some(false)
    {
        row_index(rows,s,member,m,words,v,why,out);
        let (t,w)=choose|t:Seq<(&str,&str)>,w:Seq<&str>|
            #[trigger] ledger_table(t,rows) && #[trigger] word_at(w,words) && out.unwrap()==accepted(t,w,v,why);
        book::ambiguous(t,w,i,j,p,v,why);
    }

    // This applies to every length and every ordering of the result.
    // A separator in another raw spelling needs the separate collision
    // check in row_collision instead of this sufficient condition.
    pub proof fn qualified_review(rows:Seq<Row>,rules:Seq<(i64,Rule)>,member:i64,m:Mapping,
        words:Seq<String>,v:Text,why:Text,out:Option<bool>,items:Set<Saved>,entry:Saved)
        requires from_rows(rows,rules),clean_rows(rows,member,m),decision(rules,words,v,why,m,out),
            query::tracks(rows,items,rows.len()),items.contains(entry),
            forall|x:Saved| #[trigger] items.contains(x) ==> !x.2.0.contains('/'),
            words.len()==1,words[0]@==topics::scope(entry.0,entry.1),reason_given(why),
            v=="related"@ || v=="uncertain"@
        ensures out==Some(true)
    {
        let i=choose|i:int| #[trigger] query::at_key(rows,entry,i);
        assert(loaded(member,rows[i],m));
        qualified(entry.0,entry.1);
        assert forall|j:int|0<=j<rows.len() && j!=i implies
            !#[trigger] target(rows[j],rows[i].owner,rows[i].storage@) by {
            if target(rows[j],rows[i].owner,rows[i].storage@) {
                assert(target(rows[j],entry.0,entry.1));
            }
        }
        assert forall|j:int|0<=j<rows.len() && j!=i implies
            (#[trigger] rows[j]).rule.term@!=address(rows[i]) by {
            assert(items.contains(image(rows[j])));
            assert(!rows[j].rule.term@.contains('/'));
        }
        row_reference(rows,rules,member,m,words,v,why,out,i);
    }

    pub proof fn homonym_review(a:PersonEdit,b:PersonEdit,m:Mapping,rows:Seq<Row>,
        rules:Seq<(i64,Rule)>,words:Seq<String>,v:Text,why:Text,out:Option<bool>)
        requires a.owner==b.owner,a.id!=b.id,a.name@==b.name@,han(a.name@),
            query::tracks(rows,combined(a,b,a.name@,m),4),
            from_rows(rows,rules),clean_rows(rows,a.owner,m),decision(rules,words,v,why,m,out),
            words.len()==1,reason_given(why),v=="related"@ || v=="uncertain"@
        ensures words[0]@==a.name@ ==> out==Some(false),
            forall|x:Saved| #[trigger] combined(a,b,a.name@,m).contains(x) &&
                words[0]@==topics::scope(x.0,x.1) ==> out==Some(true)
    {
        let items=combined(a,b,a.name@,m);
        let x=first_image(a,m);
        let y=first_image(b,m);
        assert(items.contains(x) && items.contains(y));
        let i=choose|i:int| #[trigger] query::at_key(rows,x,i);
        let j=choose|j:int| #[trigger] query::at_key(rows,y,j);
        assert(i!=j);
        if words[0]@==a.name@ {
            if i<j {row_collision(rows,rules,a.owner,m,words,v,why,out,i,j,0);}
            else {row_collision(rows,rules,a.owner,m,words,v,why,out,j,i,0);}
        }
        if a.name@.contains('/') {
            let k=choose|k:int|0<=k<a.name@.len() && a.name@[k]=='/';
            assert('一'<=a.name@[k]);
        }
        assert forall|z:Saved| #[trigger] items.contains(z) implies !z.2.0.contains('/') by {}
        assert forall|z:Saved| #[trigger] items.contains(z) && words[0]@==topics::scope(z.0,z.1)
            implies out==Some(true) by {
            qualified_review(rows,rules,a.owner,m,words,v,why,out,items,z);
        }
    }

    pub proof fn bare_collision(rows:Seq<Row>,o:i64,m:Mapping,r:Rule,i:int,j:int)
        requires clean_rows(rows,o,m),0<=i<rows.len(),0<=j<rows.len(),i!=j,
            rows[i].owner==o,rows[j].owner==o,
            rows[i].name@==norm(r.term@,m),rows[j].name@==norm(r.term@,m),
            topics::kind(r.term@) is Bare
        ensures !resolves(rows,o,Action::Remove,r,m)
    {
        let a=choices(rows);
        let k=norm(r.term@,m);
        assert(a.len()==rows.len());
        assert(loaded(o,rows[i],m) && loaded(o,rows[j],m));
        assert(a[i]==candidate(rows[i]) && a[j]==candidate(rows[j]));
        assert(topics::candidate(a[i],o,topics::Selector::Bare,k));
        assert(topics::candidate(a[j],o,topics::Selector::Bare,k));
        if resolves(rows,o,Action::Remove,r,m) {
            let at=choose|at:int| #[trigger] located(rows,o,r,m,at);
            assert(topics::only(a,o,topics::Selector::Bare,k,at));
            assert(at==i && at==j);
        }
    }

    pub proof fn rejected_target<E>(rows:Seq<Row>,o:i64,m:Mapping,r:Rule,change:Result<Vec<Row>,Fault<E>>)
        requires !resolves(rows,o,Action::Remove,r,m),
            result_at(rows,o,Action::Remove,seq![r],m,change)
        ensures change==Err(Fault::Target)
    {
        match change {
            Ok(b)=>{
                let keys=choose|keys:Seq<String>|keys.len()==1 &&
                    #[trigger] progress(rows,b@,o,Action::Remove,seq![r],keys,m);
                reveal_with_fuel(progress,2);
                let p=choose|p:Seq<Row>|progress(rows,p,o,Action::Remove,seq![r],keys.drop_last(),m) &&
                    #[trigger] step(p,b@,o,Action::Remove,r,keys.last()@,m);
                assert(p==rows);
            }
            Err(e)=>{
                let (keys,p)=choose|keys:Seq<String>,p:Seq<Row>|keys.len()<1 &&
                    #[trigger] progress(rows,p,o,Action::Remove,seq![r],keys,m) &&
                    stopped(p,o,Action::Remove,seq![r][keys.len() as int],keys,m,e);
                assert(p==rows);
                assert(stopped(rows,o,Action::Remove,r,keys,m,e));
            }
        }
    }

    // The error comes from selecting the target, before any write. It
    // cannot be explained away by a driver error or an output failure.
    pub proof fn rejected_homonym<T,E,O,P:FnOnce(i64,&[Row])->Result<O,E>,C:FnOnce(T)->Result<(),E>>(
        a:PersonEdit,b:PersonEdit,m:Mapping,rows:Seq<Row>,r:Rule,
        tx:T,change:Result<Vec<Row>,Fault<E>>,project:P,commit:C,saved:Result<O,Fault<E>>)
        requires a.owner==b.owner,a.owner>0,a.id!=b.id,a.name@==b.name@,han(a.name@),
            query::tracks(rows,combined(a,b,a.name@,m),4),clean_rows(rows,a.owner,m),
            contents(r)==(a.name@,None,seq![],seq![],seq![]),
            result_at(rows,a.owner,Action::Remove,seq![r],m,change),
            closed(tx,a.owner,change,project,commit,saved)
        ensures accepts(r,m),!resolves(rows,a.owner,Action::Remove,r,m),
            change==Err(Fault::Target),saved==Err(Fault::Target)
    {
        reveal_strlit("person:");
        reveal_strlit("term:");
        let s=a.name@;
        han_label(s,m);
        term_rule(s,r,a.owner,m,rows);
        assert('一'<=s[0]);
        if s.len()>=7 {assert(s.take(7)[0]==s[0]);}
        if s.len()>=5 {assert(s.take(5)[0]==s[0]);}
        assert(topics::kind(s) is Bare);
        let items=combined(a,b,s,m);
        let x=first_image(a,m);
        let y=first_image(b,m);
        assert(items.contains(x) && items.contains(y));
        let i=choose|i:int| #[trigger] query::at_key(rows,x,i);
        let j=choose|j:int| #[trigger] query::at_key(rows,y,j);
        assert(loaded(a.owner,rows[i],m) && loaded(a.owner,rows[j],m));
        bare_collision(rows,a.owner,m,r,i,j);
        rejected_target(rows,a.owner,m,r,change);
    }

    // A qualified request is resolved against the actual decoded
    // snapshot. For terms it uses the normalized suffix; for people it
    // uses the full decimal storage key, irrespective of the raw name.
    pub proof fn qualified_removal(rows:Seq<Row>,m:Mapping,r:Rule,items:Set<Saved>,x:Saved)
        requires query::tracks(rows,items,rows.len()),items.contains(x),x.0>=0,
            clean_rows(rows,x.0,m),contents(r)==(r.term@,None,seq![],seq![],seq![]),
            (if x.2.1.is_some() {r.term@==x.1}
             else {han(x.2.0) && r.term@=="term:"@+x.2.0})
        ensures resolves(rows,x.0,Action::Remove,r,m),
            forall|k:Text| #[trigger] exact_target(rows,x.0,Action::Remove,r,m,k) ==> k==x.1
    {
        let i=choose|i:int| #[trigger] query::at_key(rows,x,i);
        let o=x.0;
        let a=choices(rows);
        let mode=topics::kind(r.term@);
        let k=requested(r.term@,m);
        assert(loaded(o,rows[i],m));
        assert(a[i]==candidate(rows[i]));
        if let Some(id)=x.2.1 {
            person_selector(id,rows[i].name@,m);
            assert(mode is Person && k==x.1);
        } else {
            term_selector(x.2.0,m);
            assert(mode is Term && k==x.1);
        }
        term_rule(r.term@,r,o,m,rows);
        assert(topics::candidate(a[i],o,mode,k));
        assert forall|j:int|0<=j<a.len() && #[trigger] topics::candidate(a[j],o,mode,k) implies i==j by {
            assert(a[j]==candidate(rows[j]));
            assert(loaded(o,rows[j],m));
            assert(target(rows[j],x.0,x.1));
        }
        assert(topics::only(a,o,mode,k,i));
        assert(located(rows,o,r,m,i));
        assert forall|key:Text| #[trigger] exact_target(rows,o,Action::Remove,r,m,key) implies key==x.1 by {
            let j=choose|j:int| #[trigger] located(rows,o,r,m,j) && key==rows[j].storage@;
            assert(topics::candidate(a[j],o,mode,k));
            assert(i==j);
        }
    }

    // Match the two DELETE parameters against the actual row in the
    // ordered table. Its payload follows from primary-key uniqueness.
    pub proof fn deleted_result<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,before:Seq<Row>,e:Edit,io:Access<F,X,R>,write:Result<Option<Vec<Row>>,E>,
        body:String,p:sql::Plan,select:sql::Plan,m:Mapping,
        left:Seq<Row>,r:Row,right:Seq<Row>,items:Set<Saved>,n:nat,x:Saved)
        requires e.action is Remove,e.owner==x.0,e.key@==x.1,items.contains(x),
            delivered(tx,before,e,io.encode,io.execute,io.read,write,body,p,Ok(1)),
            query::tracks(left+seq![r]+right,items,n),query::statement(select,e.owner),
            query::same_rows(query::view(select,left+seq![r]+right),before),
            p.args@[0]==sql::Value::Int(r.owner),
            (match p.args@[1] {sql::Value::Text(k)=>k@==r.storage@,_=>false}),
            forall|a:Result<Vec<Row>,E>| #[trigger] io.read.ensures((tx,e.owner),a) ==>
                match a {
                    Ok(rows)=>query::same_rows(query::view(select,left+right),rows@) &&
                        clean_rows(rows@,e.owner,m),
                    _=>false,
                }
        ensures match reported(write) {
            Ok(rows)=>image(r)==x && n>0 && query::tracks(left+right,items.remove(x),(n-1) as nat)
                && query::placed(left+right,left+seq![r]+right,x)
                && query::unused_key(items.remove(x),x.0,x.1)
                && rows.len()+1==before.len() && clean_rows(rows@,e.owner,m)
                && io.read.ensures((tx,e.owner),Ok(rows)) &&
                exact(before,rows@,e.owner,e.key@,*e.rule,e.action,1),
            _=>false,
        }
    {
        let table=left+seq![r]+right;
        let i=choose|i:int| #[trigger] query::at_key(table,x,i);
        assert(table[left.len() as int]==r);
        assert(target(table[left.len() as int],x.0,x.1));
        assert(i==left.len());
        query::delete_record(select,p,e,body@,left,r,right,before,items,n);
        confirmed_change(tx,before,e,io,write,body,p,query::view(select,left+right),m);
    }

    // The caller can inspect every retained alias in a separately
    // loaded Rules vector. No comparison of counts alone suffices.
    pub proof fn retained_person(x:PersonEdit,m:Mapping,items:Set<Saved>,n:nat,
        rows:Seq<Row>,rules:Seq<(i64,Rule)>)
        requires x.owner>=0,x.id>0,han(x.name@),separate_names(x.aliases@,x.name@),
            items.contains(first_image(x,m)),query::tracks(rows,items,n),from_rows(rows,rules)
        ensures rules.len()==n,
            exists|i:int|0<=i<rules.len() && #[trigger] query::at_key(rows,first_image(x,m),i) &&
                rules[i].0==x.owner && rules[i].1.person_id==Some(x.id) && rules[i].1.term@==x.name@ &&
                rules[i].1.aliases.len()==x.aliases.len() &&
                strings(rules[i].1.aliases@)==x.aliases@.map_values(|s:&str|s@) &&
                (forall|j:int|0<=j<x.aliases.len() ==> (#[trigger] rules[i].1.aliases@[j])@==x.aliases@[j]@)
    {
        han_input(x,m);
        let i=choose|i:int| #[trigger] query::at_key(rows,first_image(x,m),i);
        assert(rules[i]==(rows[i].owner,rows[i].rule));
        let a=rules[i].1.aliases@;
        let expected=x.aliases@.map_values(|s:&str|s@);
        assert(strings(a)==expected);
        assert(strings(a).len()==a.len() && expected.len()==x.aliases.len());
        assert forall|j:int|0<=j<x.aliases.len() implies (#[trigger] a[j])@==x.aliases@[j]@ by {
            assert(strings(a)[j]==a[j]@);
            assert(expected[j]==x.aliases@[j]@);
        }
    }

    pub open spec fn without_first(a:PersonEdit,b:PersonEdit,s:Text,m:Mapping)->Set<Saved> {
        combined(a,b,s,m).remove(first_image(a,m))
    }
    pub proof fn remaining_keys(a:PersonEdit,b:PersonEdit,s:Text,m:Mapping)
        requires a.id!=b.id,a.owner>0,a.owner==b.owner
        ensures without_first(a,b,s,m)==Set::empty().insert(first_image(b,m))
                .insert(word(0,s,m)).insert(word(a.owner,s,m)),
            without_first(a,b,s,m).remove(word(a.owner,s,m))==
                Set::empty().insert(first_image(b,m)).insert(word(0,s,m))
    {
        let keep=Set::empty().insert(first_image(b,m)).insert(word(0,s,m));
        assert(without_first(a,b,s,m) =~= keep.insert(word(a.owner,s,m)));
        assert(without_first(a,b,s,m).remove(word(a.owner,s,m)) =~= keep);
    }

    pub open spec fn includes_person(rules:Seq<(i64,Rule)>,x:PersonEdit)->bool {
        exists|i:int|0<=i<rules.len() && (#[trigger] rules[i]).0==x.owner &&
            rules[i].1.person_id==Some(x.id) && rules[i].1.term@==x.name@ &&
            rules[i].1.aliases.len()==x.aliases.len() &&
            strings(rules[i].1.aliases@)==x.aliases@.map_values(|s:&str|s@)
    }

    pub proof fn complete_aliases(x:PersonEdit,m:Mapping,items:Set<Saved>,n:nat,
        rows:Seq<Row>,rules:Seq<(i64,Rule)>)
        requires x.owner>=0,x.id>0,han(x.name@),separate_names(x.aliases@,x.name@),
            items.contains(first_image(x,m)),query::tracks(rows,items,n),from_rows(rows,rules)
        ensures includes_person(rules,x),rules.len()==n
    {
        retained_person(x,m,items,n,rows,rules);
        let i=choose|i:int| #[trigger] query::at_key(rows,first_image(x,m),i);
        assert(rules[i]==(rows[i].owner,rows[i].rule));
        han_input(x,m);
        assert(strings(rules[i].1.aliases@).len()==rules[i].1.aliases.len());
        assert(x.aliases@.map_values(|s:&str|s@).len()==x.aliases.len());
    }

    // Follow two independent rules() reads after the respective commits.
    // The member's ordinary term disappears only in the second edit;
    // the global term and the complete second person survive both.
    pub proof fn successive_deletes(a:PersonEdit,b:PersonEdit,s:Text,m:Mapping,
        full:Seq<Row>,partial:Seq<Row>,last:Seq<Row>,one:sql::Plan,two:sql::Plan,
        mid:Seq<Row>,end:Seq<Row>,mid_rules:Seq<(i64,Rule)>,end_rules:Seq<(i64,Rule)>)
        requires a.id!=b.id,a.owner==b.owner,a.owner>0,b.id>0,han(b.name@),
            separate_names(b.aliases@,b.name@),
            query::tracks(full,combined(a,b,s,m),4),
            query::placed(partial,full,first_image(a,m)),
            query::placed(last,partial,word(a.owner,s,m)),
            query::statement(one,a.owner),query::statement(two,a.owner),
            query::same_rows(query::view(one,partial),mid),from_rows(mid,mid_rules),
            query::same_rows(query::view(two,last),end),from_rows(end,end_rules)
        ensures mid_rules.len()==3 && end_rules.len()==2,
            includes_person(mid_rules,b),includes_person(end_rules,b),
            query::tracks(mid,without_first(a,b,s,m),3),
            query::tracks(end,Set::empty().insert(first_image(b,m)).insert(word(0,s,m)),2),
            query::absent(mid,a.owner,first_image(a,m).1),
            query::absent(end,a.owner,norm(s,m))
    {
        let all=combined(a,b,s,m);
        let next=without_first(a,b,s,m);
        let final_items=next.remove(word(a.owner,s,m));
        remaining_keys(a,b,s,m);
        query::after_delete(full,partial,all,4,first_image(a,m));
        query::after_delete(partial,last,next,3,word(a.owner,s,m));
        assert forall|v:Saved| #[trigger] next.contains(v) implies v.0==0 || v.0==a.owner by {}
        assert forall|v:Saved| #[trigger] final_items.contains(v) implies v.0==0 || v.0==a.owner by {}
        query::member_read(one,a.owner,partial,next,3,mid);
        query::member_read(two,a.owner,last,final_items,2,end);
        query::free(mid,next,3,a.owner,first_image(a,m).1);
        query::free(end,final_items,2,a.owner,norm(s,m));
        complete_aliases(b,m,next,3,mid,mid_rules);
        complete_aliases(b,m,final_items,2,end,end_rules);
    }

    // Run the two production projections on arbitrary owned rows. No
    // SQL success or choice of member is assumed by this composition.
    fn review_projection<F:Fn(char)->String>(rows:Vec<Row>,member:i64,words:&[String],
        v:&str,why:&str,lower:&F,i:usize,j:usize,p:usize)->(out:Option<bool>)
        requires forall|c:char| #[trigger] lower.requires((c,))
        ensures forall|m:Mapping| #[trigger] maps(lower,m) && clean_rows(rows@,member,m) ==> (
            out.is_some() &&
            ((i<rows.len() && clear_id(rows@,i as int) && words.len()==1 &&
              words[0]@==address(rows[i as int]) && reason_given(why@) &&
              (v@=="related"@ || v@=="uncertain"@)) ==> out==Some(true)) &&
            ((i<j<rows.len() && p<words.len() &&
              (words[p as int]@==rows[i as int].rule.term@ || words[p as int]@==address(rows[i as int])) &&
              (words[p as int]@==rows[j as int].rule.term@ || words[p as int]@==address(rows[j as int])))
                ==> out==Some(false)))
    {
        let rules=book::rules(rows);
        let result=validate(&rules,words,v,why,lower);
        proof {
            assert(from_rows(rows@,rules@));
            assert forall|m:Mapping| #[trigger] maps(lower,m) && clean_rows(rows@,member,m)
                implies result.is_some() &&
                ((i<rows.len() && clear_id(rows@,i as int) && words.len()==1 &&
                  words[0]@==address(rows[i as int]) && reason_given(why@) &&
                  (v@=="related"@ || v@=="uncertain"@)) ==> result==Some(true)) &&
                ((i<j<rows.len() && p<words.len() &&
                  (words[p as int]@==rows[i as int].rule.term@ || words[p as int]@==address(rows[i as int])) &&
                  (words[p as int]@==rows[j as int].rule.term@ || words[p as int]@==address(rows[j as int])))
                    ==> result==Some(false)) by {
                row_index(rows@,rules@,member,m,words@,v@,why@,result);
                if i<rows.len() && clear_id(rows@,i as int) && words.len()==1 &&
                   words[0]@==address(rows[i as int]) && reason_given(why@) &&
                   (v@=="related"@ || v@=="uncertain"@) {
                    row_reference(rows@,rules@,member,m,words@,v@,why@,result,i as int);
                }
                if i<j<rows.len() && p<words.len() &&
                   (words[p as int]@==rows[i as int].rule.term@ || words[p as int]@==address(rows[i as int])) &&
                   (words[p as int]@==rows[j as int].rule.term@ || words[p as int]@==address(rows[j as int])) {
                    row_collision(rows@,rules@,member,m,words@,v@,why@,result,i as int,j as int,p as int);
                }
            }
        }
        result
    }

    proof fn in_target(s:Seq<Row>,n:nat,o:i64,k:Text,v:Saved)
        requires n<=s.len()
        ensures partition(s,n,o,k).0.contains(v)==(exists|i:int|0<=i<n &&
            target(s[i],o,k) && #[trigger] image(s[i])==v)
        decreases n
    {
        if n==0 {return;}
        let p=(n-1) as nat;
        in_target(s,p,o,k,v);
        reveal_with_fuel(partition,2);
        let a=partition(s,p,o,k).0;
        let b=partition(s,n,o,k).0;
        if target(s[n-1],o,k) {
            assert(b==a.push(image(s[n-1])));
            if b.contains(v) {
                let j=choose|j:int|0<=j<b.len() && b[j]==v;
                if j<a.len() {assert(a[j]==v); assert(a.contains(v));}
                else {assert(image(s[n-1])==v);}
            }
            if a.contains(v) {
                let j=choose|j:int|0<=j<a.len() && a[j]==v;
                assert(b[j]==v);
                assert(b.contains(v));
            }
            if image(s[n-1])==v {
                assert(b[a.len() as int]==v);
                assert(b.contains(v));
            }
        }
        if exists|i:int|0<=i<n && target(s[i],o,k) && #[trigger] image(s[i])==v {
            let i=choose|i:int|0<=i<n && target(s[i],o,k) && #[trigger] image(s[i])==v;
            if i<p {assert(a.contains(v));} else {assert(i==n-1);}
        }
    }
    proof fn written_identity(a:Seq<Row>,b:Seq<Row>,o:i64,op:Action,r:Rule,k:Text,m:Mapping)
        requires step(a,b,o,op,r,k,m)
        ensures op is Remove ==> (forall|j:int|0<=j<b.len() ==> !#[trigger] target(b[j],o,k)),
            (!(op is Remove) && (op is Update || partition(a,a.len(),o,k).0.len()==0)) ==>
                (exists|j:int|0<=j<b.len() && target(b[j],o,stored(r,m)) &&
                    #[trigger] contents(b[j].rule)==contents(r)),
            (!(op is Remove) && partition(a,a.len(),o,k).0.len()==0) ==> b.len()==a.len()+1
    {
        let n=choose|n:usize| #[trigger] exact(a,b,o,k,r,op,n);
        partition_size(a,a.len(),o,k);
        partition_size(b,b.len(),o,k);
        assert(exact(a,b,o,k,r,op,n));
        if op is Remove {
            assert forall|j:int|0<=j<b.len() implies !#[trigger] target(b[j],o,k) by {
                in_target(b,b.len(),o,k,image(b[j]));
                if target(b[j],o,k) {assert(partition(b,b.len(),o,k).0.contains(image(b[j])));}
            }
        } else if op is Update || partition(a,a.len(),o,k).0.len()==0 {
            let v=(o,k,contents(r));
            assert(partition(b,b.len(),o,k).0[0]==v);
            assert(partition(b,b.len(),o,k).0.contains(v));
            in_target(b,b.len(),o,k,v);
            let j=choose|j:int|0<=j<b.len() && target(b[j],o,k) && #[trigger] image(b[j])==v;
            assert(k==stored(r,m) && contents(b[j].rule)==contents(r));
        }
    }

    // Witness for the mapping boundary: every replacement string,
    // including empty and multi-scalar replacements, and every input.
    fn uniform_expansion(s:&str,piece:&str) {
        let lower=|_:char| -> (out:String) ensures out@==piece@ {piece.to_owned()};
        let got=book::key(s,&lower);
        proof {
            let m=|_:char|piece@;
            assert(maps(&lower,m));
            assert(got.is_some()==usable(s@,m));
            assert(got.is_some() ==> got.unwrap()@==norm(s@,m));
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    // A conflicting second change prevents the whole command, even
    // when the caller supplied further terms after it.
    pub open spec fn conflict(start:Seq<Row>,o:i64,op:Action,rules:Seq<Rule>,
        m:Mapping,key:Text,duplicate:bool)->bool {
        &&& rules.len()>=2 && resolves(start,o,op,rules[0],m)
        &&& forall|k:Text| #[trigger] exact_target(start,o,op,rules[0],m,k) ==> k==key
        &&& forall|next:Seq<Row>| #[trigger] step(start,next,o,op,rules[0],key,m) ==>
            (resolves(next,o,op,rules[1],m)==duplicate &&
                (duplicate ==> forall|k:Text| #[trigger] exact_target(next,o,op,rules[1],m,k) ==> k==key))
    }

    pub proof fn case_pair(upper:char,lower:char,m:Mapping)
        requires 'A'<=upper<='Z',lower as int==upper as int+32
        ensures usable(seq![upper],m),usable(seq![lower],m),
            norm(seq![upper],m)==seq![lower],norm(seq![lower],m)==seq![lower]
    {
        reveal_strlit("，。！？：；、,.!?;:…“”‘’「」");
        let marks="，。！？：；、,.!?;:…“”‘’「」"@;
        assert forall|j:int|0<=j<marks.len() implies
            #[trigger] marks[j]!=upper && marks[j]!=lower by {assert(j<20);}
        assert('a'<=lower<='z');
        assert(!super::signals::drop_char(upper) && !super::signals::drop_char(lower));
        assert(super::signals::letter(upper)==lower);
        reveal_with_fuel(spelling,2);
        assert(norm(seq![upper],m) =~= seq![lower]);
        assert(norm(seq![lower],m) =~= seq![lower]);
        assert(!seq![lower].contains(':') && !seq![lower].contains(0 as char));
    }

    pub proof fn colliding_terms(args:Seq<&str>,rules:Vec<Rule>,o:i64,m:Mapping,s:Seq<Row>)
        requires args.len()>=3,args[0]@=="add"@,o>=0,
            parses(args,Some(Command::Terms(Action::Add,rules))),
            usable(args[1]@,m),usable(args[2]@,m),norm(args[1]@,m)==norm(args[2]@,m)
        ensures conflict(s,o,Action::Add,rules@,m,norm(args[1]@,m),true),
            contents(rules@[0])==word(o,args[1]@,m).2,
            contents(rules@[1])==word(o,args[2]@,m).2
    {
        assert(contents(rules@[0])==word(o,args[1]@,m).2);
        assert(contents(rules@[1])==word(o,args[2]@,m).2);
        term_rule(args[1]@,rules@[0],o,m,s);
        term_rule(args[2]@,rules@[1],o,m,s);
    }

    // After removing the last local rule, even an identically named
    // global row cannot be the target of another local removal.
    proof fn no_local_after(s:Seq<Row>,now:Seq<Row>,o:i64,r:Rule,k:Text,m:Mapping,second:Rule)
        requires step(s,now,o,Action::Remove,r,k,m),
            forall|i:int|0<=i<s.len() && (#[trigger] s[i]).owner==o ==> target(s[i],o,k)
        ensures !resolves(now,o,Action::Remove,second,m),
            forall|i:int|0<=i<now.len() ==> (#[trigger] now[i]).owner!=o
    {
        written_identity(s,now,o,Action::Remove,r,k,m);
        let n=choose|n:usize| #[trigger] exact(s,now,o,k,r,Action::Remove,n);
        assert forall|i:int|0<=i<now.len() implies (#[trigger] now[i]).owner!=o by {
            let v=image(now[i]);
            assert(!target(now[i],o,k));
            in_rest(now,now.len(),o,k,v);
            assert(partition(now,now.len(),o,k).1.contains(v));
            in_rest(s,s.len(),o,k,v);
            let j=choose|j:int|0<=j<s.len() && !target(s[j],o,k) && #[trigger] image(s[j])==v;
            assert(s[j].owner!=o);
        }
        if resolves(now,o,Action::Remove,second,m) {
            let j=choose|j:int| #[trigger] located(now,o,second,m,j);
            assert(choices(now)[j]==candidate(now[j]));
            assert(now[j].owner==o);
        }
    }

    pub proof fn last_local(args:Seq<&str>,rules:Vec<Rule>,o:i64,m:Mapping,s:Seq<Row>,i:int)
        requires args.len()>=3,args[0]@=="remove"@,o>0,
            parses(args,Some(Command::Terms(Action::Remove,rules))),
            usable(args[1]@,m),topics::kind(args[1]@) is Bare,clean_rows(s,o,m),
            query::at_key(s,word(o,args[1]@,m),i),
            forall|j:int|0<=j<s.len() && (#[trigger] s[j]).owner==o ==> j==i
        ensures conflict(s,o,Action::Remove,rules@,m,norm(args[1]@,m),false),
            contents(rules@[1])==word(o,args[2]@,m).2
    {
        let k=norm(args[1]@,m);
        let r=rules@[0];
        let a=choices(s);
        assert(contents(r)==word(o,args[1]@,m).2);
        assert(contents(rules@[1])==word(o,args[2]@,m).2);
        term_rule(args[1]@,r,o,m,s);
        assert(loaded(o,s[i],m));
        assert(a[i]==candidate(s[i]));
        assert(topics::candidate(a[i],o,topics::Selector::Bare,k));
        assert forall|j:int|0<=j<a.len() && #[trigger] topics::candidate(a[j],o,topics::Selector::Bare,k)
            implies j==i by {assert(a[j]==candidate(s[j]));}
        assert(located(s,o,r,m,i));
        assert forall|key:Text| #[trigger] exact_target(s,o,Action::Remove,r,m,key) implies key==k by {
            let j=choose|j:int| #[trigger] located(s,o,r,m,j) && key==s[j].storage@;
            assert(a[j]==candidate(s[j]));
            assert(j==i);
        }
        assert forall|next:Seq<Row>| #[trigger] step(s,next,o,Action::Remove,r,k,m)
            implies !resolves(next,o,Action::Remove,rules@[1],m) by {
            no_local_after(s,next,o,r,k,m,rules@[1]);
        }
    }

    proof fn short_prefix<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,start:Seq<Row>,o:i64,op:Action,rules:Seq<Rule>,m:Mapping,io:Access<F,X,R>,
        keys:Seq<String>,now:Seq<Row>,key:Text,duplicate:bool)
        requires conflict(start,o,op,rules,m,key,duplicate),
            history(tx,start,o,op,rules,m,io,keys,now)
        ensures keys.len()<=1,
            keys.len()==0 ==> now==start,
            keys.len()==1 ==> keys[0]@==key && step(start,now,o,op,rules[0],key,m) &&
                exists|rows:Vec<Row>| rows@==now && #[trigger] issued(tx,start,o,op,rules[0],m,io,Ok(rows))
        decreases keys.len()
    {
        if keys.len()==0 {return;}
        let r=rules[keys.len()-1];
        let (a,b)=choose|a:Seq<Row>,b:Vec<Row>| b@==now &&
            history(tx,start,o,op,rules,m,io,keys.drop_last(),a) &&
            step(a,now,o,op,r,keys.last()@,m) && #[trigger] issued(tx,a,o,op,r,m,io,Ok(b));
        short_prefix(tx,start,o,op,rules,m,io,keys.drop_last(),a,key,duplicate);
        if keys.len()==1 {
            assert(a==start && r==rules[0]);
            assert(exact_target(start,o,op,rules[0],m,keys[0]@));
            assert(issued(tx,start,o,op,rules[0],m,io,Ok(b)));
        } else {
            assert(keys.len()==2 && r==rules[1]);
            assert(step(start,a,o,op,rules[0],key,m));
            assert(exact_target(a,o,op,rules[1],m,keys.last()@));
            assert(keys.drop_last()[0]@!=keys.last()@);
        }
    }

    // Retain the result of the first SQL operation for one_statement,
    // inserted_result and deleted_result. A driver error or mismatching
    // readback on that operation cannot count as the later rejection.
    #[verifier::prophetic]
    pub open spec fn first_attempt<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,start:Seq<Row>,o:i64,op:Action,r:Rule,m:Mapping,io:Access<F,X,R>,
        key:Text,duplicate:bool,first:Result<Vec<Row>,Fault<E>>,reason:Fault<E>)->bool {
        issued(tx,start,o,op,r,m,io,first) && match first {
            Err(e)=>(e is Driver || e is Mismatch) && reason==e,
            Ok(rows)=>step(start,rows@,o,op,r,key,m) &&
                reason==if duplicate {Fault::Duplicate} else {Fault::Target},
        }
    }

    pub proof fn rejected_batch<T,E,O,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>,
        P:FnOnce(i64,&[Row])->Result<O,E>,C:FnOnce(T)->Result<(),E>>(
        tx:T,start:Seq<Row>,o:i64,op:Action,rules:Seq<Rule>,m:Mapping,io:Access<F,X,R>,
        key:Text,duplicate:bool,change:Result<Vec<Row>,Fault<E>>,
        project:P,pending:Result<(T,O),Fault<E>>,commit:C,out:Result<O,Fault<E>>)
        requires conflict(start,o,op,rules,m,key,duplicate),
            traced(&tx,start,o,op,rules,m,io,change),prepared_commit(tx,o,change,project,pending),
            closed(tx,o,change,project,commit,out)
        ensures match change {
            Err(e)=>pending==Err(e) && out==Err(e) && exists|first:Result<Vec<Row>,Fault<E>>|
                #[trigger] first_attempt(&tx,start,o,op,rules[0],m,io,key,duplicate,first,e),
            _=>false,
        }
    {
        let (keys,now)=choose|k:Seq<String>,s:Seq<Row>|
            #[trigger] attempted(&tx,start,o,op,rules,m,io,k,s,change);
        short_prefix(&tx,start,o,op,rules,m,io,keys,now,key,duplicate);
        assert(change.is_err());
        let e=match change {Err(e)=>e,Ok(_)=>{assert(false);return;}};
        assert(stopped(now,o,op,rules[keys.len() as int],keys,m,e));
        if keys.len()==0 {
            assert(now==start);
            assert(e is Driver || e is Mismatch);
            assert(first_attempt(&tx,start,o,op,rules[0],m,io,key,duplicate,Err(e),e));
        } else {
            assert(step(start,now,o,op,rules[0],key,m));
            if duplicate {
                assert(resolves(now,o,op,rules[1],m));
                assert(!topics::unused(keys,key));
                assert(e is Duplicate);
            } else {
                assert(!resolves(now,o,op,rules[1],m));
                assert(e is Target);
            }
            let b=choose|b:Vec<Row>| b@==now && #[trigger] issued(&tx,start,o,op,rules[0],m,io,Ok(b));
            assert(first_attempt(&tx,start,o,op,rules[0],m,io,key,duplicate,Ok(b),e));
        }
    }

    pub open spec fn scoped_words(o:i64,g:Text,s:Text,m:Mapping)->Set<Saved> {
        Set::empty().insert(word(0,g,m)).insert(word(o,s,m))
    }

    pub proof fn first_word<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        tx:&T,args:Seq<&str>,o:i64,rules:Vec<Rule>,m:Mapping,io:Access<F,X,R>,
        change:Result<Vec<Row>,Fault<E>>)
        requires o>0,args.len()==2,args[0]@=="add"@,usable(args[1]@,m),
            parses(args,Some(Command::Terms(Action::Add,rules))),
            single(tx,seq![],o,Action::Add,rules@,m,io,change),
            forall|err:E| !#[trigger] io.encode.ensures((&rules@[0],),Err(err))
        ensures rules.len()==1,accepts(rules@[0],m),query::unused_key(Set::empty(),o,norm(args[1]@,m)),
            (exists|e:Edit,out:Result<Option<Vec<Row>>,E>,body:String,p:sql::Plan,n:Result<usize,E>|
                #[trigger] delivered(tx,seq![],e,io.encode,io.execute,io.read,out,body,p,n) &&
                reported(out)==change && e.owner==o && e.action==Action::Add && *e.rule==rules@[0] &&
                (o,e.key@,contents(*e.rule))==word(o,args[1]@,m) && e.key@==stored(*e.rule,m) &&
                key_columns(p) && arguments(e,body@,p) && p.args.len()==3 &&
                io.encode.ensures((e.rule,),Ok(body)) && io.execute.ensures((tx,p),n))
    {
        term_command(args,Some(Command::Terms(Action::Add,rules)));
        let r=rules@[0];
        term_rule(args[1]@,r,o,m,seq![]);
        assert(rules@ =~= seq![r]);
        one_statement(tx,seq![],o,Action::Add,r,m,io,change);
    }

    // The two terms can have the same spelling or key. They live under
    // different owners. The SQL order need not be fixed to find either.
    pub proof fn scope_inserts(o:i64,g:Text,s:Text,m:Mapping,
        global:Seq<Row>,table:Seq<Row>,own:sql::Plan)
        requires o>0,usable(g,m),usable(s,m),query::statement(own,o),
            query::placed(seq![],global,word(0,g,m)),query::placed(global,table,word(o,s,m))
        ensures query::tracks(global,Set::empty().insert(word(0,g,m)),1),
            query::view(own,global)==global,query::view(own,table)==table,
            query::unused_key(Set::empty().insert(word(0,g,m)),o,norm(s,m)),
            query::tracks(table,scoped_words(o,g,s,m),2),
            forall|k:Text|k!=norm(s,m) ==> #[trigger] query::unused_key(scoped_words(o,g,s,m),o,k)
    {
        let a=Set::<Saved>::empty();
        let b=a.insert(word(0,g,m));
        query::start();
        query::next_table(seq![],global,a,0,word(0,g,m));
        assert(b.contains(image(global[0])));
        assert forall|i:int|0<=i<global.len() implies (#[trigger] global[i]).owner==0 by {assert(i==0);}
        query::all_visible(own,o,global);
        query::next_table(global,table,b,1,word(o,s,m));
        assert forall|i:int|0<=i<table.len() implies
            (#[trigger] table[i]).owner==0 || table[i].owner==o by {
            assert(scoped_words(o,g,s,m).contains(image(table[i])));
        }
        query::all_visible(own,o,table);
    }

    pub proof fn scoped_removal(o:i64,g:Text,s:Text,m:Mapping,table:Seq<Row>,own:sql::Plan,
        rows:Seq<Row>,args:Seq<&str>,rules:Vec<Rule>)
        requires o>0,han(s),query::tracks(table,scoped_words(o,g,s,m),2),query::statement(own,o),
            query::same_rows(query::view(own,table),rows),clean_rows(rows,o,m),
            args.len()>=3,args[0]@=="remove"@,args[1]@==s,args[2]@==g,
            parses(args,Some(Command::Terms(Action::Remove,rules)))
        ensures conflict(rows,o,Action::Remove,rules@,m,norm(s,m),false),
            contents(rules@[1])==word(0,g,m).2,
            exists|i:int| #[trigger] query::at_key(rows,word(0,g,m),i)
    {
        let items=scoped_words(o,g,s,m);
        assert forall|v:Saved| #[trigger] items.contains(v) implies v.0==0 || v.0==o by {}
        query::member_read(own,o,table,items,2,rows);
        han_label(s,m);
        reveal_strlit("term:");
        reveal_strlit("person:");
        assert('一'<=s[0]);
        if s.len()>=5 {assert(s.take(5)[0]==s[0]);}
        if s.len()>=7 {assert(s.take(7)[0]==s[0]);}
        assert(topics::kind(s) is Bare);
        assert(items.contains(word(0,g,m)) && items.contains(word(o,s,m)));
        let i=choose|i:int| #[trigger] query::at_key(rows,word(o,s,m),i);
        assert forall|j:int|0<=j<rows.len() && (#[trigger] rows[j]).owner==o implies j==i by {
            assert(items.contains(image(rows[j])));
            assert(target(rows[j],o,norm(s,m)));
        }
        last_local(args,rules,o,m,rows,i);
    }

    pub open spec fn projection(s:Seq<(i64,Rule)>)->Seq<(i64,Contents)> {
        s.map_values(|item:(i64,Rule)|(item.0,contents(item.1)))
    }
    // A16 covers the declared rules, A17 the surrounding member, live and
    // source tuple. Only the two encodings under review are constrained.
    pub proof fn changed_rules(a:Seq<Row>,b:Seq<Row>,old:Seq<(i64,Rule)>,now:Seq<(i64,Rule)>,
        x:Seq<u8>,y:Seq<u8>,rules_of:spec_fn(Seq<u8>)->Seq<(i64,Contents)>)
        requires from_rows(a,old),from_rows(b,now),
            rules_of(x)==projection(old),rules_of(y)==projection(now)
        ensures a.len()!=b.len() ==> x!=y,
            forall|i:int| 0<=i<a.len() && i<b.len() &&
                ((#[trigger] a[i]).owner!=b[i].owner ||
                    contents(a[i].rule)!=contents(b[i].rule)) ==> x!=y
    {
        if x==y {
            assert(projection(old)==projection(now));
            assert(projection(old).len()==old.len());
            assert(projection(now).len()==now.len());
            assert forall|i:int| 0<=i<a.len() && i<b.len() implies
                (#[trigger] a[i]).owner==b[i].owner &&
                contents(a[i].rule)==contents(b[i].rule) by {
                assert(old[i]==(a[i].owner,a[i].rule));
                assert(now[i]==(b[i].owner,b[i].rule));
                assert(projection(old)[i]==projection(now)[i]);
            }
        }
    }
}

pub type RuleInput<'a, V> = (i64, &'a str, &'a V, &'a Rules);

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    encode.requires((input,)),forall|bytes:&[u8]| #[trigger] hash.requires((bytes,)),
    ensures exists|encoded:Result<Vec<u8>,E>| #[trigger] encode.ensures((input,),encoded) &&
        match encoded {
            Err(e)=>out==Err(e),
            Ok(v)=>exists|bytes:&[u8],s:String| #[trigger] hash.ensures((bytes,),s)
                && bytes@==v@ && out==Ok(s),
        }))]
pub fn scan_input<'a, V, E, F, H>(input: &RuleInput<'a, V>, encode: F, hash: H) -> Result<String, E>
where
    F: FnOnce(&RuleInput<'a, V>) -> Result<Vec<u8>, E>,
    H: FnOnce(&[u8]) -> String,
{
    let encoded = encode(input);
    #[cfg(verus_keep_ghost)]
    proof! {assert(encode.ensures((input,),encoded));}
    let data = encoded?;
    let bytes = data.as_slice();
    let key = hash(bytes);
    #[cfg(verus_keep_ghost)]
    proof! {assert(hash.ensures((bytes,),key));}
    Ok(key)
}
