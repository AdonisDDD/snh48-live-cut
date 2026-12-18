// Web submissions via the bundled biliup v1.3.8 modules.
use biliup::client::StatelessClient;
use biliup::uploader::{VideoFile, bilibili::Studio, credential, line::Probe};
use clap::Parser;
use futures::StreamExt;
use std::path::PathBuf;

#[derive(Parser)]
struct Upload {
    #[arg(long)]
    user_cookie: Option<PathBuf>,
    #[arg(long, requires = "user_cookie")]
    submit: bool,
    #[command(flatten)]
    studio: Studio,
    video: PathBuf,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args = Upload::parse();
    let mut studio = args.studio;
    let body = serde_json::to_value(&studio)?;
    if body.get("tid_v2").is_some()
        || body.get("human2_type").is_some()
        || studio.tid != 137
        || body["tid"] != 137
        || body["human_type2"] != 1002
    {
        return Err("娱乐投稿需要 tid=137 和 human_type2=1002".into());
    }
    // Preview uses the same serializer as submit_by_web, without opening credentials.
    if !args.submit {
        println!("{body}");
        return Ok(());
    };
    let cookie = args.user_cookie.ok_or("缺少凭据路径")?;
    let cover = std::fs::read(&studio.cover)?;
    let file = VideoFile::new(&args.video)?;
    let bili = credential::bilibili_from_cookies(cookie, None).map_err(|_| "登录校验失败")?;
    studio.cover = bili.cover_up(&cover).await.map_err(|_| "封面上传失败")?;
    let client = StatelessClient::default();
    let line = Probe::probe(&client.client).await.unwrap_or_default();
    let parcel = line
        .pre_upload(&bili, file)
        .await
        .map_err(|_| "视频预上传失败")?;
    let video = parcel
        .upload(client, 3, |stream| {
            stream.map(|chunk| {
                let data = chunk?;
                let len = data.len();
                Ok((data, len))
            })
        })
        .await
        .map_err(|_| "视频上传失败")?;
    studio.videos = vec![video];
    let response = bili
        .submit_by_web(&studio, None)
        .await
        .map_err(|_| "提交未确认，请先核对创作中心，避免重复投稿")?;
    println!("投稿成功 {}", response.data.unwrap_or_default());
    Ok(())
}
