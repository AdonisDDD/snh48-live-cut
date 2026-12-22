// Adapted from biliup v1.3.8. Copyright (c) 2019 ForgQi. See uploader/LICENSE (MIT).
use crate::error::{Kind, Result};
use crate::{
    ReqwestClientBuilderExt,
    domain::{cookies, session},
    nav, observe,
};
use reqwest::{
    Client, Url,
    header::{self, HeaderValue},
};
use serde::Deserialize;
use std::{sync::Arc, time::Duration};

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

// The nav request and every write send identical bytes. A response cannot
// rotate the session between the two, including across the two HTTPS hosts.
struct Frozen(HeaderValue);
impl reqwest::cookie::CookieStore for Frozen {
    fn set_cookies(&self, _: &mut dyn Iterator<Item = &HeaderValue>, _: &Url) {}
    fn cookies(&self, url: &Url) -> Option<HeaderValue> {
        session::origin(url.scheme(), url.host_str(), url.port_or_known_default())
            .then(|| self.0.clone())
    }
}
fn invalid() -> Kind {
    Kind::Custom("登录失效、身份不明或实际 UID 不符".into())
}

pub struct Pending {
    client: Client,
    info: LoginInfo,
    owner: Option<Vec<u8>>,
}
pub struct BiliBili(session::Checked<Pending>);
pub struct Submission(BiliBili);

pub fn bilibili_from_info(info: LoginInfo, proxy: Option<&str>) -> Result<Pending> {
    let rows = observe::cookies(&info.cookie_info);
    let (bytes, owner) = cookies::header(rows.as_deref()).ok_or_else(invalid)?;
    let owner = owner.map(<[u8]>::to_vec);
    let mut cookie = HeaderValue::from_bytes(&bytes).map_err(|_| invalid())?;
    cookie.set_sensitive(true);
    let mut headers = header::HeaderMap::new();
    headers.insert(
        header::REFERER,
        HeaderValue::from_static("https://www.bilibili.com/"),
    );
    let client=Client::proxy_builder(proxy)
        .cookie_provider(Arc::new(Frozen(cookie)))
        .user_agent("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/143.0.0.0 Safari/537.36")
        .default_headers(headers)
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .connect_timeout(Duration::from_secs(60))
        .build()?;
    Ok(Pending {
        client,
        info,
        owner,
    })
}
impl Pending {
    async fn query(&self) -> Option<session::Reply> {
        let response = self
            .client
            .get(session::endpoint())
            .timeout(Duration::from_secs(12))
            .send()
            .await
            .ok()?;
        let status = response.status().as_u16();
        nav::decode(status, &response.bytes().await.ok()?)
    }
    pub async fn verify(self, expected: &[u8]) -> Result<BiliBili> {
        let local = self.owner.as_deref().ok_or_else(invalid)?;
        if local != expected {
            return Err(invalid());
        }
        let local = local.to_vec();
        let response = self.query().await;
        session::verify(self, expected, &local, response)
            .map(BiliBili)
            .ok_or_else(invalid)
    }
}
impl BiliBili {
    pub(super) fn client(&self) -> &Client {
        &self.0.get().client
    }
    pub(super) fn info(&self) -> &LoginInfo {
        &self.0.get().info
    }
    pub async fn confirm(self) -> Result<Submission> {
        let response = self.0.get().query().await;
        self.0
            .refresh(response)
            .map(|c| Submission(BiliBili(c)))
            .ok_or_else(invalid)
    }
}
impl Submission {
    pub(super) fn take(self) -> BiliBili {
        self.0
    }
}
