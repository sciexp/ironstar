//! By which file something was made.

use std::fs::File;
use std::io::{Error, Read, Result};
use std::path::PathBuf;

use sha2::{Digest, Sha256};

/// SHA-256 of a file, as 64 hexadecimal digits.
pub(super) async fn checksum_of(file: PathBuf) -> Result<String> {
    let read = tokio::task::spawn_blocking(move || {
        let mut file = File::open(file)?;
        let mut hash = Sha256::new();
        let mut part = vec![0; 64 << 10];
        loop {
            match file.read(&mut part)? {
                0 => return Ok(hash.finalize()),
                read => hash.update(part.get(..read).unwrap_or_default()),
            }
        }
    });
    let hash: Result<_> = read.await.map_err(Error::other)?;
    Ok(hash?.iter().map(|byte| format!("{byte:02x}")).collect())
}
