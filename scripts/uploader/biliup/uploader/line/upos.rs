// Adapted from biliup v1.3.8. Copyright (c) 2019 ForgQi. See uploader/LICENSE (MIT).
use crate::error::{Kind, Result};
use futures::Stream;
use futures::StreamExt;

use reqwest::header::CONTENT_LENGTH;
use reqwest::{Body, header};

use serde::{Deserialize, Serialize};
use serde_json::json;
use std::ffi::OsStr;
use std::path::Path;
use std::time::Duration;

use crate::client::StatelessClient;
use crate::uploader::bilibili::Video;
use crate::uploader::line::UploadObserver;
use crate::{retry, retry_with_config};

struct RequestTimer<'a>(&'a dyn UploadObserver);
impl<'a> RequestTimer<'a> {
    fn start(observer: &'a dyn UploadObserver) -> Self {
        observer.chunk_request_started();
        Self(observer)
    }
}
impl Drop for RequestTimer<'_> {
    fn drop(&mut self) {
        self.0.chunk_request_finished();
    }
}

pub struct Upos {
    client: StatelessClient,
    bucket: Bucket,
    url: String,
    upload_id: String,
}

/// 单个分片 PUT 的超时：10 MiB 及以下为 240 秒，更大的分片按比例延长，
/// 所需的最低上传速度与 10 MiB 分片相同。
fn chunk_timeout(chunk_size: usize) -> Duration {
    const BASE_SECS: u64 = 240;
    const BASE_CHUNK: u64 = 10 * 1024 * 1024;
    let secs = (chunk_size as u64)
        .saturating_mul(BASE_SECS)
        .div_ceil(BASE_CHUNK);
    Duration::from_secs(secs.max(BASE_SECS))
}

#[derive(Serialize, Deserialize, Debug, Clone)]
pub struct Bucket {
    pub chunk_size: usize,
    auth: String,
    endpoint: String,
    pub(super) biz_id: usize,
    upos_uri: String,
}

#[derive(Serialize, Deserialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct Protocol<'a> {
    upload_id: &'a str,
    chunks: usize,
    total: u64,
    chunk: usize,
    size: usize,
    part_number: usize,
    start: u64,
    end: u64,
}

#[derive(Serialize, Deserialize, Debug, Clone, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub(crate) struct UposPart {
    pub(crate) part_number: usize,
    e_tag: String,
}

impl Upos {
    pub async fn from(client: StatelessClient, bucket: Bucket) -> Result<Self> {
        if bucket.chunk_size == 0 {
            return Err(Kind::Custom(
                "UPOS chunk_size must be greater than zero".into(),
            ));
        }
        let url = format!(
            "https:{}/{}",
            bucket.endpoint,
            bucket.upos_uri.replace("upos://", "")
        ); // 视频上传路径
        let upload_id: serde_json::Value = client
            .client_with_middleware
            .post(format!("{url}?uploads&output=json"))
            .header("X-Upos-Auth", header::HeaderValue::from_str(&bucket.auth)?)
            .timeout(Duration::from_secs(60))
            .send()
            .await?
            .json()
            .await?;
        let upload_id = upload_id
            .get("upload_id")
            .and_then(|s| s.as_str())
            .ok_or_else(|| Kind::Custom(upload_id.to_string()))?
            .into();
        // = upload_id["upload_id"].as_str().unwrap().into();
        // let ret =  &upload.ret;
        // let chunk_size = ret["chunk_size"].as_u64().unwrap() as usize;
        // let auth = ret["auth"].as_str().unwrap();
        // let endpoint = ret["endpoint"].as_str().unwrap();
        // let biz_id = &ret["biz_id"];
        // let upos_uri = ret["upos_uri"].as_str().unwrap();
        Ok(Upos {
            client,
            bucket,
            url,
            upload_id,
        })
    }

    pub(crate) async fn upload_stream_with_observer<'a, F, B>(
        &'a self,
        stream: F,
        total_size: u64,
        limit: usize,
        observer: Option<&'a dyn UploadObserver>,
    ) -> Result<impl Stream<Item = Result<(UposPart, usize)>> + 'a>
    where
        F: Stream<Item = Result<(B, usize)>> + 'a,
        B: Into<Body> + Clone,
    {
        // let mut parts = Vec::new();

        // let total_size = file.metadata()?.len();
        // let parts = Vec::new();
        // let parts_cell = &RefCell::new(parts);
        let chunk_size = self.bucket.chunk_size;
        // 获取分块数量
        let chunks_num = total_size.div_ceil(chunk_size as u64) as usize;
        let timeout = chunk_timeout(chunk_size);
        // let file = tokio::io::BufReader::with_capacity(chunk_size, file);
        let client = &self.client.client;
        let url = &self.url;
        let upload_id = &*self.upload_id;
        let stream = stream
            // let mut chunks = read_chunk(file, chunk_size)
            .enumerate()
            .map(move |(i, chunk)| async move {
                let (chunk, len) = chunk?;
                if observer.is_some_and(|observer| !observer.can_upload()) {
                    return Err(Kind::Custom("上传已取消".into()));
                }
                // let len = chunk.len();
                // println!("{}", len);
                let params = Protocol {
                    upload_id,
                    chunks: chunks_num,
                    total: total_size,
                    chunk: i,
                    size: len,
                    part_number: i + 1,
                    start: i as u64 * chunk_size as u64,
                    end: i as u64 * chunk_size as u64 + len as u64,
                };
                let mut attempts = 0;
                retry(|| {
                    if attempts > 0
                        && let Some(observer) = observer
                    {
                        observer.chunk_retry(i + 1);
                    }
                    attempts += 1;
                    async {
                        let _timer = observer.map(RequestTimer::start);
                        let response = client
                            .put(url)
                            .header(
                                "X-Upos-Auth",
                                header::HeaderValue::from_str(&self.bucket.auth)?,
                            )
                            .query(&params)
                            .timeout(timeout)
                            .header(CONTENT_LENGTH, len)
                            .body(chunk.clone())
                            .send()
                            .await?;
                        response.error_for_status()?;
                        Ok::<_, Kind>(())
                    }
                })
                .await?;

                if observer.is_some_and(|observer| {
                    !observer.chunk_confirmed_range(i + 1, params.start, len)
                }) {
                    return Err(Kind::Custom("上传已取消".into()));
                }

                Ok::<_, Kind>((
                    UposPart {
                        part_number: params.chunk + 1,
                        e_tag: "etag".to_string(),
                    },
                    len,
                ))
            })
            // `buffer_unordered(0)` 永远不拉取分块、也不唤醒，上传会无声挂死；
            // `--limit 0` / `limit=0` / `threads: 0` 都按 1 处理。
            .buffer_unordered(limit.max(1));
        Ok(stream)
    }

    /// 通知视频上传完成并获取视频信息
    pub(crate) async fn get_ret_video_info(
        &self,
        parts: &[UposPart],
        path: &Path,
    ) -> Result<Video> {
        let parts = sorted_parts(parts)?;

        // println!("{:?}", parts_cell.borrow());
        let url = reqwest::Url::parse_with_params(
            &self.url,
            [
                (
                    "name",
                    path.file_name().and_then(OsStr::to_str).unwrap_or_default(),
                ),
                ("uploadId", &self.upload_id),
                ("biz_id", &self.bucket.biz_id.to_string()),
                ("output", "json"),
                ("profile", "ugcupos/bup"),
            ],
        )
        .map_err(|e| Kind::Custom(e.to_string()))?;
        let res = retry_with_config(
            || async {
                let response = self
                    .client
                    .client_with_middleware
                    .post(url.clone())
                    .header(
                        "X-Upos-Auth",
                        header::HeaderValue::from_str(&self.bucket.auth)?,
                    )
                    .json(&json!({ "parts": parts }))
                    .timeout(Duration::from_secs(60))
                    .send()
                    .await?
                    .error_for_status()?;
                let value: serde_json::Value = response.json().await?;
                if value["OK"] != 1 {
                    return Err(Kind::Custom(value.to_string()));
                }
                Ok(value)
            },
            2,
            None::<fn(&Kind) -> bool>,
        )
        .await?;
        debug_assert_eq!(res["OK"], 1);
        uploaded_video(&self.bucket.upos_uri)
    }
}

fn uploaded_video(upos_uri: &str) -> Result<Video> {
    let filename = Path::new(upos_uri)
        .file_stem()
        .and_then(OsStr::to_str)
        .filter(|filename| !filename.is_empty())
        .ok_or_else(|| Kind::Custom("UPOS response contains no video filename".into()))?;
    // This is the uploaded object's key. Only the human-readable P title can be truncated.
    Ok(Video {
        title: None,
        filename: filename.to_string(),
        desc: "".into(),
        cid: None,
    })
}

fn sorted_parts(parts: &[UposPart]) -> Result<Vec<UposPart>> {
    let mut parts = parts.to_vec();
    parts.sort_by_key(|part| part.part_number);
    for (index, part) in parts.iter().enumerate() {
        if part.part_number != index + 1 {
            return Err(Kind::Custom(format!(
                "UPOS parts 不连续：期望 partNumber={}，实际={}",
                index + 1,
                part.part_number
            )));
        }
    }
    Ok(parts)
}
