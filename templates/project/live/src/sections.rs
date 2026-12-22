//! The CLI may log cookie refreshes on stdout. Only a complete, single
//! top-level payload is admissible. Never display the surrounding log.
use super::domain::season;
use serde_json::Value;

pub(super) fn decode(mut bytes: &[u8]) -> Option<Value> {
    let mut parsed = None;
    loop {
        bytes = bytes.trim_ascii_start();
        if bytes.is_empty() {
            return parsed;
        }
        let end = bytes
            .iter()
            .position(|c| *c == b'\n')
            .unwrap_or(bytes.len());
        let line = &bytes[..end];
        let log = line.starts_with(b"[")
            && (line.starts_with(b"[INFO")
                || line.starts_with(b"[WARN")
                || (line.get(5) == Some(&b'-')
                    && line.get(8) == Some(&b'-')
                    && line.contains(&b']')));
        if !log && matches!(bytes.first(), Some(b'{' | b'[')) {
            let mut values = serde_json::Deserializer::from_slice(bytes).into_iter::<Value>();
            let value = values.next()?.ok()?;
            let tail = &bytes[values.byte_offset()..];
            let offset = tail.iter().position(|b| *b == b'\n').unwrap_or(tail.len());
            if !season::payload(
                parsed.is_some(),
                value.is_object(),
                value.is_array(),
                tail[..offset].trim_ascii().is_empty(),
            ) {
                return None;
            }
            parsed = Some(value);
            bytes = &tail[offset..];
        } else {
            if line.iter().any(|b| matches!(b, b'{' | b'}'))
                || line.starts_with(b"]")
                || serde_json::from_slice::<Value>(line).is_ok()
            {
                return None;
            }
            bytes = &bytes[end..];
        }
    }
}
