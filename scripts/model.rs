use anyhow::{Result, ensure};
use std::path::Path;
pub const WEIGHTS: [(&str, &str); 2] = [
    (
        "model.int8.onnx",
        "c71f0ce00bec95b07744e116345e33d8cbbe08cef896382cf907bf4b51a2cd51",
    ),
    (
        "tokens.txt",
        "f449eb28dc567533d7fa59be34e2abca8784f771850c78a47fb731a31429a1dc",
    ),
];
pub fn check(path: &Path, digest: &str) -> Result<()> {
    ensure!(path.symlink_metadata()?.is_file(), "需要独立普通文件");
    ensure!(
        crate::integrity::digest(path)? == digest,
        "SHA-256 不一致，请核对来源"
    );
    Ok(())
}
pub fn verify(dir: &Path) -> Result<()> {
    for (name, digest) in WEIGHTS {
        check(&dir.join(name), digest)?;
    }
    Ok(())
}
