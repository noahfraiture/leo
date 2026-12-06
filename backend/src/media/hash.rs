use sha2::{Digest, Sha256};
use std::{fs::File, io::Read, path::Path};

/// Hashes without retaining the recording in RAM.
pub fn file_hash(path: impl AsRef<Path>) -> std::io::Result<String> {
    reader_hash_while(&mut File::open(path)?, || Ok(()))
}

/// Check for interruption between reads of potentially multi-gigabyte source files.
pub fn reader_hash_while(
    file: &mut File,
    mut check: impl FnMut() -> std::io::Result<()>,
) -> std::io::Result<String> {
    let mut hasher = Sha256::new();
    let mut buffer = [0u8; 65536];
    loop {
        check()?;
        let read = file.read(&mut buffer)?;
        if read == 0 {
            break;
        }
        hasher.update(&buffer[..read]);
    }
    Ok(format!("{:x}", hasher.finalize()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{ErrorKind, Seek};

    #[test]
    fn interrupted_hash_stops_reading_and_rejects_the_partial_digest() {
        let mut file = tempfile::tempfile().unwrap();
        let length = 1024 * 1024;
        file.set_len(length).unwrap();
        let mut started = false;
        let result = reader_hash_while(&mut file, || {
            if started {
                return Err(ErrorKind::Interrupted.into());
            }
            started = true;
            Ok(())
        });
        assert_eq!(result.unwrap_err().kind(), ErrorKind::Interrupted);
        assert!((1..length).contains(&file.stream_position().unwrap()));
    }
}
