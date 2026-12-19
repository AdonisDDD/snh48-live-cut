//! 在从 ZIP 展开的上传器工程内执行。只用虚构数据，不发请求。
use biliup::credential::{LoginInfo, bilibili_from_info};
use biliup::uploader::VideoFile;
use serde_json::json;

#[test]
fn web_login_does_not_require_app_tokens_or_disclose_cookie_values() {
    let info = LoginInfo {
        cookie_info: json!({"cookies": [
            {"name":"SESSDATA","value":"example-session"},
            {"name":"bili_jct","value":"example-csrf"}
        ]}),
    };
    let text = format!("{info:?}");
    assert!(!text.contains("example-"));
    assert!(bilibili_from_info(info, None).is_ok());
}

#[test]
fn incomplete_web_login_is_rejected_locally() {
    for cookies in [
        json!(null),
        json!([{"name":"bili_jct","value":"example-csrf"}]),
        json!([{"name":"SESSDATA","value":"example-session"}]),
        json!([{"name":"SESSDATA","value":"example-session"},{"name":"bili_jct","value":" "}]),
    ] {
        let info = LoginInfo {
            cookie_info: json!({"cookies": cookies}),
        };
        assert!(bilibili_from_info(info, None).is_err());
    }
}

#[test]
fn chunk_reader_retains_the_final_partial_chunk() {
    use std::io::Write;
    let path = std::env::temp_dir().join(format!("{}.mp4", rand::random::<u64>()));
    std::fs::File::create_new(&path)
        .unwrap()
        .write_all(b"123456789")
        .unwrap();
    let video = VideoFile::new(&path).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(video.total_size, 9);
    let mut chunks = video.get_stream(4).unwrap();
    for expected in ["1234", "5678", "9"] {
        assert_eq!(
            chunks.read().unwrap().unwrap().as_ref(),
            expected.as_bytes()
        );
    }
    assert!(chunks.read().unwrap().is_none());
}
