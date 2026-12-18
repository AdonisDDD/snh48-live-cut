//! IDOLCUT_REPLAY_NOT_CONFIGURED
//! 在目标项目按技能 references/replay.md 补齐。保留本地记录类型及文件名规则。
use super::*;

#[allow(dead_code)]
#[derive(Debug)]
pub(crate) struct Live {
    pub(crate) id: i64,
    pub(crate) start: DateTime<FixedOffset>,
    pub(crate) team: String,
    pub(crate) radio: bool,
    pub(crate) uid: Option<i64>,
    pub(crate) title: String,
    pub(crate) seconds: Option<i64>,
}

#[allow(dead_code)]
impl Live {
    pub(crate) fn filename(&self, name: &str, index: usize) -> String {
        format!(
            "{}_{}_{}_{index:02}.mp4",
            self.team,
            self.start.format("%Y%m%d"),
            name
        )
    }
}

pub fn run(_root: &Path, _args: &[String]) -> Result<()> {
    bail!(
        "本项目尚未接入回放。由 Codex 按 snh48-live-cut 的 references/replay.md 在项目中完成实现。"
    )
}
