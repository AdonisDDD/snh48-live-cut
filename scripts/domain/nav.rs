//! Shared typed boundary for both curl and reqwest. Require JSON objects at
//! both levels. Serde's derived struct alone also accepts positional arrays.
use crate::domain::session::Reply;
use serde::{
    Deserialize, Deserializer,
    de::{MapAccess, Visitor, value::MapAccessDeserializer},
};
use std::{fmt, marker::PhantomData};

#[derive(Deserialize)]
struct Envelope {
    code: i64,
    #[serde(deserialize_with = "object")]
    data: Identity,
}
#[derive(Deserialize)]
struct Identity {
    #[serde(rename = "isLogin")]
    logged_in: bool,
    mid: Uid,
}
#[derive(Deserialize)]
#[serde(untagged)]
enum Uid {
    Number(u64),
    Text(String),
}

fn object<'de, D: Deserializer<'de>, T: Deserialize<'de>>(d: D) -> Result<T, D::Error> {
    struct OnlyMap<T>(PhantomData<T>);
    impl<'de, T: Deserialize<'de>> Visitor<'de> for OnlyMap<T> {
        type Value = T;
        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("JSON object")
        }
        fn visit_map<A: MapAccess<'de>>(self, a: A) -> Result<T, A::Error> {
            T::deserialize(MapAccessDeserializer::new(a))
        }
    }
    d.deserialize_map(OnlyMap(PhantomData))
}

pub fn decode(http: u16, body: &[u8]) -> Option<Reply> {
    let mut json = serde_json::Deserializer::from_slice(body);
    let envelope: Envelope = object(&mut json).ok()?;
    json.end().ok()?;
    Some(Reply {
        http,
        code: envelope.code,
        logged_in: envelope.data.logged_in,
        uid: match envelope.data.mid {
            Uid::Number(n) => n.to_string().into_bytes(),
            Uid::Text(s) => s.into_bytes(),
        },
    })
}
