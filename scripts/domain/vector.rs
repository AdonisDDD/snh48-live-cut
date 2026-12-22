//! Self-contained chapter artwork. The XML parser and rasterizer provide
//! observations. The accepted syntax, canvas and pixel policy live here.
#[cfg(verus_keep_ghost)]
use vstd::prelude::*;

#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn shape(tag:&str)->bool {
        tag@=="g"@ || tag@=="path"@ || tag@=="circle"@ || tag@=="ellipse"@ || tag@=="rect"@ ||
            tag@=="line"@ || tag@=="polygon"@ || tag@=="polyline"@
    }
    pub open spec fn known(k:&str)->bool{
        k@=="d"@ || k@=="fill"@ || k@=="stroke"@ || k@=="stroke-width"@ || k@=="stroke-linecap"@ ||
        k@=="stroke-linejoin"@ || k@=="opacity"@ || k@=="fill-opacity"@ || k@=="stroke-opacity"@ ||
        k@=="points"@ || k@=="transform"@ || k@=="x"@ || k@=="y"@ || k@=="cx"@ || k@=="cy"@ ||
        k@=="rx"@ || k@=="ry"@ || k@=="r"@ || k@=="width"@ || k@=="height"@ ||
        k@=="x1"@ || k@=="x2"@ || k@=="y1"@ || k@=="y2"@
    }
    pub open spec fn link(s:Seq<char>,i:int)->bool{
        &&& s[i]=='u' || s[i]=='U'
        &&& s[i+1]=='r' || s[i+1]=='R'
        &&& s[i+2]=='l' || s[i+2]=='L'
    }
    pub open spec fn local(s:Seq<char>)->bool{
        forall |i:int|0<=i && i+2<s.len() ==> !#[trigger] link(s,i)
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(element && ns.is_some() && ns.unwrap()@=="http://www.w3.org/2000/svg"@ && shape(tag))))]
pub fn allowed(element: bool, ns: Option<&str>, tag: &str) -> bool {
    element
        && matches!(ns,Some(n) if n=="http://www.w3.org/2000/svg")
        && (tag == "path"
            || tag == "g"
            || tag == "circle"
            || tag == "ellipse"
            || tag == "rect"
            || tag == "line"
            || tag == "polygon"
            || tag == "polyline")
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==local(value@)))]
fn standalone(value: &str) -> bool {
    let s: Vec<char> = value.chars().collect();
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant s@==value@,i<=s.len(),
        forall|k:int| 0<=k<i ==> !#[trigger] link(s@,k),decreases s.len()-i))]
    while s.len() - i >= 3 {
        if matches!(s[i], 'u' | 'U')
            && matches!(s[i + 1], 'r' | 'R')
            && matches!(s[i + 2], 'l' | 'L')
        {
            #[cfg(verus_keep_ghost)]
            proof! {assert(link(s@,i as int));}
            return false;
        }
        i += 1;
    }
    true
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r==(namespace.is_none() && known(k) && local(value@))))]
pub fn attribute(namespace: Option<&str>, k: &str, value: &str) -> bool {
    namespace.is_none()
        && (k == "d"
            || k == "fill"
            || k == "stroke"
            || k == "stroke-width"
            || k == "stroke-linecap"
            || k == "stroke-linejoin"
            || k == "opacity"
            || k == "fill-opacity"
            || k == "stroke-opacity"
            || k == "points"
            || k == "transform"
            || k == "x"
            || k == "y"
            || k == "cx"
            || k == "cy"
            || k == "rx"
            || k == "ry"
            || k == "r"
            || k == "width"
            || k == "height"
            || k == "x1"
            || k == "x2"
            || k == "y1"
            || k == "y2")
        && standalone(value)
}

// Nonnegative binary32 encodings are ordered as unsigned integers. Map
// negative zero to zero. Infinities, NaNs and every negative length exceed
// both upper endpoints (600 = 0x44160000 and 300 = 0x43960000).
#[cfg(verus_keep_ghost)]
verus! {
    pub open spec fn positive(x:u32)->int{if x==0x80000000{0int}else{x as int}}
    pub open spec fn inside(l:u32,t:u32,r:u32,b:u32)->bool{
        positive(l)<=positive(r)<=0x44160000 && positive(t)<=positive(b)<=0x43960000
    }
    pub open spec fn ink(a:Seq<u8>)->bool{
        a.len()==600*300*4 && exists|i:int|0<=i<600*300 && #[trigger] a[4*i+3]!=0
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures r==positive(x)))]
fn zero(x: u32) -> u32 {
    if x == 0x80000000 { 0 } else { x }
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==inside(l,t,r,b)))]
pub fn bounds(l: u32, t: u32, r: u32, b: u32) -> bool {
    zero(l) <= zero(r) && zero(r) <= 0x44160000 && zero(t) <= zero(b) && zero(b) <= 0x43960000
}
#[cfg_attr(verus_keep_ghost,verus_spec(ok=>ensures ok==ink(a@)))]
pub fn visible(a: &[u8]) -> bool {
    if a.len() != 600 * 300 * 4 {
        return false;
    }
    let mut i = 0usize;
    #[cfg_attr(verus_keep_ghost,verus_spec(invariant i<=180000,a.len()==720000,
        forall|k:int|0<=k<i ==> #[trigger] a[4*k+3]==0,decreases 180000-i))]
    while i < 180000 {
        if a[4 * i + 3] != 0 {
            #[cfg(verus_keep_ghost)]
            proof! {assert(exists|k:int|0<=k<600*300 && #[trigger] a[4*k+3]!=0);}
            return true;
        }
        i += 1;
    }
    false
}
#[cfg_attr(verus_keep_ghost,verus_spec(r=>ensures
    r@=="<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"600\" height=\"300\">"@+art@+"</svg>"@))]
pub fn document(art: &str) -> String {
    let mut svg = String::new();
    svg.push_str("<svg xmlns=\"http://www.w3.org/2000/svg\" width=\"600\" height=\"300\">");
    svg.push_str(art);
    svg.push_str("</svg>");
    svg
}

#[cfg(verus_keep_ghost)]
verus! {
    use super::graph::{dec,digits};
    // The shortest decimal for an integer permille. No binary float is
    // involved in the opacity attribute of a drawing or an extra layer.
    pub open spec fn decimal_alpha(v:int)->Seq<char>{
        if v==0{seq!['0']}else if v>=1000{seq!['1']}
        else{seq!['0','.']+if v%100==0{digits((v/100) as nat,1)}
            else if v%10==0{digits((v/10) as nat,2)}else{digits(v as nat,3)}}
    }
    pub open spec fn overlay(pic:Seq<char>,v:int)->Seq<char>{
        if v==0{Seq::empty()}else{"<g opacity=\""@+decimal_alpha(v)+"\">"@+pic+"</g>"@}
    }
    pub open spec fn frame(p:Seq<char>,i:int,v:int,a:Seq<char>)->Seq<char>{
        if v==0 || p.len()==0{Seq::empty()}else{
            "<clipPath id=\"stage"@+dec(i)+"\"><rect width=\"600\" height=\"300\"/></clipPath><g clip-path=\"url(#stage"@+
            dec(i)+")\" opacity=\""@+decimal_alpha(v)+"\"><g transform=\"rotate("@+a+" 300 150)\">"@+p+"</g></g>"@
        }
    }
    pub open spec fn moving(image:Seq<char>,cover:bool,dy:Seq<char>)->Seq<char>{
        if cover || image.len()==0{image}else{
            "<g transform=\"translate(0 "@+dy+")\">"@+image+"</g>"@
        }
    }
    pub open spec fn cropped(pic:Seq<char>,i:int)->Seq<char>{
        "<clipPath id=\"panel"@+dec(i)+"\"><rect width=\"600\" height=\"300\"/></clipPath><g clip-path=\"url(#panel"@+
            dec(i)+")\">"@+pic+"</g>"@
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==decimal_alpha(v as int)))]
pub fn opacity(v: u32) -> String {
    let mut s = String::new();
    if v == 0 {
        s.push('0')
    } else if v >= 1000 {
        s.push('1')
    } else {
        s.push('0');
        s.push('.');
        let (n, w) = match (v % 100, v % 10) {
            (0, _) => (v / 100, 1u8),
            (_, 0) => (v / 10, 2u8),
            _ => (v, 3u8),
        };
        s.push_str(&super::graph::decimal(n as u128, w));
    }
    s
}
#[cfg_attr(verus_keep_ghost,verus_spec(ensures final(s)@==old(s)@+overlay(svg@,v as int)))]
pub fn append(s: &mut String, svg: &str, v: u32) {
    if v != 0 {
        s.push_str("<g opacity=\"");
        s.push_str(&opacity(v));
        s.push_str("\">");
        s.push_str(svg);
        s.push_str("</g>");
    }
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==frame(pic@,i as int,v as int,angle@)))]
pub fn stage(pic: &str, i: usize, v: u32, angle: &str) -> String {
    let mut s = String::new();
    if v == 0 || pic.is_empty() {
        return s;
    }
    let id = super::graph::decimal(i as u128, 0);
    s.push_str("<clipPath id=\"stage");
    s.push_str(&id);
    s.push_str("\"><rect width=\"600\" height=\"300\"/></clipPath><g clip-path=\"url(#stage");
    s.push_str(&id);
    s.push_str(")\" opacity=\"");
    s.push_str(&opacity(v));
    s.push_str("\"><g transform=\"rotate(");
    s.push_str(angle);
    s.push_str(" 300 150)\">");
    s.push_str(pic);
    s.push_str("</g></g>");
    s
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==moving(image@,cover,dy@)))]
pub fn translate(image: String, cover: bool, dy: &str) -> String {
    if cover || image.is_empty() {
        return image;
    }
    let mut s = String::new();
    s.push_str("<g transform=\"translate(0 ");
    s.push_str(dy);
    s.push_str(")\">");
    s.push_str(&image);
    s.push_str("</g>");
    s
}
#[cfg_attr(verus_keep_ghost,verus_spec(s=>ensures s@==cropped(svg@,i as int)))]
pub fn crop(svg: &str, i: usize) -> String {
    let id = super::graph::decimal(i as u128, 0);
    let mut s = String::new();
    s.push_str("<clipPath id=\"panel");
    s.push_str(&id);
    s.push_str("\"><rect width=\"600\" height=\"300\"/></clipPath><g clip-path=\"url(#panel");
    s.push_str(&id);
    s.push_str(")\">");
    s.push_str(svg);
    s.push_str("</g>");
    s
}
