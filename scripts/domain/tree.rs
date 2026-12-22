//! Borrowed JSON projection. Only the traversal of serde_json::Value is
//! external. Lookup never compacts arrays or treats JSON null as absence.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg_attr(verus_keep_ghost, verus_verify)]
pub enum Node<'a, T = &'a [u8]> {
    Absent,
    Null,
    Flag(bool),
    Num(&'a [u8]),
    Text(T),
    Array(Vec<Node<'a, T>>),
    Object(Vec<(&'a str, Node<'a, T>)>),
}
use Node::*;
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn find<'a,T>(o:Seq<(&'a str,Node<'a,T>)>,key:Seq<char>,n:nat)->Node<'a,T>
        decreases n
    {
        if n==0{Absent}else if o[n-1].0@==key{o[n-1].1}else{find(o,key,(n-1) as nat)}
    }
    pub open spec fn field<'a,T>(x:Node<'a,T>,key:&str)->Node<'a,T>{
        match x{Object(o)=>find(o@,key@,o@.len()),_=>Absent}
    }
    pub open spec fn at<'a,T>(x:Node<'a,T>,i:int)->Node<'a,T>{
        match x{Array(a) if 0<=i<a.len()=>a[i],_=>Absent}
    }
    pub open spec fn list<T>(x:Node<T>)->bool{x is Array}
    pub open spec fn items<'a,T>(x:Node<'a,T>)->Seq<Node<'a,T>>{
        match x{Array(a)=>a@,_=>Seq::empty()}
    }
    pub open spec fn string<'a>(x:Node<'a>)->Option<&'a [u8]>{
        match x{Text(t)=>Some(t),_=>None}
    }
    pub open spec fn numeric<'a,T>(x:Node<'a,T>)->Option<&'a [u8]>{
        match x{Num(t)=>Some(t),_=>None}
    }
    pub open spec fn natural(s:Seq<u8>,n:nat)->int decreases n {
        if n==0 {0} else {
            let prior=natural(s,(n-1) as nat);
            let d=s[n-1] as int-48;
            if prior<0 || d<0 || d>9 || prior*10+d>u64::MAX {-1} else {prior*10+d}
        }
    }
    pub open spec fn unsigned<T>(x:Node<T>)->int{
        match x{Num(t) if t.len()>0=>natural(t@,t@.len()),_=>-1}
    }
    pub open spec fn identifier(x:Node)->int {
        match x{Num(t)|Text(t)=>if t.len()>0{super::decimal_value(t@,t@.len())}else{-1},_=>-1}
    }
}
impl<'a, T> Node<'a, T> {
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures *r==field(*self,key)))]
    pub fn key(&self, key: &str) -> &Self {
        if let Object(o) = self {
            let mut i = o.len();
            #[cfg_attr(verus_keep_ghost,verus_spec(invariant
                i<=o.len(),find(o@,key@,i as nat)==field(*self,key),decreases i))]
            while i > 0 {
                #[cfg(verus_keep_ghost)]
                proof! {reveal_with_fuel(find,2);}
                i -= 1;
                if o[i].0 == key {
                    return &o[i].1;
                }
            }
        }
        &Absent
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures *r==at(*self,i as int)))]
    pub fn slot(&self, i: usize) -> &Self {
        match self {
            Array(a) if i < a.len() => &a[i],
            _ => &Absent,
        }
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r@==items(*self)))]
    pub fn rows(&self) -> &[Self] {
        match self {
            Array(a) => a.as_slice(),
            _ => &[],
        }
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==numeric(*self)))]
    pub fn number(&self) -> Option<&'a [u8]> {
        match self {
            Num(t) => Some(*t),
            _ => None,
        }
    }
}
impl<'a> Node<'a> {
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==string(*self)))]
    pub fn text(&self) -> Option<&'a [u8]> {
        match self {
            Text(t) => Some(*t),
            _ => None,
        }
    }
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
        r.is_some()==(identifier(*self)>=0),r.is_some() ==> r.unwrap()==identifier(*self)))]
    pub fn id(&self) -> Option<i64> {
        match self {
            Num(t) | Text(t) => super::decimal(t),
            _ => None,
        }
    }
}
impl<T> Node<'_, T> {
    #[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
        r.is_some()==(unsigned(*self)>=0),r.is_some() ==> r.unwrap()==unsigned(*self)))]
    pub fn uint(&self) -> Option<u64> {
        let t = self.number()?;
        if t.is_empty() {
            return None;
        }
        let mut value = 0i128;
        let mut i = 0usize;
        #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=t.len(),-1<=value<=u64::MAX,
            value==natural(t@,i as nat),decreases t.len()-i))]
        while i < t.len() {
            #[cfg(verus_keep_ghost)]
            proof! {reveal_with_fuel(natural,2);}
            let d = t[i] as i128 - 48;
            let next = value * 10 + d;
            value = if value < 0 || !(0..=9).contains(&d) || next > u64::MAX as i128 {
                -1
            } else {
                next
            };
            i += 1;
        }
        if value < 0 { None } else { Some(value as u64) }
    }
}
