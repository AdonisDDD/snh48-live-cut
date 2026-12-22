//! Shared validation for the account manager and one-use upload gate.
use serde_json::Value;

// Reject duplicate object fields before Value could silently retain only
// the last occurrence. Preserve the complete, original document for clients.
pub fn decode(raw: &[u8]) -> Option<Value> {
    use serde::Deserialize;
    #[derive(Deserialize)]
    struct Login {
        #[serde(rename = "cookie_info")]
        _info: Cookies,
    }
    #[derive(Deserialize)]
    struct Cookies {
        #[serde(rename = "cookies")]
        _rows: Vec<Entry>,
    }
    #[derive(Deserialize)]
    struct Entry {
        #[serde(rename = "name")]
        _key: String,
        #[serde(rename = "value")]
        _value: String,
    }
    serde_json::from_slice::<Login>(raw).ok()?;
    let data: Value = serde_json::from_slice(raw).ok()?;
    Some(data)
}

pub fn identity(data: &Value) -> Option<(&str, &str)> {
    use crate::domain::cookies;
    let rows = crate::observe::cookies(&data[cookies::container()]);
    let (owner, session) = cookies::principal(rows.as_deref())?;
    Some((
        std::str::from_utf8(owner).ok()?,
        std::str::from_utf8(session).ok()?,
    ))
}

// Bind flags to the exact bytes checked by Session::open. Persist only the combined digest.
pub fn request(flags: &[String], login_digest: &str) -> String {
    let flags = flags.iter().map(String::as_bytes).collect::<Vec<_>>();
    crate::integrity::hash(&crate::domain::raw::request(
        &flags,
        login_digest.as_bytes(),
    ))
}
