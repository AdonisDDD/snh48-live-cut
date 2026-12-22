//! Lowercase SHA-256 in the existing model, template and review formats.
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};

fn finish(hash: Sha256) -> String {
    crate::domain::codec::hex32(hash.finalize().0)
}
#[allow(dead_code)]
pub fn hash(data: &[u8]) -> String {
    finish(Sha256::new_with_prefix(data))
}
pub fn digest(path: &Path) -> io::Result<String> {
    use crate::domain::files::{Piece, piece};
    let mut file = File::open(path)?;
    let mut buf = vec![0u8; 256 * 1024];
    let mut hash = Sha256::new();
    loop {
        let read = file.read(&mut buf);
        match piece(&buf, read, |err| err.kind() == io::ErrorKind::Interrupted)? {
            Piece::End => return Ok(finish(hash)),
            Piece::Retry => continue,
            Piece::Data(bytes) => hash.update(bytes),
        }
    }
}
