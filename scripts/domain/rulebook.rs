//! Keyword ledger. Keep each original spelling alongside its storage key.
//! Both the live application and the proof entry point use this declaration.
use super::{fields, signals, sql, topics};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[cfg_attr(not(verus_keep_ghost), derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(not(verus_keep_ghost), serde(deny_unknown_fields))]
pub struct Rule {
    pub term: String,
    #[cfg_attr(
        not(verus_keep_ghost),
        serde(default, skip_serializing_if = "Option::is_none")
    )]
    pub person_id: Option<i64>,
    #[cfg_attr(not(verus_keep_ghost), serde(default))]
    pub meaning: String,
    #[cfg_attr(not(verus_keep_ghost), serde(default))]
    pub aliases: Vec<String>,
    #[cfg_attr(not(verus_keep_ghost), serde(default))]
    pub context: Vec<String>,
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r.term@==term@,r.person_id==person,
    r.meaning@.len()==0,r.aliases@.len()==0,r.context@.len()==0))]
pub fn plain(term: &str, person: Option<i64>) -> Rule {
    Rule {
        term: term.to_owned(),
        person_id: person,
        meaning: String::new(),
        aliases: Vec::new(),
        context: Vec::new(),
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn simple(s:Seq<char>)->bool {
        forall|j:int|0<=j<s.len() ==> #[trigger] signals::direct(s[j])
    }
    pub open spec fn control(c:char)->bool {
        (c as int)<32 || 127<=c as int<=159
    }
    pub open spec fn clean(s:Seq<char>)->bool {
        &&& s.len()>0
        &&& !fields::space(s[0] as int) && !fields::space(s.last() as int)
        &&& forall|j:int|0<=j<s.len() ==> !#[trigger] control(s[j])
    }
    pub open spec fn ordinary(k:Seq<char>)->bool {
        k.len()>0 && !k.contains(':') && !k.contains(0 as char)
    }
    pub open spec fn canonical(s:Seq<char>,k:Seq<char>)->bool {
        clean(s) && ordinary(k) && (simple(s) ==> k==signals::stripped(s,s.len()))
    }
    pub open spec fn valid_direct(s:Seq<char>)->bool {
        clean(s) && ordinary(signals::stripped(s,s.len()))
    }
    #[verifier::prophetic]
    pub open spec fn emitted<F:Fn(char)->String>(lower:&F,c:char,piece:String,base:Seq<char>,out:Seq<char>)->bool {
        lower.ensures((c,),piece) && out==base+piece@
    }
    #[verifier::prophetic]
    pub open spec fn expanded<F:Fn(char)->String>(s:Seq<char>,n:nat,lower:&F,out:Seq<char>)->bool
        decreases n
    {
        if n==0 {out.len()==0} else {
            let c=s[n-1];
            if (c as int)<128 || '一'<=c<='鿿' {
                out.len()>0 && out.last()==c && expanded(s,(n-1) as nat,lower,out.drop_last())
            } else {
                exists|base:Seq<char>,piece:String|
                    expanded(s,(n-1) as nat,lower,base) &&
                    #[trigger] emitted(lower,c,piece,base,out)
            }
        }
    }
    #[verifier::prophetic]
    pub open spec fn observed<F:Fn(char)->String>(s:Seq<char>,lower:&F,out:String)->bool {
        let word=signals::stripped(s,s.len());
        expanded(word,word.len(),lower,out@)
    }

    // The map is arbitrary, including the length and order of each expansion.
    // Only the Cargo adapter for the agreed compiler instantiates it as A18.
    pub type Mapping = spec_fn(char)->Text;
    #[verifier::prophetic]
    pub open spec fn maps<F:Fn(char)->String>(lower:&F,m:Mapping)->bool {
        forall|c:char,p:String| !signals::direct(c) && #[trigger] lower.ensures((c,),p)
            ==> p@==m(c)
    }
    pub open spec fn spelling(s:Text,n:nat,m:Mapping)->Text
        decreases n
    {
        if n==0 { seq![] } else {
            let a=spelling(s,(n-1) as nat,m);
            let c=s[n-1];
            if signals::drop_char(c) { a }
            else if signals::direct(c) { a.push(signals::letter(c)) }
            else { a+m(c) }
        }
    }
    pub open spec fn norm(s:Text,m:Mapping)->Text {
        spelling(s,s.len(),m)
    }
    pub open spec fn usable(s:Text,m:Mapping)->bool {
        clean(s) && ordinary(norm(s,m))
    }

    pub open spec fn han(s:Text)->bool {
        s.len()>0 && forall|i:int|0<=i<s.len() ==> '一'<= #[trigger] s[i]<='鿿'
    }

    proof fn han_prefix(s:Text,n:nat,m:Mapping)
        requires han(s),n<=s.len()
        ensures spelling(s,n,m)==s.take(n as int)
        decreases n
    {
        if n==0 {assert(s.take(0) =~= seq![]);return;}
        han_prefix(s,(n-1) as nat,m);
        let c=s[n-1];
        reveal_strlit("，。！？：；、,.!?;:…“”‘’「」");
        let marks="，。！？：；、,.!?;:…“”‘’「」"@;
        assert forall|j:int|0<=j<marks.len() implies #[trigger] marks[j]!=c by {
            assert(0<=j<20);
        }
        assert(!signals::drop_char(c));
        assert(s.take(n-1).push(c) =~= s.take(n as int));
    }

    pub proof fn han_label(s:Text,m:Mapping)
        requires han(s)
        ensures usable(s,m),norm(s,m)==s
    {
        han_prefix(s,s.len(),m);
        assert(s.take(s.len() as int) =~= s);
        assert forall|i:int|0<=i<s.len() implies !#[trigger] control(s[i]) by {}
        assert(!fields::space(s[0] as int));
        assert(!fields::space(s[s.len()-1] as int));
        assert(!s.contains(':') && !s.contains(0 as char));
    }
    proof fn direct_spelling(s:Text,n:nat,m:Mapping)
        requires simple(s), n<=s.len()
        ensures signals::stripped(s,n)==spelling(s,n,m)
        decreases n
    {
        if n==0 {return;}
        direct_spelling(s,(n-1) as nat,m);
        assert(signals::direct(s[n-1]));
        reveal_with_fuel(signals::stripped,2);
        reveal_with_fuel(spelling,2);
    }
    // Induct on the original input, not on the number of emitted codepoints.
    proof fn expanded_spelling<F:Fn(char)->String>(s:Text,n:nat,lower:&F,out:Text,m:Mapping)
        requires n<=s.len(), maps(lower,m),
            expanded(signals::stripped(s,n),signals::stripped(s,n).len(),lower,out)
        ensures out==spelling(s,n,m)
        decreases n
    {
        if n==0 {assert(out =~= seq![]);return;}
        let c=s[n-1];
        let k=(n-1) as nat;
        let prev=signals::stripped(s,k);
        let all=signals::stripped(s,n);
        reveal_with_fuel(signals::stripped,2);
        reveal_with_fuel(spelling,2);
        if signals::drop_char(c) {
            expanded_spelling(s,k,lower,out,m);
            return;
        }
        assert(all==prev.push(signals::letter(c)));
        reveal_with_fuel(expanded,2);
        if signals::direct(c) {
            assert(expanded(all,prev.len(),lower,out.drop_last()));
            same_prefix(all,prev.len(),lower,out.drop_last());
            assert(all.take(prev.len() as int) =~= prev);
            expanded_spelling(s,k,lower,out.drop_last(),m);
            assert(out =~= out.drop_last().push(signals::letter(c)));
        } else {
            assert(signals::letter(c)==c);
            let (base,p)=choose|base:Text,p:String| expanded(all,prev.len(),lower,base) &&
                #[trigger] emitted(lower,c,p,base,out);
            assert(lower.ensures((c,),p));
            assert(p@==m(c));
            same_prefix(all,prev.len(),lower,base);
            assert(all.take(prev.len() as int) =~= prev);
            expanded_spelling(s,k,lower,base,m);
        }
    }
    proof fn same_prefix<F:Fn(char)->String>(s:Text,n:nat,lower:&F,out:Text)
        requires n<=s.len(),expanded(s,n,lower,out)
        ensures expanded(s.take(n as int),n,lower,out)
    {
        assert(s.take(n as int).take(n as int) =~= s.take(n as int));
        expansion_prefix(s,s.take(n as int),n,lower,out);
    }
    proof fn expansion_prefix<F:Fn(char)->String>(s:Text,t:Text,n:nat,lower:&F,out:Text)
        requires n<=s.len(),n<=t.len(),s.take(n as int)==t.take(n as int),expanded(s,n,lower,out)
        ensures expanded(t,n,lower,out)
        decreases n
    {
        if n==0 {return;}
        assert(s[n-1]==s.take(n as int)[n-1]);
        assert(t[n-1]==t.take(n as int)[n-1]);
        let c=s[n-1];
        let k=(n-1) as nat;
        assert(s.take(k as int) =~= s.take(n as int).take(k as int));
        assert(t.take(k as int) =~= t.take(n as int).take(k as int));
        reveal_with_fuel(expanded,2);
        if (c as int)<128 || '一'<=c<='鿿' {
            expansion_prefix(s,t,k,lower,out.drop_last());
        } else {
            let (base,p)=choose|base:Text,p:String| expanded(s,k,lower,base) &&
                #[trigger] emitted(lower,c,p,base,out);
            expansion_prefix(s,t,k,lower,base);
            assert(expanded(t,k,lower,base));
        }
    }
}

// Ask for one scalar's expansion only where the direct path is insufficient.
// Arbitrary observations are allowed. The storage key is guarded separately.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    ensures simple(s@) ==> r@==signals::stripped(s@,s@.len()),
        !simple(s@) ==> observed(s@,lower,r),
        forall|m:Mapping| #[trigger] maps(lower,m) ==> r@==norm(s@,m)))]
pub fn normalized<F: Fn(char) -> String>(s: &str, lower: &F) -> String {
    let (word, direct) = signals::strip(s);
    if direct {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies word@==norm(s@,m) by {
                direct_spelling(s@,s@.len(),m);
            }
        }
        return word;
    }
    let chars: Vec<char> = word.chars().collect();
    let mut result = String::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        forall|a:char| #[trigger] lower.requires((a,)),
        !simple(s@),chars@==signals::stripped(s@,s@.len()),
        i<=chars.len(),expanded(chars@,i as nat,lower,result@),
        decreases chars.len()-i))]
    while i < chars.len() {
        let c = chars[i];
        #[cfg(verus_keep_ghost)]
        let prev: Ghost<String> = verus_exec_expr!(Ghost(result));
        if (c as u32) < 128 || ('一'..='鿿').contains(&c) {
            result.push(c);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(result@.drop_last() =~= prev@@);
                reveal_with_fuel(expanded,2);
                assert(expanded(chars@,i as nat+1,lower,result@));
            }
        } else {
            let piece = lower(c);
            result.push_str(&piece);
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(lower.ensures((c,),piece));
                assert(result@==prev@@+piece@);
                assert(expanded(chars@,i as nat,lower,prev@@));
                assert(emitted(lower,c,piece,prev@@,result@));
                reveal_with_fuel(expanded,2);
                assert(expanded(chars@,i as nat+1,lower,result@));
            }
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|m:Mapping| #[trigger] maps(lower,m) implies result@==norm(s@,m) by {
            expanded_spelling(s@,s@.len(),lower,result@,m);
        }
    }
    result
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==clean(s@)))]
fn single_line(s: &str) -> bool {
    let chars: Vec<char> = s.chars().collect();
    if chars.is_empty()
        || fields::whitespace(chars[0])
        || fields::whitespace(chars[chars.len() - 1])
    {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        chars@==s@,i<=chars.len(),chars.len()>0,
        !fields::space(s@[0] as int),!fields::space(s@.last() as int),
        forall|j:int|0<=j<i ==> !#[trigger] control(s@[j]), decreases chars.len()-i))]
    while i < chars.len() {
        let n = chars[i] as u32;
        if n < 32 || (127..=159).contains(&n) {
            #[cfg(verus_keep_ghost)]
            proof! {assert(control(s@[i as int]));}
            return false;
        }
        i += 1;
    }
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==ordinary(k@)))]
fn ordinary_key(k: &str) -> bool {
    let chars: Vec<char> = k.chars().collect();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant chars@==k@,i<=chars.len(),
        forall|j:int|0<=j<i ==> #[trigger] k@[j]!=':' && k@[j]!=0 as char,
        decreases chars.len()-i))]
    while i < chars.len() {
        if chars[i] == ':' || chars[i] == '\0' {
            #[cfg(verus_keep_ghost)]
            proof! {assert(k@.contains(k@[i as int]));}
            return false;
        }
        i += 1;
    }
    !chars.is_empty()
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    ensures r.is_some() ==> canonical(s@,r.unwrap()@),
        simple(s@) ==> (r.is_some()==valid_direct(s@)),
        clean(s@) && !simple(s@) && r.is_none() ==> (exists|out:String|
            #[trigger] observed(s@,lower,out) && !ordinary(out@)),
        r.is_some() && !simple(s@) ==> observed(s@,lower,r.unwrap()),
        forall|m:Mapping| #[trigger] maps(lower,m) ==> (r.is_some()==usable(s@,m) &&
            (r.is_some() ==> r.unwrap()@==norm(s@,m)))))]
pub fn key<F: Fn(char) -> String>(s: &str, lower: &F) -> Option<String> {
    if !single_line(s) {
        return None;
    }
    let result = normalized(s, lower);
    if ordinary_key(&result) {
        Some(result)
    } else {
        #[cfg(verus_keep_ghost)]
        proof! {assert(!simple(s@) ==> observed(s@,lower,result));}
        None
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn valid_word(s:Seq<char>)->bool {
        clean(s) && (simple(s) ==> valid_direct(s))
    }
    pub open spec fn valid_words(s:Seq<String>,n:int)->bool {
        forall|j:int|0<=j<n ==> #[trigger] valid_word(s[j]@)
    }
    pub open spec fn all_simple(s:Seq<String>)->bool {
        forall|j:int|0<=j<s.len() ==> #[trigger] simple(s[j]@)
    }
    pub open spec fn simple_rule(r:Rule)->bool {
        simple(r.term@) && all_simple(r.aliases@) && all_simple(r.context@)
    }
    pub open spec fn allowed(r:Rule)->bool {
        &&& r.context.len()==0 || r.aliases.len()>0
        &&& r.person_id.is_none() || r.person_id.unwrap()>0
        &&& valid_words(r.aliases@,r.aliases.len() as int)
        &&& valid_words(r.context@,r.context.len() as int)
        &&& clean(r.term@) && (simple(r.term@) ==> valid_direct(r.term@))
    }
    pub open spec fn usable_all(s:Seq<String>,m:Mapping)->bool {
        forall|i:int|0<=i<s.len() ==> #[trigger] usable(s[i]@,m)
    }
    pub open spec fn paired(s:Seq<String>,keys:Seq<String>,m:Mapping)->bool {
        &&& keys.len()<=s.len()
        &&& forall|i:int|0<=i<keys.len() ==> #[trigger] keys[i]@==norm(s[i]@,m)
            && usable(s[i]@,m)
    }
    pub open spec fn accepts(r:Rule,m:Mapping)->bool {
        &&& usable(r.term@,m)
        &&& r.context.len()==0 || r.aliases.len()>0
        &&& r.person_id.is_none() || r.person_id.unwrap()>0
        &&& usable_all(r.aliases@,m) && usable_all(r.context@,m)
    }
    pub open spec fn stored(r:Rule,m:Mapping)->Text {
        topics::stored(norm(r.term@,m),r.person_id)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    ensures r.is_some() ==> valid_words(words@,words.len() as int) &&
        r.unwrap().len()==words.len() && (forall|j:int|0<=j<words.len() ==>
            #[trigger] canonical(words[j]@,r.unwrap()@[j]@)),
        all_simple(words@) ==> (r.is_some()==valid_words(words@,words.len() as int)),
        forall|m:Mapping| #[trigger] maps(lower,m) ==> (r.is_some()==usable_all(words@,m)
            && (r.is_some() ==> paired(words@,r.unwrap()@,m)))))]
pub fn keys<F: Fn(char) -> String>(words: &[String], lower: &F) -> Option<Vec<String>> {
    let mut out = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        forall|a:char| #[trigger] lower.requires((a,)),
        out.len()<=words.len(),valid_words(words@,out.len() as int),
        forall|m:Mapping| #[trigger] maps(lower,m) ==> paired(words@,out@,m),
        forall|j:int|0<=j<out.len() ==> #[trigger] canonical(words[j]@,out@[j]@),
        decreases words.len()-out.len()))]
    while out.len() < words.len() {
        let i = out.len();
        let Some(k) = key(&words[i], lower) else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert forall|m:Mapping| #[trigger] maps(lower,m) implies !usable_all(words@,m) by {
                    assert(!usable(words[i as int]@,m));
                }
                if all_simple(words@) {
                    assert(simple(words[i as int]@));
                    assert(!valid_direct(words[i as int]@));
                    assert(!valid_word(words[i as int]@));
                    assert(!valid_words(words@,words.len() as int));
                }
            }
            return None;
        };
        out.push(k);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies paired(words@,out@,m) by {
                assert forall|j:int|0<=j<out.len() implies
                    #[trigger] out@[j]@==norm(words[j]@,m) && usable(words[j]@,m) by {
                    if j<i {assert(out@.drop_last()[j]==out@[j]);}
                }
            }
            assert forall|j:int|0<=j<out.len() implies #[trigger] canonical(words[j]@,out@[j]@) by {
                if j<i {assert(canonical(words[j]@,out@[j]@));}
            }
            assert(valid_word(words[i as int]@));
            assert forall|j:int|0<=j<out.len() implies #[trigger] valid_word(words[j]@) by {
                if j<i {assert(valid_word(words[j]@));}
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|m:Mapping| #[trigger] maps(lower,m) implies usable_all(words@,m) by {
            assert forall|i:int|0<=i<words.len() implies #[trigger] usable(words[i]@,m) by {
                assert(out@[i]@==norm(words[i]@,m));
            }
        }
    }
    Some(out)
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    ensures r.is_some() ==> allowed(*rule) && canonical(rule.term@,r.unwrap().0@) &&
        r.unwrap().1@==topics::stored(r.unwrap().0@,rule.person_id),
        simple_rule(*rule) ==> (r.is_some()==allowed(*rule)),
        forall|m:Mapping| #[trigger] maps(lower,m) ==> (r.is_some()==accepts(*rule,m)
            && (r.is_some() ==> r.unwrap().0@==norm(rule.term@,m) &&
                r.unwrap().1@==stored(*rule,m)))))]
pub fn inspect<F: Fn(char) -> String>(rule: &Rule, lower: &F) -> Option<(String, String)> {
    if !rule.context.is_empty() && rule.aliases.is_empty() {
        return None;
    }
    keys(&rule.aliases, lower)?;
    keys(&rule.context, lower)?;
    let name = key(&rule.term, lower)?;
    let storage = topics::key(&name, rule.person_id)?;
    Some((name, storage))
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Row {
    pub owner: i64,
    pub storage: String,
    pub name: String,
    pub rule: Rule,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub type Text = Seq<char>;
    pub type Contents = (Text,Option<i64>,Text,Seq<Text>,Seq<Text>);
    pub open spec fn strings(a:Seq<String>)->Seq<Text> {
        a.map_values(|s:String|s@)
    }
    pub open spec fn contents(r:Rule)->Contents {
        (r.term@,r.person_id,r.meaning@,strings(r.aliases@),strings(r.context@))
    }
    pub open spec fn valid_row(member:i64,row:Row)->bool {
        &&& row.owner==0 || row.owner==member && member>0
        &&& allowed(row.rule) && canonical(row.rule.term@,row.name@)
        &&& row.storage@==topics::stored(row.name@,row.rule.person_id)
    }
    pub open spec fn fits(member:i64,o:i64,k:Text,r:Rule,m:Mapping)->bool {
        (o==0 || o==member && o>0) && accepts(r,m) && k==stored(r,m)
    }
    pub open spec fn loaded(member:i64,x:Row,m:Mapping)->bool {
        fits(member,x.owner,x.storage@,x.rule,m) && x.name@==norm(x.rule.term@,m)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    ensures r.is_some() ==> valid_row(member,r.unwrap()) && r.unwrap().owner==owner &&
        r.unwrap().storage==storage && r.unwrap().rule==rule,
    forall|m:Mapping| #[trigger] maps(lower,m) ==> (r.is_some()==fits(member,owner,storage@,rule,m) &&
        (r.is_some() ==> loaded(member,r.unwrap(),m))),
    simple_rule(rule) ==> (r.is_some()==((owner==0 || owner==member && owner>0) &&
        allowed(rule) && storage@==topics::stored(signals::stripped(rule.term@,rule.term@.len()),rule.person_id)))))]
pub fn checked<F: Fn(char) -> String>(
    member: i64,
    owner: i64,
    storage: String,
    rule: Rule,
    lower: &F,
) -> Option<Row> {
    let (name, derived) = inspect(&rule, lower)?;
    if !topics::belongs(member, owner, &storage, &derived) {
        return None;
    }
    Some(Row {
        owner,
        storage,
        name,
        rule,
    })
}

// Each getter is tied to this one driver row. The same text getter is
// deliberately used for both SQL text columns, with distinct names.
#[cfg(verus_keep_ghost)]
verus! {
    #[verifier::prophetic]
    pub open spec fn source<T,E,I:FnOnce(&T,&str)->Result<i64,E>,S:Fn(&T,&str)->Result<String,E>,
        D:FnOnce(String)->Result<Rule,E>>(row:&T,integer:I,text:S,decode:D,out:Row,body:String)->bool {
        &&& integer.ensures((row,"owner"),Ok(out.owner))
        &&& text.ensures((row,"term"),Ok(out.storage))
        &&& text.ensures((row,"rule"),Ok(body))
        &&& decode.ensures((body,),Ok(out.rule))
    }

    // Retain the column observations on every branch, including the one
    // that rejected a decoded row. This also pins the first failing call.
    #[verifier::prophetic]
    pub open spec fn fetched<T,E,I:FnOnce(&T,&str)->Result<i64,E>,S:Fn(&T,&str)->Result<String,E>,
        D:FnOnce(String)->Result<Rule,E>>(row:&T,member:i64,integer:I,text:S,decode:D,
        m:Mapping,out:Result<Option<Row>,E>)->bool {
        exists|scope:Result<i64,E>| #[trigger] integer.ensures((row,"owner"),scope) &&
            match scope {
                Err(e)=>out==Err(e),
                Ok(o)=>exists|term:Result<String,E>| #[trigger] text.ensures((row,"term"),term) &&
                    match term {
                        Err(e)=>out==Err(e),
                        Ok(k)=>exists|body:Result<String,E>| #[trigger] text.ensures((row,"rule"),body) &&
                            match body {
                                Err(e)=>out==Err(e),
                                Ok(s)=>exists|value:Result<Rule,E>| #[trigger] decode.ensures((s,),value) &&
                                    match value {
                                        Err(e)=>out==Err(e),
                                        Ok(r)=>if fits(member,o,k@,r,m) {
                                            match out {
                                                Ok(Some(x))=>x.owner==o && x.storage==k && x.rule==r &&
                                                    loaded(member,x,m),
                                                _=>false,
                                            }
                                        } else {out==Ok(None)},
                                    },
                            },
                    },
            }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    forall|t:&T,k:&str| #[trigger] integer.requires((t,k)),
    forall|t:&T,k:&str| #[trigger] text.requires((t,k)),
    forall|s:String| #[trigger] decode.requires((s,)),
    ensures match out {
        Err(err)=>integer.ensures((row,"owner"),Err(err)) || text.ensures((row,"term"),Err(err)) ||
            text.ensures((row,"rule"),Err(err)) ||
            (exists|body:String| #[trigger] text.ensures((row,"rule"),Ok(body)) && decode.ensures((body,),Err(err))),
        Ok(None)=>exists|r:Rule,body:String,k:String,o:i64|
            #[trigger] integer.ensures((row,"owner"),Ok(o)) && #[trigger] text.ensures((row,"term"),Ok(k)) &&
            text.ensures((row,"rule"),Ok(body)) && #[trigger] decode.ensures((body,),Ok(r)) &&
            !(simple_rule(r) && allowed(r) && (o==0 || o==member && o>0) &&
                k@==topics::stored(signals::stripped(r.term@,r.term@.len()),r.person_id)),
        Ok(Some(entry))=>valid_row(member,entry) &&
            (forall|m:Mapping| #[trigger] maps(lower,m) ==> loaded(member,entry,m)) &&
            (exists|body:String|
            #[trigger] source(row,integer,text,decode,entry,body)),
    }, forall|m:Mapping| #[trigger] maps(lower,m) ==> fetched(row,member,integer,text,decode,m,out),
    out==Ok(None) ==> (forall|m:Mapping| #[trigger] maps(lower,m) ==>
        (exists|r:Rule,body:String,k:String,o:i64|
            #[trigger] integer.ensures((row,"owner"),Ok(o)) && #[trigger] text.ensures((row,"term"),Ok(k)) &&
            text.ensures((row,"rule"),Ok(body)) && #[trigger] decode.ensures((body,),Ok(r)) &&
            !fits(member,o,k@,r,m)))))]
pub fn read<T, E, I, S, D, F>(
    row: &T,
    member: i64,
    integer: I,
    text: S,
    decode: D,
    lower: &F,
) -> Result<Option<Row>, E>
where
    I: FnOnce(&T, &str) -> Result<i64, E>,
    S: Fn(&T, &str) -> Result<String, E>,
    D: FnOnce(String) -> Result<Rule, E>,
    F: Fn(char) -> String,
{
    let [scope, term, body] = topics::columns();
    let got_scope = integer(row, scope);
    #[cfg(verus_keep_ghost)]
    proof! {assert(integer.ensures((row,"owner"),got_scope));}
    let owner = got_scope?;
    let got_term = text(row, term);
    #[cfg(verus_keep_ghost)]
    proof! {assert(text.ensures((row,"term"),got_term));}
    let storage = got_term?;
    let got_body = text(row, body);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(integer.ensures((row,"owner"),Ok(owner)));
        assert(text.ensures((row,"term"),Ok(storage)));
        assert(text.ensures((row,"rule"),got_body));
    }
    let encoded = got_body?;
    let decoded = decode(encoded);
    #[cfg(verus_keep_ghost)]
    proof! {assert(decode.ensures((encoded,),decoded));}
    let rule = decoded?;
    let result = checked(member, owner, storage, rule, lower);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(decode.ensures((encoded,),Ok(rule)));
        if let Some(entry)=&result {
            assert(source(row,integer,text,decode,*entry,encoded));
        } else {
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                !fits(member,owner,storage@,rule,m) by {}
        }
    }
    Ok(result)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(strings(a@)==strings(b@))))]
fn identical(a: &[String], b: &[String]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len()==b.len(),
        forall|j:int|0<=j<i ==> #[trigger] a[j]@==b[j]@,decreases a.len()-i))]
    while i < a.len() {
        if a[i].as_str() != b[i].as_str() {
            #[cfg(verus_keep_ghost)]
            proof! {assert(strings(a@)[i as int]!=strings(b@)[i as int]);}
            return false;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(strings(a@) =~= strings(b@));}
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(contents(*a)==contents(*b))))]
pub fn same(a: &Rule, b: &Rule) -> bool {
    a.term.as_str() == b.term.as_str()
        && a.person_id == b.person_id
        && a.meaning.as_str() == b.meaning.as_str()
        && identical(&a.aliases, &b.aliases)
        && identical(&a.context, &b.context)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub enum Action {
    Add,
    Update,
    Remove,
}

#[cfg(verus_keep_ghost)]
verus! {
    pub type Saved = (i64,Text,Contents);
    pub open spec fn image(row:Row)->Saved {
        (row.owner,row.storage@,contents(row.rule))
    }
    pub open spec fn saved(rows:Seq<&Row>)->Seq<Saved> {
        rows.map_values(|r:&Row|image(*r))
    }
    pub open spec fn target(row:Row,owner:i64,k:Text)->bool {
        row.owner==owner && row.storage@==k
    }
    // Two projections of an ordered SELECT. Discard no columns of any
    // unrelated row, and count every occurrence of the requested key.
    pub open spec fn partition(s:Seq<Row>,n:nat,owner:i64,k:Text)->(Seq<Saved>,Seq<Saved>)
        decreases n
    {
        if n==0 { (seq![],seq![]) } else {
            let p=partition(s,(n-1) as nat,owner,k);
            let x=s[n-1];
            if target(x,owner,k) {(p.0.push(image(x)),p.1)}
            else {(p.0,p.1.push(image(x)))}
        }
    }
    pub open spec fn change(a:Seq<Saved>,b:Seq<Saved>,wanted:Saved,op:Action,n:usize)->bool {
        match op {
            Action::Remove=>a.len()==1 && b.len()==0 && n==1,
            Action::Add=>if a.len()==0 {n==1 && b.len()==1 && b[0]==wanted} else {n==0 && a.len()==1 && a==b},
            Action::Update=>a.len()<=1 && n==1 && b.len()==1 && b[0]==wanted,
        }
    }
    pub open spec fn exact(old:Seq<Row>,new:Seq<Row>,owner:i64,k:Text,rule:Rule,op:Action,n:usize)->bool {
        let a=partition(old,old.len(),owner,k);
        let b=partition(new,new.len(),owner,k);
        a.1==b.1 && change(a.0,b.0,(owner,k,contents(rule)),op,n)
    }
    proof fn extend(a:Seq<&Row>,r:&Row)
        ensures saved(a.push(r))==saved(a).push(image(*r))
    {
        assert(saved(a.push(r)) =~= saved(a).push(image(*r)));
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    (saved(r.0@),saved(r.1@))==partition(s@,s@.len(),owner,k@),
    r.0.len()+r.1.len()==s.len(),
    forall|j:int|0<=j<r.0.len() ==> #[trigger] target(*r.0@[j],owner,k@)))]
fn split<'a>(s: &'a [Row], owner: i64, k: &str) -> (Vec<&'a Row>, Vec<&'a Row>) {
    let mut selected = Vec::<&Row>::new();
    let mut rest = Vec::<&Row>::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        selected.len()+rest.len()==i,
        (saved(selected@),saved(rest@))==partition(s@,i as nat,owner,k@),
        forall|j:int|0<=j<selected.len() ==> #[trigger] target(*selected@[j],owner,k@),
        decreases s.len()-i))]
    while i < s.len() {
        let row = &s[i];
        #[cfg(verus_keep_ghost)]
        proof! {
            extend(selected@,row);
            extend(rest@,row);
            reveal_with_fuel(partition,2);
        }
        if row.owner == owner && row.storage.as_str() == k {
            selected.push(row);
        } else {
            rest.push(row);
        }
        i += 1;
    }
    (selected, rest)
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==(saved(a@)==saved(b@))))]
fn unchanged(a: &[&Row], b: &[&Row]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=a.len()==b.len(),
        forall|j:int|0<=j<i ==> #[trigger] image(*a[j])==image(*b[j]),decreases a.len()-i))]
    while i < a.len() {
        let x = a[i];
        let y = b[i];
        if x.owner != y.owner || x.storage.as_str() != y.storage.as_str() || !same(&x.rule, &y.rule)
        {
            #[cfg(verus_keep_ghost)]
            proof! {assert(saved(a@)[i as int]!=saved(b@)[i as int]);}
            return false;
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(saved(a@) =~= saved(b@));}
    true
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    ok==exact(before@,after@,owner,k@,*rule,op,n),
    ok && op is Remove ==> after.len()+1==before.len(),
    ok && op is Add ==> after.len()==before.len()+n,
    ok && op is Update ==> before.len()<=after.len()<=before.len()+1))]
pub fn readback(
    before: &[Row],
    after: &[Row],
    owner: i64,
    k: &str,
    rule: &Rule,
    op: Action,
    n: usize,
) -> bool {
    let (old, untouched) = split(before, owner, k);
    let (new, others) = split(after, owner, k);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(saved(old@).len()==old.len());
        assert(saved(new@).len()==new.len());
        assert(saved(others@).len()==others.len());
        assert(saved(untouched@).len()==untouched.len());
    }
    if !unchanged(&untouched, &others) {
        return false;
    }
    match op {
        Action::Remove => old.len() == 1 && new.is_empty() && n == 1,
        Action::Add if !old.is_empty() => n == 0 && old.len() == 1 && unchanged(&old, &new),
        Action::Add | Action::Update => {
            if n != 1 || old.len() > 1 || new.len() != 1 {
                return false;
            }
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(target(*new@[0],owner,k@));
                assert(saved(new@)[0]==(owner,k@,contents(new@[0].rule)));
            }
            same(rule, &new[0].rule)
        }
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn candidate(r:Row)->topics::Candidate {
        topics::Candidate{owner:r.owner,person:r.rule.person_id,normalized:r.name}
    }
    pub open spec fn choices(s:Seq<Row>)->Seq<topics::Candidate> {
        s.map_values(|r:Row|candidate(r))
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.len()==s.len(),forall|i:int| 0<=i<s.len() ==> (#[trigger] r@[i]).owner==s[i].owner &&
        r@[i].person==s[i].rule.person_id && r@[i].normalized@==s[i].name@))]
fn candidates(s: &[Row]) -> Vec<topics::Candidate> {
    let mut out = Vec::<topics::Candidate>::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant out.len()<=s.len(),
        forall|i:int| 0<=i<out.len() ==> (#[trigger] out@[i]).owner==s[i].owner &&
            out@[i].person==s[i].rule.person_id && out@[i].normalized@==s[i].name@,
        decreases s.len()-out.len()))]
    while out.len() < s.len() {
        let x = &s[out.len()];
        out.push(topics::Candidate {
            owner: x.owner,
            person: x.rule.person_id,
            normalized: x.name.as_str().to_owned(),
        });
    }
    out
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(exists|i:int| #[trigger] topics::only(choices(s@),owner,mode,k@,i)),
    r.is_some() ==> ({
        let i=r.unwrap().0 as int;
        topics::only(choices(s@),owner,mode,k@,i) && i<s.len() &&
        s[i].owner==owner && r.unwrap().1@==topics::stored(s[i].name@,s[i].rule.person_id) &&
        (valid_row(owner,s[i]) ==> r.unwrap().1@==s[i].storage@)
    })))]
fn removal(s: &[Row], owner: i64, mode: topics::Selector, k: &str) -> Option<(usize, String)> {
    let options = candidates(s);
    let result = topics::removal(&options, owner, mode, k);
    #[cfg(verus_keep_ghost)]
    proof! {
        let names=choices(s@);
        assert forall|i:int|0<=i<s.len() implies
            #[trigger] topics::candidate(options@[i],owner,mode,k@)==topics::candidate(names[i],owner,mode,k@) by {
            assert(names[i]==candidate(s[i]));
        }
        assert forall|i:int| #[trigger] topics::only(names,owner,mode,k@,i)
            ==topics::only(options@,owner,mode,k@,i) by {
            if 0<=i<s.len() {
                assert(topics::candidate(options@[i],owner,mode,k@)==topics::candidate(names[i],owner,mode,k@));
                assert forall|j:int|0<=j<s.len() && #[trigger] topics::candidate(names[j],owner,mode,k@)
                    implies topics::candidate(options@[j],owner,mode,k@) by {}
            }
        }
        if result.is_some() {
            let i=result.unwrap().0 as int;
            assert(topics::only(names,owner,mode,k@,i));
            assert(names[i]==candidate(s[i]));
            assert(s[i].owner==owner);
            assert(result.unwrap().1@==topics::stored(s[i].name@,s[i].rule.person_id));
        }
    }
    result
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn selector_target(raw:Text,name:Text,target:Text)->bool {
        match topics::kind(raw) {
            topics::Selector::Person=>target==raw,
            topics::Selector::Term=>simple(raw.skip(5)) ==>
                target==signals::stripped(raw.skip(5),raw.skip(5).len()),
            topics::Selector::Bare=>target==name,
        }
    }
    pub open spec fn selected(s:Seq<Row>,owner:i64,op:Action,r:Rule,k:Text)->bool {
        &&& owner>=0 && allowed(r)
        &&& if op is Remove {
            r.person_id.is_none() && exists|word:Text,t:Text,i:int|
                canonical(r.term@,word) && #[trigger] selector_target(r.term@,word,t) &&
                #[trigger] topics::only(choices(s),owner,topics::kind(r.term@),t,i) &&
                s[i].owner==owner && k==s[i].storage@ &&
                k==topics::stored(s[i].name@,s[i].rule.person_id)
        } else {
            exists|word:Text| #[trigger] canonical(r.term@,word) && k==topics::stored(word,r.person_id)
        }
    }
    pub open spec fn requested(raw:Text,m:Mapping)->Text {
        match topics::kind(raw) {
            topics::Selector::Person=>raw,
            topics::Selector::Term=>norm(raw.skip(5),m),
            topics::Selector::Bare=>norm(raw,m),
        }
    }
    pub open spec fn located(s:Seq<Row>,owner:i64,r:Rule,m:Mapping,i:int)->bool {
        topics::only(choices(s),owner,topics::kind(r.term@),requested(r.term@,m),i) &&
        s[i].storage@==topics::stored(s[i].name@,s[i].rule.person_id)
    }
    pub open spec fn resolves(s:Seq<Row>,owner:i64,op:Action,r:Rule,m:Mapping)->bool {
        owner>=0 && accepts(r,m) && (!(op is Remove) ||
            (r.person_id.is_none() && exists|i:int| #[trigger] located(s,owner,r,m,i)))
    }
    pub open spec fn exact_target(s:Seq<Row>,owner:i64,op:Action,r:Rule,m:Mapping,k:Text)->bool {
        if op is Remove {
            exists|i:int| #[trigger] located(s,owner,r,m,i) && k==s[i].storage@
        } else { k==stored(r,m) }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(k=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    ensures k.is_some() ==> selected(s@,owner,op,*rule,k.unwrap()@),
        forall|m:Mapping| #[trigger] maps(lower,m) ==> (k.is_some()==resolves(s@,owner,op,*rule,m)
            && (k.is_some() ==> exact_target(s@,owner,op,*rule,m,k.unwrap()@))),
        !(op is Remove) && owner>=0 && simple_rule(*rule) ==> (k.is_some()==allowed(*rule))))]
pub fn destination<F: Fn(char) -> String>(
    s: &[Row],
    owner: i64,
    op: Action,
    rule: &Rule,
    lower: &F,
) -> Option<String> {
    if owner < 0 {
        return None;
    }
    let (word, storage) = inspect(rule, lower)?;
    if !matches!(op, Action::Remove) {
        #[cfg(verus_keep_ghost)]
        proof! {assert(selected(s@,owner,op,*rule,storage@));}
        return Some(storage);
    }
    if rule.person_id.is_some() {
        return None;
    }
    let (mode, raw) = topics::selector(&rule.term);
    let target = match mode {
        topics::Selector::Person => raw,
        topics::Selector::Term => normalized(&raw, lower),
        topics::Selector::Bare => word,
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|m:Mapping| #[trigger] maps(lower,m) implies target@==requested(rule.term@,m) by {}
    }
    let Some((i, k)) = removal(s, owner, mode, &target) else {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies !resolves(s@,owner,op,*rule,m) by {
                if resolves(s@,owner,op,*rule,m) {
                    let j=choose|j:int| #[trigger] located(s@,owner,*rule,m,j);
                    assert(topics::only(choices(s@),owner,mode,target@,j));
                }
            }
        }
        return None;
    };
    if s[i].storage.as_str() != k.as_str() {
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies !resolves(s@,owner,op,*rule,m) by {
                if resolves(s@,owner,op,*rule,m) {
                    let j=choose|j:int| #[trigger] located(s@,owner,*rule,m,j);
                    assert(topics::candidate(choices(s@)[j],owner,mode,target@));
                    assert(j==i);
                }
            }
        }
        return None;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(selector_target(rule.term@,word@,target@));
        assert(topics::only(choices(s@),owner,topics::kind(rule.term@),target@,i as int));
        assert(selected(s@,owner,op,*rule,k@));
        assert forall|m:Mapping| #[trigger] maps(lower,m) implies
            exact_target(s@,owner,op,*rule,m,k@) && resolves(s@,owner,op,*rule,m) by {
            assert(located(s@,owner,*rule,m,i as int));
        }
    }
    Some(k)
}

// Only an add may leave an existing row untouched.
#[cfg_attr(verus_keep_ghost,verus_spec(p=>ensures
    p.0.sql@==match op{
        Action::Remove=>"DELETE FROM keyword_rules WHERE owner=?1 AND term=?2"@,
        Action::Add=>"INSERT INTO keyword_rules(owner,term,rule) VALUES(?1,?2,?3) ON CONFLICT(owner,term) DO NOTHING"@,
        Action::Update=>"INSERT INTO keyword_rules(owner,term,rule) VALUES(?1,?2,?3) ON CONFLICT(owner,term) DO UPDATE SET rule=excluded.rule"@,
    },
    p.0.args@==if op is Remove {seq![sql::Value::Int(owner),sql::Value::Text(k)]}
        else {seq![sql::Value::Int(owner),sql::Value::Text(k),sql::Value::Text(body)]},
    p.1==match op {Action::Remove=>topics::Change::Remove,
        Action::Add=>topics::Change::Add(body),Action::Update=>topics::Change::Update(body)}))]
pub fn statement<'a>(
    owner: i64,
    k: &'a str,
    op: Action,
    body: &'a str,
) -> (sql::Plan<'a>, topics::Change<'a>) {
    let change = match op {
        Action::Remove => topics::Change::Remove,
        Action::Add => topics::Change::Add(body),
        Action::Update => topics::Change::Update(body),
    };
    (topics::mutation(owner, k, change), change)
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Edit<'a> {
    pub owner: i64,
    pub key: &'a str,
    pub rule: &'a Rule,
    pub action: Action,
}

#[cfg(verus_keep_ghost)]
verus! {
    use sql::Value::{Int,Text as Param};
    pub open spec fn arguments(e:Edit,body:Text,p:sql::Plan)->bool {
        &&& p.sql@==match e.action{
            Action::Remove=>"DELETE FROM keyword_rules WHERE owner=?1 AND term=?2"@,
            Action::Add=>"INSERT INTO keyword_rules(owner,term,rule) VALUES(?1,?2,?3) ON CONFLICT(owner,term) DO NOTHING"@,
            Action::Update=>"INSERT INTO keyword_rules(owner,term,rule) VALUES(?1,?2,?3) ON CONFLICT(owner,term) DO UPDATE SET rule=excluded.rule"@,
        }
        &&& p.args.len()==if e.action is Remove {2usize} else {3usize}
        &&& p.args@[0]==Int(e.owner) && p.args@[1]==Param(e.key)
        &&& !(e.action is Remove) ==> match p.args@[2] {Param(s)=>s@==body,_=>false}
    }

    // SQLite length(TEXT) stops at the first NUL. A positive Rust string
    // length alone would not discharge the term constraint.
    pub open spec fn key_columns(p:sql::Plan)->bool {
        &&& p.args.len()>=2
        &&& match p.args@[0] {Int(o)=>o>=0,_=>false}
        &&& match p.args@[1] {Param(k)=>k@.len()>0 && k@[0]!=0 as char,_=>false}
    }

    proof fn insert_key(before:Seq<Row>,e:Edit,body:Text,p:sql::Plan)
        requires !(e.action is Remove),selected(before,e.owner,e.action,*e.rule,e.key@),
            arguments(e,body,p)
        ensures key_columns(p)
    {
        let word=choose|word:Text| #[trigger] canonical(e.rule.term@,word)
            && e.key@==topics::stored(word,e.rule.person_id);
        if e.rule.person_id.is_some() {
            reveal_strlit("person:");
            assert(e.key@[0]=='p');
        } else if word[0]==0 as char {
            assert(word.contains(0 as char));
        }
    }

    #[verifier::prophetic]
    pub open spec fn delivered<T,E,F:FnOnce(&Rule)->Result<String,E>,
        X:FnOnce(&T,sql::Plan)->Result<usize,E>,R:FnOnce(&T,i64)->Result<Vec<Row>,E>>(
        db:&T,before:Seq<Row>,e:Edit,encode:F,execute:X,read:R,out:Result<Option<Vec<Row>>,E>,
        body:String,p:sql::Plan,written:Result<usize,E>)->bool {
        &&& (if e.action is Remove {body@.len()==0} else {encode.ensures((e.rule,),Ok(body))})
        &&& arguments(e,body@,p)
        &&& !(e.action is Remove) && selected(before,e.owner,e.action,*e.rule,e.key@)
            ==> key_columns(p)
        &&& execute.ensures((db,p),written)
        &&& match written {
            Err(err)=>out==Err(err),
            Ok(n)=>if n!=1 && !(n==0 && e.action is Add) {
                out==Ok(None)
            } else {
                exists|observed:Result<Vec<Row>,E>| #[trigger] read.ensures((db,e.owner),observed) &&
                    match observed {
                        Err(err)=>out==Err(err),
                        Ok(rows)=>out==Ok(if exact(before,rows@,e.owner,e.key@,*e.rule,e.action,n) {
                            Some(rows)
                        } else {None}),
                    }
            },
        }
    }
}

// Execute and read through the same borrowed transaction. No success
// condition is imposed on the encoder, affected count or returned rows.
#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|r:&Rule| #[trigger] encode.requires((r,)),
    forall|t:&T,p:sql::Plan| #[trigger] execute.requires((t,p)),
    forall|t:&T,o:i64| #[trigger] read.requires((t,o)),
    ensures
    (match out {Err(err)=>!(e.action is Remove) && encode.ensures((e.rule,),Err(err)),_=>false}) ||
        (exists|b:String,p:sql::Plan,n:Result<usize,E>|
            #[trigger] delivered(db,before@,e,encode,execute,read,out,b,p,n)),
    match out {Ok(Some(rows))=>exists|n:usize|
        #[trigger] exact(before@,rows@,e.owner,e.key@,*e.rule,e.action,n),_=>true}))]
pub fn write<T, E, F, X, R>(
    db: &T,
    before: &[Row],
    e: Edit<'_>,
    encode: F,
    execute: X,
    read: R,
) -> Result<Option<Vec<Row>>, E>
where
    F: FnOnce(&Rule) -> Result<String, E>,
    X: FnOnce(&T, sql::Plan<'_>) -> Result<usize, E>,
    R: FnOnce(&T, i64) -> Result<Vec<Row>, E>,
{
    let body = match e.action {
        Action::Remove => String::new(),
        Action::Add | Action::Update => encode(e.rule)?,
    };
    let (plan, change) = statement(e.owner, e.key, e.action, &body);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(arguments(e,body@,plan));
        if !(e.action is Remove) && selected(before@,e.owner,e.action,*e.rule,e.key@) {
            insert_key(before@,e,body@,plan);
        }
    }
    let written = execute(db, plan);
    let out = match written {
        Err(err) => Err(err),
        Ok(n) if !topics::affected(change, n) => Ok(None),
        Ok(n) => {
            let observed = read(db, e.owner);
            #[cfg(verus_keep_ghost)]
            proof! {assert(read.ensures((db,e.owner),observed));}
            match observed {
                Err(err) => Err(err),
                Ok(rows) => {
                    if readback(before, &rows, e.owner, e.key, e.rule, e.action, n) {
                        #[cfg(verus_keep_ghost)]
                        proof! {assert(exact(before@,rows@,e.owner,e.key@,*e.rule,e.action,n));}
                        Ok(Some(rows))
                    } else {
                        Ok(None)
                    }
                }
            }
        }
    };
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(delivered(db,before@,e,encode,execute,read,out,body,plan,written));
        if let Ok(Some(rows))=&out {
            assert(written.is_ok());
            let n=choose|n:usize|written==Ok(n);
            assert(exact(before@,rows@,e.owner,e.key@,*e.rule,e.action,n));
            assert(exists|m:usize| #[trigger] exact(before@,rows@,e.owner,e.key@,*e.rule,e.action,m));
        }
    }
    out
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn group<'a>(s:Seq<Row>,n:nat,owner:i64)->Seq<&'a Rule> decreases n {
        if n==0 {seq![]} else {
            let prev=group(s,(n-1) as nat,owner);
            if s[n-1].owner==owner {prev.push(&s[n-1].rule)} else {prev}
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(member>=0 && forall|i:int|0<=i<s.len() ==> (#[trigger] s[i]).owner==0 || s[i].owner==member),
    r.is_some() ==> r.unwrap().0@==group(s@,s@.len(),0) &&
        r.unwrap().1@==if member==0 {seq![]} else {group(s@,s@.len(),member)},
    r.is_some() ==> r.unwrap().0.len()+r.unwrap().1.len()==s.len()))]
pub fn groups(s: &[Row], member: i64) -> Option<(Vec<&Rule>, Vec<&Rule>)> {
    if member < 0 {
        return None;
    }
    let mut global = Vec::new();
    let mut local = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        member>=0,i<=s.len(),global.len()+local.len()==i,
        forall|j:int|0<=j<i ==> (#[trigger] s[j]).owner==0 || s[j].owner==member,
        global@==group(s@,i as nat,0),local@==if member==0 {seq![]} else {group(s@,i as nat,member)},
        decreases s.len()-i))]
    while i < s.len() {
        let x = &s[i];
        if x.owner == 0 {
            global.push(&x.rule);
        } else if x.owner == member {
            local.push(&x.rule);
        } else {
            return None;
        }
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(group,2);}
        i += 1;
    }
    Some((global, local))
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn person_match(r:Row,owner:i64,id:i64)->bool {
        r.owner==owner && id>0 && r.rule.person_id==Some(id)
    }
    pub open spec fn first(s:Seq<Row>,n:int,owner:i64,id:i64,i:int)->bool {
        &&& 0<=i<n && person_match(s[i],owner,id)
        &&& forall|j:int|0<=j<n && #[trigger] person_match(s[j],owner,id) ==> j==i
    }
}

// The primary key normally rules out duplicates. Do not silently choose
// one if an inconsistent observation is passed to this function.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==Some(None::<&Rule>) <==> (forall|j:int|0<=j<s.len() ==> !#[trigger] person_match(s[j],owner,id)),
    r.is_some() && r.unwrap().is_some() <==> (exists|i:int| #[trigger] first(s@,s.len() as int,owner,id,i)),
    r.is_some() && r.unwrap().is_some() ==> exists|i:int| #[trigger] first(s@,s.len() as int,owner,id,i)
        && r.unwrap()==Some(&s[i].rule)))]
pub fn previous(s: &[Row], owner: i64, id: i64) -> Option<Option<&Rule>> {
    let mut index = None;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        index.is_some() ==> first(s@,i as int,owner,id,index.unwrap() as int),
        index.is_none() ==> (forall|j:int|0<=j<i ==> !#[trigger] person_match(s[j],owner,id)),
        decreases s.len()-i))]
    while i < s.len() {
        if topics::same_person(owner, id, s[i].owner, s[i].rule.person_id) {
            if let Some(old) = index {
                #[cfg(verus_keep_ghost)]
                proof! {
                    assert(person_match(s[i as int],owner,id));
                    assert forall|j:int| !#[trigger] first(s@,s.len() as int,owner,id,j) by {
                        if first(s@,s.len() as int,owner,id,j) {
                            assert(person_match(s[old as int],owner,id));
                            assert(j==old && j==i);
                        }
                    }
                }
                let _ = old;
                return None;
            }
            index = Some(i);
        }
        i += 1;
    }
    match index {
        None => Some(None),
        Some(j) => Some(Some(&s[j].rule)),
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures strings(out@)==strings(s@)))]
fn copy_words(s: &[String]) -> Vec<String> {
    let mut out = Vec::<String>::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant out.len()<=s.len(),
        forall|i:int|0<=i<out.len() ==> (#[trigger] out@[i])@==s[i]@,
        decreases s.len()-out.len()))]
    while out.len() < s.len() {
        out.push(s[out.len()].as_str().to_owned());
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(strings(out@) =~= strings(s@));}
    out
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.term@==name@, r.person_id==Some(id),
    match old_rule {
        None=>r.meaning@.len()==0 && r.aliases.len()==0 && r.context.len()==0,
        Some(prior)=>r.meaning@==prior.meaning@ && strings(r.aliases@)==strings(prior.aliases@) &&
            strings(r.context@)==strings(prior.context@),
    }))]
pub fn person(name: &str, id: i64, old_rule: Option<&Rule>) -> Rule {
    let Some(prior) = old_rule else {
        return plain(name, Some(id));
    };
    Rule {
        term: name.to_owned(),
        person_id: Some(id),
        meaning: prior.meaning.as_str().to_owned(),
        aliases: copy_words(&prior.aliases),
        context: copy_words(&prior.context),
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn alias_step(a:Seq<String>,b:Seq<String>,term:Text,raw:String,k:String,
        values:Seq<String>,names:Seq<String>)->bool {
        if term!=k@ && topics::unused(b,k@) {
            values==a.push(raw) && names==b.push(k)
        } else { values==a && names==b }
    }
    pub open spec fn merged(start:Seq<String>,initial:Seq<String>,term:Text,
        input:Seq<&str>,n:nat,values:Seq<String>,names:Seq<String>)->bool
        decreases n
    {
        if n==0 { start==values && initial==names } else {
            exists|a:Seq<String>,b:Seq<String>,raw:String,k:String|
                merged(start,initial,term,input,(n-1) as nat,a,b) &&
                canonical(raw@,k@) && raw@==input[n-1]@ &&
                #[trigger] alias_step(a,b,term,raw,k,values,names)
        }
    }
    pub open spec fn inputs(s:Seq<&str>,n:int,m:Mapping)->bool {
        forall|j:int|0<=j<n ==> #[trigger] usable(s[j]@,m)
    }
    pub open spec fn fresh(names:Seq<Text>,k:Text,m:Mapping)->bool {
        forall|j:int|0<=j<names.len() ==> #[trigger] norm(names[j],m)!=k
    }
    pub open spec fn aliases(start:Seq<Text>,term:Text,input:Seq<&str>,n:nat,m:Mapping)->Seq<Text>
        decreases n
    {
        if n==0 {start} else {
            let a=aliases(start,term,input,(n-1) as nat,m);
            let raw=input[n-1]@;
            let k=norm(raw,m);
            if k!=term && fresh(a,k,m) {a.push(raw)} else {a}
        }
    }
    proof fn alias_next(a:Seq<String>,b:Seq<String>,term:Text,raw:String,k:String,
        values:Seq<String>,names:Seq<String>,m:Mapping)
        requires a.len()==b.len(),paired(a,b,m),usable(raw@,m),k@==norm(raw@,m),
            alias_step(a,b,term,raw,k,values,names)
        ensures paired(values,names,m),
            strings(values)==if k@!=term && fresh(strings(a),k@,m) {
                strings(a).push(raw@)
            } else {strings(a)}
    {
        assert(topics::unused(b,k@)==fresh(strings(a),k@,m)) by {
            if topics::unused(b,k@) {
                assert forall|j:int|0<=j<strings(a).len() implies
                    #[trigger] norm(strings(a)[j],m)!=k@ by {assert(b[j]@==norm(a[j]@,m));}
            } else {
                let j=choose|j:int|0<=j<b.len() && #[trigger] b[j]@==k@;
                assert(norm(strings(a)[j],m)==k@);
            }
        }
        if k@!=term && topics::unused(b,k@) {
            assert(strings(values) =~= strings(a).push(raw@));
            assert forall|j:int|0<=j<names.len() implies
                #[trigger] names[j]@==norm(values[j]@,m) && usable(values[j]@,m) by {
                if j<b.len() {assert(names[j]==b[j]);}
            }
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    ensures final(values).len()>=old(values).len(),
    final(values)@.take(old(values).len() as int)==old(values)@,
    final(values).len()<=old(values).len()+input.len(),
    forall|m:Mapping| #[trigger] maps(lower,m) ==> (
        ok==(usable_all(old(values)@,m) && inputs(input@,input.len() as int,m)) &&
        (ok ==> (strings(final(values)@)==aliases(strings(old(values)@),term@,input@,input@.len(),m)
            && usable_all(final(values)@,m)))),
    ok ==> exists|initial:Seq<String>,names:Seq<String>|
        #[trigger] merged(old(values)@,initial,term@,input@,input@.len(),final(values)@,names) &&
        initial.len()==old(values).len() && names.len()==final(values).len() &&
        (forall|j:int|0<=j<initial.len() ==> #[trigger] canonical(old(values)@[j]@,initial[j]@)),
    (all_simple(old(values)@) && valid_words(old(values)@,old(values).len() as int) &&
        (forall|j:int|0<=j<input.len() ==> #[trigger] simple(input[j]@) && valid_direct(input[j]@))) ==> ok))]
pub fn merge<F: Fn(char) -> String>(
    values: &mut Vec<String>,
    term: &str,
    input: &[&str],
    lower: &F,
) -> bool {
    #[cfg(verus_keep_ghost)]
    proof! {assert(values@.take(values.len() as int) =~= values@);}
    let Some(mut names) = keys(values, lower) else {
        return false;
    };
    #[cfg(verus_keep_ghost)]
    let initial: Ghost<Vec<String>> = verus_exec_expr!(Ghost(names));
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=input.len(),
        forall|a:char| #[trigger] lower.requires((a,)),
        initial@.len()==old(values).len(),names.len()==values.len(),
        forall|m:Mapping| #[trigger] maps(lower,m) ==> (usable_all(old(values)@,m) &&
            inputs(input@,i as int,m) && paired(values@,names@,m) &&
            strings(values@)==aliases(strings(old(values)@),term@,input@,i as nat,m)),
        forall|j:int|0<=j<initial@.len() ==> #[trigger] canonical(old(values)@[j]@,initial@@[j]@),
        old(values).len()<=values.len()<=old(values).len()+i,
        values@.take(old(values).len() as int)==old(values)@,
        merged(old(values)@,initial@@,term@,input@,i as nat,values@,names@),
        decreases input.len()-i))]
    while i < input.len() {
        let Some(k) = key(input[i], lower) else {
            #[cfg(verus_keep_ghost)]
            proof! {
                assert(!(simple(input[i as int]@) && valid_direct(input[i as int]@)));
                assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                    !inputs(input@,input.len() as int,m) by {assert(!usable(input[i as int]@,m));}
            }
            return false;
        };
        let raw = input[i].to_owned();
        #[cfg(verus_keep_ghost)]
        let prior: Ghost<(Vec<String>, Vec<String>)> = verus_exec_expr!(Ghost((*values, names)));
        topics::merge_alias(values, &mut names, term, k, raw);
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal_with_fuel(merged,2);
            assert(merged(old(values)@,initial@@,term@,input@,i as nat,prior@.0@,prior@.1@));
            assert(canonical(raw@,k@));
            assert(alias_step(prior@.0@,prior@.1@,term@,raw,k,values@,names@));
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies
                (paired(values@,names@,m) && inputs(input@,i+1,m) &&
                 strings(values@)==aliases(strings(old(values)@),term@,input@,i as nat+1,m)) by {
                assert(usable(input[i as int]@,m));
                alias_next(prior@.0@,prior@.1@,term@,raw,k,values@,names@,m);
                reveal_with_fuel(aliases,2);
            }
            assert(merged(old(values)@,initial@@,term@,input@,i as nat+1,values@,names@));
            assert(values@.take(old(values).len() as int) =~= old(values)@);
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall|m:Mapping| #[trigger] maps(lower,m) implies usable_all(values@,m) by {
            assert forall|j:int|0<=j<values.len() implies #[trigger] usable(values@[j]@,m) by {
                assert(names@[j]@==norm(values@[j]@,m));
            }
        }
    }
    true
}

pub type Rules = Vec<(i64, Rule)>;

#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures out.len()==rows.len(),
    forall|i:int|0<=i<rows.len() ==> #[trigger] out@[i]==(rows@[i].owner,rows@[i].rule)))]
pub fn rules(rows: Vec<Row>) -> Rules {
    let count = rows.len();
    let mut input = rows;
    let mut reversed = Rules::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        input.len()+reversed.len()==rows.len()==count,input@==rows@.take(input.len() as int),
        forall|j:int|0<=j<reversed.len() ==> #[trigger] reversed@[j]==
            (rows@[rows.len()-1-j].owner,rows@[rows.len()-1-j].rule),
        decreases input.len()))]
    while reversed.len() < count {
        let row = input.pop().unwrap();
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(row==rows@[input.len() as int]);
            assert(input@ =~= rows@.take(input.len() as int));
        }
        reversed.push((row.owner, row.rule));
    }
    let mut out = Rules::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        out.len()+reversed.len()==rows.len()==count,
        forall|j:int|0<=j<reversed.len() ==> #[trigger] reversed@[j]==
            (rows@[rows.len()-1-j].owner,rows@[rows.len()-1-j].rule),
        forall|j:int|0<=j<out.len() ==> #[trigger] out@[j]==(rows@[j].owner,rows@[j].rule),
        decreases reversed.len()))]
    while out.len() < count {
        let row = reversed.pop().unwrap();
        #[cfg(verus_keep_ghost)]
        proof! {assert(row==(rows@[out.len() as int].owner,rows@[out.len() as int].rule));}
        out.push(row);
    }
    out
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn identifies(row:(i64,Rule),id:Text)->bool {
        &&& row.0>=0 && allowed(row.1)
        &&& exists|word:Text| #[trigger] canonical(row.1.term@,word) &&
            id==topics::scope(row.0,topics::stored(word,row.1.person_id))
    }
    pub open spec fn addressable(s:Seq<(i64,Rule)>)->bool {
        forall|i:int|0<=i<s.len() ==> (#[trigger] s[i]).0>=0 && allowed(s[i].1) && simple_rule(s[i].1)
    }
    pub open spec fn index(s:Seq<(i64,Rule)>,ids:Seq<String>)->bool {
        ids.len()<=s.len() && forall|j:int|0<=j<ids.len() ==> #[trigger] identifies(s[j],ids[j]@)
    }
    pub open spec fn ready(s:Seq<(i64,Rule)>,n:int,m:Mapping)->bool {
        forall|j:int|0<=j<n ==> (#[trigger] s[j]).0>=0 && accepts(s[j].1,m)
    }
    pub open spec fn named(s:Seq<(i64,Rule)>,ids:Seq<String>,m:Mapping)->bool {
        &&& ready(s,ids.len() as int,m)
        &&& forall|j:int|0<=j<ids.len() ==> #[trigger] ids[j]@==topics::scope(s[j].0,stored(s[j].1,m))
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>requires
    forall|a:char| #[trigger] lower.requires((a,)),
    ensures r.is_some() ==> r.unwrap().len()==s.len() && index(s@,r.unwrap()@),
        forall|m:Mapping| #[trigger] maps(lower,m) ==> (r.is_some()==ready(s@,s.len() as int,m)
            && (r.is_some() ==> named(s@,r.unwrap()@,m))),
        addressable(s@) ==> r.is_some()))]
pub fn identifiers<F: Fn(char) -> String>(s: &Rules, lower: &F) -> Option<Vec<String>> {
    let mut ids = Vec::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant index(s@,ids@),
        forall|m:Mapping| #[trigger] maps(lower,m) ==> named(s@,ids@,m),
        forall|a:char| #[trigger] lower.requires((a,)),decreases s.len()-ids.len()))]
    while ids.len() < s.len() {
        let i = ids.len();
        let (owner, rule) = &s[i];
        if *owner < 0 {
            return None;
        }
        let (_name, storage) = inspect(rule, lower)?;
        let id = topics::scoped(*owner, &storage);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert(canonical(rule.term@,_name@));
            assert(identifies(s@[i as int],id@));
        }
        ids.push(id);
        #[cfg(verus_keep_ghost)]
        proof! {
            assert forall|m:Mapping| #[trigger] maps(lower,m) implies named(s@,ids@,m) by {
                assert(accepts(*rule,m));
                assert(storage@==stored(*rule,m));
                assert forall|j:int|0<=j<ids.len() implies
                    #[trigger] ids@[j]@==topics::scope(s@[j].0,stored(s@[j].1,m)) by {
                    if j<i {assert(ids@.drop_last()[j]==ids@[j]);}
                }
            }
        }
    }
    Some(ids)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn cited(t:Seq<(&str,&str)>,s:Seq<(i64,Rule)>,ids:Seq<String>)->bool {
        &&& t.len()==s.len()==ids.len()
        &&& forall|j:int|0<=j<t.len() ==> (#[trigger] t[j]).0@==s[j].1.term@ && t[j].1@==ids[j]@
    }
    pub open spec fn reason_given(s:Text)->bool {
        exists|j:int|0<=j<s.len() && !fields::space(#[trigger] s[j] as int)
    }
    pub open spec fn accepted(t:Seq<(&str,&str)>,names:Seq<&str>,verdict:Text,reason:Text)->bool {
        &&& reason_given(reason)
        &&& verdict=="unrelated"@ && names.len()==0 ||
            (verdict=="related"@ || verdict=="uncertain"@) && names.len()>0
        &&& forall|j:int|0<=j<names.len() ==> #[trigger] topics::resolved(t,names,j)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==reason_given(reason@)))]
fn nonblank(reason: &str) -> bool {
    let chars: Vec<char> = reason.chars().collect();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=chars.len(),chars@==reason@,
        forall|j:int|0<=j<i ==> fields::space(#[trigger] chars@[j] as int),
        decreases chars.len()-i))]
    while i < chars.len() {
        if !fields::whitespace(chars[i]) {
            return true;
        }
        i += 1;
    }
    false
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.len()==s.len(),forall|j:int|0<=j<s.len() ==> (#[trigger] r@[j])@==s[j]@))]
fn references(s: &[String]) -> Vec<&str> {
    let mut out = Vec::<&str>::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant out.len()<=s.len(),
        forall|j:int|0<=j<out.len() ==> (#[trigger] out@[j])@==s[j]@,decreases s.len()-out.len()))]
    while out.len() < s.len() {
        out.push(s[out.len()].as_str());
    }
    out
}

#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures
    s.len()!=ids.len() ==> !ok,
    s.len()==ids.len() ==> exists|table:Seq<(&str,&str)>,names:Seq<&str>|
        #[trigger] cited(table,s@,ids@) && names.len()==words.len() &&
        (forall|j:int|0<=j<words.len() ==> (#[trigger] names[j])@==words[j]@) &&
        ok==#[trigger] accepted(table,names,verdict@,reason@)))]
pub fn review(s: &Rules, ids: &[String], words: &[String], verdict: &str, reason: &str) -> bool {
    if s.len() != ids.len() {
        return false;
    }
    let mut table = Vec::<(&str, &str)>::new();
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant table.len()<=s.len()==ids.len(),
        forall|j:int|0<=j<table.len() ==> (#[trigger] table@[j]).0@==s@[j].1.term@ && table@[j].1@==ids[j]@,
        decreases s.len()-table.len()))]
    while table.len() < s.len() {
        let i = table.len();
        table.push((s[i].1.term.as_str(), ids[i].as_str()));
    }
    let names = references(words);
    let ok = topics::validate(&table, &names, verdict, nonblank(reason));
    #[cfg(verus_keep_ghost)]
    proof! {
        assert(cited(table@,s@,ids@));
        assert(ok==accepted(table@,names@,verdict@,reason@));
    }
    ok
}

#[cfg(verus_keep_ghost)]
verus! {
    use super::graph;
    spec fn number(s:Text)->int decreases s.len() {
        if s.len()==0 {0} else {number(s.drop_last())*10+s.last() as int-48}
    }
    proof fn decimal_identity(n:nat)
        ensures number(graph::dec(n as int))==n,
            !graph::dec(n as int).contains('/'),
            forall|i:int|0<=i<graph::dec(n as int).len() ==> '0'<= #[trigger] graph::dec(n as int)[i]<='9'
        decreases n
    {
        reveal_with_fuel(graph::digits,2);
        let d=graph::dec(n as int);
        let prefix=if n>=10 {graph::dec((n/10) as int)} else {seq![]};
        let last=(48+n%10) as char;
        if n>=10 {decimal_identity(n/10);}
        assert(d==prefix.push(last));
        assert(d.drop_last() =~= prefix);
        assert(last as int==48+n%10);
        assert(number(prefix)==n/10);
        assert(number(d)==n);
        assert forall|i:int|0<=i<d.len() implies '0'<= #[trigger] d[i]<='9' by {
            if i<prefix.len() {
                assert(d[i]==prefix[i]);
                assert('0'<=graph::dec((n/10) as int)[i]<='9');
            } else {assert(d[i]==last);}
        }
        if d.contains('/') {
            let i=choose|i:int|0<=i<d.len() && d[i]=='/';
            if i<prefix.len() {assert(prefix[i]=='/'); assert(prefix.contains('/'));}
            else {assert(d[i]==last);}
        }
    }

    // A selector goes through inspect before the prefix is interpreted.
    // Its colon is stripped for validation but retained in a person key.
    spec fn selector_char(c:char)->bool {
        'a'<=c<='z' || '0'<=c<='9' || c==':' || '一'<=c<='鿿'
    }
    proof fn selector_prefix(s:Text,n:nat,m:Mapping)
        requires 0<n<=s.len(),s[0]=='p' || s[0]=='t',
            forall|i:int|0<=i<s.len() ==> #[trigger] selector_char(s[i])
        ensures ordinary(spelling(s,n,m))
        decreases n
    {
        reveal_strlit("，。！？：；、,.!?;:…“”‘’「」");
        let marks="，。！？：；、,.!?;:…“”‘’「」"@;
        let c=s[n-1];
        assert(selector_char(c));
        if n==1 {
            assert forall|i:int|0<=i<marks.len() implies #[trigger] marks[i]!=c by {assert(i<20);}
            assert(!signals::drop_char(c));
            assert(spelling(s,0,m)==seq![]);
        } else {
            selector_prefix(s,(n-1) as nat,m);
        }
        let prev=spelling(s,(n-1) as nat,m);
        if c==':' {assert(marks[12]==':');assert(signals::drop_char(c));}
        if !signals::drop_char(c) {
            assert(spelling(s,n,m)==prev.push(c));
            assert(!prev.push(c).contains(':') && !prev.push(c).contains(0 as char));
        }
    }

    proof fn selector_usable(s:Text,m:Mapping)
        requires s.len()>0,s[0]=='p' || s[0]=='t',
            forall|i:int|0<=i<s.len() ==> #[trigger] selector_char(s[i])
        ensures usable(s,m)
    {
        selector_prefix(s,s.len(),m);
        assert forall|i:int|0<=i<s.len() implies !#[trigger] control(s[i]) by {assert(selector_char(s[i]));}
        assert(selector_char(s.last()));
    }

    pub proof fn person_selector(id:i64,name:Text,m:Mapping)
        requires id>0
        ensures ({
            let s=topics::stored(name,Some(id));
            usable(s,m) && topics::kind(s) is Person && requested(s,m)==s
        })
    {
        reveal_strlit("person:");
        let s=topics::stored(name,Some(id));
        decimal_identity(id as nat);
        assert(s.take(7) =~= "person:"@);
        assert forall|i:int|0<=i<s.len() implies #[trigger] selector_char(s[i]) by {
            if i<7 {assert(s[i]=="person:"@[i]);}
            else {assert(s[i]==graph::dec(id as int)[i-7]);}
        }
        selector_usable(s,m);
    }

    pub proof fn term_selector(name:Text,m:Mapping)
        requires han(name)
        ensures ({
            let s="term:"@+name;
            usable(s,m) && topics::kind(s) is Term && requested(s,m)==norm(name,m)
        })
    {
        reveal_strlit("term:");
        reveal_strlit("person:");
        let s="term:"@+name;
        if s.len()>=7 {assert(s.take(7)[0]=='t');}
        assert(s.take(5) =~= "term:"@);
        assert(s.skip(5) =~= name);
        assert forall|i:int|0<=i<s.len() implies #[trigger] selector_char(s[i]) by {
            if i<5 {assert(s[i]=="term:"@[i]);}
            else {assert(s[i]==name[i-5]);}
        }
        selector_usable(s,m);
    }

    pub proof fn qualified(o:i64,k:Text)
        requires o>=0
        ensures topics::scope(o,k).contains('/')
    {
        assert(topics::scope(o,k)[graph::dec(o as int).len() as int]=='/');
    }

    // Neither the owner's decimal spelling nor a person's ID can be
    // confused with a delimiter embedded in another user's ordinary term.
    pub proof fn scoped_identity(x:i64,y:i64,k:Text,l:Text)
        requires x>=0, y>=0
        ensures (topics::scope(x,k)==topics::scope(y,l))==(x==y && k==l)
    {
        if topics::scope(x,k)!=topics::scope(y,l) {return;}
        decimal_identity(x as nat);
        decimal_identity(y as nat);
        let a=graph::dec(x as int);
        let b=graph::dec(y as int);
        let s=topics::scope(x,k);
        if a.len()<b.len() {
            assert(s[a.len() as int]=='/');
            assert(b[a.len() as int]=='/');
            assert(b.contains('/'));
        } else if b.len()<a.len() {
            assert(s[b.len() as int]=='/');
            assert(a[b.len() as int]=='/');
            assert(a.contains('/'));
        }
        assert(a =~= s.take(a.len() as int));
        assert(b =~= s.take(b.len() as int));
        assert(k =~= s.skip(a.len() as int+1));
        assert(l =~= s.skip(b.len() as int+1));
    }

    proof fn personal(k:Text,id:i64)
        requires id>0
        ensures !ordinary(topics::stored(k,Some(id))),
            number(topics::stored(k,Some(id)).skip(7))==id
    {
        reveal_strlit("person:");
        let s=topics::stored(k,Some(id));
        assert(s[6]==':');
        assert(s.contains(':'));
        assert(s.skip(7) =~= graph::dec(id as int));
        decimal_identity(id as nat);
    }

    pub proof fn person_key(k:Text,id:i64,l:Text,other:i64)
        requires id>0,other>0
        ensures !ordinary(topics::stored(k,Some(id))),
            (topics::stored(k,Some(id))==topics::stored(l,Some(other)))==(id==other)
    {
        personal(k,id);
        personal(l,other);
    }

    proof fn identities(member:i64,x:Row,y:Row)
        requires valid_row(member,x),valid_row(member,y)
        ensures (topics::scope(x.owner,x.storage@)==topics::scope(y.owner,y.storage@))==(
            x.owner==y.owner && x.rule.person_id==y.rule.person_id &&
            (x.rule.person_id.is_some() || x.name@==y.name@)),
            (x.storage@==y.storage@ ==> x.rule.person_id==y.rule.person_id)
    {
        scoped_identity(x.owner,y.owner,x.storage@,y.storage@);
        if let Some(id)=x.rule.person_id {personal(x.name@,id);}
        if let Some(id)=y.rule.person_id {personal(y.name@,id);}
    }

    // Compare the two *bound columns*. Neither display text nor serialized
    // rule contents participate in the conflict target.
    pub open spec fn same_primary_key(a:sql::Plan,b:sql::Plan)->bool {
        a.args@[0]==b.args@[0] && match (a.args@[1],b.args@[1]) {
            (Param(k),Param(l))=>k@==l@,
            _=>false,
        }
    }

    pub proof fn conflict_target(x:Edit,y:Edit,a:sql::Plan,b:sql::Plan,u:Text,v:Text,m:Mapping)
        requires !(x.action is Remove),!(y.action is Remove),
            arguments(x,u,a),arguments(y,v,b),
            accepts(*x.rule,m),accepts(*y.rule,m),
            x.key@==stored(*x.rule,m),y.key@==stored(*y.rule,m)
        ensures same_primary_key(a,b)==(x.owner==y.owner && x.rule.person_id==y.rule.person_id &&
            (x.rule.person_id.is_some() || norm(x.rule.term@,m)==norm(y.rule.term@,m)))
    {
        if let Some(id)=x.rule.person_id {personal(norm(x.rule.term@,m),id);}
        if let Some(id)=y.rule.person_id {personal(norm(y.rule.term@,m),id);}
    }

    // A raw name can itself spell someone else's scoped ID. Both kinds
    // of ambiguity are rejected, even when one of the hits is an ID.
    pub proof fn ambiguous(table:Seq<(&str,&str)>,names:Seq<&str>,i:int,j:int,p:int,
        verdict:Text,reason:Text)
        requires 0<=i<j<table.len(),0<=p<names.len(),
            topics::hit(table[i],names[p]),topics::hit(table[j],names[p])
        ensures !accepted(table,names,verdict,reason)
    {
        if accepted(table,names,verdict,reason) {
            assert(topics::resolved(table,names,p));
            let k=choose|k:int| #[trigger] topics::sole(table,names[p],k) &&
                (forall|q:int|0<=q<p ==> !#[trigger] topics::hit(table[k],names[q]));
            assert(i==k && j==k);
        }
    }
    pub proof fn single_reference(table:Seq<(&str,&str)>,i:int,name:&str,reason:Text)
        requires 0<=i<table.len(),name@==table[i].1@,reason_given(reason),
            forall|j:int|0<=j<table.len() && j!=i ==> (#[trigger] table[j]).0@!=name@ && table[j].1@!=name@
        ensures accepted(table,seq![name],"related"@,reason),
            accepted(table,seq![name],"uncertain"@,reason)
    {
        assert forall|j:int|0<=j<table.len() && #[trigger] topics::hit(table[j],name)
            implies j==i by {assert(table[j].0@==name@ || table[j].1@==name@);}
        assert(topics::sole(table,name,i));
        assert(topics::sole(table,seq![name][0],i));
        assert(topics::resolved(table,seq![name],0));
    }

    // Membership in the second projection is equivalent to existence
    // of a non-target row carrying this complete ordered payload.
    pub proof fn in_rest(s:Seq<Row>,n:nat,o:i64,k:Text,v:Saved)
        requires n<=s.len()
        ensures partition(s,n,o,k).1.contains(v)==(exists|i:int|0<=i<n &&
            !target(s[i],o,k) && #[trigger] image(s[i])==v)
        decreases n
    {
        if n==0 {return;}
        let m=(n-1) as nat;
        in_rest(s,m,o,k,v);
        let a=partition(s,m,o,k).1;
        let b=partition(s,n,o,k).1;
        reveal_with_fuel(partition,2);
        assert(a.len()<=b.len()<=a.len()+1);
        if b.contains(v) {
            let j=choose|j:int|0<=j<b.len() && b[j]==v;
            if j<a.len() {
                assert(a[j]==v);
                assert(a.contains(v));
                let i=choose|i:int|0<=i<m && !target(s[i],o,k) && #[trigger] image(s[i])==v;
                assert(i<n);
            } else {
                assert(!target(s[n-1],o,k) && image(s[n-1])==v);
            }
        }
        if exists|i:int|0<=i<n && !target(s[i],o,k) && #[trigger] image(s[i])==v {
            let i=choose|i:int|0<=i<n && !target(s[i],o,k) && #[trigger] image(s[i])==v;
            if i<m {
                assert(a.contains(v));
                let j=choose|j:int|0<=j<a.len() && a[j]==v;
                assert(b[j]==v);
            } else {
                assert(b[a.len() as int]==v);
            }
            assert(b.contains(v));
        }
    }

    pub proof fn survivor(before:Seq<Row>,after:Seq<Row>,o:i64,k:Text,r:Rule,op:Action,n:usize,i:int)
        requires exact(before,after,o,k,r,op,n),0<=i<before.len(),!target(before[i],o,k)
        ensures exists|j:int|0<=j<after.len() && !target(after[j],o,k) &&
            #[trigger] image(after[j])==image(before[i]) &&
            after[j].rule.person_id==before[i].rule.person_id &&
            strings(after[j].rule.aliases@)==strings(before[i].rule.aliases@) &&
            strings(after[j].rule.context@)==strings(before[i].rule.context@)
    {
        let v=image(before[i]);
        in_rest(before,before.len(),o,k,v);
        in_rest(after,after.len(),o,k,v);
        assert(partition(before,before.len(),o,k).1.contains(v));
        assert(partition(after,after.len(),o,k).1.contains(v));
        let j=choose|j:int|0<=j<after.len() && !target(after[j],o,k) && #[trigger] image(after[j])==v;
        assert(image(after[j])==image(before[i]));
    }

    // A replacement with the same ID and same number of aliases is
    // rejected if even one original spelling was changed.
    fn alias_mismatch(a:&Rule,b:&Rule,i:usize)->(ok:bool)
        requires a.person_id==b.person_id,a.aliases.len()==b.aliases.len(),
            i<a.aliases.len(),a.aliases@[i as int]@!=b.aliases@[i as int]@
        ensures !ok
    {
        let ok=same(a,b);
        assert(strings(a.aliases@)[i as int]!=strings(b.aliases@)[i as int]);
        ok
    }

    // Distinguish an observed expansion from a verified case table. Each
    // admissible result below is an arbitrary nonempty ordinary key.
    pub fn one_scalar(c:char,piece:&str)->(r:Option<String>)
        requires !signals::direct(c),!control(c),ordinary(piece@)
        ensures r.is_some(),r.unwrap()@==piece@
    {
        let mut word=String::new();
        word.push(c);
        let lower=|_:char| -> (result:String)
            ensures result@==piece@
        {piece.to_owned()};
        let result=key(&word,&lower);
        proof {
            assert(!simple(word@));
            assert(clean(word@));
            let actual=if result.is_some() {result.unwrap()} else {
                choose|out:String| #[trigger] observed(word@,&lower,out) && !ordinary(out@)
            };
            assert(observed(word@,&lower,actual));
            reveal_with_fuel(signals::stripped,2);
            assert(signals::stripped(word@,1) =~= seq![c]);
            assert(expanded(seq![c],1,&lower,actual@));
            reveal_with_fuel(expanded,3);
            let (base,x)=choose|base:Seq<char>,x:String|
                expanded(seq![c],0,&lower,base) && #[trigger] emitted(&lower,c,x,base,actual@);
            assert(base.len()==0);
            assert(lower.ensures((c,),x));
            assert(actual@ =~= piece@);
            assert(result.is_some());
        }
        result
    }

    fn inconsistent_expansion(c:char,a:&str,b:&str)
        requires !signals::direct(c),!control(c),ordinary(a@),ordinary(b@),a@!=b@
    {
        let first=one_scalar(c,a);
        let second=one_scalar(c,b);
        assert(first.is_some() && second.is_some() && first.unwrap()@!=second.unwrap()@);
    }

    // This entire interval reaches the scalar callback. No case mapping
    // is asserted for it.
    proof fn external_range(c:char)
        requires 0x391<=c as int<=0x3a9
        ensures !signals::direct(c), !control(c)
    {
        reveal_strlit("，。！？：；、,.!?;:…“”‘’「」");
        let marks="，。！？：；、,.!?;:…“”‘’「」"@;
        assert forall|i:int|0<=i<marks.len() implies #[trigger] marks[i]!=c by {
            assert(0<=i<20);
        }
    }
}
