//! Check the chronological input, number all items, and only then select by ID and type.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Slot {
    pub day: i32,
    pub second: i64,
    pub nanos: u32,
    pub id: i64,
    pub radio: bool,
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug)]
pub struct Record<C> {
    pub id: i64,
    pub start: C,
    pub team: String,
    pub radio: bool,
    pub uid: Option<i64>,
    pub title: String,
    pub seconds: Option<i64>,
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(Slot{
    id:row.id,radio:row.radio,day,second,nanos})))]
pub fn position<C>(row: &Record<C>, day: i32, second: i64, nanos: u32) -> Slot {
    Slot {
        id: row.id,
        radio: row.radio,
        day,
        second,
        nanos,
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.id==s.id && r.radio==s.radio && r.uid==Some(uid) && r.start==start &&
    r.team==team && r.title@.len()==0 && r.seconds.is_none()))]
pub fn supplied<C>(s: Slot, uid: i64, start: C, team: String) -> Record<C> {
    Record {
        id: s.id,
        radio: s.radio,
        uid: Some(uid),
        start,
        team,
        title: String::new(),
        seconds: None,
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn ordered(a:Slot,b:Slot)->bool{
        a.day<=b.day && (a.second<b.second || (a.second==b.second &&
            (a.nanos<b.nanos || (a.nanos==b.nanos && a.id<b.id))))
    }
    pub open spec fn chosen(x:Slot,id:Option<i64>,radio:Option<bool>)->bool {
        (id.is_none() || id==Some(x.id)) && (radio.is_none() || radio==Some(x.radio))
    }
    pub open spec fn days(s:Seq<Slot>)->Seq<i32>{
        Seq::new(s.len(),|i:int|s[i].day)
    }
    pub open spec fn numbered(s:Seq<Slot>,i:int)->int {super::boundary::ordinal(days(s),i)}
    pub open spec fn selected(s:Seq<Slot>,id:Option<i64>,radio:Option<bool>,n:nat)->Seq<(usize,usize)>
        decreases n
    {
        if n==0 {Seq::empty()} else {
            let before=selected(s,id,radio,(n-1) as nat);
            if chosen(s[n-1],id,radio) {before.push(((n-1) as usize,numbered(s,n-1) as usize))}
            else {before}
        }
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==ordered(a,b)))]
fn precedes(a: Slot, b: Slot) -> bool {
    a.day <= b.day
        && (a.second < b.second
            || (a.second == b.second && (a.nanos < b.nanos || (a.nanos == b.nanos && a.id < b.id))))
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==((forall |i:int| 0<i<s.len() ==> #[trigger] ordered(s[i-1],s[i])) &&
        (id.is_none() || exists |k:int| 0<=k<s.len() && #[trigger] chosen(s[k],id,radio))),
    r.is_some() ==> r.unwrap()@==selected(s@,id,radio,s.len() as nat),
    r.is_some() ==> forall |k:int| 0<=k<r.unwrap()@.len() ==> ({
        let (pos,n)=#[trigger] r.unwrap()@[k];
        &&& pos<s.len() && 1<=n<=pos+1 && n==numbered(s@,pos as int)
        &&& chosen(s[pos as int],id,radio)
    })))]
pub fn select(s: &[Slot], id: Option<i64>, radio: Option<bool>) -> Option<Vec<(usize, usize)>> {
    let mut kept = Vec::new();
    let mut i = 0usize;
    let mut n = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=s.len(),n<=i,i>0 ==> n==numbered(s@,i-1),
        forall |k:int| 0<k<i ==> #[trigger] ordered(s[k-1],s[k]),
        kept@==selected(s@,id,radio,i as nat),
        (kept@.len()>0)==(exists |k:int| 0<=k<i && #[trigger] chosen(s[k],id,radio)),
        forall |k:int| 0<=k<kept@.len() ==> ({
            let (pos,num)=#[trigger] kept@[k];
            &&& pos<i && 1<=num<=pos+1 && num==numbered(s@,pos as int)
            &&& chosen(s[pos as int],id,radio)
        }),decreases s.len()-i))]
    while i < s.len() {
        let x = s[i];
        if i > 0 && !precedes(s[i - 1], x) {
            return None;
        }
        n = super::daily_number(n, i > 0 && s[i - 1].day == x.day).unwrap();
        #[cfg(verus_keep_ghost)]
        proof! {
            reveal_with_fuel(super::boundary::ordinal,2);
            assert(n==numbered(s@,i as int));
            assert(1<=n<=i+1);
            reveal_with_fuel(selected,2);
        }
        if (id.is_none() || id == Some(x.id)) && (radio.is_none() || radio == Some(x.radio)) {
            kept.push((i, n));
            #[cfg(verus_keep_ghost)]
            proof! {assert(chosen(s[i as int],id,radio));}
        }
        i += 1;
    }
    if id.is_some() && kept.is_empty() {
        return None;
    }
    Some(kept)
}

// Carry the original row through filtering. Each index comes from select
// over the full, unfiltered timeline, including rows of the other kind.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(rows.len()==s.len() &&
        (forall|i:int| 0<i<s.len() ==> #[trigger] ordered(s[i-1],s[i])) &&
        (id.is_none() || exists|i:int|0<=i<s.len() && #[trigger] chosen(s[i],id,radio))),
    r.is_some() ==> ({
        let p=selected(s@,id,radio,s@.len());
        &&& r.unwrap().len()==p.len()
        &&& forall|k:int|0<=k<p.len() ==> p[k].0<rows.len() &&
            #[trigger] r.unwrap()@[k]==(&rows[p[k].0 as int],p[k].1) &&
            p[k].1==numbered(s@,p[k].0 as int)
    })))]
pub fn numbered_rows<'a, T>(
    rows: &'a [T],
    s: &[Slot],
    id: Option<i64>,
    radio: Option<bool>,
) -> Option<Vec<(&'a T, usize)>> {
    if rows.len() != s.len() {
        return None;
    }
    let positions = select(s, id, radio)?;
    let mut out = Vec::new();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=positions.len(),i==out.len(),rows.len()==s.len(),
        forall|k:int|0<=k<positions.len() ==> ({
            let (j,n)=#[trigger] positions@[k];
            &&& j<rows.len() && n==numbered(s@,j as int)
        }),
        forall|k:int|0<=k<i ==> #[trigger] out@[k]==(&rows[positions@[k].0 as int],positions@[k].1),
        decreases positions.len()-i))]
    while i < positions.len() {
        let (j, n) = positions[i];
        out.push((&rows[j], n));
        i += 1;
    }
    Some(out)
}

#[cfg(verus_keep_ghost)]
verus! {
    use super::graph::digits;
    pub open spec fn basename(team:Seq<char>,name:Seq<char>,i:nat,y:int,m:nat,d:nat)->Seq<char>{
        let year=if y<0 {seq!['-']+digits((-y) as nat,4)}
            else if y>9999 {seq!['+']+digits(y as nat,4)} else {digits(y as nat,4)};
        team+seq!['_']+year+digits(m,2)+digits(d,2)+seq!['_']+name+seq!['_']+digits(i,2)+seq!['.','m','p','4']
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r@==basename(team@,name@,index as nat,y as int,m as nat,d as nat)))]
pub fn filename(team: &str, name: &str, index: usize, y: i32, m: u32, d: u32) -> String {
    use super::graph::decimal;
    let mut s = String::new();
    s.push_str(team);
    s.push('_');
    if y < 0 {
        s.push('-');
        s.push_str(&decimal((-(y as i64)) as u128, 4));
    } else {
        if y > 9999 {
            s.push('+')
        }
        s.push_str(&decimal(y as u128, 4));
    }
    s.push_str(&decimal(m as u128, 2));
    s.push_str(&decimal(d as u128, 2));
    s.push('_');
    s.push_str(name);
    s.push('_');
    s.push_str(&decimal(index as u128, 2));
    s.push_str(".mp4");
    #[cfg(verus_keep_ghost)]
    proof! {reveal_strlit(".mp4");}
    s
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Counts {
    pub video: usize,
    pub radio: usize,
    pub status: Option<(bool, bool, bool)>,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn radios(a:Seq<bool>,n:nat)->nat decreases n {
        if n==0 {0} else {radios(a,(n-1) as nat)+if a[n-1]{1nat}else{0nat}}
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.status.is_some()==rows.is_some(),
    rows.is_some() ==> ({
        let s=rows.unwrap()@;
        &&& r.video+r.radio==s.len() && r.radio==radios(s,s.len())
        &&& r.status==Some((s.len()>0,r.video>0,r.radio>0))
        &&& (r.radio>0)==(exists |i:int| 0<=i<s.len() && #[trigger] s[i])
        &&& (r.video>0)==(exists |i:int| 0<=i<s.len() && !(#[trigger] s[i]))
    })))]
pub fn presence(rows: Option<&[bool]>) -> Counts {
    let mut radio = 0usize;
    let mut video = 0usize;
    if let Some(s) = rows {
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant
            radio+video<=s.len(),radio==radios(s@,(radio+video) as nat),
            (radio>0)==(exists |i:int| 0<=i<radio+video && #[trigger] s[i]),
            (video>0)==(exists |i:int| 0<=i<radio+video && !(#[trigger] s[i])),
            decreases s.len()-radio-video))]
        while radio + video < s.len() {
            let i = radio + video;
            #[cfg(verus_keep_ghost)]
            proof! {reveal_with_fuel(radios,2);}
            if s[i] {
                radio += 1;
            } else {
                video += 1;
            }
        }
    }
    Counts {
        video,
        radio,
        status: super::replay_presence(rows.is_some(), video, radio),
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Token<'a> {
    pub raw: &'a str,
    pub bytes: &'a [u8],
    pub value: bool,
}
// str::trim and str::as_bytes supply the views of the same argument.
#[cfg_attr(verus_keep_ghost,verus_spec(t=>ensures t.raw==raw,t.bytes==bytes,
    t.value==(trimmed@.len()>0 && bytes.len()>0 && bytes[0]!=45)))]
pub fn token<'a>(raw: &'a str, bytes: &'a [u8], trimmed: &str) -> Token<'a> {
    Token {
        raw,
        bytes,
        value: !trimmed.is_empty() && !bytes.is_empty() && bytes[0] != 45,
    }
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Clone, Copy)]
pub struct Args {
    pub date: Option<usize>,
    pub member: Option<usize>,
    pub json: bool,
    pub pending: u8,
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.1==(if code@=="invalid_arguments"@ || code@=="member_unresolved"@ {2int}else{3int}),
    r.0@==(if code@=="invalid_arguments"@ {"check_arguments"@}
        else if code@=="member_unresolved"@ {"specify_member_id"@}
        else if code@=="credentials_unavailable"@ {"configure_locally"@}
        else if code@=="adapter_unavailable"@ {"configure_replay"@}
        else {"check_source"@})))]
pub fn failure(code: &str) -> (&'static str, i32) {
    let arguments = code == "invalid_arguments";
    let member = code == "member_unresolved";
    let next = if arguments {
        "check_arguments"
    } else if member {
        "specify_member_id"
    } else if code == "credentials_unavailable" {
        "configure_locally"
    } else if code == "adapter_unavailable" {
        "configure_replay"
    } else {
        "check_source"
    };
    (next, super::boundary::query_exit(false, arguments, member))
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn step(x:Args,t:Token,i:usize)->Option<Args>{
        if x.pending>0 {
            if !t.value {None}
            else if x.pending==1 {Some(Args{date:Some(i),pending:0,..x})}
            else {Some(Args{member:Some(i),pending:0,..x})}
        }else if t.raw@=="--date"@ {if x.date.is_none(){Some(Args{pending:1,..x})}else{None}}
        else if t.raw@=="--member"@ {if x.member.is_none(){Some(Args{pending:2,..x})}else{None}}
        else if t.raw@=="--json"@ {if x.json{None}else{Some(Args{json:true,..x})}}
        else if t.value && x.member.is_none(){Some(Args{member:Some(i),..x})}
        else {None}
    }
    pub open spec fn parse(s:Seq<Token>,n:nat)->Option<Args> decreases n {
        if n==0 {Some(Args{date:None,member:None,json:false,pending:0})}
        else {
            let p=parse(s,(n-1) as nat);
            if p.is_none(){None}else{step(p.unwrap(),s[n-1],(n-1) as usize)}
        }
    }
    pub open spec fn value_at(s:Seq<Token>,n:int,i:Option<usize>)->bool {
        i.is_some() ==> i.unwrap()<n && s[i.unwrap() as int].value
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(parse(s@,s.len() as nat).is_some() && parse(s@,s.len() as nat).unwrap().pending==0),
    r.is_some() ==> r==parse(s@,s.len() as nat) && value_at(s@,s.len() as int,r.unwrap().date)
        && value_at(s@,s.len() as int,r.unwrap().member) &&
        (r.unwrap().date.is_some() ==> r.unwrap().date!=r.unwrap().member)))]
pub fn options(s: &[Token<'_>]) -> Option<Args> {
    let mut x = Args {
        date: None,
        member: None,
        json: false,
        pending: 0,
    };
    let mut valid = true;
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant
        i<=s.len(),parse(s@,i as nat)==(if valid {Some(x)} else {None}),
        value_at(s@,i as int,x.date), value_at(s@,i as int,x.member),
        x.date.is_some() ==> x.date!=x.member, x.pending<=2,
        x.pending==1 ==> x.date.is_none(),x.pending==2 ==> x.member.is_none(),
        decreases s.len()-i))]
    while i < s.len() {
        let t = s[i];
        #[cfg(verus_keep_ghost)]
        proof! {reveal_with_fuel(parse,2);}
        if valid {
            let seen = (x.date.is_some(), x.member.is_some(), x.json);
            if x.pending != 0 {
                valid = super::boundary::query_option(seen, x.pending - 1, t.value).is_some();
                if valid {
                    if x.pending == 1 {
                        x.date = Some(i);
                    } else {
                        x.member = Some(i);
                    }
                    x.pending = 0;
                }
            } else if t.raw == "--date" {
                if seen.0 {
                    valid = false;
                } else {
                    x.pending = 1;
                }
            } else if t.raw == "--member" {
                if seen.1 {
                    valid = false;
                } else {
                    x.pending = 2;
                }
            } else if t.raw == "--json" {
                valid = super::boundary::query_option(seen, 2, false).is_some();
                x.json = true;
            } else {
                valid = super::boundary::query_option(seen, 1, t.value).is_some();
                if valid {
                    x.member = Some(i);
                }
            }
        }
        i += 1;
    }
    if valid && x.pending == 0 {
        Some(x)
    } else {
        None
    }
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug)]
pub enum Day {
    Today,
    Yesterday,
    Exact(i32, u32, u32),
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug)]
pub struct Request<'a> {
    pub day: Option<Day>,
    pub member: Option<&'a str>,
}
#[cfg_attr(verus_keep_ghost, verus_verify)]
#[derive(Debug)]
pub struct Failure {
    pub code: &'static str,
    pub next: &'static str,
    pub status: i32,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn civil(raw:&str,data:Seq<u8>)->Option<Day>{
        if raw@=="today"@ || raw@=="今天"@{Some(Day::Today)}
        else if raw@=="yesterday"@ || raw@=="昨天"@{Some(Day::Yesterday)}
        else if let Some((y,m,d))=super::calendar::date(data){Some(Day::Exact(y,m,d))}else{None}
    }
    pub open spec fn date(s:Seq<Token>,x:Args)->Option<Option<Day>>{
        match x.date{None=>Some(None),Some(i)=>match civil(s[i as int].raw,s[i as int].bytes@){Some(d)=>Some(Some(d)),None=>None}}
    }
    pub open spec fn valid(s:Seq<Token>)->bool{
        let a=parse(s,s.len());
        a.is_some() && a.unwrap().pending==0 && date(s,a.unwrap()).is_some()
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(d=>ensures d==civil(raw,bytes@)))]
pub fn civil_day(raw: &str, bytes: &[u8]) -> Option<Day> {
    if raw == "today" || raw == "今天" {
        Some(Day::Today)
    } else if raw == "yesterday" || raw == "昨天" {
        Some(Day::Yesterday)
    } else {
        let (y, m, d) = super::calendar::parse(bytes)?;
        Some(Day::Exact(y, m, d))
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==match day {
    Day::Today=>Some(today),
    Day::Yesterday=>super::calendar::prior(today.0 as int,today.1 as int,today.2 as int),
    Day::Exact(y,m,d)=>Some((y,m,d))}))]
pub fn resolve(day: Day, today: (i32, u32, u32)) -> Option<(i32, u32, u32)> {
    match day {
        Day::Today => Some(today),
        Day::Yesterday => super::calendar::previous(today.0, today.1, today.2),
        Day::Exact(y, m, d) => Some((y, m, d)),
    }
}
#[cfg(verus_keep_ghost)]
verus! {
    fn relative_dates(today:(i32,u32,u32),raw:&[u8]){
        proof {
            reveal_strlit("昨天");reveal_strlit("今天");
            reveal_strlit("yesterday");reveal_strlit("today");
            reveal_strlit("2023-02-29");
        }
        let a=resolve(civil_day("昨天",raw).unwrap(),today);
        let b=resolve(civil_day("yesterday",raw).unwrap(),today);
        let invalid:&[u8]=&[50u8,48,50,51,45,48,50,45,50,57];
        let bad=civil_day("2023-02-29",invalid);
        assert(a==b && b==super::calendar::prior(today.0 as int,today.1 as int,today.2 as int));
        assert(bad.is_none());
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(q=>ensures
    q.is_ok()==valid(s@),
    q.is_err() ==> q.unwrap_err().status==2 && q.unwrap_err().code@=="invalid_arguments"@ &&
        q.unwrap_err().next@=="check_arguments"@,
    q.is_ok() ==> ({
        let x=parse(s@,s.len() as nat).unwrap();
        &&& date(s@,x)==Some(q.unwrap().day)
        &&& q.unwrap().member==(match x.member{None=>None,Some(i)=>Some(s[i as int].raw)})
        &&& value_at(s@,s.len() as int,x.date) && value_at(s@,s.len() as int,x.member)
    })))]
pub fn request<'a>(s: &[Token<'a>]) -> Result<Request<'a>, Failure> {
    if let Some(x) = options(s) {
        let day = match x.date {
            Some(i) => civil_day(s[i].raw, s[i].bytes).map(Some),
            None => Some(None),
        };
        if let Some(day) = day {
            let mut member = None;
            if let Some(i) = x.member {
                member = Some(s[i].raw);
            }
            return Ok(Request { day, member });
        }
    }
    let code = "invalid_arguments";
    let (next, status) = failure(code);
    Err(Failure { code, next, status })
}
#[cfg(verus_keep_ghost)]
verus! {
    fn invalid_date(raw:&str,data:&[u8],trimmed:&str)
        requires civil(raw,data@).is_none()
    {
        let arg=token(raw,data,trimmed);
        let flag=Token{raw:"--date",bytes:&[],value:false};
        let s=[flag,arg];
        let result=request(&s);
        proof{reveal_with_fuel(parse,3);assert(!valid(s@));}
        assert(result.is_err() && result.unwrap_err().status==2);
    }
    fn missing_value(raw:&str,data:&[u8],trimmed:&str)
        requires data.len()>0,data[0]==45
    {
        let flag=Token{raw:"--member",bytes:&[],value:false};
        let s=[flag,token(raw,data,trimmed)];
        let result=request(&s);
        proof{reveal_with_fuel(parse,3);assert(!valid(s@));}
        assert(result.is_err() && result.unwrap_err().code@=="invalid_arguments"@);
    }
}
