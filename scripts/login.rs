//! Shared validation for the account manager and one-use upload gate.
use serde_json::Value;
use std::collections::HashMap;

pub fn identity(data: &Value) -> Option<(&str, &str)> {
    let mut fields = HashMap::new();
    for item in data["cookie_info"]["cookies"].as_array()? {
        let key = item["name"].as_str()?;
        let value = item["value"].as_str()?;
        if key.is_empty()
            || !key
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"!#$%&'*+-.^_|\x60~".contains(&b))
            || !value.bytes().all(|b| b.is_ascii_graphic() && b != b';')
            || fields.insert(key, value).is_some()
        {
            return None;
        }
    }
    let uid = *fields.get("DedeUserID")?;
    let session = *fields.get("SESSDATA")?;
    if uid.len() > 20
        || uid.is_empty()
        || uid.starts_with('0')
        || !uid.bytes().all(|b| b.is_ascii_digit())
        || session.is_empty()
        || fields.get("bili_jct")?.is_empty()
    {
        return None;
    }
    Some((uid, session))
}

// Bind flags to the exact bytes checked by Session::open. Persist only the combined digest.
pub fn request(flags: &[String], login_digest: &str) -> Result<String, serde_json::Error> {
    Ok(crate::integrity::hash(&serde_json::to_vec(&(
        "upload-v2",
        flags,
        login_digest,
    ))?))
}
