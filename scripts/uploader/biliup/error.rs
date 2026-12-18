// Adapted from biliup v1.3.8. Copyright (c) 2019 ForgQi. See uploader/biliup-LICENSE (MIT).
use reqwest::header::{InvalidHeaderName, InvalidHeaderValue};

use thiserror::Error;

pub type Result<T> = core::result::Result<T, Kind>;

#[derive(Error, Debug)]
pub enum Kind {
    #[error("{0}")]
    Custom(String),

    #[error(transparent)]
    IO(#[from] std::io::Error),

    #[error(transparent)]
    Reqwest(reqwest::Error),

    #[error(transparent)]
    ReqwestMiddleware(reqwest_middleware::Error),

    #[error(transparent)]
    InvalidHeaderValue(#[from] InvalidHeaderValue),

    #[error(transparent)]
    InvalidHeaderName(#[from] InvalidHeaderName),

    #[error(transparent)]
    SerdeJson(#[from] serde_json::Error),

    #[error("upload rate limit (code: {code}): {message}")]
    RateLimit { code: i64, message: String },
}

impl From<&str> for Kind {
    fn from(s: &str) -> Self {
        Self::Custom(s.into())
    }
}

impl From<String> for Kind {
    fn from(s: String) -> Self {
        Self::Custom(s)
    }
}

impl From<reqwest::Error> for Kind {
    fn from(error: reqwest::Error) -> Self {
        // Request URLs can contain access keys, CSRF values, upload IDs and
        // signed query strings. Keep the error category/status, but never let
        // the URL reach CLI output or persistent Web logs.
        Self::Reqwest(error.without_url())
    }
}

impl From<reqwest_middleware::Error> for Kind {
    fn from(error: reqwest_middleware::Error) -> Self {
        Self::ReqwestMiddleware(error.without_url())
    }
}

impl Kind {
    /// 等网络恢复后重试有意义的故障：连不上（含 DNS 解析失败）、超时、请求没发完或响应没收完、
    /// HTTP 5xx。限流（601）、风控、其他 4xx、本地 IO、解析错误都不算，重试只会无用或更糟。
    pub fn is_transient(&self) -> bool {
        match self {
            Kind::Reqwest(e) => transient_reqwest(e),
            Kind::ReqwestMiddleware(e) => transient_middleware(e),
            _ => false,
        }
    }
}

fn transient_reqwest(e: &reqwest::Error) -> bool {
    match e.status() {
        Some(status) => status.is_server_error(),
        None => e.is_connect() || e.is_timeout() || e.is_request() || e.is_body(),
    }
}

/// `reqwest-retry` 重试用尽后把最后一次的错误包在 `Middleware(RetryError)` 里
fn transient_middleware(e: &reqwest_middleware::Error) -> bool {
    match e {
        reqwest_middleware::Error::Reqwest(e) => transient_reqwest(e),
        reqwest_middleware::Error::Middleware(e) => {
            match e.downcast_ref::<reqwest_retry::RetryError>() {
                Some(
                    reqwest_retry::RetryError::WithRetries { err, .. }
                    | reqwest_retry::RetryError::Error(err),
                ) => transient_middleware(err),
                None => false,
            }
        }
    }
}
