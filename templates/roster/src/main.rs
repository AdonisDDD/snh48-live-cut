use anyhow::{Result, ensure};
use std::{env, path::Path};
fn main() -> Result<()> {
    let root = env::current_dir()?.canonicalize()?;
    ensure!(
        [
            root.join(".tools/snh48-live-cut/templates/roster"),
            root.join("tools/roster")
        ]
        .iter()
        .any(
            |dir| dir.canonicalize().ok().as_deref() == Some(Path::new(env!("CARGO_MANIFEST_DIR")))
        ),
        "请从技能运行 install --build 并在项目根目录运行"
    );
    roster::run(&root, &env::args().skip(1).collect::<Vec<_>>())
}
