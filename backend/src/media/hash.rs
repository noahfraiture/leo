use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};

/// Hashes without retaining the recording in RAM.
pub fn file_hash(path: impl AsRef<Path>) -> std::io::Result<String> {
    reader_hash(&mut File::open(path)?)
}

pub fn reader_hash(file: &mut File) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}
