//! Lowercase SHA-256 in the existing model, template and review formats.
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

fn finish(hash: Sha256) -> String {
    use std::fmt::Write;
    let mut out = String::with_capacity(64);
    for byte in hash.finalize() {
        write!(&mut out, "{byte:02x}").unwrap();
    }
    out
}
#[allow(dead_code)]
pub fn hash(data: &[u8]) -> String {
    finish(Sha256::new_with_prefix(data))
}
pub fn digest(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut hash = Sha256::new();
    loop {
        match file.read(&mut buf) {
            Ok(0) => return Ok(finish(hash)),
            Ok(n) => hash.update(&buf[..n]),
            Err(err) if err.kind() == io::ErrorKind::Interrupted => continue,
            Err(err) => return Err(err),
        }
    }
}
