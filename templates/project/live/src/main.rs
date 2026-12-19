#[macro_use]
#[path = "../../.tools/snh48-live-cut/templates/project/live/src/reply.rs"]
mod reply;
include!("../../.tools/snh48-live-cut/templates/project/live/src/common.rs");
mod replay;
#[path = "../../Designs/scenes.rs"]
mod scenes;
const REPLAY_SOURCE: &str = include_str!("replay.rs");
const TOKEN: &str = "Config/livetoken.config";
const MEDIA_TAG: &str = "live:";
const BUNDLED: Option<&[u8]> = None;

const LOOKUP: Option<query::Lookup> = None;

// Extra dependencies may also be listed in a member's live/radio assets.
fn scene_assets(_style: &Value) -> &'static [&'static str] {
    &[]
}

fn extension(_root: &Path, _args: &[String]) -> Option<Result<()>> {
    None
}
