//! Keyword responses are built from the checked final snapshot, before
//! commit. Each serialization step can fail without producing a response.
#[cfg(verus_keep_ghost)]
use super::{
    graph,
    rulebook::{Contents, Text, contents, group},
    ruleflow, rulequery, sql,
};
use super::{
    rulebook::{self as book, Row, Rule},
    topics,
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize))]
pub struct Lists<V> {
    pub global: V,
    pub member: V,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Serialize))]
pub struct Response<V> {
    pub member_id: Option<String>,
    pub keywords: Lists<V>,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn visible(s:Seq<Row>,owner:i64)->bool {
        owner>=0 && forall|i:int|0<=i<s.len() ==> (#[trigger] s[i]).owner==0 || s[i].owner==owner
    }

    pub open spec fn label(owner:i64,id:Option<String>)->bool {
        match id {None=>owner==0,Some(v)=>owner>0 && v@==graph::dec(owner as int)}
    }

    #[verifier::prophetic]
    pub open spec fn grouped<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>>(
        s:Seq<Row>,o:i64,encode:F,out:Result<Option<Lists<V>>,E>)->bool {
        if !visible(s,o) {out==Ok(None)} else {
            exists|g:Vec<&'a Rule>,a:Result<V,E>| g@==group(s,s.len(),0) &&
                #[trigger] encode.ensures((g,),a) && match a {
                    Err(e)=>out==Err(e),
                    Ok(global)=>exists|l:Vec<&'a Rule>,b:Result<V,E>|
                        l@==if o==0 {seq![]} else {group(s,s.len(),o)} &&
                        g.len()+l.len()==s.len() && #[trigger] encode.ensures((l,),b) &&
                        out==match b {
                            Err(e)=>Err(e),
                            Ok(member)=>Ok(Some(Lists{global,member})),
                        },
                }
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|rules:Vec<&'a Rule>| #[trigger] encode.requires((rules,)),
    ensures grouped(rows@,owner,encode,out),out==Ok(None) <==> !visible(rows@,owner)))]
pub fn lists<'a, V, E, F>(rows: &'a [Row], owner: i64, encode: F) -> Result<Option<Lists<V>>, E>
where
    F: Fn(Vec<&'a Rule>) -> Result<V, E>,
{
    let Some((g, l)) = book::groups(rows, owner) else {
        return Ok(None);
    };
    let first = encode(g);
    #[cfg(verus_keep_ghost)]
    proof! {assert(encode.ensures((g,),first));}
    let global = first?;
    let second = encode(l);
    #[cfg(verus_keep_ghost)]
    proof! {assert(encode.ensures((l,),second));}
    let member = second?;
    Ok(Some(Lists { global, member }))
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn pair<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>>(
        s:Seq<Row>,o:i64,encode:F,p:Lists<V>)->bool {
        exists|g:Vec<&'a Rule>,l:Vec<&'a Rule>| g@==group(s,s.len(),0) &&
            l@==if o==0 {seq![]} else {group(s,s.len(),o)} &&
            g.len()+l.len()==s.len() && #[trigger] encode.ensures((g,),Ok(p.global)) &&
            #[trigger] encode.ensures((l,),Ok(p.member))
    }

    #[verifier::prophetic]
    pub open spec fn standalone<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Lists<V>)->Result<V,E>>(
        s:Seq<Row>,o:i64,encode:F,assemble:A,out:Result<Option<V>,E>)->bool {
        exists|groups:Result<Option<Lists<V>>,E>| #[trigger] grouped(s,o,encode,groups) &&
            match groups {
                Err(e)=>out==Err(e),
                Ok(None)=>out==Ok(None),
                Ok(Some(p))=>exists|r:Result<V,E>| #[trigger] assemble.ensures((p,),r) &&
                    out==match r {Err(e)=>Err(e),Ok(data)=>Ok(Some(data))},
            }
    }

    pub proof fn independent_list<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Lists<V>)->Result<V,E>>(
        s:Seq<Row>,o:i64,encode:F,assemble:A,out:Result<Option<V>,E>)
        requires standalone(s,o,encode,assemble,out),visible(s,o),lists_encoded(s,o,encode),
            forall|p:Lists<V>,e:E| pair(s,o,encode,p) ==> !#[trigger] assemble.ensures((p,),Err(e))
        ensures exists|p:Lists<V>,v:V| out==Ok(Some(v)) && pair(s,o,encode,p) &&
            #[trigger] assemble.ensures((p,),Ok(v))
    {
        let groups=choose|x:Result<Option<Lists<V>>,E>| #[trigger] grouped(s,o,encode,x) &&
            match x {
                Err(e)=>out==Err(e),
                Ok(None)=>out==Ok(None),
                Ok(Some(p))=>exists|r:Result<V,E>| #[trigger] assemble.ensures((p,),r) &&
                    out==match r {Err(e)=>Err(e),Ok(data)=>Ok(Some(data))},
            };
        assert(groups.is_ok() && groups!=Ok(None));
        if let Ok(Some(p))=groups {
            obtained_pair(s,o,encode,p);
            let value=choose|r:Result<V,E>| #[trigger] assemble.ensures((p,),r) &&
                out==match r {Err(e)=>Err(e),Ok(data)=>Ok(Some(data))};
            assert(value.is_ok());
            if let Ok(v)=value {
                assert(out==Ok(Some(v)));
                assert(assemble.ensures((p,),Ok(v)));
                assert(exists|x:Lists<V>,y:V| out==Ok(Some(y)) && pair(s,o,encode,x) &&
                    #[trigger] assemble.ensures((x,),Ok(y)));
            }
        }
    }
}

// The independent list has no member_id wrapper and no text response.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|rules:Vec<&'a Rule>| #[trigger] encode.requires((rules,)),
    forall|p:Lists<V>| #[trigger] assemble.requires((p,)),
    ensures standalone(rows@,owner,encode,assemble,out),
        out==Ok(None) <==> !visible(rows@,owner)))]
pub fn listing<'a, V, E, F, A>(
    rows: &'a [Row],
    owner: i64,
    encode: F,
    assemble: A,
) -> Result<Option<V>, E>
where
    F: Fn(Vec<&'a Rule>) -> Result<V, E>,
    A: FnOnce(Lists<V>) -> Result<V, E>,
{
    let groups = lists(rows, owner, encode);
    let Some(pair) = groups? else {
        return Ok(None);
    };
    let result = assemble(pair);
    #[cfg(verus_keep_ghost)]
    proof! {assert(assemble.ensures((pair,),result));}
    Ok(Some(result?))
}

#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn rendered<V,E,A:FnOnce(Response<V>)->Result<V,E>,P:FnOnce(&V)->Result<String,E>>(
        o:i64,lists:Result<Option<Lists<V>>,E>,assemble:A,pretty:P,
        out:Result<Option<(V,String)>,E>)->bool {
        match lists {
            Err(e)=>out==Err(e),
            Ok(None)=>out==Ok(None),
            Ok(Some(pair))=>exists|input:Response<V>,a:Result<V,E>|
                input.keywords==pair && label(o,input.member_id) &&
                #[trigger] assemble.ensures((input,),a) && match a {
                    Err(e)=>out==Err(e),
                    Ok(data)=>exists|text:Result<String,E>| #[trigger] pretty.ensures((&data,),text) &&
                        out==match text {Err(e)=>Err(e),Ok(s)=>Ok(Some((data,s)))},
                },
        }
    }

    // Successful encoding of the two rule lists is separate from the
    // enclosing object's serialization and from formatting its text.
    #[verifier::prophetic]
    pub open spec fn lists_encoded<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>>(
        s:Seq<Row>,owner:i64,encode:F)->bool {
        forall|v:Vec<&'a Rule>,e:E| (v@==group(s,s.len(),0) ||
            v@==if owner==0 {seq![]} else {group(s,s.len(),owner)}) ==>
            !#[trigger] encode.ensures((v,),Err(e))
    }

    #[verifier::prophetic]
    pub open spec fn object<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>>(
        s:Seq<Row>,o:i64,encode:F,input:Response<V>)->bool {
        &&& label(o,input.member_id)
        &&& exists|g:Vec<&'a Rule>,l:Vec<&'a Rule>| g@==group(s,s.len(),0) &&
            l@==if o==0 {seq![]} else {group(s,s.len(),o)} && g.len()+l.len()==s.len() &&
            #[trigger] encode.ensures((g,),Ok(input.keywords.global)) &&
            #[trigger] encode.ensures((l,),Ok(input.keywords.member))
    }

    #[verifier::prophetic]
    pub open spec fn printed<V,E,P:FnOnce(&V)->Result<String,E>>(pretty:P,data:Result<V,E>,
        out:Result<Option<(V,String)>,E>)->bool {
        match data {
            Err(e)=>out==Err(e),
            Ok(v)=>exists|text:Result<String,E>| #[trigger] pretty.ensures((&v,),text) &&
                out==match text {Err(e)=>Err(e),Ok(s)=>Ok(Some((v,s)))},
        }
    }

    pub proof fn projection<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Response<V>)->Result<V,E>,P:FnOnce(&V)->Result<String,E>>(
        s:Seq<Row>,o:i64,encode:F,assemble:A,pretty:P,values:Result<Option<Lists<V>>,E>,
        out:Result<Option<(V,String)>,E>)
        requires visible(s,o),grouped(s,o,encode,values),lists_encoded(s,o,encode),
            rendered(o,values,assemble,pretty,out)
        ensures exists|input:Response<V>,a:Result<V,E>| object(s,o,encode,input) &&
            #[trigger] assemble.ensures((input,),a) && printed(pretty,a,out)
    {
        assert(values.is_ok() && values!=Ok(None));
        if let Ok(Some(pair))=values {
            obtained_pair(s,o,encode,pair);
            let (input,a)=choose|input:Response<V>,a:Result<V,E>|
                input.keywords==pair && label(o,input.member_id) &&
                #[trigger] assemble.ensures((input,),a) && match a {
                    Err(e)=>out==Err(e),
                    Ok(data)=>exists|text:Result<String,E>| #[trigger] pretty.ensures((&data,),text) &&
                        out==match text {Err(e)=>Err(e),Ok(s)=>Ok(Some((data,s)))},
                };
            assert(object(s,o,encode,input));
            assert(printed(pretty,a,out));
        }
    }

    proof fn obtained_pair<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>>(
        s:Seq<Row>,o:i64,encode:F,p:Lists<V>)
        requires visible(s,o),grouped(s,o,encode,Ok(Some(p))),lists_encoded(s,o,encode)
        ensures pair(s,o,encode,p)
    {
        let values=Ok::<Option<Lists<V>>,E>(Some(p));
        let (g,global)=choose|g:Vec<&'a Rule>,a:Result<V,E>| g@==group(s,s.len(),0) &&
            #[trigger] encode.ensures((g,),a) && match a {
                Err(e)=>values==Err(e),
                Ok(v)=>exists|l:Vec<&'a Rule>,b:Result<V,E>|
                    l@==if o==0 {seq![]} else {group(s,s.len(),o)} &&
                    g.len()+l.len()==s.len() && #[trigger] encode.ensures((l,),b) &&
                    values==match b {
                        Err(e)=>Err(e),
                        Ok(member)=>Ok(Some(Lists{global:v,member})),
                    },
            };
        let (l,local)=choose|l:Vec<&'a Rule>,b:Result<V,E>|
            l@==if o==0 {seq![]} else {group(s,s.len(),o)} &&
            g.len()+l.len()==s.len() && #[trigger] encode.ensures((l,),b) &&
            global==Ok(p.global) && b==Ok(p.member);
        assert(encode.ensures((g,),Ok(p.global)));
        assert(encode.ensures((l,),Ok(p.member)));
    }

    pub proof fn first_lists<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>>(
        s:Seq<Row>,o:i64,encode:F,input:Response<V>)
        requires s.len()==1,s[0].owner==o,o>=0,object(s,o,encode,input)
        ensures label(o,input.member_id),
            exists|g:Vec<&'a Rule>,l:Vec<&'a Rule>|
                (if o==0 {g@==seq![&s[0].rule] && l@==seq![]}
                    else {g@==seq![] && l@==seq![&s[0].rule]}) &&
                #[trigger] encode.ensures((g,),Ok(input.keywords.global)) &&
                #[trigger] encode.ensures((l,),Ok(input.keywords.member))
    {
        reveal_with_fuel(group,2);
        assert(seq![&s[0].rule] =~= Seq::<&Rule>::empty().push(&s[0].rule));
        if o==0 {assert(group(s,s.len(),0)==seq![&s[0].rule]);}
        else {assert(group(s,s.len(),o)==seq![&s[0].rule]);}
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|rules:Vec<&'a Rule>| #[trigger] encode.requires((rules,)),
    forall|obj:Response<V>| #[trigger] assemble.requires((obj,)),
    forall|v:&V| #[trigger] pretty.requires((v,)),
    ensures out==Ok(None) <==> !visible(rows@,owner),
        exists|values:Result<Option<Lists<V>>,E>| #[trigger] grouped(rows@,owner,encode,values)
            && rendered(owner,values,assemble,pretty,out)))]
pub fn render<'a, V, E, F, A, P>(
    rows: &'a [Row],
    owner: i64,
    encode: F,
    assemble: A,
    pretty: P,
) -> Result<Option<(V, String)>, E>
where
    F: Fn(Vec<&'a Rule>) -> Result<V, E>,
    A: FnOnce(Response<V>) -> Result<V, E>,
    P: FnOnce(&V) -> Result<String, E>,
{
    let values = lists(rows, owner, encode);
    let Some(keywords) = values? else {
        return Ok(None);
    };
    let input = Response {
        member_id: topics::member_id(owner),
        keywords,
    };
    let assembled = assemble(input);
    #[cfg(verus_keep_ghost)]
    proof! {assert(label(owner,input.member_id));assert(assemble.ensures((input,),assembled));}
    let data = assembled?;
    let display = pretty(&data);
    #[cfg(verus_keep_ghost)]
    proof! {assert(pretty.ensures((&data,),display));}
    Ok(Some((data, display?)))
}

// The application adds its diagnostic for an invalid scope and converts
// serializer errors to the application's error type. Neither can be
// substituted for a successfully formatted pair.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|e:E| #[trigger] convert.requires((e,)),
    invalid.requires(()),
    ensures match data {
        Err(e)=>match out {Err(cause)=>convert.ensures((e,),cause),_=>false},
        Ok(None)=>match out {Err(cause)=>invalid.ensures((),cause),_=>false},
        Ok(Some(value))=>out==Ok(value),
    }))]
pub fn required<T, E, H, C, B>(data: Result<Option<T>, E>, convert: C, invalid: B) -> Result<T, H>
where
    C: FnOnce(E) -> H,
    B: FnOnce() -> H,
{
    match data {
        Err(error) => Err(convert(error)),
        Ok(None) => Err(invalid()),
        Ok(Some(value)) => Ok(value),
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    // Restrict each successful-encoding condition to this projection
    // and, for formatting, to the Value made from this very object.
    #[verifier::prophetic]
    pub open spec fn encodable<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Response<V>)->Result<V,E>,P:FnOnce(&V)->Result<String,E>>(
        s:Seq<Row>,o:i64,encode:F,assemble:A,pretty:P)->bool {
        forall|input:Response<V>,data:Result<V,E>| object(s,o,encode,input) &&
            #[trigger] assemble.ensures((input,),data) ==> match data {
                Err(_)=>false,
                Ok(v)=>forall|e:E| !#[trigger] pretty.ensures((&v,),Err(e)),
            }
    }

    #[verifier::prophetic]
    pub open spec fn display<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Response<V>)->Result<V,E>,P:FnOnce(&V)->Result<String,E>>(
        s:Seq<Row>,o:i64,encode:F,assemble:A,pretty:P,value:(V,String))->bool {
        &&& exists|input:Response<V>| object(s,o,encode,input) &&
            #[trigger] assemble.ensures((input,),Ok(value.0))
        &&& pretty.ensures((&value.0,),Ok(value.1))
    }

    // The relation below records what render and required observed,
    // without requiring any of the three encoders to succeed.
    #[verifier::prophetic]
    pub open spec fn response<'a,V,E,H,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Response<V>)->Result<V,E>,P:FnOnce(&V)->Result<String,E>>(
        s:Seq<Row>,o:i64,encode:F,assemble:A,pretty:P,result:Result<(V,String),H>)->bool {
        exists|lists:Result<Option<Lists<V>>,E>,out:Result<Option<(V,String)>,E>|
            grouped(s,o,encode,lists) && #[trigger] rendered(o,lists,assemble,pretty,out) &&
            match out {Ok(Some(v))=>result==Ok(v),_=>result.is_err()}
    }

    pub proof fn encoded<'a,V,E,H,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Response<V>)->Result<V,E>,P:FnOnce(&V)->Result<String,E>>(
        s:Seq<Row>,o:i64,encode:F,assemble:A,pretty:P,result:Result<(V,String),H>)
        requires visible(s,o),lists_encoded(s,o,encode),encodable(s,o,encode,assemble,pretty),
            response(s,o,encode,assemble,pretty,result)
        ensures match result {Ok(v)=>display(s,o,encode,assemble,pretty,v),_=>false}
    {
        let (lists,out)=choose|l:Result<Option<Lists<V>>,E>,r:Result<Option<(V,String)>,E>|
            grouped(s,o,encode,l) && #[trigger] rendered(o,l,assemble,pretty,r) &&
            match r {Ok(Some(v))=>result==Ok(v),_=>result.is_err()};
        projection(s,o,encode,assemble,pretty,lists,out);
        let (input,data)=choose|input:Response<V>,a:Result<V,E>| object(s,o,encode,input) &&
            #[trigger] assemble.ensures((input,),a) && printed(pretty,a,out);
        assert(data.is_ok());
        if let Ok(value)=data {
            assert forall|err:E| !#[trigger] pretty.ensures((&value,),Err(err)) by {}
            assert(assemble.ensures((input,),Ok(value)));
        }
    }

    pub proof fn committed<'a,T,V,E,H,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Response<V>)->Result<V,E>,P:FnOnce(&V)->Result<String,E>,
        G:FnOnce(i64,&[Row])->Result<(V,String),H>,C:FnOnce(T)->Result<(),H>>(
        tx:T,rows:Vec<Row>,o:i64,encode:F,assemble:A,pretty:P,project:G,commit:C,
        out:Result<(V,String),ruleflow::Fault<H>>)
        requires visible(rows@,o),lists_encoded(rows@,o,encode),
            encodable(rows@,o,encode,assemble,pretty),
            ruleflow::closed(tx,o,Ok(rows),project,commit,out),
            forall|s:&[Row],r:Result<(V,String),H>| s@==rows@ &&
                #[trigger] project.ensures((o,s),r) ==> response(s@,o,encode,assemble,pretty,r),
            forall|e:H| !#[trigger] commit.ensures((tx,),Err(e))
        ensures commit.ensures((tx,),Ok(())),match out {
            Ok(pair)=>display(rows@,o,encode,assemble,pretty,pair) &&
                exists|view:&[Row]| view@==rows@ && #[trigger] project.ensures((o,view),Ok(pair)),
            _=>false,
        }
    {
        assert forall|s:&[Row],r:Result<(V,String),H>| s@==rows@ &&
            #[trigger] project.ensures((o,s),r) implies match r {
                Ok(v)=>display(s@,o,encode,assemble,pretty,v),
                _=>false,
            } by {encoded(s@,o,encode,assemble,pretty,r);}
        let (view,r)=choose|s:&[Row],r:Result<(V,String),H>| s@==rows@ &&
            #[trigger] project.ensures((o,s),r) && match r {
                Err(e)=>out==Err(ruleflow::Fault::Driver(e)),
                Ok(value)=>exists|end:Result<(),H>| #[trigger] commit.ensures((tx,),end)
                    && match end {
                        Err(e)=>out==Err(ruleflow::Fault::Driver(e)),
                        Ok(())=>out==Ok(value),
                    },
            };
        assert(r.is_ok());
        if let Ok(value)=r {
            let end=choose|end:Result<(),H>| #[trigger] commit.ensures((tx,),end) &&
                match end {
                    Err(e)=>out==Err(ruleflow::Fault::Driver(e)),
                    Ok(())=>out==Ok(value),
                };
            match end {
                Err(e)=>{assert(commit.ensures((tx,),Err(e)));},
                Ok(unit)=>{assert(unit =~= ());},
            }
            assert(project.ensures((o,view),Ok(value)));
            assert(display(rows@,o,encode,assemble,pretty,value));
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|rules:Vec<&'a Rule>| #[trigger] encode.requires((rules,)),
    forall|obj:Response<V>| #[trigger] assemble.requires((obj,)),
    forall|v:&V| #[trigger] pretty.requires((v,)),
    forall|e:E| #[trigger] convert.requires((e,)),invalid.requires(()),
    ensures response(rows@,owner,encode,assemble,pretty,out),
        visible(rows@,owner) && lists_encoded(rows@,owner,encode)
        && encodable(rows@,owner,encode,assemble,pretty) ==>
            match out {Ok(v)=>display(rows@,owner,encode,assemble,pretty,v),_=>false}))]
pub fn prepare<'a, V, E, H, F, A, P, C, B>(
    rows: &'a [Row],
    owner: i64,
    encode: F,
    assemble: A,
    pretty: P,
    convert: C,
    invalid: B,
) -> Result<(V, String), H>
where
    F: Fn(Vec<&'a Rule>) -> Result<V, E>,
    A: FnOnce(Response<V>) -> Result<V, E>,
    P: FnOnce(&V) -> Result<String, E>,
    C: FnOnce(E) -> H,
    B: FnOnce() -> H,
{
    let data = render(rows, owner, encode, assemble, pretty);
    let out = required(data, convert, invalid);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(response(rows@,owner,encode,assemble,pretty,out));
        if visible(rows@,owner) && lists_encoded(rows@,owner,encode)
            && encodable(rows@,owner,encode,assemble,pretty) {
            encoded(rows@,owner,encode,assemble,pretty,out);
        }
    }
    out
}

#[cfg(verus_keep_ghost)]
verus! {
    // This describes completed calls. The OS and the Rust output sink
    // are not part of the verifier's model of a returned Result.
    #[verifier::prophetic]
    pub open spec fn delivered<V,E,B:FnOnce()->bool,W:FnOnce(String),J:FnOnce(V)->O,O>(
        saved:Result<(V,String),E>,enabled:B,line:W,put:J,out:Result<O,E>)->bool {
        match saved {
            Err(e)=>out==Err(e),
            Ok((data,text))=>match out {
                Err(_)=>false,
                Ok(value)=>put.ensures((data,),value) &&
                    (enabled.ensures((),true) ||
                        (enabled.ensures((),false) && line.ensures((text,),()))),
            },
        }
    }

    // Tie a completed text delivery to the very pair returned by save.
    // There is no condition on other rows, encodings or output channels.
    pub proof fn committed_text<'a,T,V,E,H,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Response<V>)->Result<V,E>,P:FnOnce(&V)->Result<String,E>,
        G:FnOnce(i64,&[Row])->Result<(V,String),H>,C:FnOnce(T)->Result<(),H>,
        B:FnOnce()->bool,W:FnOnce(String),J:FnOnce(V)>(
        tx:T,rows:Vec<Row>,o:i64,encode:F,assemble:A,pretty:P,project:G,commit:C,
        saved:Result<(V,String),ruleflow::Fault<H>>,enabled:B,line:W,put:J,
        out:Result<(),ruleflow::Fault<H>>)
        requires visible(rows@,o),lists_encoded(rows@,o,encode),
            encodable(rows@,o,encode,assemble,pretty),
            ruleflow::closed(tx,o,Ok(rows),project,commit,saved),
            forall|s:&[Row],r:Result<(V,String),H>| s@==rows@ &&
                #[trigger] project.ensures((o,s),r) ==> response(s@,o,encode,assemble,pretty,r),
            forall|e:H| !#[trigger] commit.ensures((tx,),Err(e)),
            !enabled.ensures((),true),delivered(saved,enabled,line,put,out)
        ensures out==Ok(()),commit.ensures((tx,),Ok(())),enabled.ensures((),false),
            match saved {
                Ok((data,text))=>line.ensures((text,),()) && put.ensures((data,),()) &&
                    pretty.ensures((&data,),Ok(text)) &&
                    exists|input:Response<V>| object(rows@,o,encode,input) &&
                        #[trigger] assemble.ensures((input,),Ok(data)),
                _=>false,
            }
    {
        committed(tx,rows,o,encode,assemble,pretty,project,commit,saved);
        if let Ok(unit)=out {assert(unit =~= ());}
    }
}

// Keep the two accesses to the reply state in their original order.
// Neither callback is reached on a failed save.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    enabled.requires(()),
    forall|s:String| #[trigger] line.requires((s,)),
    forall|v:V| #[trigger] put.requires((v,)),
    ensures delivered(saved,enabled,line,put,out)))]
pub fn deliver<V, E, B, W, J, O>(
    saved: Result<(V, String), E>,
    enabled: B,
    line: W,
    put: J,
) -> Result<O, E>
where
    B: FnOnce() -> bool,
    W: FnOnce(String),
    J: FnOnce(V) -> O,
{
    let (data, text) = saved?;
    let structured = enabled();
    #[cfg(verus_keep_ghost)]
    proof! {assert(enabled.ensures((),structured));}
    if !structured {
        line(text);
        #[cfg(verus_keep_ghost)]
        proof! {assert(line.ensures((text,),()));}
    }
    let value = put(data);
    #[cfg(verus_keep_ghost)]
    proof! {assert(put.ensures((data,),value));}
    Ok(value)
}

#[cfg(verus_keep_ghost)]
verus! {
    // Project only the declared Rule fields, in their SQL order. This
    // equality remains meaningful across independently allocated reads.
    pub open spec fn series(v:Seq<&Rule>)->Seq<Contents> {
        v.map_values(|r:&Rule|contents(*r))
    }
    pub open spec fn column(s:Seq<Row>,n:nat,o:i64)->Seq<Contents> {
        series(group(s,n,o))
    }
    proof fn append(s:Seq<Row>,n:nat,o:i64)
        requires n<s.len()
        ensures column(s,n+1,o)==if s[n as int].owner==o {
            column(s,n,o).push(contents(s[n as int].rule))
        } else {column(s,n,o)}
    {
        let a=group(s,n,o);
        if s[n as int].owner==o {
            assert(group(s,n+1,o)==a.push(&s[n as int].rule));
            assert(series(a.push(&s[n as int].rule)) =~= series(a).push(contents(s[n as int].rule)));
        }
    }
    proof fn same_column(a:Seq<Row>,b:Seq<Row>,n:nat,o:i64)
        requires n<=a.len(),n<=b.len(),
            forall|i:int|0<=i<n ==> #[trigger] book::image(a[i])==#[trigger] book::image(b[i])
        ensures column(a,n,o)==column(b,n,o)
        decreases n
    {
        if n==0 {return;}
        let i=(n-1) as nat;
        same_column(a,b,i,o);
        assert(book::image(a[i as int])==book::image(b[i as int]));
        append(a,i,o);
        append(b,i,o);
    }
    proof fn prefix(s:Seq<Row>,o:i64)
        requires s.len()>0
        ensures column(s,s.len(),o)==if s.last().owner==o {
            column(s.drop_last(),s.drop_last().len(),o).push(contents(s.last().rule))
        } else {column(s.drop_last(),s.drop_last().len(),o)}
    {
        let a=s.drop_last();
        assert forall|i:int|0<=i<a.len() implies
            #[trigger] book::image(a[i])==#[trigger] book::image(s[i]) by {assert(a[i]==s[i]);}
        same_column(a,s,a.len(),o);
        append(s,a.len(),o);
    }
    proof fn selected_column(p:sql::Plan,table:Seq<Row>,o:i64,scope:i64)
        requires rulequery::statement(p,o),scope==0 || scope==o
        ensures column(rulequery::view(p,table),rulequery::view(p,table).len(),scope)==
            column(table,table.len(),scope)
        decreases table.len()
    {
        if table.len()==0 {return;}
        let a=table.drop_last();
        let rows=rulequery::view(p,table);
        let tail=table.last();
        selected_column(p,a,o,scope);
        prefix(table,scope);
        if rulequery::visible(p,tail.owner) {
            assert(rows==rulequery::view(p,a).push(tail));
            assert(rows.drop_last() =~= rulequery::view(p,a));
            assert(rows.last()==tail);
            prefix(rows,scope);
        } else {assert(tail.owner!=scope);}
    }
    pub proof fn ordered_lists<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>>(
        p:sql::Plan,o:i64,table:Seq<Row>,rows:Seq<Row>,encode:F,input:Lists<V>)
        requires o>=0,rulequery::statement(p,o),rulequery::same_rows(rulequery::view(p,table),rows),
            pair(rows,o,encode,input)
        ensures exists|g:Vec<&'a Rule>,l:Vec<&'a Rule>|
            series(g@)==column(table,table.len(),0) &&
            series(l@)==(if o==0 {seq![]} else {column(table,table.len(),o)}) &&
            #[trigger] encode.ensures((g,),Ok(input.global)) &&
            #[trigger] encode.ensures((l,),Ok(input.member))
    {
        let view=rulequery::view(p,table);
        let (g,l)=choose|g:Vec<&'a Rule>,l:Vec<&'a Rule>| g@==group(rows,rows.len(),0) &&
            l@==if o==0 {seq![]} else {group(rows,rows.len(),o)} &&
            g.len()+l.len()==rows.len() && #[trigger] encode.ensures((g,),Ok(input.global)) &&
            #[trigger] encode.ensures((l,),Ok(input.member));
        selected_column(p,table,o,0);
        selected_column(p,table,o,o);
        same_column(view,rows,rows.len(),0);
        same_column(view,rows,rows.len(),o);
        if o==0 {assert(series(l@) =~= seq![]);}
    }

    // The named, typed part of a serialized Lists object. The three
    // fields used here are pinned to the actual declarations by the
    // Rust syntax checks. Only array and term projections are needed.
    pub open spec fn arrays(g:Seq<&Rule>,l:Seq<&Rule>)->Lists<Seq<Contents>> {
        Lists{global:series(g),member:series(l)}
    }
    pub open spec fn array(x:Lists<Seq<Contents>>,name:Text)->Option<Seq<Contents>> {
        if name=="global"@ {Some(x.global)} else if name=="member"@ {Some(x.member)} else {None}
    }
    pub open spec fn term_at(x:Lists<Seq<Contents>>,name:Text,i:nat,key:Text)->Option<Text> {
        match array(x,name) {
            Some(v) if i<v.len() && key=="term"@=>Some(v[i as int].0),
            _=>None,
        }
    }

    // Expose the exact two encoder inputs, their two results, and the
    // assembler input and result. No domain assumption about other JSON.
    pub proof fn list_arguments<'a,V,E,F:Fn(Vec<&'a Rule>)->Result<V,E>,
        A:FnOnce(Lists<V>)->Result<V,E>>(
        p:sql::Plan,o:i64,table:Seq<Row>,rows:Seq<Row>,encode:F,assemble:A,out:Result<Option<V>,E>)
        requires o>=0,rulequery::statement(p,o),rulequery::same_rows(rulequery::view(p,table),rows),
            visible(rows,o),standalone(rows,o,encode,assemble,out),lists_encoded(rows,o,encode),
            forall|x:Lists<V>,e:E| pair(rows,o,encode,x) ==> !#[trigger] assemble.ensures((x,),Err(e))
        ensures exists|g:Vec<&'a Rule>,l:Vec<&'a Rule>,x:Lists<V>,v:V| out==Ok(Some(v)) &&
            #[trigger] encode.ensures((g,),Ok(x.global)) && #[trigger] encode.ensures((l,),Ok(x.member)) &&
            #[trigger] assemble.ensures((x,),Ok(v)) &&
            array(arrays(g@,l@),"global"@)==Some(column(table,table.len(),0)) &&
            array(arrays(g@,l@),"member"@)==Some(if o==0 {seq![]} else {column(table,table.len(),o)}) &&
            (forall|i:nat|o>0 && i<column(table,table.len(),o).len() ==>
                #[trigger] term_at(arrays(g@,l@),"member"@,i,"term"@)==Some(column(table,table.len(),o)[i as int].0))
    {
        independent_list(rows,o,encode,assemble,out);
        let (x,v)=choose|x:Lists<V>,v:V| out==Ok(Some(v)) && pair(rows,o,encode,x) &&
            #[trigger] assemble.ensures((x,),Ok(v));
        ordered_lists(p,o,table,rows,encode,x);
        let (g,l)=choose|g:Vec<&'a Rule>,l:Vec<&'a Rule>|
            series(g@)==column(table,table.len(),0) &&
            series(l@)==(if o==0 {seq![]} else {column(table,table.len(),o)}) &&
            #[trigger] encode.ensures((g,),Ok(x.global)) &&
            #[trigger] encode.ensures((l,),Ok(x.member));
        reveal_strlit("global");
        reveal_strlit("member");
        assert("global"@[0]!="member"@[0]);
        assert(array(arrays(g@,l@),"member"@)==Some(series(l@)));
        assert forall|i:nat|o>0 && i<column(table,table.len(),o).len() implies
            #[trigger] term_at(arrays(g@,l@),"member"@,i,"term"@)==Some(column(table,table.len(),o)[i as int].0) by {}
    }

    pub proof fn first_word_columns(table:Seq<Row>,o:i64,s:Text,m:book::Mapping,p:sql::Plan)
        requires o>0,table.len()==1,book::image(table[0])==ruleflow::word(o,s,m),
            rulequery::statement(p,o)
        ensures rulequery::view(p,table)==table,
            rulequery::tracks(table,Set::empty().insert(ruleflow::word(o,s,m)),1),
            column(table,table.len(),o)==seq![(s,None,seq![],seq![],seq![])],
            column(table,table.len(),0)==seq![]
    {
        let empty=Seq::<Row>::empty();
        rulequery::start();
        assert(empty+empty =~= empty);
        assert(empty+seq![table[0]]+empty =~= table);
        rulequery::track_insert(empty,table[0],empty,Set::empty(),0);
        rulequery::all_visible(p,o,table);
        append(table,0,o);
        append(table,0,0);
        assert(column(table,0,o) =~= seq![]);
        assert(column(table,0,0) =~= seq![]);
    }

    pub proof fn scope_columns(table:Seq<Row>,o:i64,other:i64,g:Text,s:Text,m:book::Mapping)
        requires o>0,other>0,other!=o,rulequery::tracks(table,ruleflow::scoped_words(o,g,s,m),2)
        ensures column(table,table.len(),o)==seq![ruleflow::word(o,s,m).2],
            column(table,table.len(),o)[0].0==s,
            column(table,table.len(),other)==seq![],
            column(table,table.len(),0)==seq![ruleflow::word(0,g,m).2]
    {
        let a=ruleflow::word(o,s,m);
        let b=ruleflow::word(0,g,m);
        let items=ruleflow::scoped_words(o,g,s,m);
        assert(items.contains(a) && items.contains(b));
        let i=choose|i:int| #[trigger] rulequery::at_key(table,a,i);
        let j=choose|j:int| #[trigger] rulequery::at_key(table,b,j);
        assert(i!=j);
        if i==0 {assert(j==1);} else {assert(i==1 && j==0);}
        append(table,0,o);append(table,1,o);
        append(table,0,0);append(table,1,0);
        append(table,0,other);append(table,1,other);
        assert(column(table,0,o) =~= seq![]);
        assert(column(table,0,0) =~= seq![]);
        assert(column(table,0,other) =~= seq![]);
    }
}
