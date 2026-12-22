//! Serde adapter for the CLI and replacement uploader. The domain owns
//! field names, missing-field behavior and business defaults.
use crate::domain::fields::Atom;
use serde_json::Value;

pub fn cookies(info: &Value) -> Option<Vec<crate::domain::cookies::Object<'_>>> {
    use crate::domain::cookies;
    info[cookies::key()]
        .as_array()
        .map(|list| list.iter().map(fields).collect())
}

pub fn atom(v: &Value) -> Atom<'_> {
    match v {
        Value::String(s) => Atom::Text(s.as_bytes()),
        Value::Number(n) => n.as_i64().map_or(Atom::Other, Atom::Integer),
        Value::Array(a) => Atom::List(a.len()),
        Value::Bool(b) => Atom::Flag(*b),
        Value::Null => Atom::Null,
        Value::Object(_) => Atom::Other,
    }
}

pub fn fields(v: &Value) -> Vec<(&str, Atom<'_>)> {
    v.as_object()
        .into_iter()
        .flatten()
        .map(|(k, v)| {
            let value = match v {
                Value::Object(o) => crate::domain::fields::object(
                    &o.iter()
                        .map(|(key, child)| (key.as_str(), atom(child)))
                        .collect::<Vec<_>>(),
                ),
                _ => atom(v),
            };
            (k.as_str(), value)
        })
        .collect()
}
