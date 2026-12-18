// Adapted from biliup v1.3.8. Copyright (c) 2019 ForgQi. See uploader/biliup-LICENSE (MIT).
use crate::client::StatefulClient;
use crate::error::{Kind, Result};
use crate::uploader::bilibili::BiliBili;
use cookie::Cookie;
use reqwest::header;
use serde::Deserialize;
use std::path::Path;
use tracing::debug;
use url::Url;

// Only the Web cookie fields are needed. Keep login and refresh outside the submitter.
#[derive(Deserialize, Clone)]
pub struct LoginInfo {
    pub cookie_info: serde_json::Value,
}

impl std::fmt::Debug for LoginInfo {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("LoginInfo [redacted]")
    }
}

pub fn bilibili_from_cookies(file: impl AsRef<Path>, proxy: Option<&str>) -> Result<BiliBili> {
    let file = std::fs::File::options().read(true).open(file)?;
    let login_info: LoginInfo = serde_json::from_reader(std::io::BufReader::new(&file))?;
    bilibili_from_info(login_info, proxy)
}
pub fn bilibili_from_info(login_info: LoginInfo, proxy: Option<&str>) -> Result<BiliBili> {
    let client = Credential::new(proxy);
    client.set_cookie(&login_info.cookie_info)?;
    debug!("通过cookie登录");
    Ok(BiliBili {
        client: client.0.client,
        login_info,
    })
}
#[derive(Debug)]
pub struct Credential(StatefulClient);

impl Credential {
    pub fn new(proxy: Option<&str>) -> Self {
        let mut headers = header::HeaderMap::new();
        headers.insert(
            "Referer",
            header::HeaderValue::from_static("https://www.bilibili.com/"),
        );
        Self(StatefulClient::new(headers, proxy))
    }

    fn set_cookie(&self, cookie_info: &serde_json::Value) -> Result<()> {
        let cookies = cookie_info["cookies"]
            .as_array()
            .ok_or_else(|| Kind::Custom("credential cookies must be an array".into()))?;
        for key in ["SESSDATA", "bili_jct"] {
            if !cookies.iter().any(|c| {
                c["name"] == key
                    && c["value"]
                        .as_str()
                        .is_some_and(|value| !value.trim().is_empty())
            }) {
                return Err(Kind::Custom("missing web login cookies".into()));
            }
        }
        let mut store = self
            .0
            .cookie_store
            .lock()
            .map_err(|_| Kind::Custom("credential cookie store is unavailable".into()))?;
        let mut updated = store.clone();
        let origin = Url::parse("https://bilibili.com/").expect("static cookie origin");
        for (index, cookie) in cookies.iter().enumerate() {
            let name = cookie["name"]
                .as_str()
                .filter(|name| !name.is_empty())
                .ok_or_else(|| Kind::Custom(format!("credential cookie {index} has no name")))?;
            let value = cookie["value"].as_str().ok_or_else(|| {
                Kind::Custom(format!("credential cookie {index} has no string value"))
            })?;
            let cookie = Cookie::build((name, value)).domain("bilibili.com").into();

            updated
                .insert_raw(&cookie, &origin)
                .map_err(|_| Kind::Custom(format!("credential cookie {index} is invalid")))?;
        }
        *store = updated;
        Ok(())
    }
}
