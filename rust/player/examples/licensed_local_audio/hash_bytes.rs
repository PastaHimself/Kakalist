use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{self, Read},
    path::Path,
};
pub(super) fn verify(path: &Path, expected: &str) -> bool {
    const MAX: u64 = 64 * 1024 * 1024;
    let Ok(f) = File::open(path) else {
        return false;
    };
    if !matches!(f.metadata(),Ok(m) if m.is_file() && m.len()>0 && m.len()<=MAX) {
        return false;
    }
    let mut hash = Sha256::new();
    matches!(io::copy(&mut f.take(MAX+1),&mut hash),Ok(n) if n>0 && n<=MAX)
        && format!("{:x}", hash.finalize()) == expected
}
