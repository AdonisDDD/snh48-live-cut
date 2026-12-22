//! A response belongs to the exact client that asked for it. The adapters
//! supply transport and typed decoding. No effect is granted on missing data.
use super::{
    authorization::{Attempt, Run},
    editing::same_bytes,
    fields::Fields,
    protocol::{self, State},
};
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r@=="https://api.bilibili.com/x/web-interface/nav"@))]
pub fn endpoint() -> &'static str {
    "https://api.bilibili.com/x/web-interface/nav"
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==(scheme@=="https"@ && port==Some(443u16)
    && host.is_some() && (host.unwrap()@=="api.bilibili.com"@ || host.unwrap()@=="member.bilibili.com"@))))]
pub fn origin(scheme: &str, host: Option<&str>, port: Option<u16>) -> bool {
    let Some(name) = host else {
        return false;
    };
    scheme == "https"
        && port == Some(443)
        && (name == "api.bilibili.com" || name == "member.bilibili.com")
}

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Reply {
    pub http: u16,
    pub code: i64,
    pub logged_in: bool,
    pub uid: Vec<u8>,
}

// Neither a public constructor nor Clone. Rechecking consumes the old grant.
#[cfg_attr(verus_keep_ghost, verus_verify)]
pub struct Checked<C> {
    uid: Vec<u8>,
    client: C,
}
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn valid(owner:Seq<u8>)->bool{
        0<owner.len()<=20 && owner[0]!=48 &&
           forall |i:int| 0<=i<owner.len() ==> 48<=#[trigger] owner[i]<=57
    }
    pub open spec fn matches(owner:Seq<u8>,r:Option<Reply>)->bool{
        &&& r.is_some() && r.unwrap().http==200 && r.unwrap().code==0
        &&& r.unwrap().logged_in && r.unwrap().uid@==owner && valid(owner)
    }
    pub closed spec fn subject<C>(c:Checked<C>)->Seq<u8>{c.uid@}
    pub closed spec fn client<C>(c:Checked<C>)->C{c.client}
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(owner@==local@ && matches(owner@,answer)),
    r.is_some() ==> subject(r.unwrap())==owner@ && client(r.unwrap())==c &&
        answer.is_some() && answer.unwrap().uid@==local@ && answer.unwrap().logged_in))]
pub fn verify<C>(c: C, owner: &[u8], local: &[u8], answer: Option<Reply>) -> Option<Checked<C>> {
    let r = answer?;
    if r.http != 200
        || r.code != 0
        || !r.logged_in
        || !super::identifier(owner)
        || !same_bytes(owner, local)
        || !same_bytes(owner, &r.uid)
    {
        return None;
    }
    Some(Checked {
        uid: r.uid,
        client: c,
    })
}
impl<C> Checked<C> {
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures *r==client(*self)))]
    pub fn get(&self) -> &C {
        &self.client
    }

    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
        r.is_some()==matches(subject(self),answer),
        r.is_some() ==> client(r.unwrap())==client(self) && subject(r.unwrap())==subject(self)
            && answer.unwrap().uid@==subject(self)))]
    pub fn refresh(self, answer: Option<Reply>) -> Option<Self> {
        verify(self.client, &self.uid, &self.uid, answer)
    }
}

#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(subject(*login)==a.account@ && s==State::Review && super::authorization::current(o@,a)
        && (if run.is_some(){super::authorization::automatic(super::fields::field(o@,"workflow")) &&
             super::authorization::scoped(o@,a,run.unwrap())}
            else {super::fields::field(o@,"workflow")==super::fields::Atom::Absent})),
    r.is_some() ==> r==Some(State::Available) &&
        super::fields::string(super::fields::field(o@,"uid")).unwrap()@==subject(*login)))]
pub fn issue<C>(
    login: &Checked<C>,
    s: State,
    o: &Fields<'_>,
    a: Attempt<'_>,
    run: Option<Run<'_>>,
) -> Option<State> {
    if !same_bytes(&login.uid, a.account) {
        return None;
    }
    protocol::issue(s, o, a, run)
}

// Carry the owner selected by the permit query into the actual network
// client. Do not infer an expected UID from the response being checked.
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r.is_some()==(s==State::Available && protocol::bound(o@,files@,u) && valid(u.owner@)),
    r.is_some() ==> r.unwrap().0==State::Used && r.unwrap().1@==u.owner@ &&
        r.unwrap().1@==u.session@ &&
        super::fields::string(super::fields::field(o@,"uid")).unwrap()@==r.unwrap().1@))]
pub fn claim(
    s: State,
    o: &Fields<'_>,
    files: &Fields<'_>,
    u: protocol::Upload<'_>,
) -> Option<(State, Vec<u8>)> {
    let owner = u.owner;
    let next = protocol::spend(s, o, files, u)?;
    if !super::identifier(owner) {
        return None;
    }
    let mut expected = Vec::new();
    expected.extend_from_slice(owner);
    Some((next, expected))
}

// Connect a real recognition result, both workflow modes and the second
// database read. No hypothesis that the caller passed the correct account.
#[cfg(verus_keep_ghost)]
verus! {
    fn before_issue<C>(c:C,expected:&[u8],local:&[u8],answer:Option<Reply>,s:State,o:&Fields,
        a:Attempt,run:Option<Run>)->(r:Option<State>)
        ensures r.is_some()==(expected@==local@ && matches(expected@,answer) &&
            expected@==a.account@ && s==State::Review && super::authorization::current(o@,a)
            && (if run.is_some(){super::authorization::automatic(super::fields::field(o@,"workflow")) &&
                super::authorization::scoped(o@,a,run.unwrap())}
                else {super::fields::field(o@,"workflow")==super::fields::Atom::Absent})),
            r.is_some() ==> answer.is_some() && answer.unwrap().uid@==a.account@ &&
                super::fields::string(super::fields::field(o@,"uid")).unwrap()@==answer.unwrap().uid@
    {
        let checked=verify(c,expected,local,answer)?;
        issue(&checked,s,o,a,run)
    }
    fn before_submit<C>(c:C,expected:&[u8],local:&[u8],first:Option<Reply>,last:Option<Reply>)
        ->(r:Option<Checked<C>>)
        ensures r.is_some()==(expected@==local@ && matches(expected@,first) && matches(expected@,last)),
            r.is_some() ==> client(r.unwrap())==c && subject(r.unwrap())==expected@ &&
                first.unwrap().uid@==last.unwrap().uid@ && last.unwrap().uid@==expected@
    {
        verify(c,expected,local,first)?.refresh(last)
    }
    fn upload<C>(c:C,s:State,o:&Fields,files:&Fields,u:protocol::Upload,local:&[u8],
        first:Option<Reply>,last:Option<Reply>)->(r:Option<Checked<C>>)
        ensures r.is_some()==(s==State::Available && protocol::bound(o@,files@,u) &&
            u.owner@==local@ && matches(u.owner@,first) && matches(u.owner@,last)),
            r.is_some() ==> client(r.unwrap())==c && subject(r.unwrap())==u.owner@ &&
                first.unwrap().uid@==u.session@ && last.unwrap().uid@==u.session@ &&
                super::fields::string(super::fields::field(o@,"uid")).unwrap()@==last.unwrap().uid@
    {
        let (_,expected)=claim(s,o,files,u)?;
        before_submit(c,&expected,local,first,last)
    }
}
