//! By which file something was made.

use std::fs::File;
use std::io::{Error, Read, Result};
use std::path::PathBuf;

use aws_lc_rs::digest::{Context, SHA256};

/// SHA-256 of a file, as 64 hexadecimal digits.
///
/// The server reads its own program with it before it listens, and that has gigabytes in a build
/// that is not optimized. `sha2` would be as slow there as the rest of such a build.
pub(super) async fn checksum_of(file: PathBuf) -> Result<String> {
    let read = tokio::task::spawn_blocking(move || {
        let mut file = File::open(file)?;
        let mut hash = Context::new(&SHA256);
        let mut part = vec![0; 64 << 10];
        loop {
            match file.read(&mut part)? {
                0 => return Ok(hash.finish()),
                read => hash.update(part.get(..read).unwrap_or_default()),
            }
        }
    });
    let hash: Result<_> = read.await.map_err(Error::other)?;
    Ok(hash?
        .as_ref()
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect())
}
