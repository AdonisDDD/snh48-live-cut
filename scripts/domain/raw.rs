//! Compact JSON string arrays written by the local evidence ledger. UTF-8
//! comes from Rust strings. Only ASCII delimiters and escapes change bytes.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
enum Mode {
    Start,
    First,
    Next,
    Text,
    Slash,
    U,
    Zero,
    High,
    Low(bool),
    Closed,
    End,
    Bad,
}
use Mode::*;
#[cfg(verus_keep_ghost)]
verus! {
    spec fn short(b:u8)->bool{b==8 || b==9 || b==10 || b==12 || b==13}
    spec fn nibble(b:u8)->int{
        if 48<=b<=57 {b-48} else if 97<=b<=102 {b-87} else {-1}
    }
    spec fn symbol(b:int)->u8{if b<10{(b+48) as u8}else{(b+87) as u8}}
    spec fn transition(m:Mode,b:u8)->(Mode,Option<u8>){
        let err=(Bad,None);
        match m{
            Start=>if b==91{(First,None)}else{err},
            First|Next=>if b==34{(Text,None)}else if m==First && b==93{(End,None)}else{err},
            Text=>if b==34{(Closed,None)}else if b==92{(Slash,None)}
                else if b>=32{(Text,Some(b))}else{err},
            Slash=>match b{
                34|92=>(Text,Some(b)),98=>(Text,Some(8)),116=>(Text,Some(9)),
                110=>(Text,Some(10)),102=>(Text,Some(12)),114=>(Text,Some(13)),
                117=>(U,None),_=>err
            },
            U=>if b==48{(Zero,None)}else{err},
            Zero=>if b==48{(High,None)}else{err},
            High=>if b==48 || b==49{(Low(b==49),None)}else{err},
            Low(hi)=>{
                let n=(nibble(b)+if hi{16int}else{0int}) as u8;
                if nibble(b)>=0 && !short(n){(Text,Some(n))}else{err}
            },
            Closed=>if b==44{(Next,None)}else if b==93{(End,None)}else{err},
            End|Bad=>err,
        }
    }
    struct State{mode:Mode,word:Seq<u8>,rows:Seq<Seq<u8>>}
    spec fn apply(s:State,b:u8)->State{
        let t=transition(s.mode,b);
        if t.0==Closed{State{mode:Closed,word:Seq::empty(),rows:s.rows.push(s.word)}}
        else {State{mode:t.0,word:if t.1.is_some(){s.word.push(t.1.unwrap())}else{s.word},rows:s.rows}}
    }
    spec fn run(s:Seq<u8>)->State decreases s.len(){
        if s.len()==0{State{mode:Start,word:Seq::empty(),rows:Seq::empty()}}
        else{apply(run(s.drop_last()),s.last())}
    }
    pub closed spec fn parsed(s:Seq<u8>)->Option<Seq<Seq<u8>>>{
        if run(s).mode==End{Some(run(s).rows)}else{None}
    }
    proof fn forward(s:Seq<u8>,b:u8)
        ensures run(s.push(b))==apply(run(s),b)
    {
        assert(s.push(b).drop_last()==s);
        reveal_with_fuel(run,2);
    }
    pub open spec fn rows(v:Seq<Vec<u8>>)->Seq<Seq<u8>>{v.map_values(|b:Vec<u8>|b@)}
    pub open spec fn values(v:Seq<&[u8]>)->Seq<Seq<u8>>{v.map_values(|b:&[u8]|b@)}
}
#[cfg_attr(verus_keep_ghost,verus_spec(t=>ensures t==transition(m,b)))]
fn step(m: Mode, b: u8) -> (Mode, Option<u8>) {
    match (m, b) {
        (Start, 91) => (First, None),
        (First | Next, 34) => (Text, None),
        (First | Closed, 93) => (End, None),
        (Closed, 44) => (Next, None),
        (Text, 34) => (Closed, None),
        (Text, 92) => (Slash, None),
        (Text, 32..=255) | (Slash, 34 | 92) => (Text, Some(b)),
        (Slash, 98) => (Text, Some(8)),
        (Slash, 116) => (Text, Some(9)),
        (Slash, 110) => (Text, Some(10)),
        (Slash, 102) => (Text, Some(12)),
        (Slash, 114) => (Text, Some(13)),
        (Slash, 117) => (U, None),
        (U, 48) => (Zero, None),
        (Zero, 48) => (High, None),
        (High, 48 | 49) => (Low(b == 49), None),
        (Low(hi), _) => {
            let d = match b {
                48..=57 => b - 48,
                97..=102 => b - 87,
                _ => return (Bad, None),
            };
            let n = if hi { d + 16 } else { d };
            if matches!(n, 8 | 9 | 10 | 12 | 13) {
                (Bad, None)
            } else {
                (Text, Some(n))
            }
        }
        _ => (Bad, None),
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(out=>ensures
    out.is_some()==parsed(s@).is_some(),
    out.is_some() ==> rows(out.unwrap()@)==parsed(s@).unwrap()))]
pub fn decode(s: &[u8]) -> Option<Vec<Vec<u8>>> {
    let mut fields = Vec::new();
    let mut word = Vec::new();
    let mut mode = Start;
    let mut i = 0usize;
    #[cfg(verus_keep_ghost)]
    proof! {assert(rows(fields@) =~= Seq::<Seq<u8>>::empty());}
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=s.len(),
        run(s@.take(i as int))==(State{mode,word:word@,rows:rows(fields@)}),decreases s.len()-i))]
    while i < s.len() {
        let (next, value) = step(mode, s[i]);
        #[cfg(verus_keep_ghost)]
        proof! {forward(s@.take(i as int),s[i as int]);
        assert(s@.take(i as int).push(s[i as int])==s@.take(i+1));}
        mode = next;
        if matches!(mode, Closed) {
            #[cfg(verus_keep_ghost)]
            proof! {assert(rows(fields@.push(word)) =~= rows(fields@).push(word@));}
            fields.push(word);
            word = Vec::new();
        } else if let Some(b) = value {
            word.push(b);
        }
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(s@.take(i as int)==s@);}
    if matches!(mode, End) {
        Some(fields)
    } else {
        None
    }
}

#[cfg(verus_keep_ghost)]
verus! {
    pub closed spec fn quote(b:u8)->Seq<u8>{
        match b{
            34|92=>seq![92u8,b],
            8=>seq![92u8,98],9=>seq![92u8,116],10=>seq![92u8,110],
            12=>seq![92u8,102],13=>seq![92u8,114],
            _=>if b<32{seq![92u8,117,48,48,symbol(b as int/16),symbol(b as int%16)]}else{seq![b]}
        }
    }
    pub open spec fn text(s:Seq<u8>,n:nat)->Seq<u8> decreases n{
        if n==0{Seq::empty()}else{text(s,(n-1) as nat)+quote(s[n-1])}
    }
    pub open spec fn array(a:Seq<&[u8]>,n:nat)->Seq<u8> decreases n{
        if n==0{seq![91u8]}else{let t=array(a,(n-1) as nat);
            let prefix=if n==1{t}else{t.push(44u8)};
            (prefix.push(34u8)+text(a[n-1]@,a[n-1]@.len())).push(34u8)}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ensures
    final(v)@==old(v)@.push(b),run(final(v)@)==apply(run(old(v)@),b)))]
fn put(v: &mut Vec<u8>, b: u8) {
    #[cfg(verus_keep_ghost)]
    proof! {forward(v@,b);}
    v.push(b);
}
#[cfg_attr(verus_keep_ghost,verus_spec(ensures
    final(v)@==old(v)@+quote(b),
    run(old(v)@).mode==Text ==> run(final(v)@)==(State{mode:Text,word:run(old(v)@).word.push(b),rows:run(old(v)@).rows})))]
fn escape(v: &mut Vec<u8>, b: u8) {
    if b >= 32 && b != 34 && b != 92 {
        put(v, b);
    } else {
        put(v, 92);
        match b {
            34 | 92 => put(v, b),
            8 => put(v, 98),
            9 => put(v, 116),
            10 => put(v, 110),
            12 => put(v, 102),
            13 => put(v, 114),
            _ => {
                put(v, 117);
                put(v, 48);
                put(v, 48);
                put(v, 48 + b / 16);
                let d = b % 16;
                put(v, if d < 10 { d + 48 } else { d + 87 });
            }
        }
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(v@ =~= old(v)@+quote(b));}
}
#[cfg_attr(verus_keep_ghost,verus_spec(ensures
    final(v)@==old(v)@.push(34u8)+text(word@,word.len() as nat)+seq![34u8],
    (run(old(v)@).mode==First || run(old(v)@).mode==Next) && run(old(v)@).word.len()==0 ==>
        run(final(v)@)==(State{mode:Closed,word:Seq::empty(),rows:run(old(v)@).rows.push(word@)})))]
fn string(v: &mut Vec<u8>, word: &[u8]) {
    #[cfg(verus_keep_ghost)]
    proof! {assert(run(v@).word.len()==0 ==> run(v@).word =~= word@.take(0));}
    put(v, 34);
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=word.len(),
        v@==old(v)@.push(34u8)+text(word@,i as nat),
        (run(old(v)@).mode==First || run(old(v)@).mode==Next) && run(old(v)@).word.len()==0 ==>
            run(v@)==(State{mode:Text,word:word@.take(i as int),rows:run(old(v)@).rows}),
        decreases word.len()-i))]
    while i < word.len() {
        escape(v, word[i]);
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(text,2);
        assert(word@.take(i as int).push(word[i as int])==word@.take(i+1));
        assert(v@==old(v)@.push(34u8)+text(word@,(i+1) as nat));}
        i += 1;
    }
    #[cfg(verus_keep_ghost)]
    proof! {assert(word@.take(i as int)==word@);}
    put(v, 34);
    #[cfg(verus_keep_ghost)]
    proof! {assert(v@ =~= old(v)@.push(34u8)+text(word@,word.len() as nat)+seq![34u8]);}
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures
    v@==array(a@,a.len() as nat).push(93u8), parsed(v@)==Some(values(a@))))]
pub fn encode(a: &[&[u8]]) -> Vec<u8> {
    let mut v = Vec::new();
    put(&mut v, 91);
    let mut i = 0usize;
    #[cfg(verus_keep_ghost)]
    proof! {assert(values(a@).take(0) =~= Seq::empty());}
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=a.len(),v@==array(a@,i as nat),
        run(v@)==(State{mode:if i==0{First}else{Closed},word:Seq::empty(),rows:values(a@).take(i as int)}),
        decreases a.len()-i))]
    while i < a.len() {
        if i > 0 {
            put(&mut v, 44);
        }
        string(&mut v, a[i]);
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal_with_fuel(array,2);
            assert(values(a@).take(i as int).push(a[i as int]@) =~= values(a@).take(i+1));
            assert(v@ =~= array(a@,(i+1) as nat));
        }
        i += 1;
    }
    put(&mut v, 93);
    #[cfg(verus_keep_ghost)]
    proof! {assert(values(a@).take(i as int)==values(a@));}
    v
}
#[cfg(verus_keep_ghost)]
verus! {
    fn roundtrip(a:&[&[u8]]){
        let buf=encode(a);
        let out=decode(&buf).unwrap();
        assert(values(a@).len()==a.len());
        assert(rows(out@).len()==out.len());
        assert(out.len()==a.len());
        assert forall |i:int|0<=i<a.len() implies #[trigger] out[i]@==a[i]@ by {
            assert(rows(out@)[i]==values(a@)[i]);
        }
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(out=>requires
    forall|s:&[u8]| #[trigger] digest.requires((s,)),
    ensures exists|input:&[u8]| #[trigger] digest.ensures((input,),out) &&
        input@==array(a@,a.len() as nat).push(93u8) && parsed(input@)==Some(values(a@))))]
pub fn stamp<H: FnOnce(&[u8]) -> String>(a: &[&[u8]], digest: H) -> String {
    let encoded = encode(a);
    let input = encoded.as_slice();
    let output = digest(input);
    #[cfg(verus_keep_ghost)]
    proof! {assert(digest.ensures((input,),output));}
    output
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==parsed(s@).is_some(),
    r==Some(true) <==> parsed(s@)==Some(values(a@)) && a.len()==7))]
pub fn review(s: &[u8], a: &[&[u8]]) -> Option<bool> {
    let v = decode(s)?;
    if v.len() != 7 || a.len() != 7 {
        #[cfg(verus_keep_ghost)]
        proof! {assert(rows(v@).len()==v.len());assert(values(a@).len()==a.len());}
        return Some(false);
    }
    let fields = [
        v[0].as_slice(),
        v[1].as_slice(),
        v[2].as_slice(),
        v[3].as_slice(),
        v[4].as_slice(),
        v[5].as_slice(),
        v[6].as_slice(),
    ];
    let ok = super::boundary::review_fields(&fields, a);
    #[cfg(verus_keep_ghost)]
    proof! {
        assert forall |i:int|0<=i<7 implies #[trigger] fields[i]@==rows(v@)[i] by{
            assert(i==0||i==1||i==2||i==3||i==4||i==5||i==6);
        }
        if ok{assert(rows(v@) =~= values(a@));}
        if rows(v@)==values(a@){
            assert forall |i:int|0<=i<7 implies #[trigger] fields[i]@==a[i]@ by{
                assert(values(a@)[i]==rows(v@)[i]);
            }
        }
    }
    Some(ok)
}

#[cfg(verus_keep_ghost)]
verus! {
    pub proof fn same_encoding(a:Seq<&[u8]>,b:Seq<&[u8]>,n:nat)
        requires n<=a.len(),n<=b.len(),values(a)==values(b)
        ensures array(a,n)==array(b,n)
        decreases n
    {
        if n>0 {
            same_encoding(a,b,(n-1) as nat);
            assert(a[n-1]@==values(a)[n-1]);
            assert(b[n-1]@==values(b)[n-1]);
            reveal_with_fuel(array,2);
        }
    }

    // Even if the lookup keys happen to agree, all seven observations
    // must still agree byte for byte to recover a prior decision.
    pub fn evidence_pair(prior:&[&[u8]],current:&[&[u8]])->(result:Option<bool>)
        requires prior.len()==7,current.len()==7
        ensures result==Some(values(prior@)==values(current@)),
            forall|i:int| 0<=i<7 && #[trigger] prior@[i]@!=current@[i]@ ==> result==Some(false),
            (array(prior@,7).push(93u8)==array(current@,7).push(93u8))==(result==Some(true))
    {
        let old=encode(prior);
        let new=encode(current);
        let result=review(&old,current);
        proof {
            if values(prior@)==values(current@) {
                same_encoding(prior@,current@,7);
            }
            assert forall|i:int| 0<=i<7 && #[trigger] prior@[i]@!=current@[i]@
                implies result==Some(false) by {
                assert(values(prior@)[i]!=values(current@)[i]);
            }
        }
        result
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(v=>ensures v@==
    seq![91u8,34,117,112,108,111,97,100,45,118,50,34,44]+array(flags@,flags@.len()).push(93u8)+
    seq![44u8,34]+text(digest@,digest@.len())+seq![34u8,93]))]
pub fn request(flags: &[&[u8]], digest: &[u8]) -> Vec<u8> {
    // ["upload-v2", flags, login_digest] without whitespace.
    let mut buf = vec![91u8, 34, 117, 112, 108, 111, 97, 100, 45, 118, 50, 34, 44];
    buf.extend_from_slice(&encode(flags));
    buf.push(44);
    string(&mut buf, digest);
    buf.push(93);
    #[cfg(verus_keep_ghost)]
    proof! {assert(buf@ =~= seq![91u8,34,117,112,108,111,97,100,45,118,50,34,44]+array(flags@,flags@.len()).push(93u8)+
    seq![44u8,34]+text(digest@,digest@.len())+seq![34u8,93]);}
    buf
}
#[cfg(verus_keep_ghost)]
verus! {
    fn saved_review(previous:&[&[u8]],current:&[&[u8]]){
        let data=encode(previous);
        let result=review(&data,current);
        assert(result.is_some());
        assert(result==Some(true) <==> previous.len()==7 && current.len()==7 &&
            forall |i:int|0<=i<7 ==> #[trigger] previous[i]@==current[i]@) by {
            assert(values(previous@).len()==previous.len());
            assert(values(current@).len()==current.len());
            if current.len()==7 && previous.len()==7 &&
                forall |i:int|0<=i<7 ==> #[trigger] previous[i]@==current[i]@{
                assert(values(previous@) =~= values(current@));
            }
            if result==Some(true){
                assert forall |i:int|0<=i<7 implies #[trigger] previous[i]@==current[i]@ by{
                    assert(values(previous@)[i]==values(current@)[i]);
                }
            }
        }
    }
}
