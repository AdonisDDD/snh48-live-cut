// Adapted from biliup v1.3.8. Copyright (c) 2019 ForgQi. See uploader/LICENSE (MIT).
use crate::error::{Kind, Result};
pub use crate::uploader::credential::{BiliBili, Submission};
use serde::ser::Error;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;

use bon::Builder;
use std::fmt::{Display, Formatter};
use std::time::Duration;
#[derive(Serialize, Deserialize, Debug, Builder)]
#[cfg_attr(feature = "cli", derive(clap::Args))]
pub struct Studio {
    /// 是否转载, 1-自制 2-转载
    #[cfg_attr(feature = "cli", clap(long, default_value = "1"))]
    #[builder(default = 1)]
    #[serde(default = "default_copyright")]
    pub copyright: u8,

    /// 转载来源
    #[cfg_attr(feature = "cli", clap(long, default_value_t))]
    #[serde(default)]
    pub source: String,

    /// 投稿分区
    #[cfg_attr(feature = "cli", clap(long, default_value = "171"))]
    #[builder(default = 171)]
    pub tid: u16,

    /// 新版投稿分区 tid_v2（可选；不设置时不提交该字段）
    #[cfg_attr(feature = "cli", clap(long))]
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tid_v2: Option<u32>,

    /// 视频封面
    #[cfg_attr(feature = "cli", clap(long, default_value_t))]
    #[serde(default)]
    pub cover: String,

    /// 视频标题
    #[cfg_attr(feature = "cli", clap(long, default_value_t))]
    pub title: String,

    #[cfg_attr(feature = "cli", clap(skip))]
    #[serde(default)]
    #[builder(default)]
    pub desc_format_id: u32,

    /// 视频简介
    #[cfg_attr(feature = "cli", clap(long, default_value_t))]
    #[serde(default)]
    pub desc: String,

    /// 视频简介v2
    #[serde(default)]
    #[cfg_attr(feature = "cli", clap(skip))]
    pub desc_v2: Option<Vec<Credit>>,

    /// 空间动态
    #[cfg_attr(feature = "cli", clap(long, default_value_t))]
    #[serde(default)]
    pub dynamic: String,

    #[cfg_attr(feature = "cli", clap(skip))]
    #[serde(default)]
    #[builder(default)]
    pub subtitle: Subtitle,

    /// 视频标签，逗号分隔多个tag
    #[cfg_attr(feature = "cli", clap(long, default_value_t))]
    #[serde(default)]
    pub tag: String,

    #[serde(default)]
    #[cfg_attr(feature = "cli", clap(skip))]
    pub videos: Vec<Video>,

    /// 延时发布时间，距离提交大于4小时，格式为10位时间戳
    #[cfg_attr(feature = "cli", clap(long))]
    pub dtime: Option<u32>,

    #[cfg_attr(feature = "cli", clap(skip))]
    #[serde(default)]
    #[builder(default)]
    pub open_subtitle: bool,

    #[cfg_attr(feature = "cli", clap(long, default_value = "0"))]
    #[serde(default)]
    #[builder(default)]
    pub interactive: u8,

    #[cfg_attr(feature = "cli", clap(long))]
    #[serde(default)]
    pub mission_id: Option<u32>,

    // #[clap(long, default_value = "0")]
    // pub act_reserve_create: u8,
    /// 是否开启杜比音效, 0-关闭 1-开启
    #[cfg_attr(feature = "cli", clap(long, default_value = "0"))]
    #[serde(default)]
    pub dolby: u8,

    /// 是否开启 Hi-Res, 0-关闭 1-开启
    #[cfg_attr(feature = "cli", clap(long = "hires", default_value = "0"))]
    #[serde(default)]
    #[builder(default)]
    pub lossless_music: u8,

    /// 0-允许转载，1-禁止转载
    #[cfg_attr(feature = "cli", clap(long, default_value = "0"))]
    #[serde(default)]
    pub no_reprint: u8,

    /// 兼容旧版公开投稿参数，由项目入口拒绝非零值。
    #[cfg_attr(feature = "cli", clap(long, default_value = "0", hide = true))]
    #[serde(default)]
    pub is_only_self: Option<u8>,

    /// 是否开启充电, 0-关闭 1-开启
    #[cfg_attr(feature = "cli", clap(long, default_value = "0"))]
    #[serde(default)]
    pub charging_pay: u8,

    /// aid 要追加视频的 avid
    #[cfg_attr(feature = "cli", clap(skip))]
    pub aid: Option<u64>,

    /// 是否开启精选评论，仅提交接口为app时可用
    #[cfg_attr(feature = "cli", clap(long))]
    #[serde(default)]
    pub up_selection_reply: bool,

    /// 是否关闭评论，仅提交接口为app时可用
    #[cfg_attr(feature = "cli", clap(long))]
    #[serde(default)]
    pub up_close_reply: bool,

    /// 是否关闭弹幕，仅提交接口为app时可用
    #[cfg_attr(feature = "cli", clap(long))]
    #[serde(default)]
    pub up_close_danmu: bool,

    /// 自定义提交参数
    #[cfg_attr(feature = "cli", clap(long, value_parser = parse_extra_fields))]
    #[serde(flatten)]
    pub extra_fields: Option<HashMap<String, Value>>,
}

#[cfg(feature = "cli")]
fn parse_extra_fields(s: &str) -> std::result::Result<HashMap<String, Value>, String> {
    serde_json::from_str(s).map_err(|e| e.to_string())
}

fn default_copyright() -> u8 {
    1
}
#[derive(Serialize, Deserialize, Debug, Default)]
pub struct Subtitle {
    open: i8,
    lan: String,
}

#[derive(PartialEq, Deserialize, Serialize, Debug, Clone)]
pub struct Credit {
    #[serde(rename(deserialize = "type_id", serialize = "type"))]
    pub type_id: i8,
    pub raw_text: String,
    pub biz_id: Option<String>,
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Video {
    pub title: Option<String>,
    pub filename: String,
    pub desc: String,
    /// 已发布分P的 cid。
    ///
    /// 编辑稿件时 B 站要求已存在的分P回传自己的 cid，否则会把它们当作本次新增的
    /// 分P，长稿件就会返回 21058「单次投稿添加的分P数已达最大上限」。
    /// 新上传的分P没有 cid，序列化时省略。
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cid: Option<u64>,
}

impl Video {
    pub fn new(filename: &str) -> Video {
        Video {
            title: None,
            filename: filename.into(),
            desc: "".into(),
            cid: None,
        }
    }

    /// 截断标题到指定的最大字符数（默认80个字符，B站限制）
    pub fn truncate_title(title: &str, max_chars: usize) -> String {
        // 统计字符数（不是字节数）
        let char_count = title.chars().count();
        if char_count <= max_chars {
            return title.to_string();
        }

        // 截断到max_chars-3个字符，然后添加"..."
        let truncated: String = title.chars().take(max_chars - 3).collect();
        format!("{}...", truncated)
    }
}

impl Submission {
    pub async fn sync_episode_title(self, body: &Value) -> Result<Value> {
        let session = self.take();
        Ok(session
            .client()
            .post("https://member.bilibili.com/x2/creative/web/season/section/episode/edit")
            .header("Origin", "https://member.bilibili.com")
            .header(
                "Referer",
                "https://member.bilibili.com/platform/upload-manager/ep",
            )
            .query(&[("csrf", session.get_csrf()?)])
            .timeout(Duration::from_secs(30))
            .json(body)
            .send()
            .await?
            .json()
            .await?)
    }

    pub async fn edit_single(self, body: &Value) -> Result<Value> {
        let session = self.take();
        if body["aid"].as_u64().unwrap_or(0) == 0
            || body["videos"].as_array().map(Vec::len) != Some(1)
            || body["videos"][0]["cid"].as_u64().unwrap_or(0) == 0
        {
            return Err(Kind::Custom("缺少原稿或新视频编号".into()));
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis()
            .to_string();
        let mut body = body.clone();
        body["csrf"] = Value::from(session.get_csrf()?);
        Ok(session
            .client()
            .post("https://member.bilibili.com/x/vu/web/edit")
            .header("Origin", "https://member.bilibili.com")
            .header(
                "Referer",
                "https://member.bilibili.com/platform/upload/video/frame",
            )
            .query(&[("t", ts.as_str()), ("csrf", session.get_csrf()?)])
            .timeout(Duration::from_secs(60))
            .json(&body)
            .send()
            .await?
            .json()
            .await?)
    }

    /// 通过 Web 接口投稿
    pub async fn submit_by_web(self, studio: &Studio) -> Result<ResponseData> {
        let session = self.take();
        let payload = serde_json::to_value(studio)?;
        if !crate::rules::headline::request(
            &crate::observe::fields(&payload),
            &crate::observe::fields(&payload["videos"][0]),
            studio.title.as_bytes(),
        ) {
            return Err(Kind::Custom("投稿请求正文与分 P 标题不符".into()));
        }
        let ts = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis();
        let csrf = session.get_csrf()?;

        let url_str = "https://member.bilibili.com/x/vu/web/add/v3";
        let params = [("t", ts.to_string()), ("csrf", csrf.to_string())];
        let url = reqwest::Url::parse_with_params(url_str, &params).unwrap();

        let ret: ResponseData = session
            .client()
            .post(url)
            .timeout(Duration::from_secs(60))
            .json(&payload)
            .send()
            .await?
            .json()
            .await?;

        if ret.code == 0 {
            Ok(ret)
        } else {
            Err(Kind::Custom(format!("{:?}", ret)))
        }
    }
}
impl BiliBili {
    pub async fn archive(&self, aid: u64) -> Result<Value> {
        Ok(self
            .client()
            .get(format!(
                "https://member.bilibili.com/x/vupre/web/archive/view?aid={aid}"
            ))
            .send()
            .await?
            .json()
            .await?)
    }
    pub async fn public_page(&self, bv: &str) -> Result<Value> {
        Ok(self
            .client()
            .get("https://api.bilibili.com/x/web-interface/view")
            .query(&[("bvid", bv)])
            .send()
            .await?
            .json()
            .await?)
    }
    pub(crate) fn get_csrf(&self) -> Result<&str> {
        let csrf = self
            .info()
            .cookie_info
            .get("cookies")
            .and_then(|c| c.as_array())
            .ok_or("cookie error")?
            .iter()
            .filter_map(|c| c.as_object())
            .find(|c| c["name"] == "bili_jct")
            .ok_or("jct error")?
            .get("value")
            .and_then(|v| v.as_str())
            .ok_or("csrf error")?;
        Ok(csrf)
    }

    pub async fn cover_up(&self, input: &[u8]) -> Result<String> {
        let response = self
            .client()
            .post("https://member.bilibili.com/x/vu/web/cover/up")
            .form(&json!({
                "cover": format!("data:image/jpeg;base64,{}", base64::Engine::encode(&base64::engine::general_purpose::STANDARD, input)),
                "csrf": self.get_csrf()?
            }))
            .send()
            .await?;
        let res: ResponseData = if !response.status().is_success() {
            return Err(Kind::Custom(response.text().await?));
        } else {
            response.json().await?
        };

        if let ResponseData {
            code: 0,
            data: Some(value),
            ..
        } = res
        {
            Ok(value["url"].as_str().ok_or("cover_up error")?.into())
        } else {
            Err(Kind::Custom(format!("{res:?}")))
        }
    }
}
#[derive(Deserialize, Serialize, Debug, Clone)]
pub struct ResponseData<T = Value> {
    pub code: i32,
    pub data: Option<T>,
    message: String,
    ttl: Option<u8>,
}

impl<T: Serialize> Display for ResponseData<T> {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "{}",
            serde_json::to_string(self).map_err(std::fmt::Error::custom)?
        )
    }
}
