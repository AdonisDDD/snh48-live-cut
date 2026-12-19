//! IDOLCUT_REPLAY_NOT_CONFIGURED
//! 在目标项目按技能 references/replay.md 补齐。保留本地记录类型及文件名规则。
use super::*;

pub(crate) use crate::media::Live;

pub fn run(_root: &Path, _args: &[String]) -> Result<()> {
    let mut out = json!({"status":"unknown","error":"adapter_unavailable","next":"configure_replay","counts":null,"items":null});
    query::presence(&mut out, None);
    reply::put(out);
    bail!(
        "本项目尚未接入回放。由 Codex 按 snh48-live-cut 的 references/replay.md 在项目中完成实现。"
    )
}
